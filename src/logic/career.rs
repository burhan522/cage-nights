//! What stays: record, rung, rivals, open bets. Written to a temporary file first, with the last good one kept.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

pub const TIERS: [&str; 5] = ["Nobody", "Regular", "Problem", "Contender", "Number one contender"];
/// Wins in main events needed to leave each rung.
const NEEDED: [u32; 4] = [1, 2, 2, 3];
pub const STAKES: [i64; 6] = [0, 100, 250, 500, 1000, 2500];
pub const MAX_PAYOUT: i64 = 60_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rival {
    pub beat_player: u32,
    pub lost_to_player: u32,
    /// Bouts this one refused to fight.
    pub refused: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Career {
    pub version: u32,
    pub nights: u32,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    pub knockouts: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub tier: u32,
    pub rung_wins: u32,
    pub champion: bool,
    pub defences: u32,
    /// Most rounds of three cleared.
    pub survival_best: u32,
    pub hardcore_best: u32,
    pub earned: i64,
    pub rivals: BTreeMap<String, Rival>,
    /// Money taken for a bet that has no result yet. Goes back when the game was closed in the middle.
    pub open_bet: i64,
    /// Money won that the wallet has not taken yet.
    pub owed: i64,
    /// Swings the game accepted from fighters, and from the player.
    pub moves: Vec<u32>,
    pub player_moves: Vec<u32>,
    /// Who was in the cage lately, oldest first, and what they looked like.
    pub seen: Vec<String>,
    pub seen_looks: Vec<u64>,
    /// Looks that would not fight, once for every time.
    pub lazy: Vec<u64>,
}

impl Default for Career {
    fn default() -> Self {
        Self {
            version: 1, nights: 0, wins: 0, losses: 0, draws: 0, knockouts: 0, streak: 0, best_streak: 0, tier: 0, rung_wins: 0, champion: false,
            defences: 0, survival_best: 0, hardcore_best: 0, earned: 0, rivals: BTreeMap::new(), open_bet: 0, owed: 0, moves: Vec::new(), player_moves: Vec::new(), seen: Vec::new(), seen_looks: Vec::new(), lazy: Vec::new(),
        }
    }
}

impl Career {
    /// Puts impossible values right, so a damaged or edited file cannot break a night.
    fn mended(mut self) -> Self {
        self.version = 1;
        self.tier = self.tier.min(4);
        self.rung_wins = self.rung_wins.min(9);
        self.open_bet = self.open_bet.clamp(0, 2500);
        self.owed = self.owed.clamp(0, MAX_PAYOUT);
        self.earned = self.earned.clamp(-1_000_000_000, 1_000_000_000);
        self.best_streak = self.best_streak.max(self.streak);
        self.seen.truncate(64);
        self.seen_looks.truncate(24);
        self.lazy.truncate(64);
        for list in [&mut self.moves, &mut self.player_moves] {
            list.retain(|m| *m != 0);
            list.dedup();
            list.truncate(24);
        }
        self
    }

    pub fn rival(&self, id: &str) -> Rival {
        self.rivals.get(id).cloned().unwrap_or_default()
    }

    /// Two refused bouts: this look is left out until nobody else is there.
    pub fn willing(&self, look: u64) -> bool {
        self.lazy.iter().filter(|l| **l == look).count() < 2
    }

    /// Fighters are dealt like cards: nobody comes twice before most of the others had their turn.
    pub fn dealt(&mut self, id: &str, look: u64, all: usize) {
        self.seen.retain(|s| s != id);
        self.seen.push(id.to_owned());
        if self.seen.len() + 4 > all {
            self.seen.drain(..self.seen.len() + 4 - all);
        }
        self.seen_looks.retain(|l| *l != look);
        self.seen_looks.push(look);
        if self.seen_looks.len() > 24 {
            self.seen_looks.remove(0);
        }
    }

    pub fn main_event(&mut self, id: &str, won: Option<bool>, by_knockout: bool) -> Progress {
        let rival = self.rivals.entry(id.to_owned()).or_default();
        match won {
            None => {
                self.draws += 1;
                Progress::Same
            }
            Some(false) => {
                rival.beat_player += 1;
                self.losses += 1;
                self.streak = 0;
                if self.champion {
                    self.champion = false;
                    self.tier = 4;
                    self.rung_wins = 0;
                    return Progress::LostBelt;
                }
                Progress::Same
            }
            Some(true) => {
                rival.lost_to_player += 1;
                self.wins += 1;
                self.knockouts += by_knockout as u32;
                self.streak += 1;
                self.best_streak = self.best_streak.max(self.streak);
                if self.champion {
                    self.defences += 1;
                    return Progress::Defended;
                }
                if self.tier == 4 {
                    self.champion = true;
                    return Progress::Belt;
                }
                self.rung_wins += 1;
                if self.rung_wins >= NEEDED[self.tier as usize] {
                    self.rung_wins = 0;
                    self.tier += 1;
                    return Progress::Rung;
                }
                Progress::Same
            }
        }
    }

    pub fn purse(&self) -> i64 {
        [300, 600, 1100, 1900, 5000][self.tier.min(4) as usize] + self.streak.min(10) as i64 * 50
    }

    /// Paid for each dollar on yourself: less for a favourite.
    pub fn odds(&self, id: &str) -> f32 {
        let r = self.rival(id);
        (1.6 + 0.15 * self.tier as f32 + 0.2 * r.beat_player.min(3) as f32 - 0.15 * r.lost_to_player.min(3) as f32).clamp(1.3, 3.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Same,
    Rung,
    Belt,
    Defended,
    LostBelt,
}

/// Survival: six rounds of three opponents. Hardcore has no last round. Same terms as in the first Cage Nights.
pub const SURVIVAL_ROUNDS: u32 = 6;
pub const PER_ROUND: u32 = 3;

pub fn fee(hard: bool) -> i64 {
    if hard { 250 } else { 100 }
}

/// Pot after so many cleared rounds.
pub fn pot(cleared: u32, hard: bool) -> i64 {
    const EASY: [i64; 7] = [0, 150, 400, 800, 1400, 2300, 4000];
    const HARD: [i64; 9] = [0, 300, 700, 1300, 2200, 3500, 5500, 8500, 12500];
    let n = cleared as usize;
    match hard {
        false => EASY[n.min(6)],
        true if n <= 8 => HARD[n],
        true => (12_500 + 5_000 * (n as i64 - 8)).min(MAX_PAYOUT),
    }
}

/// Bar length and share of the usual power for the k-th opponent (from 0) of a round (from 1).
pub fn survivor(round: u32, k: u32, hard: bool) -> (f32, f32) {
    let (r, k) = (round.max(1) as f32 - 1.0, k as f32);
    if hard { ((75.0 * 1.22f32.powf(r) * (1.0 + 0.08 * k)).min(6000.0), (1.0 + 0.09 * r).min(3.0)) } else { (58.0 + 9.0 * r + 5.0 * k, 1.0 + 0.04 * r) }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Loaded {
    Fresh,
    Good,
    /// The file was damaged and the copy before it was used.
    FromCopy,
    /// Both were damaged. The broken one was kept aside.
    Lost,
}

fn read(path: &Path) -> Result<Option<Career>, String> {
    match fs::read(path) {
        Ok(raw) if raw.len() > 1 << 20 => Err("too large".into()),
        // Only an object is a save: serde would also take a list.
        Ok(raw) => serde_json::from_slice::<serde_json::Value>(&raw)
            .and_then(|v| if v.is_object() { serde_json::from_value::<Career>(v) } else { Err(serde::de::Error::custom("no object")) })
            .map(|c| Some(c.mended()))
            .map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn load(dir: &Path) -> (Career, Loaded) {
    let (main, copy) = (dir.join("career.json"), dir.join("career.bak"));
    match read(&main) {
        Ok(Some(c)) => (c, Loaded::Good),
        Ok(None) => match read(&copy) {
            Ok(Some(c)) => (c, Loaded::FromCopy),
            _ => (Career::default(), Loaded::Fresh),
        },
        Err(_) => {
            let _ = fs::rename(&main, dir.join("career.broken"));
            match read(&copy) {
                Ok(Some(c)) => (c, Loaded::FromCopy),
                _ => (Career::default(), Loaded::Lost),
            }
        }
    }
}

pub fn save(dir: &Path, career: &Career) -> Result<(), String> {
    let run = || -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        let (main, copy, temp) = (dir.join("career.json"), dir.join("career.bak"), dir.join("career.tmp"));
        let mut f = fs::File::create(&temp)?;
        f.write_all(serde_json::to_string_pretty(career)?.as_bytes())?;
        f.sync_all()?;
        if main.exists() {
            let _ = fs::copy(&main, &copy);
        }
        fs::rename(&temp, &main)
    };
    run().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cage2-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn saves_and_loads() {
        let d = dir("ok");
        assert_eq!(load(&d), (Career::default(), Loaded::Fresh));
        let mut c = Career { open_bet: 500, moves: vec![7, 8], ..Career::default() };
        c.main_event("denny", Some(true), true);
        save(&d, &c).unwrap();
        assert_eq!(load(&d), (c, Loaded::Good));
    }

    #[test]
    fn broken_files_fall_back() {
        let d = dir("broken");
        let c = Career { wins: 4, ..Career::default() };
        save(&d, &c).unwrap();
        save(&d, &Career { wins: 5, ..c.clone() }).unwrap();
        for junk in [&b"{\"wins\":"[..], b"", b"[]", b"\xff\xfe\0\0", b"{\"wins\":-3}", b"{\"rivals\":7}"] {
            fs::write(d.join("career.json"), junk).unwrap();
            let (got, how) = load(&d);
            assert_eq!((got.wins, how), (4, Loaded::FromCopy), "{junk:?}");
            assert!(d.join("career.broken").exists());
        }
        fs::write(d.join("career.json"), b"nope").unwrap();
        fs::write(d.join("career.bak"), b"nope").unwrap();
        assert_eq!(load(&d), (Career::default(), Loaded::Lost));
    }

    #[test]
    fn silly_values_are_mended() {
        let d = dir("silly");
        fs::write(d.join("career.json"), br#"{"tier":99,"open_bet":-5,"owed":99999999,"moves":[0,1,1],"unknown":true}"#).unwrap();
        let (c, how) = load(&d);
        assert_eq!(how, Loaded::Good);
        assert_eq!((c.tier, c.open_bet, c.owed, c.moves), (4, 0, MAX_PAYOUT, vec![1]));
    }

    #[test]
    fn unwritable_place_is_an_error_not_a_crash() {
        assert!(save(Path::new("/proc/none"), &Career::default()).is_err());
    }

    #[test]
    fn the_ladder_leads_to_the_belt_and_back() {
        let mut c = Career::default();
        let mut rungs = 0;
        let mut fights = 0;
        while !c.champion {
            fights += 1;
            rungs += (c.main_event("moth", Some(true), false) == Progress::Rung) as u32;
            assert!(fights < 30);
        }
        assert_eq!((rungs, fights), (4, 9));
        assert_eq!(c.main_event("nadia", Some(true), true), Progress::Defended);
        assert_eq!(c.main_event("nadia", Some(false), false), Progress::LostBelt);
        assert_eq!((c.champion, c.tier, c.streak), (false, 4, 0));
        assert_eq!(c.main_event("nadia", None, false), Progress::Same);
        assert_eq!((c.wins, c.losses, c.draws), (10, 1, 1));
        assert!(c.odds("nadia") >= 1.3 && pot(20, true) <= MAX_PAYOUT * 2);
        assert!(pot(3, false) > pot(2, false) && pot(3, true) > pot(3, false));
    }
}
