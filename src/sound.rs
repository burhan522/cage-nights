//! Crowd, blows and voices, recorded, mixed here and handed to PengVIn as one stream. Nothing of the game's own
//! audio is touched, and nobody else's clip slots are used.
use crate::logic::rng::Rng;
use pengvin_mod::audio::Audio;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const RATE: u32 = 48_000;
/// Longest voice file that is played.
pub const MAX_LINE: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fx {
    Bell,
    Cheer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub crowd: f32,
    pub voice: f32,
    pub blows: f32,
}

struct Playing {
    data: Arc<Vec<f32>>,
    at: usize,
    gain: f32,
    pan: f32,
}

pub struct Mixer {
    pub levels: Levels,
    pub on: bool,
    /// The game is paused: everything stands still and goes on from there.
    pub held: bool,
    voice: Option<Playing>,
    voice_out: f32,
    fx: Vec<Playing>,
    bank: HashMap<u8, Arc<Vec<f32>>>,
    rng: Rng,
    crowd: Arc<Vec<f32>>,
    /// The cheer that runs: where, and how loud. One at a time, whole, never as a loop.
    cheer: Option<(usize, f32)>,
    rest: usize,
    /// 1 at the cage, 0 far away.
    pub near: f32,
    duck: f32,
}

/// Recordings made for the first Cage Nights.
fn recorded(fx: Fx) -> Vec<f32> {
    let raw: &[u8] = match fx {
        Fx::Bell => include_bytes!("../sounds/bell.wav"),
        Fx::Cheer => include_bytes!("../sounds/crowd.wav"),
    };
    let mut data = wav(raw).unwrap_or_default();
    // No click at the end.
    let n = data.len();
    let tail = (RATE as usize / 4).min(n);
    for (k, v) in data[n - tail..].iter_mut().enumerate() {
        *v *= 1.0 - k as f32 / tail as f32;
    }
    data
}

/// Voices against everything else.
const VOICE: f32 = 0.3;
/// The crowd is quiet at least this long after it cheered.
const BREATH: usize = RATE as usize * 3;

impl Mixer {
    pub fn new() -> Self {
        Self {
            levels: Levels { crowd: 0.6, voice: 1.0, blows: 0.9 },
            on: false, held: false, voice: None, voice_out: 1.0, fx: Vec::new(), bank: HashMap::new(), rng: Rng::new(5),
            crowd: Arc::new(recorded(Fx::Cheer)), cheer: None, rest: 0, near: 1.0, duck: 1.0,
        }
    }

    pub fn play(&mut self, fx: Fx, gain: f32) {
        let data = self.bank.entry(fx as u8).or_insert_with(|| Arc::new(recorded(fx))).clone();
        if self.fx.len() >= 12 {
            self.fx.remove(0);
        }
        let pan = self.rng.range(-0.25, 0.25);
        self.fx.push(Playing { data, at: 0, gain: gain.clamp(0.0, 1.5), pan });
    }

    pub fn speak(&mut self, data: Arc<Vec<f32>>) {
        self.voice = Some(Playing { data, at: 0, gain: 1.0, pan: 0.0 });
        self.voice_out = 1.0;
    }

    /// Ends the voice within a few hundredths of a second, without a click.
    pub fn hush(&mut self) {
        self.voice_out = self.voice_out.min(0.999);
    }

    /// The crowd cheers, unless it still does or has just done.
    pub fn stir(&mut self, amount: f32) {
        if self.on && self.cheer.is_none() && self.rest == 0 {
            self.cheer = Some((0, amount.clamp(0.0, 1.0)));
        }
    }

