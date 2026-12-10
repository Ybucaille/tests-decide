use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::path::Path;

pub const CONFIG_FILE: &str = "tests-decide.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub original: Program,
    pub rewrite: Program,
    #[serde(default)]
    pub cases: Cases,
    #[serde(default)]
    pub compare: Compare,
    /// The file as read, for the lockfile.
    #[serde(skip)]
    pub raw: String,
    /// How many cases run at once (`--jobs`). Not part of the proof, so not in the lock.
    #[serde(skip, default = "one")]
    pub jobs: usize,
    /// `<config name>.lock`, next to the config file.
    #[serde(skip)]
    pub lock_path: std::path::PathBuf,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    /// Shell command. `{input}` is replaced by the (quoted) path of the case file.
    pub run: String,
    /// Feed the case file on stdin.
    #[serde(default)]
    pub stdin: bool,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
    /// File name the program writes its result to. `{output}` in `run` is replaced by the
    /// path of a fresh, empty directory joined with this name. Defaults to "out.bin".
    #[serde(default = "default_output_name")]
    pub output_name: String,
    /// Stop a program that prints more than this on stdout or stderr (or writes a bigger
    /// `{output}` file), so one runaway case cannot exhaust memory. The case is recorded as
    /// "output limit exceeded" and must do the same on the rewrite. The original's value applies
    /// to both programs.
    #[serde(default = "default_max_output")]
    pub max_output_bytes: Size,
    /// Which shell runs `run`: "sh" (default, `sh -c`), "cmd" (`cmd /C`) or "powershell". The
    /// last two are for Windows programs; `{input}` and `{output}` are quoted for that shell.
    #[serde(default)]
    pub shell: Shell,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shell {
    #[default]
    Sh,
    Cmd,
    Powershell,
}

impl Shell {
    pub fn quote(self, s: &str) -> String {
        match self {
            Shell::Sh => format!("'{}'", s.replace('\'', r"'\''")),
            // Windows paths cannot contain a double quote.
            Shell::Cmd => format!("\"{s}\""),
            Shell::Powershell => format!(
                "'{}'",
                // PowerShell also treats the typographic single quotes as quotes.
                s.replace(['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'], "''")
            ),
        }
    }
}

fn default_max_output() -> Size {
    Size(64 * 1024 * 1024)
}

fn default_output_name() -> String {
    "out.bin".into()
}

fn one() -> usize {
    1
}

