//! Cage Nights: illegal cage fights after dark, for GTA VI under PengVIn.
//!
//! PengVIn loads this library, VISE calls it once per script tick. People, fences and money can only be ordered from
//! there, so the whole evening runs in that tick. The screen and the keys live on other threads and meet it in `Shared`.
pub mod commands;
pub mod game;
pub mod hud;
pub mod lang;
pub mod logic;
pub mod maker;
mod tuner;
pub mod places;
pub mod show;
pub mod sound;
pub mod stage;
#[cfg(test)]
mod fake;
mod record;

use game::{Backend, Game, Made, Order};
use pengvin_mod::config::{Config, ConfigId};
use pengvin_mod::input::{
    PadVendor,
    PAD_A, PAD_B, PAD_DPAD_DOWN, PAD_DPAD_LEFT, PAD_DPAD_RIGHT, PAD_DPAD_UP, PAD_LEFT_SHOULDER, PAD_LEFT_THUMB, PAD_RIGHT_SHOULDER, PAD_RIGHT_THUMB, Pad, VK_BACK, VK_DOWN, VK_E, VK_ESCAPE, VK_Q, VK_RETURN, VK_S, VK_UP, VK_W,
};
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, LogLevel, NativeMod, declare_mod};
use show::{Hud, Input, Press, Settings, Show, Wants};
use sound::Sound;
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use vise_bridge::ViseBridgeMod;

const NAME: &str = "Cage Nights";

#[repr(C)]
#[derive(Clone, Copy)]
struct Text {
    data: *const u8,
    len: usize,
}

impl Text {
    const fn new(s: &'static str) -> Self {
        Self { data: s.as_ptr(), len: s.len() }
    }
}

type TickFn = unsafe extern "C" fn(*mut c_void, f64);

/// The beginning of `vise_host_api_v1` from VISE's public header, up to the last entry used here.
#[repr(C)]
struct ViseHost {
    size: u32,
    major: u16,
    minor: u16,
    ctx: *mut c_void,
    log: usize,
    register_tick: Option<unsafe extern "C" fn(*mut c_void, TickFn, *mut c_void, *mut u64) -> i32>,
    unregister_tick: Option<unsafe extern "C" fn(*mut c_void, u64) -> i32>,
    query_capability: usize,
    register_ui: usize,
    unregister_ui: usize,
    invoke_native: Option<unsafe extern "C" fn(*mut c_void, u64, *mut Call) -> i32>,
}

/// `vise_native_ctx_v1`.
#[repr(C)]
struct Call {
    size: u32,
    args_len: u32,
    returns_len: u32,
    flags: u32,
    args: [u64; 32],
    returns: [u64; 4],
}

/// `vise_plugin_info_v1`.
#[repr(C)]
struct Info {
    size: u32,
    major: u16,
    minor: u16,
    name: Text,
    version: Text,
    author: Text,
}

const VISE_OK: i32 = 0;
const VISE_FAILED: i32 = 1;

struct Vise {
    host: *const ViseHost,
    maker: maker::Maker,
    tuner: tuner::Tuner,
}

impl Backend for Vise {
    fn call(&mut self, cmd: &'static commands::Cmd, args: &[u64]) -> Option<[u64; 4]> {
        // SAFETY: VISE keeps its table alive from init to shutdown, and this runs only in its tick.
        let host = unsafe { &*self.host };
        let invoke = host.invoke_native?;
        let mut call = Call { size: size_of::<Call>() as u32, args_len: args.len() as u32, returns_len: 0, flags: 0, args: [0; 32], returns: [0; 4] };
        call.args.get_mut(..args.len())?.copy_from_slice(args);
        // SAFETY: the structure matches VISE's header; the values were checked in `game`.
        let ok = unsafe { invoke(host.ctx, cmd.hash, &raw mut call) } == VISE_OK;
        ok.then_some(call.returns)
    }