    /// Interleaved stereo.
    pub fn render(&mut self, frames: usize, out: &mut Vec<f32>) {
        out.clear();
        out.reserve(frames * 2);
        for _ in 0..frames {
            let talking = self.voice.is_some();
            self.duck += (if talking { 0.45 } else { 1.0 } - self.duck) * 0.0004;
            let mut s = [0.0f32; 2];
            self.rest = self.rest.saturating_sub(1);
            if let Some((at, gain)) = self.cheer {
                let n = self.crowd.len();
                // In and out without a click.
                let edge = (at.min(n.saturating_sub(at)) as f32 / 4800.0).min(1.0);
                let v = self.crowd.get(at).copied().unwrap_or(0.0) * edge * gain * self.levels.crowd * self.duck * self.near;
                s = [v, v];
                self.cheer = (at + 1 < n).then_some((at + 1, gain));
                if self.cheer.is_none() {
                    self.rest = BREATH;
                }
            }
            for p in &mut self.fx {
                let v = p.data.get(p.at).copied().unwrap_or(0.0) * p.gain * self.levels.blows;
                p.at += 1;
                s[0] += v * (1.0 - p.pan);
                s[1] += v * (1.0 + p.pan);
            }
            self.fx.retain(|p| p.at < p.data.len());
            if let Some(p) = self.voice.as_mut() {
                if self.voice_out < 1.0 {
                    self.voice_out -= 0.0007;
                }
                let v = p.data.get(p.at).copied().unwrap_or(0.0) * p.gain * VOICE * self.levels.voice * self.voice_out.max(0.0);
                p.at += 1;
                s[0] += v;
                s[1] += v;
                if p.at >= p.data.len() || self.voice_out <= 0.0 {
                    self.voice = None;
                }
            }
            for v in s {
                // Soft limit: never above full scale, whatever comes together.
                out.push(if v.is_finite() { v.tanh() } else { 0.0 });
            }
        }
    }
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}

/// Reads a 16-bit mono WAV and brings it to the mixer's rate.
pub fn wav(raw: &[u8]) -> Result<Vec<f32>, &'static str> {
    if raw.len() < 44 || &raw[..4] != b"RIFF" || &raw[8..12] != b"WAVE" {
        return Err("no WAV file");
    }
    let u32_at = |at: usize| raw.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let u16_at = |at: usize| raw.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let mut at = 12;
    let mut rate = 0;
    while let (Some(id), Some(len)) = (raw.get(at..at + 4), u32_at(at + 4)) {
        let body = at + 8;
        if id == b"fmt " {
            if (u16_at(body), u16_at(body + 2), u16_at(body + 14)) != (Some(1), Some(1), Some(16)) {
                return Err("not 16-bit mono");
            }
            rate = u32_at(body + 4).unwrap_or(0);
        }
        if id == b"data" {
            if !(8_000..=RATE).contains(&rate) {
                return Err("odd sample rate");
            }
            let end = body.saturating_add(len as usize).min(raw.len());
            let pcm: Vec<f32> = raw[body.min(end)..end].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0).collect();
            if pcm.is_empty() {
                return Err("empty");
            }
            if pcm.len() as f32 / rate as f32 > MAX_LINE + 0.05 {
                return Err("longer than five seconds");
            }
            let step = rate as f64 / RATE as f64;
            let n = (pcm.len() as f64 / step) as usize;
            return Ok((0..n)
                .map(|k| {
                    let x = k as f64 * step;
                    let a = pcm[x as usize];
                    let b = pcm.get(x as usize + 1).copied().unwrap_or(a);
                    a + (b - a) * x.fract() as f32
                })
                .collect());
        }
        at = body.saturating_add(len as usize).saturating_add(len as usize & 1);
    }
    Err("no sound inside")
}

struct Shared {
    mixer: Mutex<Mixer>,
    voices: Mutex<HashMap<String, PathBuf>>,
    beat: Mutex<Instant>,
    quit: AtomicBool,
    /// Bad files and trouble with the stream, for the log.
    notes: Mutex<Vec<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Sound {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Sound {
    pub fn start(audio: Option<Audio>, dir: &Path) -> Self {
        let shared = Arc::new(Shared {
            mixer: Mutex::new(Mixer::new()),
            voices: Mutex::new(HashMap::new()),
            beat: Mutex::new(Instant::now()),
            quit: AtomicBool::new(false),
            notes: Mutex::new(Vec::new()),
        });
        load(&shared, dir);
        let s = shared.clone();
        let worker = audio.and_then(|a| std::thread::Builder::new().name("cage-sound".into()).spawn(move || work(a, &s)).ok());
        Self { shared, worker: Mutex::new(worker) }
    }

    pub fn mix<R>(&self, run: impl FnOnce(&mut Mixer) -> R) -> R {
        run(&mut lock(&self.shared.mixer))
    }

    /// Length of the recording that starts now, `None` when there is none.
    pub fn say(&self, id: &str) -> Option<f32> {
        let path = lock(&self.shared.voices).get(id).cloned()?;
        // A few hundred kilobytes from the disk's cache: read now, so nothing large stays in memory.
        let data = match std::fs::read(&path).map_err(|_| "unreadable").and_then(|raw| wav(&raw)) {
            Ok(data) => Arc::new(data),
            Err(why) => {
                lock(&self.shared.voices).remove(id);
                lock(&self.shared.notes).push(format!("voice file {id}: {why}"));
                return None;
            }
        };
        let length = data.len() as f32 / RATE as f32;
        self.mix(|m| m.speak(data));
        Some(length)
    }

    /// Called every frame: when the game stops, for the pause menu too, so does the sound.
    pub fn alive(&self) {
        *lock(&self.shared.beat) = Instant::now();
    }

    pub fn notes(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.shared.notes))
    }

