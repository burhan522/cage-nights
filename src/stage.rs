//! Everything the mod puts into the world, in one owner: people, fence, the player's state. `strike_down` gives all of
//! it back and is the only way out, whatever happened before.
use crate::game::{Game, Handle, Made, Order, joaat};
use crate::logic::bout::{Look, Side};
use crate::logic::ring::{Ring, SIDES, V3, flat, heading, turn};
use crate::logic::rng::Rng;
use crate::logic::roster::CROWD;
use crate::places::Place;
use std::collections::VecDeque;
use std::time::Instant;

/// Chain-link of the game, best first. The first one stands in every cage of the first Cage Nights: 1.17 m wide, 6.39 m tall.
pub const BOARDS: [u64; 4] = [0x9AA1_5794_AA59_AB98, 0x10A4_08AE_1C50_C8B9, 0x736B_F1CE_5C31_8BF4, 0xDA24_A006_72BF_536F];
/// Crane.
pub const HOST: u64 = 0x83A3_FD67_BAE4_C21F;
const LAMP: u64 = 0x890E_6F9B_BC3E_42EC;
/// The referee, best first.
pub const REFEREES: [u64; 3] = [0x96D9_2D9F_2D39_D637, 0x0CF7_D6E4_2B58_5A9F, 0xAFC1_AF61_FA61_5800];
/// Stations of the game's radio: southern hip-hop for the evening, metal for Survival.
pub const HIP_HOP: &str = "radio_dirty_south_classics";
pub const METAL: &str = "radio_the_chamber";
/// How often a speaker is asked for a station before it may play what it likes.
const ASK: u32 = 8;
/// Plays the game's own radio.
const SPEAKER: u64 = 0x0BC2_D03B_8F26_694C;
/// What people around the cage do.
/// What they do while nothing much happens. Nobody claps all night.
const ACTS: [&str; 5] = ["stand_armscrossed", "stand_drink", "stand_armscrossed", "stand_cellphone", "stand_smoke"];
/// From the centre to a post, as at the measured places.
const POST: f32 = 3.6;
/// How far the gate stands open, radians.
const WIDE_OPEN: f32 = 1.9;
/// Actions a swing may be, read from the game's own list.
static STRIKES: &[u8] = include_bytes!("../data/strikes.bin");
/// Nobody reels longer than this at a stretch, and after it stands firm for so long.
const REEL: f32 = 0.7;
const FIRM: f32 = 1.4;
/// The referee keeps this far from the player.
const REF_ROOM: f32 = 2.4;
/// Closer than this, and in front, a punch of the player could land on the referee.
const REF_REACH: f32 = 2.2;
/// In front of the player, radians to either side. Wider for the referee: a swing may turn the player a little.
const FOE_AHEAD: f32 = 0.87;
const REF_AHEAD: f32 = 1.75;
/// Real health of a fighter. High, so the game never decides a bout by itself.
pub const TOUGH: i32 = 1500;
/// Middle of a standing body above the ground.
const HIP: f32 = 1.0;
const WAIT_MODEL: f32 = 12.0;
const WAIT_BODY: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Fighter(usize),
    Watcher,
    Panel(usize),
    Gate(usize),
    Host,
    Referee,
    Prop,
}

#[derive(Clone, Debug)]
struct Job {
    what: What,
    model: u64,
    at: V3,
    heading: f32,
    t: f32,
    asked: bool,
    before: Vec<Handle>,
    tries: u32,
    /// The game tells by itself what became of this one.
    ticket: Option<u64>,
    /// What came of the ticket, which can be asked only once.
    got: Option<Handle>,
}

impl Job {
    fn thing(&self) -> bool {
        matches!(self.what, What::Panel(_) | What::Prop | What::Gate(_))
    }
}

#[derive(Clone, Copy, Debug)]
struct Person {
    h: Handle,
    /// Health at the last look.
    health: i32,
    /// Health changes made here must not count as blows.
    mute: f32,
    /// When the next new task is allowed.
    rest: f32,
    /// Lies on purpose for this long.
    down: f32,
    /// The game took an order to swing this long ago: it counts as a swing even when the game does not show one.
    ordered: f32,
    /// The game took an order since the last look.
    fresh: bool,
    /// Where they still have to walk, and how far they are with it.
    path: [V3; 3],
    leg: usize,
    /// Since when they get nowhere, and from where.
    still: f32,
    was: V3,
    /// Height of the standing body.
    height: f32,
    rise: Option<Rise>,
    /// On the floor although nobody put them there.
    flat: f32,
    /// How long the game has been calling them in the middle of the same blow.
    blow: f32,
    revive: f32,
    dead: f32,
    /// Which kind of order was given, and how long ago.
    sent: Option<(usize, f32)>,
    /// Reels from a blow for this long: no order, no swing.
    stun: f32,
    /// Since when a knockout of the game's own is being refused.
    turn: f32,
    /// How long they should have been lying, how often they had to be told again, and whether it took the game's knockout.
    lying: f32,
    drops: u32,
    knocked: bool,
    /// Called unconscious while upright for this long.
    stands: f32,
    /// Reeling at a stretch for this long, and not again for so long after it.
    reeled: f32,
    firm: f32,
    /// Their fight was cut off and has to be ordered again, whatever the game says about them.
    cut: bool,
}

/// Getting up, watched until it is done.
#[derive(Clone, Copy, Debug, Default)]
struct Rise {
    t: f32,
    tried: f32,
    lifts: u32,
    steady: f32,
    /// How deep the body was, and how long it has been back at full height.
    low: f32,
    tall: f32,
    rose: bool,
    /// Neither limp nor getting up nor unconscious for this long, whatever else the game calls it.
    upright: f32,
}

/// The camera on somebody who does not get up again.
#[derive(Clone, Copy, Debug)]
struct Shot {
    cam: u32,
    of: Handle,
    angle: f32,
    t: f32,
}

impl Person {
    fn new(h: Handle, health: i32) -> Self {
        Self { h, health, mute: 0.3, rest: 0.0, down: 0.0, ordered: 0.0, fresh: false, path: [[0.0; 3]; 3], leg: 3, still: 0.0, was: [0.0; 3], height: f32::NAN, rise: None, flat: 0.0, blow: 0.0, revive: 0.0, dead: 0.0, sent: None, stun: 0.0, turn: 9.0, lying: 0.0, drops: 0, knocked: false, stands: 0.0, reeled: 0.0, firm: 0.0, cut: false }
    }

