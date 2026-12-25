//! Keeps the player's own bouts out of the game's criminal profile, which is what the karma is made of.
//!
//! The game books every punch as an attack on somebody. During a bout, and three seconds after it, these entries are
//! dropped; at any other time they go through untouched.
use pengvin_mod::Host;
use pengvin_mod::detours::{DetourDesc, HOOK_OK};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

/// `apply(record, event, amount)` in build 1.0.2.1, and how it begins.
const APPLY: usize = 0x284_8910;
const HEAD: [u8; 19] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x58, 0x01, 0x00, 0x00];
const BUILD: u32 = 1_794_606_036;
const AFTER: u64 = 3000;

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Our link in the chain, 0 = none. Other mods can sit on the same function.
static LINK: AtomicU64 = AtomicU64::new(0);
/// Until when nothing is booked. It runs out by itself, whatever happens to the bout.
static UNTIL: AtomicU64 = AtomicU64::new(0);
static KEPT: AtomicU32 = AtomicU32::new(0);

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn dropped() -> bool {
    let drop = now() < UNTIL.load(Ordering::Acquire);
    if drop {
        KEPT.fetch_add(1, Ordering::Relaxed);
    }
    drop
}

unsafe extern "win64" fn on_apply(record: usize, event: u32, amount: f32) {
    if dropped() {
        return;
    }
    let original = ORIGINAL.load(Ordering::Acquire);
    if original != 0 {
        // SAFETY: the trampoline of this very function, stored before the detour went live.
        let original: unsafe extern "win64" fn(usize, u32, f32) = unsafe { std::mem::transmute(original) };
        unsafe { original(record, event, amount) };
    }
}

/// Called in every tick of a bout.
pub fn keep_clean() {
    UNTIL.store(now() + AFTER, Ordering::Release);
}

pub fn take_count() -> u32 {
    KEPT.swap(0, Ordering::Relaxed)
}

pub fn watch(host: Host) -> bool {
    if host.title_timestamp() != BUILD {
        return false;
    }
    let desc = DetourDesc {
        size: DetourDesc::SIZE_V1_6,
        flags: 0,
        target: host.title_base().wrapping_add(APPLY),
        expected: HEAD.as_ptr(),
        expected_len: HEAD.len(),
        detour: on_apply as *const () as usize,
        out_original: ORIGINAL.as_ptr(),
    };
    let chain = &host.raw().detours;
    let mut link = 0;
    // SAFETY: the function's first bytes are checked, `on_apply` has its signature, `desc` outlives the call.
    let ok = unsafe { (chain.install)(chain.ctx, &raw const desc, &raw mut link) } == HOOK_OK;
    LINK.store(if ok { link } else { 0 }, Ordering::Release);
    ok
}

pub fn unwatch(host: Host) {
    let link = LINK.swap(0, Ordering::AcqRel);
    if link != 0 {
        let chain = &host.raw().detours;
        // SAFETY: our own link from `watch`.
        unsafe { (chain.remove)(chain.ctx, link) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bout_is_kept_out() {
        assert!(!dropped());
        keep_clean();
        assert!(dropped());
        assert_eq!(take_count(), 1);
        UNTIL.store(now(), Ordering::Release);
        assert!(!dropped());
        assert_eq!(take_count(), 0);
    }
}
