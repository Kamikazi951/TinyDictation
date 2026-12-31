//! TinyDictation's button for Stream Deck and OpenDeck. The deck program starts this and talks to it over a local
//! socket; a press goes to TinyDictation's own window, which also says what is going on, and the key shows it moving.
#![cfg_attr(not(test), windows_subsystem = "windows")]
use serde_json::{Value, json};
use std::{collections::HashMap, fmt::Write, net::TcpStream, time::{Duration, Instant}};
use tungstenite::{Message, WebSocket, client};

#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, name: *const u16) -> isize;
    fn PostMessageW(window: isize, message: u32, w: usize, l: isize) -> i32;
    fn SendMessageTimeoutW(window: isize, message: u32, w: usize, l: isize, flags: u32, ms: u32, result: *mut usize) -> isize;
}
/// `DECK` in windows/src/main.rs, and what it can be asked.
const DECK: u32 = 0x8000 + 8;
const LOOK: usize = 0;
const DOWN: usize = 1;
const UP: usize = 2;

/// What TinyDictation does now; see `App::deck` there.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Now { #[default] Off, Idle, Listening(f32), Working, Trouble }
fn read(bits: usize) -> Now {
    if bits >> 16 & 1 == 0 { return Now::Off; }
    match bits & 7 { 1 => Now::Listening((bits >> 8 & 255) as f32 / 255.0), 2 => Now::Working, 3 => Now::Trouble, _ => Now::Idle }
}
fn window() -> isize {
    let class: Vec<u16> = "TinyDictation\0".encode_utf16().collect();
    // SAFETY: the name is null-terminated.
    unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) }
}
fn look() -> Now {
    let mut bits = 0;
    // SAFETY: the result is a local, and the call gives up after 200 ms.
    unsafe { let h = window(); if h == 0 || SendMessageTimeoutW(h, DECK, LOOK, 0, 2, 200, &mut bits) == 0 { return Now::Off; } }
    read(bits)
}
/// False when TinyDictation is not running.
fn press(down: bool) -> bool { unsafe { let h = window(); h != 0 && PostMessageW(h, DECK, if down { DOWN } else { UP }, 0) != 0 } }

const FRAME: Duration = Duration::from_millis(100);
/// How long the check mark stays after the text was typed.
const DONE: f32 = 0.9;

/// One moving picture, `t` seconds after this state began. `trail` is the loudness of the last pictures, the newest first. None for the still one of the manifest.
fn picture(now: Now, done: bool, t: f32, trail: [f32; 4]) -> Option<String> {
    const MINT: &str = "#6ee7be";
    const CREAM: &str = "#eeebe3";
    let mut s = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"144\" height=\"144\" viewBox=\"0 0 144 144\"><rect width=\"144\" height=\"144\" fill=\"#1a1a1a\"/>");
    let mut bars = |colour: &str, height: &dyn Fn(f32) -> f32| for i in 0..7 {
        let h = 10.0 + 74.0 * height(i as f32).clamp(0.0, 1.0);
        let _ = write!(s, "<rect x=\"{}\" y=\"{:.1}\" width=\"9\" height=\"{h:.1}\" rx=\"4.5\" fill=\"{colour}\"/>", 16.5 + i as f32 * 17.0, 72.0 - h / 2.0);
    };
    match now {
        Now::Listening(voice) => {
            // Only what was heard moves: the newest in the middle, and in silence a row of still dots.
            let loud = trail[0].max(voice);
            bars(if loud > 0.02 { MINT } else { CREAM }, &|x| { let far = (x - 3.0).abs(); trail[far as usize] * (1.0 - 0.12 * far) * if x as i32 % 2 == 0 { 0.85 } else { 1.0 } });
            let _ = write!(s, "<rect x=\"4\" y=\"4\" width=\"136\" height=\"136\" rx=\"26\" fill=\"none\" stroke=\"{MINT}\" stroke-width=\"{:.1}\" stroke-opacity=\"{:.2}\"/>", 4.0 + 3.0 * voice, 0.35 + 0.65 * voice);
        }
        Now::Working => bars(MINT, &|x| 0.5 * (-(x - (t * 11.0) % 10.0 + 1.5).powi(2) / 2.0).exp()),
        Now::Trouble => { let _ = write!(s, "<rect x=\"66\" y=\"36\" width=\"12\" height=\"46\" rx=\"6\" fill=\"#ffb84d\"/><circle cx=\"72\" cy=\"102\" r=\"7.5\" fill=\"#ffb84d\"/>"); }
        // The check mark draws itself.
        Now::Idle if done && t < DONE => { let _ = write!(s, "<path d=\"M42 75 L64 97 L104 51\" fill=\"none\" stroke=\"{MINT}\" stroke-width=\"12\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-dasharray=\"93\" stroke-dashoffset=\"{:.0}\"/>", 93.0 * (1.0 - (t / 0.25).min(1.0)).powi(2)); }
        _ => return None,
    }
    s += "</svg>";
    // Every character that a data address does not allow as it is.
    let mut out = String::from("data:image/svg+xml,");
    for b in s.bytes() { if b.is_ascii_alphanumeric() || b"-_.~/:=".contains(&b) { out.push(b as char) } else { let _ = write!(out, "%{b:02X}"); } }
    Some(out)
}

