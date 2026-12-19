//! Original Markov-chain name generators (SPEC §6.10 High/Extreme).
//!
//! Every root culture owns a [`Language`]: an order-2 letter Markov chain trained on a
//! pseudo-word corpus assembled from a small built-in syllable inventory (written for
//! Terraforge; no real-world place-name lists). Descendant cultures inherit their root's
//! chain plus an ordered list of [`SoundChange`]s, so names drift along the culture tree
//! (language-drift naming): the name of a place under culture `c` is the proto-name of the
//! root language passed through every sound change on the path root → `c`.

use serde::Serialize;

use crate::rng::Key;

/// Syllable "flavours". A language mixes two or three of them.
const FLAVOURS: [&[&str]; 8] = [
    // flowing
    &[
        "la", "le", "li", "lo", "ma", "mi", "na", "ne", "ri", "ra", "sa", "se", "va", "vi", "el",
        "al", "il", "ae", "ia", "io", "ul", "ena", "ira", "ola",
    ],
    // stony
    &[
        "kar", "gor", "dur", "bra", "dro", "gun", "tor", "kra", "thul", "mor", "bar", "rok", "hal",
        "dag", "vor", "zan", "gath", "bor", "rud", "kel", "dun", "tar", "ord", "gri",
    ],
    // sibilant
    &[
        "sha", "shi", "sel", "sor", "zi", "zar", "ess", "ash", "ish", "sen", "siv", "tsa", "sul",
        "sem", "has", "zeh", "sia", "nis", "ras", "osh", "ush", "isa", "sab", "sut",
    ],
    // open vowel
    &[
        "ao", "ka", "ko", "mu", "nu", "pa", "po", "ta", "to", "wa", "ha", "hu", "ki", "mo", "ne",
        "ru", "ya", "yo", "eo", "ua", "ai", "oa", "pe", "ti",
    ],
    // nasal
    &[
        "an", "en", "in", "on", "un", "nam", "nem", "mon", "min", "ung", "ang", "eng", "nor",
        "mar", "men", "num", "dan", "tan", "lan", "ran", "bin", "gan", "ond", "ama",
    ],
    // liquid-dental
    &[
        "tel", "tal", "dil", "del", "tir", "dar", "tre", "dri", "tho", "the", "eth", "ith", "ald",
        "eld", "ost", "est", "ard", "ird", "ten", "dor", "tin", "tol", "tav", "dev",
    ],
    // guttural-vowel
    &[
        "qua", "que", "qui", "khe", "kha", "gha", "oru", "ugo", "aga", "ego", "ika", "oka", "uku",
        "ghe", "xa", "xo", "xi", "keo", "aku", "ibo", "obu", "gua", "gui", "hra",
    ],
    // fricative
    &[
        "fe", "fi", "fa", "vel", "val", "vos", "fen", "fal", "wyn", "wel", "wen", "thi", "fro",
        "vri", "fyr", "hav", "hev", "hof", "afe", "efi", "ovi", "avu", "ive", "efa",
    ],
];

const PLACE_SUFFIXES: [&str; 16] = [
    "ar", "eth", "un", "ova", "ir", "esh", "amo", "ith", "ane", "os", "ul", "ek", "ia", "em", "or",
    "is",
];
const LAND_SUFFIXES: [&str; 8] = ["ia", "and", "esh", "ara", "un", "eth", "ora", "ica"];
const FOLK_SUFFIXES: [&str; 6] = ["i", "an", "ese", "ar", "en", "ites"];

const ALLOWED_ONSETS: [&str; 30] = [
    "br", "dr", "gr", "kr", "tr", "pr", "fr", "vr", "th", "sh", "ch", "kh", "gh", "st", "sk", "sl",
    "sn", "sm", "bl", "kl", "pl", "fl", "gl", "hr", "ts", "qu", "wy", "zh", "ph", "sv",
];
const ALLOWED_CODAS: [&str; 15] = [
    "nd", "nt", "rd", "rn", "rk", "st", "th", "sh", "ch", "ng", "rs", "ld", "lt", "sk", "rth",
];

const BOUNDARY: usize = 26;
const TOKENS: usize = 27;

fn is_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
}

