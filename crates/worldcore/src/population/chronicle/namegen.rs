//! Names for a civilization with the user's own naming (name list or style): distinct,
//! natural names for every settlement and region, never numbered and never near-duplicates
//! of each other (Dunmore / Dunmord / Dunmorora).
//!
//! Candidates, in order: the user's names, compounds of their heads and tails
//! (Ash|ford + Dun|more → Ashmore), and words from a letter chain trained on the user's
//! names blended with a built-in language. A candidate must be unused and must not look
//! like a name already given; only if a long search fails is the look-alike rule relaxed
//! (and then a sparing qualifier such as "Upper" is tried). Pure function of its inputs.

use std::collections::BTreeSet;

use crate::population::names::{self, Language};
use crate::rng::Key;

fn vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
}

fn lower(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Loose shape check for compounds (user names may hold clusters like "ndl").
fn shapely(w: &str) -> bool {
    let b = w.as_bytes();
    if b.len() < 4 || b.len() > 12 || !b.iter().any(|&c| vowel(c)) {
        return false;
    }
    let (mut c, mut v) = (0, 0);
    for i in 0..b.len() {
        if vowel(b[i]) {
            v += 1;
            c = 0;
        } else {
            c += 1;
            v = 0;
        }
        if c >= 4 || v >= 3 || (i >= 2 && b[i] == b[i - 1] && b[i] == b[i - 2]) {
            return false;
        }
    }
    true
}

fn levenshtein(a: &[u8], b: &[u8]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, &x) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &y) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(x != y))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Whether two names read as variants of each other.
pub fn look_alike(a: &str, b: &str) -> bool {
    let (a, b) = (lower(a), lower(b));
    if a == b {
        return true;
    }
    let (x, y) = (a.as_bytes(), b.as_bytes());
    let short = x.len().min(y.len());
    let prefix = x.iter().zip(y).take_while(|(p, q)| p == q).count();
    if prefix >= 5 || (prefix >= 4 && prefix * 10 >= short * 7) {
        return true;
    }
    levenshtein(x, y) * 4 <= short.max(4)
}

/// Splits a word into (head, tail) pairs at vowel→consonant boundaries.
fn splits(w: &str) -> Vec<(String, String)> {
    let b = w.as_bytes();
    let mut out = Vec::new();
    for p in 2..b.len().saturating_sub(1) {
        if vowel(b[p - 1]) && !vowel(b[p]) {
            out.push((w[..p].to_string(), w[p..].to_string()));
        }
    }
    out
}

pub struct NameGen {
    lang: Language,
    key: Key,
    given: Vec<String>,
    compounds: Vec<String>,
    /// Names given by this generator (look-alike checks).
    mine: Vec<String>,
}

const QUALIFIERS: [&str; 4] = ["Upper", "Nether", "High", "Little"];