    pub fn stop(&self) {
        self.shared.quit.store(true, Ordering::Relaxed);
        if let Some(w) = lock(&self.worker).take() {
            let _ = w.join();
        }
    }
}

fn load(shared: &Shared, dir: &Path) {
    let mut voices = lock(&shared.voices);
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "wav") {
            voices.insert(path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), path);
        }
    }
    lock(&shared.notes).push(format!("{} voice files", voices.len()));
}

/// Frames made at a time.
const CHUNK: usize = RATE as usize / 100;
/// Frames kept ready: a tenth of a second. PengVIn counts in frames and holds two tenths.
const AHEAD: usize = RATE as usize / 10;

/// Hands sound over without losing any: what PengVIn does not take now is offered again before anything new is made.
#[derive(Default)]
struct Feed {
    rest: Vec<f32>,
    at: usize,
}

impl Feed {
    fn fill(&mut self, queued: impl Fn() -> usize, mut write: impl FnMut(&[f32]) -> usize, mut make: impl FnMut(&mut Vec<f32>)) {
        for _ in 0..32 {
            if self.at >= self.rest.len() {
                if queued() >= AHEAD {
                    return;
                }
                make(&mut self.rest);
                self.at = 0;
            }
            let taken = write(&self.rest[self.at..]);
            if taken == 0 {
                return;
            }
            self.at += taken;
        }
    }
}

