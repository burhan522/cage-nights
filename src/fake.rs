//! A stand-in for the game that takes the same hashes and argument cells as the real one and complains about values the
//! real one would drop, clamp or crash on. The limits come from reading the game's code, see PRUEFUNG.md.
use crate::commands::{self as c, Cmd};
use crate::game::{Backend, Game, Handle, Made, Order, joaat};
use crate::logic::bout::{End, How, Side};
use crate::logic::career;
use crate::logic::ring::{V3, flat, heading, turn};
use crate::logic::rng::Rng;
use crate::logic::roster::{CROWD, fighters};
use crate::places::PLACES;
use crate::show::{Input, Press, Settings, Show, Wants};
use crate::sound::Sound;
use crate::stage::{BOARDS, HOST, REFEREES};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    None,
    Fight(u64),
    Walk(V3, f32),
    Scene,
}

#[derive(Clone, Debug)]
struct Thing {
    model: u64,
    object: bool,
    at: V3,
    v: V3,
    heading: f32,
    health: i32,
    max: i32,
    task: Task,
    swing: Option<(u32, f32, bool)>,
    since: f32,
    limp: f32,
    /// On the way up. Whoever is told to get up again meanwhile starts over.
    rising: f32,
    /// Getting up is locked for this long.
    held: f32,
    /// The scenario they were last given.
    act: u64,
    /// Since the last blow of the player.
    hit: f32,
    cold: bool,
    frozen: bool,
    /// Without a body: nothing can hit it, and it falls when it is not held.
    ours: bool,
}

struct World {
    things: BTreeMap<u64, Thing>,
    next: u64,
    /// Objects can be ordered by ticket. If not, they have to be searched for, which works only close by.
    direct: bool,
    /// Models that never load.
    missing: Vec<u64>,
    radios: BTreeSet<u64>,
    stations: BTreeMap<u64, u32>,
    clock: f32,
    tickets: BTreeMap<u64, (f32, Thing)>,
    paused: bool,
    loading: bool,
    /// Not black and no loading screen, but not faded in yet.
    dim: bool,
    switching: bool,
    streaming: bool,
    filmed: bool,
    /// The game itself knocks out whoever the player hits.
    brutal: bool,
    soon: Vec<(f32, u64, V3, f32, bool)>,
    cash: i64,
    hour: i32,
    mission: bool,
    vehicle: bool,
    faded: bool,
    wanted: i32,
    ignored: bool,
    blips: BTreeMap<u32, (V3, bool, String)>,
    /// People who can be seen.
    seen: BTreeSet<u64>,
    /// Fighters are called busy for good after their first swing.
    hangs: bool,
    godmode: bool,
    /// Actions fighters of this world can start.
    moves: Vec<u32>,
    /// Nobody gets up by themselves, however often they are let go of.
    stubborn: bool,
    /// Nobody goes limp when asked.
    stiff: bool,
    /// Marks stay behind after a blow: lying down for a while, in a fight for good. The knockout ends only with its task.
    haunted: bool,
    /// The player holds a gun.
    gun: bool,
    /// The fists are locked this frame, and how many punches that stopped.
    no_punch: bool,
    held_back: u32,
    /// The test itself throws people on the floor.
    floors: bool,
    /// Somebody on the floor stood there from one frame to the next.
    snaps: u32,
    max_wanted: i32,
    pace: f32,
    cams: BTreeSet<u32>,
    filming: bool,
    guarded: BTreeSet<u64>,
    lamp: u32,
    /// Fighters never swing by themselves or on order.
    pacifist: bool,
    /// The game never tells that somebody swings.
    blind: bool,
    no_peds: bool,
    no_panels: bool,
    wallet_shut: bool,
    slope: bool,
    /// Every n-th command fails.
    flaky: u32,
    calls: u32,
    requested: BTreeMap<u64, i32>,
    aborted: u32,
    wrong: Vec<String>,
    captions: Vec<String>,
    rng: Rng,
}

const ME: u64 = 1;

impl World {
    fn new() -> Self {
        let mut things = BTreeMap::new();
        things.insert(ME, Thing {
            model: 7, object: false, at: [500.0, 500.0, 11.0], v: [0.0; 3], heading: 1.0, health: 200, max: 200, task: Task::None, swing: None, since: 0.0,
            limp: 0.0, rising: 0.0, held: 0.0, act: 0, hit: 99.0, cold: false, frozen: false, ours: false,
        });
        let strikes = include_bytes!("../data/strikes.bin");
        let pick = |i: usize| u32::from_le_bytes(strikes[i * 4..i * 4 + 4].try_into().unwrap());
        Self {
            things, next: 100, direct: true, missing: Vec::new(), radios: BTreeSet::new(), stations: BTreeMap::new(), clock: 0.0, tickets: BTreeMap::new(), paused: false, loading: false, dim: false, switching: false, streaming: false, filmed: false, brutal: false, soon: Vec::new(), cash: 5000, hour: 22, mission: false, vehicle: false, faded: false, wanted: 0, ignored: false,
            blips: BTreeMap::new(), seen: BTreeSet::new(), hangs: false, godmode: false, moves: vec![pick(700), pick(90), pick(1100)], stubborn: false, stiff: false, haunted: false, gun: false, no_punch: false, held_back: 0, snaps: 0, floors: false, max_wanted: 5, pace: 1.0, cams: BTreeSet::new(), filming: false, guarded: BTreeSet::new(), lamp: 0, pacifist: false, blind: false, no_peds: false, no_panels: false,
            wallet_shut: false, slope: false, flaky: 0, calls: 0, requested: BTreeMap::new(), aborted: 0, wrong: Vec::new(), captions: Vec::new(), rng: Rng::new(3),
        }
    }

    fn bad(&mut self, text: String) {
        if self.wrong.len() < 20 {
            self.wrong.push(text);
        }
    }

    fn me(&mut self) -> &mut Thing {
        self.things.get_mut(&ME).unwrap()
    }

    fn ground(&self, p: V3) -> f32 {
        if let Some(place) = PLACES.iter().find(|x| flat(x.at, p) < 60.0) {
            return place.at[2];
        }
        if self.slope { 10.0 + (p[0] - 500.0) * 0.3 } else { 10.0 }
    }

    fn step(&mut self, dt: f32) {
        if self.paused {
            return;
        }
        self.clock += dt;
        for s in &mut self.soon {
            s.0 -= dt;
        }
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.soon).into_iter().partition(|s| s.0 <= 0.0);
        self.soon = later;
        for (_, model, at, h, object) in now {
            self.next += 1;
            self.things.insert(self.next, Thing {
                model, object, at, v: [0.0; 3], heading: h, health: 200, max: 200, task: Task::None, swing: None, since: 0.0, limp: 0.0, rising: 0.0, held: 0.0, act: 0, hit: 99.0, cold: false,
                frozen: false, ours: false,
            });
        }
        let ids: Vec<u64> = self.things.keys().copied().collect();
        let mut blows = Vec::new();
        for id in ids {
            let mut t = self.things[&id].clone();
            if t.object || t.health <= 0 {
                continue;
            }
            t.since += dt;
            t.held = (t.held - dt).max(0.0);
            t.hit += dt;
            if t.limp > 0.0 {
                // The lock keeps the body down. Without it the game's own way up follows.
                t.limp = if t.held > 0.0 { (t.limp - dt).max(dt) } else { (t.limp - dt).max(0.0) };
                if t.limp <= 0.0 {
                    t.rising = 1.8;
                }
            }
            t.rising = (t.rising - dt).max(0.0);
            if let Some((_, left, landed)) = t.swing.as_mut() {
                *left -= dt;
                if *left < 0.45 && !*landed {
                    *landed = true;
                    if id != ME && self.rng.chance(0.15) {
                        blows.push(id);
                    }
                }
                if *left <= 0.0 {
                    t.swing = None;
                }
            }
            let old = t.at;
            if id != ME && t.limp <= 0.0 && !t.cold {
                let to = match t.task {
                    Task::Fight(foe) => self.things.get(&foe).map(|f| (f.at, 1.2)),
                    Task::Walk(to, left) => {
                        t.task = if left > dt { Task::Walk(to, left - dt) } else { Task::None };
                        Some((to, 0.2))
                    }
                    _ => None,
                };
                if let Some((to, near)) = to {
                    let d = flat(t.at, to);
                    t.heading = heading(t.at, to);
                    if d > near && t.swing.is_none() {
                        let s = (2.5 * dt).min(d - near) / d;
                        t.at[0] += (to[0] - t.at[0]) * s;
                        t.at[1] += (to[1] - t.at[1]) * s;
                    }
                    if matches!(t.task, Task::Fight(_)) && d < 1.6 && t.swing.is_none() && t.since > 4.0 && !self.pacifist && self.rng.chance(0.02) {
                        t.swing = Some((self.moves[0], 0.8, false));
                        t.since = 0.0;
                    }
                }
            }
            if id != ME {
                t.v = [0, 1, 2].map(|i| (t.at[i] - old[i]) / dt);
            }
            self.things.insert(id, t);
        }
        for id in blows {
            let Task::Fight(foe) = self.things[&id].task else { continue };
            let close = self.things.get(&foe).is_some_and(|f| flat(f.at, self.things[&id].at) < 1.7);
            if close && !(foe == ME && self.godmode) {
                self.things.get_mut(&foe).unwrap().health -= 12;
            }
        }
    }

    /// The player hits whoever is in front, in the way the game does: several cuts.
    fn punch(&mut self, power: i32) {
        let me = self.things[&ME].at;
        self.me().swing = Some((0xAABB, 0.7, true));
        if self.no_punch {
            self.held_back += 1;
            return;
        }
        // Whoever is nearest in front takes it.
        let looks = self.things[&ME].heading;
        let front = |t: &Thing| turn(heading(me, t.at), looks) < 1.05;
        let foe = self.things.iter().filter(|(i, t)| **i != ME && !t.object && flat(t.at, me) < 1.7 && front(t)).min_by(|a, b| flat(a.1.at, me).total_cmp(&flat(b.1.at, me))).map(|(i, _)| *i);
        if let Some(t) = foe.and_then(|f| self.things.get_mut(&f)) {
            t.health -= power;
            t.hit = 0.0;
            t.cold |= self.brutal;
            if REFEREES.contains(&t.model) || t.model == HOST {
                self.wrong.push("somebody hit the referee or Crane".into());
            }
        }
    }
}

struct Fake(Rc<RefCell<World>>);

impl World {
    fn thing(model: u64, object: bool, at: V3, heading: f32) -> Thing {
        Thing {
            model, object, at, v: [0.0; 3], heading, health: 200, max: 200, task: Task::None, swing: None, since: 0.0, limp: 0.0, rising: 0.0, held: 0.0, act: 0, hit: 99.0, cold: false,
            frozen: false, ours: false,
        }
    }
}

fn fl(v: u64) -> f32 {
    f32::from_bits(v as u32)
}

fn v3(a: u64, b: u64) -> V3 {
    [fl(a), fl(a >> 32), fl(b)]
}

unsafe fn read<T: Copy>(p: u64, at: u64) -> T {
    unsafe { ((p + at) as *const T).read_unaligned() }
}

unsafe fn write<T>(p: u64, at: u64, v: T) {
    unsafe { ((p + at) as *mut T).write_unaligned(v) }
}

impl Backend for Fake {
    fn order(&mut self, model: u64, at: [u64; 2]) -> Order {
        let mut w = self.0.borrow_mut();
        if !w.direct {
            return Order::No;
        }
        w.next += 1;
        // Now and then the game says no, or needs another moment.
        if w.next.is_multiple_of(7) {
            return Order::Later;
        }
        let ticket = w.next;
        let t = World::thing(model, true, v3(at[0], at[1]), 0.0);
        let due = w.clock + 0.2;
        w.tickets.insert(ticket, (due, t));
        Order::Ticket(ticket)
    }

