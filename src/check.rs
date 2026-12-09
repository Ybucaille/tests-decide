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

pub fn run_check(cfg: &Config, root: &Path, mut tick: impl FnMut(usize, usize)) -> Result<Report> {
    lock::verify(root, &cfg.lock_path, &cfg.raw)?;
    let recs = store::load(root)?;
    let _ = std::fs::remove_dir_all(root.join(store::DIR).join("diffs"));
    let total = recs.len();
    let mut differing = 0;
    let mut failures = Vec::new();
    for (i, r) in recs.iter().enumerate() {
        if store::sha256_file(&r.case.path)? != r.case.sha256 {
            bail!(
                "case {} changed since it was recorded; run `tests-decide record` again",
                r.case.path.display()
            );
        }
        let got = run::run(&cfg.rewrite, &r.case.path, root)?;
        let diffs = diff::compare(&cfg.compare, &r.outcome, &got);
        if !diffs.is_empty() {
            differing += 1;
            if failures.len() < MAX_KEPT {
                let mut lines: Vec<String> = diffs.iter().map(|d| d.to_string()).collect();
                if cfg.compare.output == OutputMode::Image
                    && diffs.iter().any(|d| matches!(d, diff::Diff::Output { .. }))
                    && let (Some(a), Some(b)) = (&r.outcome.output, &got.output)
                    && let Some(png) = diff::visual_diff(a, b, cfg.compare.image_tolerance)
                {
                    let dir = root.join(store::DIR).join("diffs");
                    let file = dir.join(format!("case-{i:05}.png"));
                    // A bonus file: failing to write it must not fail the check.
                    if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&file, png).is_ok() {
                        lines.push(format!(
                            "    visual diff  {} (original | difference | rewrite)",
                            file.strip_prefix(root).unwrap_or(&file).display()
                        ));
                    }
                }
                failures.push(Failure {
                    case: r.case.label(),
                    diffs: lines,
                });
            }
        }
        tick(i + 1, total);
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
        if m == Mode::Exact {
            v.push(name.to_string());
        }
    }
    let has_output = cfg.original.run.contains("{output}") || cfg.rewrite.run.contains("{output}");
    if has_output {
        match c.output {
            OutputMode::Exact => v.push("output file".into()),
            OutputMode::Image if c.image_tolerance == 0 => v.push("output image (pixels)".into()),
            OutputMode::Image => v.push(format!(
                "output image (pixels, tolerance {} per channel)",
                c.image_tolerance
            )),
            OutputMode::Ignore => {}
        }
    }
    if v.is_empty() {
        "nothing (every comparison is set to ignore)".into()
    } else if c.output == OutputMode::Image && has_output {
        v.join(", ")
    } else {
        format!("{}, byte for byte", v.join(", "))
    }
}
