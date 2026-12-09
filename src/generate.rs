//! Deterministic case generation. Same seed, same cases, on every machine.

use crate::config::{GenKind, Generate};

/// SplitMix64: tiny, fast, and stable across versions (unlike most RNG crates' default streams).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { self.next_u64() % n }
    }
}

pub fn generate(g: &Generate) -> Vec<Vec<u8>> {
    let mut rng = Rng::new(g.seed);
    let mut out = Vec::with_capacity(g.count);
    for i in 0..g.count {
        // Bias toward edge sizes: the first cases are empty, 1 byte, and max size.
        let len = match i {
            0 => 0,
            1 => 1,
            2 => g.max_size.0,
            _ if rng.below(4) == 0 => rng.below(17) as usize,
            _ => rng.below(g.max_size.0 as u64 + 1) as usize,
        };
        // Only the first case is empty for JSON: an empty file is not a document.
        let len = if g.kind == GenKind::Json && i > 0 {
            len.max(1)
        } else {
            len
        };
        out.push(match g.kind {
            GenKind::Bytes => bytes(&mut rng, len),
            GenKind::Lines => lines(&mut rng, len),
            GenKind::Json => json(&mut rng, len),
        });
    }
    out
}

fn bytes(rng: &mut Rng, len: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(len);
    while v.len() < len {
        v.extend_from_slice(&rng.next_u64().to_le_bytes());
    }
    v.truncate(len);
    v
}

fn lines(rng: &mut Rng, len: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(len);
    while v.len() < len {
        let r = rng.below(100);
        let c = match r {
            0..=7 => b'\n',
            8..=9 => b'\t',
            10..=19 => b' ',
            _ => b'!' + rng.below(94) as u8,
        };
        v.push(c);
    }
    // Usually end with a newline, sometimes not: that edge case catches many ports.
    if !v.is_empty() && rng.below(3) != 0 {
        *v.last_mut().unwrap() = b'\n';
    }
    v
}

fn json(rng: &mut Rng, len: usize) -> Vec<u8> {
    if len == 0 {
        return Vec::new();
    }
    let mut out = String::new();
    value(rng, 0, len, &mut out);
    if rng.below(4) == 0 {
        out.push('\n');
    }
    out.into_bytes()
}

/// Appends one value. `limit` is the target size of the whole document: containers keep
/// adding children until `out` gets close to it, so `max_size` is actually reached, and
/// leaves are short when little room is left. Sizes can overshoot by a few dozen bytes.
fn value(rng: &mut Rng, depth: u32, limit: usize, out: &mut String) {
    let room = limit.saturating_sub(out.len());
    // The root is a container whenever it fits, so large cases are large.
    let kind = if room < 8 {
        0
    } else if depth == 0 {
        5 + rng.below(3)
    } else if depth >= 5 {
        rng.below(5)
    } else {
        rng.below(8)
    };
    match kind {
        0 if room < 8 => out.push('0'),
        0 => out.push_str("null"),
        1 => out.push_str(if rng.below(2) == 0 { "true" } else { "false" }),
        2 => number(rng, out),
        3 | 4 => string(rng, out),
        5 | 6 => {
            out.push('[');
            let mut first = true;
            while out.len() + 4 < limit && (depth == 0 || rng.below(6) != 0) {
                if !first {
                    out.push(',');
                }
                first = false;
                value(rng, depth + 1, limit, out);
            }
            out.push(']');
        }
        _ => {
            out.push('{');
            let mut first = true;
            while out.len() + 6 < limit && (depth == 0 || rng.below(6) != 0) {
                if !first {
                    out.push(',');
                }
                first = false;
                string(rng, out);
                out.push(':');
                value(rng, depth + 1, limit, out);
            }
            out.push('}');
        }
    }
}

fn number(rng: &mut Rng, out: &mut String) {
    match rng.below(7) {
        0 => out.push_str(&(rng.below(20) as i64 - 5).to_string()),
        1 => out.push_str(&(rng.next_u64() >> 11).to_string()),
        2 => out.push_str(&format!("-{}", rng.next_u64() >> 11)),
        3 => out.push_str(&format!("{}.{}", rng.below(1000), rng.below(1000))),
        4 => out.push_str(&format!("{}e{}", rng.below(100), rng.below(40) as i64 - 20)),
        5 => out.push_str(&format!("1e{}", rng.below(320))),
        _ => out.push_str(&format!("0.{}", rng.next_u64() % 1_000_000_000_000_000)),
    }
}

fn string(rng: &mut Rng, out: &mut String) {
    out.push('"');
    for _ in 0..rng.below(12) {
        match rng.below(12) {
            0 => out.push_str("\\n"),
            1 => out.push_str("\\\""),
            2 => out.push_str("\\\\"),
            3 => out.push_str(&format!("\\u{:04x}", rng.below(0xD800))),
            4 => out.push(['é', 'ß', '漢', '😀', 'Ω'][rng.below(5) as usize]),
            _ => out.push((b'a' + rng.below(26) as u8) as char),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Size;

    #[test]
    fn deterministic() {
        let g = Generate {
            kind: GenKind::Bytes,
            count: 20,
            max_size: Size(300),
            seed: 7,
        };
        assert_eq!(generate(&g), generate(&g));
        let cases = generate(&g);
        assert_eq!(cases[0].len(), 0);
        assert_eq!(cases[1].len(), 1);
        assert_eq!(cases[2].len(), 300);
        assert!(cases.iter().all(|c| c.len() <= 300));
    }

    #[test]
    fn json_cases_are_valid_json() {
        let g = Generate {
            kind: GenKind::Json,
            count: 200,
            max_size: Size(2000),
            seed: 3,
        };
        let cases = generate(&g);
        assert!(cases[0].is_empty());
        assert!(cases[1..].iter().all(|c| !c.is_empty()));
        assert!(cases.iter().all(|c| c.len() <= 2000 + 120), "overshoot");
        assert!(
            cases[2].len() >= 1500,
            "the max-size case should be large: {}",
            cases[2].len()
        );
        // 1e309 and up is valid JSON but beyond f64, which serde_json refuses: clamp for the check.
        let big = regex::bytes::Regex::new(r"1e3[0-9]{2}").unwrap();
        for c in &cases[1..] {
            let c = big.replace_all(c, &b"1e300"[..]);
            serde_json::from_slice::<serde_json::Value>(&c)
                .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&c)));
        }
    }

    #[test]
    fn stable_stream() {
        // Guard against accidental RNG changes: recorded corpora must stay reproducible.
        let mut r = Rng::new(0);
        assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
    }
}