    fn tune(&mut self, who: [u64; 2], station: u32) -> &'static str {
        let mut w = self.0.borrow_mut();
        if !w.radios.contains(&who[0]) {
            w.bad("a silent speaker was tuned".into());
        }
        w.stations.insert(who[0], station);
        "left with the speaker"
    }

    fn look(&mut self, ticket: u64) -> Made {
        let mut w = self.0.borrow_mut();
        let Some((due, _)) = w.tickets.get(&ticket) else {
            w.bad("a ticket used twice".into());
            return Made::Lost;
        };
        if *due > w.clock {
            return Made::Wait;
        }
        let (_, t) = w.tickets.remove(&ticket).unwrap();
        if ticket.is_multiple_of(11) {
            return Made::Lost;
        }
        w.next += 1;
        let id = w.next;
        w.things.insert(id, t);
        Made::Here(Handle([id, 0]))
    }

    fn call(&mut self, cmd: &'static Cmd, a: &[u64]) -> Option<[u64; 4]> {
        let mut w = self.0.borrow_mut();
        let w = &mut *w;
        w.calls += 1;
        if a.len() != cmd.cells {
            w.bad(format!("{} got {} cells", cmd.name, a.len()));
            return None;
        }
        if w.flaky > 0 && w.calls.is_multiple_of(w.flaky) {
            return None;
        }
        let is = |x: &Cmd| x.hash == cmd.hash;
        let one = |v: u64| Some([v, 0, 0, 0]);
        let pack = |p: V3| Some([p[0].to_bits() as u64 | (p[1].to_bits() as u64) << 32, p[2].to_bits() as u64, 0, 0]);
        let short = cmd.name.split("::").nth(1).unwrap();

        // Commands without a person or thing.
        if is(&c::PLAYER_PED_ID) { return one(if w.things.contains_key(&ME) { ME } else { 0 }); }
        if is(&c::GET_CLOCK_HOURS) { return one(w.hour as u64); }
        if is(&c::IS_SCREEN_FADED_OUT) { return one(w.faded as u64); }
        if is(&c::GET_PAUSE_STATE_FLAGS) { return one(if w.paused { 4 } else { 0 }); }
        if is(&c::IS_SCREEN_FADED_IN) { return one((!w.faded && !w.dim) as u64); }
        if is(&c::IS_PLAYER_SWITCH_IN_PROGRESS) { return one(w.switching as u64); }
        if is(&c::IS_LOAD_SCENE_ACTIVE) { return one(w.streaming as u64); }
        if is(&c::IS_GAMEPLAY_CAM_RENDERING) { return one(!w.filmed as u64); }
        if is(&c::GET_IS_LOADING_SCREEN_ACTIVE) { return one(w.loading as u64); }
        if w.paused { w.bad(format!("{} while the game is paused", cmd.name)); }
        if is(&c::VISE_IS_MISSION_ACTIVE) { return one(w.mission as u64); }
        if is(&c::DISABLE_INCIDENTS_THIS_FRAME) { return one(0); }
        if is(&c::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS_FOR_AMBIENT_PEDS_THIS_FRAME) { return one(0); }
        if is(&c::GET_MAX_WANTED_LEVEL) { return one(w.max_wanted as u64); }
        if is(&c::SET_MAX_WANTED_LEVEL) { w.max_wanted = a[0] as i32; return one(0); }
        if is(&c::DISABLE_CONTROL_ACTION) { if a[0] != 0 || a[2] != 0 { w.bad("control".into()); } w.no_punch |= a[1] == crate::game::joaat("INPUT_MELEE_ATTACK") as u64; return one(0); }
        if is(&c::DRAW_LIGHT_WITH_RANGE) { if a[2] != 255 { w.bad("light".into()); } if fl(a[5]) == 14.0 { w.lamp += 1; } return one(0); }
        if is(&c::GET_SCREEN_COORD_FROM_WORLD_COORD) { unsafe { *(a[2] as *mut f32) = 0.5; *(a[3] as *mut f32) = 0.4; } return one(1); }
        if is(&c::SET_TIME_SCALE) { w.pace = fl(a[0]); return one(0); }
        if is(&c::CREATE_CAMERA) { w.next += 1; let id = w.next as u32; w.cams.insert(id); return one(id as u64); }
        if is(&c::RENDER_SCRIPT_CAMS) { w.filming = a[0] != 0; return one(0); }
        if [&c::SET_CAM_COORD, &c::POINT_CAM_AT_COORD, &c::SET_CAM_FOV, &c::SET_CAM_ACTIVE, &c::DESTROY_CAM].iter().any(|x| is(x)) {
            if !w.cams.contains(&(a[0] as u32)) { w.bad("no such camera".into()); }
            if is(&c::DESTROY_CAM) { w.cams.remove(&(a[0] as u32)); }
            return one(0);
        }
        if is(&c::SHAKE_GAMEPLAY_CAM) {
            if a[0] as u32 != joaat("JOLT_SHAKE") || !(0.0..=1.0).contains(&fl(a[1])) { w.bad(format!("shake {a:?}")); }
            return one(0);
        }
        if is(&c::IS_MODEL_VALID) {
            let known = CROWD.contains(&a[0]) || crate::logic::roster::is_look(a[0]) || a[0] == HOST || REFEREES.contains(&a[0]) || BOARDS.contains(&a[0]) && !w.no_panels || PLACES.iter().any(|p| p.things.iter().any(|t| t.0 == a[0]));
            return one(known as u64);
        }
        if is(&c::REQUEST_MODEL) { if !w.missing.contains(&a[0]) { w.requested.insert(a[0], 1); } return one(0); }
        if is(&c::SET_MODEL_AS_NO_LONGER_NEEDED) { w.requested.insert(a[0], 0); return one(0); }
        if is(&c::HAS_MODEL_LOADED) { let on = w.requested.get(&a[0]).is_some_and(|n| *n > 0); return one(on as u64); }
        if is(&c::GET_MODEL_DIMENSIONS) {
            let (low, high) = ([-0.585f32, -0.5, -0.1], [0.585, 0.56, 6.29]);
            for (p, v) in [(a[1], low), (a[2], high)] {
                if p % 16 != 0 { w.bad("unaligned vector".into()); }
                unsafe { write(p, 0, v) };
            }
            return one(0);
        }
        if is(&c::GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD) {
            let p = v3(a[0], a[1]);
            if a[3] % 16 != 0 { w.bad("unaligned vector".into()); }
            let g = w.ground(p);
            if p[2] < g { return one(0); }
            unsafe { write(a[2], 0, g); write(a[3], 0, [0f32, 0.0, 1.0, 0.0]) };
            return one(1);
        }
        if is(&c::IS_POINT_ON_ROAD) { return one(0); }
        if is(&c::VISE_CREATE_PED) || is(&c::VISE_CREATE_OBJECT) {
            let object = is(&c::VISE_CREATE_OBJECT);
            let p = v3(a[1], a[2]);
            if p.iter().any(|v| !v.is_finite()) || p[2].abs() > 2700.0 { w.bad(format!("created at {p:?}")); return one(0); }
            if !object && fl(a[3]).abs() > 3.2 { w.bad(format!("heading {} is no radian", fl(a[3]))); }
            if object || !w.no_peds { w.soon.push((0.15, a[0], p, if object { 0.0 } else { fl(a[3]) }, object)); }
            return one(1);
        }
        if is(&c::VISE_ADD_CASH) {
            if a[0] != 0x96F2_DE61 { w.bad("not the wallet".into()); }
            if w.wallet_shut { return one(-1i64 as u64); }
            w.cash += a[1] as i64;
            if w.cash < 0 { w.bad("wallet below zero".into()); }
            return one(w.cash as u64);
        }
        if is(&c::VISE_SHOW_SUBTITLE) {
            let text = unsafe { std::ffi::CStr::from_ptr(a[0] as *const std::ffi::c_char) }.to_string_lossy().into_owned();
            if text.is_empty() || text.contains('~') || a[1] == 0 { w.bad(format!("subtitle {text:?}")); }
            w.next += 1;
            w.captions.push(text);
            return one(w.next);
        }
        if is(&c::VISE_CLEAR_SUBTITLE) {
            if a[0] == 0 { w.bad("cleared a subtitle of somebody else".into()); }
            return one(1);
        }
        if is(&c::GET_CLOSEST_PED) {
            let (p, r) = (v3(a[0], a[1]), fl(a[2]));
            if a[5] % 16 != 0 { w.bad("unaligned handle".into()); }
            let best = w.things.iter().filter(|(i, t)| !t.object && **i != ME && flat(t.at, p) < r).min_by(|x, y| flat(x.1.at, p).total_cmp(&flat(y.1.at, p))).map(|x| *x.0);
            unsafe { write(a[5], 0, [best.unwrap_or(0), 0]) };
            return one(best.is_some() as u64);
        }
        if is(&c::GET_CLOSEST_OBJECT_OF_TYPE) {
            let (p, r) = (v3(a[0], a[1]), fl(a[2]));
            let far = w.things.get(&ME).is_none_or(|m| flat(m.at, p) > 40.0);
            let best = w.things.iter().filter(|(_, t)| !far && t.object && t.model == a[3] && flat(t.at, p) < r).min_by(|x, y| flat(x.1.at, p).total_cmp(&flat(y.1.at, p))).map(|x| *x.0);
            return one(best.unwrap_or(0));
        }
        if is(&c::BLIP_ADD_FOR_COORDS) {
            if a[0] as u32 != 0xFA79_D23F { w.bad("blip style".into()); }
            w.next += 1;
            let id = w.next as u32;
            w.blips.insert(id, (v3(a[1], a[2]), false, String::new()));
            return one(id as u64);
        }
        if is(&c::GET_BLIP_COORDS) { return w.blips.get(&(a[0] as u32)).map_or(one(0), |b| pack(b.0)); }
        if is(&c::SET_BLIP_SPRITE) || is(&c::BLIP_SET_TEXT) {
            let text = is(&c::BLIP_SET_TEXT).then(|| unsafe {
                // Read the way the game does: the object, its table, the fourth function.
                let object = read::<u64>(a[1], 24);
                let words: unsafe extern "win64" fn(u64, u32) -> *const std::ffi::c_char = read(read::<u64>(object, 0), 24);
                std::ffi::CStr::from_ptr(words(object, 0)).to_string_lossy().into_owned()
            });
            let Some(b) = w.blips.get_mut(&(a[0] as u32)) else { w.bad("no such blip".into()); return one(0) };
            if let Some(t) = text { b.2 = t } else { b.1 = a[1] as u32 == 0xF140_E308 }
            return one(0);
        }
        if is(&c::BLIP_ADD_MODIFIER) {
            if !w.blips.contains_key(&(a[0] as u32)) { w.bad("no such blip".into()); }
            return one(1);
        }
        if is(&c::REMOVE_BLIP) {
            let id = unsafe { read::<u32>(a[0], 0) };
            if w.blips.remove(&id).is_none() { w.bad("removed a blip twice".into()); }
            return one(0);
        }
        if is(&c::DELETE_PED) || is(&c::DELETE_OBJECT) || is(&c::SET_PED_AS_NO_LONGER_NEEDED) {
            let id = unsafe { read::<u64>(a[0], 0) };
            if id == ME { w.bad(format!("{short} on the player")); return one(0); }
            if let Some(t) = w.things.get(&id) && t.object != is(&c::DELETE_OBJECT) { w.bad(format!("{short} on the wrong kind")); }
            w.things.remove(&id);
            unsafe { write(a[0], 0, [0u64; 2]) };
            return one(0);
        }
        if is(&c::TASK_PUT_PED_DIRECTLY_INTO_MELEE) {
            let (id, foe) = unsafe { (read::<u64>(a[0], 0), read::<u64>(a[0], 0x10)) };
            if id == ME { w.bad("the player was given a task".into()); }
            if !w.things.contains_key(&foe) { w.bad("melee with nobody".into()); }
            let Some(t) = w.things.get_mut(&id) else { w.bad("melee for nobody".into()); return one(0) };
            if unsafe { read::<f32>(a[0], 0x34) } != 1.0 { w.wrong.push("melee block".into()); }
            if t.swing.take().is_some() { w.aborted += 1; }
            t.task = Task::Fight(foe);
            let at = t.at;
            let near = w.things.get(&foe).is_some_and(|f| flat(f.at, at) < 2.0);
            if near && !w.pacifist && w.rng.chance(0.8) {
                let action = w.moves[0];
                let t = w.things.get_mut(&id).unwrap();
                if t.limp <= 0.0 { t.swing = Some((action, 0.8, false)); t.since = 0.0; }
            }
            return one(0);
        }

        // From here on the first two cells are a person or thing.
        let id = a[0];
        if is(&c::DOES_ENTITY_EXIST) { return one(w.things.contains_key(&id) as u64); }
        if is(&c::SET_ALL_PEDS_IGNORE_PED_CRIMES) { w.ignored = a[2] != 0; return one(0); }
        let Some(mut t) = w.things.get(&id).cloned() else {
            if id == 0 { w.bad(format!("{short} on nothing")); }
            return one(0);
        };
        let orders = [&c::TASK_COMBAT_PED, &c::TASK_GO_STRAIGHT_TO_COORD, &c::TASK_START_SCENARIO_IN_PLACE_HASH, &c::FREEZE_ENTITY_POSITION, &c::SET_ENTITY_MAX_HEALTH, &c::SET_ENTITY_AS_MISSION_ENTITY];
        if id == ME && orders.iter().any(|x| is(x)) { w.bad(format!("{short} on the player")); }
        let back = if is(&c::GET_ENTITY_COORDS) { pack([t.at[0], t.at[1], t.at[2] - if t.limp > 0.0 { 0.85 } else { 0.0 }]) }
        else if is(&c::GET_ENTITY_VELOCITY) { pack(t.v) }
        else if is(&c::GET_ENTITY_HEADING) { one(t.heading.rem_euclid(std::f32::consts::TAU).to_bits() as u64) }
        else if is(&c::GET_ENTITY_HEALTH) { one(t.health.max(0) as u64) }
        else if is(&c::GET_ENTITY_MAX_HEALTH) { one(t.max as u64) }
        else if is(&c::IS_ENTITY_DEAD) { one((t.health <= 0) as u64) }
        else if is(&c::GET_ENTITY_MODEL) { one(t.model) }
        else if is(&c::GET_PED_HEALTH_STATE) { one(if t.cold || t.health <= 0 { 4 } else { 0 }) }
        else if is(&c::IS_PED_FATALLY_INJURED) { one((t.health <= 0) as u64) }
        else if is(&c::IS_PED_INCAPACITATED) { one(t.cold as u64) }
        else if is(&c::IS_PED_LYING_DOWN) { one((t.limp > 0.0 || t.rising > 0.0 || w.haunted && t.hit < 6.0) as u64) }
        else if is(&c::IS_PED_FLEEING) { one(0) }
        else if is(&c::RESURRECT_PED) || is(&c::REVIVE_INJURED_PED) { if id == ME { w.bad("revived the player".into()); } t.health = t.health.max(10); one(0) }
        else if is(&c::TASK_KNOCKED_OUT) { t.limp = if a[2] == 0 { 9999.0 } else { a[2] as i32 as f32 / 1000.0 }; t.swing = None; if id != ME { t.task = Task::None; } one(0) }
        else if is(&c::TASK_KNOCKED_OUT_SET_DURATION) { if !w.stubborn { t.limp = t.limp.min(a[2] as f32 / 1000.0 + 0.9); } one(0) }
        else if is(&c::BLOCK_PED_GETUP_FOR_TIME) { t.held = t.held.max(a[2] as i32 as f32 / 1000.0); one(0) }
        else if is(&c::UNBLOCK_PED_GETUP) { if !w.stubborn { t.held = 0.0; } one(0) }
        else if is(&c::CLEAR_RAGDOLL_BLOCKING_FLAGS) { if id == ME || a[2] >> 21 != 0 { w.bad("ragdoll flags".into()); } one(0) }
        else if is(&c::REQUEST_RAGDOLL_FOR_PED) {
            let p = a[2] as *const i32;
            let (kind, min, max) = unsafe { (*p as u32, *p.add(1), *p.add(2)) };
            if kind != 0x4349_E22B || min < 0 || max < min { w.bad(format!("ragdoll {kind:08X} {min} {max}")); }
            if w.stiff { return one(0); }
            t.limp = max as f32 / 1000.0;
            t.swing = None;
            one(1)
        }
        else if is(&c::CLEAR_PLAYER_WANTED_LEVEL) || is(&c::TASK_TURN_PED_TO_FACE_COORD) { one(0) }
        else if is(&c::SET_ENTITY_INVINCIBLE) { if a[2] != 0 { w.guarded.insert(id); } else { w.guarded.remove(&id); } one(0) }
        else if is(&c::TURN_ENTITY_RADIO_ON) { w.radios.insert(id); one(1) }
        else if is(&c::TURN_ENTITY_RADIO_OFF) { w.radios.remove(&id); one(1) }
        else if is(&c::GET_ENTITY_RADIO_STATION) { one(if w.radios.contains(&id) { *w.stations.get(&id).unwrap_or(&0xE3D4_F136) as u64 } else { 0 }) }
        else if is(&c::GET_ENTITY_RADIO_IS_ON) { one(w.radios.contains(&id) as u64) }
        else if is(&c::SET_ENTITY_AUDIO_EMITTER_ENABLED) || is(&c::SET_ENTITY_RADIO_VOLUME) { if !t.object { w.bad("radio".into()); } one(0) }
        else if is(&c::IS_PED_RAGDOLL) { one((t.limp > 0.0) as u64) }
        else if is(&c::IS_PED_GETTING_UP) { one((t.rising > 0.0 && t.rising < 1.2) as u64) }
        else if is(&c::IS_PED_IN_ANY_VEHICLE) { one((id == ME && w.vehicle) as u64) }
        else if is(&c::GET_PLAYER_WANTED_LEVEL) { one(w.wanted as u64) }
        else if is(&c::GET_INTERIOR_FROM_ENTITY) { one(0) }
        else if is(&c::IS_PED_ARMED) { one((id == ME && w.gun) as u64) }
        else if is(&c::IS_PED_IN_MELEE_COMBAT) { one((w.haunted || matches!(t.task, Task::Fight(_))) as u64) }
        else if is(&c::IS_PED_PERFORMING_MELEE_ACTION) {
            if w.hangs && id != ME && t.since < 90.0 && t.swing.is_none() && matches!(t.task, Task::Fight(_)) { return one((a[3] == 0 && a[2] as u32 == 1) as u64); }
            let Some((action, ..)) = t.swing.filter(|_| !w.blind) else { return one(0) };
            one((if a[3] != 0 { a[3] as u32 == action } else { a[2] as u32 == 1 }) as u64)
        }
        else if is(&c::SET_PED_MELEE_ACTION) {
            let near = matches!(t.task, Task::Fight(f) if w.things.get(&f).is_some_and(|f| flat(f.at, t.at) < 2.5));
            if t.swing.is_some() { w.aborted += 1; }
            let ok = near && t.limp <= 0.0 && !w.pacifist && w.moves.contains(&(a[2] as u32));
            if ok { t.swing = Some((a[2] as u32, 0.8, false)); t.since = 0.0; }
            one(ok as u64)
        }
        else if is(&c::SET_ENTITY_HEALTH) {
            if (a[2] as i32) <= 0 { w.bad("health of zero kills".into()); }
            if t.health > 0 { t.health = (a[2] as i32).min(t.max); }
            one(0)
        }
        else if is(&c::SET_ENTITY_MAX_HEALTH) { t.max = a[2] as i32; one(0) }
        else if is(&c::APPLY_DAMAGE_TO_PED) {
            if !(1..=10).contains(&(a[2] as i32)) { w.bad(format!("damage {}", a[2] as i32)); }
            if !(id == ME && w.godmode) { t.health -= a[2] as i32; }
            one(0)
        }
        else if is(&c::REMOVE_KNOCKED_OUT_STATE) { t.cold &= w.haunted; one(0) }
        else if is(&c::SET_ENTITY_COORDS_NO_OFFSET) {
            if id == ME { w.bad("the player was teleported".into()); }
            t.at = v3(a[2], a[3]);
            if t.at.iter().any(|v| !v.is_finite()) || fl(a[7]) != -1.0 { w.bad("place".into()); }
            one(0)
        }
        else if is(&c::SET_ENTITY_HEADING) {
            if fl(a[2]).abs() > 3.2 { w.bad(format!("heading {} is no radian", fl(a[2]))); }
            t.heading = fl(a[2]);
            one(0)
        }
        else if is(&c::SET_ENTITY_VISIBLE) { if a[2] != 0 { w.seen.insert(id); } one(0) }
        else if is(&c::SET_ENTITY_ALPHA) { if a[2] != 255 { w.bad("alpha".into()); } one(0) }
        else if is(&c::IS_ENTITY_VISIBLE) { one(w.seen.contains(&id) as u64) }
        else if is(&c::SET_ENTITY_LIGHTS) { one(0) }
        else if is(&c::FREEZE_ENTITY_POSITION) { t.frozen = a[2] != 0; one(0) }
        else if is(&c::SET_ENTITY_COLLISION) { if a[2] == 0 && !t.object { w.bad("somebody has no body".into()); } one(0) }
        else if is(&c::SET_ENTITY_AS_MISSION_ENTITY) { t.ours = true; one(0) }
        else if is(&c::TASK_COMBAT_PED) {
            if t.swing.take().is_some() { w.aborted += 1; }
            if !w.things.contains_key(&a[2]) { w.bad("combat with nobody".into()); }
            t.task = Task::Fight(a[2]);
            one(0)
        }
        else if is(&c::TASK_GO_STRAIGHT_TO_COORD) {
            let ms = (a[4] >> 32) as i32;
            if ms == 0 || ms < -1 { w.bad("a walk with no time is dropped by the game".into()); }
            if fl(a[6]) != 40_000.0 && fl(a[6]).abs() > 7.0 { w.bad("walk heading".into()); }
            t.task = Task::Walk(v3(a[2], a[3]), ms as f32 / 1000.0);
            one(0)
        }
        else if is(&c::TASK_START_SCENARIO_IN_PLACE_HASH) {
            let names = ["stand_cheer", "stand_armscrossed", "stand_drink", "stand_cellphone", "stand_smoke"];
            if !names.iter().any(|n| joaat(n) == a[2] as u32) { w.bad("unknown scenario".into()); }
            t.task = Task::Scene;
            t.act = a[2];
            one(0)
        }
        else if is(&c::CLEAR_PED_TASKS) || is(&c::CLEAR_PED_TASKS_IMMEDIATELY) {
            t.task = Task::None;
            t.swing = None;
            t.cold &= !w.haunted;
            if is(&c::CLEAR_PED_TASKS_IMMEDIATELY) {
                if t.limp > 0.0 || t.rising > 0.0 || t.hit < 2.0 { w.snaps += 1; }
                (t.limp, t.rising) = (0.0, 0.0);
            } else if (t.limp > 0.0 || t.rising > 0.0) && !w.stubborn {
                (t.limp, t.rising) = (0.0, 1.8);
            }
            one(0)
        }
        else if is(&c::SET_CURRENT_PED_WEAPON) {
            if id == ME { w.gun = false; }
            if a[2] as u32 != joaat("WEAPON_UNARMED") { w.bad("weapon".into()); }
            one(0)
        }
        else if [&c::SET_PED_COMBAT_MOVEMENT, &c::SET_PED_COMBAT_ABILITY, &c::SET_PED_COMBAT_RANGE, &c::SET_PED_DIES_WHEN_INJURED, &c::SET_PED_CAN_RAGDOLL, &c::SET_PED_DROPS_WEAPONS_WHEN_DEAD, &c::CONCEAL_PED_WEAPON, &c::SET_ENTITY_CAN_BE_DAMAGED, &c::SET_ENTITY_TARGETTABLE, &c::GET_PED_RELATIONSHIP_GROUP_HASH, &c::SET_PED_RELATIONSHIP_GROUP_HASH, &c::SET_SHOULD_ENTITY_BE_TARGETTABLE, &c::SET_PED_CAN_BE_INCAPACITATED, &c::SET_PED_COMBAT_ATTRIBUTES, &c::SET_PED_FLEE_ATTRIBUTES, &c::SET_BLOCKING_OF_NON_TEMPORARY_EVENTS, &c::SET_PED_KEEP_TASK, &c::SET_PED_MELEE_ONLY].iter().any(|x| is(x)) {
            if id == ME && !is(&c::GET_PED_RELATIONSHIP_GROUP_HASH) { w.bad(format!("{short} on the player")); }
            one(0)
        }
        else { w.bad(format!("{} is not known here", cmd.name)); None };
        w.things.insert(id, t);
        back
    }
}

