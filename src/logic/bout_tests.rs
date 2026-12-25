use super::*;
use crate::logic::roster::{by_id, fighters, trained};

const DT: f32 = 1.0 / 30.0;

/// A stand-in for the game: fighters swing when told, the player punches, moves and mashes with some skill.
#[derive(Clone, Copy)]
struct World {
    /// Player blows per second in reach, and share of time spent moving away or sideways.
    punches: f32,
    moving: f32,
    mash: f32,
    /// Share of orders that lead to a visible swing.
    obeys: f32,
    /// Swings per second without an order.
    own: f32,
    /// The game itself takes health from whoever is hit.
    real_hits: f32,
}

const CASUAL: World = World { punches: 0.75, moving: 0.35, mash: 5.0, obeys: 0.9, own: 0.1, real_hits: 0.0 };

struct Ran {
    end: End,
    events: Vec<(f32, Event)>,
    age: f32,
}

fn run(mut b: Bout, w: World, seed: u64, mut meddle: impl FnMut(f32, &mut Look)) -> Ran {
    let mut rng = Rng::new(seed);
    let mut events = Vec::new();
    let mut swing = [0.0f32; 2];
    let mut drops: Vec<(f32, usize, i32)> = Vec::new();
    let (mut dist, mut t) = (3.0f32, 0.0f32);
    let mut moving = 0.0f32;
    let mut floor = [0.0f32; 2];
    while b.over().is_none() {
        t += DT;
        assert!(t < 600.0, "the bout never ends: {:?}", b.phase);
        dist += (if moving > 0.0 { 2.2 } else { 1.2 } - dist) * 0.08;
        moving -= DT;
        if moving < -0.5 && rng.chance(w.moving * DT * 2.0) {
            moving = 0.6;
        }
        let mut look = Look { dist, ..Look::default() };
        let human = b.c[0].style.is_none();
        for i in 0..2 {
            swing[i] -= DT;
            floor[i] -= DT;
            look.f[i] = Seen { swing: swing[i] > 0.0, faces: true, in_ring: true, floored: floor[i] > 0.0, ..Seen::default() };
            if (i == 1 || !human) && swing[i] < -0.4 && dist < 1.8 && rng.chance(w.own * DT) {
                swing[i] = 0.7;
            }
        }
        if moving > 0.0 {
            look.f[0].away = 1.8;
        }
        let fighting = b.phase == Phase::Fight;
        if human && fighting && swing[0] < -0.2 && dist < 1.9 && rng.chance(w.punches * DT * 1.4) {
            swing[0] = 0.5;
            let hard = [9, 22, 40][rng.below(3)];
            // One blow comes off in several steps.
            for k in 0..3 {
                drops.push((t + 0.2 + 0.08 * k as f32, 1, hard / 3 + 1));
            }
        }
        drops.retain(|(at, who, n)| {
            if *at <= t {
                look.f[*who].lost += n;
            }
            *at > t
        });
        if rng.chance(w.mash * DT) {
            look.mash = 1;
        }
        meddle(t, &mut look);
        for e in b.tick(DT, &look) {
            match e {
                Event::Strike(s, _) if rng.chance(w.obeys) => {
                    swing[s.i()] = 0.75;
                    if rng.chance(w.real_hits) {
                        drops.push((t + 0.2, s.other().i(), 8));
                        drops.push((t + 0.28, s.other().i(), 8));
                    }
                }
                Event::Down(s, _) => floor[s.i()] = 3.0,
                _ => {}
            }
            events.push((t, e));
        }
    }
    Ran { end: b.over().unwrap(), age: b.age, events }
}

fn against(who: usize, tier: u32, seed: u64) -> Bout {
    Bout::new(Ok(PLAYER_HP), trained(who, tier, 0), Rules::default(), seed)
}

fn count(r: &Ran, f: impl Fn(&Event) -> bool) -> usize {
    r.events.iter().filter(|(_, e)| f(e)).count()
}