impl NameGen {
    pub fn new(key: Key, style: u32, user: &[String]) -> Self {
        let given: Vec<String> = user
            .iter()
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty() && n.len() < 40)
            .collect();
        let lang = if given.is_empty() {
            Language::new(key, style)
        } else {
            Language::from_names(key, style, &given)
        };
        // Head/tail compounds of the user's words, in a seeded order.
        let words: Vec<String> = given
            .iter()
            .flat_map(|n| n.split_whitespace())
            .map(lower)
            .filter(|w| w.len() >= 4)
            .collect();
        let mut compounds: Vec<(u64, String)> = Vec::new();
        for (i, a) in words.iter().enumerate() {
            for (j, b) in words.iter().enumerate() {
                if i == j {
                    continue;
                }
                for (h, _) in splits(a) {
                    for (_, t) in splits(b) {
                        let w = format!("{h}{t}");
                        if shapely(&w) && !words.contains(&w) {
                            let order =
                                (key.unit(31, (i * 64 + j) as u64, w.len() as u64) * 1e9) as u64;
                            compounds.push((order, names::capitalize(&w)));
                        }
                    }
                }
            }
        }
        compounds.sort();
        let mut seen = BTreeSet::new();
        let compounds = compounds
            .into_iter()
            .map(|c| c.1)
            .filter(|c| seen.insert(c.clone()))
            .collect();
        Self {
            lang,
            key,
            given,
            compounds,
            mine: Vec::new(),
        }
    }

    fn fits(&self, n: &str, used: &BTreeSet<String>, strict: bool) -> bool {
        !used.contains(n) && (!strict || !self.mine.iter().any(|m| look_alike(m, n)))
    }

    fn take(&mut self, n: String, used: &mut BTreeSet<String>) -> String {
        used.insert(n.clone());
        self.mine.push(n.clone());
        n
    }

    /// A settlement name (`seed` = a stable per-settlement value).
    pub fn settlement(&mut self, seed: u64, used: &mut BTreeSet<String>) -> String {
        while !self.given.is_empty() {
            let n = self.given.remove(0);
            if !used.contains(&n) {
                return self.take(n, used);
            }
        }
        for strict in [true, false] {
            if let Some(i) = self
                .compounds
                .iter()
                .position(|c| self.fits(c, used, strict))
            {
                let n = self.compounds.remove(i);
                return self.take(n, used);
            }
            for k in 0..600u64 {
                let w = names::capitalize(&self.lang.place(seed ^ (k << 40) ^ 0x5E77));
                if self.fits(&w, used, strict) {
                    return self.take(w, used);
                }
            }
            if !strict {
                break;
            }
        }
        self.fallback(seed, used)
    }

    /// A region name built with the language's land suffix.
    pub fn region(&mut self, seed: u64, used: &mut BTreeSet<String>) -> String {
        for strict in [true, false] {
            for k in 0..600u64 {
                let stem = self.lang.place(0xA0_0000 ^ seed ^ (k << 40));
                let w = names::capitalize(&self.lang.land(&stem));
                if self.fits(&w, used, strict) {
                    return self.take(w, used);
                }
            }
        }
        self.fallback(seed, used)
    }

    /// Last resort (huge searches failed): a sparing qualifier, then two-word compounds.
    fn fallback(&mut self, seed: u64, used: &mut BTreeSet<String>) -> String {
        for k in 0..4096u64 {
            let base = names::capitalize(&self.lang.place(seed ^ (k << 32) ^ 0xFA11));
            let n = if k % 3 == 0 {
                let q = QUALIFIERS[(self.key.unit(37, seed, k) * 4.0) as usize % 4];
                format!("{q} {base}")
            } else {
                let tail = self.lang.word(seed ^ (k << 20) ^ 0x7A11, 3, 5);
                format!("{base}{tail}")
            };
            if !used.contains(&n) {
                return self.take(n, used);
            }
        }
        unreachable!("name space exhausted")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_alikes() {
        for (a, b) in [
            ("Dunmordora", "Dunmorora"),
            ("Dunmore", "Dunmord"),
            ("Dunmorear", "Dunmore"),
            ("Dunmorearora", "Dunmorora"),
        ] {
            assert!(look_alike(a, b), "{a} ~ {b}");
        }
        for (a, b) in [
            ("Ashford", "Ashmore"),
            ("Kingsbridge", "Coldharbour"),
            ("Elsana", "Elvar"),
        ] {
            assert!(!look_alike(a, b), "{a} !~ {b}");
        }
    }

    #[test]
    fn hundreds_of_distinct_names_from_five() {
        let user: Vec<String> = [
            "Ashford",
            "Brindlemere",
            "Coldharbour",
            "Dunmore",
            "Eastwick",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let mut g = NameGen::new(Key(7), 0, &user);
        let mut used = BTreeSet::new();
        let mut out = Vec::new();
        for i in 0..220u64 {
            out.push(g.settlement(i * 7919, &mut used));
        }
        for i in 0..20u64 {
            out.push(g.region(i, &mut used));
        }
        assert!(
            out.iter().all(|n| !n.chars().any(|c| c.is_ascii_digit())),
            "{out:?}"
        );
        let set: BTreeSet<_> = out.iter().collect();
        assert_eq!(set.len(), out.len());
        let mut close = 0;
        for i in 0..out.len() {
            for j in 0..i {
                if look_alike(&out[i], &out[j]) {
                    close += 1;
                }
            }
        }
        assert!(close <= out.len() / 20, "{close} look-alike pairs: {out:?}");
        assert_eq!(&out[..5], &user[..]);
    }
}