/// Returns true for lowercase words that read as pronounceable names.
pub fn pronounceable(w: &str) -> bool {
    let b = w.as_bytes();
    if b.len() < 3 || b.len() > 12 || !b.iter().all(u8::is_ascii_lowercase) {
        return false;
    }
    if !b.iter().any(|&c| is_vowel(c)) {
        return false;
    }
    let mut cons = 0;
    let mut vow = 0;
    for (i, &c) in b.iter().enumerate() {
        if is_vowel(c) {
            vow += 1;
            cons = 0;
        } else {
            cons += 1;
            vow = 0;
        }
        // "rth" style clusters are allowed only at the end.
        if cons >= 3 && !(i + 1 == b.len() && w.ends_with("rth")) {
            return false;
        }
        if vow >= 3 {
            return false;
        }
        if i >= 2 && b[i] == b[i - 1] && b[i] == b[i - 2] {
            return false;
        }
    }
    if !is_vowel(b[0]) && !is_vowel(b[1]) && !ALLOWED_ONSETS.contains(&&w[..2]) {
        return false;
    }
    let n = b.len();
    is_vowel(b[n - 1]) || is_vowel(b[n - 2]) || ALLOWED_CODAS.iter().any(|c| w.ends_with(c))
}

pub fn capitalize(w: &str) -> String {
    let mut c = w.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}

/// An order-2 letter Markov chain plus a few naming conventions.
#[derive(Clone, Debug)]
pub struct Language {
    pub id: u32,
    key: Key,
    /// Transition counts `[prev2][prev1][next]` flattened; 26 = word boundary.
    counts: Vec<u32>,
    /// Row totals per `[prev2][prev1]`.
    totals: Vec<u32>,
    place_suffixes: Vec<&'static str>,
    land_suffix: &'static str,
    folk_suffix: &'static str,
    corpus: Vec<Vec<&'static str>>,
}

fn tok(b: u8) -> usize {
    (b - b'a') as usize
}

impl Language {
    /// Builds and trains the language of culture `id` from the population key.
    pub fn new(key: Key, id: u32) -> Self {
        let key = key.derive("language").child(u64::from(id));
        // Pick 2–3 flavours with weights and a random subset of their syllables.
        let nflav = 2 + (key.unit(1, 0, 0) * 2.0) as usize;
        let mut inventory: Vec<&'static str> = Vec::new();
        let mut used = [false; FLAVOURS.len()];
        let mut corpus = Vec::new();
        for f in 0..nflav {
            let mut pick = (key.unit(2, f as u64, 0) * FLAVOURS.len() as f64) as usize;
            while used[pick] {
                pick = (pick + 1) % FLAVOURS.len();
            }
            used[pick] = true;
            let weight = if f == 0 { 0.8 } else { 0.5 };
            let mut group = Vec::new();
            for (i, s) in FLAVOURS[pick].iter().enumerate() {
                if key.unit(3, pick as u64, i as u64) < weight {
                    group.push(*s);
                }
            }
            if group.len() < 4 {
                group.extend_from_slice(&FLAVOURS[pick][..4]);
            }
            corpus.push(group.clone());
            inventory.extend(group);
        }
        let mut place_suffixes = Vec::new();
        for i in 0..3u64 {
            let s = PLACE_SUFFIXES[(key.unit(4, i, 0) * PLACE_SUFFIXES.len() as f64) as usize];
            if !place_suffixes.contains(&s) {
                place_suffixes.push(s);
            }
        }
        let land_suffix = LAND_SUFFIXES[(key.unit(5, 0, 0) * LAND_SUFFIXES.len() as f64) as usize];
        let folk_suffix = FOLK_SUFFIXES[(key.unit(6, 0, 0) * FOLK_SUFFIXES.len() as f64) as usize];

        let mut lang = Language {
            id,
            key,
            counts: vec![0; TOKENS * TOKENS * TOKENS],
            totals: vec![0; TOKENS * TOKENS],
            place_suffixes,
            land_suffix,
            folk_suffix,
            corpus,
        };
        // Training corpus: 400 pseudo-words of 2–3 syllables (plus occasional suffix).
        let mut words = Vec::with_capacity(400);
        for w in 0..400u64 {
            let nsyl = 2 + usize::from(key.unit(7, w, 0) < 0.35);
            let mut word = String::new();
            for s in 0..nsyl {
                let r = key.unit(8, w, s as u64);
                word.push_str(inventory[(r * inventory.len() as f64) as usize]);
            }
            if key.unit(9, w, 0) < 0.3 {
                let sfx = lang.place_suffixes
                    [(key.unit(10, w, 0) * lang.place_suffixes.len() as f64) as usize];
                word.push_str(sfx);
            }
            if pronounceable(&word) {
                words.push(word);
            }
        }
        for w in &words {
            lang.train(w);
        }
        lang
    }

