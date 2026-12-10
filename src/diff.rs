use crate::config::{Compare, Mode, OutputMode};
use crate::run::Outcome;
use std::fmt;

#[derive(Debug)]
pub enum Diff {
    Bytes {
        stream: &'static str,
        expected: Vec<u8>,
        got: Vec<u8>,
    },
    /// A stream differs in a way that needs words, not bytes (JSON lines).
    Stream {
        stream: &'static str,
        detail: String,
    },
    /// The `{output}` file differs; `detail` says how (pixel, size, missing file).
    Output { detail: String },
    Exit {
        expected: Option<i32>,
        got: Option<i32>,
        expected_timeout: bool,
        got_timeout: bool,
        expected_limit: bool,
        got_limit: bool,
    },
}

fn normalize(c: &Compare, data: &[u8]) -> Vec<u8> {
    let mut cur = data.to_vec();
    for r in &c.replace {
        if let Some(re) = &r.re {
            cur = re.replace_all(&cur, r.with.as_bytes()).into_owned();
        }
    }
    cur
}

pub fn compare(c: &Compare, expected: &Outcome, got: &Outcome) -> Vec<Diff> {
    let (expected, got) = if c.replace.is_empty() {
        (expected.clone(), got.clone())
    } else {
        let f = |o: &Outcome| Outcome {
            stdout: normalize(c, &o.stdout),
            stderr: normalize(c, &o.stderr),
            ..o.clone()
        };
        (f(expected), f(got))
    };
    let (expected, got) = (&expected, &got);
    let mut v = Vec::new();
    // Both programs ran away: how much each got to print before being stopped is a matter of
    // timing, not behaviour, so the streams are not compared.
    if expected.output_limit && got.output_limit {
        return v;
    }
    // The limit is a failure of its own, reported even when the exit code is ignored.
    if expected.output_limit != got.output_limit
        || (c.exit_code == Mode::Exact
            && (expected.exit_code != got.exit_code || expected.timed_out != got.timed_out))
    {
        v.push(Diff::Exit {
            expected: expected.exit_code,
            got: got.exit_code,
            expected_timeout: expected.timed_out,
            got_timeout: got.timed_out,
            expected_limit: expected.output_limit,
            got_limit: got.output_limit,
        });
    }
    if let Some(detail) = compare_output(c, expected, got) {
        v.push(Diff::Output { detail });
    }
    if c.stdout == Mode::Jsonl
        && let Some(detail) = jsonl_diff(&expected.stdout, &got.stdout, c.json_tolerance)
    {
        v.push(Diff::Stream {
            stream: "stdout",
            detail: format!("(JSON lines) {detail}"),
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

fn compare_output(c: &Compare, expected: &Outcome, got: &Outcome) -> Option<String> {
    if c.output == OutputMode::Ignore {
        return None;
    }
    match (&expected.output, &got.output) {
        (None, None) => None,
        (Some(_), None) => Some("original wrote the output file, rewrite did not".into()),
        (None, Some(_)) => Some("rewrite wrote the output file, original did not".into()),
        (Some(a), Some(b)) if a == b => None,
        (Some(a), Some(b)) => match c.output {
            // Same pixels in different encodings is a pass: that is the point of this mode.
            OutputMode::Image => image_diff(a, b, c.image_tolerance),
            OutputMode::Video => crate::video::diff(a, b, c.image_tolerance),
            OutputMode::Audio => crate::audio::diff(a, b, c.audio_tolerance),
            _ => Some(bytes_detail(a, b)),
        },
    }
}

fn bytes_detail(a: &[u8], b: &[u8]) -> String {
    format!(
        "first difference at byte {} (original {} bytes, rewrite {} bytes)",
        first_difference(a, b),
        a.len(),
        b.len()
    )
}

fn show8(p: [u16; 4]) -> String {
    format!("{:?}", p.map(|v| (u32::from(v) + 128) / 257))
}

fn gif_frames(data: &[u8]) -> Option<Vec<image::RgbaImage>> {
    use image::AnimationDecoder;
    if !data.starts_with(b"GIF8") {
        return None;
    }
    let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(data)).ok()?;
    let frames = dec.into_frames().collect_frames().ok()?;
    Some(frames.into_iter().map(|f| f.into_buffer()).collect())
}

fn encode_png(img: &image::RgbaImage) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)
        .expect("encoding a PNG into memory cannot fail");
    buf.into_inner()
}

/// Animated GIFs: same number of frames, then every frame compared as an image.
fn gif_diff(fa: &[image::RgbaImage], fb: &[image::RgbaImage], tol: u8) -> Option<String> {
    if fa.len() != fb.len() {
        return Some(format!(
            "frame count differs: original {}, rewrite {}",
            fa.len(),
            fb.len()
        ));
    }
    fa.iter().zip(fb).enumerate().find_map(|(i, (x, y))| {
        image_diff(&encode_png(x), &encode_png(y), tol)
            .map(|d| format!("frame {} of {}: {d}", i + 1, fa.len()))
    })
}

/// None when both decode to the same pixels (within `tol` per channel).
fn image_diff(a: &[u8], b: &[u8], tol: u8) -> Option<String> {
    // An animated (or broken) GIF must be matched by a GIF, never by its first frame alone.
    let animated = |d: &[u8]| d.starts_with(b"GIF8") && gif_frames(d).is_none_or(|f| f.len() > 1);
    if animated(a) || animated(b) {
        return match (gif_frames(a), gif_frames(b)) {
            (Some(fa), Some(fb)) => gif_diff(&fa, &fb, tol),
            _ => Some(
                "one output is an animated or unreadable GIF and the other is not a readable GIF"
                    .into(),
            ),
        };
    }
    let (ia, ib) = match (image::load_from_memory(a), image::load_from_memory(b)) {
        (Ok(x), Ok(y)) => (x.to_rgba16(), y.to_rgba16()),
        (Err(e), _) => return Some(format!("original output is not a readable image: {e}")),
        (_, Err(e)) => return Some(format!("rewrite output is not a readable image: {e}")),
    };
    if ia.dimensions() != ib.dimensions() {
        return Some(format!(
            "image size differs: original {}x{}, rewrite {}x{}",
            ia.width(),
            ia.height(),
            ib.width(),
            ib.height()
        ));
    }
    let w = ia.width();
    let tol16 = u16::from(tol) * 257; // tolerance is given on the 0-255 scale
    let (mut count, mut first, mut max_delta) = (0usize, None, 0u16);
    for (i, (pa, pb)) in ia.pixels().zip(ib.pixels()).enumerate() {
        // A fully transparent pixel has no colour: encoders disagree on what to store there.
        if pa.0[3] == 0 && pb.0[3] == 0 {
            continue;
        }
        let d =
            pa.0.iter()
                .zip(pb.0)
                .map(|(x, y)| x.abs_diff(y))
                .max()
                .unwrap_or(0);
        if d > tol16 {
            count += 1;
            max_delta = max_delta.max(d);
            if first.is_none() {
                first = Some((i as u32 % w, i as u32 / w, pa.0, pb.0));
            }
        }
    }
    let (x, y, pa, pb) = first?;
    Some(format!(
        "{count} of {} pixels differ (largest channel delta {:.1} of 255); first at x={x}, y={y}: original rgba{}, rewrite rgba{}",
        ia.width() * ia.height(),
        f32::from(max_delta) / 257.0,
        show8(pa),
        show8(pb)
    ))
}

/// One PNG: original | difference | rewrite. In the middle panel matching pixels are dimmed
/// and differing ones are solid red. None when the images cannot be decoded, differ in size,
/// or would make a picture too big to be useful.
pub fn visual_diff(a: &[u8], b: &[u8], tol: u8) -> Option<Vec<u8>> {
    if gif_frames(a).is_some_and(|f| f.len() > 1) || gif_frames(b).is_some_and(|f| f.len() > 1) {
        return None; // animated: the message names the frame instead
    }
    let (ia, ib) = (
        image::load_from_memory(a).ok()?.to_rgba16(),
        image::load_from_memory(b).ok()?.to_rgba16(),
    );
    let (w, h) = ia.dimensions();
    if (w, h) != ib.dimensions() || u64::from(w) * u64::from(h) > 4_000_000 {
        return None;
    }
    const GAP: u32 = 4;
    let mut out = image::RgbaImage::from_pixel(3 * w + 2 * GAP, h, image::Rgba([40, 40, 40, 255]));
    for y in 0..h {
        for x in 0..w {
            let (pa, pb) = (ia.get_pixel(x, y).0, ib.get_pixel(x, y).0);
            let d = (0..4).map(|i| pa[i].abs_diff(pb[i])).max().unwrap_or(0);
            let same = d <= u16::from(tol) * 257 || (pa[3] == 0 && pb[3] == 0);
            let mid = if same {
                let g = ((u32::from(pa[0]) + u32::from(pa[1]) + u32::from(pa[2])) / 3 / 257 / 4
                    + 100) as u8;
                [g, g, g, 255]
            } else {
                [255, 0, 0, 255]
            };
            out.put_pixel(x, y, image::Rgba(pa.map(|v| (v / 257) as u8)));
            out.put_pixel(x + w + GAP, y, image::Rgba(mid));
            out.put_pixel(
                x + 2 * (w + GAP),
                y,
                image::Rgba(pb.map(|v| (v / 257) as u8)),
            );
        }
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    out.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}

/// Compare two streams of JSON lines value by value. None when they match. Line structure is
/// strict: same number of lines, same final newline, same blank lines, same whitespace around
/// each value (so CRLF vs LF differs). Only what is inside a line is compared by value.
fn jsonl_diff(a: &[u8], b: &[u8], tol: f64) -> Option<String> {
    let (la, lb): (Vec<&[u8]>, Vec<&[u8]>) = (
        a.split(|&c| c == b'\n').collect(),
        b.split(|&c| c == b'\n').collect(),
    );
    let ws = |l: &[u8]| {
        (
            l.len() - l.trim_ascii_start().len(),
            l.len() - l.trim_ascii_end().len(),
        )
    };
    for (i, (x, y)) in la.iter().zip(&lb).enumerate() {
        let n = i + 1;
        if x == y {
            continue;
        }
        // When the streams have different lengths, the last piece of the shorter one is the
        // (empty) text after its final newline: report the count, not a bogus "not JSON".
        if la.len() != lb.len() && (n == la.len() || n == lb.len()) {
            break;
        }
        match (parse_line(x), parse_line(y)) {
            (Ok(vx), Ok(vy)) => {
                if let Some(d) = value_diff(&vx, &vy, tol, "$") {
                    return Some(format!("line {n}: {d}"));
                }
                if ws(x) != ws(y) {
                    return Some(format!("line {n}: whitespace around the value differs"));
                }
            }
            (Err(e), _) => {
                return Some(format!(
                    "line {n}: original line is not valid JSON ({e}): {}",
                    render(x)
                ));
            }
            (_, Err(e)) => {
                return Some(format!(
                    "line {n}: rewrite line is not valid JSON ({e}): {}",
                    render(y)
                ));
            }
        }
    }
    (la.len() != lb.len()).then(|| {
        format!(
            "original has {} lines, rewrite has {} (the first {} match)",
            la.len().saturating_sub(1),
            lb.len().saturating_sub(1),
            la.len().min(lb.len()).saturating_sub(1)
        )
    })
}

/// Validates that no object repeats a key. `serde_json::Value` silently keeps the last of
/// two equal keys, which would hide a real difference between the programs.
struct NoDup;

impl<'de> serde::Deserialize<'de> for NoDup {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{Error, MapAccess, SeqAccess, Visitor};
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = NoDup;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("any JSON value")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<NoDup, A::Error> {
                let mut seen = std::collections::HashSet::new();
                while let Some((k, _)) = m.next_entry::<String, NoDup>()? {
                    if !seen.insert(k.clone()) {
                        return Err(A::Error::custom(format!("duplicate key {k:?}")));
                    }
                }
                Ok(NoDup)
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<NoDup, A::Error> {
                while s.next_element::<NoDup>()?.is_some() {}
                Ok(NoDup)
            }
            fn visit_bool<E>(self, _: bool) -> Result<NoDup, E> {
                Ok(NoDup)
            }
            fn visit_unit<E>(self) -> Result<NoDup, E> {
                Ok(NoDup)
            }
            fn visit_str<E>(self, _: &str) -> Result<NoDup, E> {
                Ok(NoDup)
            }
            fn visit_i64<E>(self, _: i64) -> Result<NoDup, E> {
                Ok(NoDup)
            }
            fn visit_u64<E>(self, _: u64) -> Result<NoDup, E> {
                Ok(NoDup)
            }
            fn visit_f64<E>(self, _: f64) -> Result<NoDup, E> {
                Ok(NoDup)
            }
        }
        d.deserialize_any(V)
    }
}

fn parse_line(l: &[u8]) -> Result<serde_json::Value, serde_json::Error> {
    serde_json::from_slice::<NoDup>(l)?;
    serde_json::from_slice(l)
}

fn value_diff(
    a: &serde_json::Value,
    b: &serde_json::Value,
    tol: f64,
    path: &str,
) -> Option<String> {
    use serde_json::Value::*;
    match (a, b) {
        (Number(x), Number(y)) => {
            let (tx, ty) = (x.to_string(), y.to_string());
            if tx == ty {
                return None;
            }
            // Integers (no '.', 'e') are compared by their digits, exactly; as soon as either
            // side is written as a float, both are compared as f64 within the tolerance.
            let int = |t: &str| !t.contains(['.', 'e', 'E']);
            if !(int(&tx) && int(&ty)) {
                let (fx, fy) = (x.as_f64()?, y.as_f64()?);
                let same_sign = fx.is_sign_negative() == fy.is_sign_negative()
                    || fx == 0.0 && fy == 0.0 && tol > 0.0;
                if same_sign && (fx - fy).abs() <= tol * fx.abs().max(fy.abs()).max(1.0) {
                    return None;
                }
            }
            Some(format!("{path}: original {tx}, rewrite {ty}"))
        }
        (Array(x), Array(y)) => {
            if x.len() != y.len() {
                return Some(format!(
                    "{path}: array of {} elements, rewrite {}",
                    x.len(),
                    y.len()
                ));
            }
            x.iter()
                .zip(y)
                .enumerate()
                .find_map(|(i, (p, q))| value_diff(p, q, tol, &format!("{path}[{i}]")))
        }
        (Object(x), Object(y)) => {
            for (k, p) in x {
                match y.get(k) {
                    None => return Some(format!("{path}.{k}: missing in the rewrite")),
                    Some(q) => {
                        if let Some(d) = value_diff(p, q, tol, &format!("{path}.{k}")) {
                            return Some(d);
                        }
                    }
                }
            }
            y.keys()
                .find(|k| !x.contains_key(*k))
                .map(|k| format!("{path}.{k}: missing in the original"))
        }
        _ if a == b => None,
        _ => Some(format!("{path}: original {a}, rewrite {b}")),
    }
}

/// Index of the first differing byte (or the shorter length).
pub fn first_difference(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .zip(b)
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()))
}

