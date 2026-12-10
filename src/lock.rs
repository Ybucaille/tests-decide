//! `tests-decide.lock`: makes the proof tamper-evident.
//! It pins the tool version, a hash of everything that defines what "identical" means
//! (`[original]`, `[cases]`, `[compare]`, never `[rewrite]`) and a hash of the recording.
//! `check` refuses to run when either changed since `record`, so a pass cannot be obtained by
//! editing the recording or loosening the comparison. Commit the lock next to the config.

use crate::store;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct Lock {
    pub tests_decide: String,
    pub config_sha256: String,
    pub recordings_sha256: String,
    pub cases: usize,
}

/// Hash of the sections that define the proof. `[rewrite]` is free to change: it is what you iterate on.
pub fn config_hash(config_text: &str) -> Result<String> {
    let mut v: toml::Table = toml::from_str(config_text).context("invalid config")?;
    v.remove("rewrite");
    // toml::Table is ordered by key, so the serialization is canonical.
    Ok(hex(&Sha256::digest(toml::to_string(&v)?.as_bytes())))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Canonical hash: case name, input hash, variant and what the original did. No absolute paths,
/// so the same recording hashes the same on every machine.
fn recordings_hash(root: &Path) -> Result<String> {
    let mut h = Sha256::new();
    for r in store::load(root)? {
        h.update(serde_json::to_vec(&(
            &r.case.name,
            &r.case.sha256,
            &r.case.variant,
            &r.outcome,
        ))?);
        h.update(b"\n");
    }
    Ok(hex(&h.finalize()))
}

/// For `record --locked`: fail if a lock exists and the proof-defining config changed.
pub fn check_unchanged_config(lock_path: &Path, config_text: &str) -> Result<()> {
    if let Ok(text) = std::fs::read_to_string(lock_path) {
        let lock: Lock = serde_json::from_str(&text)
            .with_context(|| format!("corrupt {}", lock_path.display()))?;
        if config_hash(config_text)? != lock.config_sha256 {
            bail!(
                "[original], [cases] or [compare] differ from {} and --locked forbids re-recording with a changed proof",
                lock_path.display()
            );
        }
    }
    Ok(())
}

pub fn write(root: &Path, lock_path: &Path, config_text: &str, cases: usize) -> Result<()> {
    let lock = Lock {
        tests_decide: env!("CARGO_PKG_VERSION").into(),
        config_sha256: config_hash(config_text)?,
        recordings_sha256: recordings_hash(root)?,
        cases,
    };
    std::fs::write(lock_path, serde_json::to_string_pretty(&lock)? + "\n")?;
    Ok(())
}

/// Err when the recording or the proof-defining config changed since `record`, or when there
/// is a recording but no lock (deleting the lock must not be a way around it).
pub fn verify(root: &Path, lock_path: &Path, config_text: &str) -> Result<()> {
    let name = lock_path.display();
    let Ok(text) = std::fs::read_to_string(lock_path) else {
        bail!("no {name}: run `tests-decide record` (and commit the lock) before `check`");
    };
    let lock: Lock = serde_json::from_str(&text).with_context(|| format!("corrupt {name}"))?;
    if recordings_hash(root)? != lock.recordings_sha256 {
        bail!(
            "{} no longer matches {name}: the recording was modified after `record`. Run `tests-decide record` again, never edit it",
            store::RECORDINGS
        );
    }
    if config_hash(config_text)? != lock.config_sha256 {
        bail!(
            "[original], [cases] or [compare] changed since `record` ({name}). Run `tests-decide record` again; only [rewrite] can change freely"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "[original]\nrun='a'\n[rewrite]\nrun='b'\n[cases]\ninputs='x'\n";

    #[test]
    fn rewrite_may_change_the_rest_may_not() {
        let h = config_hash(BASE).unwrap();
        assert_eq!(h, config_hash(&BASE.replace("run='b'", "run='c'")).unwrap());
        assert_ne!(h, config_hash(&BASE.replace("run='a'", "run='z'")).unwrap());
        assert_ne!(
            h,
            config_hash(&format!("{BASE}[compare]\nstdout='ignore'\n")).unwrap()
        );
    }
}