    /// A language whose letter chain is trained on user-supplied names (a civilization's
    /// own naming style), blended with the built-in language `id` for variety. Letters
    /// outside a–z are dropped; with fewer than three usable names the built-in language is
    /// used alone.
    pub fn from_names(key: Key, id: u32, names: &[String]) -> Self {
        let mut lang = Language::new(key, id);
        let words: Vec<String> = names
            .iter()
            .flat_map(|n| n.split_whitespace())
            .map(|w| {
                w.chars()
                    .filter(char::is_ascii_alphabetic)
                    .map(|c| c.to_ascii_lowercase())
                    .collect::<String>()
            })
            .filter(|w| w.len() >= 3)
            .collect();
        if words.len() >= 3 {
            // The user's names dominate (about twice the mass of the built-in corpus),
            // the built-in chain keeps the name space large enough for hundreds of
            // distinct names.
            let reps = (800 / words.len()).max(4);
            for _ in 0..reps {
                for w in &words {
                    lang.train(w);
                }
            }
        }
        lang
    }

    fn train(&mut self, w: &str) {
        let (mut a, mut b) = (BOUNDARY, BOUNDARY);
        for &c in w.as_bytes().iter() {
            let t = tok(c);
            self.counts[(a * TOKENS + b) * TOKENS + t] += 1;
            self.totals[a * TOKENS + b] += 1;
            a = b;
            b = t;
        }
        self.counts[(a * TOKENS + b) * TOKENS + BOUNDARY] += 1;
        self.totals[a * TOKENS + b] += 1;
    }

    fn sample(&self, seed: u64, attempt: u64) -> String {
        let (mut a, mut b) = (BOUNDARY, BOUNDARY);
        let mut out = String::new();
        for step in 0..14u64 {
            let row = a * TOKENS + b;
            let total = self.totals[row];
            if total == 0 {
                break;
            }
            let r = (self.key.unit(seed, attempt, step) * f64::from(total)) as u32;
            let mut acc = 0;
            let mut next = BOUNDARY;
            for t in 0..TOKENS {
                acc += self.counts[row * TOKENS + t];
                if r < acc {
                    next = t;
                    break;
                }
            }
            if next == BOUNDARY {
                break;
            }
            out.push((b'a' + next as u8) as char);
            a = b;
            b = next;
        }
        out
    }

    /// A deterministic lowercase word for `seed` with `min..=max` letters.
    pub fn word(&self, seed: u64, min: usize, max: usize) -> String {
        for attempt in 0..64 {
            let w = self.sample(seed, attempt);
            if w.len() >= min && w.len() <= max && pronounceable(&w) {
                return w;
            }
        }
        // Fallback: concatenate syllables directly from the corpus.
        let g = &self.corpus[0];
        for attempt in 0..32u64 {
            let mut w = String::new();
            for s in 0..3u64 {
                w.push_str(g[(self.key.unit(seed, 100 + attempt, s) * g.len() as f64) as usize]);
                if w.len() >= min {
                    break;
                }
            }
            if w.len() <= max && pronounceable(&w) {
                return w;
            }
        }
        "ana"
            .repeat(min.div_ceil(3))
            .chars()
            .take(max.max(3))
            .collect()
    }

    /// Place-name stem (settlement names).
    pub fn place(&self, seed: u64) -> String {
        let base = self.word(seed, 4, 8);
        if self.key.unit(seed, 900, 0) < 0.25 {
            let sfx = self.place_suffixes
                [(self.key.unit(seed, 901, 0) * self.place_suffixes.len() as f64) as usize];
            let w = format!("{base}{sfx}");
            if pronounceable(&w) {
                return w;
            }
        }
        base
    }

    /// Land / region name built from a stem.
    pub fn land(&self, stem: &str) -> String {
        join_suffix(stem, self.land_suffix)
    }

    /// Name of a people (culture) from a stem.
    pub fn folk(&self, stem: &str) -> String {
        join_suffix(stem, self.folk_suffix)
    }
}

fn join_suffix(stem: &str, sfx: &str) -> String {
    let mut s = stem.to_string();
    // Avoid vowel pile-ups: drop a final vowel when the suffix starts with one.
    if sfx.as_bytes().first().is_some_and(|&c| is_vowel(c))
        && s.as_bytes().last().is_some_and(|&c| is_vowel(c))
        && s.len() > 3
    {
        s.pop();
    }
    s.push_str(sfx);
    if pronounceable(&s) {
        s
    } else {
        stem.to_string()
    }
}

/// One sound change of a language drift step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum SoundChange {
    /// Replace everywhere.
    All(&'static str, &'static str),
    /// Replace at the start of a word.
    Initial(&'static str, &'static str),
    /// Replace at the end of a word.
    Final(&'static str, &'static str),
    /// Replace between two vowels (lenition).
    Intervocalic(&'static str, &'static str),
}

