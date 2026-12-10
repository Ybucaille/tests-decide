//! `output = "video"`: compare two video files frame by frame, through `ffmpeg`.
//!
//! Both files are decoded to a stream of PAM images (8-bit RGBA, every frame carries its own
//! width and height) and compared as they stream, two frames in memory at a time. Frame count,
//! frame size and pixels must match, pixels within `image_tolerance` per channel. Container,
//! codec, bit rate, timestamps, audio and metadata are not compared; samples deeper than 8 bits
//! are reduced to 8, and the first video stream is the one that counts.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The option that keeps every frame as is (no duplicated or dropped frames): `-fps_mode` needs
/// ffmpeg 5.1, older versions only know `-vsync`.
fn passthrough() -> Option<&'static [&'static str]> {
    static FLAG: OnceLock<Option<&'static [&'static str]>> = OnceLock::new();
    *FLAG.get_or_init(|| {
        [
            &["-fps_mode", "passthrough"][..],
            &["-vsync", "passthrough"][..],
        ]
        .into_iter()
        .find(|flag| {
            Command::new("ffmpeg")
                .args(["-v", "error", "-nostdin", "-f", "lavfi", "-i"])
                .arg("color=size=16x16:rate=1:duration=1")
                .args(*flag)
                .args(["-f", "null", "-"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    })
}

/// Is `ffmpeg` runnable, and does it accept the options this module needs?
pub fn available() -> bool {
    passthrough().is_some()
}

/// A scratch file removed on drop. Created exclusively, so a planted file or link is refused.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new(data: &[u8]) -> std::io::Result<Scratch> {
        use std::io::Write;
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "td-video-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)?;
        let s = Scratch(p);
        f.write_all(data)?;
        Ok(s)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A running decoder: PAM frames on stdout, its diagnostics in a scratch file.
struct Decoder {
    child: Child,
    out: std::process::ChildStdout,
    log: Scratch,
}

impl Decoder {
    fn start(video: &Path) -> Result<Decoder, String> {
        let log = Scratch::new(b"").map_err(|e| format!("cannot write a scratch file: {e}"))?;
        let stderr = std::fs::File::create(&log.0).map_err(|e| e.to_string())?;
        let mut child = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-noautorotate", "-i"])
            .arg(video)
            .args(["-map", "0:v:0", "-an", "-sn", "-dn"])
            .args(passthrough().unwrap_or(&[]))
            .args(["-pix_fmt", "rgba", "-c:v", "pam", "-f", "image2pipe", "-"])
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .map_err(|e| format!("cannot run ffmpeg: {e}"))?;
        let out = child.stdout.take().unwrap();
        Ok(Decoder { child, out, log })
    }

    /// The next frame as (width, height, rgba bytes); None at a clean end of the stream.
    fn frame(&mut self) -> Result<Option<(usize, usize, Vec<u8>)>, String> {
        let mut header = Vec::new();
        let mut byte = [0u8; 1];
        // "P7\nWIDTH w\nHEIGHT h\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
        while !header.ends_with(b"ENDHDR\n") {
            match self.out.read(&mut byte) {
                Ok(0) if header.is_empty() => return Ok(None),
                Ok(0) | Err(_) => return Err("the stream ended in the middle of a frame".into()),
                Ok(_) => header.push(byte[0]),
            }
            if header.len() > 512 {
                return Err("unreadable frame header".into());
            }
        }
        let text = String::from_utf8_lossy(&header);
        let field = |name: &str| -> Option<usize> {
            text.lines()
                .find_map(|l| l.strip_prefix(name)?.trim().parse().ok())
        };
        let (Some(w), Some(h)) = (field("WIDTH "), field("HEIGHT ")) else {
            return Err("unreadable frame header".into());
        };
        let mut data = vec![0u8; w * h * 4];
        self.out
            .read_exact(&mut data)
            .map_err(|_| "the stream ended in the middle of a frame".to_string())?;
        Ok(Some((w, h, data)))
    }

    /// After the last frame: did ffmpeg itself say it was happy?
    fn finish(mut self) -> Result<(), String> {
        let mut rest = Vec::new();
        let _ = self.out.read_to_end(&mut rest);
        let status = self.child.wait().map_err(|e| e.to_string())?;
        let log = std::fs::read_to_string(&self.log.0).unwrap_or_default();
        if status.success() && log.trim().is_empty() {
            return Ok(());
        }
        let log = log.trim();
        let log: String = log.chars().take(200).collect();
        Err(format!("ffmpeg reported a problem ({status}): {log}"))
    }

    fn abort(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// None when the videos match.
pub fn diff(a: &[u8], b: &[u8], tol: u8) -> Option<String> {
    let (fa, fb) = match (Scratch::new(a), Scratch::new(b)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(e), _) | (_, Err(e)) => return Some(format!("cannot write a scratch file: {e}")),
    };
    let mut da = match Decoder::start(&fa.0) {
        Ok(d) => d,
        Err(e) => return Some(e),
    };
    let mut db = match Decoder::start(&fb.0) {
        Ok(d) => d,
        Err(e) => {
            da.abort();
            return Some(e);
        }
    };
    let result = compare(&mut da, &mut db, tol);
    match result {
        Ok(()) => {
            // Both streams were read to the end: a decoder error must not look like an ending.
            let (ra, rb) = (da.finish(), db.finish());
            match (ra, rb) {
                (Err(e), _) => Some(format!("original output: {e}")),
                (_, Err(e)) => Some(format!("rewrite output: {e}")),
                _ => None,
            }
        }
        Err(msg) => {
            da.abort();
            db.abort();
            Some(msg)
        }
    }
}

fn compare(da: &mut Decoder, db: &mut Decoder, tol: u8) -> Result<(), String> {
    let (mut index, mut bad_frames) = (0usize, 0usize);
    let mut first: Option<String> = None;
    loop {
        let fa = da.frame().map_err(|e| format!("original output: {e}"))?;
        let fb = db.frame().map_err(|e| format!("rewrite output: {e}"))?;
        let first_is_longer = fa.is_some() && fb.is_none();
        let ((wa, ha, pa), (wb, hb, pb)) = match (fa, fb) {
            (None, None) => break,
            (Some(_), None) | (None, Some(_)) => {
                // Count what the longer one still has, to say by how many frames they differ.
                let (longer, who) = if first_is_longer {
                    (&mut *da, "original")
                } else {
                    (&mut *db, "rewrite")
                };
                let mut extra = 1usize;
                while matches!(longer.frame(), Ok(Some(_))) {
                    extra += 1;
                }
                return Err(format!(
                    "frame count differs: after frame {index} the {who} has {extra} more frame(s)"
                ));
            }
            (Some(x), Some(y)) => (x, y),
        };
        if (wa, ha) != (wb, hb) {
            return Err(format!(
                "frame {index}: size differs, original {wa}x{ha}, rewrite {wb}x{hb}"
            ));
        }
        if pa != pb
            && let Some(p) = pa.iter().zip(&pb).position(|(x, y)| x.abs_diff(*y) > tol)
        {
            bad_frames += 1;
            if first.is_none() {
                let px = p / 4;
                let delta = pa
                    .iter()
                    .zip(&pb)
                    .map(|(x, y)| x.abs_diff(*y))
                    .max()
                    .unwrap_or(0);
                first = Some(format!(
                    "frame {index}: first difference at x={}, y={} (original rgba{:?}, rewrite rgba{:?}; largest channel delta {delta} of 255)",
                    px % wa,
                    px / wa,
                    &pa[px * 4..px * 4 + 4],
                    &pb[px * 4..px * 4 + 4],
                ));
            }
        }
        index += 1;
    }
    match first {
        Some(f) => Err(format!("{bad_frames} of {index} frames differ; {f}")),
        None if index == 0 => Err("neither output has a decodable video frame".into()),
        None => Ok(()),
    }
}

/// A picture of the first frame that differs (original | difference | rewrite), for the report.
/// None when the videos match, the frames differ in size, or ffmpeg cannot decode them.
pub fn first_diff_png(a: &[u8], b: &[u8], tol: u8) -> Option<Vec<u8>> {
    let (fa, fb) = (Scratch::new(a).ok()?, Scratch::new(b).ok()?);
    let mut da = Decoder::start(&fa.0).ok()?;
    let mut db = match Decoder::start(&fb.0) {
        Ok(d) => d,
        Err(_) => {
            da.abort();
            return None;
        }
    };
    let found = loop {
        let (Ok(Some((wa, ha, pa))), Ok(Some((wb, hb, pb)))) = (da.frame(), db.frame()) else {
            break None;
        };
        if (wa, ha) != (wb, hb) || wa * ha > 4_000_000 {
            break None; // too big for a picture: visual_diff would refuse it
        }
        if pa.iter().zip(&pb).any(|(x, y)| x.abs_diff(*y) > tol) {
            break Some((wa as u32, ha as u32, pa, pb));
        }
    };
    da.abort();
    db.abort();
    let (w, h, pa, pb) = found?;
    let png = |p: Vec<u8>| {
        let img = image::RgbaImage::from_raw(w, h, p)?;
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).ok()?;
        Some(buf.into_inner())
    };
    crate::diff::visual_diff(&png(pa)?, &png(pb)?, tol)
}
