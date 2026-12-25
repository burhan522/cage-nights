//! Who fights, how, and what they say. Names and words come from `voice/lines.json`, written by `voice/roster.py`.
use super::bout::Style;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub type Lines = BTreeMap<String, Vec<String>>;

#[derive(Deserialize)]
pub struct Fighter {
    pub id: String,
    pub name: String,
    pub female: bool,
    /// 0 to 4: from which rung of the ladder on they show up.
    pub rung: u32,
    pub kind: String,
    /// One line for the introduction.
    pub tag: String,
    pub lines: Lines,
}

#[derive(Deserialize)]
struct Cast {
    fighters: Vec<Fighter>,
    announcer: Lines,
}

fn cast() -> &'static Cast {
    static CAST: OnceLock<Cast> = OnceLock::new();
    // Checked by the tests; the file is part of the library.
    CAST.get_or_init(|| serde_json::from_str(include_str!("../../voice/lines.json")).expect("voice/lines.json"))
}

pub fn fighters() -> &'static [Fighter] {
    &cast().fighters
}

pub fn announcer_lines() -> &'static Lines {
    &cast().announcer
}

/// Looks to draw from, by the voice they have to fit. The first three of each threw punches in this mod already, the
/// others were opponents in the first Cage Nights.
pub const MEN: [(&str, u64); 31] = [
    ("s_m_x_aa_dockworker_00", 0x5C11_2C5E_731C_43FB),
    ("s_m_x_aa_constructionworker_00", 0x939E_9A80_FE07_01D5),
    ("s_m_x_aa_factoryworker_00", 0xD715_E9B8_C84B_DE81),
    ("s_m_x_aa_factoryworkerskilled_00", 0xD072_F10E_0A40_E8DB),
    ("s_m_x_aa_loggingworker_00", 0x0D79_8F6B_CB8C_0801),
    ("s_m_x_aa_genmechanic_00", 0x203B_84A1_6BA6_BC77),
    ("s_m_x_aa_warehouseworker_00", 0x0A9C_6CB8_5D6D_CE81),
    ("s_m_x_aa_sanitationworker_00", 0xAD49_01E0_E1AB_2476),
    ("s_m_x_aa_utilitiesworker_00", 0x98FA_3147_51EE_7262),
    ("s_m_x_aa_farmworkerrural_00", 0xD5F6_AE6F_8340_D9F8),
    ("s_m_x_ha_tattoopatron_00", 0x3FFB_C4F8_8456_4FAD),
    ("a_m_x_aa_motorcyclesport_casual_mixed_mid_00", 0xD29F_C74C_66D4_0506),
    ("a_m_x_aa_motocrossrace_sport_mixed_mid_00", 0x7C0F_1FA2_4BC1_B66A),
    ("a_m_x_aa_activewear_sport_mixed_mid_00", 0x4554_DD75_44D4_916D),
    ("a_m_x_aa_mountainbiker_sport_mixed_mid_00", 0xF8DF_3FCD_B50F_EDCF),
    ("a_m_x_aa_criminalrural_casual_mixed_mid_00", 0xCFEB_96B3_0B15_0631),
    ("a_m_x_aa_sportsfan_casual_mixed_mid_00", 0xE71F_9664_820D_1C17),
    ("a_m_y_aa_skatewear_casual_mixed_mid_00", 0xF1B5_08C8_7306_03AF),
    ("g_m_m_koltandassoc_00", 0xBC9F_F63E_CE77_DB3C),
    ("g_m_m_finalchapter_00", 0xF409_F72C_EE49_EDE6),
    ("g_m_m_polillanegra_00", 0xB71C_A950_F8EA_DFE5),
    ("g_m_m_san4san_00", 0xBC50_B64D_025B_33B9),
    ("s_m_x_aa_bouncerlow_00", 0x3B0B_6383_38D4_0714),
    ("s_m_m_aa_bouncerhigh_00", 0xF634_49A8_E51D_B6A3),
    ("a_m_x_aa_genpopfitness_sport_mixed_mid_00", 0x8663_B8E2_01A1_154E),
    ("a_m_x_aa_motorcycleclassic_casual_mixed_mid_00", 0x3276_F5C8_FE1C_1571),
    ("a_m_x_aa_fitness_sport_xxl_mid_00", 0x522B_D429_401B_50A5),
    ("s_m_x_aa_gymstaffcasual_00", 0x7C7B_C910_976E_E5FC),
    ("s_m_x_lc_tattoopatron_00", 0xA583_F7FA_353A_3FAD),
    ("g_m_m_m7mara_00", 0x738D_7DEA_1347_CCC9),
    ("s_m_x_aa_municipalworker_00", 0xF250_E032_8349_F344),
];
pub const WOMEN: [(&str, u64); 24] = [
    ("s_f_x_aa_warehouseworker_00", 0x2957_9656_FC2E_790B),
    ("g_f_m_polillanegra_00", 0x9739_BBF7_7830_0C33),
    ("s_f_x_aa_dockworker_00", 0x3E23_F874_7345_2878),
    ("s_f_x_aa_factoryworker_00", 0x7FBA_50C0_4A36_41E6),
    ("s_f_x_aa_genmech_00", 0xB6B7_E518_4CB6_3070),
    ("s_f_x_aa_sanitationworker_00", 0xAAE2_B7D6_94A2_EB9A),
    ("s_f_x_yh_gymstaffhigh_00", 0x9842_D04F_666E_29BA),
    ("a_f_x_aa_motorcyclesport_casual_mixed_mid_00", 0x13CC_F5FA_3EF5_168C),
    ("a_f_x_aa_motocrossrace_sport_mixed_mid_00", 0x4E57_18C6_C3FD_5F0A),
    ("a_f_x_aa_activewear_sport_mixed_mid_00", 0x7145_8D0B_04B4_3BE6),
    ("a_f_x_aa_sportsfan_casual_mixed_mid_00", 0x7FF7_023D_7D45_26D2),
    ("a_f_y_aa_skatewear_casual_mixed_mid_00", 0x0FFF_DD3E_009C_810B),
    ("a_f_y_aa_basketball_sport_mixed_mid_00", 0x3CC2_7AD7_9A48_6C74),
    ("g_f_m_koltandassoc_00", 0x3140_9CE6_2C25_0BDE),
    ("g_f_m_finalchapter_00", 0x1FBF_3726_A9B8_6031),
    ("g_f_m_san4san_00", 0x3394_26C6_C267_F239),
    ("a_f_x_aa_genpopfitness_sport_mixed_mid_00", 0x5398_651F_C7A6_673A),
    ("a_f_x_aa_fitness_sport_xxl_mid_00", 0x0D48_89A6_8A1D_79FB),
    ("a_f_x_aa_motorcycleclassic_casual_mixed_mid_00", 0x18D8_649A_7495_B197),
    ("a_f_x_aa_mountainbiker_sport_mixed_mid_00", 0x7A3E_D3A0_7493_3635),
    ("g_f_m_m7mara_00", 0xE0C6_2E31_266A_361A),
    ("g_f_m_kingfishers_00", 0xE042_58F0_C237_7648),
    ("s_f_x_aa_gymstaffcasual_00", 0x26F7_75E4_D8D5_6413),
    ("s_f_x_lc_tattoopatron_00", 0x6D5C_F699_AF0C_DD65),
];

