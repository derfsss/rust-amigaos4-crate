//! An ARexx host (feature `rexxsys`): a public message port that ARexx
//! scripts and other programs send commands to.
//!
//! [`Host::open`] makes the port; a script reaches it with
//! `ADDRESS <NAME>`. [`Host::next`] takes the next command off the port as
//! a [`Command`], which holds the sender's message until it is answered:
//! [`Command::reply`] sets the return code (`RC` in the script) and, when
//! the script asked for one (`OPTIONS RESULTS`), the result string
//! (`RESULT`). A `Command` dropped unanswered replies `RC_FATAL`, and
//! closing the host replies what is still queued the same way, so no
//! sender is ever left waiting.
//!
//! ```ignore
//! let host = Host::open("MYPROG")?;
//! loop {
//!     let got = Cancel::wait(host.signal_mask());
//!     if got & Cancel::MASK != 0 { break; }
//!     while let Some(command) = host.next() {
//!         match command.bytes() {
//!             b"QUIT" => { command.reply(RC_OK, None); return Ok(()); }
//!             _ => command.reply(RC_ERROR, None),
//!         }
//!     }
//! }
//! ```
//!
//! Command and result texts are bytes in the system's character set (ISO
//! 8859-1 unless the user changed it); the `_lossy` helpers read them as
//! ISO 8859-1.
//!
//! Not wrapped: sending a command to another host (finding its port safely
//! needs Forbid), function hosts, launching scripts, a script's variables.
//! The port's name is not checked against the ports that exist: a program
//! that must run once uses a unique commodity broker or a unique
//! application registration.

use alloc::string::String;
use alloc::vec::Vec;

use crate::error::{AmigaError, Result};
use crate::port::AmigaMsgPort;
use crate::sys::{self, RexxMsg, RexxSysIFace};

crate::iface::iface!(iface, RexxSysIFace, IRexxSys, b"rexxsyslib.library\0", b"main\0", 0);

/// Success.
pub const RC_OK: i32 = 0;
/// A warning.
pub const RC_WARN: i32 = 5;
/// The command failed.
pub const RC_ERROR: i32 = 10;
/// A severe failure.
pub const RC_FATAL: i32 = 20;

// struct RexxMsg (rexx/storage.h; tests/layout/rexx.c).
const MN_LENGTH: usize = 18;
const REXXMSG_SIZE: usize = 128;
const RM_ACTION: usize = 28;
const RM_RESULT1: usize = 32;
const RM_RESULT2: usize = 36;
const RM_ARGS: usize = 40;
const RXFF_RESULT: i32 = 1 << 17;
const RXCODEMASK: u32 = 0xFF00_0000;
const RXCOMM: u32 = 0x0100_0000;

/// ISO 8859-1 bytes as a String (each byte is the character of that code).
pub fn latin1_to_string(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// A string as ISO 8859-1 bytes; a character outside it becomes `?`.
pub fn string_to_latin1(text: &str) -> Vec<u8> {
    text.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect()
}

/// An ARexx host port of the calling task; closed on drop.
pub struct Host {
    i: *mut RexxSysIFace,
    port: AmigaMsgPort,
}

impl Host {
    /// A public port named `name`: upper case by convention, no spaces,
    /// as a script writes it after `ADDRESS`.
    #[track_caller]
    pub fn open(name: &str) -> Result<Self> {
        if name.is_empty() || name.bytes().any(|b| b == b' ' || !b.is_ascii_graphic()) {
            return Err(AmigaError::InvalidArgument("an ARexx port name is printable ASCII without spaces"));
        }
        let i = iface()?;
        let named = crate::cstr::c_copy(name.as_bytes())?;
        Ok(Self { i, port: AmigaMsgPort::public(&named)? })
    }

    /// The signal the port raises when a command arrives.
    pub fn signal_mask(&self) -> u32 {
        self.port.signal_mask()
    }

    /// The next command, if one is queued, from a script or from a program
    /// that sends its own RexxMsg. A message too short to be a RexxMsg is
    /// replied untouched and skipped.
    pub fn next(&self) -> Option<Command<'_>> {
        while let Some(message) = self.port.get_raw() {
            // SAFETY: a message taken off our port, ours until replied;
            // IsRexxMsg only reads it. IsRexxMsg is true only for the
            // interpreter's messages: one a program made with CreateRexxMsg
            // is known by its length (mn_Length, offset checked in
            // tests/layout/rexx.c).
            unsafe {
                let length = core::ptr::read((message as *const u8).add(MN_LENGTH) as *const u16) as usize;
                if ((*self.i).IsRexxMsg)(self.i, message as *mut sys::APTR) != 0 || length >= REXXMSG_SIZE {
                    return Some(Command { host: self, message: message as *mut RexxMsg, answered: false });
                }
                sys::exec_reply_msg(message);
            }
        }
        None
    }

    /// Answer `message` with `rc` and, if it asked for one and `rc` is 0,
    /// a result string.
    fn answer(&self, message: *mut RexxMsg, rc: i32, second: i32, result: Option<&[u8]>) {
        // SAFETY: an ARexx message of our port, not yet replied (a Command
        // answers once). The result is an argstring the sender frees, as
        // the protocol says; rm_Result1/2 are at the offsets checked in
        // tests/layout/rexx.c.
        unsafe {
            let base = message as *mut u8;
            let action = core::ptr::read(base.add(RM_ACTION) as *const i32);
            let mut second = second as u32;
            if rc == 0 {
                second = 0;
                if let (true, Some(text)) = (action & RXFF_RESULT != 0, result) {
                    second = ((*self.i).CreateArgstring)(self.i, text.as_ptr(), text.len() as u32) as u32;
                }
            }
            core::ptr::write(base.add(RM_RESULT1) as *mut i32, rc);
            core::ptr::write(base.add(RM_RESULT2) as *mut u32, second);
            sys::exec_reply_msg(message as *mut sys::Message);
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // Whoever is still queued gets an answer before the port goes.
        while let Some(command) = self.next() {
            drop(command);
        }
    }
}

/// One command sent to a [`Host`], held until it is answered.
pub struct Command<'a> {
    host: &'a Host,
    message: *mut RexxMsg,
    answered: bool,
}