fn wins(who: usize, tier: u32, w: World) -> (f32, f32, f32) {
    let (mut won, mut age, mut hits) = (0, 0.0, 0);
    for seed in 0..200 {
        let r = run(against(who, tier, seed), w, seed + 999, |_, _| {});
        won += matches!(r.end, End::Win(Side::A, _)) as u32;
        age += r.age;
        hits += count(&r, |e| matches!(e, Event::Hit { on: Side::A, .. }));
    }
    (won as f32 / 200.0, age / 200.0, hits as f32 / 200.0)
}

#[test]
fn balance() {
    for (id, tier) in [("tito", 0), ("declan", 1), ("jess", 1), ("mack", 2), ("noor", 3), ("vera", 4), ("ruslan", 4)] {
        let who = by_id(id).unwrap();
        let (casual, age, hits) = wins(who, tier, CASUAL);
        let (lazy, ..) = wins(who, tier, World { punches: 0.35, moving: 0.0, mash: 3.0, ..CASUAL });
        let (sharp, ..) = wins(who, tier, World { punches: 1.15, moving: 0.8, mash: 7.0, ..CASUAL });
        println!("{:16} rung {tier}: casual {casual:.2} lazy {lazy:.2} sharp {sharp:.2}, {age:.0} s, {hits:.0} hits taken", fighters()[who].name);
        assert!(hits > 6.0, "opponents have to land");
        assert!((25.0..230.0).contains(&age));
        assert!(sharp > 0.6 && lazy < 0.6 && sharp > lazy);
    }
    let (first, ..) = wins(by_id("tito").unwrap(), 0, CASUAL);
    let (last, ..) = wins(by_id("ruslan").unwrap(), 4, CASUAL);
    assert!(first > 0.6 && (0.1..0.65).contains(&last) && first > last, "{first} {last}");
}

#[test]
fn standing_still_gets_you_hit() {
    let still = World { punches: 0.0, moving: 0.0, mash: 0.0, ..CASUAL };
    for seed in 0..60 {
        let r = run(against(seed as usize % 22, 0, seed), still, seed, |_, _| {});
        assert!(matches!(r.end, End::Win(Side::B, How::CountedOut)), "{:?}", r.end);
        let swings = count(&r, |e| *e == Event::Swing(Side::B));
        let hits = count(&r, |e| matches!(e, Event::Hit { on: Side::A, .. }));
        assert!(hits * 2 >= swings, "{hits} of {swings}");
    }
}

#[test]
fn no_hit_without_a_swing_and_never_two_for_one() {
    for seed in 0..80 {
        let w = World { real_hits: 0.5, ..CASUAL };
        let r = run(against(1, 4, seed), w, seed, |_, _| {});
        let mut open = 0i32;
        for (_, e) in &r.events {
            match e {
                Event::Swing(Side::B) => open = 1,
                Event::Hit { on: Side::A, .. } => {
                    open -= 1;
                    assert!(open >= 0, "a hit out of nowhere");
                }
                _ => {}
            }
        }
    }
}

#[test]
fn godmode_changes_nothing_and_real_damage_is_not_counted_twice() {
    let sum = |real: f32| -> f32 {
        (0..100)
            .map(|seed| {
                let r = run(against(4, 2, seed), World { real_hits: real, ..CASUAL }, seed, |_, _| {});
                count(&r, |e| matches!(e, Event::Hit { on: Side::A, .. })) as f32 / r.age
            })
            .sum::<f32>()
    };
    let (god, mortal) = (sum(0.0), sum(1.0));
    assert!(mortal < god * 1.6 && god > mortal * 0.5, "{god} {mortal}");
}

