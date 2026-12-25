use anyhow::{Context, Result};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use zip::ZipArchive;

pub struct VoiceSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub lang: &'static str,
    pub language: Language,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Language {
    All,
    English,
    Japanese,
    Mandarin,
    Spanish,
    French,
    Hindi,
    Italian,
    Portuguese,
}

impl Language {
    pub const FILTERS: [Language; 9] = [
        Language::All,
        Language::English,
        Language::Japanese,
        Language::Mandarin,
        Language::Spanish,
        Language::French,
        Language::Hindi,
        Language::Italian,
        Language::Portuguese,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Language::All => "Semua",
            Language::English => "English",
            Language::Japanese => "Japanese",
            Language::Mandarin => "Mandarin",
            Language::Spanish => "Spanish",
            Language::French => "French",
            Language::Hindi => "Hindi",
            Language::Italian => "Italian",
            Language::Portuguese => "Portuguese BR",
        }
    }

    pub fn matches(self, voice_language: Language) -> bool {
        self == Language::All || self == voice_language
    }
}

const fn voice(
    id: &'static str,
    label: &'static str,
    lang: &'static str,
    language: Language,
) -> VoiceSpec {
    VoiceSpec {
        id,
        label,
        lang,
        language,
    }
}

pub const VOICES: &[VoiceSpec] = &[
    // American English: 11 female, 9 male.
    voice("af_heart", "Heart (US)", "en-us", Language::English),
    voice("af_alloy", "Alloy (US)", "en-us", Language::English),
    voice("af_aoede", "Aoede (US)", "en-us", Language::English),
    voice("af_bella", "Bella (US)", "en-us", Language::English),
    voice("af_jessica", "Jessica (US)", "en-us", Language::English),
    voice("af_kore", "Kore (US)", "en-us", Language::English),
    voice("af_nicole", "Nicole (US)", "en-us", Language::English),
    voice("af_nova", "Nova (US)", "en-us", Language::English),
    voice("af_river", "River (US)", "en-us", Language::English),
    voice("af_sarah", "Sarah (US)", "en-us", Language::English),
    voice("af_sky", "Sky (US)", "en-us", Language::English),
    voice("am_adam", "Adam (US)", "en-us", Language::English),
    voice("am_echo", "Echo (US)", "en-us", Language::English),
    voice("am_eric", "Eric (US)", "en-us", Language::English),
    voice("am_fenrir", "Fenrir (US)", "en-us", Language::English),
    voice("am_liam", "Liam (US)", "en-us", Language::English),
    voice("am_michael", "Michael (US)", "en-us", Language::English),
    voice("am_onyx", "Onyx (US)", "en-us", Language::English),
    voice("am_puck", "Puck (US)", "en-us", Language::English),
    voice("am_santa", "Santa (US)", "en-us", Language::English),
    // British English: 4 female, 4 male.
    voice("bf_alice", "Alice (UK)", "en-gb", Language::English),
    voice("bf_emma", "Emma (UK)", "en-gb", Language::English),
    voice("bf_isabella", "Isabella (UK)", "en-gb", Language::English),
    voice("bf_lily", "Lily (UK)", "en-gb", Language::English),
    voice("bm_daniel", "Daniel (UK)", "en-gb", Language::English),
    voice("bm_fable", "Fable (UK)", "en-gb", Language::English),
    voice("bm_george", "George (UK)", "en-gb", Language::English),
    voice("bm_lewis", "Lewis (UK)", "en-gb", Language::English),
    // Japanese: 4 female, 1 male.
    voice("jf_alpha", "Alpha", "ja", Language::Japanese),
    voice("jf_gongitsune", "Gongitsune", "ja", Language::Japanese),
    voice("jf_nezumi", "Nezumi", "ja", Language::Japanese),
    voice("jf_tebukuro", "Tebukuro", "ja", Language::Japanese),
    voice("jm_kumo", "Kumo", "ja", Language::Japanese),
    // Mandarin Chinese: 4 female, 4 male.
    voice("zf_xiaobei", "Xiaobei", "cmn", Language::Mandarin),
    voice("zf_xiaoni", "Xiaoni", "cmn", Language::Mandarin),
    voice("zf_xiaoxiao", "Xiaoxiao", "cmn", Language::Mandarin),
    voice("zf_xiaoyi", "Xiaoyi", "cmn", Language::Mandarin),
    voice("zm_yunjian", "Yunjian", "cmn", Language::Mandarin),
    voice("zm_yunxi", "Yunxi", "cmn", Language::Mandarin),
    voice("zm_yunxia", "Yunxia", "cmn", Language::Mandarin),
    voice("zm_yunyang", "Yunyang", "cmn", Language::Mandarin),
    // Spanish: 1 female, 2 male.
    voice("ef_dora", "Dora", "es", Language::Spanish),
    voice("em_alex", "Alex", "es", Language::Spanish),
    voice("em_santa", "Santa", "es", Language::Spanish),
    // French: 1 female.
    voice("ff_siwis", "Siwis", "fr-fr", Language::French),
    // Hindi: 2 female, 2 male.
    voice("hf_alpha", "Alpha", "hi", Language::Hindi),
    voice("hf_beta", "Beta", "hi", Language::Hindi),
    voice("hm_omega", "Omega", "hi", Language::Hindi),
    voice("hm_psi", "Psi", "hi", Language::Hindi),
    // Italian: 1 female, 1 male.
    voice("if_sara", "Sara", "it", Language::Italian),
    voice("im_nicola", "Nicola", "it", Language::Italian),
    // Brazilian Portuguese: 1 female, 2 male.
    voice("pf_dora", "Dora", "pt-br", Language::Portuguese),
    voice("pm_alex", "Alex", "pt-br", Language::Portuguese),
    voice("pm_santa", "Santa", "pt-br", Language::Portuguese),
];

