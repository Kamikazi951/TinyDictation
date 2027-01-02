//! Plays a recording into the recognizer at real speed and says how fast it was.
//! bench <16 kHz mono wav> [language] [threads] [--print] [--words=Claude Code,GitHub]
use dictation_core::{Dictation, RATE, Update, langs, load, read_wav};
use std::{path::Path, time::{Duration, Instant}};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show = args.iter().any(|a| a == "--print");
    let audio = read_wav(args[0].as_ref()).unwrap();
    let t = Instant::now();
    let lang = args.get(1).map_or("ar-MA", |s| s);
    let mut m = load(&Path::new("models").join(langs::find(lang).unwrap().model.name), "models/silero_vad.onnx".as_ref()).unwrap();
    println!("load          {:>6.0} ms", t.elapsed().as_secs_f64() * 1e3);
    if let Some(n) = args.get(2).and_then(|n| n.parse().ok()) { m.set_threads(n); }
    let words: Vec<String> = args.iter().filter_map(|a| a.strip_prefix("--words=")).flat_map(|w| w.split(',')).map(Into::into).collect();
    let mut d = Dictation::new(&m, lang, &words).unwrap();
    let (start, mut busy, mut worst, mut first) = (Instant::now(), Duration::ZERO, Duration::ZERO, None);
    for (i, x) in audio.chunks(RATE / 50).enumerate() {
        std::thread::sleep((start + Duration::from_millis(20 * (i as u64 + 1))).saturating_duration_since(Instant::now()));
        let t = Instant::now();
        if let Some(Update::Live { sure, unsure }) = d.push(x).unwrap() {
            if !(sure.is_empty() && unsure.is_empty()) { first.get_or_insert(start.elapsed()); }
            if show { println!("{:>6.2} {sure}|{unsure}", start.elapsed().as_secs_f64()); }
        }
        busy += t.elapsed();
        worst = worst.max(t.elapsed());
    }
    let t = Instant::now();
    let text = d.finish();
    let voice = audio.iter().position(|s| s.abs() > 0.02).unwrap_or(0) as f64 / RATE as f64;
    println!("first word    {:>6.0} ms after the first sound", (first.unwrap_or_default().as_secs_f64() - voice) * 1e3);
    println!("longest step  {:>6.0} ms", worst.as_secs_f64() * 1e3);
    println!("final text    {:>6.0} ms after the end", t.elapsed().as_secs_f64() * 1e3);
    println!("busy          {:>6.1} % of the time ({:.1} s of audio)", busy.as_secs_f64() / (audio.len() as f64 / RATE as f64) * 100.0, audio.len() as f64 / RATE as f64);
    println!("text: {text}");
    if args.iter().any(|a| a == "--wait") { println!("pid {}", std::process::id()); std::thread::sleep(Duration::from_secs(8)); }
}
