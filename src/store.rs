//! On-disk layout:
//!   .tests-decide/cases/gen-00042.bin   generated inputs (deterministic from the seed)
//!   .tests-decide/recordings.jsonl      one line per case: the input and what the original did

use crate::config::Config;
use crate::generate;
use crate::run::Outcome;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub const DIR: &str = ".tests-decide";
pub const RECORDINGS: &str = ".tests-decide/recordings.jsonl";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Case {
    /// Absolute path of the input file.
    pub path: PathBuf,
    /// Path as the user knows it (relative to the config file).
    pub name: String,
    pub sha256: String,
    pub len: u64,
    /// Text substituted for `{variant}` in the commands (one of `[cases].variants`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

impl Case {
    pub fn label(&self) -> String {
        let v = self
            .variant
            .as_ref()
            .map(|v| format!(" [{v}]"))
            .unwrap_or_default();
        format!(
            "{}{v}  ({} bytes, sha256 {}…)",
            self.name,
            self.len,
            &self.sha256[..12]
        )
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Recording {
    pub case: Case,
    pub outcome: Outcome,
}

pub fn sha256_file(p: &Path) -> Result<String> {
    let data = std::fs::read(p).with_context(|| format!("cannot read case {}", p.display()))?;
    Ok(hex(&Sha256::digest(&data)))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn materialize_cases(cfg: &Config, root: &Path) -> Result<Vec<Case>> {
    let mut cases = Vec::new();

    if let Some(pattern) = &cfg.cases.inputs {
        let full = root.join(pattern);
        let mut paths: Vec<PathBuf> = glob::glob(&full.to_string_lossy())
            .context("bad `inputs` glob")?
            .filter_map(|p| p.ok())
            .filter(|p| p.is_file())
            .filter(|p| !p.starts_with(root.join(DIR)))
            .collect();
        paths.sort();
        for p in paths {
            let name = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .into_owned();
            cases.push(case_for(p, name)?);
        }
    }

    if let Some(g) = &cfg.cases.generate {
        let dir = root.join(DIR).join("cases");
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        for (i, data) in generate::generate(g).into_iter().enumerate() {
            let p = dir.join(format!("gen-{i:05}.bin"));
            std::fs::write(&p, &data)?;
            cases.push(case_for(p, format!("generated #{i} (seed {})", g.seed))?);
        }
    }
    // Every input is run once per variant: `-n`, `-b`, `-s`... in one config.
    if !cfg.cases.variants.is_empty() {
        cases = cases
            .into_iter()
            .flat_map(|c| {
                cfg.cases.variants.iter().map(move |v| Case {
                    variant: Some(v.clone()),
                    ..c.clone()
                })
            })
            .collect();
    }
    Ok(cases)
}

fn case_for(path: PathBuf, name: String) -> Result<Case> {
    let sha256 = sha256_file(&path)?;
    let len = std::fs::metadata(&path)?.len();
    Ok(Case {
        path,
        name,
        sha256,
        len,
        variant: None,
    })
}

#[derive(Serialize)]
struct RecordingRef<'a> {
    case: &'a Case,
    outcome: &'a Outcome,
}

pub fn save(root: &Path, recs: &[Recording]) -> Result<()> {
    std::fs::create_dir_all(root.join(DIR))?;
    let tmp = root.join(DIR).join("recordings.jsonl.tmp");
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        for r in recs {
            // Paths are stored relative to the config directory, so a recording is portable.
            let mut case = r.case.clone();
            // A path that climbs out of the directory (`../data/x`) would break once the
            // directory is moved, so only paths that stay inside are made relative.
            if let Ok(rel) = case.path.strip_prefix(root)
                && !rel
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                case.path = rel.to_path_buf();
            }
            serde_json::to_writer(
                &mut f,
                &RecordingRef {
                    case: &case,
                    outcome: &r.outcome,
                },
            )?;
            f.write_all(b"\n")?;
        }
        f.flush()?;
    }
    std::fs::rename(tmp, root.join(RECORDINGS))?;
    Ok(())
}

pub fn load(root: &Path) -> Result<Vec<Recording>> {
    let p = root.join(RECORDINGS);
    let f = std::fs::File::open(&p).with_context(|| {
        format!(
            "no recording at {} (run `tests-decide record` first)",
            p.display()
        )
    })?;
    let mut out = Vec::new();
    for (n, line) in std::io::BufReader::new(f).lines().enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let mut rec: Recording = serde_json::from_str(&line)
            .with_context(|| format!("{}:{}: corrupt recording", p.display(), n + 1))?;
        if rec.case.path.is_relative() {
            rec.case.path = root.join(&rec.case.path);
        }
        out.push(rec);
    }
    Ok(out)
}
