//! Draws the picture handed over by the evening. Turquoise is the player, yellow the opponent.
use crate::lang::t;
use crate::show::{Buttons, Hud};
use crate::tr;
use pengvin_mod::overlay::Overlay;
use std::borrow::Cow;

const YOU: [f32; 4] = [0.22, 0.86, 0.80, 1.0];
const FOE: [f32; 4] = [1.0, 0.80, 0.20, 1.0];
const WHITE: [f32; 4] = [0.96, 0.95, 0.92, 1.0];
const BLACK: [f32; 4] = [0.05, 0.05, 0.06, 1.0];
const GREY: [f32; 4] = [0.72, 0.72, 0.70, 1.0];
/// Crane, and whatever he offers.
const CRANE: [f32; 4] = [1.0, 0.55, 0.15, 1.0];
const RED: [f32; 4] = [0.95, 0.30, 0.25, 1.0];
const PANEL: [f32; 4] = [0.03, 0.03, 0.04, 0.86];
const WON: [f32; 4] = [0.45, 0.88, 0.40, 1.0];
const LOST: [f32; 4] = [0.98, 0.42, 0.36, 1.0];
const DARK: [f32; 4] = [0.03, 0.03, 0.04, 0.72];

fn fade(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * a]
}

/// What a button does here, not which one it is.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    /// Speak to Crane, get up.
    Use,
    /// Fight yourself.
    Own,
    Take,
    Back,
    Choose,
}

