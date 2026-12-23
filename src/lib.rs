// SPDX-License-Identifier: GPL-3.0-or-later
//! Thin PengVIn shell round the C++ mod: settings, wallet and callbacks.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use pengvin_mod::config::ConfigId;
use pengvin_mod::detours::{DetourDesc, HOOK_OK};
use pengvin_mod::overlay::Overlay;
use pengvin_mod::{Host, HostApi, LogLevel, NativeMod, declare_mod};

mod wallet;

unsafe extern "C" {
    fn cage_init(host: *const HostApi) -> bool;
    fn cage_tick(ready: bool);
    fn cage_overlay(surface: *const Overlay);
    fn cage_pay_ask() -> i64;
    fn cage_pay_done(ok: bool, paid: i64);
    fn cage_cash(cash: i64);
    fn cage_set(what: u32, value: i32);
    fn cage_shutdown();
    fn cage_booked(event: u32, amount: f32) -> bool;
}

/// The game's booking of an event in the criminal profile: `apply(record, event, amount)`, build 1.0.2.1.
const PROFILE_RVA: usize = 0x284_8910;
const PROFILE_HEAD: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x58, 0x01, 0x00, 0x00,
];
const BUILD_1021: u32 = 1_794_606_036;
static PROFILE_ORIG: AtomicUsize = AtomicUsize::new(0);
/// Our link in the chain of hooks on it, 0 = none. Other mods can hook the same function.
static PROFILE_LINK: AtomicU64 = AtomicU64::new(0);

unsafe extern "win64" fn on_profile(record: usize, event: u32, amount: f32) {
    // SAFETY: reads atomics and writes a log line in C++.
    if !unsafe { cage_booked(event, amount) } {
        return;
    }
    let orig = PROFILE_ORIG.load(Ordering::Acquire);
    if orig != 0 {
        // SAFETY: the trampoline of this very function, stored before the detour went live.
        let orig: unsafe extern "win64" fn(usize, u32, f32) = unsafe { std::mem::transmute(orig) };
        unsafe { orig(record, event, amount) };
    }
}

struct CageNights {
    host: Host,
}