#[test]
fn several_cuts_are_one_blow() {
    let mut b = against(0, 0, 1);
    let mut hits = 0;
    for i in 0..30 {
        let mut look = Look { dist: 1.2, ..Look::default() };
        look.f[0] = Seen { swing: i < 15, faces: true, in_ring: true, ..Seen::default() };
        look.f[1] = Seen { faces: true, in_ring: true, lost: if [3, 6, 9].contains(&i) { 10 } else { 0 }, ..Seen::default() };
        for e in b.tick(DT, &look) {
            if let Event::Hit { on, weight, .. } = e {
                assert_eq!((on, weight), (Side::B, Weight::Solid));
                hits += 1;
            }
        }
    }
    assert_eq!(hits, 1);
}

#[test]
fn a_lasting_knockout_flag_counts_once() {
    let mut b = against(0, 0, 1);
    let mut hits = 0;
    for _ in 0..50 {
        let mut look = Look { dist: 1.2, ..Look::default() };
        look.f[0] = Seen { swing: true, faces: true, in_ring: true, ..Seen::default() };
        look.f[1] = Seen { in_ring: true, out_cold: true, ..Seen::default() };
        hits += b.tick(DT, &look).iter().filter(|e| matches!(e, Event::Hit { .. })).count();
    }
    assert_eq!(hits, 1);
}

#[test]
fn orders_are_rare_and_never_into_a_swing() {
    for seed in 0..60 {
        let mut look_swing = false;
        let mut b = against(seed as usize % 22, 4, seed);
        let mut rng = Rng::new(seed);
        let (mut left, mut last_task, mut t) = (0.0f32, -99.0f32, 0.0f32);
        while b.over().is_none() && t < 60.0 {
            t += DT;
            left -= DT;
            let mut look = Look { dist: 1.3, mash: 1, ..Look::default() };
            look.f[0] = Seen { faces: true, in_ring: true, ..Seen::default() };
            look.f[1] = Seen { swing: left > 0.0, faces: true, in_ring: true, ..Seen::default() };
            for e in b.tick(DT, &look) {
                match e {
                    Event::Strike(..) => {
                        assert!(!look_swing && left <= 0.0, "ordered into a running swing");
                        if rng.chance(0.6) {
                            left = 0.7;
                        }
                    }
                    Event::Engage(_) if b.phase == Phase::Fight => {
                        assert!(left <= 0.0 && t - last_task > 1.5, "{t} {last_task}");
                        last_task = t;
                    }
                    _ => {}
                }
            }
            look_swing = left > 0.0;
        }
    }
}

#[test]
fn a_hanging_swing_does_not_block_the_fight() {
    // The flag stays up for ever after the first swing: the bout still ends, by points at the latest.
    let r = run(against(0, 0, 3), CASUAL, 3, |t, l| {
        if t > 3.0 {
            l.f[1].swing = true;
        }
    });
    assert!(r.age < 260.0);
}

#[test]
fn who_never_swings_loses() {
    let r = run(against(2, 1, 5), World { obeys: 0.0, own: 0.0, punches: 0.0, ..CASUAL }, 5, |_, _| {});
    assert_eq!(r.end, End::Win(Side::A, How::Disqualified));
    assert!((40.0..60.0).contains(&r.age), "{}", r.age);
    let tasks = count(&r, |e| *e == Event::Engage(Side::B));
    assert!((3..14).contains(&tasks), "{tasks} new tasks");
}