impl Command<'_> {
    /// The command line as sent.
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: our unanswered message; ARG0 is an argstring (NULL for an
        // empty message), whose length LengthArgstring gives. It lives
        // until the reply, which takes `self`.
        unsafe {
            let arg0 = core::ptr::read((self.message as *const u8).add(RM_ARGS) as *const *const u8);
            if arg0.is_null() {
                return &[];
            }
            let length = ((*self.host.i).LengthArgstring)(self.host.i, arg0).max(0) as usize;
            core::slice::from_raw_parts(arg0, length)
        }
    }

    /// The command line, read as ISO 8859-1.
    pub fn text_lossy(&self) -> String {
        latin1_to_string(self.bytes())
    }

    /// Does the sender take a result string (`OPTIONS RESULTS`)?
    pub fn wants_result(&self) -> bool {
        self.action() & RXFF_RESULT as u32 != 0
    }

    /// Is it a command (RXCOMM), as a script's `ADDRESS` sends? Function
    /// calls and the other codes only reach a host that registered for
    /// them.
    pub fn is_command(&self) -> bool {
        self.action() & RXCODEMASK == RXCOMM
    }

    /// rm_Action: the code and its modifier flags.
    pub fn action(&self) -> u32 {
        // SAFETY: our unanswered message.
        unsafe { core::ptr::read((self.message as *const u8).add(RM_ACTION) as *const u32) }
    }

    /// Answer with return code `rc`. With `rc` 0 and a sender that takes
    /// one, `result` becomes the script's `RESULT`.
    pub fn reply(mut self, rc: i32, result: Option<&[u8]>) {
        self.answered = true;
        self.host.answer(self.message, rc, 0, result);
    }

    /// Answer `rc` 0 with a result text (characters outside ISO 8859-1
    /// become `?`).
    pub fn reply_text(self, result: &str) {
        let bytes = string_to_latin1(result);
        self.reply(RC_OK, Some(&bytes));
    }

    /// Answer a failure: `rc` (not 0) and a secondary code, which the
    /// script sees as `RC2` when it is an ARexx error number.
    pub fn fail(mut self, rc: i32, secondary: i32) {
        self.answered = true;
        self.host.answer(self.message, if rc == 0 { RC_ERROR } else { rc }, secondary, None);
    }
}

impl Drop for Command<'_> {
    fn drop(&mut self) {
        if !self.answered {
            self.host.answer(self.message, RC_FATAL, 0, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin1_round_trip() {
        let bytes: Vec<u8> = (1..=255).collect();
        assert_eq!(string_to_latin1(&latin1_to_string(&bytes)), bytes);
        assert_eq!(string_to_latin1("caf\u{e9} \u{2014}"), b"caf\xe9 ?");
    }
}
