//! The clipboard: copying, and lending it for a moment to put a text into another program at once.
use std::{sync::Mutex, time::Duration};
use windows::{Win32::{Foundation::{ERROR_SUCCESS, GlobalFree, HANDLE, HGLOBAL, HWND, SetLastError}, System::{DataExchange::{CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardFormatNameW, GetClipboardOwner, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData}, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock}}, UI::WindowsAndMessaging::IsHungAppWindow}, core::{HSTRING, PCWSTR, Result, w}};
use crate::target::ours;

const TEXT: u32 = 13;
/// Two kinds of the same picture: Windows makes the one from the other.
const PICTURES: [u32; 2] = [8, 17];
/// More than this is not copied to be put back.
const MOST: usize = 64 << 20;
/// Marks what history, cloud and clipboard managers should not look at. Password managers use it too.
const PRIVATE: PCWSTR = w!("ExcludeClipboardContentFromMonitorProcessing");

/// The text that is promised and that nobody has read yet. Windows asks for it, see `hand_over`, and so we know when somebody does.
static PROMISED: Mutex<Option<String>> = Mutex::new(None);

/// The clipboard is ours to use until this goes.
struct Open;
impl Drop for Open { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }
fn open(owner: Option<HWND>) -> Option<Open> {
    // Another program may have it for a moment.
    (0..10).any(|i| { if i > 0 { std::thread::sleep(Duration::from_millis(10)); } unsafe { OpenClipboard(owner) }.is_ok() }).then_some(Open)
}
fn put(format: u32, data: &[u8]) -> Result<()> {
    // SAFETY: the memory is as long as `data`; once SetClipboardData worked it belongs to Windows.
    unsafe {
        let m = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(m).cast(), data.len());
        let _ = GlobalUnlock(m);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(m.0))) { let _ = GlobalFree(Some(m)); return Err(e); }
    }
    Ok(())
}
/// What it has in this format. None when there is nothing, or when it is no plain memory.
fn get(format: u32) -> Option<Vec<u8>> {
    // SAFETY: the memory belongs to Windows and is read only while it is locked, up to its size.
    unsafe {
        let m = HGLOBAL(GetClipboardData(format).ok()?.0);
        let (p, n) = (GlobalLock(m) as *const u8, GlobalSize(m));
        if p.is_null() { return None; }
        let data = (n <= MOST).then(|| std::slice::from_raw_parts(p, n).to_vec());
        let _ = GlobalUnlock(m);
        data
    }
}
fn bytes(text: &str) -> Vec<u8> { text.encode_utf16().chain([0]).flat_map(u16::to_ne_bytes).collect() }

pub fn copy(owner: HWND, text: &str) -> bool {
    let Some(_open) = open(Some(owner)) else { return false };
    unsafe { EmptyClipboard() }.is_ok() && put(TEXT, &bytes(text)).is_ok()
}
/// The text in the clipboard, if there is one.
pub fn read(owner: HWND) -> Option<String> {
    let _open = open(Some(owner))?;
    let all: Vec<u16> = get(TEXT)?.chunks_exact(2).map(|b| u16::from_ne_bytes([b[0], b[1]])).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&all))
}

/// What the clipboard gets after our text was pasted: what it had, with the number that Windows gave this state of it.
#[derive(Default)]
pub struct Old { all: Vec<(u32, Vec<u8>)>, number: Option<u32> }
/// Or the text itself, which then stays there for everybody to see.
pub fn to_stay(text: &str) -> Old { Old { all: vec![(TEXT, bytes(text))], number: None } }

/// Of all formats in the clipboard, those to copy so that it can be put back. None when that cannot be done well, and then it must not be touched.
fn to_keep(all: &[(u32, String)]) -> Option<Vec<u32>> {
    let fixed = |f: u32, name: &str| match f {
        3 | 14 | 15 | 128..=143 | 0x200..=0x3ff => true, // drawings, files, and what only the program it comes from can show
        // What a password manager put there it also wants to take away again. The next are pieces of an open document or of a mail, and the last say without any data that a whole line was copied.
        _ => matches!(name, "ExcludeClipboardContentFromMonitorProcessing" | "Clipboard Viewer Ignore" | "FileContents" | "Embed Source" | "Link Source" | "ObjectLink" | "OwnerLink" | "Native" | "MSDEVLineSelect" | "MSDEVColumnSelect" | "VisualStudioEditorOperationsLineCutCopyClipboardTag"),
    };
    // Addresses in the other program, which may be there even when there is nothing else.
    let all: Vec<_> = all.iter().filter(|(_, name)| !matches!(name.as_str(), "DataObject" | "Ole Private Data")).collect();
    if all.iter().any(|(f, name)| fixed(*f, name)) || !all.is_empty() && !all.iter().any(|(f, _)| *f == TEXT || PICTURES.contains(f)) { return None; }
    let picture = all.iter().map(|a| a.0).find(|f| PICTURES.contains(f));
    Some(all.iter().map(|a| a.0).filter(|f| match f {
        1 | 2 | 7 | 9 | 16 => false, // Windows makes these from the others
        8 | 17 => Some(*f) == picture,
        _ => true,
    }).collect())
}
/// Copies what the clipboard has, if it can be put back. Asks the program that it comes from, so it can take a while: call it on a thread of its own.
pub fn look() -> Option<Old> {
    // SAFETY: plain calls, while the clipboard is open.
    unsafe {
        if GetClipboardOwner().is_ok_and(|w| IsHungAppWindow(w).as_bool()) { return None; } // Windows would wait half a minute for it
        let _open = open(None)?;
        let (mut all, mut f) = (Vec::new(), 0);
        loop {
            f = EnumClipboardFormats(f);
            if f == 0 { break; }
            let mut name = [0; 80];
            let n = GetClipboardFormatNameW(f, &mut name);
            all.push((f, String::from_utf16_lossy(&name[..n.max(0) as usize])));
        }
        // Chrome and some password managers mark a password only like this, and so do we what we put back.
        if !GetClipboardOwner().is_ok_and(ours) && all.iter().any(|(f, name)| UNSEEN.contains(&name.as_str()) && get(*f).is_some_and(|d| d.iter().take(4).all(|b| *b == 0))) { return None; }
        let all: Vec<_> = to_keep(&all)?.into_iter().map(|f| (f, get(f))).collect();
        // One of the many small formats may be missing, but not the text or the picture itself.
        if all.iter().any(|(f, data)| data.is_none() && (*f == TEXT || PICTURES.contains(f))) { return None; }
        let all: Vec<_> = all.into_iter().filter_map(|(f, data)| Some((f, data.filter(|d| !d.is_empty())?))).collect();
        (all.iter().map(|a| a.1.len()).sum::<usize>() <= MOST).then(|| Old { all, number: Some(GetClipboardSequenceNumber()) })
    }
}
/// With a 0 these ask the clipboard's history and the cloud to leave out what is there.
const UNSEEN: [&str; 2] = ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];
fn unseen() { for name in UNSEEN { let _ = put(unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }, &[0; 4]); } }