const CHANGES: [SoundChange; 30] = [
    SoundChange::All("k", "ch"),
    SoundChange::All("a", "e"),
    SoundChange::All("e", "i"),
    SoundChange::All("o", "u"),
    SoundChange::All("u", "o"),
    SoundChange::All("th", "t"),
    SoundChange::All("p", "f"),
    SoundChange::All("b", "v"),
    SoundChange::All("g", "gh"),
    SoundChange::All("s", "sh"),
    SoundChange::All("v", "w"),
    SoundChange::All("ar", "er"),
    SoundChange::All("or", "ur"),
    SoundChange::All("nd", "nn"),
    SoundChange::All("ll", "l"),
    SoundChange::All("ae", "e"),
    SoundChange::All("ia", "ya"),
    SoundChange::All("q", "k"),
    SoundChange::All("x", "s"),
    SoundChange::Initial("h", ""),
    SoundChange::Initial("s", "es"),
    SoundChange::Initial("k", "g"),
    SoundChange::Initial("v", "b"),
    SoundChange::Final("a", ""),
    SoundChange::Final("e", "a"),
    SoundChange::Final("n", "m"),
    SoundChange::Final("s", ""),
    SoundChange::Intervocalic("t", "d"),
    SoundChange::Intervocalic("k", "g"),
    SoundChange::Intervocalic("p", "b"),
];

impl SoundChange {
    pub fn apply(self, w: &str) -> String {
        match self {
            SoundChange::All(a, b) => w.replace(a, b),
            SoundChange::Initial(a, b) => match w.strip_prefix(a) {
                Some(rest) => format!("{b}{rest}"),
                None => w.to_string(),
            },
            SoundChange::Final(a, b) => match w.strip_suffix(a) {
                Some(rest) => format!("{rest}{b}"),
                None => w.to_string(),
            },
            SoundChange::Intervocalic(a, b) => {
                let bytes = w.as_bytes();
                let mut out = String::with_capacity(w.len() + 2);
                let mut i = 0;
                while i < bytes.len() {
                    if i > 0
                        && w[i..].starts_with(a)
                        && is_vowel(bytes[i - 1])
                        && bytes.get(i + a.len()).is_some_and(|&c| is_vowel(c))
                    {
                        out.push_str(b);
                        i += a.len();
                    } else {
                        out.push(bytes[i] as char);
                        i += 1;
                    }
                }
                out
            }
        }
    }

    /// Draws a sound change deterministically.
    pub fn draw(key: Key, a: u64, b: u64) -> SoundChange {
        CHANGES[(key.unit(a, b, 77) * CHANGES.len() as f64) as usize]
    }
}

/// Applies a chain of sound changes, skipping any that would make the word unpronounceable.
pub fn evolve(word: &str, changes: &[SoundChange]) -> String {
    let mut w = word.to_string();
    for ch in changes {
        let n = ch.apply(&w);
        if pronounceable(&n) {
            w = n;
        }
    }
    w
}

/// Kinds of map features the labeller can ask names for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum FeatureKind {
    River,
    Range,
    Sea,
    Ocean,
    Continent,
    Island,
    Lake,
    Desert,
    Bay,
    Region,
    Settlement,
}

impl FeatureKind {
    pub fn code(self) -> u64 {
        self as u64 + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_distinct_and_pronounceable() {
        let key = Key::from_seed("names");
        let a = Language::new(key, 0);
        let b = Language::new(key, 1);
        let wa: Vec<String> = (0..50).map(|i| a.place(i)).collect();
        let wb: Vec<String> = (0..50).map(|i| b.place(i)).collect();
        assert_ne!(wa, wb);
        for w in wa.iter().chain(&wb) {
            assert!(pronounceable(w), "{w}");
            assert!(w.len() >= 3 && w.len() <= 12, "{w}");
        }
        // Deterministic.
        let a2 = Language::new(key, 0);
        assert_eq!(wa, (0..50).map(|i| a2.place(i)).collect::<Vec<_>>());
    }

    #[test]
    fn sound_changes_keep_words_valid() {
        let key = Key::from_seed("drift");
        let lang = Language::new(key, 3);
        let changes: Vec<SoundChange> = (0..6).map(|i| SoundChange::draw(key, 1, i)).collect();
        for i in 0..40 {
            let w = evolve(&lang.place(i), &changes);
            assert!(pronounceable(&w), "{w}");
        }
        assert_eq!(SoundChange::Intervocalic("t", "d").apply("atata"), "adada");
        assert_eq!(SoundChange::Final("a", "").apply("mara"), "mar");
    }
}