#[test]
fn every_way_out_ends_cleanly() {
    let quiet = World { punches: 0.0, own: 0.0, obeys: 0.0, moving: 0.0, mash: 0.0, real_hits: 0.0 };
    // Fighter disappears.
    let r = run(against(0, 0, 1), CASUAL, 1, |t, l| l.f[1].gone = t > 5.0);
    assert_eq!(r.end, End::NoContest("a fighter is gone"));
    // Player disappears.
    let r = run(against(0, 0, 1), CASUAL, 1, |t, l| l.f[0].gone = t > 5.0);
    assert_eq!(r.end, End::NoContest("the player is gone"));
    // Somebody dies for real.
    let r = run(against(0, 0, 1), CASUAL, 1, |t, l| l.f[1].dead = t > 5.0);
    assert_eq!(r.end, End::Win(Side::A, How::Knockout));
    let r = run(against(0, 0, 1), CASUAL, 1, |t, l| l.f[0].dead = t > 5.0);
    assert_eq!(r.end, End::NoContest("the player died"));
    // Fighter leaves the ring: asked back, put back three times, then over.
    let r = run(against(0, 0, 1), quiet, 1, |t, l| l.f[1].in_ring = t < 5.0);
    assert_eq!(r.end, End::Win(Side::A, How::LeftTheRing));
    assert_eq!(count(&r, |e| *e == Event::Return(Side::B, false)), 1);
    assert_eq!(count(&r, |e| *e == Event::Return(Side::B, true)), 3);
    // Player leaves: counted, then lost.
    let r = run(against(0, 0, 1), quiet, 1, |t, l| l.f[0].in_ring = t < 5.0);
    assert_eq!(r.end, End::Win(Side::B, How::LeftTheRing));
    assert!(count(&r, |e| matches!(e, Event::ComeBack(_))) >= 7);
    // A short step out is fine.
    let r = run(against(0, 0, 1), quiet, 1, |t, l| l.f[0].in_ring = !(5.0..9.0).contains(&t));
    assert_ne!(r.end, End::Win(Side::B, How::LeftTheRing));
    // Stopped from outside, once.
    let mut b = against(0, 0, 1);
    assert_eq!(b.stop("test"), [Event::Over(End::NoContest("test"))]);
    assert!(b.stop("again").is_empty() && b.tick(DT, &Look::default()).is_empty());
}

#[test]
fn knockouts_points_draws_and_counts() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..300 {
        for w in [
            CASUAL,
            World { punches: 0.45, moving: 1.0, obeys: 0.4, ..CASUAL },
            World { punches: 0.1, moving: 1.0, obeys: 0.4, ..CASUAL },
            World { punches: 1.5, mash: 0.5, ..CASUAL },
            World { punches: 0.2, mash: 0.5, ..CASUAL },
        ] {
            let r = run(against(seed as usize % 22, seed as u32 % 5, seed), w, seed, |_, _| {});
            seen.insert(match r.end {
                End::Win(s, h) => format!("{s:?} {h:?}"),
                End::Draw => "draw".into(),
                End::NoContest(why) => panic!("{why}"),
            });
            assert_eq!(count(&r, |e| matches!(e, Event::Over(_))), 1);
            assert!(matches!(r.events.last(), Some((_, Event::Over(_)))));
        }
    }
    for want in ["A Knockout", "A ThreeDowns", "A Points", "B CountedOut", "B ThreeDowns", "B Points"] {
        assert!(seen.contains(want), "{want} never happened: {seen:?}");
    }
    let r = run(against(0, 0, 1), World { punches: 0.0, own: 0.0, obeys: 0.0, moving: 0.0, mash: 0.0, real_hits: 0.0 }, 1, |t, l| {
        // Both only pretend: swings are seen but nobody is near.
        l.dist = 3.5;
        l.f[1].swing = t % 5.0 < 0.5;
    });
    assert_eq!(r.end, End::Draw);
}

#[test]
fn kicking_somebody_on_the_floor_costs_the_fight() {
    let mut fouls = Vec::new();
    let mut b = against(0, 0, 1);
    b.c[1].hp = 1.0;
    let mut t = 0.0;
    while b.over().is_none() {
        t += DT;
        assert!(t < 30.0);
        let mut look = Look { dist: 1.2, ..Look::default() };
        look.f[0] = Seen { swing: true, faces: true, in_ring: true, ..Seen::default() };
        look.f[1] = Seen { in_ring: true, floored: matches!(b.phase, Phase::Count { .. }), lost: 9, ..Seen::default() };
        for e in b.tick(DT, &look) {
            if let Event::Foul(s, n) = e {
                fouls.push((s, n));
            }
        }
    }
    assert_eq!(fouls, [(Side::A, 1), (Side::A, 2), (Side::A, 3)]);
    assert_eq!(b.over(), Some(End::Win(Side::B, How::Disqualified)));
}

