//! Gets the speech models from TinyASR's own page on GitHub, when the user asks for a language. The only part that goes online.
use dictation_core::langs::{self, AUTO, LID, Model, VAD};
use std::{ffi::c_void, fs, io::Read, path::PathBuf, sync::Mutex};
use windows::{Win32::{Networking::WinHttp::*, Security::Cryptography::{BCRYPT_SHA1_ALG_HANDLE, BCryptHash}}, core::{HSTRING, PCWSTR, w}};

/// Languages on their way: the code, and the bytes that came and that there are.
static LOADS: Mutex<Vec<(String, u32, u32)>> = Mutex::new(Vec::new());

/// Where downloads go. Not beside the program, which may be in a folder that only administrators change.
fn home() -> Option<PathBuf> { Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("TinyDictation").join("models")) }
/// The file, if it is on this PC. While we develop, also from `models` beside the program or in a folder above it.
pub fn path(m: &Model) -> Option<PathBuf> {
    let exe = std::env::current_exe().unwrap_or_default();
    home().into_iter().chain(exe.ancestors().skip(1).map(|p| p.join("models"))).map(|d| d.join(m.name)).find(|f| f.is_file())
}
/// What still has to come before `code` can be used, which may be `AUTO`.
pub fn missing(code: &str) -> Vec<&'static Model> {
    let own = if code == AUTO { Some(&LID) } else { langs::find(code).map(|l| l.model) };
    [Some(&VAD), own].into_iter().flatten().filter(|m| path(m).is_none()).collect()
}
/// The same, and with `auto` also what hears which language it is.
pub fn need(code: &str, auto: bool) -> Vec<&'static Model> {
    let mut all = missing(code);
    if auto && code != AUTO && path(&LID).is_none() { all.insert(0, &LID); }
    all
}
/// The bytes that came and that there are, if it is on its way.
pub fn amount(code: &str) -> Option<(u32, u32)> { LOADS.lock().unwrap().iter().find(|l| l.0 == code).map(|l| (l.1, l.2)) }
/// The same as a number from 0 to 1.
pub fn progress(code: &str) -> Option<f32> { amount(code).map(|a| a.0 as f32 / a.1.max(1) as f32) }
/// The language that is on its way.
pub fn coming() -> Option<String> { LOADS.lock().unwrap().first().map(|l| l.0.clone()) }
pub fn busy() -> bool { !LOADS.lock().unwrap().is_empty() }
/// Begins to load it, see `need`; `done` is called from another thread.
pub fn begin(code: &str, auto: bool, done: impl FnOnce(Result<(), String>) + Send + 'static) {
    let (code, need) = (code.to_string(), need(code, auto));
    let mut all = LOADS.lock().unwrap();
    if all.iter().any(|l| l.0 == code) { return; }
    all.push((code.clone(), 0, need.iter().map(|m| m.size).sum()));
    std::thread::spawn(move || {
        let mut before = 0;
        let r = need.iter().try_for_each(|m| {
            load(m, |n| if let Some(l) = LOADS.lock().unwrap().iter_mut().find(|l| l.0 == code) { l.1 = before + n; })?;
            before += m.size;
            Ok(())
        });
        LOADS.lock().unwrap().retain(|l| l.0 != code);
        done(r);
    });
}

fn load(m: &Model, progress: impl FnMut(u32)) -> Result<(), String> {
    if path(m).is_some() { return Ok(()); } // came with another language meanwhile
    let to = home().ok_or("Windows did not say where to keep the download")?;
    let file = unpack(m, &get(m, progress)?)?;
    let part = to.join(format!("{}.{:?}.part", m.name, std::thread::current().id()));
    // Under its own name only once it is whole.
    let kept = fs::create_dir_all(&to).and_then(|_| fs::write(&part, file)).and_then(|_| fs::rename(&part, to.join(m.name)));
    if kept.is_err() { let _ = fs::remove_file(&part); }
    kept.map_err(|e| format!("Could not save the download: {e}"))
}
/// Only exactly the file we know is opened at all.
fn unpack(m: &Model, packed: &[u8]) -> Result<Vec<u8>, String> {
    let mut all = format!("blob {}\0", packed.len()).into_bytes(); // git counts this in
    all.extend_from_slice(packed);
    let mut h = [0u8; 20];
    // SAFETY: a built-in algorithm and an output buffer of its exact size.
    let hashed = unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, &all, &mut h) }.is_ok();
    if !hashed || h.iter().map(|b| format!("{b:02x}")).collect::<String>() != m.git { return Err("The download was damaged. Try again.".into()); }
    drop(all);
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(packed).read_to_end(&mut out).map_err(|_| "The download could not be unpacked")?;
    Ok(out)
}

struct Handle(*mut c_void);
impl Handle { fn new(h: *mut c_void) -> Result<Self, String> { if h.is_null() { Err(offline()) } else { Ok(Self(h)) } } }
// SAFETY: closed once, by its only owner.
impl Drop for Handle { fn drop(&mut self) { unsafe { let _ = WinHttpCloseHandle(self.0); } } }
fn offline() -> String { "GitHub did not answer. Check your internet and try again.".into() }
/// Windows' own HTTPS, which checks certificates and uses the PC's proxy. A redirect away from HTTPS is refused.
fn get(m: &Model, mut progress: impl FnMut(u32)) -> Result<Vec<u8>, String> {
    let url = m.url();
    let (host, path) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("Not an HTTPS address")?;
    let (host, path) = (HSTRING::from(host), HSTRING::from(format!("/{path}")));
    // SAFETY: every string and buffer outlives its call, and handles close in reverse order.
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("TinyDictation"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let server = Handle::new(WinHttpConnect(session.0, &host, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(server.0, w!("GET"), &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|_| offline())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|_| offline())?;
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some((&raw mut status).cast()), &mut len, std::ptr::null_mut()).map_err(|_| offline())?;
        if status != 200 { return Err(format!("GitHub answered with error {status}. Try again later.")); }
        let mut all = Vec::with_capacity(m.size as usize);
        let mut part = vec![0u8; 64 << 10];
        loop {
            let mut n = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n).map_err(|_| offline())?;
            if n == 0 { return Ok(all); }
            all.extend_from_slice(&part[..n as usize]);
            if all.len() > m.size as usize { return Err("The download is too big to be right.".into()); }
            progress(all.len() as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_wrong_file_is_never_opened() { assert!(unpack(&VAD, b"something else").unwrap_err().contains("damaged")); }
    /// Goes online: gets the smallest model file (1.9 MB) from TinyASR's page.
    #[test]
    #[ignore]
    fn a_model_from_github_arrives_whole() {
        let mut seen = 0;
        let packed = get(&VAD, |n| seen = n).unwrap();
        assert_eq!((seen, packed.len() as u32), (VAD.size, VAD.size));
        let there = path(&VAD).expect("the same file in models/ to compare with");
        assert_eq!(unpack(&VAD, &packed).unwrap(), fs::read(there).unwrap());
    }
}
