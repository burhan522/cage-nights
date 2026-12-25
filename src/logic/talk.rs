//! One mouth for everybody: picks who says what, never two at once, nothing twice in a row.
use super::rng::Rng;
use super::roster::{announcer, announcer_lines, fighters};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Entrance,
    Swing,
    Hurt,
    HurtLow,
    Tired,
    Up,
    Win,
    Lose,
    RivalWon,
    RivalLost,
}

pub const CUES: [Cue; 10] = [
    Cue::Entrance, Cue::Swing, Cue::Hurt, Cue::HurtLow, Cue::Tired, Cue::Up, Cue::Win, Cue::Lose, Cue::RivalWon, Cue::RivalLost,
];

impl Cue {
    pub fn key(self) -> &'static str {
        match self {
            Cue::Entrance => "entrance",
            Cue::Swing => "swing",
            Cue::Hurt => "hurt",
            Cue::HurtLow => "hurt_low",
            Cue::Tired => "tired",
            Cue::Up => "up",
            Cue::Win => "win",
            Cue::Lose => "lose",
            Cue::RivalWon => "rival_won",
            Cue::RivalLost => "rival_lost",
        }
    }

    /// Higher ones cut lower ones off. Seconds of silence wanted before.
    fn rank(self) -> (u8, f32) {
        match self {
            Cue::Swing => (1, 4.5),
            Cue::Hurt | Cue::HurtLow => (2, 3.5),
            Cue::Tired => (2, 3.0),
            Cue::Up => (3, 0.0),
            Cue::Entrance | Cue::Win | Cue::Lose | Cue::RivalWon | Cue::RivalLost => (4, 0.0),
        }
    }
}

/// What the announcer has lines for.
pub const ANNOUNCER_CUES: &[&str] = &[
    "welcome", "opener", "main", "title", "gauntlet", "fight", "round", "last_round", "round_over", "big_hit", "hurt_m", "hurt_f", "talking", "down",
    "up", "warning", "point_off", "disqualified", "come_back", "over", "paid", "lose", "draw", "no_contest", "belt", "cash_out", "next_up",
];