#[test]
fn two_steered_fighters_finish_the_opener() {
    let mut first = 0;
    for seed in 0..200 {
        let a = trained(seed as usize % 22, 1, 0);
        let b = trained((seed as usize + 1 + seed as usize % 21) % 22, 1, 0);
        let bout = Bout::new(Err(a), b, Rules { rounds: 2, round_len: 45.0, ..Rules::default() }, seed);
        let r = run(bout, World { own: 0.2, ..CASUAL }, seed, |_, _| {});
        assert!(!matches!(r.end, End::NoContest(_)), "{:?}", r.end);
        assert!(r.age < 160.0);
        first += matches!(r.end, End::Win(Side::A, _)) as u32;
    }
    assert!((50..150).contains(&first), "corner A wins {first} of 200");
}

#[test]
fn odd_frame_times_do_no_harm() {
    let mut b = against(0, 0, 1);
    for dt in [0.0, -1.0, f32::NAN, f32::INFINITY, 900.0, 1e-7] {
        b.tick(dt, &Look::default());
        assert!(b.clock.is_finite() && b.clock > 55.0);
    }
}

/// The next exchange waits until both stand, however long the game takes for it.
#[test]
fn nobody_boxes_with_somebody_who_is_still_getting_up() {
    let mut b = against(0, 0, 1);
    b.phase = Phase::Reset(1.6);
    let mut look = Look { dist: 1.2, ..Look::default() };
    look.f[0] = Seen { faces: true, in_ring: true, ..Seen::default() };
    look.f[1] = Seen { faces: true, in_ring: true, floored: true, ..Seen::default() };
    for _ in 0..(5.0 / DT) as u32 {
        assert!(!b.tick(DT, &look).iter().any(|e| matches!(e, Event::Engage(_) | Event::Strike(..))) || b.age < 0.1);
        assert!(matches!(b.phase, Phase::Reset(_)));
    }
    look.f[1].floored = false;
    let events = b.tick(DT, &look);
    assert!(events.contains(&Event::Engage(Side::B)) && b.phase == Phase::Fight);
}

#[test]
fn what_a_weapon_does_is_not_counted() {
    let mut b = against(0, 0, 1);
    for i in 0..60 {
        let mut look = Look { dist: 1.2, ..Look::default() };
        look.f[0] = Seen { faces: true, in_ring: true, armed: true, ..Seen::default() };
        look.f[1] = Seen { faces: true, in_ring: true, lost: if i == 20 { 300 } else { 0 }, ..Seen::default() };
        assert!(!b.tick(DT, &look).iter().any(|e| matches!(e, Event::Hit { on: Side::B, .. })));
    }
}

/// Whoever is being hit does not hit back in the same breath.
#[test]
fn a_clean_blow_stops_the_answer() {
    let (mut hits, mut answers) = (0, 0);
    for seed in 0..60 {
        let who = seed as usize % fighters().len();
        let b = Bout::new(Ok(PLAYER_HP), trained(who, 1 + seed as u32 % 4, 0), Rules::default(), seed);
        let ran = run(b, World { punches: 1.6, own: 0.8, ..CASUAL }, seed, |_, _| {});
        let mut clean = -9.0;
        for (t, e) in &ran.events {
            match e {
                Event::Stagger(Side::B, _) => {
                    hits += 1;
                    clean = *t;
                }
                Event::Guard(Side::B) => clean = -9.0,
                Event::Hit { on: Side::A, .. } => {
                    answers += 1;
                    assert!(t - clean > 0.4, "seed {seed}: hit back {:.2} s after being hit", t - clean);
                }
                _ => {}
            }
        }
    }
    println!("{hits} clean blows, {answers} blows back");
    assert!(hits > 200 && answers > 100);
}