pub fn load_voice_embedding(bin_path: &str, voice_id: &str) -> Result<Vec<f32>> {
    let file = File::open(bin_path).with_context(|| format!("Gagal membuka {}", bin_path))?;
    let mut archive = ZipArchive::new(file).context("voices-v1.0.bin bukan arsip NPZ valid")?;
    let entry_name = format!("{}.npy", voice_id);
    let mut entry = archive
        .by_name(&entry_name)
        .with_context(|| format!("Voice {} tidak ditemukan di voices-v1.0.bin", voice_id))?;

    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;

    // Lewati header NPY (magic + version + header_len)
    if bytes.len() < 10 || &bytes[0..6] != b"\x93NUMPY" {
        anyhow::bail!("Format header .npy tidak valid");
    }
    let header_len = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    let data_start = 10 + header_len;
    let float_bytes = &bytes[data_start..];

    let mut floats = Vec::with_capacity(float_bytes.len() / 4);
    for chunk in float_bytes.chunks_exact(4) {
        floats.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(floats)
}

pub fn vocab_map() -> HashMap<char, i64> {
    let mut m = HashMap::new();
    let chars: &[(&str, i64)] = &[
        (";", 1),
        (":", 2),
        (",", 3),
        (".", 4),
        ("!", 5),
        ("?", 6),
        ("—", 9),
        ("…", 10),
        ("\"", 11),
        ("(", 12),
        (")", 13),
        (" ", 16),
        ("a", 43),
        ("b", 44),
        ("c", 45),
        ("d", 46),
        ("e", 47),
        ("f", 48),
        ("h", 50),
        ("i", 51),
        ("j", 52),
        ("k", 53),
        ("l", 54),
        ("m", 55),
        ("n", 56),
        ("o", 57),
        ("p", 58),
        ("q", 59),
        ("r", 60),
        ("s", 61),
        ("t", 62),
        ("u", 63),
        ("v", 64),
        ("w", 65),
        ("x", 66),
        ("y", 67),
        ("z", 68),
        ("ɑ", 69),
        ("ɐ", 70),
        ("ɒ", 71),
        ("æ", 72),
        ("β", 75),
        ("ɔ", 76),
        ("ɕ", 77),
        ("ç", 78),
        ("ɖ", 80),
        ("ð", 81),
        ("ʤ", 82),
        ("ə", 83),
        ("ɚ", 85),
        ("ɛ", 86),
        ("ɜ", 87),
        ("ɟ", 90),
        ("ɡ", 92),
        ("ɥ", 99),
        ("ɨ", 101),
        ("ɪ", 102),
        ("ʝ", 103),
        ("ɯ", 110),
        ("ɰ", 111),
        ("ŋ", 112),
        ("ɳ", 113),
        ("ɲ", 114),
        ("ɴ", 115),
        ("ø", 116),
        ("ɸ", 118),
        ("θ", 119),
        ("œ", 120),
        ("ɹ", 123),
        ("ɾ", 125),
        ("ɻ", 126),
        ("ʁ", 128),
        ("ɽ", 129),
        ("ʂ", 130),
        ("ʃ", 131),
        ("ʈ", 132),
        ("ʧ", 133),
        ("ʊ", 135),
        ("ʋ", 136),
        ("ʌ", 138),
        ("ɣ", 139),
        ("ɤ", 140),
        ("χ", 142),
        ("ʎ", 143),
        ("ʒ", 147),
        ("ʔ", 148),
        ("ˈ", 156),
        ("ˌ", 157),
        ("ː", 158),
        ("ʰ", 162),
        ("ʲ", 164),
        ("↓", 169),
        ("→", 171),
        ("↗", 172),
        ("↘", 173),
        ("ᵻ", 177),
    ];
    for (s, id) in chars {
        if let Some(c) = s.chars().next() {
            m.insert(c, *id);
        }
    }
    m
}