/// Promises the text to the clipboard, private, so that only the program that pastes it asks for it. False when something else came into it meanwhile, or another program has it open.
pub fn promise(window: HWND, text: &str, old: &Old) -> bool {
    let Some(_open) = open(Some(window)) else { return false };
    // SAFETY: plain calls, while the clipboard is open.
    unsafe {
        if old.number.is_some_and(|n| n != GetClipboardSequenceNumber()) || EmptyClipboard().is_err() { return false; }
        unseen();
        let _ = put(RegisterClipboardFormatW(PRIVATE), &[0; 4]);
        *PROMISED.lock().unwrap() = Some(text.into());
        SetLastError(ERROR_SUCCESS);
        // For a promise it answers with nothing even when it worked, and the library takes that for an error.
        SetClipboardData(TEXT, None).map_or_else(|e| e.code().is_ok(), |_| true)
    }
}
/// For WM_RENDERFORMAT: somebody reads the promised text. Windows has the clipboard open for us.
pub fn hand_over() { if let Some(text) = PROMISED.lock().unwrap().take() { let _ = put(TEXT, &bytes(&text)); } }
/// Whether somebody has read the promised text.
pub fn taken() -> bool { PROMISED.lock().unwrap().is_none() }

/// How long the other program may take to read the text, even on a busy PC, if nothing else says that it is done.
const LONGEST: Duration = Duration::from_secs(8);
/// The same when nobody has read it: a program that hangs would still come to our Ctrl+V, and paste what the user had copied.
const LATE: Duration = Duration::from_secs(30);
/// Whether to put back now what was there. `taken` when somebody has read our text, `typed` when it was typed in the end, and `keys` when the user holds Ctrl, Shift, Alt, the Windows key or the right mouse button, and may be about to paste it:
/// that somebody has read our text is no proof that it was the right program, so this alone does not count.
pub fn over(since: Duration, taken: bool, typed: bool, keys: bool) -> bool { since >= if taken { LONGEST } else { LATE } || (taken || typed) && keys && since >= Duration::from_millis(300) }
/// Puts it back, unless something newer was copied meanwhile. False when another program has the clipboard open just now.
pub fn put_back(window: HWND, old: &Old) -> bool {
    let ours = || unsafe { GetClipboardOwner() }.is_ok_and(|w| w == window);
    if !ours() { return true; }
    let Some(_open) = open(Some(window)) else { return false };
    if !ours() { return true; }
    if unsafe { EmptyClipboard() }.is_err() { return false; }
    for (f, data) in &old.all { let _ = put(*f, data); }
    if old.number.is_some() && !old.all.is_empty() { unseen(); }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn kept(all: &[(u32, &str)]) -> Option<Vec<u32>> { to_keep(&all.iter().map(|a| (a.0, a.1.to_string())).collect::<Vec<_>>()) }
    #[test]
    fn only_a_clipboard_that_can_be_put_back_is_touched() {
        assert_eq!((kept(&[]), kept(&[(0xc003, "DataObject"), (0xc008, "Ole Private Data")])), (Some(vec![]), Some(vec![])));
        assert_eq!(kept(&[(0xc001, "HTML Format"), (13, ""), (16, ""), (1, ""), (7, "")]), Some(vec![0xc001, 13]));
        assert_eq!(kept(&[(2, ""), (17, ""), (8, ""), (0xc002, "PNG"), (0xc003, "DataObject")]), Some(vec![17, 0xc002]));
        for bad in [&[(15, "")][..], &[(15, ""), (13, "")], &[(13, ""), (14, "")], &[(13, ""), (0xc004, "Embed Source")], &[(13, ""), (0xc007, "MSDEVLineSelect")], &[(13, ""), (0xc005, "ExcludeClipboardContentFromMonitorProcessing")], &[(0xc006, "Something")]] { assert_eq!(kept(bad), None, "{bad:?}"); }
    }
    #[test]
    fn the_old_clipboard_comes_back_when_it_may_be_needed_but_not_too_soon() {
        let ms = Duration::from_millis;
        assert!(!over(ms(100), true, false, true) && !over(ms(5000), true, false, false) && !over(ms(5000), false, false, true) && !over(ms(29000), false, true, false));
        assert!(over(ms(300), true, false, true) && over(ms(8000), true, false, false) && over(ms(300), false, true, true) && over(ms(30000), false, true, false));
    }
}
