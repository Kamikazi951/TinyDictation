//! The window the text goes to, and how it gets there.
use std::mem::size_of;
use windows::{Win32::{Foundation::{HANDLE, HWND, RECT}, Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation}, System::{Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize}, Ole::{SafeArrayDestroy, SafeArrayGetElement}, Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW}}, UI::{Accessibility::{AccessibleObjectFromWindow, CUIAutomation, IAccessible, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern, TextUnit_Line, UIA_TextPatternId}, Input::KeyboardAndMouse::{GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY}, WindowsAndMessaging::{GUITHREADINFO, GetClassNameW, GetClientRect, GetGUIThreadInfo, GetWindowThreadProcessId, IsWindow, OBJID_CARET, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL}}}, core::{Error, Interface, Owned, PWSTR, Result}};

pub fn down(key: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(key.0 as i32) < 0 } }
/// Typing while one of these is held would press shortcuts in the other program.
pub fn modifiers_down() -> bool { [0x10, 0x11, 0x12, 0x5b, 0x5c].into_iter().any(|k| down(VIRTUAL_KEY(k))) }

/// Nothing that could act as a key (Enter, Tab) is let through: in a terminal a line break would run what was said.
pub fn safe(text: &str) -> String { text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect() }
/// The text as key presses: down and up for every UTF-16 unit.
fn units(text: &str) -> Vec<(u16, bool)> { safe(text).encode_utf16().flat_map(|u| [(u, false), (u, true)]).collect() }

fn send(keys: impl IntoIterator<Item = KEYBDINPUT>) -> bool {
    let keys: Vec<INPUT> = keys.into_iter().map(|ki| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }).collect();
    // SAFETY: the slice carries its length, and the size is that of one entry.
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) as usize == keys.len() }
}
fn press(key: u16, up: bool) -> KEYBDINPUT { KEYBDINPUT { wVk: VIRTUAL_KEY(key), wScan: unsafe { MapVirtualKeyW(key as u32, MAPVK_VK_TO_VSC) } as u16, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } }

/// Our shortcut keeps its key from the other program, which then sees only Alt, or Ctrl and Shift, go down and up. With Alt it opens its menu, and with Ctrl and Shift
/// a browser turns the writing direction around if Windows has an Arabic or Hebrew keyboard. An unused key in between prevents both.
pub fn not_alone() { send([press(0xe8, false), press(0xe8, true)]); }

/// Types into whatever has the keyboard. False when Windows did not take all of it.
pub fn type_text(text: &str) -> bool { send(units(text).into_iter().map(|(unit, up)| KEYBDINPUT { wScan: unit, dwFlags: if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE }, ..Default::default() })) }

