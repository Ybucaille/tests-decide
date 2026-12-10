//! `output = "audio"`: compare two audio files sample by sample, through `ffmpeg`.
//!
//! Both files are decoded, with no resampling, to 64-bit float WAV streams and compared as they
//! stream. Sample rate, channel count, length and every sample must match, samples within
//! `audio_tolerance` (absolute, full scale is 1.0). Container, codec, bit rate, tags and video
//! are not compared; the first audio stream is the one that counts.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::video::Scratch;

/// Is `ffmpeg` runnable?
pub fn available() -> bool {
    Command::new("ffmpeg")
        .args(["-v", "error", "-version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

struct Decoder {
    child: Child,
    out: std::process::ChildStdout,
    log: Scratch,
    rate: u32,
    channels: usize,
}

fn take(out: &mut impl Read, n: usize) -> Option<Vec<u8>> {
    let mut v = vec![0u8; n];
    out.read_exact(&mut v).ok()?;
    Some(v)
}

impl Decoder {
    fn start(audio: &Path) -> Result<Decoder, String> {
        let log = Scratch::new(b"").map_err(|e| format!("cannot write a scratch file: {e}"))?;
        let stderr = std::fs::File::create(&log.0).map_err(|e| e.to_string())?;
        let mut child = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(audio)
            .args([
                "-map",
                "0:a:0",
                "-map_metadata",
                "-1",
                "-fflags",
                "+bitexact",
            ])
            .args(["-vn", "-sn", "-dn"])
            .args(["-c:a", "pcm_f64le", "-f", "wav", "-"])
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .map_err(|e| format!("cannot run ffmpeg: {e}"))?;
        let out = child.stdout.take().unwrap();
        let mut d = Decoder {
            child,
            out,
            log,
            rate: 0,
            channels: 0,
        };
        match d.header() {
            Some(()) => Ok(d),
            None => {
                let msg = d.problem();
                d.abort();
                Err(msg)
            }
        }
    }

    /// RIFF/WAVE header up to the start of the data chunk (a streamed WAV has no usable size).
    fn header(&mut self) -> Option<()> {
        let riff = take(&mut self.out, 12)?;
        if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
            return None;
        }
        loop {
            let h = take(&mut self.out, 8)?;
            let size = u32::from_le_bytes(h[4..8].try_into().ok()?) as usize;
            match &h[0..4] {
                b"data" => return (self.channels > 0 && self.rate > 0).then_some(()),
                b"fmt " if (16..=1024).contains(&size) => {
                    let f = take(&mut self.out, size + size % 2)?;
                    self.channels = usize::from(u16::from_le_bytes(f[2..4].try_into().ok()?));
                    self.rate = u32::from_le_bytes(f[4..8].try_into().ok()?);
                    if u16::from_le_bytes(f[14..16].try_into().ok()?) != 64 {
                        return None;
                    }
                }
                _ if size <= 1 << 20 => {
                    take(&mut self.out, size + size % 2)?;
                }
                _ => return None,
            }
        }
    }

    /// What ffmpeg said, or a generic line.
    fn problem(&mut self) -> String {
        // ffmpeg may be blocked writing into a pipe nobody reads: stop it before waiting.
        let _ = self.child.kill();
        let _ = self.child.wait();
        let log = std::fs::read_to_string(&self.log.0).unwrap_or_default();
        let log: String = log.trim().chars().take(200).collect();
        if log.is_empty() {
            "no decodable audio stream".into()
        } else {
            format!("ffmpeg reported a problem: {log}")
        }
    }

    /// Up to `n` samples; fewer only at the end of the stream. An error if a sample is cut.
    fn samples(&mut self, n: usize) -> Result<Vec<f64>, String> {
        let mut buf = vec![0u8; n * 8];
        let mut got = 0;
        while got < buf.len() {
            match self.out.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(k) => got += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        if got % (8 * self.channels) != 0 {
            return Err("the stream ended in the middle of a sample frame".into());
        }
        Ok(buf[..got]
            .chunks_exact(8)
            .map(|c| f64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]))
            .collect())
    }

    fn finish(mut self) -> Result<(), String> {
        let mut rest = Vec::new();
        let _ = self.out.read_to_end(&mut rest);
        let status = self.child.wait().map_err(|e| e.to_string())?;
        let log = std::fs::read_to_string(&self.log.0).unwrap_or_default();
        if status.success() && log.trim().is_empty() {
            return Ok(());
        }
        let log: String = log.trim().chars().take(200).collect();
        Err(format!("ffmpeg reported a problem ({status}): {log}"))
    }

    fn abort(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// None when the audio matches.
pub fn diff(a: &[u8], b: &[u8], tol: f64) -> Option<String> {
    let (fa, fb) = match (Scratch::new(a), Scratch::new(b)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(e), _) | (_, Err(e)) => return Some(format!("cannot write a scratch file: {e}")),
    };
    let mut da = match Decoder::start(&fa.0) {
        Ok(d) => d,
        Err(e) => return Some(format!("original output: {e}")),
    };
    let mut db = match Decoder::start(&fb.0) {
        Ok(d) => d,
        Err(e) => {
            da.abort();
            return Some(format!("rewrite output: {e}"));
        }
    };
    match compare(&mut da, &mut db, tol) {
        Ok(()) => match (da.finish(), db.finish()) {
            (Err(e), _) => Some(format!("original output: {e}")),
            (_, Err(e)) => Some(format!("rewrite output: {e}")),
            _ => None,
        },
        Err(msg) => {
            da.abort();
            db.abort();
            Some(msg)
        }
    }
}

fn compare(da: &mut Decoder, db: &mut Decoder, tol: f64) -> Result<(), String> {
    if (da.rate, da.channels) != (db.rate, db.channels) {
        return Err(format!(
            "format differs: original {} Hz, {} channel(s); rewrite {} Hz, {} channel(s)",
            da.rate, da.channels, db.rate, db.channels
        ));
    }
    let ch = da.channels;
    let chunk = ch * 4096;
    let (mut pos, mut bad) = (0usize, 0usize);
    let mut first: Option<String> = None;
    let mut worst = 0f64;
    loop {
        let sa = da
            .samples(chunk)
            .map_err(|e| format!("original output: {e}"))?;
        let sb = db
            .samples(chunk)
            .map_err(|e| format!("rewrite output: {e}"))?;
        let n = sa.len().min(sb.len());
        for i in 0..n {
            let (x, y) = (sa[i], sb[i]);
            let d = (x - y).abs();
            let same = x.to_bits() == y.to_bits() || d <= tol;
            if !same {
                bad += 1;
                worst = worst.max(if d.is_nan() { f64::INFINITY } else { d });
                if first.is_none() {
                    let at = pos + i;
                    first = Some(format!(
                        "first difference at frame {} (t={:.6}s), channel {}: original {x}, rewrite {y}",
                        at / ch,
                        (at / ch) as f64 / f64::from(da.rate),
                        at % ch
                    ));
                }
            }
        }
        if sa.len() != sb.len() {
            let (extra_a, extra_b) = (sa.len() - n, sb.len() - n);
            let (who, longer, mut extra) = if extra_a > 0 {
                ("original", &mut *da, extra_a)
            } else {
                ("rewrite", &mut *db, extra_b)
            };
            while let Ok(s) = longer.samples(chunk) {
                if s.is_empty() {
                    break;
                }
                extra += s.len();
            }
            return Err(format!(
                "length differs: after {} frame(s) the {who} has {} more",
                (pos + n) / ch,
                extra / ch
            ));
        }
        pos += n;
        if n == 0 {
            break;
        }
    }
    match first {
        Some(f) => Err(format!(
            "{bad} of {} samples differ (largest difference {worst}); {f}",
            pos
        )),
        None if pos == 0 => Err("neither output has any audio samples".into()),
        None => Ok(()),
    }
}
