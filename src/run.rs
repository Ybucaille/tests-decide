use crate::config::Program;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Outcome {
    #[serde(with = "b64")]
    pub stdout: Vec<u8>,
    #[serde(with = "b64")]
    pub stderr: Vec<u8>,
    /// None when killed by a signal or by the timeout.
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub timed_out: bool,
    /// Content of the `{output}` file; None when the program did not create it.
    #[serde(default, with = "b64_opt")]
    pub output: Option<Vec<u8>>,
}

/// Removes the output directory on every exit path, errors included.
struct TmpDir(std::path::PathBuf);

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Quote for POSIX sh.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

pub fn run(p: &Program, input: &Path, cwd: &Path) -> Result<Outcome> {
    let mut cmd = p
        .run
        .replace("{input}", &sh_quote(&input.to_string_lossy()));
    // One fixed, emptied directory per run: the path is the same on record and check, so a
    // program that prints it still compares equal. Runs are sequential.
    let out_dir = if cmd.contains("{output}") {
        let d = cwd.join(crate::store::DIR).join("tmp");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d)?;
        cmd = cmd.replace(
            "{output}",
            &sh_quote(&d.join(&p.output_name).to_string_lossy()),
        );
        Some(TmpDir(d))
    } else {
        None
    };
    // Read before spawning, so an error cannot leave a running child behind.
    let stdin_data = if p.stdin {
        Some(std::fs::read(input)?)
    } else {
        None
    };
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(&cmd)
        .current_dir(cwd)
        .stdin(if p.stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0) // so a timeout kills the whole tree, not just `sh`
        .spawn()
        .with_context(|| format!("cannot start `{cmd}`"))?;

    // Feed stdin and drain pipes on threads so a chatty program cannot deadlock us.
    let stdin_thread = if p.stdin {
        let data = stdin_data.unwrap_or_default();
        let mut stdin = child.stdin.take().unwrap();
        Some(std::thread::spawn(move || {
            let _ = stdin.write_all(&data); // a program may legitimately not read all of it
        }))
    } else {
        None
    };
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let t_out = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out.read_to_end(&mut v);
        v
    });
    let t_err = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = err.read_to_end(&mut v);
        v
    });

    let (exit_code, timed_out) = match child.wait_timeout(Duration::from_millis(p.timeout_ms))? {
        Some(status) => (status.code(), false),
        None => {
            // SAFETY: plain syscall; the pgid is the child's pid because of process_group(0).
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
            let _ = child.wait();
            (None, true)
        }
    };
    if let Some(t) = stdin_thread {
        let _ = t.join();
    }
    let output = match &out_dir {
        Some(d) => std::fs::read(d.0.join(&p.output_name)).ok(),
        None => None,
    };
    Ok(Outcome {
        stdout: t_out.join().unwrap_or_default(),
        stderr: t_err.join().unwrap_or_default(),
        exit_code,
        timed_out,
        output,
    })
}

mod b64 {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(v))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        STANDARD.decode(s).map_err(serde::de::Error::custom)
    }
}

mod b64_opt {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(b) => s.serialize_str(&STANDARD.encode(b)),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        match Option::<String>::deserialize(d)? {
            Some(s) => STANDARD
                .decode(s)
                .map(Some)
                .map_err(serde::de::Error::custom),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(sh_quote("a b"), "'a b'");
        assert_eq!(sh_quote("it's"), r"'it'\''s'");
    }

    fn prog(run: &str, stdin: bool, timeout_ms: u64) -> Program {
        Program {
            run: run.into(),
            stdin,
            timeout_ms,
            output_name: "out.bin".into(),
        }
    }

    #[test]
    fn captures_everything() {
        let dir = std::env::temp_dir();
        let f = dir.join("td-run-test-in");
        std::fs::write(&f, b"hello").unwrap();
        let o = run(
            &prog("cat {input}; echo oops >&2; exit 3", false, 5000),
            &f,
            &dir,
        )
        .unwrap();
        assert_eq!(o.stdout, b"hello");
        assert_eq!(o.stderr, b"oops\n");
        assert_eq!(o.exit_code, Some(3));
        let o = run(&prog("tr a-z A-Z", true, 5000), &f, &dir).unwrap();
        assert_eq!(o.stdout, b"HELLO");
    }

    #[test]
    fn captures_output_file() {
        let dir = std::env::temp_dir().join("td-run-output-test");
        std::fs::create_dir_all(&dir).unwrap();
        let o = run(
            &prog("printf abc > {output}", false, 5000),
            Path::new("/dev/null"),
            &dir,
        )
        .unwrap();
        assert_eq!(o.output.as_deref(), Some(&b"abc"[..]));
        let o = run(
            &prog("true {output}", false, 5000),
            Path::new("/dev/null"),
            &dir,
        )
        .unwrap();
        assert_eq!(o.output, None);
    }

    #[test]
    fn timeout() {
        let dir = std::env::temp_dir();
        let o = run(&prog("sleep 5", false, 100), Path::new("/dev/null"), &dir).unwrap();
        assert!(o.timed_out);
        assert_eq!(o.exit_code, None);
    }
}
