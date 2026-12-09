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
        out.push(match g.kind {
            GenKind::Bytes => bytes(&mut rng, len),
            GenKind::Lines => lines(&mut rng, len),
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
    fn stable_stream() {
        // Guard against accidental RNG changes: recorded corpora must stay reproducible.
        let mut r = Rng::new(0);
        assert_eq!(r.next_u64(), 0xE220_A839_7B1D_CDAF);
    }
}