struct Rig {
    w: Rc<RefCell<World>>,
    show: Show,
    set: Settings,
    dir: PathBuf,
    t: f32,
    next_punch: f32,
    /// How the player behaves in a bout.
    fights: bool,
    gets_up: bool,
    stays: bool,
    /// Punches all the time, whoever is there.
    hammers: bool,
    /// Seconds between the player's punches.
    pace: f32,
}

const DT: f32 = 1.0 / 30.0;

impl Rig {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("cage2-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self::at(dir, 11)
    }

    fn at(dir: PathBuf, seed: u64) -> Self {
        let w = Rc::new(RefCell::new(World::new()));
        let sound = Arc::new(Sound::start(None, Path::new("/nowhere")));
        let mut show = Show::new(Game::new(Box::new(Fake(w.clone()))), sound, dir.clone(), seed);
        show.in_view = crate::show::SETTLED;
        Self { w, show, set: Settings::default(), dir, t: 0.0, next_punch: 0.0, fights: true, gets_up: true, stays: false, hammers: false, pace: 1.35 }
    }

    fn step(&mut self, presses: &[Press]) {
        self.input(Input { presses: presses.to_vec(), ..Input::default() });
    }

    fn input(&mut self, mut input: Input) {
        self.t += DT;
        {
            let mut w = self.w.borrow_mut();
            w.step(DT);
            if self.show.fighting() && w.things.contains_key(&ME) {
                let me = w.things[&ME].clone();
                let foe = w.things.iter().filter(|(i, t)| **i != ME && matches!(t.task, Task::Fight(_))).map(|(_, t)| t.clone()).next();
                if let Some(f) = foe.filter(|_| self.fights && self.show.with_player() && me.limp <= 0.0 && me.health > 0) {
                    let d = flat(me.at, f.at);
                    let h = heading(me.at, f.at);
                    let me = w.me();
                    me.heading = h;
                    if d > 1.3 {
                        me.at[0] += (f.at[0] - me.at[0]) / d * 2.0 * DT;
                        me.at[1] += (f.at[1] - me.at[1]) / d * 2.0 * DT;
                    }
                    if d < 1.6 && self.t > self.next_punch && f.limp <= 0.0 {
                        self.next_punch = self.t + self.pace;
                        w.punch(25);
                    }
                }
            }
        }
        if self.hammers && self.t > self.next_punch {
            self.next_punch = self.t + 0.4;
            self.w.borrow_mut().punch(1);
        }
        self.w.borrow_mut().no_punch = false;
        // Walks where the evening wants the player, on foot.
        if let (Some(way), Some(ring)) = (self.show.way().filter(|_| !self.stays), self.show.ring()) {
            let mut w = self.w.borrow_mut();
            if w.things.contains_key(&ME) {
                let at = w.me().at;
                let d = flat(at, ring.centre).max(0.01);
                let step = if way { -(3.0 * DT).min(d) } else if d < 6.0 { 3.0 * DT } else { 0.0 };
                let me = w.me();
                me.at[0] += (at[0] - ring.centre[0]) / d * step;
                me.at[1] += (at[1] - ring.centre[1]) / d * step;
            }
        }
        if self.gets_up && self.show.fighting() && self.show.with_player() && self.show.hud.wants == Wants::Use && (self.t * 10.0) as u32 % 2 == 0 {
            input.presses.push(Press::Use);
        }
        self.show.tick(DT, &input, &self.set);
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / DT) as u32 {
            self.step(&[]);
        }
    }

    fn until(&mut self, what: &str, seconds: f32, done: impl Fn(&Show) -> bool) {
        for _ in 0..(seconds / DT) as u32 {
            if done(&self.show) {
                return;
            }
            self.step(&[]);
        }
        panic!("{what} did not happen; hud {:?}\n{}", self.show.hud, self.show.log.join("\n"));
    }

    fn bring(&mut self) {
        self.input(Input { bring: true, ..Input::default() });
        self.until("the menu", 5.0, |s| s.hud.menu.is_some());
    }

    fn talk_to_crane(&mut self) {
        // Walks up to him first.
        if self.show.hud.menu.is_none() && let Some(c) = self.show.crane_spot() {
            let mut w = self.w.borrow_mut();
            let me = w.me();
            if flat(me.at, c) < 60.0 && flat(me.at, c) > 2.0 {
                (me.at[0], me.at[1]) = (c[0] + 1.2, c[1] + 0.8);
            }
        } else if let Some(ring) = self.show.ring().filter(|_| self.show.hud.menu.is_none()) {
            let mut w = self.w.borrow_mut();
            let me = w.me();
            let d = flat(me.at, ring.centre);
            if d > 9.0 && d < 40.0 {
                for k in 0..2 {
                    me.at[k] = ring.centre[k] + (me.at[k] - ring.centre[k]) / d * 7.0;
                }
            }
        }
        self.until("a menu or Crane", 400.0, |s| s.hud.menu.is_some() || s.hud.prompt.is_some() && matches!(s.hud.wants, Wants::Use | Wants::Both));
        if self.show.hud.menu.is_none() {
            // While two others are at it, the second button leads to a fight of one's own.
            let own = self.show.hud.wants == Wants::Both;
            self.step(&[if own { Press::Own } else { Press::Use }]);
            self.until("the menu", 2.0, |s| s.hud.menu.is_some());
        }
    }

    /// Goes to the n-th line of the open menu and takes it.
    fn take(&mut self, n: usize) {
        self.talk_to_crane();
        self.run(0.5);
        for _ in 0..n {
            self.step(&[Press::Down]);
        }
        self.step(&[Press::Use]);
    }

    fn leave(&mut self) {
        self.talk_to_crane();
        self.run(0.5);
        for _ in 0..3 {
            if self.show.hud.menu.is_some() {
                self.step(&[Press::Back]);
                self.run(0.5);
            }
        }
        assert!(self.show.hud.menu.is_none());
    }

    /// Nothing of ours is left, and nothing wrong was ever sent.
    fn clean(&mut self, what: &str) {
        self.run(6.0);
        let w = self.w.borrow();
        let log = || self.show.log.join("\n");
        assert!(w.wrong.is_empty(), "{what}: {:?}\n{}", w.wrong, log());
        let left: Vec<_> = w.things.iter().filter(|(i, _)| **i != ME).collect();
        assert!(left.is_empty(), "{what}: left behind {left:?}\n{}", log());
        assert!(!w.ignored, "{what}: crimes stay ignored");
        assert_eq!((w.max_wanted, w.pace, w.filming, w.cams.len()), (5, 1.0, false, 0), "{what}: police, pace or camera are not given back");
        assert!(!w.guarded.contains(&ME), "{what}: the player stays invincible");
        assert!(w.stubborn || w.brutal || w.floors || w.snaps == 0, "{what}: {} times somebody stood there from one frame to the next\n{}", w.snaps, log());
        assert!(w.requested.values().all(|n| *n <= 0), "{what}: models are still held {:?}", w.requested);
        if let Some(me) = w.things.get(&ME)
            && me.health > 0
        {
            assert!(me.health >= 190, "{what}: the player has {} health\n{}", me.health, log());
            assert!(!me.frozen);
        }
        assert_eq!(self.show.hud.wants, Wants::Nothing, "{what}: keys are still taken");
        assert!(self.show.hud.menu.is_none() && self.show.hud.fight.is_none());
        assert_eq!(self.show.career.open_bet, 0);
    }
}

