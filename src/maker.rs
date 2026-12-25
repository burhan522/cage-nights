//! Orders a thing from the game and gets the thing itself back, instead of looking for it afterwards.
//!
//! The game makes things a few frames later and leaves the result in a task of the running script. Searching the place
//! instead misses fences ordered from far away (seen in play). How tokens and tasks are laid out was worked out by VISE
//! (MIT, `port/script_tasks.hpp`). Every read is guarded, and nothing runs on any other version of the game.
use crate::game::{Handle, Made, Order};
use pengvin_mod::Host;
use pengvin_mod::hooks::Memory;
use std::time::{Duration, Instant};

const BUILD: u32 = 0x6AF7_83D4;
/// Holds a task so that the game does not clear it away, and lets go of it. With the bytes they begin with.
const PIN: (usize, [u8; 16]) = (0x0381_A110, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x89, 0xD7]);
const UNPIN: (usize, [u8; 16]) = (0x0205_D410, [0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28, 0x83, 0x39, 0x00]);
const OBJECT_TASK: u64 = 0x5A67_CA80_1EB4_3EC7;
const RECORD: usize = 136;
/// Records looked at per order while the token is not known yet.
const BUDGET: u32 = 16_384;
const PATIENCE: Duration = Duration::from_secs(25);

#[derive(Clone, Copy)]
struct Scan {
    program: usize,
    table: usize,
    count: u32,
    entry: u32,
    at: u32,
    /// Token and the address of its record.
    found: Option<(u32, usize)>,
}

struct Held {
    ticket: u64,
    /// The game writes into this and reads it again: it must not move.
    holder: Box<[u64; 4]>,
    since: Instant,
}

pub struct Maker {
    mem: Memory,
    base: usize,
    size: usize,
    fits: Option<bool>,
    scans: Vec<Scan>,
    held: Vec<Held>,
    next: u64,
}

impl Maker {
    pub fn new(host: Host) -> Self {
        let fits = (host.title_timestamp() != BUILD || host.title_base() == 0).then_some(false);
        Self { mem: host.memory(), base: host.title_base(), size: host.title_image_size() as usize, fits, scans: Vec::new(), held: Vec::new(), next: 0 }
    }

    fn get<T: Copy>(&self, at: usize) -> Option<T> {
        if at < 0x1_0000 {
            return None;
        }
        // SAFETY: a guarded copy, and only of plain numbers.
        unsafe { self.mem.read_val::<T>(at) }
    }

    pub fn fits(&mut self) -> bool {
        if let Some(f) = self.fits {
            return f;
        }
        let same = |(at, first): (usize, [u8; 16])| self.get::<[u8; 16]>(self.base + at) == Some(first);
        let f = same(PIN) && same(UNPIN);
        self.fits = Some(f);
        f
    }

    /// The running script's program and its table of task types.
    fn program(&self) -> Option<(usize, usize, u32)> {
        let block = self.mem.title_tls_block();
        let ctx: usize = self.get(block.checked_add(0x1478)?)?;
        let (first, now): (usize, usize) = (self.get(ctx.checked_add(0x40)?)?, self.get(ctx.checked_add(0x48)?)?);
        if first < 0x1_0000 || now < first {
            return None;
        }
        let ours = |p: usize| p >= self.base && p < self.base + self.size;
        let methods: usize = self.get(ctx).filter(|p| ours(*p))?;
        let getter: usize = self.get(methods + 0x20).filter(|p| ours(*p))?;
        // SAFETY: the script's own method without other arguments, on the script's thread, guarded.
        let program = unsafe { self.mem.call_win64(getter, &[ctx as u64]) }.ok()? as usize;
        let count: u32 = self.get(program.checked_add(0x144)?)?;
        let table: usize = self.get(program.checked_add(0x148)?)?;
        ((1..=64).contains(&count) && table >= 0x1_0000).then_some((program, table, count))
    }

