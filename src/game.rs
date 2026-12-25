//! The only place that talks to the game. Every value is checked here before it goes in.
use crate::commands::{self as c, Cmd};
use crate::logic::ring::V3;
use std::collections::BTreeMap;

/// Runs one command. `None`: the command failed or does not exist here.
pub trait Backend {
    fn call(&mut self, cmd: &'static Cmd, args: &[u64]) -> Option<[u64; 4]>;

    /// Orders an object that can be asked for by its ticket.
    fn order(&mut self, _model: u64, _at: [u64; 2]) -> Order {
        Order::No
    }

    fn look(&mut self, _ticket: u64) -> Made {
        Made::Lost
    }

    /// Asks a loudspeaker for a station. Gives back what came of it, for the log.
    fn tune(&mut self, _who: [u64; 2], _station: u32) -> &'static str {
        "not possible here"
    }
}

/// What came of ordering an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Ticket(u64),
    /// Not right now, nothing was ordered.
    Later,
    /// Ordered, but it has to be searched for.
    Blind,
    /// Not possible here.
    No,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    Wait,
    Here(Handle),
    Lost,
}

/// A person or thing in the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Handle(pub [u64; 2]);

impl Handle {
    pub fn some(self) -> Option<Self> {
        (self.0[0] != 0).then_some(self)
    }
}

#[repr(C, align(16))]
struct Out([u8; 256]);

impl Out {
    fn new() -> Self {
        Self([0; 256])
    }
    fn ptr(&mut self) -> u64 {
        self.0.as_mut_ptr() as u64
    }
    fn u64(&self, at: usize) -> u64 {
        u64::from_le_bytes(self.0[at..at + 8].try_into().unwrap_or_default())
    }
    fn f32(&self, at: usize) -> f32 {
        f32::from_le_bytes(self.0[at..at + 4].try_into().unwrap_or_default())
    }
    fn put(&mut self, at: usize, raw: &[u8]) {
        self.0[at..at + raw.len()].copy_from_slice(raw);
    }
    fn handle(&mut self, at: usize, h: Handle) {
        self.put(at, &h.0[0].to_le_bytes());
        self.put(at + 8, &h.0[1].to_le_bytes());
    }
}