impl Fighter {
    /// Everybody this voice can belong to.
    pub fn looks(&self) -> &'static [(&'static str, u64)] {
        if self.female { &WOMEN } else { &MEN }
    }
}

pub fn is_look(model: u64) -> bool {
    MEN.iter().chain(&WOMEN).any(|l| l.1 == model)
}

/// People around the cage: passers-by with a night out, the kinds that stood around the first Cage Nights as well.
pub const CROWD: [u64; 14] = [
    0xB2E0_D4CE_7C57_5834, 0xF404_154F_7CFD_ECAE, 0xF1B5_08C8_7306_03AF, 0xE71F_9664_820D_1C17,
    0xD29F_C74C_66D4_0506, 0x91D8_F38C_8213_4E06, 0x7C56_0DE7_DD8B_77C6, 0x307F_DBB5_E2D7_B09B,
    0x462C_A400_8CE9_CB29, 0x0FFF_DD3E_009C_810B, 0x7FF7_023D_7D45_26D2, 0x13CC_F5FA_3EF5_168C,
    0xD4CB_29AF_7A2C_9401, 0xAB56_D0EF_8532_666B,
];

pub fn by_id(id: &str) -> Option<usize> {
    fighters().iter().position(|f| f.id == id)
}

/// The announcer's name, from the one place that holds it.
pub fn announcer() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        serde_json::from_str::<serde_json::Value>(include_str!("../../announcer.json"))
            .ok()
            .and_then(|v| v["name"].as_str().map(str::to_owned))
            .unwrap_or_else(|| "Announcer".into())
    })
}