#[test]
fn a_whole_night() {
    let mut r = Rig::new("night");
    r.bring();
    r.take(0);
    r.take(2);
    assert_eq!(r.w.borrow().cash, 4750, "the stake is taken first");
    r.until("the bout", 60.0, |s| s.fighting());
    r.until("the end", 400.0, |s| !s.fighting());
    let end = r.show.last_end.unwrap();
    assert!(matches!(end, End::Win(..) | End::Draw), "{end:?}\n{}", r.show.log.join("\n"));
    assert!(r.w.borrow().lamp > 100, "no light over the cage");
    assert!(!r.show.career.moves.is_empty(), "no swing was learned\n{}", r.show.log.join("\n"));
    let log = r.show.log.join("\n");
    r.run(6.0);
    let captions = r.w.borrow().captions.clone();
    println!("{} lines in one bout: {captions:#?}", captions.len());
    assert!(captions.len() > 6 && captions.iter().any(|t| t.starts_with("Crane: ")), "{captions:?}");
    let foe = &fighters()[r.show.last_foe.unwrap()];
    let said = |cue: &str| foe.lines[cue].iter().any(|t| captions.contains(&format!("{}: {t}", foe.name)));
    assert!(said("entrance") && (said("win") || said("lose")) && (said("swing") || said("hurt")), "{captions:#?}");
    assert!(log.contains("hit on A") && log.contains("hit on B"), "{log}");
    r.leave();
    r.clean("night");
    let (cash, earned) = (r.w.borrow().cash, r.show.career.earned);
    assert_eq!(cash, 5000 + earned);
    assert_eq!(r.show.career.wins + r.show.career.losses + r.show.career.draws, 1);
    // What was saved comes back.
    let (saved, _) = career::load(&r.dir);
    assert_eq!(saved, r.show.career);
}