fn work(audio: Audio, shared: &Shared) {
    let mut stream = None;
    let mut feed = Feed::default();
    let mut idle = 0;
    let mut failed = false;
    while !shared.quit.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(8));
        let held = lock(&shared.beat).elapsed() > Duration::from_millis(400);
        let wanted = !held && {
            let m = lock(&shared.mixer);
            !m.held && (m.cheer.is_some() || m.voice.is_some() || !m.fx.is_empty())
        };
        if !wanted {
            // Close a stream nobody needs, so the mod costs nothing between fights.
            idle += 1;
            if idle > 250 && let Some(h) = stream.take() {
                audio.stream_close(h);
            }
            continue;
        }
        idle = 0;
        if stream.is_none() {
            stream = audio.stream_open(RATE, 2, 1.0);
            if stream.is_none() {
                if !failed {
                    failed = true;
                    lock(&shared.notes).push("the sound stream did not open".into());
                }
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        }
        let Some(h) = stream else { continue };
        feed.fill(|| audio.stream_queued(h), |s| audio.stream_write(h, s), |out| lock(&shared.mixer).render(CHUNK, out));
    }
    if let Some(h) = stream {
        audio.stream_close(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn file(rate: u32, samples: &[i16]) -> Vec<u8> {
        let mut o = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        o.extend(rate.to_le_bytes());
        o.extend((rate * 2).to_le_bytes());
        o.extend([2, 0, 16, 0]);
        o.extend(b"data");
        o.extend((samples.len() as u32 * 2).to_le_bytes());
        o.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        o
    }

    /// PengVIn's buffer as it is: a fifth of a second, takes what fits and drops the rest. Played at 48 kHz, a voice has to
    /// come out whole and at its own speed.
    #[test]
    fn nothing_is_lost_on_the_way_out() {
        for room in [RATE as usize / 5, 700] {
            let ring = std::cell::RefCell::new(std::collections::VecDeque::new());
            let (mut feed, mut next, mut heard) = (Feed::default(), 0u32, Vec::new());
            for _ in 0..500 {
                feed.fill(
                    || ring.borrow().len() / 2,
                    |s| {
                        let n = (room - ring.borrow().len() / 2).min(s.len() / 2) * 2;
                        ring.borrow_mut().extend(s[..n].iter().copied());
                        n
                    },
                    |out| {
                        out.clear();
                        for _ in 0..CHUNK {
                            out.extend([next as f32; 2]);
                            next += 1;
                        }
                    },
                );
                // Eight milliseconds are played.
                for _ in 0..384 {
                    let mut r = ring.borrow_mut();
                    let (a, b) = (r.pop_front(), r.pop_front());
                    assert_eq!(a, b);
                    heard.push(a.expect("a gap"));
                }
            }
            assert!(heard.iter().enumerate().all(|(k, v)| *v == k as f32), "pieces are missing");
            assert!(next as usize <= heard.len() + AHEAD + 2 * CHUNK, "made faster than played");
        }
    }

    #[test]
    fn everything_at_once_stays_in_range() {
        let mut m = Mixer::new();
        m.on = true;
        m.levels = Levels { crowd: 1.0, voice: 1.0, blows: 1.0 };
        let mut out = Vec::new();
        let mut power = 0.0;
        for k in 0..200 {
            for fx in [Fx::Bell, Fx::Cheer] {
                if k % 7 == fx as usize % 7 {
                    m.play(fx, 1.5);
                }
            }
            if k == 50 {
                m.speak(Arc::new(vec![1.0; 48_000]));
            }
            m.stir(0.1);
            m.render(960, &mut out);
            assert_eq!(out.len(), 1920);
            assert!(out.iter().all(|v| v.abs() <= 1.0));
            power += out.iter().map(|v| v * v).sum::<f32>() / 1920.0;
        }
        assert!(power / 200.0 > 0.001, "silent");
        assert!(m.fx.len() <= 12);
    }

    #[test]
    fn off_means_silence_and_a_cut_voice_ends_softly() {
        let mut m = Mixer::new();
        let mut out = Vec::new();
        m.render(480, &mut out);
        assert!(out.iter().all(|v| *v == 0.0));
        m.speak(Arc::new(vec![0.5; 48_000]));
        m.render(480, &mut out);
        m.hush();
        m.render(4800, &mut out);
        assert!(m.voice.is_none());
        assert!(out.windows(4).all(|w| (w[0] - w[2]).abs() < 0.01));
    }

    #[test]
    fn wav_files_good_and_bad() {
        let good = wav(&file(24_000, &[8192; 2400])).unwrap();
        assert_eq!(good.len(), 4800);
        assert!((good[100] - 0.25).abs() < 1e-3);
        assert!(wav(&file(24_000, &vec![0; 24_000 * 6])).is_err(), "six seconds");
        assert!(wav(&file(24_000, &[])).is_err());
        assert!(wav(&file(3, &[1, 2])).is_err());
        let whole = file(24_000, &[1; 50]);
        for n in 0..whole.len() {
            let _ = wav(&whole[..n]);
        }
        let mut long = whole.clone();
        long[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        let _ = wav(&long);
        assert!(wav(b"nonsense").is_err());
    }

    #[test]
    fn voices_come_from_the_folder_and_bad_files_are_told() {
        let dir = std::env::temp_dir().join(format!("cage2-voices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a_swing_1.wav"), file(32_000, &[100; 16_000])).unwrap();
        std::fs::write(dir.join("a_swing_2.wav"), b"broken").unwrap();
        let s = Sound::start(None, &dir);
        assert!((s.say("a_swing_1").unwrap() - 0.5).abs() < 0.01);
        assert_eq!(s.say("a_swing_2"), None);
        assert_eq!(s.say("a_swing_3"), None);
        assert_eq!(s.notes().len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_folder_is_no_problem() {
        let s = Sound::start(None, Path::new("/nowhere"));
        assert_eq!(s.say("x"), None);
        s.alive();
        s.stop();
    }
}