    fn token(&mut self) -> Option<u32> {
        let (program, table, count) = self.program()?;
        let i = self.scans.iter().position(|s| (s.program, s.table, s.count) == (program, table, count)).unwrap_or_else(|| {
            if self.scans.len() >= 8 {
                self.scans.remove(0);
            }
            self.scans.push(Scan { program, table, count, entry: 0, at: 0, found: None });
            self.scans.len() - 1
        });
        let mut s = self.scans[i];
        if let Some((token, record)) = s.found {
            if self.get::<u64>(record + 0x10) == Some(OBJECT_TASK) {
                return Some(token);
            }
            s = Scan { entry: 0, at: 0, found: None, ..s };
        }
        let mut left = BUDGET;
        let mut raw = vec![0u8; 512 * RECORD];
        while left > 0 && s.found.is_none() {
            if s.entry >= count {
                // Tables can be filled later: from the front again next time.
                (s.entry, s.at) = (0, 0);
                break;
            }
            let e = table + s.entry as usize * 24;
            let part = (|| {
                let module: usize = self.get(e)?;
                let (from, to): (u32, u32) = (self.get(e + 0x10)?, self.get(e + 0x14)?);
                let records: usize = self.get(module.checked_add(0x30)?)?;
                (records >= 0x1_0000 && to > from && to - from <= 200_000).then_some((from, to - from, records))
            })();
            let Some((from, n, records)) = part.filter(|p| s.at < p.1) else {
                (s.entry, s.at) = (s.entry + 1, 0);
                left = left.saturating_sub(16);
                continue;
            };
            let take = (n - s.at).min(512);
            let here = records + s.at as usize * RECORD;
            let raw = &mut raw[..take as usize * RECORD];
            if !self.mem.read(here, raw) {
                (s.entry, s.at) = (s.entry + 1, 0);
                left = left.saturating_sub(16);
                continue;
            }
            if let Some(k) = raw.chunks_exact(RECORD).position(|r| r[0x10..0x18] == OBJECT_TASK.to_le_bytes()) {
                s.found = Some((from + s.at + k as u32, here + k * RECORD));
            }
            s.at += take;
            left = left.saturating_sub(take);
        }
        self.scans[i] = s;
        s.found.map(|f| f.0)
    }

    /// `create` runs the game's command with the token and gives its answer, the address of a task.
    pub fn order(&mut self, create: impl FnOnce(u32) -> Option<u64>) -> Order {
        if !self.fits() {
            return Order::No;
        }
        let Some(token) = self.token() else { return Order::Later };
        let Some(task) = create(token).filter(|t| *t >= 0x1_0000) else { return Order::Later };
        let mut holder = Box::new([0u64; 4]);
        // SAFETY: the game's own function; the holder outlives the call and does not move.
        let ok = unsafe { self.mem.call_win64(self.base + PIN.0, &[holder.as_mut_ptr() as u64, task]) }.is_ok();
        if !ok {
            self.fits = Some(false);
        }
        self.next += 1;
        // Without a hold the thing still comes, but nobody can say which it is: searched for.
        if !ok || holder[0] as u32 == 0 {
            return Order::Blind;
        }
        self.held.push(Held { ticket: self.next, holder, since: Instant::now() });
        Order::Ticket(self.next)
    }

    /// First bytes of a held task, wherever the game has moved it.
    fn task(&self, handle: u32) -> Option<[u64; 8]> {
        let heap: usize = self.get(self.mem.title_tls_block().checked_add(0x1470)?)?;
        let slots: usize = self.get(heap.checked_add(0x1610)?)?;
        let (count, stride): (u32, u32) = (self.get(heap + 0x1618)?, self.get(heap + 0x161C)?);
        let i = handle >> 4 & 0xFF_FFFF;
        if i >= count || !(8..=4096).contains(&stride) {
            return None;
        }
        let tagged: u64 = self.get(slots.checked_add(i as usize * stride as usize)?)?;
        self.get((tagged & 0x00FF_FFFF_FFFF_FFFF) as usize)
    }

    fn let_go(&mut self, h: &mut Held) {
        // SAFETY: the game's own function on a holder it filled itself, and only once per hold.
        if unsafe { self.mem.call_win64(self.base + UNPIN.0, &[h.holder.as_mut_ptr() as u64, 0]) }.is_err() {
            self.fits = Some(false);
        }
    }

    pub fn look(&mut self, ticket: u64) -> Made {
        let Some(i) = self.held.iter().position(|h| h.ticket == ticket) else { return Made::Lost };
        let task = self.task(self.held[i].holder[0] as u32);
        let done = task.filter(|t| (t[2] >> 16 & 0xFF) >= 5);
        if done.is_none() && self.held[i].since.elapsed() < PATIENCE {
            return Made::Wait;
        }
        let mut h = self.held.swap_remove(i);
        self.let_go(&mut h);
        match done {
            Some(t) if t[4] == 0 => Handle([t[5], t[6]]).some().map_or(Made::Lost, Made::Here),
            _ => Made::Lost,
        }
    }
}

/// Orders still under way when the mod is switched off: the game may clear their tasks away again.
impl Drop for Maker {
    fn drop(&mut self) {
        // Letting go works only on one of the game's own threads, and not after it failed once.
        if self.held.is_empty() || self.fits != Some(true) || self.mem.title_tls_block() == 0 {
            return;
        }
        for mut h in std::mem::take(&mut self.held) {
            if self.fits == Some(true) {
                self.let_go(&mut h);
            }
        }
    }
}