/// The five ways to fight.
fn kind(name: &str) -> Style {
    match name {
        "brawler" => Style { pace: [1.1, 2.0], power: 8.4, aim: 0.78, heavy: 0.35, guard: 0.1, hp: 160.0, burn: 1.2 },
        "flurry" => Style { pace: [0.75, 1.45], power: 6.4, aim: 0.82, heavy: 0.1, guard: 0.2, hp: 160.0, burn: 0.8 },
        "heavy" => Style { pace: [1.9, 3.0], power: 8.6, aim: 0.78, heavy: 0.45, guard: 0.25, hp: 165.0, burn: 0.9 },
        "counter" => Style { pace: [1.4, 2.4], power: 7.4, aim: 0.84, heavy: 0.28, guard: 0.7, hp: 145.0, burn: 0.7 },
        _ => Style { pace: [1.2, 2.1], power: 6.4, aim: 0.86, heavy: 0.28, guard: 0.35, hp: 152.0, burn: 0.6 },
    }
}

/// Style of a fighter on a given rung, and what they learned from earlier fights with the player.
pub fn trained(who: usize, tier: u32, lost_to_player: u32) -> Style {
    let mut s = kind(fighters().get(who).map_or("", |f| f.kind.as_str()));
    let t = tier.min(4) as f32;
    s.hp *= 0.9 + 0.08 * t;
    s.power *= 0.88 + 0.07 * t;
    s.aim = (s.aim * (0.88 + 0.04 * t) + 0.02 * lost_to_player.min(4) as f32).min(0.95);
    s.pace = [s.pace[0] * (1.12 - 0.05 * t), s.pace[1] * (1.12 - 0.05 * t)];
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::talk::{ANNOUNCER_CUES, CUES};

    #[test]
    fn everybody_has_a_body_and_words() {
        assert!(fighters().len() >= 20);
        let keys: Vec<_> = CUES.iter().map(|c| c.key()).collect();
        for f in fighters() {
            assert!(f.looks().len() >= 16 && f.rung < 5, "{}", f.id);
            assert!(["brawler", "flurry", "heavy", "counter", "pressure"].contains(&f.kind.as_str()), "{}", f.kind);
            for cue in ["entrance", "swing", "hurt", "up", "win", "lose", "rival_won", "rival_lost"] {
                assert!(f.lines.contains_key(cue), "{} has nothing for {cue}", f.id);
            }
            for k in f.lines.keys() {
                assert!(keys.contains(&k.as_str()), "{} has lines nobody plays: {k}", f.id);
            }
        }
        for cue in ANNOUNCER_CUES {
            assert!(announcer_lines().get(*cue).is_some_and(|l| !l.is_empty()), "announcer: {cue}");
        }
        assert_eq!(announcer_lines().len(), ANNOUNCER_CUES.len());
        assert!(!announcer().is_empty());
        for rung in 0..5 {
            assert!(fighters().iter().filter(|f| f.rung == rung).count() >= 3);
        }
        let all: std::collections::BTreeSet<_> = fighters().iter().map(|f| &f.id).collect();
        assert_eq!(all.len(), fighters().len());
    }

    #[test]
    fn lines_are_short() {
        for text in fighters().iter().flat_map(|f| f.lines.values()).chain(announcer_lines().values()).flatten() {
            assert!(!text.is_empty() && text.split_whitespace().count() <= 11 && text.len() < 60, "too long: {text}");
        }
    }

    #[test]
    fn higher_rungs_are_harder() {
        for who in 0..fighters().len() {
            let (low, high) = (trained(who, 0, 0), trained(who, 4, 0));
            assert!(high.hp > low.hp && high.power > low.power && high.aim > low.aim && high.pace[0] < low.pace[0]);
            assert!(trained(who, 4, 9).aim <= 0.95);
        }
        trained(999, 9, 99);
    }
}
