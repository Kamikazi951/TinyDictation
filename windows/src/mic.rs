//! The microphone, open only while the user dictates.
use dictation_core::{RATE, Voice};
use std::{cell::Cell, collections::VecDeque, path::PathBuf, sync::{Arc, atomic::{AtomicU8, AtomicU32, Ordering::Relaxed}}, time::{Duration, Instant}};
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat, initialize_mta};

const RUN: u8 = 0;
const FINISH: u8 = 1;
const CANCEL: u8 = 2;
/// Listening goes on this long after the key is up: people let go while they still say the last word.
const TAIL: Duration = Duration::from_millis(200);

pub struct Mic { state: Arc<AtomicU8>, level: Arc<AtomicU32> }

impl Mic {
    /// `gone` is called, on another thread, when no more sound can be had, with whether there was any. `id` is the microphone to use, empty for the default one. `wav` plays a recording in place of the microphone, for tests.
    pub fn start(voice: Voice, id: String, wav: Option<PathBuf>, gone: impl FnOnce(bool) + Send + 'static) -> Mic {
        let m = Mic { state: Arc::default(), level: Arc::new(AtomicU32::new(f32::NAN.to_bits())) };
        let (state, level) = (m.state.clone(), m.level.clone());
        std::thread::spawn(move || {
            let heard = Cell::new(false);
            let got = |a: Vec<f32>| {
                heard.set(true);
                level.store(a.iter().fold(0f32, |m, s| m.max(s.abs())).to_bits(), Relaxed);
                voice.audio(a);
            };
            let result = match wav {
                Some(p) => play(p, &state, got),
                // A microphone that went away in the middle: the one that Windows uses now may still hear them.
                None => listen(&id, &state, got).or_else(|e| { if !heard.get() || state.load(Relaxed) != RUN { return Err(e); } std::thread::sleep(TAIL); listen("", &state, got) }),
            };
            // If not, that ends the dictation, and what was said is kept.
            if result.is_err() && state.load(Relaxed) == RUN { if heard.get() { voice.finish() } else { voice.cancel() } gone(heard.get()); return; }
            while state.load(Relaxed) == RUN { std::thread::sleep(Duration::from_millis(20)); }
            if state.load(Relaxed) == CANCEL { voice.cancel() } else { voice.finish() }
        });
        m
    }
    /// The loudest sample of the last moment, 0 to 1. None until the microphone is really open.
    pub fn level(&self) -> Option<f32> { Some(f32::from_bits(self.level.load(Relaxed))).filter(|l| !l.is_nan()) }
    pub fn finish(&self) { let _ = self.state.compare_exchange(RUN, FINISH, Relaxed, Relaxed); }
    pub fn cancel(&self) { self.state.store(CANCEL, Relaxed); }
}
impl Drop for Mic { fn drop(&mut self) { let _ = self.state.compare_exchange(RUN, CANCEL, Relaxed, Relaxed); } }

/// Whether to go on; `since` remembers when the key went up.
fn going(state: &AtomicU8, since: &mut Option<Instant>) -> bool {
    match state.load(Relaxed) { RUN => true, FINISH => since.get_or_insert_with(Instant::now).elapsed() < TAIL, _ => false }
}

/// The microphones that are there now: what Windows calls them, and their names for people.
pub fn list() -> Vec<(String, String)> {
    let look = || -> Result<Vec<_>, Box<dyn std::error::Error>> {
        let _ = initialize_mta().ok();
        let all = DeviceEnumerator::new()?.get_device_collection(Direction::Capture)?;
        Ok((0..all.get_nbr_devices()?).filter_map(|i| { let d = all.get_device_at_index(i).ok()?; Some((d.get_id().ok()?, d.get_friendlyname().ok()?)) }).collect())
    };
    std::thread::spawn(move || look().unwrap_or_default()).join().unwrap_or_default()
}

fn listen(id: &str, state: &AtomicU8, got: impl Fn(Vec<f32>)) -> Result<(), Box<dyn std::error::Error>> {
    let _ = initialize_mta().ok();
    let all = DeviceEnumerator::new()?;
    // The chosen one may be unplugged: then the default one is better than none.
    let chosen = if id.is_empty() { None } else { all.get_device(id).ok().and_then(|d| d.get_iaudioclient().ok()) };
    let mut c = match chosen { Some(c) => c, None => all.get_default_device(Direction::Capture)?.get_iaudioclient()? };
    // Room for 200 ms, so a busy PC drops no sound. Windows converts whatever the microphone has to what the recognizer wants.
    c.initialize_client(&WaveFormat::new(32, 32, SampleType::Float, RATE, 1, None), Direction::Capture, StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 2_000_000 }, None)?;
    let (ready, capture) = (c.set_get_eventhandle()?, c.get_audiocaptureclient()?);
    c.start_stream()?;
    let (mut raw, mut since, mut sound) = (VecDeque::new(), None, Instant::now());
    while going(state, &mut since) {
        let _ = ready.wait_for_event(20);
        while capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            let info = capture.read_from_device_to_deque(&mut raw)?;
            got(raw.make_contiguous().chunks_exact(4).map(|b| if info.flags.silent { 0.0 } else { f32::from_le_bytes([b[0], b[1], b[2], b[3]]) }).collect());
            raw.clear();
            sound = Instant::now();
        }
        // Some headsets need seconds to wake up.
        if sound.elapsed() > Duration::from_secs(8) { return Err("no audio from the microphone".into()); }
    }
    c.stop_stream()?;
    Ok(())
}

fn play(path: PathBuf, state: &AtomicU8, got: impl Fn(Vec<f32>)) -> Result<(), Box<dyn std::error::Error>> {
    let (audio, start, mut since) = (dictation_core::read_wav(&path)?, Instant::now(), None);
    for (i, a) in audio.chunks(RATE / 50).enumerate() {
        std::thread::sleep((start + Duration::from_millis(20 * i as u64)).saturating_duration_since(Instant::now()));
        if !going(state, &mut since) { break; }
        got(a.to_vec());
    }
    Ok(())
}
