//! The check itself, shared by the CLI and the MCP server.

use crate::config::{Config, Mode, OutputMode};
use crate::{diff, lock, run, store};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Failures kept in full in the report (the counts are always exact).
pub const MAX_KEPT: usize = 50;

#[derive(Debug, Serialize, Deserialize)]
pub struct Report {
    pub total: usize,
    pub identical: usize,
    pub differing: usize,
    /// What was compared, e.g. "stdout, stderr, exit code, byte for byte".
    pub compared: String,
    pub failures: Vec<Failure>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Failure {
    pub case: String,
    pub diffs: Vec<String>,
}

impl Report {
    pub fn passed(&self) -> bool {
        self.total > 0 && self.differing == 0
    }
}

pub const REPORT_FILE: &str = ".tests-decide/report.json";

pub fn run_check(
    cfg: &Config,
    root: &Path,
    tick: impl FnMut(usize, usize) + Send,
) -> Result<Report> {
    lock::verify(root, &cfg.lock_path, &cfg.raw)?;
    let recs = store::load(root)?;
    let _ = std::fs::remove_dir_all(root.join(store::DIR).join("diffs"));
    let total = recs.len();
    let mut differing = 0;
    let mut failures = Vec::new();
    let mut hashed = std::collections::HashSet::new();
    for r in &recs {
        match &r.case.variant {
            Some(v) if !cfg.cases.variants.contains(v) => {
                bail!("the recording uses the variant {v:?}, which is not in [cases].variants")
            }
            None if !cfg.cases.variants.is_empty() => {
                bail!("the recording has a case without a variant, but [cases].variants is set")
            }
            _ => {}
        }
        if hashed.insert(r.case.path.clone()) && store::sha256_file(&r.case.path)? != r.case.sha256
        {
            bail!(
                "case {} changed since it was recorded; run `tests-decide record` again",
                r.case.path.display()
            );
        }
    }
    let inputs: Vec<_> = recs
        .iter()
        .map(|r| (r.case.path.clone(), r.case.variant.clone()))
        .collect();
    let tick = std::sync::Mutex::new(tick);
    // Compare on the worker as each case finishes: only the (small) diff text is kept.
    let dir = root.join(store::DIR).join("diffs");
    let pngs = std::sync::atomic::AtomicUsize::new(0);
    let results = run::run_all(
        &cfg.rewrite,
        &inputs,
        root,
        cfg.jobs,
        |i, n| (tick.lock().unwrap())(i, n),
        |i, got| {
            let r = &recs[i];
            let diffs = diff::compare(&cfg.compare, &r.outcome, &got);
            if diffs.is_empty() {
                return Ok(None);
            }
            let mut lines: Vec<String> = diffs.iter().map(|d| d.to_string()).collect();
            // Cases finish in any order, so allow some spare images; extras are removed below.
            if matches!(cfg.compare.output, OutputMode::Image | OutputMode::Video)
                && diffs.iter().any(|d| match d {
                    // A video picture only exists when pixels differ, not when frames are missing.
                    diff::Diff::Output { detail } => {
                        cfg.compare.output == OutputMode::Image || detail.contains(" frames differ")
                    }
                    _ => false,
                })
                && pngs.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 4 * MAX_KEPT
                && let (Some(a), Some(b)) = (&r.outcome.output, &got.output)
                && let Some(png) = if cfg.compare.output == OutputMode::Video {
                    crate::video::first_diff_png(a, b, cfg.compare.image_tolerance)
                } else {
                    diff::visual_diff(a, b, cfg.compare.image_tolerance)
                }
            {
                let file = dir.join(format!("case-{i:05}.png"));
                // A bonus file: failing to write it must not fail the check.
                if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&file, png).is_ok() {
                    lines.push(format!(
                        "    visual diff  {} (original | difference | rewrite)",
                        file.strip_prefix(root).unwrap_or(&file).display()
                    ));
                }
            }
            Ok(Some(Failure {
                case: r.case.label(),
                diffs: lines,
            }))
        },
    )?;
    for f in results.into_iter().flatten() {
        differing += 1;
        if failures.len() < MAX_KEPT {
            failures.push(f);
        }
    }
    // Keep only the images that the report refers to.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let kept: String = failures
            .iter()
            .flat_map(|f| f.diffs.iter())
            .cloned()
            .collect();
        for e in entries.flatten() {
            if !kept.contains(&*e.file_name().to_string_lossy()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let report = Report {
        total,
        identical: total - differing,
        differing,
        compared: describe(cfg),
        failures,
    };
    std::fs::create_dir_all(root.join(store::DIR))?;
    std::fs::write(root.join(REPORT_FILE), serde_json::to_vec_pretty(&report)?)?;
    Ok(report)
}

pub fn describe(cfg: &Config) -> String {
    let c = &cfg.compare;
    let mut v = Vec::new();
    for (name, m) in [
        ("stdout", c.stdout),
        ("stderr", c.stderr),
        ("exit code", c.exit_code),
    ] {
        match m {
            Mode::Exact => v.push(name.to_string()),
            Mode::Jsonl if c.json_tolerance == 0.0 => {
                v.push(format!("{name} (JSON lines, value by value)"))
            }
            Mode::Jsonl => v.push(format!(
                "{name} (JSON lines, numbers within {})",
                c.json_tolerance
            )),
            Mode::Ignore => {}
        }
    }
    let has_output = cfg.original.run.contains("{output}") || cfg.rewrite.run.contains("{output}");
    if has_output {
        match c.output {
            OutputMode::Exact => v.push("output file".into()),
            OutputMode::Video if c.image_tolerance == 0 => {
                v.push("output video (every frame, pixel by pixel)".into())
            }
            OutputMode::Video => v.push(format!(
                "output video (every frame, tolerance {} per channel)",
                c.image_tolerance
            )),
            OutputMode::Image if c.image_tolerance == 0 => v.push("output image (pixels)".into()),
            OutputMode::Image => v.push(format!(
                "output image (pixels, tolerance {} per channel)",
                c.image_tolerance
            )),
            OutputMode::Audio if c.audio_tolerance == 0.0 => {
                v.push("output audio (every sample)".into())
            }
            OutputMode::Audio => v.push(format!(
                "output audio (every sample, tolerance {} of full scale)",
                c.audio_tolerance
            )),
            OutputMode::Ignore => {}
        }
    }
    if v.is_empty() {
        "nothing (every comparison is set to ignore)".into()
    } else if matches!(
        c.output,
        OutputMode::Image | OutputMode::Video | OutputMode::Audio
    ) && has_output
    {
        v.join(", ")
    } else {
        format!("{}, byte for byte", v.join(", "))
    }
}

#[derive(Debug, Serialize)]
pub struct Minimized {
    /// The smallest input found that still makes the rewrite differ from the original.
    pub path: String,
    pub bytes: usize,
    pub from_bytes: usize,
    /// The option set (`{variant}`) the failing case used, if any.
    pub variant: Option<String>,
    /// False when the run budget was used up: the input is smaller but not 1-minimal.
    pub minimal: bool,
    pub runs: usize,
    pub diffs: Vec<String>,
    /// Input shown with non-printable bytes escaped.
    pub input_escaped: String,
}

/// Shrinks a failing input with delta debugging. The original is run live on every candidate,
/// so the result is a real counterexample. When it finishes within the budget the result is
/// 1-minimal: no single byte can be removed any more (not necessarily the smallest possible).
/// `case` is the index of a recorded case; None picks the first one that differs from the
/// recording. `max_runs` counts every run of the rewrite; the original runs alongside it.
pub fn minimize(
    cfg: &Config,
    root: &Path,
    case: Option<usize>,
    max_runs: usize,
    min_bytes: usize,
) -> Result<Minimized> {
    lock::verify(root, &cfg.lock_path, &cfg.raw)?;
    let recs = store::load(root)?;
    let mut runs = 0usize;
    let start = match case {
        Some(i) => {
            let r = recs
                .get(i)
                .ok_or_else(|| anyhow::anyhow!("no case {i} (there are {})", recs.len()))?;
            if (r.case.len as usize) < min_bytes {
                bail!(
                    "case {i} has {} bytes, below --min-bytes {min_bytes}",
                    r.case.len
                );
            }
            r
        }
        None => {
            let mut found = None;
            for r in recs.iter().filter(|r| r.case.len as usize >= min_bytes) {
                let got =
                    run::run_variant(&cfg.rewrite, &r.case.path, r.case.variant.as_deref(), root)?;
                runs += 1;
                if !diff::compare(&cfg.compare, &r.outcome, &got).is_empty() {
                    found = Some(r);
                    break;
                }
                if runs >= max_runs {
                    break;
                }
            }
            found.ok_or_else(|| {
                anyhow::anyhow!("no recorded case differs within the budget: nothing to minimize")
            })?
        }
    };
    if store::sha256_file(&start.case.path)? != start.case.sha256 {
        bail!(
            "case {} changed since it was recorded; run `tests-decide record` again",
            start.case.path.display()
        );
    }
    let mut data = std::fs::read(&start.case.path)?;
    let from_bytes = data.len();
    // Scratch files live in an emptied directory that `inputs` globs never see.
    let scratch = TmpDir::new(root.join(store::DIR).join("scratch"))?;
    let cand = scratch.path().join("candidate.bin");
    let variant = start.case.variant.as_deref();
    let differs = |bytes: &[u8], runs: &mut usize| -> Result<Option<Vec<diff::Diff>>> {
        *runs += 1;
        std::fs::write(&cand, bytes)?;
        let a = run::run_variant(&cfg.original, &cand, variant, root)?;
        let b = run::run_variant(&cfg.rewrite, &cand, variant, root)?;
        let d = diff::compare(&cfg.compare, &a, &b);
        Ok(if d.is_empty() { None } else { Some(d) })
    };
    if differs(&data, &mut runs)?.is_none() {
        bail!(
            "case {} does not differ when re-run (is the original deterministic?)",
            start.case.label()
        );
    }
    let mut minimal = true;
    if min_bytes == 0 && !data.is_empty() && differs(&[], &mut runs)?.is_some() {
        data.clear();
    }
    let mut n = 2usize;
    'outer: while data.len() >= 2 {
        let chunk = data.len().div_ceil(n);
        let mut reduced = false;
        let mut i = 0;
        while i < data.len() {
            if runs >= max_runs {
                minimal = false;
                break 'outer;
            }
            let end = (i + chunk).min(data.len());
            let mut trial = data[..i].to_vec();
            trial.extend_from_slice(&data[end..]);
            if trial.len() >= min_bytes && differs(&trial, &mut runs)?.is_some() {
                data = trial;
                n = (n - 1).max(2);
                reduced = true;
            } else {
                i = end;
            }
        }
        if !reduced {
            if chunk == 1 {
                break;
            }
            n = (n * 2).min(data.len());
        }
    }
    // A single remaining byte may still be removable.
    if min_bytes == 0 && data.len() == 1 && minimal && differs(&[], &mut runs)?.is_some() {
        data.clear();
    }
    let dir = root.join(store::DIR).join("min");
    std::fs::create_dir_all(&dir)?;
    let out = dir.join("minimal.bin");
    std::fs::write(&out, &data)?;
    let diffs = differs(&data, &mut runs)?
        .unwrap_or_default()
        .iter()
        .map(|d| d.to_string())
        .collect();
    Ok(Minimized {
        path: out.strip_prefix(root).unwrap_or(&out).display().to_string(),
        bytes: data.len(),
        from_bytes,
        variant: start.case.variant.clone(),
        minimal,
        runs,
        diffs,
        input_escaped: diff::escape(&data),
    })
}

/// Directory emptied on creation and removed on drop, errors included.
struct TmpDir(std::path::PathBuf);

impl TmpDir {
    fn new(p: std::path::PathBuf) -> Result<Self> {
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p)?;
        Ok(TmpDir(p))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimize_finds_the_one_byte_that_matters() {
        let root = std::env::temp_dir().join(format!("td-min-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("corpus")).unwrap();
        std::fs::write(root.join("corpus/a.txt"), "hello world, no trouble here").unwrap();
        std::fs::write(
            root.join("corpus/b.txt"),
            "plenty of text before the Z and after it",
        )
        .unwrap();
        let toml = "[original]\nrun = \"cat {input}\"\n[rewrite]\nrun = \"cat {input}; if grep -q Z {input}; then echo; fi\"\n[cases]\ninputs = \"corpus/*.txt\"\n";
        std::fs::write(root.join("tests-decide.toml"), toml).unwrap();
        let (cfg, root) = crate::load(&root.join("tests-decide.toml")).unwrap();
        crate::record(&cfg, &root, false, true, |_, _, _| {}).unwrap();
        let m = minimize(&cfg, &root, None, 2000, 0).unwrap();
        assert_eq!(m.bytes, 1, "{m:?}");
        assert!(m.minimal);
        assert_eq!(std::fs::read(root.join(&m.path)).unwrap(), b"Z");
        // A budget that is too small must say so instead of claiming minimality.
        let m = minimize(&cfg, &root, None, 3, 0).unwrap();
        assert!(!m.minimal && m.bytes > 1, "{m:?}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