    fn order(&mut self, model: u64, at: [u64; 2]) -> Order {
        // SAFETY: as in `call`.
        let host = unsafe { &*self.host };
        let Some(invoke) = host.invoke_native else { return Order::No };
        let ctx = host.ctx;
        self.maker.order(|token| {
            let cmd = &commands::CREATE_OBJECT_NO_OFFSET;
            // Ours alone, kept by the script, does not move: the cells VISE sends as well.
            let args = [model, at[0], at[1], 0, 1, 0, 0, 0, 0, 0, token as u64];
            let mut call = Call { size: size_of::<Call>() as u32, args_len: args.len() as u32, returns_len: 0, flags: 0, args: [0; 32], returns: [0; 4] };
            call.args[..args.len()].copy_from_slice(&args);
            // SAFETY: as in `call`.
            (unsafe { invoke(ctx, cmd.hash, &raw mut call) } == VISE_OK).then_some(call.returns[0])
        })
    }

    fn look(&mut self, ticket: u64) -> Made {
        self.maker.look(ticket)
    }

    fn tune(&mut self, who: [u64; 2], station: u32) -> &'static str {
        self.tuner.set(who, station)
    }
}

/// The evening, which only the script tick touches.
struct Evening(Show);

// SAFETY: it is created, used and dropped behind `Shared::show`, and its commands run only in VISE's tick.
unsafe impl Send for Evening {}

#[derive(Clone, Copy, Default)]
struct Ids {
    language: Option<ConfigId>,
    any_hour: Option<ConfigId>,
    voices: Option<ConfigId>,
    subtitles: Option<ConfigId>,
    punch: Option<ConfigId>,
    voice: Option<ConfigId>,
    crowd: Option<ConfigId>,
    blows: Option<ConfigId>,
}

struct Shared {
    host: Host,
    config: Config,
    sound: Arc<Sound>,
    show: Mutex<Option<Evening>>,
    hud: Mutex<(Hud, Instant)>,
    input: Mutex<Input>,
    ids: Mutex<Ids>,
    /// `Wants` as a number, for the key listeners.
    wants: AtomicU32,
    pad: AtomicU32,
    /// 0 the keyboard, 1 an Xbox pad, 2 a PlayStation pad.
    touched: AtomicU32,
    ticks: AtomicU64,
    off: AtomicBool,
    vise: Mutex<Option<(usize, u64)>>,
    data: PathBuf,
}