pub fn joaat(text: &str) -> u32 {
    let mut h = 0u32;
    for b in text.bytes() {
        h = h.wrapping_add(b.to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

fn f(v: f32) -> u64 {
    v.to_bits() as u64
}

fn i(v: i32) -> u64 {
    v as u32 as u64
}

fn xy(p: V3) -> u64 {
    f(p[0]) | f(p[1]) << 32
}

/// Inside what VISE and the game take for a position.
pub fn sane(p: V3) -> bool {
    p.iter().all(|v| v.is_finite()) && p[0].abs() < 32_000.0 && p[1].abs() < 32_000.0 && p[2].abs() < 2_600.0
}

/// Radians, -pi to pi.
fn angle(h: f32) -> f32 {
    if !h.is_finite() {
        return 0.0;
    }
    let h = h.rem_euclid(std::f32::consts::TAU);
    if h > std::f32::consts::PI { h - std::f32::consts::TAU } else { h }
}

/// A blow. The wider question 0x8000 also says yes to a fighter who only stands in his stance.
const BLOW: i32 = 1;
const REACTION: i32 = 0x200;
const WEAPON_BUTTONS: [&str; 29] = [
    "INPUT_OPEN_WHEEL_MENU", "INPUT_SELECT_WEAPON", "INPUT_SELECT_WEAPON_MELEE", "INPUT_SELECT_WEAPON_HANDGUN", "INPUT_SELECT_WEAPON_SHOTGUN",
    "INPUT_SELECT_WEAPON_SMG", "INPUT_SELECT_WEAPON_AUTO_RIFLE", "INPUT_SELECT_WEAPON_SNIPER", "INPUT_SELECT_WEAPON_HEAVY", "INPUT_SELECT_WEAPON_SPECIAL",
    "INPUT_NEXT_WEAPON", "INPUT_PREV_WEAPON", "INPUT_SELECT_NEXT_WEAPON", "INPUT_SELECT_PREV_WEAPON", "INPUT_SELECT_ITEM_WHEEL", "INPUT_QUICK_EQUIP_ITEM",
    "INPUT_TOGGLE_HOLSTER", "INPUT_PICKUP", "INPUT_THROW", "INPUT_THROW_GRENADE",
    "INPUT_SELECT_NEXT_WHEEL", "INPUT_SELECT_QUICKSELECT_THROWN", "INPUT_QUICK_SELECT_WEAPON", "INPUT_WEAPON_WHEEL_UD", "INPUT_WEAPON_WHEEL_LR",
    "INPUT_WEAPON_WHEEL_NEXT", "INPUT_WEAPON_WHEEL_PREV", "INPUT_WEAPON_SPECIAL", "INPUT_WEAPON_SPECIAL_TWO",
];
const PUNCH_BUTTONS: [&str; 11] = [
    "INPUT_MELEE_ATTACK", "INPUT_MELEE_ATTACK_LIGHT", "INPUT_MELEE_ATTACK_HEAVY", "INPUT_MELEE_ATTACK_ALTERNATE", "INPUT_ATTACK", "INPUT_ATTACK2",
    "INPUT_MELEE_GRAPPLE", "INPUT_MELEE_GRAPPLE_ATTACK", "INPUT_MELEE_GRAPPLE_ATTACK_LIGHT", "INPUT_MELEE_GRAPPLE_ATTACK_HEAVY", "INPUT_MELEE_COUNTER",
];
const SHORT_RANGE: u32 = 0x5252_1B55;
const BLIP_STYLE: u32 = 0xFA79_D23F;
/// The game's own fist.
const BLIP_FIST: u32 = 0xF140_E308;
/// A colour of the game for pins, as a modifier.
const BLIP_GOLD: u32 = 0x1AD0_5544;
const WALLET: u32 = 0x96F2_DE61;
/// Scripts pass this heading when they want none.
const NO_HEADING: f32 = 40_000.0;

/// A text the way the game hands them around: an object whose fourth function gives the words.
#[repr(C)]
struct Text {
    table: *const [unsafe extern "win64" fn(*const Text, u32) -> *const u8; 8],
    words: [u8; 96],
}

#[repr(C, align(16))]
struct Value {
    unused: [u64; 3],
    text: *const Text,
}

unsafe extern "win64" fn words_of(text: *const Text, _: u32) -> *const u8 {
    // SAFETY: the game passes back the object it was given, which lives until the command returns.
    unsafe { &raw const (*text).words }.cast()
}

unsafe extern "win64" fn no_words(_: *const Text, _: u32) -> *const u8 {
    std::ptr::null()
}

static TEXT_TABLE: [unsafe extern "win64" fn(*const Text, u32) -> *const u8; 8] =
    [no_words, no_words, no_words, words_of, no_words, no_words, no_words, no_words];

impl Text {
    fn new(s: &str) -> Self {
        let mut words = [0; 96];
        for (to, b) in words[..95].iter_mut().zip(s.bytes().filter(|b| (32..127).contains(b) && *b != b'~')) {
            *to = b;
        }
        Self { table: &raw const TEXT_TABLE, words }
    }
}

pub struct Game {
    back: Box<dyn Backend>,
    /// Commands that failed, with how often.
    pub failed: BTreeMap<&'static str, u32>,
    /// Values stopped before they reached the game.
    pub refused: BTreeMap<&'static str, u32>,
}

impl Game {
    pub fn new(back: Box<dyn Backend>) -> Self {
        Self { back, failed: BTreeMap::new(), refused: BTreeMap::new() }
    }

    fn call(&mut self, cmd: &'static Cmd, args: &[u64]) -> Option<[u64; 4]> {
        if args.len() != cmd.cells {
            *self.refused.entry(cmd.name).or_default() += 1;
            debug_assert!(false, "{} takes {} cells, got {}", cmd.name, cmd.cells, args.len());
            return None;
        }
        let r = self.back.call(cmd, args);
        if r.is_none() {
            *self.failed.entry(cmd.name).or_default() += 1;
        }
        r
    }

    /// For what has to be given back: a command that fails is tried again.
    fn sure(&mut self, cmd: &'static Cmd, args: &[u64]) {
        for _ in 0..4 {
            if self.call(cmd, args).is_some() {
                return;
            }
        }
    }

    fn no(&mut self, cmd: &'static Cmd) {
        *self.refused.entry(cmd.name).or_default() += 1;
    }

    fn yes(&mut self, cmd: &'static Cmd, args: &[u64]) -> bool {
        self.call(cmd, args).is_some_and(|r| r[0] & 0xFF != 0)
    }

    fn vec(&mut self, cmd: &'static Cmd, args: &[u64]) -> Option<V3> {
        let r = self.call(cmd, args)?;
        let p = [f32::from_bits(r[0] as u32), f32::from_bits((r[0] >> 32) as u32), f32::from_bits(r[1] as u32)];
        p.iter().all(|v| v.is_finite()).then_some(p)
    }

    // --- reading ---

    pub fn player(&mut self) -> Option<Handle> {
        let r = self.call(&c::PLAYER_PED_ID, &[])?;
        Handle([r[0], r[1]]).some()
    }

    pub fn exists(&mut self, h: Handle) -> bool {
        h.some().is_some() && self.yes(&c::DOES_ENTITY_EXIST, &h.0)
    }

    pub fn position(&mut self, h: Handle) -> Option<V3> {
        self.vec(&c::GET_ENTITY_COORDS, &[h.0[0], h.0[1], 0])
    }

    pub fn velocity(&mut self, h: Handle) -> V3 {
        self.vec(&c::GET_ENTITY_VELOCITY, &[h.0[0], h.0[1], 0]).unwrap_or_default()
    }

    pub fn heading(&mut self, h: Handle) -> f32 {
        let v = self.call(&c::GET_ENTITY_HEADING, &h.0).map_or(0.0, |r| f32::from_bits(r[0] as u32));
        if v.is_finite() { v } else { 0.0 }
    }

    pub fn health(&mut self, h: Handle) -> i32 {
        self.call(&c::GET_ENTITY_HEALTH, &h.0).map_or(0, |r| r[0] as i32)
    }

    pub fn max_health(&mut self, h: Handle) -> i32 {
        self.call(&c::GET_ENTITY_MAX_HEALTH, &h.0).map_or(0, |r| r[0] as i32)
    }

    pub fn dead(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_ENTITY_DEAD, &h.0)
    }

    pub fn knocked_out(&mut self, h: Handle) -> bool {
        self.call(&c::GET_PED_HEALTH_STATE, &h.0).is_some_and(|r| r[0] as u32 == 4)
    }

    /// Out cold for the game, which is more than lying there.
    pub fn out(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_PED_INCAPACITATED, &h.0)
    }

    pub fn ragdoll(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_PED_RAGDOLL, &h.0)
    }

    pub fn getting_up(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_PED_GETTING_UP, &h.0)
    }

    /// Throws a blow, and answers one (flinch, block, dodge).
    pub fn melee(&mut self, h: Handle) -> (bool, bool) {
        let blow = self.yes(&c::IS_PED_PERFORMING_MELEE_ACTION, &[h.0[0], h.0[1], i(BLOW), 0]);
        (blow, !blow && self.yes(&c::IS_PED_PERFORMING_MELEE_ACTION, &[h.0[0], h.0[1], i(REACTION), 0]))
    }

    pub fn performs(&mut self, h: Handle, action: u32) -> bool {
        action != 0 && self.yes(&c::IS_PED_PERFORMING_MELEE_ACTION, &[h.0[0], h.0[1], 0, action as u64])
    }

    pub fn in_melee(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_PED_IN_MELEE_COMBAT, &h.0)
    }

    pub fn armed(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_PED_ARMED, &[h.0[0], h.0[1], 7])
    }

    pub fn in_vehicle(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_PED_IN_ANY_VEHICLE, &[h.0[0], h.0[1], 0, 0, 0])
    }

    pub fn indoors(&mut self, h: Handle) -> bool {
        self.call(&c::GET_INTERIOR_FROM_ENTITY, &h.0).is_some_and(|r| r[0] as u32 != 0)
    }

    pub fn model(&mut self, h: Handle) -> u64 {
        self.call(&c::GET_ENTITY_MODEL, &h.0).map_or(0, |r| r[0])
    }

    pub fn hour(&mut self) -> Option<i32> {
        self.call(&c::GET_CLOCK_HOURS, &[]).map(|r| r[0] as i32).filter(|h| (0..24).contains(h))
    }

    pub fn wanted(&mut self, h: Handle) -> i32 {
        self.call(&c::GET_PLAYER_WANTED_LEVEL, &h.0).map_or(0, |r| r[0] as i32)
    }

    pub fn faded(&mut self) -> bool {
        self.yes(&c::IS_SCREEN_FADED_OUT, &[])
    }

    pub fn on_mission(&mut self) -> bool {
        self.yes(&c::VISE_IS_MISSION_ACTIVE, &[])
    }

    /// Height of the ground under a point at most a few metres above it.
    pub fn ground(&mut self, p: V3) -> Option<f32> {
        if !sane(p) {
            self.no(&c::GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD);
            return None;
        }
        let (mut z, mut n) = (Out::new(), Out::new());
        let (zp, np) = (z.ptr(), n.ptr());
        let hit = self.yes(&c::GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD, &[xy(p), f(p[2]), zp, np]);
        let v = z.f32(0);
        (hit && v.is_finite() && (p[2] - v).abs() < 50.0).then_some(v)
    }

    pub fn on_road(&mut self, p: V3) -> bool {
        self.yes(&c::IS_POINT_ON_ROAD, &[xy(p), f(p[2])])
    }

    // --- models, people, things ---

    pub fn request_model(&mut self, model: u64) -> bool {
        if model == 0 || !self.yes(&c::IS_MODEL_VALID, &[model]) {
            return false;
        }
        self.call(&c::REQUEST_MODEL, &[model]).is_some()
    }

    pub fn model_loaded(&mut self, model: u64) -> bool {
        self.yes(&c::HAS_MODEL_LOADED, &[model])
    }

    pub fn release_model(&mut self, model: u64) {
        self.call(&c::SET_MODEL_AS_NO_LONGER_NEEDED, &[model]);
    }

    pub fn model_size(&mut self, model: u64) -> Option<(V3, V3)> {
        let (mut a, mut b) = (Out::new(), Out::new());
        let (ap, bp) = (a.ptr(), b.ptr());
        self.call(&c::GET_MODEL_DIMENSIONS, &[model, ap, bp])?;
        let low = [a.f32(0), a.f32(4), a.f32(8)];
        let high = [b.f32(0), b.f32(4), b.f32(8)];
        (0..3).all(|k| low[k].is_finite() && high[k].is_finite() && high[k] >= low[k] && high[k] - low[k] < 50.0).then_some((low, high))
    }

    pub fn create_ped(&mut self, model: u64, at: V3, heading: f32) -> bool {
        if model == 0 || !sane(at) {
            self.no(&c::VISE_CREATE_PED);
            return false;
        }
        self.call(&c::VISE_CREATE_PED, &[model, xy(at), f(at[2]), f(angle(heading))]).is_some_and(|r| r[0] as i32 == 1)
    }

    pub fn create_object(&mut self, model: u64, at: V3) -> bool {
        if model == 0 || !sane(at) {
            self.no(&c::VISE_CREATE_OBJECT);
            return false;
        }
        self.call(&c::VISE_CREATE_OBJECT, &[model, xy(at), f(at[2]), 0]).is_some_and(|r| r[0] as i32 == 1)
    }

    /// The object itself comes back, however far away it stands.
    pub fn order_object(&mut self, model: u64, at: V3) -> Order {
        if model == 0 || !sane(at) {
            self.no(&c::CREATE_OBJECT_NO_OFFSET);
            return Order::No;
        }
        self.back.order(model, [xy(at), f(at[2])])
    }

    pub fn ordered(&mut self, ticket: u64) -> Made {
        self.back.look(ticket)
    }

    /// The pause menu or the map is open.
    pub fn paused(&mut self) -> bool {
        self.number(&c::GET_PAUSE_STATE_FLAGS) > 0
    }

    pub fn loading(&mut self) -> bool {
        self.yes(&c::GET_IS_LOADING_SCREEN_ACTIVE, &[])
    }

    /// The player does not see the world: a load, black, or the change to the other one of the two.
    pub fn covered(&mut self) -> bool {
        self.loading() || self.yes(&c::IS_PLAYER_SWITCH_IN_PROGRESS, &[]) || !self.not_denied(&c::IS_SCREEN_FADED_IN) || self.player().is_none()
    }

    /// The view is the player's own and the world around is there. While aiming the game may say no.
    pub fn own_view(&mut self) -> bool {
        !self.yes(&c::IS_LOAD_SCENE_ACTIVE, &[]) && self.not_denied(&c::IS_GAMEPLAY_CAM_RENDERING)
    }

    /// Yes, or no answer at all: a command that is missing must not keep the mod silent for good.
    fn not_denied(&mut self, cmd: &'static Cmd) -> bool {
        self.call(cmd, &[]).is_none_or(|r| r[0] & 0xFF != 0)
    }

    fn number(&mut self, cmd: &'static Cmd) -> i32 {
        self.call(cmd, &[]).map_or(0, |r| r[0] as i32)
    }

    pub fn closest_ped(&mut self, at: V3, radius: f32) -> Option<Handle> {
        if !sane(at) {
            return None;
        }
        let mut out = Out::new();
        let p = out.ptr();
        let found = self.yes(&c::GET_CLOSEST_PED, &[xy(at), f(at[2]), f(radius.clamp(0.1, 50.0)), 1, 1, p, 0, 0, 0, 0]);
        found.then(|| Handle([out.u64(0), out.u64(8)])).and_then(Handle::some)
    }

    pub fn closest_object(&mut self, at: V3, radius: f32, model: u64) -> Option<Handle> {
        if !sane(at) {
            return None;
        }
        let r = self.call(&c::GET_CLOSEST_OBJECT_OF_TYPE, &[xy(at), f(at[2]), f(radius.clamp(0.1, 50.0)), model, 0, 0])?;
        Handle([r[0], r[1]]).some()
    }

    pub fn keep(&mut self, h: Handle) {
        self.call(&c::SET_ENTITY_AS_MISSION_ENTITY, &[h.0[0], h.0[1], 1, 1]);
    }

    pub fn delete_ped(&mut self, h: Handle) {
        // The command clears the handle it is pointed at.
        let mut b = Out::new();
        b.handle(0, h);
        let p = b.ptr();
        self.call(&c::DELETE_PED, &[p]);
    }

    pub fn delete_object(&mut self, h: Handle) {
        let mut b = Out::new();
        b.handle(0, h);
        let p = b.ptr();
        self.call(&c::DELETE_OBJECT, &[p]);
    }

    pub fn let_go(&mut self, h: Handle) {
        let mut b = Out::new();
        b.handle(0, h);
        let p = b.ptr();
        self.call(&c::SET_PED_AS_NO_LONGER_NEEDED, &[p]);
    }

    pub fn place(&mut self, h: Handle, at: V3, heading: f32) {
        if !sane(at) {
            self.no(&c::SET_ENTITY_COORDS_NO_OFFSET);
            return;
        }
        self.call(&c::SET_ENTITY_COORDS_NO_OFFSET, &[h.0[0], h.0[1], xy(at), f(at[2]), 0, 0, 0, f(-1.0)]);
        self.turn(h, heading);
    }

    pub fn turn(&mut self, h: Handle, heading: f32) {
        self.call(&c::SET_ENTITY_HEADING, &[h.0[0], h.0[1], f(angle(heading))]);
    }

    pub fn freeze(&mut self, h: Handle, on: bool) {
        self.call(&c::FREEZE_ENTITY_POSITION, &[h.0[0], h.0[1], on as u64]);
    }

    // --- health ---

    pub fn set_health(&mut self, h: Handle, v: i32) {
        // Below zero is ignored by the game, zero would kill.
        self.call(&c::SET_ENTITY_HEALTH, &[h.0[0], h.0[1], i(v.clamp(1, 10_000)), 0, 0, 0, 0]);
    }

    pub fn set_max_health(&mut self, h: Handle, v: i32) {
        self.call(&c::SET_ENTITY_MAX_HEALTH, &[h.0[0], h.0[1], i(v.clamp(1, 10_000))]);
    }

    /// Dead, or as good as.
    pub fn finished(&mut self, h: Handle) -> bool {
        self.dead(h) || self.yes(&c::IS_PED_FATALLY_INJURED, &h.0)
    }

    /// Out cold the way the game does it by itself, whatever the health says.
    pub fn senseless(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_PED_INCAPACITATED, &h.0) || self.yes(&c::IS_PED_LYING_DOWN, &h.0)
    }

    pub fn flees(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_PED_FLEEING, &h.0)
    }

    pub fn revive(&mut self, h: Handle) {
        self.call(&c::RESURRECT_PED, &h.0);
        self.call(&c::REVIVE_INJURED_PED, &h.0);
    }

    /// The game wants to knock somebody out on its own. First only that is taken back, so the body still reels from the blow.
    pub fn refuse(&mut self, h: Handle, full: i32) {
        // The health first: the game only lifts a knockout from somebody who has some.
        self.set_health(h, full);
        self.wake(h);
    }

    /// The knockout came all the same: ended, in a way that lets the body move on from the pose it is in. To cut all its
    /// tasks at once would put it into the basic pose from one frame to the next. No order here: whoever was just hit
    /// does not hit back at once.
    pub fn turn_down(&mut self, h: Handle, full: i32) {
        if self.finished(h) {
            self.revive(h);
        }
        self.refuse(h, full);
        self.call(&c::TASK_KNOCKED_OUT_SET_DURATION, &[h.0[0], h.0[1], i(100)]);
        self.release(h);
        self.call(&c::CLEAR_PED_TASKS, &[h.0[0], h.0[1], 0]);
        self.make_fighter(h);
    }

    /// Said again and again, because the game forgets it.
    pub fn no_knockout(&mut self, h: Handle) {
        self.call(&c::SET_PED_CAN_BE_INCAPACITATED, &[h.0[0], h.0[1], 0]);
    }

    /// Goes limp and stays on the floor until `release`. Without a knockout: from that the game lets nobody get up while
    /// somebody stands close by, and in a cage somebody always does.
    pub fn drop_down(&mut self, h: Handle, player: bool) {
        if !player {
            self.stop_tasks(h);
            self.call(&c::SET_PED_CAN_RAGDOLL, &[h.0[0], h.0[1], 1]);
            self.call(&c::CLEAR_RAGDOLL_BLOCKING_FLAGS, &[h.0[0], h.0[1], 0x3EFFF]);
        }
        self.call(&c::BLOCK_PED_GETUP_FOR_TIME, &[h.0[0], h.0[1], i(20_000)]);
        let mut b = Out::new();
        // Kind, shortest and longest time. After the longest only the lock keeps the body down.
        b.put(0, &joaat("relax").to_le_bytes());
        b.put(4, &800i32.to_le_bytes());
        b.put(8, &1500i32.to_le_bytes());
        let p = b.ptr();
        self.call(&c::REQUEST_RAGDOLL_FOR_PED, &[h.0[0], h.0[1], p]);
    }

    /// Opens the lock: the game plays its own way of getting up.
    pub fn release(&mut self, h: Handle) {
        self.call(&c::UNBLOCK_PED_GETUP, &h.0);
    }

    /// No blow of the game's own makes the body go limp. `drop_down` allows it again for a knockdown of the bout.
    pub fn stays_up(&mut self, h: Handle) {
        self.call(&c::SET_PED_CAN_RAGDOLL, &[h.0[0], h.0[1], 0]);
    }

    /// The game's knockout, for a body that does not go limp when asked.
    pub fn knock_down(&mut self, h: Handle, ms: i32) {
        self.call(&c::TASK_KNOCKED_OUT, &[h.0[0], h.0[1], i(ms.clamp(0, 20_000)), 0]);
    }

    /// The way back from the game's knockout. Said once: every further word starts the getting up over.
    pub fn let_up(&mut self, h: Handle) {
        if self.knocked_out(h) || self.out(h) {
            self.wake(h);
        }
        self.release(h);
        self.call(&c::CLEAR_PED_TASKS, &[h.0[0], h.0[1], 0]);
    }

    /// Nobody can hurt them.
    pub fn guard(&mut self, h: Handle, on: bool) {
        self.sure(&c::SET_ENTITY_INVINCIBLE, &[h.0[0], h.0[1], on as u64]);
    }

    pub fn wake(&mut self, h: Handle) {
        self.call(&c::REMOVE_KNOCKED_OUT_STATE, &h.0);
    }

    /// A little real damage, so a blow is felt where the game shows it.
    pub fn nick(&mut self, h: Handle, by: Handle, amount: i32) {
        self.call(&c::APPLY_DAMAGE_TO_PED, &[h.0[0], h.0[1], i(amount.clamp(1, 10)), i(-1), by.0[0], by.0[1], 0, joaat("WEAPON_UNARMED") as u64]);
    }

    // --- orders ---

    /// Ready to fight, will not run, will not listen to the street.
    pub fn make_fighter(&mut self, h: Handle) {
        let [a, b] = h.0;
        self.call(&c::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[a, b, 1]);
        self.call(&c::SET_PED_FLEE_ATTRIBUTES, &[a, b, 0x7FF, 0]);
        // 5: always fights, 46: fights armed people as well, 17: always flees.
        for (n, on) in [(5, 1), (46, 1), (17, 0)] {
            self.call(&c::SET_PED_COMBAT_ATTRIBUTES, &[a, b, n, on]);
        }
        self.call(&c::SET_PED_CAN_BE_INCAPACITATED, &[a, b, 0]);
        self.stays_up(h);
        self.call(&c::SET_PED_MELEE_ONLY, &[a, b, 1]);
        self.call(&c::SET_PED_KEEP_TASK, &[a, b, 1]);
        self.call(&c::SET_PED_DIES_WHEN_INJURED, &[a, b, 0]);
        self.call(&c::SET_PED_COMBAT_RANGE, &[a, b, 0]);
        self.call(&c::SET_PED_COMBAT_ABILITY, &[a, b, 2]);
        self.go_for_it(h);
        self.call(&c::SET_PED_DROPS_WEAPONS_WHEN_DEAD, &[a, b, 0, 0]);
        self.bare_hands(h);
        self.call(&c::CONCEAL_PED_WEAPON, &[a, b, 1]);
    }

    /// Walks up to the opponent instead of waiting for them.
    pub fn go_for_it(&mut self, h: Handle) {
        self.call(&c::SET_PED_COMBAT_MOVEMENT, &[h.0[0], h.0[1], 3]);
    }

    /// Stands in the cage without being part of the fight: cannot be hurt, aimed at or knocked over. On the
    /// player's side, so no punch goes for them.
    pub fn neutral(&mut self, h: Handle, player: Option<Handle>) {
        let [a, b] = h.0;
        self.guard(h, true);
        self.call(&c::SET_PED_CAN_RAGDOLL, &[a, b, 0]);
        self.call(&c::SET_ENTITY_CAN_BE_DAMAGED, &[a, b, 0]);
        self.call(&c::SET_ENTITY_TARGETTABLE, &[a, b, 0, 0]);
        self.call(&c::SET_SHOULD_ENTITY_BE_TARGETTABLE, &[a, b, 0]);
        if let Some(p) = player {
            if let Some(side) = self.call(&c::GET_PED_RELATIONSHIP_GROUP_HASH, &p.0) {
                self.call(&c::SET_PED_RELATIONSHIP_GROUP_HASH, &[a, b, side[0] as u32 as u64]);
            }
        }
    }

    pub fn solid(&mut self, h: Handle) {
        self.call(&c::SET_ENTITY_COLLISION, &[h.0[0], h.0[1], 1, 1, 1]);
    }

    pub fn face(&mut self, h: Handle, at: V3, ms: i32) {
        if sane(at) {
            self.call(&c::TASK_TURN_PED_TO_FACE_COORD, &[h.0[0], h.0[1], xy(at), f(at[2]), i(ms)]);
        }
    }

    pub fn calm(&mut self, h: Handle) {
        self.call(&c::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &[h.0[0], h.0[1], 1]);
        self.call(&c::SET_PED_FLEE_ATTRIBUTES, &[h.0[0], h.0[1], 0x7FF, 0]);
    }

    pub fn bare_hands(&mut self, h: Handle) {
        self.call(&c::SET_CURRENT_PED_WEAPON, &[h.0[0], h.0[1], joaat("WEAPON_UNARMED") as u64, 1, 0, 0, 0, 4]);
    }

    /// Straight into the melee task, with a first action when one is known.
    pub fn into_melee(&mut self, h: Handle, target: Handle, action: u32) {
        let mut b = Out::new();
        b.handle(0, h);
        b.handle(0x10, target);
        b.put(0x24, &action.to_le_bytes());
        b.put(0x34, &1.0f32.to_le_bytes());
        let p = b.ptr();
        self.call(&c::TASK_PUT_PED_DIRECTLY_INTO_MELEE, &[p]);
    }

    pub fn combat(&mut self, h: Handle, target: Handle) {
        self.call(&c::TASK_COMBAT_PED, &[h.0[0], h.0[1], target.0[0], target.0[1], 0, 16, 0, 0]);
    }

    /// Starts one melee action. False when the game does not take it now.
    pub fn strike(&mut self, h: Handle, action: u32) -> bool {
        action != 0 && self.yes(&c::SET_PED_MELEE_ACTION, &[h.0[0], h.0[1], action as u64])
    }

    pub fn walk(&mut self, h: Handle, to: V3, speed: f32, ms: i32) {
        if !sane(to) {
            self.no(&c::TASK_GO_STRAIGHT_TO_COORD);
            return;
        }
        // Speed and time share a cell. A time of zero makes the game drop the order.
        let ms = ms.clamp(500, 60_000);
        let pace = f(speed.clamp(0.5, 3.0)) | i(ms) << 32;
        self.call(&c::TASK_GO_STRAIGHT_TO_COORD, &[h.0[0], h.0[1], xy(to), f(to[2]), pace, 0, f(NO_HEADING), 0, 0, 0, 0, 0]);
    }

    pub fn scenario(&mut self, h: Handle, name: &str) {
        self.call(&c::TASK_START_SCENARIO_IN_PLACE_HASH, &[h.0[0], h.0[1], joaat(name) as u64, i(-1), 1, 0, 0, 0]);
    }

    pub fn stop_tasks(&mut self, h: Handle) {
        self.call(&c::CLEAR_PED_TASKS, &[h.0[0], h.0[1], 1]);
    }

    pub fn stop_now(&mut self, h: Handle) {
        self.call(&c::CLEAR_PED_TASKS_IMMEDIATELY, &[h.0[0], h.0[1], 0, 0]);
    }

    // --- the world around ---

    /// The police stay away. Returns how many stars were possible before.
    pub fn no_stars(&mut self, player: Handle) -> i32 {
        let most = self.call(&c::GET_MAX_WANTED_LEVEL, &[]).map_or(5, |r| r[0] as i32);
        self.call(&c::SET_MAX_WANTED_LEVEL, &[0]);
        // Only when there is something to clear: it takes everybody out of a fight.
        if self.wanted(player) > 0 {
            self.call(&c::CLEAR_PLAYER_WANTED_LEVEL, &player.0);
        }
        most
    }

    pub fn stars(&mut self, most: i32) {
        self.sure(&c::SET_MAX_WANTED_LEVEL, &[i(if (1..=6).contains(&most) { most } else { 5 })]);
    }

    /// Passers-by do not care, this frame.
    pub fn street_stays_calm(&mut self) {
        self.call(&c::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS_FOR_AMBIENT_PEDS_THIS_FRAME, &[1]);
    }

    /// Buttons that take a weapon out are dead, this frame.
    pub fn no_weapon_buttons(&mut self) {
        for name in WEAPON_BUTTONS {
            self.call(&c::DISABLE_CONTROL_ACTION, &[0, joaat(name) as u64, 0]);
        }
    }

    /// The player's fists are dead, this frame.
    pub fn no_punch(&mut self) {
        for name in PUNCH_BUTTONS {
            self.call(&c::DISABLE_CONTROL_ACTION, &[0, joaat(name) as u64, 0]);
        }
    }

    /// Warm light from above, this frame.
    pub fn lamp(&mut self, at: V3) {
        if sane(at) {
            self.call(&c::DRAW_LIGHT_WITH_RANGE, &[xy(at), f(at[2]), 255, 236, 205, f(14.0), f(6.0)]);
        }
    }

    /// A small warm light over somebody who is to be found at night.
    pub fn glow(&mut self, at: V3) {
        if sane(at) {
            self.call(&c::DRAW_LIGHT_WITH_RANGE, &[xy(at), f(at[2]), 255, 196, 120, f(4.5), f(9.0)]);
        }
    }

    /// Where on the screen a point of the world is, both from 0 to 1. `None` when it is behind the camera.
    pub fn on_screen(&mut self, at: V3) -> Option<[f32; 2]> {
        let mut b = Out::new();
        let p = b.ptr();
        if !sane(at) || !self.yes(&c::GET_SCREEN_COORD_FROM_WORLD_COORD, &[xy(at), f(at[2]), p, p + 16]) {
            return None;
        }
        let (x, y) = (b.f32(0), b.f32(16));
        ((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y)).then_some([x, y])
    }

    pub fn pace(&mut self, scale: f32) {
        self.sure(&c::SET_TIME_SCALE, &[f(scale.clamp(0.1, 1.0))]);
    }

    pub fn camera(&mut self, from: V3, at: V3, wide: f32) -> Option<u32> {
        let id = self.call(&c::CREATE_CAMERA, &[joaat("DEFAULT_SCRIPTED_CAMERA") as u64, 1])?[0] as u32;
        if id == 0 || id == u32::MAX {
            return None;
        }
        self.call(&c::SET_CAM_FOV, &[id as u64, f(wide.clamp(20.0, 90.0))]);
        self.aim_camera(id, from, at);
        self.call(&c::RENDER_SCRIPT_CAMS, &[1, 0, 0, 1, 0, 0]);
        Some(id)
    }

    pub fn aim_camera(&mut self, id: u32, from: V3, at: V3) {
        if sane(from) && sane(at) {
            self.call(&c::SET_CAM_COORD, &[id as u64, xy(from), f(from[2]), 1]);
            self.call(&c::POINT_CAM_AT_COORD, &[id as u64, xy(at), f(at[2])]);
        }
    }

    pub fn end_camera(&mut self, id: u32) {
        self.sure(&c::RENDER_SCRIPT_CAMS, &[0, 0, 0, 1, 0, 0]);
        self.call(&c::SET_CAM_ACTIVE, &[id as u64, 0]);
        self.sure(&c::DESTROY_CAM, &[id as u64, 0]);
    }

    /// The game's own radio plays from this thing.
    pub fn radio(&mut self, h: Handle, volume: f32) {
        if !self.yes(&c::GET_ENTITY_RADIO_IS_ON, &[h.0[0], h.0[1], 0]) {
            self.call(&c::SET_ENTITY_AUDIO_EMITTER_ENABLED, &[h.0[0], h.0[1], 0, 1]);
            self.call(&c::TURN_ENTITY_RADIO_ON, &[h.0[0], h.0[1], 0]);
        }
        self.call(&c::SET_ENTITY_RADIO_VOLUME, &[h.0[0], h.0[1], f(volume.clamp(0.0, 1.0)), 0]);
    }

    /// The station this thing plays, 0 without one.
    pub fn station(&mut self, h: Handle) -> u32 {
        self.call(&c::GET_ENTITY_RADIO_STATION, &[h.0[0], h.0[1], 0]).map_or(0, |r| r[0] as u32)
    }

    pub fn tune(&mut self, h: Handle, station: u32) -> &'static str {
        self.back.tune(h.0, station)
    }

    pub fn radio_off(&mut self, h: Handle) {
        if self.yes(&c::GET_ENTITY_RADIO_IS_ON, &[h.0[0], h.0[1], 0]) {
            self.call(&c::TURN_ENTITY_RADIO_OFF, &[h.0[0], h.0[1], 0]);
        }
    }

    /// The game's own subtitle line. `None` when it does not take it.
    pub fn subtitle(&mut self, text: &str, seconds: f32) -> Option<u32> {
        // '~' starts the game's text codes.
        let mut raw: Vec<u8> = text.chars().filter(|c| *c != '~' && !c.is_control()).take(200).collect::<String>().into_bytes();
        if raw.is_empty() {
            return None;
        }
        raw.push(0);
        let ms = (seconds.clamp(0.5, 10.0) * 1000.0) as i32;
        self.call(&c::VISE_SHOW_SUBTITLE, &[raw.as_ptr() as u64, i(ms)]).map(|r| r[0] as u32).filter(|id| *id != 0)
    }

    pub fn end_subtitle(&mut self, id: u32) {
        // Zero would remove a line of somebody else.
        if id != 0 {
            self.call(&c::VISE_CLEAR_SUBTITLE, &[id as u64]);
        }
    }

    pub fn shake(&mut self, strength: f32) {
        self.call(&c::SHAKE_GAMEPLAY_CAM, &[joaat("JOLT_SHAKE") as u64, f(strength.clamp(0.0, 1.0))]);
    }

    /// Nobody holds the bouts against the player.
    pub fn blind_eye(&mut self, player: Handle, on: bool) {
        self.sure(&c::SET_ALL_PEDS_IGNORE_PED_CRIMES, &[player.0[0], player.0[1], on as u64]);
    }

    /// Has to be repeated every frame and ends by itself.
    pub fn no_incidents_now(&mut self) {
        self.call(&c::DISABLE_INCIDENTS_THIS_FRAME, &[]);
    }

    /// On the big map, and on the radar only when close.
    pub fn add_blip(&mut self, at: V3, name: &str) -> Option<u32> {
        if !sane(at) {
            self.no(&c::BLIP_ADD_FOR_COORDS);
            return None;
        }
        let id = self.call(&c::BLIP_ADD_FOR_COORDS, &[BLIP_STYLE as u64, xy(at), f(at[2])])?[0] as u32;
        if id == 0 {
            return None;
        }
        self.call(&c::BLIP_ADD_MODIFIER, &[id as u64, SHORT_RANGE as u64]);
        self.call(&c::SET_BLIP_SPRITE, &[id as u64, BLIP_FIST as u64, 0]);
        self.call(&c::BLIP_ADD_MODIFIER, &[id as u64, BLIP_GOLD as u64]);
        let text = Text::new(name);
        let value = Value { unused: [0; 3], text: &text };
        self.call(&c::BLIP_SET_TEXT, &[id as u64, &raw const value as u64]);
        Some(id)
    }

    /// Pins go away with the game script they were made under. Asked by place, which works from every script.
    pub fn blip_there(&mut self, id: u32) -> bool {
        // An unanswered question is no reason to make a second pin.
        self.call(&c::GET_BLIP_COORDS, &[id as u64]).is_none_or(|r| r[0] != 0 || r[1] as u32 != 0)
    }

    /// People ordered through VISE arrive hidden.
    pub fn show(&mut self, h: Handle) {
        self.call(&c::SET_ENTITY_VISIBLE, &[h.0[0], h.0[1], 1]);
        self.call(&c::SET_ENTITY_ALPHA, &[h.0[0], h.0[1], 255, 0]);
    }

    pub fn visible(&mut self, h: Handle) -> bool {
        self.yes(&c::IS_ENTITY_VISIBLE, &h.0)
    }

    pub fn light(&mut self, h: Handle) {
        self.call(&c::SET_ENTITY_LIGHTS, &[h.0[0], h.0[1], 1]);
    }

    pub fn remove_blip(&mut self, id: u32) {
        let mut b = Out::new();
        b.put(0, &id.to_le_bytes());
        let p = b.ptr();
        self.call(&c::REMOVE_BLIP, &[p]);
    }

    /// Money in the wallet, `None` when it cannot be reached right now.
    pub fn cash(&mut self) -> Option<i64> {
        self.move_cash(0)
    }

    /// Adds or takes money and tells the new balance.
    pub fn move_cash(&mut self, delta: i64) -> Option<i64> {
        if delta.abs() > 100_000 {
            self.no(&c::VISE_ADD_CASH);
            return None;
        }
        self.call(&c::VISE_ADD_CASH, &[WALLET as u64, delta as u64]).map(|r| r[0] as i64).filter(|b| *b >= 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_hash_like_the_game() {
        assert_eq!(joaat("WEAPON_UNARMED"), 0xA271_9263);
        assert_eq!(joaat("blip_modifier_short_range"), SHORT_RANGE);
    }

    #[test]
    fn angles_are_radians() {
        assert!((angle(7.0) - (7.0 - std::f32::consts::TAU)).abs() < 1e-5);
        assert_eq!(angle(f32::NAN), 0.0);
        assert!(angle(1e9).abs() <= std::f32::consts::PI);
    }
}
