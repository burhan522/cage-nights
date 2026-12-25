//! Picks the station a loudspeaker plays.
//!
//! The game's command for it wants the name of a list of stations, and this version has no such list: it always says no.
//! What the command does after that needs only the station itself (read in the game's code at 0x4C0E3F0): it leaves a wish
//! with the speaker, and the radio follows. These are the same steps, with the same functions and under the same lock.
//! Every read and call is guarded, and nothing runs on any other version of the game.
use pengvin_mod::Host;
use pengvin_mod::hooks::Memory;

const BUILD: u32 = 0x6AF7_83D4;
const LOCK: usize = 0x4B40;
const UNLOCK: usize = 0x04D9_DAB0;
const THE_LOCK: usize = 0x0AAD_44E0;
const RADIO: usize = 0x0AB5_CDF8;
/// Functions with the bytes they begin with.
const THING: (usize, [u8; 8]) = (0x0035_0170, [0x56, 0x48, 0x83, 0xEC, 0x20, 0xE8, 0x56, 0x71]);
const SHARED: (usize, [u8; 8]) = (0x0197_7810, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57]);
const WISH_SHARED: (usize, [u8; 8]) = (0x0246_FB50, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57]);
const EMITTER: (usize, [u8; 8]) = (0x0183_B4C0, [0x48, 0x85, 0xC9, 0x74, 0x3F, 0x0F, 0xB6, 0x41]);
const WISH: (usize, [u8; 8]) = (0x0173_BD90, [0x48, 0x83, 0xEC, 0x38, 0x4C, 0x8B, 0x4A, 0x10]);
/// How much a script's wish counts.
const RANK: u32 = 8;

#[repr(C, align(16))]
struct Wish {
    station: u64,
    /// The game fills in the time.
    time: i32,
    from: u32,
    rank: u32,
    flags: [u8; 12],
}

#[repr(C, align(16))]
struct Cells([u64; 4]);

pub struct Tuner {
    mem: Memory,
    base: usize,
    fits: Option<bool>,
}

impl Tuner {
    pub fn new(host: Host) -> Self {
        let fits = (host.title_timestamp() != BUILD || host.title_base() == 0).then_some(false);
        Self { mem: host.memory(), base: host.title_base(), fits }
    }

    fn get<T: Copy>(&self, at: usize) -> Option<T> {
        if at < 0x1_0000 {
            return None;
        }
        // SAFETY: a guarded copy, and only of plain numbers.
        unsafe { self.mem.read_val::<T>(at) }
    }

    fn fits(&mut self) -> bool {
        if let Some(f) = self.fits {
            return f;
        }
        let f = [THING, SHARED, WISH_SHARED, EMITTER, WISH].iter().all(|(at, first)| self.get::<[u8; 8]>(self.base + at) == Some(*first));
        self.fits = Some(f);
        f
    }

    /// A fault means that something is not as expected: never again then.
    fn call(&mut self, at: usize, args: &[u64]) -> Option<u64> {
        // SAFETY: the game's own functions with the arguments its command gives them, on the script's thread, guarded.
        let r = unsafe { self.mem.call_win64(self.base + at, args) };
        if r.is_err() {
            self.fits = Some(false);
        }
        r.ok()
    }

    /// Leaves the wish. Gives back what came of it, for the log.
    pub fn set(&mut self, who: [u64; 2], station: u32) -> &'static str {
        if !self.fits() {
            return "not possible in this version of the game";
        }
        let Some(radio) = self.get::<usize>(self.base + RADIO) else { return "no radio yet" };
        let n = self.get::<u32>(radio + 0x840).unwrap_or(0).min(256) as usize;
        let named = |s: &usize| self.get::<usize>(s + 0x360).and_then(|about| self.get::<u32>(about + 8)) == Some(station);
        let Some(found) = (0..n).filter_map(|i| self.get::<usize>(radio + 0x40 + 8 * i)).filter(|s| *s >= 0x1_0000).find(named) else {
            return "no such station";
        };
        let Some(from) = self.get::<u32>(radio + 0xF54) else { return "no radio yet" };
        if self.call(LOCK, &[(self.base + THE_LOCK) as u64]).is_none() {
            return "no lock";
        }
        let said = self.leave(who, found as u64, from);
        self.call(UNLOCK, &[(self.base + THE_LOCK) as u64]);
        said.unwrap_or("something went wrong, left alone from now on")
    }

    fn leave(&mut self, who: [u64; 2], station: u64, from: u32) -> Option<&'static str> {
        let who = Cells([who[0], who[1], 0, 0]);
        let thing = self.call(THING.0, &[&raw const who as u64])?;
        if thing == 0 {
            return Some("speaker unknown");
        }
        let mut wish = Wish { station, time: -1, from, rank: RANK, flags: [0; 12] };
        let mut shared = Cells([0; 4]);
        if self.call(SHARED.0, &[thing, &raw mut shared as u64])? & 0xFF != 0 {
            self.call(WISH_SHARED.0, &[&raw mut shared as u64, &raw mut wish as u64])?;
            return Some("left with the speakers");
        }
        let emitter = self.call(EMITTER.0, &[thing])?;
        if emitter == 0 {
            return Some("speaker has no radio yet");
        }
        wish.flags[0] = 1;
        self.call(WISH.0, &[emitter, &raw mut wish as u64, 0])?;
        Some("left with the speaker")
    }
}

const _: () = assert!(std::mem::offset_of!(Wish, from) == 0xC && std::mem::offset_of!(Wish, rank) == 0x10 && std::mem::offset_of!(Wish, flags) == 0x14);