/// PengVIn's typeface has no accents: the plain letter, and what has to be drawn on it.
fn letter(c: char) -> (&'static str, Option<Mark>) {
    use Mark::*;
    let at = |list: &str| list.chars().position(|x| x == c);
    let table: [(&str, &[&'static str], Mark); 7] = [
        ("äëïöüÿÄËÏÖÜŸ", &["a", "e", "i", "o", "u", "y", "A", "E", "I", "O", "U", "Y"], Dots),
        ("áéíóúýÁÉÍÓÚÝ", &["a", "e", "i", "o", "u", "y", "A", "E", "I", "O", "U", "Y"], Acute),
        ("àèìòùÀÈÌÒÙ", &["a", "e", "i", "o", "u", "A", "E", "I", "O", "U"], Grave),
        ("âêîôûÂÊÎÔÛ", &["a", "e", "i", "o", "u", "A", "E", "I", "O", "U"], Roof),
        ("ãõñÃÕÑ", &["a", "o", "n", "A", "O", "N"], Tilde),
        ("çÇ", &["c", "C"], Cedilla),
        ("åÅ", &["a", "A"], Ring),
    ];
    for (list, plain, mark) in table {
        if let Some(i) = at(list) {
            return (plain[i], Some(mark));
        }
    }
    let plain = match c {
        'ß' => "ss",
        'œ' => "oe",
        'Œ' => "OE",
        'æ' => "ae",
        'Æ' => "AE",
        'ø' => "o",
        'Ø' => "O",
        '¿' => return ("?", Some(TurnedOver)),
        '¡' => return ("!", Some(TurnedOver)),
        '’' => "'",
        '«' | '»' => "\"",
        'º' => "o",
        'ª' => "a",
        _ => "?",
    };
    (plain, None)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mark {
    Dots,
    Acute,
    Grave,
    Roof,
    Tilde,
    Cedilla,
    Ring,
    /// The opening marks of Spanish are left out.
    TurnedOver,
}

/// What the typeface has besides ASCII.
fn drawn(c: char) -> bool {
    c.is_ascii() || "°µ·×–".contains(c)
}

/// The text in the typeface's letters, and the marks with the bytes they stand at.
fn plain(text: &str) -> (Cow<'_, str>, Vec<(usize, usize, Mark, bool)>) {
    if text.chars().all(drawn) {
        return (text.into(), Vec::new());
    }
    let (mut out, mut marks) = (String::with_capacity(text.len()), Vec::new());
    for c in text.chars() {
        if drawn(c) {
            out.push(c);
            continue;
        }
        match letter(c) {
            (_, Some(Mark::TurnedOver)) => {}
            (l, mark) => {
                let from = out.len();
                out.push_str(l);
                marks.extend(mark.map(|m| (from, out.len(), m, c.is_uppercase())));
            }
        }
    }
    (out.into(), marks)
}

/// For PengVIn's own settings page and messages, which draw the text themselves: without accents, German spelt out.
pub fn bare(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            _ => out.push_str(&plain(c.encode_utf8(&mut [0; 4])).0),
        }
    }
    out
}

fn measure(s: &Overlay, text: &str, scale: f32) -> (f32, f32) {
    s.measure(&plain(text).0, scale)
}

/// `Overlay::text` with accents.
fn write(s: &Overlay, x: f32, y: f32, text: &str, scale: f32, color: [f32; 4], align: i32) {
    let (text, marks) = plain(text);
    s.text(x, y, &text, scale, color, align);
    if marks.is_empty() {
        return;
    }
    let (wide, h) = s.measure(&text, scale);
    let left = x - wide * [0.0, 0.5, 1.0][align.clamp(0, 2) as usize];
    // Read from the typeface: capitals start 4 % of the height below the top, small letters 22 %, the line is at 78 %.
    let pen = (h * 0.075).max(1.0);
    for (from, to, mark, capital) in marks {
        // A letter ends where the next one starts: the width up to it.
        let at = |i: usize| if i == 0 { 0.0 } else { s.measure(&text[..i], scale).0 };
        let (a, b) = (left + at(from), left + at(to));
        let (cx, half) = ((a + b) / 2.0, h * 0.11);
        let i = &text[from..to] == "i";
        let cy = y + h * if capital { -0.06 } else if i { 0.0 } else { 0.115 };
        let line = |x1: f32, y1: f32, x2: f32, y2: f32| s.line(x1, y1, x2, y2, color, pen);
        match mark {
            Mark::Dots => {
                s.circle(cx - half * 0.95, cy, pen * 0.7, color, 0.0);
                s.circle(cx + half * 0.95, cy, pen * 0.7, color, 0.0);
            }
            Mark::Acute => line(cx - half * 0.45, cy + half * 0.5, cx + half * 0.65, cy - half * 0.6),
            Mark::Grave => line(cx + half * 0.45, cy + half * 0.5, cx - half * 0.65, cy - half * 0.6),
            Mark::Roof => {
                line(cx - half, cy + half * 0.5, cx, cy - half * 0.5);
                line(cx, cy - half * 0.5, cx + half, cy + half * 0.5);
            }
            Mark::Tilde => {
                line(cx - half * 1.1, cy + half * 0.3, cx - half * 0.4, cy - half * 0.25);
                line(cx - half * 0.4, cy - half * 0.25, cx + half * 0.4, cy + half * 0.25);
                line(cx + half * 0.4, cy + half * 0.25, cx + half * 1.1, cy - half * 0.3);
            }
            Mark::Cedilla => {
                let foot = y + h * 0.80;
                line(cx, foot, cx + half * 0.45, foot + half * 0.7);
                line(cx + half * 0.45, foot + half * 0.7, cx - half * 0.35, foot + half * 1.1);
            }
            Mark::Ring => s.circle(cx, cy, half * 0.6, color, pen * 0.7),
            Mark::TurnedOver => {}
        }
    }
}

struct Pen<'a> {
    s: &'a Overlay,
    /// One percent of the height.
    u: f32,
    /// Text scale for one percent of the height.
    t: f32,
}