fn exit_str(code: Option<i32>, timeout: bool, limit: bool) -> String {
    match (code, timeout) {
        _ if limit => "output limit exceeded".into(),
        (_, true) => "timeout".into(),
        (Some(c), _) => c.to_string(),
        (None, _) => "killed by signal".into(),
    }
}

/// Show bytes so that text stays readable and binary stays exact.
pub fn escape(bytes: &[u8]) -> String {
    render(bytes)
}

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
            Diff::Output { detail } => write!(f, "    output file  {detail}"),
            Diff::Stream { stream, detail } => write!(f, "    {stream:<12} {detail}"),
            Diff::Exit {
                expected,
                got,
                expected_timeout,
                got_timeout,
                expected_limit,
                got_limit,
            } => write!(
                f,
                "    exit code    original {}, rewrite {}",
                exit_str(*expected, *expected_timeout, *expected_limit),
                exit_str(*got, *got_timeout, *got_limit)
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
                // For line-oriented output (one line per step of an emulator, a simulation...)
                // the line number is the step where the two programs diverge.
                let prefix = &expected[..at.min(expected.len())];
                let line = prefix.iter().filter(|&&b| b == b'\n').count() + 1;
                let place = if line > 1 {
                    let col = at
                        - prefix
                            .iter()
                            .rposition(|&b| b == b'\n')
                            .map_or(0, |i| i + 1);
                    format!(" (line {line}, column {col})")
                } else {
                    String::new()
                };
                writeln!(
                    f,
                    "    {stream:<12} first difference at byte {at}{place} (original {} bytes, rewrite {} bytes)",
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
            output_limit: false,
            output: None,
        }
    }

    fn png(pixels: &[[u8; 4]], w: u32) -> Vec<u8> {
        let mut img = image::RgbaImage::new(w, pixels.len() as u32 / w);
        for (i, p) in pixels.iter().enumerate() {
            img.put_pixel(i as u32 % w, i as u32 / w, image::Rgba(*p));
        }
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn with_out(data: Vec<u8>) -> Outcome {
        Outcome {
            output: Some(data),
            ..o(b"", 0)
        }
    }

    #[test]
    fn image_one_pixel_is_located() {
        let c = Compare {
            output: OutputMode::Image,
            ..Compare::default()
        };
        let a = png(&[[1, 2, 3, 255]; 6], 3);
        let mut px = [[1, 2, 3, 255]; 6];
        px[4] = [1, 2, 9, 255];
        let b = png(&px, 3);
        let d = compare(&c, &with_out(a.clone()), &with_out(b.clone()));
        let s = d[0].to_string();
        assert!(s.contains("1 of 6 pixels") && s.contains("x=1, y=1"), "{s}");
        assert!(compare(&c, &with_out(a.clone()), &with_out(a.clone())).is_empty());
        // within tolerance: passes
        let t = Compare {
            image_tolerance: 6,
            audio_tolerance: 0.0,
            ..c
        };
        assert!(compare(&t, &with_out(a), &with_out(b)).is_empty());
    }

    #[test]
    fn visual_diff_has_three_panels() {
        let a = png(&[[1, 2, 3, 255]; 6], 3);
        let mut px = [[1, 2, 3, 255]; 6];
        px[4] = [200, 2, 3, 255];
        let b = png(&px, 3);
        let v = visual_diff(&a, &b, 0).unwrap();
        let img = image::load_from_memory(&v).unwrap().to_rgba8();
        assert_eq!(img.dimensions(), (3 * 3 + 8, 2));
        assert_eq!(img.get_pixel(3 + 4 + 1, 1).0, [255, 0, 0, 255]); // the differing pixel, middle panel
        assert!(visual_diff(&a, &png(&[[0; 4]; 2], 1), 0).is_none()); // size differs
    }

    #[test]
    fn replace_hides_only_what_is_named() {
        let c = Compare {
            replace: vec![crate::config::Replace {
                pattern: r"pid \d+".into(),
                with: "pid N".into(),
                re: regex::bytes::Regex::new(r"pid \d+").ok(),
            }],
            ..Compare::default()
        };
        assert!(compare(&c, &o(b"pid 12 ok", 0), &o(b"pid 7 ok", 0)).is_empty());
        assert_eq!(
            compare(&c, &o(b"pid 12 ok", 0), &o(b"pid 7 OK", 0)).len(),
            1
        );
    }

    #[test]
    fn gif_frames_are_compared_one_by_one() {
        use image::codecs::gif::GifEncoder;
        let gif = |colors: &[u8]| {
            let mut out = Vec::new();
            {
                let mut enc = GifEncoder::new(&mut out);
                for &c in colors {
                    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([c, 0, 0, 255]));
                    enc.encode_frame(image::Frame::new(img)).unwrap();
                }
            }
            out
        };
        let c = Compare {
            output: OutputMode::Image,
            ..Compare::default()
        };
        let a = gif(&[10, 100, 200]);
        assert!(compare(&c, &with_out(a.clone()), &with_out(a.clone())).is_empty());
        let d = compare(&c, &with_out(a.clone()), &with_out(gif(&[10, 100, 90])));
        assert!(d[0].to_string().contains("frame 3 of 3"), "{}", d[0]);
        let d = compare(
            &c,
            &with_out(a.clone()),
            &with_out(png(&[[10, 0, 0, 255]; 4], 2)),
        );
        assert!(
            d[0].to_string().contains("animated or unreadable GIF"),
            "{}",
            d[0]
        );
        let d = compare(&c, &with_out(a), &with_out(gif(&[10, 100])));
        assert!(
            d[0].to_string()
                .contains("frame count differs: original 3, rewrite 2")
        );
    }

    #[test]
    fn output_file_exact_and_missing() {
        let c = Compare::default();
        let d = compare(&c, &with_out(b"ab".to_vec()), &with_out(b"ac".to_vec()));
        assert!(d[0].to_string().contains("first difference at byte 1"));
        let d = compare(&c, &with_out(b"ab".to_vec()), &o(b"", 0));
        assert!(d[0].to_string().contains("did not"));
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
    fn the_line_of_the_first_difference_is_named() {
        let d = compare(
            &Compare::default(),
            &o(b"step 1\nstep 2\nstep 3\n", 0),
            &o(b"step 1\nstep 2\nstep X\n", 0),
        );
        let s = d[0].to_string();
        assert!(s.contains("line 3, column 5"), "{s}");
        // First line: no redundant location.
        let d = compare(&Compare::default(), &o(b"abc", 0), &o(b"abd", 0));
        assert!(!d[0].to_string().contains("line"), "{}", d[0]);
    }

    #[test]
    fn jsonl_compares_values_not_bytes() {
        let c = Compare {
            stdout: Mode::Jsonl,
            json_tolerance: 1e-6,
            ..Compare::default()
        };
        // Different spacing and key order, numbers within tolerance: a pass.
        let a = br#"{"t":1,"pos":[1.0,2.0]}
{"t":2,"pos":[1.5,2.5]}
"#;
        let b = br#"{"pos":[1.0000000001, 2.0], "t":1}
{"t":2,"pos":[1.5,2.5]}
"#;
        assert!(compare(&c, &o(a, 0), &o(b, 0)).is_empty());
        // The 2nd step diverges in one coordinate: it is named.
        let bad = br#"{"t":1,"pos":[1.0,2.0]}
{"t":2,"pos":[1.5,2.6]}
"#;
        let d = compare(&c, &o(a, 0), &o(bad, 0));
        assert!(
            d[0].to_string()
                .contains("line 2: $.pos[1]: original 2.5, rewrite 2.6"),
            "{}",
            d[0]
        );
        // Integers get no tolerance, and a missing step is reported.
        let d = compare(&c, &o(b"{\"n\":1}\n", 0), &o(b"{\"n\":2}\n", 0));
        assert!(d[0].to_string().contains("$.n"), "{}", d[0]);
        let d = compare(&c, &o(b"1\n2\n", 0), &o(b"1\n", 0));
        assert!(
            d[0].to_string().contains("2 lines, rewrite has 1"),
            "{}",
            d[0]
        );
        // Line structure is strict: CRLF, blank lines and a lost final newline are differences.
        let c0 = Compare {
            stdout: Mode::Jsonl,
            ..Compare::default()
        };
        for (x, y) in [
            (&b"{\"a\":1}\n"[..], &b"{\"a\":1}\r\n"[..]),
            (b"{\"a\":1}\n", b"{\"a\":1}"),
            (b"{\"a\":1}\n", b"{\"a\":1}\n\n"),
            (b"{\"a\":1}\n", b"  {\"a\":1}\n"),
            (
                b"{\"a\":12345678901234567890123}\n",
                b"{\"a\":12345678901234567890124}\n",
            ),
            (b"{\"a\":-0.0}\n", b"{\"a\":0.0}\n"),
        ] {
            assert!(
                !compare(&c0, &o(x, 0), &o(y, 0)).is_empty(),
                "{x:?} vs {y:?}"
            );
        }
        assert!(compare(&c0, &o(b"{\"a\":1}\n", 0), &o(b"{\"a\": 1.0}\n", 0)).is_empty());
        // A repeated key is not collapsed to its last value.
        let d = compare(&c0, &o(b"{\"a\":1,\"a\":2}\n", 0), &o(b"{\"a\":2}\n", 0));
        assert!(d[0].to_string().contains("duplicate key"), "{}", d[0]);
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
