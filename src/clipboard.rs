//! Text on the clipboard (feature `textclip`): textclip.library, which
//! reads and writes clipboard unit 0 as IFF FTXT.
//!
//! The text is bytes in ISO 8859-1, as the library documents; it may hold
//! ESC and CSI sequences, which the library does not filter. For large
//! data the TEXTCLIP: handler is the documented way.

use alloc::vec::Vec;

use crate::error::{AmigaError, Result};
use crate::sys::{self, TextClipIFace};

crate::iface::iface!(iface, TextClipIFace, ITextClip, b"textclip.library\0", b"main\0", 0);

/// Put `text` on the clipboard (WriteClipVector).
pub fn write_text(text: &[u8]) -> Result<()> {
    let i = iface()?;
    // SAFETY: an open interface; a buffer and its length, only read.
    let ok = unsafe { ((*i).WriteClipVector)(i, text.as_ptr(), text.len() as u32) } != 0;
    if ok { Ok(()) } else { Err(AmigaError::Device("the clipboard took no text")) }
}

/// The text on the clipboard, copied (ReadClipVector); None when it holds
/// no text.
pub fn read_text() -> Result<Option<Vec<u8>>> {
    let i = iface()?;
    let mut vector: sys::STRPTR = core::ptr::null_mut();
    let mut length = 0u32;
    // SAFETY: an open interface; the library fills both variables, or
    // clears them when it fails. Its vector holds `length` bytes, is copied
    // and given back once.
    unsafe {
        if ((*i).ReadClipVector)(i, &mut vector, &mut length) == 0 || vector.is_null() {
            return Ok(None);
        }
        let text = core::slice::from_raw_parts(vector as *const u8, length as usize).to_vec();
        ((*i).DisposeClipVector)(i, vector);
        Ok(Some(text))
    }
}