impl Pen<'_> {
    fn text(&self, x: f32, y: f32, text: &str, size: f32, color: [f32; 4], align: i32) {
        let d = (self.u * 0.12).max(1.0);
        write(self.s, x + d, y + d, text, self.t * size, [0.0, 0.0, 0.0, color[3] * 0.8], align);
        write(self.s, x, y, text, self.t * size, color, align);
    }

    /// Text that gets smaller until it fits.
    fn fit(&self, x: f32, y: f32, text: &str, size: f32, wide: f32, color: [f32; 4], align: i32) {
        let (w, _) = measure(self.s, text, self.t * size);
        let size = if w > wide && w > 0.0 { size * wide / w } else { size };
        self.text(x, y, text, size, color, align);
    }

    /// One button, `h` high, with its left edge at `x`. Gives back how wide it is.
    fn button(&self, does: Does, pad: Buttons, x: f32, y: f32, h: f32) -> f32 {
        let s = self.s;
        let (cx, cy) = (x + h / 2.0, y + h / 2.0);
        if pad == Buttons::Keys {
            let name = match does {
                Does::Use | Does::Take => "E",
                Does::Own => "Q",
                Does::Back => "Back",
                Does::Choose => "",
            };
            let size = h / self.u * 0.62;
            let w = (measure(s, name, self.t * size).0 + h * 0.6).max(h);
            // A key: light top, darker edge below.
            s.rect(x, y + h * 0.08, w, h, [0.55, 0.55, 0.55, 1.0], h * 0.2);
            s.rect(x, y, w, h * 0.96, WHITE, h * 0.2);
            if does == Does::Choose {
                let (a, b) = (h * 0.2, h * 0.1);
                s.triangle(cx - a, cy - b, cx + a, cy - b, cx, cy - b - a * 1.2, BLACK);
                s.triangle(cx - a, cy + b, cx + a, cy + b, cx, cy + b + a * 1.2, BLACK);
            } else {
                s.text(x + w / 2.0, y + h * 0.13, name, self.t * size, BLACK, 1);
            }
            return w;
        }
        let r = h / 2.0;
        match does {
            Does::Use | Does::Own | Does::Choose => {
                // The cross, with the arms to press lit.
                let (arm, round) = (h * 0.34, h * 0.08);
                let dim = [0.38, 0.38, 0.42, 1.0];
                s.rect(cx - arm / 2.0, y, arm, h, dim, round);
                s.rect(x, cy - arm / 2.0, h, arm, dim, round);
                let long = (h - arm) / 2.0;
                if does == Does::Use {
                    s.rect(cx + arm / 2.0, cy - arm / 2.0, long, arm, WHITE, round);
                    let tip = x + h * 0.95;
                    s.triangle(tip - h * 0.16, cy - h * 0.1, tip - h * 0.16, cy + h * 0.1, tip, cy, BLACK);
                } else if does == Does::Own {
                    s.rect(x, cy - arm / 2.0, long, arm, WHITE, round);
                    let tip = x + h * 0.05;
                    s.triangle(tip + h * 0.16, cy - h * 0.1, tip + h * 0.16, cy + h * 0.1, tip, cy, BLACK);
                } else {
                    s.rect(cx - arm / 2.0, y, arm, long, WHITE, round);
                    s.rect(cx - arm / 2.0, cy + arm / 2.0, arm, long, WHITE, round);
                }
            }
            Does::Take | Does::Back => {
                s.circle(cx, cy, r, [0.13, 0.13, 0.16, 1.0], 0.0);
                s.circle(cx, cy, r, [0.62, 0.62, 0.66, 1.0], h * 0.05);
                let line = h * 0.09;
                match (pad, does) {
                    (Buttons::PlayStation, Does::Take) => {
                        let (d, c) = (h * 0.2, [0.55, 0.70, 0.98, 1.0]);
                        s.line(cx - d, cy - d, cx + d, cy + d, c, line);
                        s.line(cx - d, cy + d, cx + d, cy - d, c, line);
                    }
                    (Buttons::PlayStation, _) => s.circle(cx, cy, h * 0.24, [0.98, 0.42, 0.42, 1.0], line),
                    (_, Does::Take) => s.text(cx, y + h * 0.13, "A", self.t * h / self.u * 0.62, [0.45, 0.85, 0.35, 1.0], 1),
                    _ => s.text(cx, y + h * 0.13, "B", self.t * h / self.u * 0.62, [0.95, 0.35, 0.30, 1.0], 1),
                }
            }
        }
        h
    }

    /// The box at the bottom: a small line above, a big one below, and the button that does it.
    fn card(&self, title: &str, text: &str, button: Option<Buttons>, color: [f32; 4]) {
        let (s, u) = (self.s, self.u);
        let words = measure(s, title, self.t * 1.7).0.max(measure(s, text, self.t * 2.5).0).min(s.width * 0.5);
        let key = if button.is_some() { u * 5.0 + u * 1.8 } else { 0.0 };
        let (w, h) = (words + key + u * 4.4, u * 8.0);
        let (x, y) = (s.width / 2.0 - w / 2.0, s.height * 0.79);
        s.rect(x, y, w, h, PANEL, u * 1.0);
        s.rect(x + u * 1.0, y + h - u * 0.35, w - u * 2.0, u * 0.35, color, u * 0.17);
        if let Some(pad) = button {
            self.button(Does::Use, pad, x + u * 2.2, y + u * 1.4, u * 5.0);
        }
        self.fit(x + u * 2.2 + key, y + u * 1.2, title, 1.7, words, color, 0);
        self.fit(x + u * 2.2 + key, y + u * 3.5, text, 2.5, words, WHITE, 0);
    }

    /// The same box with two buttons: left to fight yourself, right for what `text` says.
    fn choice(&self, title: &str, text: &str, pad: Buttons, color: [f32; 4]) {
        let (s, u) = (self.s, self.u);
        let own = t(crate::show::MORE);
        let (left, right) = (measure(s, own, self.t * 2.5).0, measure(s, text, self.t * 2.5).0);
        let (key, gap, side) = (u * 5.0, u * 1.4, u * 2.2);
        let w = (side * 2.0 + (key + gap) * 2.0 + left + right + u * 4.0).max(measure(s, title, self.t * 1.7).0 + side * 2.0);
        let (x, y, h) = (s.width / 2.0 - w / 2.0, s.height * 0.77, u * 10.6);
        s.rect(x, y, w, h, PANEL, u * 1.0);
        s.rect(x + u * 1.0, y + h - u * 0.35, w - u * 2.0, u * 0.35, color, u * 0.17);
        self.text(s.width / 2.0, y + u * 0.9, title, 1.7, color, 1);
        let row = y + u * 4.0;
        self.button(Does::Own, pad, x + side, row, key);
        self.text(x + side + key + gap, row + u * 0.9, own, 2.5, WHITE, 0);
        let at = x + w - side - right;
        self.button(Does::Use, pad, at - gap - key, row, key);
        self.text(at, row + u * 0.9, text, 2.5, WHITE, 0);
    }

    fn bar(&self, x: f32, y: f32, w: f32, h: f32, part: f32, color: [f32; 4], from_right: bool) {
        let part = part.clamp(0.0, 1.0);
        self.s.rect(x, y, w, h, DARK, h * 0.3);
        let full = w * part;
        if full > 1.0 {
            self.s.rect(if from_right { x + w - full } else { x }, y, full, h, color, h * 0.3);
        }
    }
}