/// Until the deck program closes the line.
fn run(mut ws: WebSocket<TcpStream>, hello: Value, press: impl Fn(bool) -> bool, look: impl Fn() -> Now) -> tungstenite::Result<()> {
    ws.send(Message::text(hello.to_string()))?;
    // The keys on the deck, and the picture and title each one has.
    let mut keys: HashMap<String, Option<(Option<String>, &str)>> = HashMap::new();
    let mut trail = [0f32; 4];
    let (mut now, mut done, mut began, mut drawn, mut pressed) = (Now::Off, false, Instant::now(), Instant::now(), None::<Instant>);
    loop {
        // Still, it only asks four times a second whether something began.
        let moving = !matches!(now, Now::Off | Now::Idle) || done || pressed.is_some_and(|p| p.elapsed() < Duration::from_secs(1));
        let pause = if moving { FRAME } else { FRAME * 5 / 2 };
        ws.get_ref().set_read_timeout(Some(pause.saturating_sub(drawn.elapsed()).max(Duration::from_millis(1))))?;
        match ws.read() {
            Ok(Message::Text(t)) => {
                let Ok(m) = serde_json::from_str::<Value>(&t) else { continue };
                let context = m["context"].as_str().unwrap_or_default().to_string();
                match m["event"].as_str().unwrap_or_default() {
                    "willAppear" => { keys.insert(context, None); }
                    "willDisappear" => { keys.remove(&context); }
                    "keyDown" => { pressed = Some(Instant::now()); if !press(true) { ws.send(Message::text(json!({ "event": "showAlert", "context": context }).to_string()))?; } }
                    "keyUp" => { press(false); }
                    _ => {}
                }
            }
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e),
        }
        if keys.is_empty() || drawn.elapsed() < pause && keys.values().all(Option::is_some) { continue; }
        drawn = Instant::now();
        let new = look();
        if std::mem::discriminant(&new) != std::mem::discriminant(&now) { (done, began) = (now == Now::Working && new == Now::Idle, drawn); }
        now = new;
        trail.rotate_right(1);
        trail[0] = if let Now::Listening(voice) = now { voice } else { 0.0 };
        let t = began.elapsed().as_secs_f32();
        done &= t < DONE;
        let face = (picture(now, done, t, trail), if now == Now::Off { "Off" } else { "" });
        for (context, shown) in &mut keys {
            if shown.as_ref() == Some(&face) { continue; }
            let before = shown.replace(face.clone());
            let mut say = |event: &str, payload: Value| ws.send(Message::text(json!({ "event": event, "context": context, "payload": payload }).to_string()));
            // Without a picture the key goes back to its own one.
            if before.as_ref().is_none_or(|b| b.0 != face.0) { say("setImage", face.0.as_ref().map_or(json!({}), |i| json!({ "image": i })))?; }
            if before.is_none_or(|b| b.1 != face.1) { say("setTitle", json!({ "title": face.1 }))?; }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
    let (port, hello) = (arg("-port"), json!({ "event": arg("-registerEvent"), "uuid": arg("-pluginUUID") }));
    let Ok(line) = TcpStream::connect(format!("127.0.0.1:{port}")) else { return };
    if let Ok((ws, _)) = client(format!("ws://127.0.0.1:{port}"), line) { let _ = run(ws, hello, press, look); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, sync::{Arc, Mutex}};
    #[test]
    fn what_the_program_says_is_understood() {
        assert_eq!([0, 1 << 16, 1 << 16 | 255 << 8 | 1, 1 << 16 | 2, 1 << 16 | 3].map(read), [Now::Off, Now::Idle, Now::Listening(1.0), Now::Working, Now::Trouble]);
        let still = |now, done, t| picture(now, done, t, [0.0; 4]);
        assert_eq!((still(Now::Idle, false, 0.0), still(Now::Idle, true, 1.0), still(Now::Off, false, 0.0)), (None, None, None));
        assert_eq!(still(Now::Listening(0.0), false, 0.1), still(Now::Listening(0.0), false, 0.7), "silence is still");
        assert_ne!(picture(Now::Listening(0.5), false, 0.1, [0.5, 0.0, 0.0, 0.0]), picture(Now::Listening(0.5), false, 0.1, [0.5, 0.4, 0.0, 0.0]));
    }
    /// Plays the part of the deck program, with a made-up TinyDictation, so the real one and its microphone are left alone.
    #[test]
    fn it_speaks_with_a_deck() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new((Now::Idle, Vec::new())));
        let (theirs, start) = (state.clone(), Instant::now());
        std::thread::spawn(move || {
            let (ws, _) = client(format!("ws://127.0.0.1:{port}"), TcpStream::connect(("127.0.0.1", port)).unwrap()).unwrap();
            let press = |down| { let mut s = theirs.lock().unwrap(); s.1.push(down); if s.0 == Now::Off { return false; } s.0 = if down { Now::Listening(0.5) } else { Now::Working }; true };
            // A voice that goes up and down.
            let look = || { let s = theirs.lock().unwrap().0; if let Now::Listening(_) = s { Now::Listening(Instant::now().duration_since(start).as_millis() as f32 % 700.0 / 700.0) } else { s } };
            run(ws, json!({ "event": "registerPlugin", "uuid": "x.sdPlugin" }), press, look)
        });
        let mut ws = tungstenite::accept(l.accept().unwrap().0).unwrap();
        ws.get_ref().set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut hear = |say: &str, event: &str| -> Value {
            if !say.is_empty() { ws.send(Message::text(json!({ "event": say, "context": "k", "payload": {} }).to_string())).unwrap(); }
            loop { let v: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap(); if v["event"] == event { return v; } }
        };
        let moving = |v: Value| v["payload"]["image"].as_str().map(|i| i.starts_with("data:image/svg+xml,%3Csvg")).unwrap_or(false);
        assert_eq!(hear("", "registerPlugin")["uuid"], "x.sdPlugin");
        assert_eq!(hear("willAppear", "setImage")["payload"], json!({}));
        let began = Instant::now();
        for i in 0..6 { assert!(moving(hear(if i == 0 { "keyDown" } else { "" }, "setImage"))); }
        assert!((400..1500).contains(&began.elapsed().as_millis()), "about ten pictures a second: {:?}", began.elapsed());
        assert!(moving(hear("keyUp", "setImage")));
        state.lock().unwrap().0 = Now::Idle;
        while moving(hear("", "setImage")) {} // the check mark, and then the still picture again
        state.lock().unwrap().0 = Now::Off;
        assert_eq!(hear("", "setTitle")["payload"]["title"], "Off");
        assert_eq!(hear("keyDown", "showAlert")["context"], "k");
        assert_eq!(state.lock().unwrap().1, [true, false, true]);
    }
    /// With the real program, started as `tinydictation --wav speech.wav`: holds the button, then cancels, so nothing is typed.
    #[test]
    #[ignore]
    fn the_real_program_answers() {
        assert_eq!(look(), Now::Idle);
        assert!(press(true));
        let (mut most, mut still_down) = (0f32, true);
        for _ in 0..25 { std::thread::sleep(FRAME); match look() { Now::Listening(v) => most = most.max(v), _ => still_down = false } }
        unsafe { PostMessageW(window(), 0x312, 2, 0); }
        press(false);
        std::thread::sleep(FRAME * 2);
        assert!(still_down && most > 0.3, "{still_down} {most}");
        assert_eq!(look(), Now::Idle);
    }
    /// Writes one picture of each kind, to look at: cargo test -p tinydictation-deck faces -- --ignored
    #[test]
    #[ignore]
    fn faces() {
        let all = [(Now::Listening(0.0), false), (Now::Listening(0.5), false), (Now::Listening(1.0), false), (Now::Working, false), (Now::Idle, true), (Now::Trouble, false)];
        let html: String = all.iter().flat_map(|(n, d)| [0.1, 0.3, 0.6].map(|t| format!("<img width=100 src=\"{}\"> ", picture(*n, *d, t, if let Now::Listening(v) = n { [*v, v * 0.6, v * t, v * 0.3] } else { [0.0; 4] }).unwrap()))).collect();
        std::fs::write(std::env::var("OUT").unwrap(), format!("<body style='background:#444;width:330px'>{html}")).unwrap();
    }
}