/// In the chosen language, for what PengVIn draws itself.
fn own(text: &str) -> String {
    hud::bare(lang::t(text))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// VISE's entry has no pointer of ours to hand over, so the running instance is kept here.
static CURRENT: Mutex<Option<Arc<Shared>>> = Mutex::new(None);

impl Shared {
    fn log(&self, text: &str) {
        self.host.log(LogLevel::Info, text);
    }

    fn settings(&self) -> Settings {
        let ids = *lock(&self.ids);
        if let Some(i) = ids.language {
            lang::set(self.config.get_choice(i) as usize);
        }
        let d = Settings::default();
        let on = |id: Option<ConfigId>, or: bool| id.map_or(or, |i| self.config.get_bool(i));
        let level = |id: Option<ConfigId>, or: f32| id.map_or(or, |i| (self.config.get_int(i) as f32 / 100.0).clamp(0.0, 1.0));
        Settings {
            any_hour: on(ids.any_hour, d.any_hour),
            voices: on(ids.voices, d.voices),
            subtitles: on(ids.subtitles, d.subtitles),
            hurt: ids.punch.map_or(1.0, |i| [0.65, 1.0, 1.35][self.config.get_choice(i).min(2) as usize]),
            levels: sound::Levels {
                crowd: level(ids.crowd, d.levels.crowd),
                voice: level(ids.voice, d.levels.voice),
                blows: level(ids.blows, d.levels.blows),
            },
        }
    }

    fn tick(&self, dt: f64) {
        if self.off.load(Ordering::Relaxed) {
            return;
        }
        if self.ticks.fetch_add(1, Ordering::Relaxed) == 0 {
            self.log("the first script tick has arrived");
        }
        let mut show = lock(&self.show);
        let Some(show) = show.as_mut() else { return };
        let input = std::mem::take(&mut *lock(&self.input));
        let set = self.settings();
        let run = catch_unwind(AssertUnwindSafe(|| show.0.tick(dt as f32, &input, &set)));
        if run.is_err() {
            // Something unforeseen: give everything back and stay quiet until the next start.
            self.off.store(true, Ordering::Relaxed);
            self.host.log(LogLevel::Error, "an error in the evening, everything is taken down and the mod stops");
            let _ = catch_unwind(AssertUnwindSafe(|| show.0.close()));
            show.0.hud = Hud::default();
            self.host.toast(&own("Cage Nights stopped. Your money goes back, see its log."), 6000);
        }
        if show.0.boxing() {
            record::keep_clean();
        }
        let kept = record::take_count();
        if kept > 0 {
            self.log(&format!("{kept} entries kept out of the criminal profile"));
        }
        let time = show.0.time();
        for line in show.0.log.drain(..) {
            self.log(&format!("{time:.1}  {line}"));
        }
        // In the pause menu nothing is drawn and no key is taken.
        let hud = if show.0.held { Hud::default() } else { show.0.hud.clone() };
        let wants = match hud.wants {
            Wants::Nothing => 0,
            Wants::Use => 1,
            Wants::Menu => 2,
            Wants::Both => 3,
        };
        self.wants.store(wants, Ordering::Relaxed);
        *lock(&self.hud) = (hud, Instant::now());
    }

    fn stop(&self) {
        self.off.store(true, Ordering::Relaxed);
        self.wants.store(0, Ordering::Relaxed);
        if let Some(mut show) = lock(&self.show).take() {
            let _ = catch_unwind(AssertUnwindSafe(|| show.0.close()));
            for line in show.0.log.drain(..) {
                self.log(&line);
            }
        }
        lock(&self.hud).0 = Hud::default();
    }

    fn press(&self, p: Press) {
        let mut input = lock(&self.input);
        if input.presses.len() < 16 {
            input.presses.push(p);
        }
    }

    /// The game still runs and has a picture: nothing is taken or drawn in the pause menu.
    fn live(&self) -> bool {
        lock(&self.hud).1.elapsed().as_millis() < 400
    }
}

unsafe extern "C" fn vise_tick(_user: *mut c_void, dt: f64) {
    let shared = lock(&CURRENT).clone();
    if let Some(s) = shared {
        s.tick(dt);
    }
}

unsafe extern "C" fn vise_init(host: *const c_void, info: *mut c_void) -> i32 {
    let run = || {
        let shared = lock(&CURRENT).clone()?;
        let host = host.cast::<ViseHost>();
        // SAFETY: VISE hands over its own table and an info structure to fill, both valid for this call.
        let api = unsafe { host.as_ref() }?;
        if (api.size as usize) < size_of::<ViseHost>() || api.major != 1 || api.minor < 1 || api.invoke_native.is_none() {
            shared.host.log(LogLevel::Error, &format!("this VISE does not fit: ABI {}.{}, size {}", api.major, api.minor, api.size));
            return None;
        }
        if let Some(info) = unsafe { info.cast::<Info>().as_mut() } {
            info.size = size_of::<Info>() as u32;
            (info.major, info.minor) = (1, 1);
            info.name = Text::new("cage-nights");
            info.version = Text::new(env!("CARGO_PKG_VERSION"));
            info.author = Text::new("burhan522");
        }
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let game = Game::new(Box::new(Vise { host, maker: maker::Maker::new(shared.host), tuner: tuner::Tuner::new(shared.host) }));
        *lock(&shared.show) = Some(Evening(Show::new(game, shared.sound.clone(), shared.data.clone(), seed)));
        let mut handle = 0;
        // SAFETY: the function and its argument stay valid until `vise_shutdown`.
        let status = unsafe { api.register_tick?(api.ctx, vise_tick, std::ptr::null_mut(), &raw mut handle) };
        if status != VISE_OK {
            shared.host.log(LogLevel::Error, &format!("VISE gave no tick, status {status}"));
            *lock(&shared.show) = None;
            return None;
        }
        *lock(&shared.vise) = Some((host as usize, handle));
        shared.log(&format!("connected to VISE, ABI {}.{}", api.major, api.minor));
        Some(())
    };
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok(Some(())) => VISE_OK,
        _ => VISE_FAILED,
    }
}

fn unhook(shared: &Shared) {
    if let Some((host, handle)) = lock(&shared.vise).take() {
        // SAFETY: taken once, while VISE's table is still alive.
        let api = unsafe { &*(host as *const ViseHost) };
        if let Some(f) = api.unregister_tick {
            unsafe { f(api.ctx, handle) };
        }
    }
}

