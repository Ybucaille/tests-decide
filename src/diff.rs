use crate::config::{Compare, Mode};
use crate::run::Outcome;
use std::fmt;

#[derive(Debug)]
pub enum Diff {
    Bytes {
        stream: &'static str,
        expected: Vec<u8>,
        got: Vec<u8>,
    },
    Exit {
        expected: Option<i32>,
        got: Option<i32>,
        expected_timeout: bool,
        got_timeout: bool,
    },
}

pub fn compare(c: &Compare, expected: &Outcome, got: &Outcome) -> Vec<Diff> {
    let mut v = Vec::new();
    if c.exit_code == Mode::Exact
        && (expected.exit_code != got.exit_code || expected.timed_out != got.timed_out)
    {
        v.push(Diff::Exit {
            expected: expected.exit_code,
            got: got.exit_code,
            expected_timeout: expected.timed_out,
            got_timeout: got.timed_out,
        });
    }
    if c.stdout == Mode::Exact && expected.stdout != got.stdout {
        v.push(Diff::Bytes {
            stream: "stdout",
            expected: expected.stdout.clone(),
            got: got.stdout.clone(),
        });
    }
    if c.stderr == Mode::Exact && expected.stderr != got.stderr {
        v.push(Diff::Bytes {
            stream: "stderr",
            expected: expected.stderr.clone(),
            got: got.stderr.clone(),
        });
    }
    v
}

/// Index of the first differing byte (or the shorter length).
pub fn first_difference(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()))
}

fn exit_str(code: Option<i32>, timeout: bool) -> String {
    match (code, timeout) {
        (_, true) => "timeout".into(),
        (Some(c), _) => c.to_string(),
        (None, _) => "killed by signal".into(),
    }
}

/// Show bytes so that text stays readable and binary stays exact.
fn render(bytes: &[u8]) -> String {
    let mut s = String::new();
    for &b in bytes {
        match b {
            b'\n' => s.push_str("\\n"),
            b'\t' => s.push_str("\\t"),
            b'\\' => s.push_str("\\\\"),
            0x20..=0x7e => s.push(b as char),
            _ => s.push_str(&format!("\\x{b:02x}")),
        }
    }
    s
}

impl fmt::Display for Diff {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Diff::Exit {
                expected,
                got,
                expected_timeout,
                got_timeout,
            } => write!(
                f,
                "    exit code    original {}, rewrite {}",
                exit_str(*expected, *expected_timeout),
                exit_str(*got, *got_timeout)
            ),
            Diff::Bytes {
                stream,
                expected,
                got,
            } => {
                let at = first_difference(expected, got);
                let from = at.saturating_sub(24);
                let window = |v: &[u8]| {
                    let end = (at + 24).min(v.len());
                    let pre = if from > 0 { "…" } else { "" };
                    let post = if end < v.len() { "…" } else { "" };
                    format!("{pre}{}{post}", render(&v[from.min(v.len())..end]))
                };
                writeln!(
                    f,
                    "    {stream:<12} first difference at byte {at} (original {} bytes, rewrite {} bytes)",
                    expected.len(),
                    got.len()
                )?;
                writeln!(f, "      original  {}", window(expected))?;
                write!(f, "      rewrite   {}", window(got))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(out: &[u8], code: i32) -> Outcome {
        Outcome {
            stdout: out.to_vec(),
            stderr: vec![],
            exit_code: Some(code),
            timed_out: false,
        }
    }

    #[test]
    fn identical_means_no_diff() {
        assert!(compare(&Compare::default(), &o(b"a", 0), &o(b"a", 0)).is_empty());
    }

    #[test]
    fn one_byte_off_is_caught() {
        let d = compare(&Compare::default(), &o(b"hello\n", 0), &o(b"hello", 0));
        assert_eq!(d.len(), 1);
        assert!(d[0].to_string().contains("first difference at byte 5"));
    }

    #[test]
    fn exit_code_is_caught() {
        let d = compare(&Compare::default(), &o(b"", 0), &o(b"", 1));
        assert!(d[0].to_string().contains("original 0, rewrite 1"));
    }

    #[test]
    fn first_diff() {
        assert_eq!(first_difference(b"abc", b"abd"), 2);
        assert_eq!(first_difference(b"ab", b"abc"), 2);
        assert_eq!(first_difference(b"", b""), 0);
    }
}