#[test]
fn many_nights_of_all_kinds() {
    let mut wins = 0;
    let mut kinds = BTreeSet::new();
    for seed in 0..40 {
        let dir = std::env::temp_dir().join(format!("cage2-{}-many{seed}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut r = Rig::at(dir, seed);
        r.w.borrow_mut().godmode = seed % 2 == 0;
        r.bring();
        match seed % 3 {
            0 => { r.take(0); r.take(1); }
            1 => { r.take(3); r.take((seed as usize / 3) % 2); r.take(3); }
            _ => { r.take(1 + (seed as usize / 3) % 2); r.take(0); }
        }
        r.until("the bout", 60.0, |s| s.fighting());
        r.until("the end", 400.0, |s| !s.fighting());
        kinds.insert(format!("{:?}", r.show.last_end.unwrap()));
        wins += matches!(r.show.last_end, Some(End::Win(Side::A, _))) as u32;
        r.leave();
        r.clean(&format!("seed {seed}"));
        assert_eq!(r.w.borrow().cash, 5000 + r.show.career.earned, "seed {seed}\n{}", r.show.log.join("\n"));
        let aborted = r.w.borrow().aborted;
        assert!(aborted <= 3, "seed {seed}: {aborted} swings were broken off by our own orders");
    }
    println!("{wins} of 40 for the player's corner: {kinds:?}");
    assert!(kinds.len() >= 3 && wins > 8);
}

#[test]
fn standing_still_gets_you_beaten_even_with_godmode() {
    for godmode in [false, true] {
        let mut r = Rig::new(&format!("still{godmode}"));
        r.w.borrow_mut().godmode = godmode;
        (r.fights, r.gets_up) = (false, false);
        r.bring();
        r.take(0);
        r.take(0);
        r.until("the bout", 60.0, |s| s.fighting());
        r.until("the end", 400.0, |s| !s.fighting());
        assert!(matches!(r.show.last_end, Some(End::Win(Side::B, _))), "{}", r.show.log.join("\n"));
        r.leave();
        r.clean("still");
    }
}

#[test]
fn every_trouble_ends_clean_and_gives_the_stake_back() {
    type Break = fn(&mut World);
    let troubles: [(&str, Break); 6] = [
        ("mission", |w| w.mission = true),
        ("vehicle", |w| w.vehicle = true),
        ("dark", |w| w.faded = true),
        ("police", |w| w.wanted = 2),
        ("death", |w| w.me().health = 0),
        ("no player", |w| { w.things.remove(&ME); }),
    ];
    for (name, trouble) in troubles {
        for when in [0.5, 2.0, 6.0, 20.0, 45.0] {
            let mut r = Rig::new(&format!("t{name}{when}").replace(' ', ""));
            r.bring();
            r.take(0);
            r.take(4);
            assert_eq!(r.w.borrow().cash, 4000);
            r.run(when);
            let settled = r.show.career.open_bet == 0;
            trouble(&mut r.w.borrow_mut());
            r.run(6.0);
            assert!(!r.show.busy(), "{name} at {when}");
            if name == "no player" {
                assert!(settled || r.show.career.owed == 1000, "{name} at {when}: owed {}", r.show.career.owed);
                r.w.borrow_mut().things.insert(ME, World::new().things[&ME].clone());
            }
            // Into the dark nothing is paid: the money comes with the picture.
            r.w.borrow_mut().mission = false;
            r.w.borrow_mut().faded = false;
            r.clean(&format!("{name} at {when}"));
            if !settled {
                assert_eq!(r.w.borrow().cash, 5000, "{name} at {when}\n{}", r.show.log.join("\n"));
            }
        }
    }
}

#[test]
fn nobody_comes_or_nobody_fights() {
    let mut r = Rig::new("nobody");
    r.w.borrow_mut().no_peds = true;
    r.bring();
    r.take(0);
    r.take(4);
    r.until("the calling off", 200.0, |s| s.log.iter().any(|l| l.starts_with("called off")));
    let c = r.show.ring().unwrap().centre;
    r.w.borrow_mut().me().at = [c[0] + 6.0, c[1], 11.0];
    r.run(4.0);
    assert_eq!(r.w.borrow().cash, 5000);
    r.leave();
    r.clean("nobody came");

    let mut r = Rig::new("pacifist");
    r.w.borrow_mut().pacifist = true;
    r.fights = false;
    r.bring();
    r.take(0);
    r.take(4);
    r.until("the bout", 60.0, |s| s.fighting());
    r.until("the end", 200.0, |s| !s.fighting());
    assert_eq!(r.show.last_end, Some(End::Win(Side::A, How::Disqualified)));
    r.run(4.0);
    assert!(r.w.borrow().cash > 5000);
    assert_eq!(r.show.career.rivals.values().map(|v| v.refused).sum::<u32>(), 1);
    r.leave();
    r.clean("nobody fought");
}

#[test]
fn blows_land_even_when_the_game_shows_no_swings() {
    let mut r = Rig::new("blind");
    {
        let mut w = r.w.borrow_mut();
        w.blind = true;
        let strikes = include_bytes!("../data/strikes.bin");
        w.moves = strikes.chunks_exact(4).step_by(6).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    }
    r.gets_up = false;
    r.fights = false;
    r.bring();
    r.take(0);
    r.take(0);
    r.until("the bout", 60.0, |s| s.fighting());
    r.until("the end", 400.0, |s| !s.fighting());
    assert!(matches!(r.show.last_end, Some(End::Win(Side::B, _))), "{}", r.show.log.join("\n"));
    r.leave();
    r.clean("blind");
}

#[test]
fn no_fence_no_flat_ground_no_wallet() {
    let mut r = Rig::new("nofence");
    r.w.borrow_mut().no_panels = true;
    r.bring();
    r.take(0);
    r.take(0);
    r.until("the bout", 60.0, |s| s.fighting());
    r.show.finish("test");
    r.clean("no fence");

    let mut r = Rig::new("slope");
    r.w.borrow_mut().slope = true;
    r.input(Input { bring: true, ..Input::default() });
    r.run(20.0);
    assert!(!r.show.busy());
    r.clean("slope");

    let mut r = Rig::new("wallet");
    r.bring();
    r.w.borrow_mut().wallet_shut = true;
    r.take(0);
    r.take(3);
    r.run(1.0);
    assert!(r.show.hud.menu.is_some(), "without a stake there is no bout");
    r.w.borrow_mut().wallet_shut = false;
    r.leave();
    r.clean("wallet");
    assert_eq!(r.w.borrow().cash, 5000);
}

#[test]
fn money_survives_a_crash_and_a_shut_wallet() {
    let mut r = Rig::new("crash");
    r.bring();
    r.take(0);
    r.take(4);
    r.run(3.0);
    let dir = r.dir.clone();
    drop(r);
    let mut r = Rig::at(dir, 5);
    r.w.borrow_mut().cash = 4000;
    r.w.borrow_mut().wallet_shut = true;
    r.run(8.0);
    assert_eq!((r.w.borrow().cash, r.show.career.owed), (4000, 1000));
    r.w.borrow_mut().wallet_shut = false;
    r.run(8.0);
    assert_eq!((r.w.borrow().cash, r.show.career.owed), (5000, 0));
    r.run(8.0);
    assert_eq!(r.w.borrow().cash, 5000, "paid only once");
}

#[test]
fn commands_that_fail_now_and_then_do_no_harm() {
    for n in [3, 7, 31, 101] {
        let mut r = Rig::new(&format!("flaky{n}"));
        r.bring();
        r.w.borrow_mut().flaky = n;
        for k in 0..(150.0 / DT) as u32 {
            let p: &[Press] = if k % 40 == 0 && r.show.hud.menu.is_some() { &[Press::Use] } else { &[] };
            r.step(p);
        }
        r.w.borrow_mut().flaky = 0;
        r.show.finish("test");
        r.run(5.0);
        let w = r.w.borrow();
        let wrong: Vec<_> = w.wrong.iter().filter(|t| !t.contains("removed a blip twice")).collect();
        assert!(wrong.is_empty(), "1 of {n}: {wrong:?}");
        assert!(!w.ignored);
        assert_eq!(r.show.career.open_bet, 0);
    }
}

#[test]
fn the_cage_stands_before_anybody_arrives() {
    let mut r = Rig::new("markers");
    r.w.borrow_mut().hour = 12;
    r.run(2.0);
    for (_, fist, name) in r.w.borrow().blips.values() {
        assert!(*fist && name.starts_with("Cage Nights: ") && name.ends_with("(22:00-06:00)"), "{name}");
    }
    let place = &PLACES[2];
    let at = |d: f32| [place.at[0] + d * place.door.cos(), place.at[1] + d * place.door.sin(), place.at[2] + 1.0];
    r.w.borrow_mut().me().at = at(8.0);
    r.run(3.0);
    assert_eq!(r.show.hud.wants, Wants::Nothing);
    assert!(r.show.hud.prompt.as_ref().is_some_and(|p| p.1.contains("22:00")), "{:?}", r.show.hud);
    // In a car as well: getting out would not help.
    r.w.borrow_mut().vehicle = true;
    r.run(1.0);
    assert!(r.show.hud.prompt.as_ref().is_some_and(|p| p.1.contains("22:00")), "{:?}", r.show.hud);
    r.w.borrow_mut().vehicle = false;
    r.run(1.0);
    r.step(&[Press::Use]);
    r.run(1.0);
    assert!(!r.show.busy());
    // At night, on the way there: everything stands, nobody pressed anything.
    r.w.borrow_mut().me().at = at(90.0);
    r.w.borrow_mut().hour = 23;
    r.run(8.0);
    {
        let w = r.w.borrow();
        let objects: Vec<_> = w.things.iter().filter(|(_, t)| t.object).collect();
        assert_eq!(objects.len(), 21 + 3 + place.things.len(), "{}", r.show.log.join("\n"));
        let people = w.things.iter().filter(|(i, t)| **i != ME && !t.object);
        assert!(people.clone().count() > 10, "{}", r.show.log.join("\n"));
        assert!(people.clone().all(|(i, _)| w.seen.contains(i)), "somebody is invisible");
        // The way in is free, every other side is not.
        let free = |a: f32| objects.iter().all(|(_, t)| flat(t.at, [place.at[0] + 3.33 * a.cos(), place.at[1] + 3.33 * a.sin(), 0.0]) > 0.75);
        for k in 0..8 {
            assert_eq!(free(place.door + k as f32 * std::f32::consts::FRAC_PI_4), k == 0, "side {k}");
        }
        assert!(!w.ignored, "nobody was asked yet, the police stay awake");
    }
    assert_eq!(r.show.hud.wants, Wants::Nothing);
    let crane = [place.host.0[0] + 1.0, place.host.0[1], place.at[2] + 1.0];
    r.w.borrow_mut().me().at = crane;
    r.run(1.0);
    assert_eq!(r.show.hud.wants, Wants::Use, "{:?}\n{}", r.show.hud, r.show.log.join("\n"));
    r.take(0);
    r.take(0);
    r.until("the way in", 30.0, |s| s.way() == Some(true));
    r.until("the bout", 60.0, |s| s.fighting());
    r.run(1.0);
    {
        // The gate is shut now.
        let w = r.w.borrow();
        let door = [place.at[0] + 3.45 * place.door.cos(), place.at[1] + 3.45 * place.door.sin(), 0.0];
        let gate = w.things.values().filter(|t| BOARDS.contains(&t.model) && flat(t.at, door) < 1.2).count();
        assert_eq!(gate, 3, "the door is not shut");
        let foe = w.things.iter().find(|(_, t)| matches!(t.task, Task::Fight(_))).unwrap();
        assert!(w.seen.contains(foe.0));
    }
    r.until("the end", 400.0, |s| !s.fighting());
    r.leave();
    assert!(r.show.busy(), "the cage stays when the player only turns away");
    r.w.borrow_mut().me().at = at(300.0);
    r.clean("markers");
    assert_eq!(r.w.borrow().blips.len(), PLACES.len());
}

/// Pins go away with the game script they were made under.
#[test]
fn lost_pins_come_back() {
    let mut r = Rig::new("pins");
    r.run(2.0);
    r.w.borrow_mut().blips.clear();
    r.run(2.0);
    assert_eq!(r.w.borrow().blips.len(), PLACES.len());
    r.clean("pins");
}

/// Seen in the game on 25 December: "is swinging" stayed on for half a minute and nobody attacked any more.
#[test]
fn a_flag_that_hangs_does_not_stop_the_opponent() {
    let mut r = Rig::new("hangs");
    {
        let mut w = r.w.borrow_mut();
        w.hangs = true;
        let strikes = include_bytes!("../data/strikes.bin");
        w.moves = strikes.chunks_exact(4).step_by(6).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    }
    (r.fights, r.gets_up) = (false, false);
    r.bring();
    r.take(0);
    r.take(0);
    r.until("the bout", 60.0, |s| s.fighting());
    r.until("the end", 400.0, |s| !s.fighting());
    assert!(matches!(r.show.last_end, Some(End::Win(Side::B, _))), "{}", r.show.log.join("\n"));
    r.leave();
    r.clean("hangs");
}

#[test]
fn walking_out_loses_and_walking_off_an_opener_settles_it() {
    let mut r = Rig::new("out");
    r.fights = false;
    r.bring();
    r.take(0);
    r.take(1);
    r.until("the bout", 60.0, |s| s.fighting());
    for _ in 0..460 {
        if r.show.fighting() {
            let c = r.show.ring().unwrap().centre;
            r.w.borrow_mut().me().at = [c[0] + 9.0, c[1], 11.0];
        }
        r.step(&[]);
    }
    assert_eq!(r.show.last_end, Some(End::Win(Side::B, How::LeftTheRing)));
    r.leave();
    r.clean("walked out");
    assert_eq!(r.w.borrow().cash, 4900);

    let mut r = Rig::new("opener");
    r.fights = false;
    r.bring();
    r.take(3);
    r.take(0);
    r.take(4);
    r.until("the bout", 60.0, |s| s.fighting());
    r.run(20.0);
    r.w.borrow_mut().me().at = [700.0, 500.0, 11.0];
    r.run(5.0);
    assert!(!r.show.busy(), "{}", r.show.log.join("\n"));
    r.clean("opener");
    let cash = r.w.borrow().cash;
    assert!(cash == 4000 || cash == 5900, "{cash}");
}

#[test]
fn the_mod_can_be_switched_off_at_any_moment() {
    for when in [0.1, 1.0, 5.0, 15.0, 60.0] {
        let mut r = Rig::new(&format!("off{when}"));
        r.bring();
        r.take(0);
        r.take(2);
        r.run(when);
        r.show.close();
        r.set.any_hour = false;
        r.w.borrow_mut().hour = 12;
        r.clean(&format!("off at {when}"));
        assert!(r.w.borrow().blips.is_empty());
    }
}

/// The pins are there without any setting and at any hour, the fights only from 22:00 to 6:00.
#[test]
fn pins_always_fights_from_ten_to_six() {
    for hour in 0..24 {
        let mut r = Rig::new(&format!("hour{hour}"));
        r.w.borrow_mut().hour = hour;
        r.run(2.0);
        assert_eq!(r.w.borrow().blips.len(), crate::places::PLACES.len(), "{hour}");
        r.input(Input { bring: true, ..Input::default() });
        r.run(4.0);
        assert_eq!(r.show.busy(), hour >= 22 || hour < 6, "{hour}");
        r.show.close();
        r.clean("hours");
    }
}

/// Six o'clock during a bout: it is fought to the end, then the cage closes.
#[test]
fn a_running_bout_outlasts_closing_time() {
    let mut r = Rig::new("closing");
    r.bring();
    r.take(0);
    r.take(2);
    r.until("the bout", 120.0, |s| s.fighting());
    r.w.borrow_mut().hour = 6;
    r.run(3.0);
    assert!(r.show.fighting());
    r.until("closing time", 600.0, |s| !s.busy());
    assert!(matches!(r.show.last_end, Some(End::Win(..) | End::Draw)), "{:?}", r.show.last_end);
    r.clean("closing time");
}

/// A place that is alive before anybody asks: two strangers box, and they stop when the player wants the cage.
#[test]
fn strangers_box_until_the_player_steps_up() {
    let mut r = Rig::new("strangers");
    let place = &PLACES[1];
    let at = |d: f32| [place.at[0] + d * place.door.cos(), place.at[1] + d * place.door.sin(), place.at[2] + 1.0];
    r.w.borrow_mut().hour = 23;
    r.w.borrow_mut().me().at = at(70.0);
    r.until("a fight between strangers", 90.0, |s| s.fighting() && !s.with_player());
    assert!(r.w.borrow().captions.is_empty(), "nobody hears them from 70 m away: {:?}", r.w.borrow().captions);
    assert!(r.show.hud.fight.is_none() && r.show.hud.wants == Wants::Nothing);
    let cash = r.w.borrow().cash;
    r.w.borrow_mut().me().at = at(8.0);
    r.run(3.0);
    assert!(r.show.fighting() && r.show.hud.fight.is_some(), "{:?}", r.show.hud);
    r.w.borrow_mut().me().at = [place.host.0[0] + 1.0, place.host.0[1], place.at[2] + 1.0];
    r.run(1.0);
    assert_eq!(r.show.hud.wants, Wants::Both);
    // Passing by in a car, or with the police behind, is nobody's business.
    r.w.borrow_mut().vehicle = true;
    r.run(2.0);
    assert!(r.show.busy());
    r.w.borrow_mut().vehicle = false;
    r.run(1.0);
    r.talk_to_crane();
    assert!(!r.show.fighting() && r.show.hud.fight.is_none());
    assert_eq!(r.show.boxers(), 2, "a look at the menu sends nobody home");
    r.take(0);
    r.take(0);
    {
        r.run(0.3);
        // They are on their way out, not gone.
        let w = r.w.borrow();
        assert_eq!(w.things.values().filter(|t| matches!(t.task, Task::Walk(..)) || t.limp > 0.0).count() >= 2, true, "{}", r.show.log.join("\n"));
    }
    r.until("the bout", 90.0, |s| s.fighting() && s.with_player());
    assert_eq!(r.w.borrow().lamp, 0, "this place has lamps of its own");
    r.until("the end", 400.0, |s| !s.fighting());
    r.run(12.0);
    // Left alone, the next two come.
    r.w.borrow_mut().me().at = at(9.0);
    if r.show.hud.menu.is_some() { r.step(&[Press::Back]); }
    r.until("the next strangers", 120.0, |s| s.fighting() && !s.with_player());
    assert_eq!(r.w.borrow().cash - cash, r.show.career.earned);
    r.w.borrow_mut().me().at = at(300.0);
    r.clean("strangers");
}

/// The game knocks out whoever the player hits, as seen in play. Only an empty bar may put anybody on the floor.
#[test]
fn one_blow_puts_nobody_down() {
    let mut r = Rig::new("brutal");
    r.w.borrow_mut().brutal = true;
    r.bring();
    r.take(0);
    r.take(0);
    r.until("the bout", 90.0, |s| s.fighting());
    let (mut lies, mut longest, mut frames, mut close) = (0, 0, 0, 0u32);
    while r.show.fighting() && !r.show.log.iter().any(|l| l.contains("goes down")) && frames < 1800 {
        r.step(&[]);
        frames += 1;
        let down = r.w.borrow().things.iter().any(|(i, t)| *i != ME && (t.cold || t.limp > 0.0));
        lies = if down { lies + 1 } else { 0 };
        longest = longest.max(lies);
        let c = r.show.ring().unwrap().centre;
        let near = r.w.borrow().things.values().filter(|t| REFEREES.contains(&t.model)).map(|t| flat(t.at, c)).fold(99.0, f32::min);
        let w = r.w.borrow();
        let me = w.things[&ME].at;
        for t in w.things.values().filter(|t| REFEREES.contains(&t.model)) {
            let far = flat(t.at, me);
            close += (far < 1.7) as u32;
            assert!(far > 0.5, "the referee stands in the player, {far} m");
        }
        drop(w);
        assert!(near < 4.0, "the referee is {near} m from the middle");
    }
    assert!(frames > 450, "down after {frames} frames\n{}", r.show.log.join("\n"));
    assert!(close * 12 < frames, "the referee is in reach in {close} of {frames} frames");
    assert!(longest as f32 * DT < 0.35, "on the floor for {longest} frames\n{}", r.show.log.join("\n"));
    r.until("the end", 400.0, |s| !s.fighting());
    let foe = r.show.log.iter().rev().find(|l| l.contains("swings") && l.contains("hp") && !l.contains("You:") && l.starts_with("  ")).unwrap();
    let swings: i32 = foe.split("swings ").nth(1).unwrap().split(',').next().unwrap().parse().unwrap();
    assert!(swings >= 8, "{foe}\n{}", r.show.log.join("\n"));
    r.leave();
    r.clean("brutal");
}

/// The player forgets the opponent and goes after the referee, hammering away. He is as solid as anybody and not hit once.
#[test]
fn the_referee_cannot_be_hit() {
    let mut r = Rig::new("referee");
    r.bring();
    r.take(0);
    r.take(0);
    r.until("the bout", 90.0, |s| s.fighting());
    // An ordinary bout first: his being there must not cost the player punches.
    r.run(20.0);
    let lost = r.w.borrow().held_back;
    assert!(lost <= 2, "{lost} punches at the opponent were held back");
    (r.fights, r.hammers) = (false, true);
    let (mut frames, mut close) = (0, 0);
    while r.show.fighting() && frames < 1200 {
        r.step(&[]);
        frames += 1;
        let mut w = r.w.borrow_mut();
        let Some(him) = w.things.values().find(|t| REFEREES.contains(&t.model)).map(|t| t.at) else { break };
        let me = w.me();
        let d = flat(me.at, him);
        me.heading = heading(me.at, him);
        if d > 0.7 && me.limp <= 0.0 {
            for k in 0..2 {
                me.at[k] += (him[k] - me.at[k]) / d * 2.5 * DT;
            }
        }
        close += (d < 1.7) as u32;
    }
    let (held, wrong) = (r.w.borrow().held_back - lost, r.w.borrow().wrong.clone());
    println!("{close} of {frames} frames in reach, {held} punches held back");
    assert!(frames > 300 && held > 5, "{frames} frames, {held} held back");
    assert!(!wrong.iter().any(|w| w.contains("referee")), "{wrong:?}");
}

/// The board that is wanted first never loads: the cage stands all the same, of another kind.
#[test]
fn a_cage_stands_whatever_loads() {
    let mut r = Rig::new("models");
    let place = &PLACES[1];
    r.w.borrow_mut().missing = vec![BOARDS[0]];
    r.w.borrow_mut().hour = 23;
    r.w.borrow_mut().me().at = [place.at[0] + 110.0 * place.door.cos(), place.at[1] + 110.0 * place.door.sin(), place.at[2] + 1.0];
    r.run(25.0);
    let w = r.w.borrow();
    let boards = w.things.iter().filter(|(i, t)| BOARDS.contains(&t.model) && t.frozen && w.seen.contains(i)).count();
    assert!(boards >= 12, "{boards} boards\n{}", r.show.log.join("\n"));
    assert!(w.radios.len() <= 1, "{} radios at once", w.radios.len());
    assert!(w.radios.iter().all(|r| w.stations.get(r) == Some(&joaat("radio_dirty_south_classics"))), "still house music: {:X?}", w.stations);
}

/// Two strangers get ready, the player bets on one of them at Crane's, watches and is paid or not.
#[test]
fn bets_at_the_ringside() {
    let (mut won, mut lost) = (0, 0);
    for seed in 0..12 {
        let mut r = Rig::at(std::env::temp_dir().join(format!("cage2-{}-ringside{seed}", std::process::id())), seed);
        r.fights = false;
        let place = &PLACES[1];
        r.w.borrow_mut().hour = 23;
        let by = |r: &mut Rig, d: f32| r.w.borrow_mut().me().at = [place.host.0[0] + d, place.host.0[1], place.at[2] + 1.0];
        by(&mut r, 9.0);
        r.until("open bets", 90.0, |s| s.hud.prompt.as_ref().is_some_and(|p| p.1.contains("Bets are open")));
        assert_eq!(r.show.hud.wants, Wants::Nothing, "a key is taken far from Crane");
        assert!(r.show.hud.crane.is_some());
        by(&mut r, 1.5);
        r.run(0.5);
        assert_eq!(r.show.hud.wants, Wants::Both);
        r.step(&[Press::Use]);
        r.run(0.6);
        assert!(r.show.hud.menu.as_ref().unwrap().title.contains(" vs "), "{:?}", r.show.hud.menu);
        if seed % 2 == 0 { r.step(&[Press::Down]); }
        r.step(&[Press::Use]);
        r.run(0.6);
        r.step(&[Press::Down]);
        r.step(&[Press::Use]);
        r.run(0.4);
        assert!(r.show.hud.menu.is_none(), "{:?}", r.show.hud);
        assert_eq!(r.w.borrow().cash, 4750, "{}", r.show.log.join("\n"));
        r.until("the bout", 40.0, |s| s.fighting());
        r.until("the end", 400.0, |s| !s.fighting());
        r.run(5.0);
        match r.w.borrow().cash {
            5225 => won += 1,
            4750 => lost += 1,
            5000 => {}
            c => panic!("{c}\n{}", r.show.log.join("\n")),
        }
        assert_eq!(r.show.career.open_bet, 0);
    }
    assert!(won > 1 && lost > 1, "{won} won, {lost} lost");
}

/// Nobody comes again before most of the others were there, and two in a row never look the same.
#[test]
fn faces_change() {
    let mut r = Rig::new("faces");
    r.w.borrow_mut().hour = 23;
    r.fights = false;
    let place = &PLACES[1];
    r.w.borrow_mut().me().at = [place.at[0] + 20.0, place.at[1], place.at[2] + 1.0];
    let came = |r: &Rig| -> Vec<(String, String)> { r.show.log.iter().filter_map(|l| l.split_once(" comes as ")).map(|(a, b)| (a.to_owned(), b.to_owned())).collect() };
    r.until("a dozen fighters", 3000.0, |s| s.log.iter().filter(|l| l.contains(" comes as ")).count() >= 24);
    let all = came(&r);
    for (i, a) in all.iter().enumerate() {
        for b in &all[i.saturating_sub(16)..i] {
            assert_ne!(a.0, b.0, "{all:?}");
        }
        for b in &all[i.saturating_sub(8)..i] {
            assert_ne!(a.1, b.1, "{all:?}");
        }
    }
    let of = |who: &str| fighters().iter().find(|f| f.name == who).unwrap();
    assert!(all.iter().all(|(who, look)| of(who).looks().iter().any(|l| l.0 == look)));
}

/// Too little money is said in the menu, and nothing else happens.
#[test]
fn an_empty_wallet_is_told() {
    let mut r = Rig::new("poor");
    r.w.borrow_mut().cash = 62;
    r.bring();
    r.take(1);
    r.take(0);
    let m = r.show.hud.menu.clone().unwrap();
    assert!(m.cash == Some(62) && r.show.hud.note.as_ref().is_some_and(|n| n.contains("$62")), "{:?}", r.show.hud);
    assert!(r.show.log.iter().any(|l| l.contains("only 62")));
}

/// With the back to the referee the fists are free, however close he is.
#[test]
fn the_referee_behind_the_player_blocks_no_punch() {
    let mut r = Rig::new("behind");
    r.bring();
    r.take(0);
    r.take(0);
    r.until("the bout", 90.0, |s| s.fighting());
    r.fights = false;
    let (mut behind, mut front) = ((0, 0), (0, 0));
    for i in 0..600 {
        {
            let mut w = r.w.borrow_mut();
            let Some(him) = w.things.values().find(|t| REFEREES.contains(&t.model)).map(|t| t.at) else { break };
            // The opponent is out of the way: only the referee counts.
            let me = w.me();
            me.at = [him[0] + 1.3, him[1], him[2]];
            me.heading = heading(me.at, him) + if i % 2 == 0 { std::f32::consts::PI } else { 0.0 };
        }
        r.step(&[]);
        if !r.show.fighting() {
            break;
        }
        let w = r.w.borrow();
        let Some(him) = w.things.values().find(|t| REFEREES.contains(&t.model)).map(|t| t.at) else { break };
        let me = &w.things[&ME];
        if !(0.95..2.1).contains(&flat(me.at, him)) {
            continue;
        }
        let count = if turn(heading(me.at, him), me.heading) > 2.5 { &mut behind } else { &mut front };
        count.0 += 1;
        count.1 += w.no_punch as u32;
    }
    println!("behind {behind:?}, in front {front:?}");
    assert!(behind.0 > 50 && front.0 > 50, "behind {behind:?}, in front {front:?}");
    assert_eq!(behind.1, 0, "punches blocked with the referee behind");
    assert!(front.1 * 2 > front.0, "in front {front:?}");
}

/// A draw in Survival beats nobody, and the end of the last round pays and says so.
#[test]
fn a_draw_is_no_win_and_the_last_round_pays() {
    let into = |name: &str| {
        let mut r = Rig::new(name);
        r.bring();
        r.take(1);
        r.take(0);
        r.until("the bout", 120.0, |s| s.fighting());
        r
    };
    let mut r = into("draw");
    assert_eq!(r.show.end_run_with(17, End::Draw), 17);
    assert_eq!(r.w.borrow().cash, 5000 - 100);
    assert_eq!(r.show.hud.banner.clone().unwrap(), ("Draw".to_owned(), "Nobody wins. Once more.".to_owned()));
    // On with somebody else, at no further cost.
    r.until("the end", 20.0, |s| !s.fighting());
    r.until("the next bout", 120.0, |s| s.fighting());
    assert_eq!(r.w.borrow().cash, 5000 - 100);
    // The line over the bout stays what it was, although the run is over and empty.
    r.run(0.5);
    let line = r.show.hud.fight.clone().unwrap().round;
    assert!(line.starts_with("Round 6   3 of 3"), "{line}");
    r.show.end_run_with(17, End::Win(Side::B, How::Knockout));
    r.run(1.0);
    assert_eq!(r.show.hud.fight.clone().unwrap().round, line);

    // A draw at the very start, and then nobody to fight: the entry goes back, once.
    let mut r = into("first");
    r.show.end_run_with(0, End::Draw);
    r.until("the end", 20.0, |s| !s.fighting());
    r.until("the next bout", 120.0, |s| s.fighting());
    assert_eq!(r.w.borrow().cash, 5000 - 100);
    r.show.end_run_with(0, End::NoContest("a fighter is gone"));
    r.run(6.0);
    assert_eq!((r.w.borrow().cash, r.show.career.open_bet), (5000, 0));

    let mut r = into("last");
    let sum = crate::logic::career::pot(crate::logic::career::SURVIVAL_ROUNDS, false);
    assert_eq!(r.show.end_run_with(17, End::Win(Side::A, How::Points)), 0);
    assert_eq!(r.show.hud.banner.clone().unwrap(), ("Survival complete".to_owned(), format!("${sum}. Take it and run.")));
    r.run(5.0);
    assert_eq!(r.w.borrow().cash, 5000 - 100 + sum, "paid once");
    r.until("Crane's menu", 10.0, |s| s.hud.menu.is_some());
}

/// Three opponents a round without a question in between, then the choice between the money and more.
#[test]
fn survival_goes_on_until_the_money_is_taken() {
    let (mut cleared, mut lost) = (0, 0);
    for seed in 0..14 {
        let hard = seed % 2 == 1;
        let mut r = Rig::at(std::env::temp_dir().join(format!("cage2-{}-survival{seed}", std::process::id())), seed);
        r.bring();
        r.take(1 + hard as usize);
        r.take(0);
        let entry = if hard { 250 } else { 100 };
        assert_eq!(r.w.borrow().cash, 5000 - entry);
        r.until("a menu or the end", 900.0, |s| s.hud.menu.is_some() || s.log.iter().any(|l| l.contains(" lost after ")));
        if r.show.hud.menu.as_ref().is_some_and(|m| m.title.contains("round 1 cleared")) {
            assert_eq!(r.show.log.iter().filter(|l| l.starts_with("card: Gauntlet")).count(), 3);
            cleared += 1;
            r.take(1);
            r.run(4.0);
            assert_eq!(r.w.borrow().cash, 5000 - entry + if hard { 300 } else { 150 }, "{}", r.show.log.join("\n"));
            assert_eq!(if hard { r.show.career.hardcore_best } else { r.show.career.survival_best }, 1);
        } else {
            lost += 1;
            r.run(4.0);
            assert_eq!(r.w.borrow().cash, 5000 - entry);
        }
        r.leave();
        r.clean("survival");
        assert_eq!(r.w.borrow().cash, 5000 + r.show.career.earned);
    }
    println!("{cleared} cleared, {lost} lost");
    assert!(cleared > 3, "{cleared} cleared, {lost} lost");
}

/// Hammering the key opens the menu and leaves it open.
#[test]
fn a_hammered_key_does_not_run_through_the_menu() {
    let mut r = Rig::new("hammer");
    r.bring();
    for _ in 0..5 {
        r.step(&[Press::Use]);
        r.run(0.03);
    }
    assert!(r.show.hud.menu.as_ref().is_some_and(|m| m.items.iter().any(|i| i.0 == "Survival Hardcore")), "{:?}", r.show.hud.menu);
}

/// Pause menu and map: clock, orders and words stand still. Loading another save ends the evening.
#[test]
fn a_paused_game_stands_still() {
    let mut r = Rig::new("pause");
    r.bring();
    r.take(0);
    r.take(0);
    r.until("the bout", 90.0, |s| s.fighting());
    r.run(3.0);
    let (before, time, lines) = (r.show.hud.fight.clone(), r.show.time(), r.w.borrow().captions.len());
    r.w.borrow_mut().paused = true;
    r.run(90.0);
    assert!(r.show.held && r.show.fighting());
    assert_eq!((format!("{:?}", r.show.hud.fight), r.show.time(), r.w.borrow().captions.len()), (format!("{before:?}"), time, lines));
    r.w.borrow_mut().paused = false;
    r.run(2.0);
    assert!(!r.show.held && r.show.fighting() && r.show.time() > time);
    // The world is another one.
    r.w.borrow_mut().paused = true;
    r.run(1.0);
    {
        let mut w = r.w.borrow_mut();
        w.loading = true;
        w.paused = false;
        w.things.retain(|i, _| *i == ME);
    }
    r.run(0.2);
    assert!(!r.show.busy(), "{}", r.show.log.join("\n"));
    r.w.borrow_mut().loading = false;
    r.clean("pause");
}

/// Without tickets the boards are found as soon as the player is close enough, and nobody else waits for them.
#[test]
fn boards_hold_nobody_up() {
    for direct in [true, false] {
        let mut r = Rig::new(&format!("boards{direct}"));
        let place = &PLACES[1];
        r.w.borrow_mut().direct = direct;
        r.w.borrow_mut().hour = 23;
        r.w.borrow_mut().me().at = [place.at[0] + 110.0 * place.door.cos(), place.at[1] + 110.0 * place.door.sin(), place.at[2] + 1.0];
        r.run(5.0);
        let count = |r: &Rig, object: bool| r.w.borrow().things.iter().filter(|(i, t)| **i != ME && t.object == object && r.w.borrow().seen.contains(i)).count();
        assert!(count(&r, false) >= 20, "{} people after five seconds, direct {direct}", count(&r, false));
        if !direct {
            r.w.borrow_mut().me().at = [place.at[0] + 35.0 * place.door.cos(), place.at[1] + 35.0 * place.door.sin(), place.at[2] + 1.0];
            r.run(12.0);
        }
        let boards = r.w.borrow().things.iter().filter(|(i, t)| BOARDS.contains(&t.model) && r.w.borrow().seen.contains(i)).count();
        assert_eq!(boards, 24, "direct {direct}\n{}", r.show.log.join("\n"));
        r.w.borrow_mut().me().at = [place.at[0] + 400.0, place.at[1], place.at[2] + 1.0];
        r.run(8.0);
        // What could not be found from there goes as soon as it can.
        r.w.borrow_mut().hour = 12;
        r.w.borrow_mut().me().at = [place.at[0] + 20.0, place.at[1], place.at[2] + 1.0];
        r.run(8.0);
        r.clean("boards");
    }
}

/// Down, counted, up again: the body goes limp, stays for the count and rises by itself, for everybody.
#[test]
fn knockdowns_end_with_the_games_own_way_up() {
    for (stiff, brutal) in [(false, false), (false, true), (true, false)] {
        let (mut rose, mut downs) = (0, 0);
        for seed in 0..8 {
            let dir = std::env::temp_dir().join(format!("cage2-{}-ups{stiff}{brutal}{seed}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let mut r = Rig::at(dir, seed);
            (r.w.borrow_mut().stiff, r.w.borrow_mut().brutal) = (stiff, brutal);
            r.bring();
            r.take(0);
            r.take(0);
            r.until("the bout", 60.0, |s| s.fighting());
            r.until("the end", 400.0, |s| !s.fighting());
            r.leave();
            r.clean("ups");
            let log = r.show.log.join("\n");
            assert!(!log.contains("set upright"), "{log}");
            if !stiff {
                assert!(!log.contains("told again"), "{log}");
            }
            rose += log.matches("animation seen: true").count();
            downs += log.matches(" is up again").count();
        }
        println!("stiff {stiff} brutal {brutal}: {downs} up, {rose} with the animation");
        assert!(downs > 3 && rose >= downs, "{rose} of {downs}");
    }
}

/// After the player's own bout the next two come by themselves, but not before the player is out of the cage.
#[test]
fn the_next_two_wait_until_the_player_is_out() {
    let mut r = Rig::new("nexttwo");
    let place = &PLACES[1];
    r.w.borrow_mut().hour = 23;
    r.w.borrow_mut().me().at = [place.host.0[0] + 1.5, place.host.0[1], place.at[2] + 1.0];
    r.take(0);
    r.take(0);
    r.until("the bout", 120.0, |s| s.fighting() && s.with_player());
    r.until("the end", 400.0, |s| !s.fighting());
    let ring = r.show.ring().unwrap();
    let before = r.show.log.len();
    for _ in 0..(60.0 / DT) as u32 {
        r.w.borrow_mut().me().at = ring.centre;
        r.step(&[]);
    }
    assert!(r.show.hud.menu.is_none(), "the menu opened by itself");
    assert_eq!(r.show.boxers(), 0, "somebody came although the player stands in the cage");
    assert!(r.show.hud.note.as_ref().is_some_and(|n| n.contains("Step out")), "{:?}", r.show.hud.note);
    r.w.borrow_mut().me().at = ring.at(ring.door, 12.0);
    r.run(12.0);
    assert!(r.show.log[before..].iter().any(|l| l.starts_with("card: Opener")), "{}", r.show.log.join("\n"));
    assert!(r.w.borrow().wrong.is_empty(), "{:?}", r.w.borrow().wrong);
}

/// Stars at the cage: the strangers walk out, the bet comes back, and nobody new comes until the stars are gone.
#[test]
fn the_police_end_a_strangers_bout() {
    let mut r = Rig::new("cops");
    r.fights = false;
    let place = &PLACES[1];
    r.w.borrow_mut().hour = 23;
    r.w.borrow_mut().me().at = [place.host.0[0] + 1.5, place.host.0[1], place.at[2] + 1.0];
    r.until("open bets", 90.0, |s| s.hud.wants == Wants::Both && s.hud.prompt.as_ref().is_some_and(|p| p.1 == "Bet"));
    r.step(&[Press::Use]);
    r.run(0.6);
    r.step(&[Press::Use]);
    r.run(0.6);
    r.step(&[Press::Use]);
    r.until("the bout", 90.0, |s| s.fighting());
    r.run(3.0);
    assert!(r.show.career.open_bet > 0 && r.w.borrow().cash < 5000);
    r.w.borrow_mut().wanted = 5;
    r.run(40.0);
    assert!(!r.show.fighting() && r.show.boxers() == 0, "{}", r.show.log.join("\n"));
    assert_eq!((r.show.career.open_bet, r.w.borrow().cash), (0, 5000));
    r.w.borrow_mut().wanted = 0;
    let before = r.show.log.len();
    r.run(15.0);
    assert!(r.show.log[before..].iter().any(|l| l.starts_with("card: Opener")), "{}", r.show.log.join("\n"));
}

/// Two others box and the player wants something else: skips to the result, or fights. A bet is settled either way.
#[test]
fn a_running_bout_can_be_skipped() {
    let (mut won, mut lost) = (0, 0);
    for seed in 0..24 {
        let mut r = Rig::at(std::env::temp_dir().join(format!("cage2-{}-skip{seed}", std::process::id())), seed);
        r.fights = false;
        let place = &PLACES[1];
        r.w.borrow_mut().hour = 23;
        r.w.borrow_mut().me().at = [place.host.0[0] + 1.5, place.host.0[1], place.at[2] + 1.0];
        let (bet, own, big) = (seed % 4 != 3, seed % 2 == 0, seed % 3 == 0);
        if big {
            // Asked for at the big menu.
            r.take(3);
            r.take(0);
            r.take(if bet { 1 } else { 0 });
        } else {
            r.until("open bets", 90.0, |s| s.hud.wants == Wants::Both && s.hud.prompt.as_ref().is_some_and(|p| p.1 == "Bet"));
            if bet {
                r.step(&[Press::Use]);
                r.run(0.6);
                r.step(&[Press::Use]);
                r.run(0.6);
                r.step(&[Press::Use]);
            }
        }
        r.until("the bout", 90.0, |s| s.fighting());
        r.run(if seed % 5 == 0 { 0.5 } else { 12.0 });
        let staked = 5000 - r.w.borrow().cash;
        assert_eq!(staked > 0, bet);
        r.w.borrow_mut().me().at = [place.host.0[0] + 1.5, place.host.0[1], place.at[2] + 1.0];
        r.run(0.5);
        assert_eq!(r.show.hud.tags.len(), 2, "two box and nobody can tell who is who");
        assert!(r.show.on_offer().contains(&r.show.hud.tags[0].0) || r.show.on_offer().contains(&r.show.hud.tags[1].0));
        assert_eq!((r.show.hud.wants, r.show.hud.prompt.as_ref().unwrap().1.as_str()), (Wants::Both, "Skip fight"), "seed {seed} {:?}", r.show.hud);
        r.step(&[if own { Press::Own } else { Press::Use }]);
        r.run(1.0);
        assert!(!r.show.fighting());
        assert_eq!(r.show.career.open_bet, 0);
        r.run(1.0);
        let shown = r.show.hud.bet.clone();
        assert_eq!(shown.is_some(), bet, "seed {seed}");
        if let Some((won, big, _)) = &shown {
            let got = r.w.borrow().cash - 5000;
            assert_eq!(*won, Some(got > 0));
            assert!(big.contains(&format!("${}", got.abs())), "{big}, but {got}");
        }
        match r.w.borrow().cash - 5000 {
            c if c == -staked && bet => lost += 1,
            c if c == (staked as f32 * 1.9) as i64 - staked => won += 1,
            c => panic!("seed {seed}: {c} of {staked}\n{}", r.show.log.join("\n")),
        }
        if own {
            assert!(r.show.hud.menu.as_ref().is_some_and(|m| m.items[0].0.contains("Fight Night")), "seed {seed} {:?}\n{}", r.show.hud, r.show.log.join("\n"));
            r.run(0.6);
            r.step(&[Press::Use]);
            r.run(0.6);
            r.step(&[Press::Use]);
            r.until("the player's bout", 90.0, |s| s.fighting() && s.with_player());
        }
        assert!(r.w.borrow().wrong.is_empty(), "{:?}", r.w.borrow().wrong);
    }
    println!("{won} won, {lost} lost");
    assert!(won > 3 && lost > 3, "{won} won, {lost} lost");
}

/// The crowd watches. It cheers when somebody takes a beating or goes down, and calms down again.
#[test]
fn the_crowd_cheers_only_for_something() {
    let cheer = crate::game::joaat("stand_cheer") as u64;
    let mut share = Vec::new();
    for seed in 0..6 {
        let mut r = Rig::at(std::env::temp_dir().join(format!("cage2-{}-crowd{seed}", std::process::id())), seed);
        r.fights = false;
        let place = &PLACES[1];
        r.w.borrow_mut().hour = 23;
        r.w.borrow_mut().me().at = [place.host.0[0] + 1.5, place.host.0[1], place.at[2] + 1.0];
        let loud = |r: &Rig| r.w.borrow().things.values().filter(|t| t.task == Task::Scene && t.act == cheer && flat(t.at, place.at) > 4.2).count();
        while !r.show.fighting() {
            r.step(&[]);
            assert_eq!(loud(&r), 0, "somebody cheers for nothing");
        }
        let (mut on, mut all) = (0, 0);
        while r.show.fighting() {
            r.step(&[]);
            all += 1;
            on += (loud(&r) > 0) as i32;
        }
        assert!(on > 0, "nobody cheered in a whole bout\n{}", r.show.log.join("\n"));
        share.push(on as f32 / all as f32);
        r.run(1.0);
        assert!(loud(&r) > 8, "the end is worth a cheer");
        r.run(9.0);
        assert_eq!(loud(&r), 0, "they never stop");
    }
    println!("{share:.2?}");
    assert!(share.iter().sum::<f32>() / 6.0 < 0.3, "{share:?}");
}

/// The player hammers away, and the game leaves its marks on the opponent. They are never left standing without a fight,
/// never jump into another pose, and hit back often enough.
#[test]
fn nobody_freezes_under_a_hail_of_blows() {
    for seed in 0..10 {
        let mut r = Rig::at(std::env::temp_dir().join(format!("cage2-{}-hail{seed}", std::process::id())), seed);
        (r.w.borrow_mut().haunted, r.w.borrow_mut().brutal) = (true, seed % 2 == 0);
        r.pace = 0.7;
        r.bring();
        r.take(0);
        r.take(0);
        r.until("the bout", 90.0, |s| s.fighting());
        let (mut idle, mut worst, mut secs) = (0.0f32, 0.0f32, 0.0f32);
        while r.show.fighting() {
            r.step(&[]);
            let up = r.show.hud.count.is_none() && r.show.hud.fight.as_ref().is_some_and(|f| f.clock > 0.5) && r.show.trading();
            let w = r.w.borrow();
            let foe = w.things.iter().find(|(i, t)| **i != ME && !t.object && t.max > 1000 && flat(t.at, r.show.ring().unwrap().centre) < 4.0).map(|p| p.1);
            let boxes = foe.is_some_and(|f| matches!(f.task, Task::Fight(_)));
            idle = if up && !boxes { idle + DT } else { 0.0 };
            secs += if up { DT } else { 0.0 };
            worst = worst.max(idle);
        }
        let log = r.show.log.join("\n");
        assert!(worst < 1.2, "seed {seed}: stood there for {worst:.1} s\n{log}");
        assert_eq!(r.w.borrow().snaps, 0, "seed {seed}\n{log}");
        let thrown = r.show.log.iter().rev().find(|l| l.starts_with("  ") && l.contains("swings ") && !l.contains("You:")).and_then(|l| l.split("swings ").nth(1)?.split(',').next()?.parse::<f32>().ok()).unwrap();
        println!("seed {seed}: idle {worst:.1} s, {thrown} swings in {secs:.0} s");
        assert!(secs / thrown < 5.0, "seed {seed}: {thrown} swings in {secs:.0} s\n{log}");
    }
}

/// A look into Crane's menu sends nobody home: the same two go on, before the bell and in the middle of the bout.
#[test]
fn a_look_at_the_menu_sends_nobody_home() {
    for boxing in [false, true] {
        let mut r = Rig::new(&format!("look{boxing}"));
        r.fights = false;
        let place = &PLACES[1];
        r.w.borrow_mut().hour = 23;
        r.w.borrow_mut().me().at = [place.host.0[0] + 1.5, place.host.0[1], place.at[2] + 1.0];
        r.until("open bets", 90.0, |s| s.hud.wants == Wants::Both);
        if boxing {
            r.until("the bout", 60.0, |s| s.fighting());
            r.run(8.0);
        }
        for _ in 0..3 {
            r.until("Crane", 5.0, |s| s.hud.wants == Wants::Both);
            r.step(&[Press::Own]);
            r.run(3.0);
            assert!(r.show.hud.menu.is_some());
            assert_eq!(r.show.boxers(), 2);
            r.step(&[Press::Back]);
            r.run(1.0);
            assert!(r.show.hud.menu.is_none());
        }
        r.until("the bout", 60.0, |s| s.fighting());
        let cards = |r: &Rig| r.show.log.iter().filter(|l| l.starts_with("card: ")).count();
        assert_eq!(cards(&r), 1, "{}", r.show.log.join("\n"));
        r.until("the end", 400.0, |s| !s.fighting());
        assert!(matches!(r.show.last_end, Some(End::Win(..) | End::Draw)), "{:?}\n{}", r.show.last_end, r.show.log.join("\n"));
        assert_eq!(cards(&r), 1);
        // And picking a fight does send them home.
        r.until("open bets", 90.0, |s| s.hud.wants == Wants::Both && s.hud.prompt.as_ref().is_some_and(|p| p.1 == "Bet"));
        r.take(0);
        r.take(0);
        r.until("the player's bout", 90.0, |s| s.fighting() && s.with_player());
        assert_eq!(r.show.boxers(), 1);
        assert!(r.w.borrow().wrong.is_empty(), "{:?}", r.w.borrow().wrong);
    }
}

/// Crane does not move from his place, and whatever moves him is put right.
#[test]
fn crane_stays_where_he_is() {
    let mut r = Rig::new("crane");
    r.fights = false;
    let place = &PLACES[1];
    r.w.borrow_mut().hour = 23;
    r.w.borrow_mut().me().at = [place.host.0[0] + 1.5, place.host.0[1], place.at[2] + 1.0];
    r.until("Crane", 90.0, |s| s.hud.wants != Wants::Nothing);
    r.run(4.0);
    let who = r.w.borrow().things.iter().filter(|(i, _)| **i != ME).map(|(i, t)| (*i, flat(t.at, place.host.0))).filter(|p| !r.w.borrow().things[&p.0].object).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
    assert!(r.w.borrow().things[&who].frozen);
    r.w.borrow_mut().things.get_mut(&who).unwrap().at[0] += 15.0;
    r.run(4.0);
    let w = r.w.borrow();
    assert!(flat(w.things[&who].at, place.host.0) < 0.1 && w.things[&who].frozen);
}

/// Around the cage a gun is taken out of the hand and the police stay out of it. Further away everything is as before.
#[test]
fn no_weapon_and_no_police_around_the_cage() {
    let mut r = Rig::new("guns");
    let at = PLACES[0].at;
    r.w.borrow_mut().me().at = [at[0] + 30.0, at[1], at[2]];
    r.until("the cage", 60.0, |s| s.ring().is_some());
    r.run(1.0);
    r.w.borrow_mut().gun = true;
    r.run(1.0);
    assert!(r.w.borrow().gun && r.w.borrow().max_wanted == 5, "far away it is nobody's business");
    let ring = r.show.ring().unwrap();
    for d in [0.0, 5.0, 12.0] {
        r.w.borrow_mut().gun = true;
        r.w.borrow_mut().me().at = ring.at(1.0, d);
        r.run(0.6);
        assert!(!r.w.borrow().gun, "armed {d} m from the middle");
        assert_eq!((r.w.borrow().max_wanted, r.w.borrow().ignored), (0, true), "the police come at {d} m");
    }
    r.w.borrow_mut().me().at = ring.at(1.0, 30.0);
    r.run(1.0);
    assert_eq!((r.w.borrow().max_wanted, r.w.borrow().ignored), (5, false), "the police do not come back");
    // Who brings stars along keeps them.
    r.w.borrow_mut().wanted = 2;
    r.w.borrow_mut().me().at = ring.at(1.0, 9.0);
    r.run(1.0);
    assert_eq!((r.w.borrow().wanted, r.w.borrow().max_wanted), (2, 5));
    r.w.borrow_mut().wanted = 0;
    assert!(r.w.borrow().wrong.is_empty(), "{:?}", r.w.borrow().wrong);
}

/// The game itself knocks people out, kills them, or leaves them lying. None of that ends or stops a bout.
#[test]
fn the_game_may_floor_anybody() {
    for stubborn in [false, true] {
        let mut r = Rig::new(&format!("floor{stubborn}"));
        r.w.borrow_mut().stubborn = stubborn;
        r.w.borrow_mut().floors = true;
        r.bring();
        r.take(0);
        r.take(0);
        r.until("the bout", 90.0, |s| s.fighting());
        for k in 0..(400.0 / DT) as u32 {
            if !r.show.fighting() {
                break;
            }
            if k % 400 == 399 {
                let mut w = r.w.borrow_mut();
                let foe = w.things.iter().find(|(i, t)| **i != ME && matches!(t.task, Task::Fight(_))).map(|(i, _)| *i);
                if let Some(t) = foe.and_then(|f| w.things.get_mut(&f)) {
                    match k / 400 % 3 {
                        0 => t.cold = true,
                        1 => t.health = 0,
                        _ => t.limp = 60.0,
                    }
                }
            }
            r.step(&[]);
        }
        assert!(matches!(r.show.last_end, Some(End::Win(..) | End::Draw)), "{:?}\n{}", r.show.last_end, r.show.log.join("\n"));
        r.leave();
        r.clean("floored");
    }
}

/// The checks above are worth something only if wrong values are noticed.
#[test]
fn the_fake_notices_wrong_values() {
    let w = Rc::new(RefCell::new(World::new()));
    let mut f = Fake(w.clone());
    let bits = |v: f32| v.to_bits() as u64;
    let mut walk = [ME, 0, 0, 0, bits(1.0), 0, bits(40_000.0), 0, 0, 0, 0, 0];
    w.borrow_mut().things.insert(5, World::new().things[&ME].clone());
    walk[0] = 5;
    let cases: Vec<(&'static Cmd, Vec<u64>)> = vec![
        (&c::TASK_GO_STRAIGHT_TO_COORD, walk.to_vec()),
        (&c::SET_ENTITY_HEADING, vec![5, 0, bits(90.0)]),
        (&c::SET_ENTITY_HEALTH, vec![5, 0, 0, 0, 0, 0, 0]),
        (&c::SET_ENTITY_HEADING, vec![5, 0]),
        (&c::VISE_CREATE_PED, vec![1, 0, bits(1.0), bits(180.0)]),
        (&c::VISE_ADD_CASH, vec![1, 5]),
        (&c::TASK_COMBAT_PED, vec![ME, 0, 5, 0, 0, 16, 0, 0]),
        (&c::TASK_START_SCENARIO_IN_PLACE_HASH, vec![5, 0, 1, 0, 0, 0, 0, 0]),
    ];
    for (cmd, args) in cases {
        let before = w.borrow().wrong.len();
        f.call(cmd, &args);
        assert!(w.borrow().wrong.len() > before, "{} was not noticed", cmd.name);
    }
}

/// A save beside a cage is loaded: no line, no key, no cage and no money until the world has been in view for a moment.
#[test]
fn nothing_shows_while_the_game_loads() {
    type Cover = fn(&mut World, bool);
    let covers: [(&str, Cover); 6] = [
        ("loading", |w, on| w.loading = on),
        ("black", |w, on| w.faded = on),
        ("dim", |w, on| w.dim = on),
        ("switch", |w, on| w.switching = on),
        ("scene", |w, on| w.streaming = on),
        ("camera", |w, on| w.filmed = on),
    ];
    let place = &PLACES[1];
    for (name, cover) in covers {
        for hour in [12, 23] {
            let mut r = Rig::new(&format!("load{name}{hour}"));
            r.show.in_view = 0.0;
            r.show.career.owed = 500;
            r.w.borrow_mut().hour = hour;
            r.w.borrow_mut().me().at = [place.at[0] + 12.0 * place.door.cos(), place.at[1] + 12.0 * place.door.sin(), place.at[2] + 1.0];
            cover(&mut r.w.borrow_mut(), true);
            let quiet = |r: &mut Rig, seconds: f32| {
                for _ in 0..(seconds / DT) as u32 {
                    r.step(&[]);
                    let h = &r.show.hud;
                    assert!(h.prompt.is_none() && h.note.is_none() && h.banner.is_none() && h.speech.is_none() && h.menu.is_none() && h.wants == Wants::Nothing, "{name} {hour}: {h:?}");
                    assert!(!r.show.busy() && r.w.borrow().captions.is_empty() && r.w.borrow().cash == 5000, "{name} {hour}");
                }
            };
            quiet(&mut r, 12.0);
            cover(&mut r.w.borrow_mut(), false);
            quiet(&mut r, crate::show::SETTLED - 0.2);
            r.run(4.0);
            assert_eq!(r.w.borrow().cash, 5500, "{name} {hour}");
            assert!(if hour == 12 { r.show.hud.prompt.is_some() } else { r.show.busy() }, "{name} {hour}: {:?}", r.show.hud);
        }
    }
}

/// Not stepping in, or nobody coming, later in a survival run: the pot is paid, and nothing is promised that is not.
#[test]
fn a_run_called_off_keeps_its_pot() {
    use crate::logic::career::pot;
    for (name, beaten, hard, says, back) in [
        ("none", 0, false, "Your money goes back.", 100),
        ("one", 1, false, "The run is over.", 0),
        ("round", 3, false, "Crane pays you the pot, $150.", pot(1, false)),
        ("later", 7, true, "Crane pays you the pot, $700.", pot(2, true)),
    ] {
        let mut r = Rig::new(&format!("off{name}"));
        let entry = if hard { 250 } else { 100 };
        r.bring();
        r.take(1 + hard as usize);
        r.stays = beaten == 0;
        r.take(0);
        if beaten > 0 {
            r.until("the bout", 120.0, |s| s.fighting());
            r.stays = true;
            r.show.end_run_with(beaten - 1, End::Win(Side::A, How::Points));
            r.until("the end", 20.0, |s| !s.fighting());
            // Out of the cage before the next one.
            let c = r.show.ring().unwrap().centre;
            (r.w.borrow_mut().me().at[0], r.w.borrow_mut().me().at[1]) = (c[0] + 7.0, c[1]);
            if beaten % 3 == 0 {
                r.until("the choice", 30.0, |s| s.hud.menu.is_some());
                r.take(0);
            }
        }
        r.until("the call", 400.0, |s| s.log.iter().any(|l| l.starts_with("called off: You did not step in.")));
        let note = r.show.hud.note.clone().unwrap();
        assert!(note.contains(says), "{name}: {note}");
        r.run(4.0);
        assert_eq!(r.w.borrow().cash, 5000 - entry + back, "{name}\n{}", r.show.log.join("\n"));
        r.leave();
        r.clean(name);
        assert_eq!(r.w.borrow().cash, 5000 + r.show.career.earned, "{name}");
    }
}

/// Another save is loaded with the pause flags up all the way: still nothing is shown, and no old request is carried over.
#[test]
fn a_load_out_of_the_pause_menu_is_a_load() {
    let mut r = Rig::new("pauseload");
    r.w.borrow_mut().hour = 12;
    let place = &PLACES[1];
    r.w.borrow_mut().paused = true;
    r.input(Input { bring: true, ..Input::default() });
    r.run(1.0);
    r.w.borrow_mut().loading = true;
    r.w.borrow_mut().me().at = [place.at[0] + 12.0 * place.door.cos(), place.at[1] + 12.0 * place.door.sin(), place.at[2] + 1.0];
    r.run(5.0);
    r.w.borrow_mut().loading = false;
    r.w.borrow_mut().paused = false;
    for _ in 0..((crate::show::SETTLED - 0.2) / DT) as u32 {
        r.step(&[]);
        assert!(r.show.hud.prompt.is_none() && r.show.hud.note.is_none() && !r.show.busy(), "{:?}", r.show.hud);
    }
    r.run(4.0);
    assert!(r.show.hud.prompt.is_some() && !r.show.busy(), "{:?}", r.show.hud);
}

/// "Bring the cage here" and then a load: the old place is forgotten.
#[test]
fn a_search_does_not_outlive_a_load() {
    let mut r = Rig::new("searchload");
    r.input(Input { bring: true, ..Input::default() });
    r.w.borrow_mut().loading = true;
    r.run(3.0);
    r.w.borrow_mut().loading = false;
    r.run(12.0);
    assert!(!r.show.busy(), "{}", r.show.log.join("\n"));
}
