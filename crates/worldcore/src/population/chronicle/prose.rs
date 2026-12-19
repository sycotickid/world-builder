//! Phrasing helpers for the in-world historian voice: numbers and times in words and
//! deterministic choice among phrasings (the variation is a pure function of the seed and
//! the sentence's position, SPEC §4).

use crate::rng::Key;

const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

/// Integer in words below 100, digits with thousands separators above.
pub fn number(n: u64) -> String {
    match n {
        0..20 => ONES[n as usize].into(),
        20..100 => {
            let t = TENS[(n / 10) as usize];
            if n.is_multiple_of(10) {
                t.into()
            } else {
                format!("{t}-{}", ONES[(n % 10) as usize])
            }
        }
        _ => grouped(n),
    }
}

/// `12345` → `12,345`.
pub fn grouped(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A time before the present in words: "in our own day", "some three centuries ago",
/// "some twelve thousand years ago".
pub fn ago(kyr: f32) -> String {
    let centuries = (kyr * 10.0).round() as i64;
    if centuries <= 0 {
        return "in our own day".into();
    }
    if centuries == 1 {
        return "a century ago".into();
    }
    if centuries < 30 && centuries % 10 != 0 {
        return format!("some {} centuries ago", number(centuries as u64));
    }
    let k = kyr.round().max(1.0) as u64;
    if k == 1 {
        "a thousand years ago".into()
    } else {
        format!("some {} thousand years ago", number(k))
    }
}

/// A point in time for running text: "until our own day" / "until some … ago".
pub fn until(kyr: f32) -> String {
    if kyr < 0.05 {
        "until our own day".into()
    } else {
        format!("until {}", ago(kyr))
    }
}

/// A duration in words: "three centuries", "some four thousand years".
pub fn duration(kyr: f32) -> String {
    let centuries = (kyr * 10.0).round().max(1.0) as u64;
    if centuries == 1 {
        "a century".into()
    } else if centuries < 20 {
        format!("{} centuries", number(centuries))
    } else {
        format!(
            "some {} thousand years",
            number((kyr.round() as u64).max(2))
        )
    }
}

/// Head count in words: "a few hundred souls", "some 40 thousand souls", "2.4 million souls".
pub fn souls(p: f64) -> String {
    if p < 150.0 {
        "a handful of souls".into()
    } else if p < 1000.0 {
        "a few hundred souls".into()
    } else if p < 1e6 {
        let k = (p / 1e3).round() as u64;
        if k < 100 {
            format!("some {} thousand souls", number(k))
        } else {
            format!("some {} thousand souls", grouped(k))
        }
    } else if p < 1e9 {
        format!("{:.1} million souls", p / 1e6).replace(".0 ", " ")
    } else {
        format!("{:.2} billion souls", p / 1e9)
    }
}

/// Distance in words ("some 1,200 km").
pub fn km(d: f32) -> String {
    let r = if d >= 1000.0 {
        ((d / 100.0).round() * 100.0) as u64
    } else {
        ((d / 10.0).round() * 10.0) as u64
    };
    format!("some {} km", grouped(r.max(10)))
}

/// Deterministic phrasing choice for sentence `slot` of entity `idx`.
pub fn pick<'a>(key: Key, idx: u64, slot: u64, list: &[&'a str]) -> &'a str {
    list[(key.unit(idx, slot, 0xC4_801E) * list.len() as f64) as usize % list.len()]
}

/// Uppercases the first letter.
pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// "A, B and C".
pub fn list_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        _ => format!(
            "{} and {}",
            items[..items.len() - 1].join(", "),
            items[items.len() - 1]
        ),
    }
}

/// Ordinal in words: 1 → "first", 95 → "ninety-fifth", 112 → "one hundred and twelfth".
pub fn ordinal(n: u64) -> String {
    const SMALL: [&str; 20] = [
        "zeroth",
        "first",
        "second",
        "third",
        "fourth",
        "fifth",
        "sixth",
        "seventh",
        "eighth",
        "ninth",
        "tenth",
        "eleventh",
        "twelfth",
        "thirteenth",
        "fourteenth",
        "fifteenth",
        "sixteenth",
        "seventeenth",
        "eighteenth",
        "nineteenth",
    ];
    const TENTHS: [&str; 10] = [
        "",
        "",
        "twentieth",
        "thirtieth",
        "fortieth",
        "fiftieth",
        "sixtieth",
        "seventieth",
        "eightieth",
        "ninetieth",
    ];
    match n {
        0..20 => SMALL[n as usize].into(),
        20..100 if n.is_multiple_of(10) => TENTHS[(n / 10) as usize].into(),
        20..100 => format!("{}-{}", TENS[(n / 10) as usize], SMALL[(n % 10) as usize]),
        100..1000 => {
            let h = number(n / 100);
            if n.is_multiple_of(100) {
                format!("{h} hundredth")
            } else {
                format!("{h} hundred and {}", ordinal(n % 100))
            }
        }
        _ => format!("{}th", grouped(n)),
    }
}

/// Century before the present of a time (kyr BP): 9.45 → 95.
pub fn century(kyr: f32) -> u64 {
    (f64::from(kyr.max(0.0)) * 10.0).floor() as u64 + 1
}

/// "in the ninety-fifth century before the present", or a span of centuries.
pub fn in_centuries(from_kyr: f32, to_kyr: f32) -> String {
    let (a, b) = (century(from_kyr.max(to_kyr)), century(from_kyr.min(to_kyr)));
    if a == b {
        format!("in the {} century before the present", ordinal(a))
    } else {
        format!(
            "between the {} and the {} centuries before the present",
            ordinal(a),
            ordinal(b)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinals_and_centuries() {
        assert_eq!(ordinal(1), "first");
        assert_eq!(ordinal(20), "twentieth");
        assert_eq!(ordinal(95), "ninety-fifth");
        assert_eq!(ordinal(112), "one hundred and twelfth");
        assert_eq!(
            in_centuries(9.45, 9.41),
            "in the ninety-fifth century before the present"
        );
    }

    #[test]
    fn words() {
        assert_eq!(number(7), "seven");
        assert_eq!(number(42), "forty-two");
        assert_eq!(number(12345), "12,345");
        assert_eq!(ago(0.0), "in our own day");
        assert_eq!(ago(0.3), "some three centuries ago");
        assert_eq!(ago(12.2), "some twelve thousand years ago");
        assert_eq!(duration(0.4), "four centuries");
        assert_eq!(souls(2_400_000.0), "2.4 million souls");
        assert_eq!(
            list_and(&["a".into(), "b".into(), "c".into()]),
            "a, b and c"
        );
    }
}
