//! stdtest: what only a std (clib4) program can check.
//!
//!   stdtest none      no handler: Ctrl-C inside a C library call ends the
//!                     program (clib4's "***Break", return code 20)
//!   stdtest busy      Cancel::install_handler, then a loop of sleeps and
//!                     output: Ctrl-C is seen by Cancel::requested
//!   stdtest wait      the handler, then Cancel::wait: Ctrl-C ends the wait
//!   stdtest both      busy until Ctrl-C, then waiting until the next one
//!   stdtest globals   an interface global set by the program, then used
//!                     through the raw `sys` wrappers
//!
//! busy, wait and both end with return code 5 after "Ctrl-C seen"; the
//! caller sends the Ctrl-C (Break, or the Shell).

use std::time::Duration;

use amigaos4::signal::Cancel;
use amigaos4::sys;

/// Sleep and print until Ctrl-C is seen; false after 60 s without one.
fn busy(what: &str) -> bool {
    for tick in 0..300 {
        if Cancel::requested() {
            println!("stdtest: Ctrl-C seen ({what}, tick {tick})");
            return true;
        }
        if tick % 5 == 0 {
            println!("stdtest: {what} {tick}");
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("stdtest: no Ctrl-C came ({what})");
    false
}

fn waiting() -> bool {
    println!("stdtest: waiting");
    let got = Cancel::wait(0);
    println!("stdtest: Ctrl-C seen (waiting, signals {got:#x})");
    got & Cancel::MASK != 0
}

fn globals() -> bool {
    // SAFETY: OpenLibrary and GetInterface with NUL-terminated names; the
    // global is set once, before its first use, by the program's only
    // thread; then the raw wrappers are used as textclip.doc says.
    unsafe {
        let unset = sys::ITextClip.is_null();
        let base = sys::exec_open_library(c"textclip.library".as_ptr().cast(), 0);
        if base.is_null() {
            println!("FAIL globals: textclip.library did not open");
            return false;
        }
        sys::ITextClip = sys::exec_get_interface(base, c"main".as_ptr().cast(), 1, core::ptr::null()).cast();
        if sys::ITextClip.is_null() {
            println!("FAIL globals: no main interface");
            return false;
        }
        let text = b"stdtest globals";
        let wrote = sys::textclip_write_clip_vector(text.as_ptr(), text.len() as u32);
        let mut vector: sys::STRPTR = core::ptr::null_mut();
        let mut length = 0u32;
        let read = sys::textclip_read_clip_vector(&mut vector, &mut length);
        let same = !vector.is_null() && core::slice::from_raw_parts(vector, length as usize) == text;
        sys::textclip_dispose_clip_vector(vector);
        // The safe module now finds the program's global and uses it.
        let safe = amigaos4::clipboard::read_text();
        let ok = unset && wrote != 0 && read != 0 && same && safe.as_ref().ok().and_then(|o| o.as_deref()) == Some(&text[..]);
        println!("{} globals: ITextClip was NULL ({unset}), set by the program, used by the raw wrappers ({wrote}, {read}, {same}) and by the safe module ({safe:?})", if ok { "PASS" } else { "FAIL" });
        ok
    }
}

fn main() {
    let what = std::env::args().nth(1).unwrap_or_default();
    if matches!(what.as_str(), "busy" | "wait" | "both") {
        if let Err(error) = Cancel::install_handler() {
            println!("FAIL: install_handler: {error}");
            std::process::exit(20);
        }
    }
    let ok = match what.as_str() {
        "none" => busy("no handler"),
        "busy" => busy("busy"),
        "wait" => waiting(),
        "both" => busy("busy") && waiting(),
        "globals" => {
            std::process::exit(if globals() { 0 } else { 20 });
        }
        _ => {
            println!("usage: stdtest none|busy|wait|both|globals");
            std::process::exit(10);
        }
    };
    std::process::exit(if ok { 5 } else { 20 });
}
