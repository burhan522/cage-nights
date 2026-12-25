//! The languages of everything shown. The code holds the English text, `lang/<code>.json` the others; what a file leaves
//! out shows in English. The voices stay English, their subtitles do not.
use crate::logic::talk::Line;
use serde::Deserialize;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;

/// As the settings show them, in the order of the numbers `set` takes.
pub const NAMES: [&str; 5] = ["English", "Deutsch", "Français", "Español", "Português (Brasil)"];

const FILES: [&str; 4] = [
    include_str!("../lang/de.json"),
    include_str!("../lang/fr.json"),
    include_str!("../lang/es.json"),
    include_str!("../lang/pt_BR.json"),
];

#[derive(Deserialize)]
struct Book {
    /// English to the language.
    texts: HashMap<String, String>,
    /// A recording's name to its subtitle.
    lines: HashMap<String, String>,
}

fn book(lang: usize) -> Option<&'static Book> {
    static BOOKS: OnceLock<Vec<Book>> = OnceLock::new();
    // Checked by the tests; the files are part of the library.
    BOOKS.get_or_init(|| FILES.iter().map(|f| serde_json::from_str(f).expect("lang")).collect()).get(lang.checked_sub(1)?)
}

#[cfg(not(test))]
mod now {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NOW: AtomicUsize = AtomicUsize::new(0);
    pub fn set(lang: usize) {
        NOW.store(lang, Ordering::Relaxed);
    }
    pub fn get() -> usize {
        NOW.load(Ordering::Relaxed)
    }
}

/// The tests run side by side: each has its own.
#[cfg(test)]
mod now {
    use std::cell::Cell;
    thread_local!(static NOW: Cell<usize> = const { Cell::new(0) });
    pub fn set(lang: usize) {
        NOW.set(lang);
    }
    pub fn get() -> usize {
        NOW.get()
    }
}

pub use now::set;

/// `text` in the chosen language.
pub fn t(text: &str) -> &str {
    book(now::get()).and_then(|b| b.texts.get(text)).map_or(text, String::as_str)
}

/// The subtitle of a line.
pub fn subtitle(line: &Line) -> &str {
    book(now::get()).and_then(|b| b.lines.get(&line.id)).map_or(&line.text, String::as_str)
}

/// Puts the values in place of `{1}`, `{2}` ..., in whatever order the language wants them.
pub fn fill(text: &str, values: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        let end = rest[at..].find('}').map_or(rest.len(), |e| at + e + 1);
        let value = rest[at + 1..end].trim_end_matches('}').parse::<usize>().ok().and_then(|n| values.get(n.checked_sub(1)?));
        match value {
            Some(v) => out.push_str(&v.to_string()),
            None => out.push_str(&rest[at..end]),
        }
        rest = &rest[end..];
    }
    out + rest
}

/// `tr!("Round {1} of {2}", a, b)` in the chosen language.
#[macro_export]
macro_rules! tr {
    ($text:literal $(, $value:expr)+ $(,)?) => {
        $crate::lang::fill($crate::lang::t($text), &[$(&$value as &dyn std::fmt::Display),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::career::TIERS;
    use crate::logic::roster::{announcer_lines, fighters};
    use crate::places::PLACES;
    use std::collections::{BTreeMap, BTreeSet};

    /// Every English text the code asks for: what stands in `t("...")` and `tr!("...")`, and the tables.
    fn wanted() -> BTreeSet<String> {
        let mut all: BTreeSet<String> = TIERS.iter().map(|s| s.to_string()).collect();
        all.extend(PLACES.iter().map(|p| p.line.to_owned()));
        all.extend(fighters().iter().map(|f| f.tag.clone()));
        all.insert(crate::show::MORE.into());
        // Handed to `call_off`, which looks them up itself.
        for off in ["Nobody showed up.", "The bout is off.", "You did not step in.", "The cage was not cleared."] {
            assert!(include_str!("show.rs").contains(&format!("\"{off}\"")), "{off}");
            all.insert(off.into());
        }
        for source in [include_str!("show.rs"), include_str!("hud.rs"), include_str!("lib.rs")] {
            let source = source.split("#[cfg(test)]\nmod tests").next().unwrap();
            for start in ["t(\"", "own(\"", "tr!(\""] {
                for (at, _) in source.match_indices(start) {
                    let before = source[..at].chars().next_back().unwrap_or(' ');
                    if before.is_alphanumeric() || before == '_' || before == '.' {
                        continue;
                    }
                    let rest = &source[at + start.len()..];
                    all.insert(rest[..rest.find('"').unwrap()].to_owned());
                }
            }
        }
        all
    }

    fn lines() -> BTreeMap<String, String> {
        let cast = fighters().iter().map(|f| (f.id.as_str(), &f.lines)).chain([("announcer", announcer_lines())]);
        cast.flat_map(|(who, l)| l.iter().flat_map(move |(cue, all)| all.iter().enumerate().map(move |(i, s)| (format!("{who}_{cue}_{}", i + 1), s.clone())))).collect()
    }

    fn holes(s: &str) -> BTreeSet<&str> {
        s.split('{').skip(1).map(|p| p.split('}').next().unwrap()).collect()
    }

    #[test]
    fn every_language_has_every_text() {
        if let Some(to) = std::env::var_os("CAGE_TEXTS") {
            let texts: BTreeMap<_, _> = wanted().into_iter().map(|s| (s.clone(), s)).collect();
            std::fs::write(to, serde_json::to_string_pretty(&serde_json::json!({"texts": texts, "lines": lines()})).unwrap()).unwrap();
        }
        let (texts, said) = (wanted(), lines());
        assert!(texts.len() > 120 && said.len() > 350, "{} {}", texts.len(), said.len());
        for (i, name) in NAMES.iter().enumerate().skip(1) {
            let b = book(i).unwrap();
            let have: BTreeSet<_> = b.texts.keys().cloned().collect();
            assert_eq!(texts.difference(&have).collect::<Vec<_>>(), Vec::<&String>::new(), "{name}: missing");
            assert_eq!(have.difference(&texts).collect::<Vec<_>>(), Vec::<&String>::new(), "{name}: nobody asks for");
            assert!(b.lines.keys().eq(said.keys().collect::<BTreeSet<_>>()) || b.lines.len() == said.len() && said.keys().all(|k| b.lines.contains_key(k)), "{name}: subtitles");
            for (en, own) in b.texts.iter().chain(&b.lines) {
                assert!(!own.trim().is_empty() && !own.chars().any(|c| c.is_control() || c == '~'), "{name}: {en}");
                // What the overlay's typeface can draw for certain.
                assert!(own.chars().all(|c| (' '..='~').contains(&c) || ('\u{a1}'..='\u{ff}').contains(&c) || "œŒŸ’".contains(c)), "{name}: {own}");
            }
            for (en, own) in &b.texts {
                assert_eq!(holes(en), holes(own), "{name}: {en}");
                assert_eq!((en.starts_with(' '), en.ends_with(' ')), (own.starts_with(' '), own.ends_with(' ')), "{name}: {en}");
                assert_eq!(en.matches('$').count(), own.matches('$').count(), "{name}: {en}");
            }
        }
    }

    #[test]
    fn values_go_where_the_language_wants_them() {
        assert_eq!(fill("{2} of {1} {x} {9} {", &[&"a", &7]), "7 of a {x} {9} {");
        set(1);
        assert_eq!(t("no such text"), "no such text");
        set(99);
        assert_eq!(t("Back"), "Back");
        set(0);
        assert_eq!(tr!("Round {1} of {2}", 2, 3), "Round 2 of 3");
    }
}