    /// Reels from a blow. Never for long: whoever is hit again and again still gets to box.
    fn reel(&mut self, seconds: f32) {
        if self.firm <= 0.0 {
            self.stun = self.stun.max(seconds.min(REEL - self.reeled));
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Player {
    h: Handle,
    health: i32,
}

/// A model with its box.
#[derive(Clone, Copy, Debug)]
struct Piece {
    model: u64,
    wide: f32,
    low: V3,
    high: V3,
}

impl Piece {
    /// Position and heading that put the middle of the piece at `mid`, standing on the ground, its width along `along`.
    fn seat(&self, mid: V3, along: f32) -> (V3, f32) {
        let (low, high) = (self.low, self.high);
        let turn = if high[0] - low[0] >= high[1] - low[1] { along } else { along - std::f32::consts::FRAC_PI_2 };
        // The model's own origin is rarely its middle.
        let (cx, cy) = ((low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0);
        let (s, c) = turn.sin_cos();
        let pi = std::f32::consts::PI;
        ([mid[0] - (cx * c - cy * s), mid[1] - (cx * s + cy * c), mid[2] - low[2]], (turn + pi).rem_euclid(2.0 * pi) - pi)
    }
}

/// Where the k-th of n boards stands along one side, from its middle. The outer ones end at the posts.
fn row(side: f32, wide: f32, n: usize, k: usize) -> f32 {
    if n < 2 { 0.0 } else { (side - wide).max(0.0) * (k as f32 / (n - 1) as f32 - 0.5) }
}

/// The door of the cage, made of the same boards as the rest. It swings outwards on one post.
#[derive(Clone, Debug)]
struct Gate {
    h: Vec<Option<Handle>>,
    piece: Piece,
    /// 0 shut, 1 open.
    now: f32,
    goal: f32,
}

impl Gate {
    fn seat(&self, ring: Ring, k: usize) -> (V3, f32) {
        let (mid, a) = ring.side(0);
        let along = a + std::f32::consts::FRAC_PI_2;
        let half = ring.side_length() / 2.0;
        // Just outside the boards, so it never stands in them.
        let hinge = [mid[0] + 0.12 * a.cos() + half * along.cos(), mid[1] + 0.12 * a.sin() + half * along.sin(), mid[2]];
        let to = along + WIDE_OPEN * self.now;
        let off = half - row(ring.side_length(), self.piece.wide, self.h.len(), k);
        self.piece.seat([hinge[0] - off * to.cos(), hinge[1] - off * to.sin(), hinge[2]], to)
    }
}

/// Finds out which action a visible swing is, a part of the list per frame.
#[derive(Default)]
struct Learner {
    at: usize,
    of: Option<Handle>,
}

pub struct Stage {
    pub ring: Option<Ring>,
    pub notes: Vec<String>,
    player: Option<Player>,
    fighters: [Option<Person>; 2],
    you: Option<Person>,
    /// On their way out of the cage, and how long already.
    leaving: Vec<(Person, f32)>,
    host: Option<Handle>,
    /// Crane's place, and how long he has been standing there undisturbed.
    post: (V3, f32, f32),
    referee: Option<Handle>,
    referee_next: f32,
    crowd: Vec<Handle>,
    /// How long they still go wild.
    wild: f32,
    everybody: bool,
    speakers: Vec<Handle>,
    radio_next: f32,
    /// What is to be heard, and how often it was asked for.
    pub song: &'static str,
    asked: (&'static str, u32),
    shot: Option<Shot>,
    slow: Option<(f32, f32, Instant)>,
    /// Orders given and followed: straight into the melee, one certain move.
    pub ways: [(u32, u32); 2],
    /// The two are boxing right now: whoever stands about is sent in again.
    pub live: bool,
    /// Somebody is near enough to see the light.
    pub lit: bool,
    /// The place has lamps of its own.
    lamps: bool,
    stars: i32,
    armed: bool,
    arm_check: f32,
    armed_for: f32,
    flee_check: f32,
    sent_in: u32,
    fence: Vec<Handle>,
    gate: Option<Gate>,
    /// Directions of the two corners.
    corners: [f32; 2],
    waited: f32,
    show_again: f32,
    looked: bool,
    jobs: VecDeque<Job>,
    /// Ordered, but not wanted any more: removed as soon as they appear.
    late: Vec<Job>,
    models: Vec<u64>,
    learner: Learner,
    law_off: bool,
    rng: Rng,
    pub lost_jobs: u32,
    /// Boards standing, and things that had to be ordered again.
    boards: u32,
    lost_orders: u32,
    /// Knockouts of the game's own that were refused.
    pub refused: u32,
    keep_check: f32,
    gone_check: f32,
    gone_for: u32,
    pub removed: u32,
}

fn standing(p: V3) -> V3 {
    [p[0], p[1], p[2] + HIP]
}

/// The same spot, or the nearest one that far inside the fence.
fn hold_in(ring: Ring, p: V3, room: f32) -> V3 {
    let (d, most) = (flat(p, ring.centre), ring.inner - room);
    if d <= most {
        return p;
    }
    let k = most / d;
    [ring.centre[0] + (p[0] - ring.centre[0]) * k, ring.centre[1] + (p[1] - ring.centre[1]) * k, p[2]]
}

/// A camera near the floor, inside the fence, looking at somebody who lies there.
fn seen_from(ring: Ring, body: V3, angle: f32) -> (V3, V3) {
    let mut from = hold_in(ring, [body[0] + 2.5 * angle.cos(), body[1] + 2.5 * angle.sin(), body[2]], 0.35);
    from[2] = ring.centre[2] + 0.9;
    (from, [body[0], body[1], ring.centre[2] + 0.3])
}

/// One step further on the way somebody has to go. Whoever gets nowhere is helped along.
fn walk_on(game: &mut Game, p: &mut Person, dt: f32, ring: Ring) {
    let (Some(to), Some(at)) = (p.path.get(p.leg).copied(), game.position(p.h)) else { return };
    let mut next = flat(at, to) < 0.7;
    if flat(at, p.was) > 0.25 {
        p.was = at;
        p.still = 0.0;
    }
    p.still += dt;
    p.rest -= dt;
    if !next && p.still > 2.2 && ring.inside(to, 0.0) {
        game.place(p.h, standing(to), heading(to, ring.centre));
        next = true;
    }
    if next || p.still > 4.0 {
        p.leg += 1;
        (p.rest, p.still) = (0.0, 0.0);
        if p.leg == p.path.len() && ring.inside(to, 0.0) {
            game.face(p.h, standing(ring.centre), 2000);
        }
    } else if p.rest <= 0.0 {
        p.rest = 2.0;
        game.walk(p.h, standing(to), 1.3, 8000);
    }
}

/// Health first, then nothing in the way, then the game's own way back to the feet.
fn begin_rise(game: &mut Game, p: &mut Person, full: i32) {
    p.down = 0.0;
    p.rest = 0.0;
    p.mute = p.mute.max(0.4);
    p.rise = Some(Rise::default());
    if game.finished(p.h) {
        game.revive(p.h);
    }
    game.set_health(p.h, full);
    if std::mem::take(&mut p.knocked) || game.knocked_out(p.h) || game.out(p.h) {
        game.let_up(p.h);
    } else {
        game.release(p.h);
    }
}

/// Letting go again in between starts the animation over, and to clear the body's tasks puts it upright from one frame to
/// the next. So: let go once, then hands off, and more only when nothing came of it for a long while. While the body gets
/// up it already counts as standing at full height: that is no reason to step in.
fn tend_rise(game: &mut Game, p: &mut Person, dt: f32, full: i32, ring: Ring, player: bool) -> Option<String> {
    let mut r = p.rise?;
    (r.t, r.tried) = (r.t + dt, r.tried + dt);
    p.mute = p.mute.max(0.2);
    let at = game.position(p.h)?;
    let (rising, cold) = (game.getting_up(p.h), game.senseless(p.h));
    let off = if p.height.is_finite() { at[2] - p.height } else { 0.0 };
    r.low = r.low.min(off);
    r.rose |= rising;
    let lies = rising || cold || off < -0.25 || game.ragdoll(p.h) || game.finished(p.h);
    r.steady = if lies { 0.0 } else { r.steady + dt };
    let up = !rising && off > -0.25 && !game.ragdoll(p.h) && !game.finished(p.h) && !game.knocked_out(p.h) && !game.out(p.h);
    r.upright = if up { r.upright + dt } else { 0.0 };
    // Back at full height although the game still calls it lying: that is standing.
    r.tall = if off > -0.15 && !rising && r.low < -0.4 { r.tall + dt } else { 0.0 };
    let mut told = None;
    let mut done = r.steady > 0.35 && r.t > 1.2;
    if done {
        told = Some(format!("on the feet after {:.1} s, lowest {:.2} m, animation seen: {}, let go again {} times", r.t, r.low, r.rose, r.lifts));
    } else if r.tall > 2.5 || r.upright > if r.rose { 0.7 } else { 2.0 } {
        // Long enough for every way of getting up. Nothing is cleared, the next order ends whatever is left of it.
        told = Some(format!("on the feet after {:.1} s, the game still called it lying, animation seen: {}", r.t, r.rose));
        done = true;
    } else if r.t > 9.5 && !rising {
        // It never came: upright without it.
        if game.finished(p.h) {
            game.revive(p.h);
        }
        game.set_health(p.h, full);
        game.wake(p.h);
        game.stop_now(p.h);
        told = Some(format!("still down after {:.1} s, set upright (cold {cold}, out {}, limp {}, {off:.2} m)", r.t, game.knocked_out(p.h), game.ragdoll(p.h)));
        done = true;
    } else if !rising && r.tall <= 0.0 && lies && r.tried > 2.2 {
        r.lifts += 1;
        r.tried = 0.0;
        if game.finished(p.h) {
            game.revive(p.h);
        }
        game.set_health(p.h, full);
        game.let_up(p.h);
    }
    p.rise = (!done).then_some(r);
    if done && ring.inside(at, 0.0) && !player {
        game.stays_up(p.h);
    }
    // Slipped under the ground: back to the middle.
    if done && at[2] < ring.centre[2] - 0.6 {
        let to = ring.at(1.0, 0.8);
        game.place(p.h, standing(to), 0.0);
    }
    told
}

impl Stage {
    pub fn new(seed: u64) -> Self {
        Self {
            ring: None, notes: Vec::new(), player: None, fighters: [None; 2], you: None, leaving: Vec::new(), host: None, post: ([0.0; 3], 0.0, 0.0), referee: None, referee_next: 0.0, crowd: Vec::new(), wild: 0.0, everybody: false, speakers: Vec::new(), radio_next: 0.0, song: HIP_HOP, asked: ("", 0), shot: None, slow: None, ways: [(0, 0); 2], live: false, lit: false, lamps: false, stars: 5, armed: false, arm_check: 0.0, armed_for: 0.0, flee_check: 0.0, sent_in: 0, fence: Vec::new(), gate: None, corners: [0.0; 2], waited: 0.0, show_again: 0.0, looked: false, jobs: VecDeque::new(), late: Vec::new(),
            models: Vec::new(), learner: Learner::default(), law_off: false, rng: Rng::new(seed), lost_jobs: 0, boards: 0, lost_orders: 0, refused: 0, keep_check: 0.0, gone_check: 1.0, gone_for: 0, removed: 0,
        }
    }

    /// Another save was loaded: what stood here belonged to the world before it.
    pub fn swept_away(&mut self, game: &mut Game, dt: f32) -> bool {
        self.gone_check -= dt;
        if self.gone_check > 0.0 || self.fence.is_empty() {
            return false;
        }
        self.gone_check = 1.0;
        let any = self.fence.iter().chain(&self.crowd).chain(&self.host).take(6).any(|h| game.exists(*h));
        self.gone_for = if any { 0 } else { self.gone_for + 1 };
        self.gone_for >= 2
    }

    #[cfg(test)]
    pub fn count_fighters(&self) -> usize {
        self.fighters.iter().flatten().count()
    }

    /// The player is one of the two in the cage.
    pub fn boxing(&self) -> bool {
        self.you.is_some()
    }

    pub fn up(&self) -> bool {
        self.ring.is_some()
    }

    pub fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }

    pub fn body(&self, slot: usize) -> Option<Handle> {
        self.fighters.get(slot).copied().flatten().map(|p| p.h)
    }

    /// Asks for the cage's parts ahead of time. True when it can be put up.
    pub fn warm(&mut self, game: &mut Game, dt: f32) -> bool {
        self.waited += dt;
        let mut all = true;
        for model in BOARDS.into_iter().take(2) {
            if !self.models.contains(&model) && self.waited <= dt {
                self.want(game, model);
            }
            all &= !self.models.contains(&model) || game.model_loaded(model);
        }
        all || self.waited > 6.0
    }

    /// Starts putting up the cage. Nobody is moved: the player walks in and out through the door.
    pub fn raise(&mut self, game: &mut Game, centre: V3, door: f32, place: Option<&Place>) -> bool {
        let Some(h) = game.player() else { return false };
        let inner = POST * (std::f32::consts::PI / SIDES as f32).cos();
        let ring = Ring { centre, inner, door };
        self.ring = Some(ring);
        self.player = Some(Player { h, health: game.health(h).max(1) });
        self.corners = [door, door + std::f32::consts::PI];
        self.lamps = place.is_some_and(|p| p.things.iter().any(|t| t.0 == LAMP));
        let job = |what, model, at, heading| Job { what, model, at, heading, t: 0.0, asked: false, before: Vec::new(), tries: 0, ticket: None, got: None };
        if !self.put_fence(game, ring, BOARDS[0]) {
            self.notes.push("no fence board fits, the crowd is the wall".into());
        }
        if let Some(p) = place {
            self.want(game, HOST);
            self.jobs.push_back(job(What::Host, HOST, standing(p.host.0), p.host.1));
        }
        for model in REFEREES {
            if game.request_model(model) {
                self.models.push(model);
                let at = standing(ring.at(door + std::f32::consts::FRAC_PI_2, ring.inner - 0.7));
                self.jobs.push_back(job(What::Referee, model, at, heading(at, centre)));
                break;
            }
        }
        let size = place.map_or(14, |p| p.crowd);
        for i in 0..size {
            // The way to the door stays free.
            let a = door + 0.6 + (std::f32::consts::TAU - 1.2) * (i as f32 + 0.5) / size as f32;
            let row = [1.5, 2.7, 3.9][i % 3];
            let mut at = ring.at(a, POST + row + self.rng.unit() * 0.5);
            let Some(z) = game.ground([at[0], at[1], centre[2] + 1.5]).filter(|z| (z - centre[2]).abs() < 1.0) else { continue };
            at[2] = z;
            if place.is_some_and(|p| flat(p.host.0, at) < 1.0 || p.things.iter().any(|t| flat(t.1, at) < 0.9)) {
                continue;
            }
            let model = CROWD[self.rng.below(CROWD.len())];
            self.want(game, model);
            self.jobs.push_back(job(What::Watcher, model, standing(at), heading(at, centre)));
        }
        for (model, at, heading) in place.map_or(&[][..], |p| p.things) {
            self.want(game, *model);
            self.jobs.push_back(Job { tries: 1, ..job(What::Prop, *model, *at, *heading) });
        }
        true
    }

    /// Orders the boards of all sides and of the door, all of one kind. Starts looking at `first`.
    fn put_fence(&mut self, game: &mut Game, ring: Ring, first: u64) -> bool {
        let at = BOARDS.iter().position(|b| *b == first).unwrap_or(0);
        let from: Vec<u64> = BOARDS.iter().cycle().skip(at).take(BOARDS.len()).copied().collect();
        let Some(piece) = self.pick(game, &from, 0.6..=3.2, 1.8) else { return false };
        let job = |what, at, heading| Job { what, model: piece.model, at, heading, t: 0.0, asked: false, before: Vec::new(), tries: 0, ticket: None, got: None };
        let side = ring.side_length();
        let n = (side / piece.wide - 0.08).ceil().max(1.0) as usize;
        for i in 1..SIDES {
            let (mid, a) = ring.side(i);
            let along = a + std::f32::consts::FRAC_PI_2;
            for k in 0..n {
                let off = row(side, piece.wide, n, k);
                let (at, turn) = piece.seat([mid[0] + off * along.cos(), mid[1] + off * along.sin(), mid[2]], along);
                self.jobs.push_back(job(What::Panel(i * 10 + k), at, turn));
            }
        }
        let gate = Gate { h: vec![None; n], piece, now: 1.0, goal: 1.0 };
        for k in 0..n {
            let (at, turn) = gate.seat(ring, k);
            self.jobs.push_back(job(What::Gate(k), at, turn));
        }
        self.gate = Some(gate);
        true
    }

    /// The first of these models that is there and has a usable size.
    fn pick(&mut self, game: &mut Game, from: &[u64], fits: std::ops::RangeInclusive<f32>, least: f32) -> Option<Piece> {
        for model in from.iter().copied() {
            if !game.request_model(model) {
                continue;
            }
            // Asked for and kept: to let go of it here would take it away from the boards that are about to be ordered.
            if !self.models.contains(&model) {
                self.models.push(model);
            }
            let size = game.model_size(model);
            let Some((low, high)) = size else { continue };
            let (x, y, tall) = (high[0] - low[0], high[1] - low[1], high[2] - low[2]);
            let wide = x.max(y);
            self.notes.push(format!("piece {model:016X}: {x:.2} x {y:.2} x {tall:.2}"));
            if fits.contains(&wide) && (least..=9.0).contains(&tall) {
                return Some(Piece { model, wide, low, high });
            }
        }
        None
    }

    /// The player deals with the cage now: noted as they are, and the police look away.
    pub fn enter(&mut self, game: &mut Game) {
        let Some(h) = game.player() else { return };
        self.player = Some(Player { h, health: game.health(h).max(1) });
        if !self.law_off {
            game.blind_eye(h, true);
            self.stars = game.no_stars(h);
        }
        self.law_off = true;
    }

    /// The bout is over for the player: healed, and free to go.
    pub fn let_go(&mut self, game: &mut Game) {
        self.normal_pace(game);
        self.end_shot(game);
        self.live = false;
        if let Some(you) = self.you.take() {
            game.guard(you.h, false);
            if you.down > 0.0 || you.rise.is_some() {
                game.let_up(you.h);
            }
            self.heal(game);
        }
    }

    /// The player turns away from the cage, which stays.
    pub fn leave(&mut self, game: &mut Game) {
        self.let_go(game);
        for slot in 0..2 {
            self.send_out(game, slot);
        }
        self.swing_gate(true);
        self.law_back(game);
    }

    /// The police still care about what happens here.
    pub fn lawful(&self) -> bool {
        !self.law_off
    }

    pub fn law_back(&mut self, game: &mut Game) {
        if std::mem::take(&mut self.law_off) && let Some(me) = self.player {
            game.blind_eye(me.h, false);
            game.stars(self.stars);
        }
    }

    pub fn swing_gate(&mut self, open: bool) {
        if let Some(g) = self.gate.as_mut() {
            g.goal = if open { 1.0 } else { 0.0 };
        }
    }

    /// Whether the player stands inside, with room to the fence for a positive `room`.
    pub fn inside(&self, game: &mut Game, room: f32) -> Option<bool> {
        let at = game.player().and_then(|h| game.position(h))?;
        self.ring.map(|r| r.inside(at, -room))
    }

    fn want(&mut self, game: &mut Game, model: u64) {
        if !self.models.contains(&model) && game.request_model(model) {
            self.models.push(model);
        }
    }

    /// Orders a fighter into one of the two corners.
    pub fn call_in(&mut self, game: &mut Game, slot: usize, model: u64) {
        let Some(ring) = self.ring.filter(|_| slot < 2) else { return };
        self.send_out(game, slot);
        self.want(game, model);
        let you = game.player().and_then(|h| game.position(h));
        let pi = std::f32::consts::PI;
        if slot == 0 {
            // Two of them: left and right of the door, so nobody walks through anybody.
            self.corners = [ring.door + pi / 2.0, ring.door - pi / 2.0];
        } else if self.fighters[0].is_none() && !self.jobs.iter().any(|j| j.what == What::Fighter(0)) {
            // Far from the player, wherever they stand in the cage.
            let at = you.filter(|p| ring.inside(*p, 0.0) && flat(*p, ring.centre) > 0.5);
            let a = at.map_or(ring.door, |p| crate::logic::ring::angle(p[1] - ring.centre[1], p[0] - ring.centre[0]));
            self.corners = [a, a + pi];
        }
        // Everybody comes in through the door, from a spot in front of it where nobody stands.
        let taken: Vec<V3> = you.into_iter().chain(self.jobs.iter().filter(|j| matches!(j.what, What::Fighter(_))).map(|j| j.at)).collect();
        let mut best = (f32::MIN, None);
        for (out, aside) in [(2.4, 1.1), (2.4, -1.1), (3.6, 0.0), (4.4, 1.3), (4.4, -1.3)] {
            let mid = ring.at(ring.door, POST + out);
            let mut at = [mid[0] - aside * ring.door.sin(), mid[1] + aside * ring.door.cos(), mid[2]];
            let Some(z) = game.ground([at[0], at[1], at[2] + 1.5]).filter(|z| (z - ring.centre[2]).abs() < 1.0) else { continue };
            at[2] = z;
            let room = taken.iter().map(|t| flat(*t, at)).fold(4.0, f32::min) - out * 0.05;
            if room > best.0 {
                best = (room, Some(at));
            }
        }
        // No ground in front of the door: straight into the corner.
        let at = standing(best.1.unwrap_or_else(|| self.corner(ring, slot)));
        // Before the fence and the crowd: the night waits for this one.
        self.jobs.push_front(Job {
            what: What::Fighter(slot), model, at, heading: heading(at, ring.centre), t: 0.0, asked: false, before: Vec::new(), tries: 0, ticket: None, got: None });
    }

    /// The way through the door into a corner.
    fn way_in(&self, ring: Ring, slot: usize) -> [V3; 3] {
        [ring.at(ring.door, POST + 1.1), ring.at(ring.door, ring.inner - 1.1), self.corner(ring, slot)]
    }

    /// Both stand in their corners.
    pub fn arrived(&self) -> bool {
        self.fighters.iter().flatten().all(|p| p.leg >= p.path.len())
    }

    /// Both stop boxing and stay where they are.
    pub fn hold_up(&mut self, game: &mut Game) {
        if std::mem::take(&mut self.live) {
            for p in self.fighters.iter().flatten().filter(|p| p.down <= 0.0 && p.rise.is_none()) {
                game.stop_tasks(p.h);
            }
        }
    }

    /// And get a new order as soon as the bout goes on.
    pub fn back_to_it(&mut self) {
        for p in self.fighters.iter_mut().flatten() {
            p.cut = true;
        }
    }

    /// Walks out through the door and is gone once outside. Nobody vanishes in front of anybody.
    pub fn send_out(&mut self, game: &mut Game, slot: usize) {
        self.drop_jobs(|j| j.what == What::Fighter(slot));
        let Some(ring) = self.ring else { return self.dismiss(game, slot) };
        let Some(mut p) = self.fighters.get_mut(slot).and_then(Option::take) else { return };
        if !game.exists(p.h) {
            return;
        }
        if p.down > 0.0 || p.rise.is_some() || game.senseless(p.h) || game.finished(p.h) {
            begin_rise(game, &mut p, TOUGH);
        } else {
            game.stop_tasks(p.h);
        }
        let inside = game.position(p.h).is_some_and(|at| ring.inside(at, 0.2));
        p.path = [ring.at(ring.door, ring.inner - 1.1), ring.at(ring.door, POST + 1.1), ring.at(ring.door, POST + 11.0)];
        (p.leg, p.rest, p.still) = (if inside { 0 } else { 2 }, 0.0, 0.0);
        self.leaving.push((p, 0.0));
        self.swing_gate(true);
    }

    fn see_out(&mut self, game: &mut Game, dt: f32) {
        let Some(ring) = self.ring else { return };
        let mut leaving = std::mem::take(&mut self.leaving);
        leaving.retain_mut(|(p, t)| {
            *t += dt;
            if p.rise.is_some() {
                self.notes.extend(tend_rise(game, p, dt, TOUGH, ring, false));
            } else {
                walk_on(game, p, dt, ring);
            }
            let stuck = p.leg == 2 && p.still > 2.5;
            let gone = p.leg >= 3 || *t > 25.0 || stuck || !game.exists(p.h);
            if gone {
                game.delete_ped(p.h);
                self.removed += 1;
            }
            !gone
        });
        self.leaving = leaving;
    }

    fn corner(&self, ring: Ring, slot: usize) -> V3 {
        ring.at(self.corners[slot], ring.inner - 1.0)
    }

    pub fn dismiss(&mut self, game: &mut Game, slot: usize) {
        self.drop_jobs(|j| j.what == What::Fighter(slot));
        if let Some(p) = self.fighters.get_mut(slot).and_then(Option::take) {
            game.delete_ped(p.h);
            self.removed += 1;
        }
    }

    fn drop_jobs(&mut self, gone: impl Fn(&Job) -> bool) {
        let (out, stay): (Vec<Job>, Vec<Job>) = self.jobs.drain(..).partition(|j| gone(j));
        self.jobs = stay.into();
        self.late.extend(out.into_iter().filter(|j| j.asked).map(|j| Job { t: 0.0, ..j }));
    }

    /// Removes people and panels that appear after nobody wants them any more. Runs without a cage as well.
    pub fn sweep(&mut self, game: &mut Game, dt: f32) {
        let mut late = std::mem::take(&mut self.late);
        late.retain_mut(|j| {
            j.t += dt;
            let panel = j.thing();
            if let Some(t) = j.ticket.filter(|_| j.got.is_none()) {
                return match game.ordered(t) {
                    Made::Wait => true,
                    Made::Lost => false,
                    Made::Here(h) => {
                        game.delete_object(h);
                        self.removed += 1;
                        false
                    }
                };
            }
            let found = if j.got.is_some() {
                j.got
            } else if panel { game.closest_object(j.at, 0.8, j.model) } else { game.closest_ped(j.at, 1.2) };
            let ours = self.fence.iter().chain(&self.crowd).chain(&self.host).chain(&self.referee).chain(self.fighters.iter().flatten().map(|p| &p.h)).chain(self.leaving.iter().map(|p| &p.0.h));
            let found = found.filter(|h| !j.before.contains(h) && ours.into_iter().all(|o| o != h) && game.model(*h) == j.model);
            if let Some(h) = found {
                if panel { game.delete_object(h) } else { game.delete_ped(h) }
                self.removed += 1;
            }
            found.is_none() && j.t < if panel { 900.0 } else { 20.0 }
        });
        self.late = late;
    }

    /// Works on what still has to appear. Returns the slot of a fighter who could not be brought in.
    pub fn work(&mut self, game: &mut Game, dt: f32) -> Option<usize> {
        // Several at a time, but only one new order per frame, and never two of a kind close together: they could be mixed up.
        let (mut failed, mut held, mut ordered) = (None, Vec::<Job>::new(), false);
        // One that does not come must never keep the others waiting.
        for _ in 0..self.jobs.len().min(60) {
            let Some(next) = self.jobs.front() else { break };
            let waits = !next.asked && (ordered || held.iter().chain(&self.jobs).any(|j| j.asked && j.ticket.is_none() && flat(j.at, next.at) < 1.4));
            let (n, asked) = (self.jobs.len(), next.asked);
            if !waits {
                failed = self.work_on_first(game, dt).or(failed);
            }
            if self.jobs.len() == n && let Some(job) = self.jobs.pop_front() {
                ordered |= job.asked && !asked;
                held.push(job);
            }
        }
        for job in held.into_iter().rev() {
            self.jobs.push_front(job);
        }
        failed
    }

    fn work_on_first(&mut self, game: &mut Game, dt: f32) -> Option<usize> {
        let Some(job) = self.jobs.front_mut() else { return None };
        job.t += dt;
        let give_up = if !job.asked {
            if game.model_loaded(job.model) {
                job.before.clear();
                let made = if job.thing() {
                    match game.order_object(job.model, job.at) {
                        Order::Ticket(t) => {
                            job.ticket = Some(t);
                            true
                        }
                        Order::Blind => true,
                        // Not to be had directly: the old way, and searched for.
                        Order::Later if job.t < 5.0 => false,
                        _ => game.create_object(job.model, job.at),
                    }
                } else {
                    job.before.extend(game.closest_ped(job.at, 1.2));
                    game.create_ped(job.model, job.at, job.heading)
                };
                if made {
                    job.asked = true;
                    job.t = 0.0;
                }
            } else if (job.t / 1.5) as i32 != ((job.t - dt) / 1.5) as i32 {
                game.request_model(job.model);
            }
            let (late, board, model) = (!job.asked && job.t > WAIT_MODEL, matches!(job.what, What::Panel(_) | What::Gate(_)), job.model);
            if late && board && let Some(ring) = self.ring {
                // A cage without a fence is no cage: the next kind of board, and round again until one comes.
                self.notes.push(format!("board {model:016X} did not load, loaded {}: the next kind", game.model_loaded(model)));
                self.drop_jobs(|j| matches!(j.what, What::Panel(_) | What::Gate(_)));
                let at = BOARDS.iter().position(|b| *b == model).unwrap_or(0);
                self.put_fence(game, ring, BOARDS[(at + 1) % BOARDS.len()]);
                return None;
            }
            late
        } else {
            let made = match (job.got, job.ticket) {
                (Some(h), _) => Some(Made::Here(h)),
                (None, t) => t.map(|t| game.ordered(t)),
            };
            if let Some(Made::Here(h)) = made {
                job.got = Some(h);
            }
            if made == Some(Made::Lost) {
                (job.ticket, job.asked, job.t) = (None, false, 0.0);
                job.tries += 1;
                self.lost_orders += 1;
                return if job.tries > 3 { self.give_up() } else { None };
            }
            let found = match job.what {
                _ if made.is_some() => if let Some(Made::Here(h)) = made { Some(h) } else { None },
                What::Panel(_) | What::Prop | What::Gate(_) => game.closest_object(job.at, 0.8, job.model).filter(|h| !self.fence.contains(h)),
                _ => game
                    .closest_ped(job.at, 1.2)
                    .filter(|h| !job.before.contains(h) && !self.crowd.contains(h) && !self.fighters.iter().flatten().chain(self.leaving.iter().map(|p| &p.0)).any(|p| p.h == *h)),
            };
            let found = found.filter(|h| game.model(*h) == job.model && self.player.is_none_or(|p| p.h != *h));
            if let Some(h) = found {
                let job = job.clone();
                self.jobs.pop_front();
                self.arrive(game, h, &job);
                return None;
            }
            // A thing that cannot be found from far away is found when the player comes closer.
            if job.thing() {
                job.ticket.is_none() && job.t > 90.0
            } else if job.t > WAIT_BODY && job.tries == 0 {
                job.tries = 1;
                job.asked = false;
                job.t = 0.0;
                false
            } else {
                job.t > WAIT_BODY
            }
        };
        if give_up { self.give_up() } else { None }
    }

    /// The first in the queue will not come.
    fn give_up(&mut self) -> Option<usize> {
        let mut failed = None;
        if let Some(job) = self.jobs.pop_front() {
            self.lost_jobs += 1;
            if job.asked {
                self.late.push(Job { t: 0.0, ..job.clone() });
            }
            self.notes.push(format!("{:?} {:016X} did not appear", job.what, job.model));
            match job.what {
                What::Fighter(slot) => failed = Some(slot),
                // One missing means the others will be missing as well: do not make the player wait.
                What::Watcher => self.drop_jobs(|j| j.what == What::Watcher && j.model == job.model),
                // One gap is no reason to take the rest away.
                What::Panel(_) | What::Prop | What::Gate(_) | What::Host | What::Referee => {}
            }
        }
        failed
    }

    fn arrive(&mut self, game: &mut Game, h: Handle, job: &Job) {
        game.keep(h);
        // Whoever is ordered through VISE arrives hidden.
        game.show(h);
        match job.what {
            What::Panel(_) | What::Prop | What::Gate(_) => {
                game.place(h, job.at, job.heading);
                game.freeze(h, true);
                game.solid(h);
                if job.model == LAMP {
                    game.light(h);
                }
                if job.model == SPEAKER {
                    self.speakers.push(h);
                    self.asked.1 = 0;
                    self.radio_next = 0.0;
                }
                if let What::Gate(k) = job.what && let (Some(g), Some(ring)) = (self.gate.as_mut(), self.ring) {
                    g.h[k] = Some(h);
                    // It may have been swung in the meantime.
                    let (at, turn) = g.seat(ring, k);
                    game.place(h, at, turn);
                }
                self.fence.push(h);
                if matches!(job.what, What::Panel(_) | What::Gate(_)) {
                    self.boards += 1;
                    if !self.jobs.iter().any(|j| matches!(j.what, What::Panel(_) | What::Gate(_))) {
                        self.notes.push(format!("cage up: {} boards, {} ordered again", self.boards, self.lost_orders));
                    }
                }
            }
            What::Host => {
                game.calm(h);
                game.neutral(h, self.player.map(|p| p.h));
                game.place(h, job.at, job.heading);
                game.scenario(h, "stand_armscrossed");
                self.host = Some(h);
                self.post = (job.at, job.heading, 0.0);
            }
            What::Referee => {
                game.calm(h);
                game.neutral(h, self.player.map(|p| p.h));
                game.place(h, job.at, job.heading);
                self.referee = Some(h);
            }
            What::Watcher => {
                game.calm(h);
                game.place(h, job.at, job.heading);
                game.scenario(h, ACTS[self.crowd.len() % ACTS.len()]);
                self.crowd.push(h);
            }
            What::Fighter(slot) => {
                game.make_fighter(h);
                game.set_max_health(h, TOUGH);
                game.set_health(h, TOUGH);
                game.place(h, job.at, job.heading);
                let health = game.health(h);
                (self.looked, self.show_again) = (false, 0.5);
                let mut p = Person::new(h, health);
                if let Some(ring) = self.ring {
                    p.path = self.way_in(ring, slot);
                    p.leg = 0;
                }
                self.fighters[slot] = Some(p);
                self.notes.push(format!("fighter {slot} {:016X} is here, health {health}", job.model));
            }
        }
    }

    /// Where Crane is right now.
    pub fn crane(&self, game: &mut Game) -> Option<V3> {
        self.host.and_then(|h| game.position(h))
    }

    /// Fighters stand in their corners, the player stands where they walked to. `player`: the player fights in corner 0.
    pub fn line_up(&mut self, game: &mut Game, player: bool) {
        let Some(ring) = self.ring else { return };
        // The door shuts now: whoever has not made it out is gone.
        for (p, _) in std::mem::take(&mut self.leaving) {
            game.delete_ped(p.h);
            self.removed += 1;
        }
        for slot in 0..2 {
            let at = standing(self.corner(ring, slot));
            let facing = heading(at, ring.centre);
            if let Some(p) = self.fighters[slot].as_mut() {
                if game.position(p.h).is_none_or(|now| !ring.inside(now, 0.0)) {
                    game.stop_now(p.h);
                    game.place(p.h, at, facing);
                }
                p.rest = 0.0;
                p.leg = p.path.len();
            } else if slot == 0 && player && let Some(me) = self.player {
                game.bare_hands(me.h);
                let health = game.health(me.h);
                self.you = Some(Person::new(me.h, health));
            }
        }
    }

    fn heal(&mut self, game: &mut Game) {
        if let Some(me) = self.player
            && !game.dead(me.h)
            && game.health(me.h) < me.health
        {
            game.set_health(me.h, me.health);
        }
    }

    fn who(&mut self, side: Side) -> Option<&mut Person> {
        if side == Side::A && self.you.is_some() { self.you.as_mut() } else { self.fighters[side.i()].as_mut() }
    }

    /// Looks at both, and keeps the game's own health out of the way.
    pub fn look(&mut self, game: &mut Game, dt: f32) -> Look {
        let mut look = Look::default();
        let Some(ring) = self.ring else { return look };
        let mut at = [None; 2];
        let mine = self.you.map(|p| p.h);
        let start = self.player.map_or(100, |p| p.health);
        let (live, armed) = (self.live, self.armed);
        let (mut ways, mut again, mut stuck) = (self.ways, [false; 2], [false; 2]);
        let bodies = [Side::A, Side::B].map(|s| self.who(s).map(|p| p.h));
        self.keep_check -= dt;
        if self.keep_check <= 0.0 {
            self.keep_check = 1.0;
            for h in bodies.into_iter().flatten().filter(|h| Some(*h) != mine) {
                game.no_knockout(h);
            }
        }
        let (mut refused, mut down_again) = (0, None);
        for side in [Side::A, Side::B] {
            let seen = &mut look.f[side.i()];
            let Some(p) = self.who(side) else {
                seen.gone = true;
                continue;
            };
            p.mute -= dt;
            p.rest -= dt;
            if !game.exists(p.h) {
                seen.gone = true;
                continue;
            }
            let Some(pos) = game.position(p.h) else {
                seen.gone = true;
                continue;
            };
            at[side.i()] = Some(pos);
            let health = game.health(p.h);
            if p.mute <= 0.0 && health < p.health {
                seen.lost = p.health - health;
            }
            p.health = health;
            let me = mine == Some(p.h);
            let full = if me { start } else { TOUGH };
            let dead = if me { game.dead(p.h) } else { game.finished(p.h) };
            p.dead = if dead { p.dead + dt } else { 0.0 };
            // The game may kill somebody whose bar is not empty. They are brought back, and only given up when that fails.
            seen.dead = dead && (me || p.dead > 3.0);
            p.revive -= dt;
            let limp = game.ragdoll(p.h) || game.getting_up(p.h);
            // The game calls people lying who stand again. Only a body that is down lies.
            let low = p.height.is_finite() && pos[2] - p.height < -0.3;
            let called = game.knocked_out(p.h) || game.out(p.h) || (limp || low) && game.senseless(p.h);
            // Stands at full height for a while and is still called unconscious: a mark the game forgot to take away.
            let stands = called && !limp && !low && !dead && p.height.is_finite();
            p.stands = if stands { p.stands + dt } else { 0.0 };
            let cold = called && p.stands < 2.0;
            let on_purpose = p.down > 0.0 || p.rise.is_some();
            // Only an empty bar puts anybody down. Not in every frame: that made them twitch.
            p.turn += dt;
            let falls = cold || limp && (0.1..0.8).contains(&p.turn);
            if (dead || falls && !on_purpose) && !me && p.revive <= 0.0 {
                p.revive = if dead { 0.45 } else { 0.25 };
                if on_purpose {
                    game.revive(p.h);
                    game.set_health(p.h, full);
                } else {
                    // Their own blow is off, and the next one waits until they have shaken it off.
                    p.reel(0.4);
                    p.sent = None;
                    if dead || (0.1..0.8).contains(&p.turn) {
                        game.turn_down(p.h, full);
                        (p.turn, p.cut) = (9.0, true);
                    } else {
                        refused += 1;
                        game.refuse(p.h, full);
                        (p.turn, p.revive) = (0.0, 0.1);
                    }
                }
                p.health = game.health(p.h);
                p.mute = p.mute.max(0.2);
            }
            seen.out_cold = !on_purpose && (cold || dead);
            // Filled up again at once: only the bars of the bout decide. Never revives the dead.
            let floor = if me { start * 7 / 10 } else { TOUGH * 9 / 10 };
            if !dead && health < floor {
                game.set_health(p.h, full);
                p.health = game.health(p.h);
            }
            seen.floored = on_purpose || dead || limp;
            p.down = (p.down - dt).max(0.0);
            if p.down > 0.0 && p.rise.is_none() {
                p.lying = if limp || low || cold { 0.0 } else { p.lying + dt };
                // Told to lie there and does not.
                if p.lying > 0.6 && p.drops < 4 {
                    p.lying = 0.0;
                    p.drops += 1;
                    p.knocked = p.drops % 2 == 1;
                    if p.knocked { game.knock_down(p.h, if me { 14_000 } else { 0 }) } else { game.drop_down(p.h, me) }
                    down_again = Some(p.drops);
                }
            }
            if p.stun > 0.0 {
                p.stun -= dt;
                p.reeled += dt;
                if p.stun <= 0.0 {
                    (p.reeled, p.firm) = (0.0, FIRM);
                }
            } else {
                p.firm -= dt;
            }
            // Limp on the floor without having been put there: the game's own idea. Helped up, never left lying. Who only
            // counts as unconscious but stands is woken above, and boxes on.
            p.flat = if !on_purpose && !dead && limp && !me { p.flat + dt } else { 0.0 };
            // The refusal has not helped, or somebody was only knocked over and stays there.
            if p.flat > if cold { 1.4 } else { 3.0 } && !game.getting_up(p.h) {
                p.flat = 0.0;
                begin_rise(game, p, full);
            }
            let (blow, react) = game.melee(p.h);
            p.blow = if blow { p.blow + dt } else { 0.0 };
            // Shaken off, or their fight was cut off: back into it.
            if p.cut && p.stun <= 0.0 && p.blow <= 0.0 && live && !me && !on_purpose && !limp {
                p.cut = false;
                again[side.i()] = true;
            }
            // No blow takes this long: the flag has been left behind.
            let hangs = p.blow > 2.5;
            p.ordered -= dt;
            seen.fresh = std::mem::take(&mut p.fresh) && hangs;
            seen.swing = blow && !hangs || hangs && p.ordered > 0.0 && !seen.floored;
            seen.react = react;
            seen.armed = me && armed;
            if !seen.floored {
                p.height = pos[2];
            }
            let (moved, busy) = (flat(pos, p.was) > 0.35, seen.swing || seen.floored || react || !live || p.stun > 0.0);
            if moved || busy {
                p.was = pos;
                p.still = 0.0;
            }
            p.still += dt;
            if let Some((way, t)) = p.sent {
                let done = seen.swing || t > 0.9;
                ways[way].1 += seen.swing as u32;
                p.sent = (!done).then_some((way, t + dt));
                if done && !seen.swing && !me {
                    // Nothing came of it: back to boxing by themselves.
                    again[side.i()] = true;
                }
            }
            if live && !me && !seen.floored && (p.still > 4.0 || hangs && p.blow < 2.5 + dt * 1.5) {
                stuck[side.i()] = true;
                p.still = 0.0;
            }
            seen.in_ring = ring.inside(pos, 0.35);
        }
        if let [Some(a), Some(b)] = at {
            look.dist = flat(a, b);
            for side in [Side::A, Side::B] {
                let (me, foe) = if side == Side::A { (a, b) } else { (b, a) };
                let Some(h) = self.who(side).map(|p| p.h) else { continue };
                let v = game.velocity(h);
                let d = look.dist.max(0.05);
                let dir = [(me[0] - foe[0]) / d, (me[1] - foe[1]) / d];
                let facing = game.heading(h);
                let seen = &mut look.f[side.i()];
                seen.away = v[0] * dir[0] + v[1] * dir[1];
                seen.side = v[0] * -dir[1] + v[1] * dir[0];
                seen.faces = turn(facing, heading(me, foe)) < 0.9;
            }
        }
        if let Some(n) = down_again {
            self.notes.push(format!("did not go down, told again ({n})"));
        }
        self.ways = ways;
        self.refused += refused;
        self.flee_check -= dt;
        let check = live && self.flee_check <= 0.0;
        if check {
            self.flee_check = 1.0;
        }
        for side in [Side::A, Side::B] {
            let (Some(foe), Some(h)) = (self.foe_of(game, side), self.who(side).map(|p| p.h).filter(|h| Some(*h) != mine)) else { continue };
            if look.f[side.i()].gone {
                continue;
            }
            let flees = check && game.flees(h);
            if stuck[side.i()] || flees {
                self.sent_in += 1;
                if self.sent_in <= 8 {
                    self.notes.push(format!("{side:?} {}: sent in again, {:.1} m apart", if flees { "wanted to run" } else { "stood about" }, look.dist));
                }
                game.stop_tasks(h);
                game.make_fighter(h);
                game.combat(h, foe);
            } else if again[side.i()] {
                game.go_for_it(h);
                game.combat(h, foe);
            }
        }
        look
    }

    /// Watches swings and remembers which actions they are. Returns a newly learned one and whose it is.
    pub fn learn(&mut self, game: &mut Game, look: &Look, known: &[Vec<u32>; 2]) -> Option<(bool, u32)> {
        let current = [Side::B, Side::A].into_iter().find(|s| look.f[s.i()].swing);
        let Some(side) = current else {
            self.learner = Learner::default();
            return None;
        };
        let mine = side == Side::A && self.you.is_some();
        let h = self.who(side)?.h;
        if self.learner.of != Some(h) {
            self.learner = Learner { at: 0, of: Some(h) };
            // Mostly it is one that is known already.
            if known.iter().flatten().any(|m| game.performs(h, *m)) {
                self.learner.at = usize::MAX;
            }
        }
        if self.learner.at >= STRIKES.len() / 4 {
            return None;
        }
        for chunk in STRIKES[self.learner.at * 4..].chunks_exact(4).take(120) {
            self.learner.at += 1;
            let action = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if game.performs(h, action) {
                self.learner.at = usize::MAX;
                return Some((mine, action));
            }
        }
        None
    }

    fn foe_of(&mut self, game: &mut Game, side: Side) -> Option<Handle> {
        self.who(side.other()).map(|p| p.h).filter(|h| game.exists(*h))
    }

    /// A full new order to fight, at most every four seconds.
    pub fn engage(&mut self, game: &mut Game, side: Side) {
        let Some(foe) = self.foe_of(game, side) else { return };
        let mine = self.you.map(|p| p.h);
        let Some(p) = self.who(side).filter(|p| Some(p.h) != mine && p.rest <= 0.0 && p.stun <= 0.0) else { return };
        p.rest = crate::logic::bout::TASK_GAP - 0.1;
        let h = p.h;
        p.still = 0.0;
        game.go_for_it(h);
        if game.in_melee(h) {
            game.combat(h, foe);
        } else {
            game.into_melee(h, foe, 0);
        }
    }

    /// One swing now. Two kinds of orders exist; the one that is followed more often in this game is used more.
    pub fn strike(&mut self, game: &mut Game, side: Side, moves: &[u32]) {
        let Some(foe) = self.foe_of(game, side) else { return };
        if self.who(side).is_none_or(|p| p.stun > 0.0) {
            return;
        }
        let hangs = self.who(side).is_some_and(|p| p.blow > 2.5);
        let [task, one] = self.ways;
        let share = |w: (u32, u32)| w.1 as f32 / w.0.max(1) as f32;
        let certain = !moves.is_empty()
            && (hangs || if task.0 < 4 { false } else if one.0 < 3 || self.rng.chance(0.1) { true } else { share(one) > share(task) });
        if certain {
            let start = self.rng.below(moves.len());
            for k in 0..moves.len().min(5) {
                if self.strike_only(game, side, moves[(start + k) % moves.len()]).is_some() {
                    return;
                }
            }
            self.ways[1].0 += 1;
        }
        let Some(p) = self.who(side) else { return };
        p.sent = Some((0, 0.0));
        game.into_melee(p.h, foe, 0);
        self.ways[0].0 += 1;
    }

    /// Nothing was learned and nobody swings: tries a few actions from the whole list. Returns the one the game took.
    pub fn try_unknown(&mut self, game: &mut Game, side: Side) -> Option<u32> {
        for _ in 0..12 {
            let i = self.rng.below(STRIKES.len() / 4) * 4;
            let action = u32::from_le_bytes([STRIKES[i], STRIKES[i + 1], STRIKES[i + 2], STRIKES[i + 3]]);
            if let Some(a) = self.strike_only(game, side, action) {
                return Some(a);
            }
        }
        None
    }

    fn strike_only(&mut self, game: &mut Game, side: Side, action: u32) -> Option<u32> {
        let p = self.who(side)?;
        let taken = game.strike(p.h, action);
        if taken {
            p.ordered = 0.6;
            p.fresh = true;
            p.sent = Some((1, 0.0));
            self.ways[1].0 += 1;
        }
        taken.then_some(action)
    }

    pub fn send_back(&mut self, game: &mut Game, side: Side, at_once: bool) {
        let (Some(ring), mine) = (self.ring, self.you.map(|p| p.h)) else { return };
        let to = standing(ring.at(if side == Side::A { 0.0 } else { std::f32::consts::PI }, 0.8));
        let foe = self.foe_of(game, side).and_then(|f| game.position(f)).unwrap_or(ring.centre);
        let Some(p) = self.who(side).filter(|p| Some(p.h) != mine) else { return };
        p.mute = 0.5;
        p.rest = 0.0;
        if at_once {
            game.stop_now(p.h);
            game.place(p.h, to, heading(to, foe));
        } else {
            game.walk(p.h, to, 2.0, 3000);
        }
    }

    pub fn to_corner(&mut self, game: &mut Game, side: Side) {
        let (Some(ring), mine) = (self.ring, self.you.map(|p| p.h)) else { return };
        let to = standing(self.corner(ring, side.i()));
        let Some(p) = self.who(side).filter(|p| Some(p.h) != mine) else { return };
        p.rest = 0.0;
        game.stop_tasks(p.h);
        game.walk(p.h, to, 1.2, 8000);
    }

    /// Goes down and stays there until `rise`. Nobody is hit while they lie there: the other one goes to a corner.
    pub fn floor(&mut self, game: &mut Game, side: Side) {
        let mine = self.you.map(|p| p.h);
        let Some(p) = self.who(side) else { return };
        p.down = 14.0;
        (p.rise, p.sent, p.flat) = (None, None, 0.0);
        p.mute = p.mute.max(0.4);
        if Some(p.h) == mine {
            game.guard(p.h, true);
        }
        (p.stun, p.turn, p.lying, p.drops, p.knocked, p.cut) = (0.0, 9.0, 0.0, 0, false, true);
        // Down by the bout's word, not by a knockout of the game that is still running.
        if game.knocked_out(p.h) || game.out(p.h) {
            game.wake(p.h);
        }
        game.drop_down(p.h, Some(p.h) == mine);
        self.to_corner(game, side.other());
        self.referee_next = 0.0;
        self.cheer(game, true);
    }

    /// Hit cleanly: reels for a moment. Nothing they are told would look right now, so nothing is said.
    pub fn stagger(&mut self, side: Side, seconds: f32) {
        let mine = self.you.map(|p| p.h);
        if let Some(p) = self.who(side).filter(|p| Some(p.h) != mine) {
            p.reel(seconds);
            p.sent = None;
        }
    }

    pub fn rise(&mut self, game: &mut Game, side: Side) {
        let start = self.player.map_or(100, |p| p.health);
        let mine = self.you.map(|p| p.h);
        if let Some(p) = self.who(side) {
            let full = if Some(p.h) == mine { start } else { TOUGH };
            begin_rise(game, p, full);
        }
        self.referee_next = 0.0;
    }

    /// A blow the bout decided is made visible on the player.
    pub fn feel(&mut self, game: &mut Game, on: Side, hard: bool) {
        if on == Side::A && let Some(you) = self.you.as_mut() {
            you.mute = 0.25;
            let (h, by) = (you.h, self.fighters[1].map_or(you.h, |f| f.h));
            if game.health(h) > 30 {
                game.nick(h, by, if hard { 4 } else { 2 });
            }
            game.shake(if hard { 0.45 } else { 0.2 });
        }
    }

    /// Winner and loser after the last bell.
    pub fn aftermath(&mut self, game: &mut Game, winner: Option<Side>) {
        let mine = self.you.map(|p| p.h);
        let start = self.player.map_or(100, |p| p.health);
        self.live = false;
        for side in [Side::A, Side::B] {
            let Some(p) = self.who(side) else { continue };
            let lying = p.down > 0.0;
            if winner == Some(side) || !lying {
                p.down = 0.0;
                if Some(p.h) != mine {
                    game.stop_tasks(p.h);
                    game.scenario(p.h, if winner == Some(side) { "stand_cheer" } else { "stand_armscrossed" });
                }
            }
            if Some(p.h) == mine && (lying || p.rise.is_some()) {
                begin_rise(game, p, start);
            }
        }
    }

    /// Every frame while the cage stands.
    pub fn hold(&mut self, game: &mut Game, dt: f32) {
        if self.law_off || self.fighters.iter().any(Option::is_some) {
            game.no_incidents_now();
            game.street_stays_calm();
        }
        if let Some(ring) = self.ring.filter(|_| self.lit && !self.lamps) {
            game.lamp([ring.centre[0], ring.centre[1], ring.centre[2] + 5.0]);
        }
        if self.lit && !self.live && let Some(at) = self.crane(game) {
            game.glow([at[0], at[1], at[2] + 2.3]);
        }
        self.people(game, dt);
        self.film(game, dt);
        if let (Some(ring), Some(g)) = (self.ring, self.gate.as_mut())
            && g.now != g.goal
        {
            let step = dt * 1.4;
            g.now = if g.goal > g.now { (g.now + step).min(g.goal) } else { (g.now - step).max(g.goal) };
            for (k, h) in g.h.iter().enumerate().filter_map(|(k, h)| h.map(|h| (k, h))) {
                let (at, turn) = g.seat(ring, k);
                game.place(h, at, turn);
            }
        }
        // A fighter nobody can see is the worst that can happen: looked after all the time, and told once in the log.
        self.show_again -= dt;
        if self.show_again <= 0.0 && self.fighters.iter().any(Option::is_some) {
            self.show_again = 1.0;
            for (slot, p) in self.fighters.iter().enumerate() {
                let Some(h) = p.map(|p| p.h).filter(|h| game.exists(*h)) else { continue };
                if !self.looked {
                    self.notes.push(format!("fighter {slot} can be seen: {}", game.visible(h)));
                }
                game.show(h);
            }
            self.looked = true;
        }
    }

    /// Everybody who walks, gets up, stands between or cheers.
    fn people(&mut self, game: &mut Game, dt: f32) {
        let Some(ring) = self.ring else { return };
        let start = self.player.map_or(100, |p| p.health);
        for slot in 0..2 {
            let Some(p) = self.fighters[slot].as_mut() else { continue };
            if p.rise.is_some() {
                self.notes.extend(tend_rise(game, p, dt, TOUGH, ring, false));
            } else if p.leg < p.path.len() {
                walk_on(game, p, dt, ring);
            }
        }
        if let Some(p) = self.you.as_mut()
            && p.rise.is_some()
        {
            self.notes.extend(tend_rise(game, p, dt, start, ring, true));
            if p.rise.is_none() {
                game.guard(p.h, false);
            }
        }
        self.see_out(game, dt);
        self.keep_crane(game, dt);
        self.referee_steps(game, dt, ring);
        if self.wild > 0.0 {
            self.wild -= dt;
            if self.wild <= 0.0 {
                for (i, h) in self.crowd.iter().enumerate().filter(|(i, _)| self.everybody || i % 2 == 0) {
                    game.scenario(*h, ACTS[i % ACTS.len()]);
                }
            }
        }
        self.radio_next -= dt;
        if self.radio_next <= 0.0 && !self.speakers.is_empty() {
            self.radio_next = 5.0;
            // Only one of them plays: each would pick a song of its own.
            for (k, h) in self.speakers.iter().enumerate() {
                if k == 0 { game.radio(*h, if self.live { 0.35 } else { 0.6 }) } else { game.radio_off(*h) }
            }
            self.tune(game);
        }
    }

    /// Left alone, a speaker plays house. It takes the wish a moment after it was turned on.
    fn tune(&mut self, game: &mut Game) {
        let h = self.speakers[0];
        if self.asked.0 != self.song {
            self.asked = (self.song, 0);
        }
        let (want, now) = (joaat(self.song), game.station(h));
        if now == want || self.asked.1 >= ASK {
            return;
        }
        self.asked.1 += 1;
        let said = game.tune(h, want);
        self.notes.push(format!("music: {} asked for, try {}: {said}, was on {now:08X}", self.song, self.asked.1));
        self.radio_next = 1.0;
    }

    /// Crane stands where he stands. Once his feet are on the ground nothing moves him, and whatever does all the same is
    /// put right.
    fn keep_crane(&mut self, game: &mut Game, dt: f32) {
        let Some(h) = self.host else { return };
        let (seat, turn, before) = self.post;
        self.post.2 += dt;
        if before < 2.0 && self.post.2 >= 2.0 {
            game.freeze(h, true);
        }
        if (before as u32) == (self.post.2 as u32) || before < 2.0 {
            return;
        }
        // Once a second.
        let off = game.position(h).map_or(0.0, |at| flat(at, seat));
        if off > 0.4 || game.finished(h) {
            if game.finished(h) {
                game.revive(h);
            }
            game.freeze(h, false);
            game.neutral(h, self.player.map(|p| p.h));
            game.place(h, seat, turn);
            game.scenario(h, "stand_armscrossed");
            self.notes.push(format!("Crane was {off:.1} m off his place"));
            self.post.2 = 0.0;
        }
    }

    /// Every second one cheers for a moment, or the whole place goes wild for a while. Otherwise they just watch.
    pub fn cheer(&mut self, game: &mut Game, all: bool) {
        for (i, h) in self.crowd.iter().enumerate() {
            let does = self.wild > 0.0 && (self.everybody || i % 2 == 0);
            if !does && (all || i % 2 == 0) {
                game.scenario(*h, "stand_cheer");
            }
        }
        self.everybody = all || self.everybody && self.wild > 0.0;
        self.wild = self.wild.max(if all { 8.0 } else { 4.5 });
    }

    /// The game lets a punch connect with anybody in reach, whatever they are told. The referee has a body like everybody
    /// else, so the punch is not thrown at all while he stands in front of the fist and the opponent does not.
    fn no_blow_at_referee(&mut self, game: &mut Game) {
        let Some(me) = game.player() else { return };
        let Some((h, at)) = self.referee.and_then(|r| game.position(r)).zip(game.position(me)) else { return };
        let far = flat(h, at);
        if far >= REF_REACH {
            return;
        }
        let looks = game.heading(me);
        let aside = |to: V3| turn(heading(at, to), looks);
        let foe = self.fighters.iter().flatten().filter(|p| p.h != me).filter_map(|p| game.position(p.h)).map(|f| (flat(f, at), aside(f))).min_by(|a, b| a.0.total_cmp(&b.0));
        // The opponent takes the punch when nearer and in front.
        let taken = foe.is_some_and(|(d, off)| d + 0.25 < far && off < FOE_AHEAD);
        if !taken && (far < 0.9 || aside(h) < REF_AHEAD) {
            game.no_punch();
        }
    }

    /// A place for the referee that leaves the player room, as near to `to` as can be, with a way that does not lead past
    /// the player's fists.
    fn clear_of(ring: Ring, at: V3, to: V3, me: V3) -> V3 {
        let way = |p: V3| {
            let (x, y) = (p[0] - at[0], p[1] - at[1]);
            let k = (((me[0] - at[0]) * x + (me[1] - at[1]) * y) / (x * x + y * y).max(0.01)).clamp(0.0, 1.0);
            flat([at[0] + x * k, at[1] + y * k, me[2]], me)
        };
        let short = |d: f32, room: f32| (room - d).max(0.0);
        let bad = |p: V3| short(flat(p, me), REF_ROOM + 0.3) * 6.0 + short(way(p), flat(at, me).min(REF_ROOM)) * 4.0 + flat(p, to);
        let spots = (0..24).map(|k| ring.at(k as f32 * std::f32::consts::TAU / 24.0, ring.inner - 0.6)).chain([to]);
        spots.min_by(|a, b| bad(*a).total_cmp(&bad(*b))).unwrap_or(to)
    }

    /// Beside the two while they box, between them when one is down.
    fn referee_steps(&mut self, game: &mut Game, dt: f32, ring: Ring) {
        self.no_blow_at_referee(game);
        self.referee_next -= dt;
        let Some(h) = self.referee else { return };
        let Some(at) = game.position(h) else { return };
        let me = game.player().and_then(|p| game.position(p)).filter(|p| ring.inside(*p, 0.6));
        let crowded = me.is_some_and(|p| flat(p, at) < REF_ROOM);
        if crowded {
            self.referee_next = self.referee_next.min(0.3);
        }
        if self.referee_next > 0.0 {
            return;
        }
        self.referee_next = 0.9;
        let people = [Side::A, Side::B].map(|s| self.who(s).map(|p| (p.h, p.down > 0.0 || p.rise.is_some())));
        let two = if let [Some(a), Some(b)] = people { game.position(a.0).zip(game.position(b.0)).map(|(x, y)| (x, y, a.1, b.1)) } else { None };
        let (to, look, pace) = match two.filter(|t| ring.inside(t.0, 1.0) && ring.inside(t.1, 1.0)) {
            Some((a, b, a_down, b_down)) if a_down != b_down => {
                self.referee_next = 0.45;
                let (down, up) = if a_down { (a, b) } else { (b, a) };
                let far = flat(down, up).max(0.1);
                let r = (far * 0.6).min(1.0) / far;
                ([down[0] + (up[0] - down[0]) * r, down[1] + (up[1] - down[1]) * r, ring.centre[2]], up, 2.0)
            }
            Some((a, b, ..)) => {
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, ring.centre[2]];
                let far = flat(a, b).max(0.1);
                let (x, y) = ((b[0] - a[0]) / far, (b[1] - a[1]) / far);
                let spots = [1.0f32, -1.0].map(|s| hold_in(ring, [mid[0] - y * 2.8 * s, mid[1] + x * 2.8 * s, mid[2]], 0.6));
                (if flat(at, spots[0]) < flat(at, spots[1]) { spots[0] } else { spots[1] }, mid, 1.0)
            }
            None => (ring.at(ring.door + std::f32::consts::FRAC_PI_2, ring.inner - 0.7), ring.centre, 1.0),
        };
        // Out of the player's way, like a real one.
        let (to, pace) = match me {
            Some(p) if crowded || flat(p, to) < REF_ROOM => {
                self.referee_next = 0.35;
                (Self::clear_of(ring, at, to, p), if crowded { 2.0 } else { pace })
            }
            _ => (to, pace),
        };
        if !ring.inside(at, 0.4) {
            game.place(h, standing(to), heading(to, look));
        } else if flat(at, to) > if pace > 1.5 { 0.4 } else { 1.1 } {
            game.walk(h, standing(to), pace, 2500);
        } else {
            game.face(h, standing(look), 1200);
        }
    }

    /// Keeps weapons out of the cage. True while the player holds one, which then counts for nothing.
    pub fn bare_hands(&mut self, game: &mut Game, dt: f32) -> bool {
        game.no_weapon_buttons();
        self.armed_for = if self.armed { self.armed_for + dt } else { 0.0 };
        if self.armed && self.armed_for < 3.0 {
            // The same button shoots. Not for good, should the game ever take fists for a weapon.
            game.no_punch();
        }
        self.arm_check -= dt;
        if self.arm_check <= 0.0 && let Some(h) = game.player() {
            self.arm_check = 0.1;
            self.armed = game.armed(h);
            if self.armed {
                game.bare_hands(h);
            }
        }
        self.armed
    }

    /// A blow that is felt: everything hangs for a tenth of a second.
    pub fn jolt(&mut self, game: &mut Game) {
        if self.slow.is_none() {
            game.pace(0.15);
            self.slow = Some((0.0, 0.11, Instant::now()));
        }
    }

    /// Slow, with the camera around whoever lies there.
    pub fn last_look(&mut self, game: &mut Game, side: Side) {
        let Some((ring, of)) = self.ring.zip(self.who(side).map(|p| p.h)) else { return };
        let Some(at) = game.position(of) else { return };
        self.end_shot(game);
        let angle = crate::logic::ring::angle(at[1] - ring.centre[1], at[0] - ring.centre[0]) + 2.4;
        let (from, look) = seen_from(ring, at, angle);
        if let Some(cam) = game.camera(from, look, 48.0) {
            self.shot = Some(Shot { cam, of, angle, t: 0.0 });
            game.pace(0.35);
            self.slow = Some((0.0, 2.4, Instant::now()));
        }
    }

    fn film(&mut self, game: &mut Game, dt: f32) {
        if let Some((t, most, since)) = self.slow.as_mut() {
            *t += dt;
            // The frame time may run slow as well, the clock on the wall never does.
            if *t >= *most || since.elapsed().as_secs_f32() >= *most {
                self.normal_pace(game);
                self.end_shot(game);
            }
        }
        if let (Some(ring), Some(s)) = (self.ring, self.shot.as_mut()) {
            s.t += dt;
            if let Some(at) = game.position(s.of) {
                let (from, look) = seen_from(ring, at, s.angle + s.t * 0.35);
                game.aim_camera(s.cam, from, look);
            }
        }
    }

    fn normal_pace(&mut self, game: &mut Game) {
        if self.slow.take().is_some() {
            game.pace(1.0);
        }
    }

    fn end_shot(&mut self, game: &mut Game) {
        if let Some(s) = self.shot.take() {
            game.end_camera(s.cam);
        }
    }

    /// Gives everything back. Safe to call at any time and as often as wanted.
    pub fn strike_down(&mut self, game: &mut Game) {
        self.drop_jobs(|_| true);
        self.let_go(game);
        for slot in 0..2 {
            self.dismiss(game, slot);
        }
        for (p, _) in std::mem::take(&mut self.leaving) {
            game.delete_ped(p.h);
            self.removed += 1;
        }
        self.speakers.clear();
        (self.wild, self.lit, self.armed) = (0.0, false, false);
        for h in self.host.take().into_iter().chain(self.referee.take()).chain(self.crowd.drain(..)) {
            game.delete_ped(h);
            self.removed += 1;
        }
        for h in self.fence.drain(..) {
            game.delete_object(h);
            self.removed += 1;
        }
        for model in self.models.drain(..) {
            game.release_model(model);
        }
        self.law_back(game);
        self.waited = 0.0;
        (self.boards, self.lost_orders, self.gone_for) = (0, 0, 0);
        self.gate = None;
        self.player = None;
        self.ring = None;
        self.learner = Learner::default();
    }

    /// Everything in one line for the log.
    pub fn count(&self) -> String {
        format!(
            "fighters {}, crowd {}, fence {}, waiting {}",
            self.fighters.iter().flatten().count(), self.crowd.len(), self.fence.len(), self.jobs.len()
        )
    }
}