/// Windows Terminal.
const TERMINAL: &str = "CASCADIA_HOSTING_WINDOW_CLASS";
fn class(w: HWND) -> String {
    let mut b = [0; 64];
    // SAFETY: the buffer is given with its length.
    let n = unsafe { GetClassNameW(w, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn process(w: HWND) -> Option<Owned<HANDLE>> {
    let mut id = 0;
    // SAFETY: plain calls; the handle closes itself.
    unsafe { GetWindowThreadProcessId(w, Some(&mut id)); OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok().map(|p| Owned::new(p)) }
}
/// The file name of its program, in small letters.
fn program(w: HWND) -> String {
    let (mut b, mut n) = ([0; 1024], 1024);
    // SAFETY: the buffer is given with its length, and what is written there is read up to the new one.
    let all = process(w).filter(|p| unsafe { QueryFullProcessImageNameW(**p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n) }.is_ok()).map_or(String::new(), |_| String::from_utf16_lossy(&b[..n as usize]));
    all.rsplit('\\').next().unwrap_or_default().to_lowercase()
}
/// How the names begin of programs where Ctrl+V means something else, and of those that show another PC, which has its own clipboard.
const NO_PASTE: [&str; 23] = ["emacs", "gvim", "nvim", "neovide", "alacritty", "wezterm", "putty", "kitty", "mobaxterm", "xshell", "securecrt",
    "mstsc", "msrdc", "vmconnect", "vmware", "vmplayer", "virtualbox", "teamviewer", "anydesk", "rustdesk", "parsecd", "wfica32", "cdviewer"];
/// Whether this text can be pasted into this window.
pub fn pastes(w: HWND, text: &str) -> bool { fits(&class(w), &program(w), text.chars().count()) }
fn fits(class: &str, program: &str, length: usize) -> bool {
    if NO_PASTE.iter().any(|p| program.starts_with(p)) { return false; }
    match class {
        // Consoles of the old kind, and Excel, where a second text would replace the first.
        "ConsoleWindowClass" | "mintty" | "XLMAIN" => false,
        // Claude Code shows a longer paste only as "[Pasted text]", and a chat page makes a file of it.
        TERMINAL => length <= 700,
        _ => length <= 2000,
    }
}
/// Ctrl+V, which Windows Terminal has with Shift. By the key's number, so it is the same on every keyboard.
pub fn press_paste(w: HWND) {
    let keys: &[u16] = if class(w) == TERMINAL { &[0x11, 0x10, 0x56] } else { &[0x11, 0x56] };
    send(keys.iter().map(|k| press(*k, false)).chain(keys.iter().rev().map(|k| press(*k, true))));
}

/// Whether it does not answer just now, so that it may not have come to our keys yet.
pub fn busy(w: HWND) -> bool { unsafe { IsWindow(Some(w)).as_bool() && SendMessageTimeoutW(w, WM_NULL, Default::default(), Default::default(), SMTO_ABORTIFHUNG, 50, None).0 == 0 } }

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
    if w.is_invalid() { return false; } // for a moment no window has the keyboard
    !elevated(unsafe { GetCurrentProcess() }).unwrap_or(false) && process(w).is_none_or(|p| elevated(*p).unwrap_or(true))
}

/// Asks the other program about what has the keyboard there, so it can take a while: call it on a thread of its own.
fn focused<R>(ask: impl FnOnce(IUIAutomationElement) -> Result<R>) -> Result<R> {
    // SAFETY: COM is opened and closed on this thread, and the objects are gone before it closes.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let said = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER).and_then(|a| a.GetFocusedElement()).and_then(ask);
        CoUninitialize();
        said
    }
}
/// Like all that asks the other program, for a thread of its own.
pub fn in_password_field() -> bool { focused(|e| unsafe { e.CurrentIsPassword() }).is_ok_and(|p| p.as_bool()) }

/// Where the user writes, on the screen: the field, and the line in it where the cursor is, as far as the program tells.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place { pub field: Option<RECT>, pub line: Option<RECT> }
/// Like all that asks the other program, for a thread of its own. `first` is the first question of a dictation.
pub fn place(first: bool) -> Option<Place> {
    focused(|e| {
        // SAFETY: both calls write into locals; without an answer there is no window, and nothing is known.
        let (field, mut g, mut all) = (unsafe { e.CurrentBoundingRectangle() }?, GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() }, RECT::default());
        unsafe { GetGUIThreadInfo(0, &mut g)?; GetClientRect(g.hwndFocus, &mut all)?; }
        let (wide, web) = (field.right - field.left, class(g.hwndFocus).starts_with("Chrome_"));
        Ok(Place {
            // A web page, also as a program, finds its fields only after it has been asked once; until then it gives the whole window. And the terminal of VS Code gives the place of one letter.
            field: Some(field).filter(|f| f.bottom > f.top && wide > 40 && !(web && wide >= all.right)),
            line: match web {
                true if first => None,
                // Asked for the line in its text, VS Code would take the user for blind and change how it works.
                true => caret(g.hwndFocus).ok(),
                false => caret(g.hwndFocus).or_else(|_| line(&e)).ok(),
            },
        })
    }).ok()
}
/// The cursor, as most programs tell it to Windows.
fn caret(at: HWND) -> Result<RECT> {
    let (mut a, mut x, mut y, mut w, mut h) = (None::<IAccessible>, 0, 0, 0, 0);
    // SAFETY: all calls write into locals, and the object is of the kind that is asked for.
    unsafe { AccessibleObjectFromWindow(at, OBJID_CARET.0 as u32, &IAccessible::IID, (&raw mut a).cast())?; }
    let a = a.ok_or_else(Error::empty)?;
    unsafe { a.accLocation(&mut x, &mut y, &mut w, &mut h, &0.into())?; }
    // A hidden one has no width.
    if w > 0 && h > 0 { Ok(RECT { left: x, top: y, right: x + w, bottom: y + h }) } else { Err(Error::empty()) }
}
fn line(e: &IUIAutomationElement) -> Result<RECT> {
    // SAFETY: the array has four numbers for each box, left, top, width and height; a place that it does not have is an error.
    unsafe {
        let range = e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)?.GetSelection()?.GetElement(0)?;
        range.ExpandToEnclosingUnit(TextUnit_Line)?;
        let all = range.GetBoundingRectangles()?;
        let n = |i: i32| { let mut v = 0f64; SafeArrayGetElement(all, &i, (&raw mut v).cast()).map(|_| v) };
        let r = (|| Ok(RECT { left: n(0)? as i32, top: n(1)? as i32, right: (n(0)? + n(2)?) as i32, bottom: (n(1)? + n(3)?) as i32 }))();
        let _ = SafeArrayDestroy(all);
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_paste_goes_only_where_it_works() {
        assert!(fits("Chrome_WidgetWin_1", "claude.exe", 2000) && fits(TERMINAL, "windowsterminal.exe", 700));
        assert!(!fits("Chrome_WidgetWin_1", "claude.exe", 2001) && !fits(TERMINAL, "windowsterminal.exe", 701) && !fits("mintty", "mintty.exe", 1) && !fits("", "mobaxterm_personal_25.1.exe", 1));
    }
    #[test]
    fn typed_text_never_presses_enter_and_keeps_every_character() {
        let u = units("سير\r\nClaude\t😀");
        assert!(u.iter().all(|k| k.0 >= 0x20));
        let typed: Vec<u16> = u.iter().filter(|k| !k.1).map(|k| k.0).collect();
        assert_eq!(String::from_utf16(&typed).unwrap(), "سير  Claude 😀");
        assert!(u.chunks(2).all(|p| p[0].0 == p[1].0 && !p[0].1 && p[1].1));
    }
}
