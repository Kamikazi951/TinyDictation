//! The window the text goes to, and how it gets there.
use std::mem::size_of;
use windows::{Win32::{Foundation::{HANDLE, HGLOBAL, HWND}, Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation}, System::{Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize}, DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData}, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock}, Ole::CF_UNICODETEXT, Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION}}, UI::{Accessibility::{CUIAutomation, IUIAutomation}, Input::KeyboardAndMouse::{GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY}, WindowsAndMessaging::GetWindowThreadProcessId}}, core::{Owned, Result}};

pub fn down(key: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(key.0 as i32) < 0 } }
/// Typing while one of these is held would press shortcuts in the other program.
pub fn modifiers_down() -> bool { [0x10, 0x11, 0x12, 0x5b, 0x5c].into_iter().any(|k| down(VIRTUAL_KEY(k))) }

/// The text as key presses: down and up for every UTF-16 unit. Nothing that could act as a key (Enter, Tab) is let through.
fn units(text: &str) -> Vec<(u16, bool)> {
    let safe: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    safe.encode_utf16().flat_map(|u| [(u, false), (u, true)]).collect()
}

/// Our shortcut keeps its key from the other program, which then sees Alt go down and up alone and opens its menu. An unused key in between prevents that.
pub fn not_alt_alone() {
    let key = |up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xe8), dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } } };
    // SAFETY: as in `type_text`.
    unsafe { SendInput(&[key(false), key(true)], size_of::<INPUT>() as i32); }
}

/// Types into whatever has the keyboard; the clipboard is not touched. False when Windows did not take all of it.
pub fn type_text(text: &str) -> bool {
    let keys: Vec<INPUT> = units(text).into_iter().map(|(unit, up)| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: unit, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, ..Default::default() } } }).collect();
    // SAFETY: the slice carries its length, and the size is that of one entry.
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) as usize == keys.len() }
}

fn elevated(process: HANDLE) -> Result<bool> {
    // SAFETY: `t` closes itself; the buffer is a TOKEN_ELEVATION and its size is given.
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut t)?;
        let t = Owned::new(t);
        let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
        GetTokenInformation(*t, TokenElevation, Some((&raw mut e).cast()), size_of::<TOKEN_ELEVATION>() as u32, &mut n)?;
        Ok(e.TokenIsElevated != 0)
    }
}
/// One of our own windows: nothing there takes text.
pub fn ours(w: HWND) -> bool {
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(w, Some(&mut id)); }
    id == std::process::id()
}
/// Windows silently drops what we type into a program that runs as administrator, unless we do too.
pub fn out_of_reach(w: HWND) -> bool {
    // SAFETY: plain calls; the process handle closes itself.
    unsafe {
        if elevated(GetCurrentProcess()).unwrap_or(false) { return false; }
        let mut id = 0;
        GetWindowThreadProcessId(w, Some(&mut id));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return true };
        let p = Owned::new(p);
        elevated(*p).unwrap_or(true)
    }
}

/// Asks the other program, so it can take a while: call it on a thread of its own.
pub fn in_password_field() -> bool {
    // SAFETY: COM is opened and closed on this thread, and the objects are gone before it closes.
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() { return false; }
        let is = (|| -> Result<bool> {
            let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            Ok(a.GetFocusedElement()?.CurrentIsPassword()?.as_bool())
        })();
        CoUninitialize();
        is.unwrap_or(false)
    }
}

pub fn copy(owner: HWND, text: &str) -> bool {
    let w: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the memory is as long as `w`; once SetClipboardData worked it belongs to Windows.
    unsafe {
        // Another program may have it for a moment.
        if !(0..10).any(|i| { if i > 0 { std::thread::sleep(std::time::Duration::from_millis(10)); } OpenClipboard(Some(owner)).is_ok() }) { return false; }
        let done = (|| -> Result<()> {
            EmptyClipboard()?;
            let m: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2)?;
            std::ptr::copy_nonoverlapping(w.as_ptr(), GlobalLock(m).cast(), w.len());
            let _ = GlobalUnlock(m);
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(m.0)))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        done.is_ok()
    }
}

/// The text in the clipboard, if there is one.
pub fn paste(owner: HWND) -> Option<String> {
    // SAFETY: the memory belongs to Windows and is read only while it is locked, up to its size.
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let m = HGLOBAL(h.0);
            let p = GlobalLock(m) as *const u16;
            if p.is_null() { return None; }
            let all = std::slice::from_raw_parts(p, GlobalSize(m) / 2);
            let s = String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(all.len())]);
            let _ = GlobalUnlock(m);
            Some(s)
        });
        let _ = CloseClipboard();
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_text_never_presses_enter_and_keeps_every_character() {
        let u = units("سير\r\nClaude\t😀");
        assert!(u.iter().all(|k| k.0 >= 0x20));
        let typed: Vec<u16> = u.iter().filter(|k| !k.1).map(|k| k.0).collect();
        assert_eq!(String::from_utf16(&typed).unwrap(), "سير  Claude 😀");
        assert!(u.chunks(2).all(|p| p[0].0 == p[1].0 && !p[0].1 && p[1].1));
    }
}