const SWITCHES: [(&str, &str, &str, bool, u32); 19] = [
    ("clean_sheet", "Fights stay off your record", "From bell to bell of your own bouts, and three seconds after, nothing you do counts against your criminal profile.", true, 28),
    ("enabled", "Cage open", "Turns the whole mod on or off.", true, 0),
    ("game_ui", "The game's own messages", "Notices, subtitles and hints come from the game itself. Off = the mod draws them.", true, 29),
    ("game_prompts", "The game's own button prompts (trial)", "Needs the switch above. The buttons may not show; off = the mod draws them.", false, 30),
    ("any_hour", "Open at any hour", "Fights by day too, as many cards as you like. Good for trying it out.", false, 1),
    ("ko_cam", "Knockdown camera", "Short slow-motion shot when somebody goes down.", true, 2),
    ("crowd_noise", "Added crowd noise", "A synthetic roar on big moments. Off = only the bell and the thud of a punch.", false, 31),
    ("test_log", "Test log", "Writes what happens to cage-nights.log. Only needed for reporting a problem.", false, 32),
    ("hit_stop", "Hit stop", "A tiny freeze on heavy punches.", true, 3),
    ("undercard", "Undercard", "Others fight in the ring until you talk to Marguerite.", true, 10),
    ("limp", "Limp when hurt", "After a lost bout you limp until you sleep or let Stitches treat you.", true, 11),
    ("walls", "Ring walls", "Invisible walls along the ropes while you fight.", true, 12),
    ("rank_scaling", "Harder with your rank", "Opponents hit harder and more often the higher you climb.", true, 15),
    ("betting", "Betting", "Bet on yourself before a bout, or on the undercard.", true, 16),
    ("referee", "Referee", "Steps in when somebody is down. Hitting a downed fighter gets you warned, fined, thrown out.", true, 17),
    ("walk_in", "Opponents walk in", "They come through the door instead of standing there.", true, 18),
    ("no_weapons", "Fists only in the ring", "Weapons can't be drawn or picked up while your fight night is on.", true, 26),
    ("map_logo", "Badge on the map", "The mod's own badge: a fist in an octagon. Off = the game's own fist in the pin colour.", true, 25),
    ("survival", "Survival", "Six rounds of three, offered by Marguerite for $100.", true, 19),
];
type Number = (&'static str, &'static str, &'static str, i64, i64, i64, i64, u32);
const NUMBERS: [Number; 14] = [
    ("difficulty", "Difficulty (1-100)", "How often and how hard they hit you, and how much they take. 50 = normal, 100 = can't be beaten. Counts from the next fight.", 60, 1, 100, 1, 23),
    ("opponents", "Opponents", "0 men and women, 1 men only, 2 women only.", 0, 0, 2, 1, 24),
    ("crowd", "Crowd size (0 = auto)", "How many people watch.", 0, 0, 60, 2, 4),
    ("fights", "Fights per night (0 = by rank)", "Bouts on a card.", 0, 0, 6, 1, 5),
    ("toughness", "Opponent toughness (%)", "How much the opponents can take.", 100, 30, 300, 10, 6),
    ("damage", "Opponent punch strength (%)", "How hard their punches hit you.", 100, 10, 300, 10, 7),
    ("volume", "Bell and punch volume (%)", "Volume of the fight sounds.", 60, 0, 100, 5, 8),
    ("hud_scale", "Display size (%)", "Size of the fight display.", 100, 50, 160, 5, 9),
    ("music", "Club music (%)", "The game's own radio at the venues. 0 = off (from the next visit).", 100, 0, 100, 5, 13),
    ("pin", "Map pin colour", "For the fist, when the badge is off: 1 pink, 2 purple, 3 gold, 4 orange, 5 red, 6 white, 7 green, 8 pale yellow, 9 light blue.", 1, 1, 9, 1, 14),
    ("badge_colour", "Badge colour", "The badge on the map: 3 yellow, 7 green, 5 red, 4 orange, 1 pink, 2 purple, 6 white, 8 pale yellow, 9 light blue.", 3, 1, 9, 1, 27),
    ("aggression", "Opponent aggression (%)", "How often they attack and how slowly they tire.", 100, 30, 300, 10, 20),
    ("heavy", "Your heavy hits (%)", "How much your big punches count.", 100, 50, 200, 10, 21),
    ("max_bet", "Highest stake ($)", "The most you can bet on one fight. Letting a win ride goes up to five times that.", 1000, 100, 100_000, 100, 22),
];

impl NativeMod for CageNights {
    const HAS_OVERLAY: bool = true;

    fn init(host: Host) -> Result<Self, String> {
        // SAFETY: `host.raw()` stays valid until after `shutdown` returns.
        if !unsafe { cage_init(host.raw()) } {
            return Err("cage-nights: CageNights data folder missing or host too old".to_owned());
        }
        Ok(Self { host })
    }

    fn register(&self, host: Host) -> Result<(), String> {
        let cfg = host.config();
        for (key, label, text, default, id) in SWITCHES {
            if let Some(c) = cfg.register_bool(key, label, text, default, Some(on_bool), id as usize) {
                // SAFETY: stores an atomic in C++.
                unsafe { cage_set(id, i32::from(cfg.get_bool(c))) };
            }
        }
        for (key, label, text, default, min, max, step, id) in NUMBERS {
            if let Some(c) = cfg.register_int(key, label, text, default, min, max, step, Some(on_int), id as usize) {
                // SAFETY: stores an atomic in C++.
                unsafe { cage_set(id, cfg.get_int(c).clamp(min, max) as i32) };
            }
        }
        let target = host.title_base().wrapping_add(PROFILE_RVA);
        let mut link = 0;
        let hooked = host.title_timestamp() == BUILD_1021 && {
            let desc = DetourDesc {
                size: DetourDesc::SIZE_V1_6,
                flags: 0,
                target,
                expected: PROFILE_HEAD.as_ptr(),
                expected_len: PROFILE_HEAD.len(),
                detour: on_profile as *const () as usize,
                out_original: PROFILE_ORIG.as_ptr(),
            };
            let chain = &host.raw().detours;
            // SAFETY: the target's first bytes are checked, `on_profile` has its signature, and `desc` outlives the call.
            unsafe { (chain.install)(chain.ctx, &raw const desc, &raw mut link) == HOOK_OK }
        };
        PROFILE_LINK.store(if hooked { link } else { 0 }, Ordering::Release);
        if hooked {
            host.log(LogLevel::Info, "criminal profile: watched, fights stay out of it");
        } else {
            host.log(LogLevel::Warn, "criminal profile: not reachable, punches in the ring count against you");
        }
        Ok(())
    }

    fn tick(&self, frame: u32, _dt: f64, player_ready: bool) {
        // SAFETY: called on the title script thread by PengVIn.
        unsafe { cage_tick(player_ready) };
        if !player_ready {
            return;
        }
        if frame.is_multiple_of(30) {
            // SAFETY: stores an atomic in C++.
            unsafe { cage_cash(wallet::cash(self.host)) };
        }
        // SAFETY: reads atomics in C++.
        let amount = unsafe { cage_pay_ask() };
        if amount != 0 {
            let result = if amount > 0 { wallet::add(self.host, amount) } else { wallet::remove(self.host, -amount) };
            match result {
                Ok(paid) => self.host.log(LogLevel::Info, &format!("wallet: {paid} of {} moved", amount.abs())),
                Err(why) => self.host.log(LogLevel::Warn, &format!("wallet: {why} (amount {amount})")),
            }
            // SAFETY: stores an atomic in C++.
            unsafe { cage_pay_done(result.is_ok(), result.unwrap_or(0)) };
        }
    }

    fn overlay(&self, surface: &Overlay) {
        // SAFETY: `surface` is valid for the duration of this callback.
        unsafe { cage_overlay(std::ptr::from_ref(surface)) };
    }

    fn shutdown(&self) {
        let link = PROFILE_LINK.swap(0, Ordering::AcqRel);
        if link != 0 {
            let chain = &self.host.raw().detours;
            // SAFETY: our own link from `register`.
            unsafe { (chain.remove)(chain.ctx, link) };
        }
        // SAFETY: called once before the host API is unpinned.
        unsafe { cage_shutdown() };
    }
}

unsafe extern "C" fn on_bool(what: usize, _id: ConfigId, value: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: stores an atomic in C++.
        unsafe { cage_set(what as u32, i32::from(value)) };
    }));
}

unsafe extern "C" fn on_int(what: usize, _id: ConfigId, value: i64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: stores an atomic in C++.
        unsafe { cage_set(what as u32, value.clamp(-1000, 1_000_000) as i32) };
    }));
}

declare_mod!(CageNights);
