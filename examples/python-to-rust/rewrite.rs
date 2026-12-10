// A Rust rewrite of original.py: the 3 most frequent words of stdin, `count word` per line.
// Words are runs of ASCII letters, compared case-insensitively; ties break alphabetically.
use std::collections::HashMap;
use std::io::Read;

fn main() {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input).unwrap();
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut word = String::new();
    for &b in input.iter().chain(std::iter::once(&b' ')) {
        if b.is_ascii_alphabetic() {
            word.push(b.to_ascii_lowercase() as char);
        } else if !word.is_empty() {
            *counts.entry(std::mem::take(&mut word)).or_default() += 1;
        }
    }
    let mut all: Vec<_> = counts.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for (w, n) in all.into_iter().take(3) {
        println!("{n} {w}");
    }
}