unsafe extern "C" fn vise_shutdown(_host: *const c_void) {
    let _ = catch_unwind(|| {
        if let Some(s) = lock(&CURRENT).clone() {
            s.stop();
            unhook(&s);
        }
    });
}

unsafe extern "C" fn bring(_user: usize, _id: ConfigId) {
    if let Some(s) = lock(&CURRENT).clone() {
        lock(&s.input).bring = true;
    }
}

unsafe extern "C" fn stop(_user: usize, _id: ConfigId) {
    if let Some(s) = lock(&CURRENT).clone() {
        lock(&s.input).stop = true;
    }
}

struct CageNights {
    shared: Arc<Shared>,
    bridge: ViseBridgeMod,
    waited: Mutex<f64>,
}

impl NativeMod for CageNights {
    const HAS_OVERLAY: bool = true;
    const HAS_KEY_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        let voices = PathBuf::from(host.mod_dir()).join("voices");
        let shared = Arc::new(Shared {
            host,
            config: host.config(),
            sound: Arc::new(Sound::start(Some(host.audio()), &voices)),
            show: Mutex::new(None),
            hud: Mutex::new((Hud::default(), Instant::now())),
            input: Mutex::new(Input::default()),
            ids: Mutex::new(Ids::default()),
            wants: AtomicU32::new(0),
            pad: AtomicU32::new(0),
            touched: AtomicU32::new(0),
            ticks: AtomicU64::new(0),
            off: AtomicBool::new(false),
            vise: Mutex::new(None),
            data: PathBuf::from(host.data_dir()),
        });
        *lock(&CURRENT) = Some(shared.clone());
        Ok(Self { shared, bridge: ViseBridgeMod::build(host, "cage-nights", Some(vise_init), Some(vise_shutdown), None, None), waited: Mutex::new(0.0) })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let c = host.config();
        let level = |key, label, text, or| c.register_int(key, label, text, or, 0, 100, 5, None, 0);
        // Asked first: the settings themselves are in this language from the next start on.
        let language = c.register_choice("language", "Language", "Menus and subtitles. The voices stay English. These settings follow at the next start.", &lang::NAMES.map(hud::bare).each_ref().map(String::as_str), 0, None, 0);
        if let Some(i) = language {
            lang::set(c.get_choice(i) as usize);
        }
        *lock(&self.shared.ids) = Ids {
            language,
            punch: c.register_choice("punch", &own("How hard they hit"), &own("Damage of your opponents."), &[&own("Soft"), &own("Honest"), &own("Brutal")], 1, None, 0),
            any_hour: c.register_bool("any_hour", &own("Open at any hour"), &own("Off: fights from 22:00 to 6:00. The pins are always on the map."), false, None, 0),
            voices: c.register_bool("fighter_talk", &own("Fighters talk"), &own("Trash talk during the bout."), true, None, 0),
            subtitles: c.register_bool("subtitles", &own("Subtitles"), &own("Shows what is said."), true, None, 0),
            voice: level("volume_voices", &own("Voices"), &own("Volume of fighters and announcer."), 100),
            crowd: level("volume_crowd", &own("Crowd"), &own("Volume of the crowd."), 60),
            blows: level("volume_blows", &own("Bell"), &own("Volume of the bell. Punches are the game's own."), 90),
        };
        c.register_button("bring", &own("Bring the cage here"), &own("Puts the cage up where you stand, during opening hours."), bring, 0);
        c.register_button("stop", &own("End the evening"), &own("Takes everything down and gives an open bet back."), stop, 0);
        let watched = record::watch(host);
        self.shared.log(if watched { "criminal profile: watched, fights stay out of it" } else { "criminal profile: not reachable, punches count against you" });
        self.bridge.register_bridge();
        self.shared.log(&format!("{NAME} {} is loaded", env!("CARGO_PKG_VERSION")));
        Ok(())
    }

    fn tick(&self, _frame: u32, dt: f64, player_ready: bool) {
        // Without VISE nothing would ever happen: say so once instead of staying silent.
        if !player_ready || self.shared.ticks.load(Ordering::Relaxed) > 0 {
            return;
        }
        let mut waited = lock(&self.waited);
        let before = *waited;
        *waited += dt;
        if before < 45.0 && *waited >= 45.0 {
            self.shared.host.log(LogLevel::Error, "no script tick from VISE after 45 s");
            self.shared.host.toast(&own("Cage Nights needs VISE and got no answer from it."), 8000);
        }
    }

    fn overlay(&self, s: &Overlay) {
        let hud = {
            let h = lock(&self.shared.hud);
            if h.1.elapsed().as_millis() > 400 {
                return;
            }
            h.0.clone()
        };
        let mut hud = hud;
        hud.pad = match self.shared.touched.load(Ordering::Relaxed) {
            0 => show::Buttons::Keys,
            1 => show::Buttons::Xbox,
            _ => show::Buttons::PlayStation,
        };
        hud::draw(s, &hud);
    }

    fn on_key(&self, vk: u8, down: bool, repeats: u16, _modifiers: u8) -> bool {
        if down {
            self.shared.touched.store(0, Ordering::Relaxed);
        }
        let wants = self.shared.wants.load(Ordering::Relaxed);
        if wants == 0 || !self.shared.live() {
            return false;
        }
        let press = match (wants, vk) {
            (_, VK_E) => Press::Use,
            (3, VK_Q) => Press::Own,
            (2, VK_RETURN) => Press::Use,
            (2, VK_UP | VK_W) => Press::Up,
            (2, VK_DOWN | VK_S) => Press::Down,
            (2, VK_BACK | VK_ESCAPE) => Press::Back,
            _ => return false,
        };
        // Holding a key moves through a menu but does not take anything, and does not count as getting up.
        if down && (repeats == 0 || matches!(press, Press::Up | Press::Down)) {
            self.shared.press(press);
        }
        // Releases go through, so no key hangs in the game.
        down
    }

    fn on_gamepad(&self, slot: u32, connected: bool, pad: &mut Pad) -> u32 {
        if slot != 0 {
            return 0;
        }
        let now = if connected { pad.buttons } else { 0 };
        if now != 0 || connected && [pad.left_x, pad.left_y, pad.right_x, pad.right_y].iter().any(|v| v.abs() > 0.4) {
            let kind = match self.shared.host.input().pad_vendor(slot) {
                PadVendor::PlayStation => 2,
                _ => 1,
            };
            self.shared.touched.store(kind, Ordering::Relaxed);
        }
        let new = now & !self.shared.pad.swap(now, Ordering::Relaxed);
        // A shoulder button or a stick held down makes it a chord, and those belong to other mods.
        if now & (PAD_LEFT_SHOULDER | PAD_RIGHT_SHOULDER | PAD_LEFT_THUMB | PAD_RIGHT_THUMB) != 0 {
            return 0;
        }
        let wants = self.shared.wants.load(Ordering::Relaxed);
        if wants == 0 || !self.shared.live() {
            return 0;
        }
        let map: &[(u32, Press)] = if wants == 1 {
            &[(PAD_DPAD_RIGHT, Press::Use)]
        } else if wants == 3 {
            &[(PAD_DPAD_RIGHT, Press::Use), (PAD_DPAD_LEFT, Press::Own)]
        } else {
            &[(PAD_DPAD_RIGHT, Press::Use), (PAD_A, Press::Use), (PAD_B, Press::Back), (PAD_DPAD_UP, Press::Up), (PAD_DPAD_DOWN, Press::Down)]
        };
        for (button, press) in map {
            if new & button != 0 {
                self.shared.press(*press);
            }
        }
        map.iter().fold(0, |m, b| m | b.0)
    }

    fn shutdown(&self) {
        record::unwatch(self.shared.host);
        self.shared.stop();
        unhook(&self.shared);
        self.bridge.shutdown_bridge();
        self.shared.sound.stop();
        let mut current = lock(&CURRENT);
        if current.as_ref().is_some_and(|c| Arc::ptr_eq(c, &self.shared)) {
            *current = None;
        }
    }
}

declare_mod!(CageNights);

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::offset_of;

    /// The numbers were read from VISE's public header, sdk/include/vise.h.
    #[test]
    fn structures_match_vise() {
        assert_eq!((offset_of!(ViseHost, ctx), offset_of!(ViseHost, register_tick), offset_of!(ViseHost, invoke_native)), (8, 24, 64));
        assert_eq!((size_of::<Call>(), offset_of!(Call, args), offset_of!(Call, returns)), (304, 16, 272));
        assert_eq!((size_of::<Info>(), offset_of!(Info, name)), (56, 8));
    }
}
