//! Asks GitHub once a day for a newer version, and installs it when the user says so.
use crate::{fetch, words::t};
use std::{fs, io::Read, path::PathBuf, process::{Child, Command, Stdio}, sync::Mutex, time::{Duration, SystemTime}};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

const RELEASES: &str = "https://github.com/Kamikazi951/TinyDictation/releases";
/// The argument with which the program looks once and says what it found, see `look`.
pub const LOOK: &str = "--look";
const DAY: Duration = Duration::from_secs(24 * 3600);
const HOUR: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug, PartialEq)]
struct Release { version: String, sha256: String, size: u32 }
/// `Loading` has the bytes that came. It stays while the installer works, which closes this copy.
#[derive(Clone)]
enum State { None, Found(Release), Loading(Release, u32) }
static STATE: Mutex<State> = Mutex::new(State::None);
/// The process that looks, see `ask`.
static LOOKING: Mutex<Option<Child>> = Mutex::new(None);

/// The newer version, if there is one that has not been asked for.
pub fn found() -> Option<String> { if let State::Found(r) = &*STATE.lock().unwrap() { Some(r.version.clone()) } else { None } }
/// The version on its way, and how much of it came, from 0 to 1.
pub fn coming() -> Option<(String, f32)> { if let State::Loading(r, n) = &*STATE.lock().unwrap() { Some((r.version.clone(), *n as f32 / r.size as f32)) } else { None } }
/// Our own folder, emptied at the next start: after an update nobody is left to do it.
fn folder() -> PathBuf { std::env::temp_dir().join("TinyDictation-update") }

/// Looks now and then once a day; every hour while GitHub does not answer. `news` is called from another thread.
pub fn watch(news: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let _ = fs::remove_dir_all(folder());
        let mut last: Option<SystemTime> = None;
        loop {
            // By the clock, because the time a PC sleeps does not count as slept here.
            if last.is_none_or(|l| l.elapsed().map_or(true, |e| e >= DAY)) && let Some(answer) = ask() {
                last = Some(SystemTime::now());
                let mut s = STATE.lock().unwrap();
                // None again when a release was taken back.
                if !matches!(*s, State::Loading(..)) { *s = newer(&answer, env!("CARGO_PKG_VERSION")).map_or(State::None, State::Found); drop(s); news(); }
            }
            std::thread::sleep(HOUR);
        }
    });
}
/// Another process goes online, because Windows' HTTPS would stay in the memory of this one for good.
fn ask() -> Option<String> {
    let mut child = Command::new(std::env::current_exe().ok()?).arg(LOOK).stdout(Stdio::piped()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    *LOOKING.lock().unwrap() = Some(child);
    let mut answer = String::new();
    let read = out.read_to_string(&mut answer);
    let mut child = LOOKING.lock().unwrap().take()?;
    (read.is_ok() && child.wait().ok()?.success()).then_some(answer)
}
/// When the program ends: a process still looking would keep the program file in use, and an installer could not replace it.
pub fn stop() { if let Some(mut c) = LOOKING.lock().unwrap().take() { let _ = c.kill(); let _ = c.wait(); } }
/// What that process does. release.yml writes the file: version, SHA-256 and size of the installer.
pub fn look() -> Result<(), String> { print!("{}", String::from_utf8_lossy(&fetch::get(&format!("{RELEASES}/latest/download/latest.txt"), 200, |_| {})?)); Ok(()) }

/// Downloads the installer, checks it and starts it. It closes this copy and opens the new one.
/// `free` says whether no dictation runs; both are called from another thread.
pub fn install(free: impl Fn() -> bool + Send + 'static, failed: impl FnOnce(String) + Send + 'static) {
    let mut s = STATE.lock().unwrap();
    let State::Found(r) = s.clone() else { return };
    *s = State::Loading(r.clone(), 0);
    std::thread::spawn(move || {
        let why = run(&r, free).err();
        *STATE.lock().unwrap() = State::Found(r); // still here, so it was not installed
        failed(why.unwrap_or_else(|| t("update_failed").into()));
    });
}
fn run(r: &Release, free: impl Fn() -> bool) -> Result<(), String> {
    let file = fetch::get(&format!("{RELEASES}/download/v{}/TinyDictation-Setup.exe", r.version), r.size, |n| *STATE.lock().unwrap() = State::Loading(r.clone(), n))?;
    if sha256(&file) != r.sha256 { return Err(t("damaged").into()); }
    let path = folder().join("TinyDictation-Setup.exe");
    fs::create_dir_all(folder()).and_then(|_| fs::write(&path, file)).map_err(|e| crate::words::fill("save_failed", &[("why", &e.to_string())]))?;
    // The program closes only between dictations, and a language on its way would be lost.
    while fetch::busy() || !free() { std::thread::sleep(Duration::from_millis(200)); }
    Command::new(&path).args(["/SILENT", "/NORESTART", "/NOCANCEL", "/RELAUNCH=1"]).status().map(drop).map_err(|_| t("update_failed").into())
}

fn number(v: &str) -> Option<[u32; 3]> { v.split('.').map(|n| n.parse().ok()).collect::<Option<Vec<_>>>()?.try_into().ok() }
/// The release that the file tells of, if it is newer than `now`.
fn newer(answer: &str, now: &str) -> Option<Release> {
    let [version, sha256, size] = answer.split_whitespace().collect::<Vec<_>>().try_into().ok()?;
    let n = number(version)?;
    let size = size.parse().ok().filter(|s| (1..100 << 20).contains(s))?;
    // Written anew, because it becomes part of an address.
    (n > number(now)? && sha256.len() == 64).then(|| Release { version: format!("{}.{}.{}", n[0], n[1], n[2]), sha256: sha256.to_lowercase(), size })
}
fn sha256(data: &[u8]) -> String {
    let mut h = [0u8; 32];
    // SAFETY: a built-in algorithm and an output buffer of its exact size.
    if unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut h) }.is_err() { return String::new(); }
    h.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_newer_release_that_can_be_checked_counts() {
        let sum = sha256(b"abc");
        assert_eq!(sum, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let good = format!("0.10.0 {} 2900000\r\n", sum.to_uppercase());
        assert_eq!(newer(&good, "0.9.9"), Some(Release { version: "0.10.0".into(), sha256: sum.clone(), size: 2_900_000 }));
        for now in ["0.10.0", "0.10.1", "1.0.0"] { assert_eq!(newer(&good, now), None); }
        for bad in [format!("9.0.0/../x {sum} 5"), format!("9.0 {sum} 5"), "9.0.0 abc 5".into(), format!("9.0.0 {sum}"), format!("9.0.0 {sum} 0"), format!("9.0.0 {sum} 999999999"), "Not Found".into(), String::new()] { assert_eq!(newer(&bad, "0.1.0"), None, "{bad}"); }
    }
}