fn default_timeout() -> u64 {
    10_000
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cases {
    /// Glob of input files, relative to the config file.
    pub inputs: Option<String>,
    pub generate: Option<Generate>,
    /// Run every case once per entry, with `{variant}` replaced by it in `run`. Handy for
    /// options: `variants = ["-n", "-b", "-s"]` and `run = "cat {variant} {input}"`.
    #[serde(default)]
    pub variants: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Generate {
    pub kind: GenKind,
    pub count: usize,
    /// Max size in bytes; accepts "64KiB", "1MiB" or a plain number.
    #[serde(default = "default_max_size")]
    pub max_size: Size,
    #[serde(default)]
    pub seed: u64,
}

fn default_max_size() -> Size {
    Size(4096)
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum GenKind {
    /// Arbitrary bytes.
    Bytes,
    /// Printable ASCII lines, with some tabs, empty lines and a missing final newline sometimes.
    Lines,
    /// Valid JSON documents (nested arrays and objects, escapes, unicode, large and tiny
    /// numbers), about `max_size` bytes (it can overshoot by a few dozen). Only the first case is empty, which is not JSON.
    Json,
}

#[derive(Debug, Clone, Copy)]
pub struct Size(pub usize);

impl<'de> Deserialize<'de> for Size {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            N(usize),
            S(String),
        }
        match Raw::deserialize(d)? {
            Raw::N(n) => Ok(Size(n)),
            Raw::S(s) => parse_size(&s).map(Size).map_err(serde::de::Error::custom),
        }
    }
}

fn parse_size(s: &str) -> Result<usize> {
    let s = s.trim();
    let (num, mult) = if let Some(n) = s.strip_suffix("KiB") {
        (n, 1024)
    } else if let Some(n) = s.strip_suffix("MiB") {
        (n, 1024 * 1024)
    } else if let Some(n) = s.strip_suffix('B') {
        (n, 1)
    } else {
        (s, 1)
    };
    let n: usize = num
        .trim()
        .parse()
        .with_context(|| format!("bad size {s:?}"))?;
    Ok(n * mult)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compare {
    #[serde(default = "exact")]
    pub stdout: Mode,
    #[serde(default = "exact")]
    pub stderr: Mode,
    #[serde(default = "exact")]
    pub exit_code: Mode,
    /// The file written to `{output}`: exact | image | ignore.
    #[serde(default)]
    pub output: OutputMode,
    /// Rewrite text before comparing, for output that legitimately varies (timestamps, PIDs, temp
    /// paths). Applied to stdout and stderr of both programs, so it can only hide what you name.
    #[serde(default)]
    pub replace: Vec<Replace>,
    /// Only for `stdout = "jsonl"`: two numbers match when they differ by at most this much,
    /// absolute or relative to the larger one. Integers (no decimal point or exponent) must match
    /// digit for digit; if either side is written as a float, both are compared as f64. Default 0.
    #[serde(default)]
    pub json_tolerance: f64,
    /// Only for `output = "image"`: largest allowed difference per colour channel (0-255).
    #[serde(default)]
    pub image_tolerance: u8,
    /// Only for `output = "audio"`: largest allowed difference per sample, absolute, where full
    /// scale is 1.0 (0 to below 1). Default 0.
    #[serde(default)]
    pub audio_tolerance: f64,
}

impl Default for Compare {
    fn default() -> Self {
        Compare {
            stdout: Mode::Exact,
            stderr: Mode::Exact,
            exit_code: Mode::Exact,
            output: OutputMode::Exact,
            json_tolerance: 0.0,
            replace: Vec::new(),
            image_tolerance: 0,
            audio_tolerance: 0.0,
        }
    }
}

fn exact() -> Mode {
    Mode::Exact
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Exact,
    Ignore,
    /// stdout only: one JSON value per line, compared value by value with `json_tolerance`
    /// for numbers. For programs that print their state at every step.
    Jsonl,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replace {
    /// Regular expression (Rust regex syntax), matched on bytes.
    pub pattern: String,
    /// Replacement text; `$1` refers to the first group.
    /// Use `${1}` for a group and `$$` for a literal `$`.
    #[serde(default)]
    pub with: String,
    /// Compiled once when the config is loaded.
    #[serde(skip)]
    pub re: Option<regex::bytes::Regex>,
}

#[derive(Debug, Default, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum OutputMode {
    /// Same bytes (also: both absent, or both present).
    #[default]
    Exact,
    /// Decode both as images (PNG, BMP, GIF) and compare pixels; reports the first differing pixel.
    Image,
    /// Decode both as videos with ffmpeg and compare frame by frame (needs ffmpeg and ffprobe).
    Video,
    /// Decode both as audio with ffmpeg and compare sample by sample (needs ffmpeg).
    Audio,
    Ignore,
}

impl Config {
    pub fn load(path: &Path) -> Result<Config> {
        let text = std::fs::read_to_string(path).with_context(|| {
            format!(
                "cannot read {} (run `tests-decide init` first)",
                path.display()
            )
        })?;
        let mut cfg: Config =
            toml::from_str(&text).with_context(|| format!("invalid {}", path.display()))?;
        for r in &mut cfg.compare.replace {
            r.re = Some(
                regex::bytes::Regex::new(&r.pattern)
                    .with_context(|| format!("bad compare.replace pattern {:?}", r.pattern))?,
            );
        }
        let uses_variant =
            cfg.original.run.contains("{variant}") || cfg.rewrite.run.contains("{variant}");
        if uses_variant != !cfg.cases.variants.is_empty() {
            bail!(
                "`{{variant}}` in a command and [cases].variants go together: use both or neither"
            );
        }
        if !cfg.cases.variants.is_empty()
            && !(cfg.original.run.contains("{variant}") && cfg.rewrite.run.contains("{variant}"))
        {
            bail!("[cases].variants needs `{{variant}}` in both [original].run and [rewrite].run");
        }
        let mut seen = std::collections::HashSet::new();
        for v in &cfg.cases.variants {
            if ["{input}", "{output}", "{variant}"]
                .iter()
                .any(|t| v.contains(t))
            {
                bail!("variant {v:?} must not contain {{input}}, {{output}} or {{variant}}");
            }
            if !seen.insert(v) {
                bail!("variant {v:?} is listed twice");
            }
        }
        // One limit for both programs, or a truncated stream would differ for no reason.
        cfg.rewrite.max_output_bytes = cfg.original.max_output_bytes;
        if cfg.compare.stderr == Mode::Jsonl || cfg.compare.exit_code == Mode::Jsonl {
            bail!("\"jsonl\" only applies to compare.stdout");
        }
        if cfg.compare.json_tolerance != 0.0 && cfg.compare.stdout != Mode::Jsonl {
            bail!("compare.json_tolerance only applies with stdout = \"jsonl\"");
        }
        if !(0.0..1.0).contains(&cfg.compare.json_tolerance) {
            bail!("compare.json_tolerance must be a number from 0 to below 1");
        }
        cfg.raw = text;
        cfg.lock_path = path.with_extension("lock");
        if matches!(
            cfg.compare.output,
            OutputMode::Image | OutputMode::Video | OutputMode::Audio
        ) && !(cfg.original.run.contains("{output}") && cfg.rewrite.run.contains("{output}"))
        {
            bail!(
                "compare.output = \"image\", \"video\" or \"audio\" needs `{{output}}` in both [original].run and [rewrite].run"
            );
        }
        if cfg.compare.image_tolerance > 0
            && !matches!(cfg.compare.output, OutputMode::Image | OutputMode::Video)
        {
            bail!("compare.image_tolerance only applies with output = \"image\" or \"video\"");
        }
        if !(0.0..1.0).contains(&cfg.compare.audio_tolerance) {
            bail!("compare.audio_tolerance must be a number from 0 to below 1");
        }
        if cfg.compare.audio_tolerance > 0.0 && cfg.compare.output != OutputMode::Audio {
            bail!("compare.audio_tolerance only applies with output = \"audio\"");
        }
        if cfg.compare.output == OutputMode::Audio && !crate::audio::available() {
            bail!("compare.output = \"audio\" needs ffmpeg on the PATH");
        }
        if cfg.compare.output == OutputMode::Video && !crate::video::available() {
            bail!("compare.output = \"video\" needs ffmpeg and ffprobe on the PATH");
        }
        if cfg.cases.inputs.is_none() && cfg.cases.generate.is_none() {
            bail!("[cases] needs `inputs` and/or `generate`, otherwise there is nothing to prove");
        }
        Ok(cfg)
    }
}

pub const TEMPLATE: &str = r#"# tests-decide configuration.
# `{input}` is replaced by the path of each case file.

[original]
run = "cat {input}"
# stdin = true        # feed the case on stdin instead
# timeout_ms = 10000

[rewrite]
run = "./target/release/my-cat {input}"

[cases]
inputs = "corpus/**/*"
generate = { kind = "bytes", count = 500, max_size = "64KiB", seed = 42 }

[compare]
stdout = "exact"
stderr = "exact"
exit_code = "exact"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse_size("64KiB").unwrap(), 65536);
        assert_eq!(parse_size("1MiB").unwrap(), 1 << 20);
        assert_eq!(parse_size("12").unwrap(), 12);
    }

    #[test]
    fn template_parses() {
        let cfg: Config = toml::from_str(TEMPLATE).unwrap();
        assert_eq!(cfg.compare.stdout, Mode::Exact);
        assert_eq!(cfg.cases.generate.unwrap().max_size.0, 65536);
    }
}