pub fn draw(s: &Overlay, hud: &Hud) {
    if s.width < 100.0 || s.height < 100.0 {
        return;
    }
    let u = s.height / 100.0;
    let p = Pen { s, u, t: s.text_scale(0.01) };
    let mid = s.width / 2.0;
    if hud.red > 0.0 {
        let c = [0.65, 0.02, 0.02, 0.35 * hud.red];
        let clear = [0.65, 0.02, 0.02, 0.0];
        let w = s.width * 0.12;
        s.rect_gradient(0.0, 0.0, w, s.height, &[c, clear, clear, c]);
        s.rect_gradient(s.width - w, 0.0, w, s.height, &[clear, c, c, clear]);
    }
    if let Some(f) = &hud.fight {
        let (w, h, gap, y) = (u * 38.0, u * 1.3, u * 7.0, u * 4.6);
        // In an opener both are strangers: the left one is drawn in white.
        let left = if f.player { YOU } else { WHITE };
        for (i, color) in [(0, left), (1, FOE)] {
            let x = if i == 0 { mid - gap - w } else { mid + gap };
            let (edge, align) = if i == 0 { (x, 0) } else { (x + w, 2) };
            // The full end is next to the clock.
            p.bar(x, y, w, h, f.hp[i], color, i == 0);
            p.bar(x, y + h + u * 0.35, w, u * 0.4, f.tank[i], fade(color, 0.45), i == 0);
            p.fit(edge, y - u * 2.6, &f.names[i], 2.0, w * 0.8, color, align);
            for d in 0..f.downs[i].min(3) {
                let off = u * (0.8 + 1.8 * d as f32);
                s.circle(if i == 0 { x + w - off } else { x + off }, y - u * 1.3, u * 0.6, FOE, 0.0);
            }
        }
        let t = f.clock.ceil() as u32;
        p.text(mid, y - u * 1.6, &format!("{}:{:02}", t / 60, t % 60), 3.0, WHITE, 1);
        p.text(mid, y + u * 1.8, &f.round, 1.6, GREY, 1);
    }
    if let Some((who, n, up)) = &hud.count {
        let y = s.height * 0.27;
        if *n > 0 {
            p.text(mid, y, &n.to_string(), 11.0, WHITE, 1);
        }
        match up {
            Some(part) => {
                let words = t("Get up!  Press fast!");
                let w = measure(s, words, p.t * 3.0).0 + u * 6.0;
                // Beats like a pulse, so nobody holds it down and waits.
                let beat = if (*part * 40.0) as i32 % 2 == 0 { 0.0 } else { u * 0.35 };
                p.button(Does::Use, hud.pad, mid - w / 2.0 - beat, y + u * 12.6 - beat, u * 4.4 + beat * 2.0);
                p.text(mid - w / 2.0 + u * 6.0, y + u * 13.0, words, 3.0, YOU, 0);
                p.bar(mid - u * 16.0, y + u * 17.5, u * 32.0, u * 1.2, *part, YOU, false);
            }
            None => p.text(mid, y + u * 13.0, &tr!("{1} is down", who), 2.0, FOE, 1),
        }
    }
    if let Some((big, small)) = &hud.banner {
        let y = if hud.menu.is_some() { u * 10.0 } else { s.height * 0.17 };
        p.fit(mid, y, big, 5.2, s.width * 0.8, WHITE, 1);
        p.fit(mid, y + u * 6.4, small, 2.1, s.width * 0.7, FOE, 1);
    }
    if let Some((won, big, small)) = &hud.bet {
        let color = match won {
            Some(true) => WON,
            Some(false) => LOST,
            None => WHITE,
        };
        let w = (measure(s, big, p.t * 3.6).0.max(measure(s, small, p.t * 1.9).0) + u * 6.0).min(s.width * 0.6);
        let (x, y, h) = (mid - w / 2.0, u * 30.0, u * 10.4);
        s.rect(x, y, w, h, PANEL, u * 1.0);
        s.rect(x + u * 1.0, y, w - u * 2.0, u * 0.35, color, u * 0.17);
        p.fit(mid, y + u * 1.6, big, 3.6, w - u * 4.0, color, 1);
        p.fit(mid, y + u * 6.7, small, 1.9, w - u * 4.0, WHITE, 1);
    }
    if let Some(m) = &hud.menu {
        let (w, row) = (u * 56.0, u * 3.9);
        let h = u * 14.6 + row * m.items.len() as f32;
        let (x, y) = (u * 6.0, s.height * 0.24);
        s.rect(x, y, w, h, PANEL, u * 1.0);
        s.rect(x + u * 1.0, y, w - u * 2.0, u * 0.35, CRANE, u * 0.17);
        let purse = m.cash.map(|c| format!("${c}"));
        p.fit(x + u * 3.0, y + u * 1.8, &m.title, 3.0, w - u * 18.0, WHITE, 0);
        if let Some(purse) = &purse {
            p.fit(x + w - u * 3.0, y + u * 2.3, purse, 2.2, u * 12.0, [0.55, 0.90, 0.45, 1.0], 2);
        }
        p.fit(x + u * 3.0, y + u * 5.7, &m.sub, 1.6, w - u * 6.0, GREY, 0);
        for (i, (name, value)) in m.items.iter().enumerate() {
            let ry = y + u * 9.0 + row * i as f32;
            let on = i == m.at;
            if on {
                s.rect(x + u * 1.6, ry - u * 0.5, w - u * 3.2, row - u * 0.3, [0.22, 0.86, 0.80, 0.22], u * 0.5);
                s.rect(x + u * 1.6, ry - u * 0.5, u * 0.45, row - u * 0.3, YOU, u * 0.2);
            }
            p.fit(x + u * 3.2, ry + u * 0.2, name, 2.1, w * 0.52, if on { YOU } else { WHITE }, 0);
            p.fit(x + w - u * 3.0, ry + u * 0.4, value, 1.7, w * 0.38, if value == t("not enough cash") { RED } else { GREY }, 2);
        }
        let fy = y + h - u * 4.0;
        if let Some(why) = &hud.note {
            // Why nothing happened, right where the choice was made.
            p.fit(x + u * 3.0, fy + u * 0.4, why, 2.1, w - u * 6.0, RED, 0);
        } else {
            let mut at = x + u * 3.0;
            for (does, word) in [(Does::Choose, t("Choose")), (Does::Take, t("Select")), (Does::Back, t("Back"))] {
                at += p.button(does, hud.pad, at, fy, u * 2.9) + u * 0.9;
                p.text(at, fy + u * 0.4, word, 1.8, WHITE, 0);
                at += measure(s, word, p.t * 1.8).0 + u * 2.6;
            }
        }
    }
    // In the colours of their bars.
    for (name, [px, py], far, second) in &hud.tags {
        let k = (1.2 - far / 40.0).clamp(0.6, 1.0);
        let (x, y) = (px * s.width, (py * s.height).max(u * 11.0));
        let w = measure(s, name, p.t * 1.9 * k).0 + u * 1.6 * k;
        let (top, h) = (y - u * 3.4 * k, u * 3.0 * k);
        s.rect(x - w / 2.0, top, w, h, PANEL, u * 0.5 * k);
        s.rect(x - w / 2.0 + u * 0.5 * k, top + h - u * 0.25 * k, w - u * k, u * 0.25 * k, if *second { FOE } else { WHITE }, 0.0);
        p.text(x, top + u * 0.3 * k, name, 1.9 * k, WHITE, 1);
    }
    if let Some(([px, py], far)) = hud.crane {
        // Smaller from afar, but never too small to be found.
        let k = (1.25 - far / 45.0).clamp(0.6, 1.0);
        let (x, y) = (px * s.width, (py * s.height).max(u * 9.0));
        let w = measure(s, "CRANE", p.t * 2.2 * k).0 + u * 2.4 * k;
        let (top, h) = (y - u * 5.6 * k, u * 3.6 * k);
        s.rect(x - w / 2.0, top, w, h, PANEL, u * 0.6 * k);
        s.rect(x - w / 2.0 + u * 0.6 * k, top + h - u * 0.3 * k, w - u * 1.2 * k, u * 0.3 * k, CRANE, 0.0);
        p.text(x, top + u * 0.45 * k, "CRANE", 2.2 * k, WHITE, 1);
        s.triangle(x - u * 1.1 * k, top + h + u * 0.3 * k, x + u * 1.1 * k, top + h + u * 0.3 * k, x, top + h + u * 1.7 * k, CRANE);
    }
    if let Some((name, text)) = &hud.prompt {
        if hud.wants == crate::show::Wants::Both {
            p.choice(name, text, hud.pad, CRANE);
        } else {
            p.card(name, text, (hud.wants == crate::show::Wants::Use).then_some(hud.pad), CRANE);
        }
    }
    if let Some(text) = hud.note.as_ref().filter(|_| hud.menu.is_none()) {
        p.fit(mid, s.height * 0.72, text, 2.1, s.width * 0.7, WHITE, 1);
    }
    if let Some((who, text, fighter)) = &hud.speech {
        p.fit(mid, s.height * 0.89, &format!("{who}:  {text}"), 2.0, s.width * 0.75, if *fighter { FOE } else { WHITE }, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::show::{FightView, MenuView};
    use pengvin_mod::Utf8;
    use std::fmt::Write;

    /// Draws into an SVG, so the layout can be looked at without the game.
    fn paper(w: f32, h: f32, out: &mut String) -> Overlay {
        // SAFETY: every entry the drawing uses is set below; the others are never called and stay as null pointers
        // that are only copied around.
        let mut o: Overlay = unsafe {
            let mut raw = std::mem::MaybeUninit::<Overlay>::uninit();
            let p = raw.as_mut_ptr();
            std::ptr::write_bytes(p.cast::<u8>(), 1, size_of::<Overlay>());
            raw.assume_init()
        };
        unsafe fn put<'a>(c: usize) -> &'a mut String {
            unsafe { &mut *(c as *mut String) }
        }
        fn ink(r: f32, g: f32, b: f32, a: f32) -> String {
            format!("rgba({:.0},{:.0},{:.0},{a:.2})", r * 255.0, g * 255.0, b * 255.0)
        }
        unsafe extern "C" fn rect(c: usize, x: f32, y: f32, w: f32, h: f32, r: f32, g: f32, b: f32, a: f32, q: f32) {
            let _ = write!(unsafe { put(c) }, "<rect x='{x}' y='{y}' width='{w}' height='{h}' rx='{q}' fill='{}'/>", ink(r, g, b, a));
        }
        unsafe extern "C" fn text(c: usize, x: f32, y: f32, t: Utf8, s: f32, r: f32, g: f32, b: f32, a: f32, al: i32) {
            let t = unsafe { t.text(4096) }.unwrap_or("?").replace('<', "&lt;");
            let (size, anchor) = (s * 16.0, ["start", "middle", "end"][al as usize]);
            let _ = write!(unsafe { put(c) }, "<text x='{x}' y='{}' font-size='{size}' font-family='sans-serif' text-anchor='{anchor}' fill='{}'>{t}</text>", y + size * 0.95, ink(r, g, b, a));
        }
        unsafe extern "C" fn measure(_: usize, t: Utf8, s: f32, w: *mut f32, h: *mut f32) {
            let n = unsafe { t.text(4096) }.unwrap_or("").chars().count() as f32;
            unsafe { (*w, *h) = (n * 8.0 * s, 16.0 * s) };
        }
        unsafe extern "C" fn circle(c: usize, x: f32, y: f32, q: f32, r: f32, g: f32, b: f32, a: f32, t: f32) {
            let (ink, none) = (ink(r, g, b, a), "none".to_owned());
            let (fill, edge) = if t > 0.0 { (&none, &ink) } else { (&ink, &none) };
            let _ = write!(unsafe { put(c) }, "<circle cx='{x}' cy='{y}' r='{q}' fill='{fill}' stroke='{edge}' stroke-width='{t}'/>");
        }
        unsafe extern "C" fn line(c: usize, x: f32, y: f32, x2: f32, y2: f32, r: f32, g: f32, b: f32, a: f32, t: f32) {
            let _ = write!(unsafe { put(c) }, "<line x1='{x}' y1='{y}' x2='{x2}' y2='{y2}' stroke-width='{t}' stroke='{}'/>", ink(r, g, b, a));
        }
        #[allow(clippy::too_many_arguments)]
        unsafe extern "C" fn triangle(c: usize, x: f32, y: f32, x1: f32, y1: f32, x2: f32, y2: f32, r: f32, g: f32, b: f32, a: f32) {
            let _ = write!(unsafe { put(c) }, "<polygon points='{x},{y} {x1},{y1} {x2},{y2}' fill='{}'/>", ink(r, g, b, a));
        }
        unsafe extern "C" fn gradient(_: usize, _: f32, _: f32, _: f32, _: f32, _: *const [f32; 4]) {}
        (o.ctx, o.width, o.height) = (out as *mut String as usize, w, h);
        (o.line, o.triangle) = (line, triangle);
        (o.rect, o.text, o.measure, o.circle, o.rect_gradient) = (rect, text, measure, circle, gradient);
        o
    }

    #[test]
    fn accents_are_drawn_by_hand() {
        assert_eq!(plain("Back  20°").0, "Back  20°");
        assert_eq!(bare("Käfig für Größe, Español"), "Kaefig fuer Groesse, Espanol");
        let (text, marks) = plain("Ü¿ß");
        assert_eq!((&*text, marks), ("Uss", vec![(0, 1, Mark::Dots, true)]));
        for c in "äöüßÄÖÜàâæçèéêëîïôœùûüÿÀÂÆÇÈÉÊËÎÏÔŒÙÛŸáéíóúñÁÉÍÓÚÑ¿¡ãõâêôçÃÕ’«»ºª".chars() {
            assert_ne!(letter(c).0, "", "{c}");
            assert!(letter(c).0 != "?" || c == '¿', "{c}");
            assert!(plain(&c.to_string()).0.chars().all(drawn));
        }
        let mut out = String::new();
        write(&paper(2560.0, 1440.0, &mut out), 10.0, 10.0, "Käfig für çà et là, señor", 3.0, WHITE, 0);
        assert_eq!((out.matches("<circle").count(), out.matches("<text").count()), (4, 1));
        if let Some(dir) = std::env::var_os("CAGE_PICTURES") {
            let mut out = String::new();
            let o = paper(1400.0, 520.0, &mut out);
            for (i, line) in ["Käfig, Gürtel, Über, Höhe, Größe, ÄÖÜ", "Ça coûte où? Très français, à côté, naïf", "¿Quién peleará mañana? ¡Sí, cinturón!", "Você não está só, posição, avô, às"].iter().enumerate() {
                write(&o, 20.0, 20.0 + 120.0 * i as f32, line, 4.0, BLACK, 0);
            }
            std::fs::write(std::path::Path::new(&dir).join("accents.svg"), format!("<svg xmlns='http://www.w3.org/2000/svg' width='1400' height='520'><rect width='100%' height='100%' fill='#ddd'/>{out}</svg>")).unwrap();
        }
    }

    #[test]
    fn the_screen_can_be_drawn() {
        let fight = Hud {
            fight: Some(FightView {
                names: ["You".into(), "Declan".into()], hp: [0.8, 0.35], tank: [0.6, 0.2], downs: [0, 2], round: "Round 2 of 3".into(), clock: 42.0, player: true,
            }),
            count: Some(("Declan".into(), 6, None)),
            speech: Some(("Declan".into(), "It's just a fight, yeah?".into(), true)),
            note: Some("Not on the floor. Warning.".into()),
            red: 1.0,
            ..Hud::default()
        };
        let menu = Hud {
            menu: Some(MenuView {
                title: "You vs Declan".into(),
                sub: "king before the bell, small after it   you 1 : 2 them".into(),
                items: ["No bet", "$100", "$250", "$500", "$1000", "$2500"].map(|a| (a.into(), "pays $160".into())).to_vec(),
                at: 2,
                cash: Some(1062),
            }),
            banner: Some(("Last Call".into(), "The bar closed. We did not.".into())),
            prompt: Some(("Last Call".into(), "Step up to the cage".into())),
            pad: Buttons::PlayStation,
            ..Hud::default()
        };
        let crane = Hud {
            wants: crate::show::Wants::Both,
            prompt: Some(("Tash  vs  Wade".into(), "Bet".into())),
            crane: Some(([0.5, 0.45], 6.0)),
            pad: Buttons::PlayStation,
            ..Hud::default()
        };
        let keys = Hud { pad: Buttons::Keys, note: Some("Not enough cash. You carry $62.".into()), ..menu.clone() };
        let open = Hud { count: Some(("You".into(), 4, Some(0.4))), wants: crate::show::Wants::Nothing, prompt: Some(("Tash  vs  Wade".into(), "Bets are open. Crane takes them.".into())), crane: Some(([0.8, 0.4], 30.0)), ..Hud::default() };
        let skip = Hud { wants: crate::show::Wants::Both, prompt: Some(("$100 on Dre".into(), "Skip fight".into())), tags: vec![("Dre".into(), [0.42, 0.4], 6.0, false), ("Dusty".into(), [0.55, 0.42], 7.5, true)], ..Hud::default() };
        let won = Hud { bet: Some((Some(true), "Bet won   +$90".into(), "Dre wins. Crane pays you $190.".into())), ..Hud::default() };
        let lost = Hud { bet: Some((Some(false), "Bet lost   -$2500".into(), "Britt wins. Your money was on Nico.".into())), ..Hud::default() };
        let plain = Hud { note: None, ..keys.clone() };
        // As the evening hands them over in German.
        crate::lang::set(1);
        let german = Hud {
            menu: Some(MenuView {
                title: tr!("You vs {1}: your bet?", "Declan"),
                sub: t("king before the bell, small after it").into(),
                items: vec![(t("No bet").into(), t("purse only").into()), ("$100".into(), tr!("pays ${1}", 160)), ("$2500".into(), t("not enough cash").into()), (t("Back").into(), String::new())],
                at: 1,
                cash: Some(1062),
            }),
            pad: Buttons::PlayStation,
            ..Hud::default()
        };
        crate::lang::set(0);
        for (name, hud) in [("german", german), ("fight", fight), ("menu", menu), ("crane", crane), ("keys", keys), ("plain", plain), ("open", open), ("skip", skip), ("won", won), ("lost", lost)] {
            for (w, h) in [(2560.0, 1440.0), (1280.0, 800.0), (50.0, 50.0)] {
                let mut out = String::new();
                draw(&paper(w, h, &mut out), &hud);
                assert!(!out.contains("NaN") && !out.contains("inf"));
                assert_eq!(out.is_empty(), w < 100.0);
                if let Some(dir) = std::env::var_os("CAGE_PICTURES").filter(|_| w > 2000.0) {
                    let svg = format!("<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{h}'><rect width='100%' height='100%' fill='#4a5a55'/>{out}</svg>");
                    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.svg")), svg).unwrap();
                }
            }
        }
    }
}