/// Rank, and the silence wanted before.
fn announcer_rank(cue: &str) -> (u8, f32) {
    match cue {
        "big_hit" | "hurt_m" | "hurt_f" | "talking" => (2, 5.0),
        "up" => (3, 1.0),
        _ => (5, 0.0),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// File name without ending, `denny_taunt_3`.
    pub id: String,
    /// Shown name.
    pub who: String,
    /// `None` for the announcer, else the fighter.
    pub fighter: Option<usize>,
    pub text: String,
}

impl Line {
    /// Lines in brackets are looks and gestures: shown, never spoken.
    pub fn spoken(&self) -> bool {
        !self.text.starts_with('(')
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    /// Stop whatever is being said and start this.
    Start(Line),
    Stop,
}

struct Now {
    left: f32,
    rank: u8,
}

pub struct Talk {
    /// Nobody is fighting: what waits for its turn may take its time.
    pub unhurried: bool,
    pub fighters_on: bool,
    now: Option<Now>,
    quiet: f32,
    recent: VecDeque<String>,
    /// Waiting lines, and for how long already.
    queue: VecDeque<(Line, u8, f32)>,
    rng: Rng,
}

/// Longest wait of a line for its turn.
const STALE: f32 = 3.5;

/// How long a line takes when there is no recording to measure.
pub fn guess(text: &str) -> f32 {
    (0.4 + 0.32 * text.split_whitespace().count() as f32).clamp(0.8, 5.0)
}

impl Talk {
    pub fn new(seed: u64) -> Self {
        Self { fighters_on: true, unhurried: false, now: None, quiet: 99.0, recent: VecDeque::new(), queue: VecDeque::new(), rng: Rng::new(seed) }
    }

    pub fn busy(&self) -> bool {
        self.now.is_some() || !self.queue.is_empty()
    }

    fn pick(&mut self, speaker: &str, cue: &str, all: &[String]) -> Option<(String, String)> {
        let id = |i: usize| format!("{speaker}_{cue}_{}", i + 1);
        let mut free: Vec<usize> = (0..all.len()).filter(|i| !self.recent.contains(&id(*i))).collect();
        if free.is_empty() {
            // Everything was used: the longest unheard one, never the last one again if there is a choice.
            let oldest = self.recent.iter().find_map(|r| (0..all.len()).find(|i| id(*i) == *r))?;
            let key = id(oldest);
            self.recent.retain(|r| *r != key);
            free.push(oldest);
        }
        let i = free[self.rng.below(free.len())];
        self.recent.push_back(id(i));
        if self.recent.len() > 300 {
            self.recent.pop_front();
        }
        Some((id(i), all[i].clone()))
    }

    fn start(&mut self, line: Line, rank: u8) -> Say {
        self.now = Some(Now { left: guess(&line.text), rank });
        self.quiet = 0.0;
        Say::Start(line)
    }

    /// The recording's real length, once known.
    pub fn lasts(&mut self, seconds: f32) {
        if let Some(n) = self.now.as_mut() {
            n.left = seconds.clamp(0.1, 6.0);
        }
    }

    pub fn fighter(&mut self, who: usize, cue: Cue) -> Option<Say> {
        if !self.fighters_on {
            return None;
        }
        let (rank, silence) = cue.rank();
        // Entrances and last words wait for their turn, everything else is dropped.
        if rank < 4 && self.now.as_ref().is_some_and(|n| n.rank >= rank) || self.now.is_none() && self.quiet < silence || !self.queue.is_empty() && rank < 4 {
            return None;
        }
        let f = fighters().get(who)?;
        // Not everybody has special words for being in trouble.
        let cue = if cue == Cue::HurtLow && !f.lines.contains_key(cue.key()) { Cue::Hurt } else { cue };
        let (id, text) = self.pick(&f.id, cue.key(), f.lines.get(cue.key())?)?;
        let line = Line { id, who: f.name.clone(), fighter: Some(who), text };
        if rank == 4 && self.busy() {
            self.queue.push_back((line, rank, 0.0));
            return None;
        }
        Some(self.start(line, rank))
    }

    /// Important announcements wait for each other; chatter is dropped when somebody talks.
    pub fn announce(&mut self, cue: &str) -> Option<Say> {
        let (rank, silence) = announcer_rank(cue);
        let blocked = self.now.as_ref().is_some_and(|n| n.rank >= rank);
        if rank < 5 && (blocked || !self.queue.is_empty() || self.now.is_none() && self.quiet < silence) {
            return None;
        }
        let (id, text) = self.pick("announcer", cue, announcer_lines().get(cue)?)?;
        let line = Line { id, who: announcer().into(), fighter: None, text };
        if blocked {
            self.queue.push_back((line, rank, 0.0));
            while self.queue.len() > 3 {
                self.queue.pop_front();
            }
            return None;
        }
        Some(self.start(line, rank))
    }

    /// A hard blow shuts a fighter up in the middle of the sentence.
    pub fn cut(&mut self) -> Option<Say> {
        if self.now.as_ref().is_some_and(|n| n.rank <= 3) {
            self.now = None;
            self.quiet = 1.2;
            return Some(Say::Stop);
        }
        None
    }

    pub fn clear(&mut self) -> Say {
        self.now = None;
        self.queue.clear();
        self.quiet = 99.0;
        Say::Stop
    }

    pub fn tick(&mut self, dt: f32) -> Option<Say> {
        // What comes too late no longer fits what happens.
        self.queue.retain_mut(|q| {
            q.2 += dt;
            q.2 < if self.unhurried { 12.0 } else { STALE }
        });
        match self.now.as_mut() {
            Some(n) => {
                n.left -= dt;
                if n.left > 0.0 {
                    return None;
                }
                self.now = None;
                self.quiet = 0.0;
                if self.queue.is_empty() { Some(Say::Stop) } else { None }
            }
            None => {
                self.quiet += dt;
                if self.quiet < 0.25 {
                    return None;
                }
                let (line, rank, _) = self.queue.pop_front()?;
                Some(self.start(line, rank))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: Option<Say>) -> String {
        match s {
            Some(Say::Start(l)) => l.id,
            other => panic!("no line: {other:?}"),
        }
    }

    #[test]
    fn nothing_repeats_while_there_is_something_else() {
        let mut t = Talk::new(4);
        let mut seen = Vec::new();
        for _ in 0..5 {
            seen.push(text(t.fighter(0, Cue::Swing)));
            for _ in 0..200 {
                t.tick(0.05);
            }
        }
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 5, "{seen:?}");
        let again = text(t.fighter(0, Cue::Swing));
        assert_eq!(again, seen[0], "after all were used the oldest comes back first");
    }

    #[test]
    fn only_one_talks() {
        let mut t = Talk::new(9);
        let mut rng = Rng::new(1);
        let mut talking = 0.0f32;
        for _ in 0..20_000 {
            let cue = CUES[rng.below(CUES.len())];
            let said = match rng.below(40) {
                0 => t.fighter(rng.below(22), cue),
                1 => t.announce(ANNOUNCER_CUES[rng.below(ANNOUNCER_CUES.len())]),
                2 => t.cut(),
                _ => t.tick(0.05),
            };
            match said {
                Some(Say::Start(l)) => {
                    assert!(!l.text.is_empty());
                    talking = guess(&l.text);
                }
                Some(Say::Stop) => talking = 0.0,
                None => talking -= 0.05,
            }
            assert!(talking > -5.0 || !t.busy(), "stuck");
            assert!(t.queue.len() <= 8);
        }
    }

    #[test]
    fn hits_cut_taunts_but_not_the_announcer() {
        let mut t = Talk::new(2);
        assert!(t.fighter(1, Cue::Swing).is_some());
        assert_eq!(t.cut(), Some(Say::Stop));
        assert!(t.announce("over").is_some());
        assert_eq!(t.cut(), None);
        assert!(t.fighter(1, Cue::Swing).is_none());
    }

    #[test]
    fn important_lines_wait_their_turn() {
        let mut t = Talk::new(2);
        t.announce("welcome").unwrap();
        assert!(t.announce("opener").is_none());
        let mut next = None;
        for _ in 0..400 {
            if let Some(Say::Start(l)) = t.tick(0.05) {
                next = Some(l.id);
                break;
            }
        }
        assert!(next.unwrap().starts_with("announcer_opener"));
    }

    #[test]
    fn switched_off_fighters_stay_silent() {
        let mut t = Talk::new(2);
        t.fighters_on = false;
        assert!(t.fighter(0, Cue::Win).is_none());
        assert!(t.announce("fight").is_some());
    }
}
