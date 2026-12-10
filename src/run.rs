use crate::config::Program;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
#[cfg(unix)]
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
    /// The program printed (or wrote) more than `max_output_bytes` and was stopped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub output_limit: bool,
    /// Content of the `{output}` file; None when the program did not create it.
    #[serde(default, with = "b64_opt")]
    pub output: Option<Vec<u8>>,
}

/// Runs `p` on every input, `jobs` at a time, and returns the outcomes in input order.
/// Programs that write `{output}` share one scratch path (so that it prints the same every
/// time), so they always run one at a time.
pub fn run_all<T: Send>(
    p: &Program,
    inputs: &[(std::path::PathBuf, Option<String>)],
    cwd: &Path,
    jobs: usize,
    tick: impl Fn(usize, usize) + Sync,
    // Called on the worker as soon as case `i` finished, so big outcomes need not pile up.
    map: impl Fn(usize, Outcome) -> Result<T> + Sync,
) -> Result<Vec<T>> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let jobs = if p.run.contains("{output}") {
        1
    } else {
        // Each job is a process plus helper threads and pipes: bound it, whatever -j says.
        let cap = std::thread::available_parallelism().map_or(4, |n| n.get()) * 4;
        jobs.clamp(1, cap.min(inputs.len().max(1)))
    };
    let next = AtomicUsize::new(0);
    // Counting and ticking under one lock keeps the progress from going backwards.
    let done = std::sync::Mutex::new(0usize);
    let slots: Vec<std::sync::Mutex<Option<Result<T>>>> =
        inputs.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((input, variant)) = inputs.get(i) else {
                        break;
                    };
                    let r = run_variant(p, input, variant.as_deref(), cwd).and_then(|o| map(i, o));
                    let failed = r.is_err();
                    *slots[i].lock().unwrap() = Some(r);
                    let mut d = done.lock().unwrap();
                    *d += 1;
                    tick(*d, inputs.len());
                    if failed {
                        next.store(inputs.len(), Ordering::Relaxed); // stop handing out work
                    }
                }
            });
        }
    });
    let mut out = Vec::with_capacity(inputs.len());
    for slot in slots {
        match slot.into_inner().unwrap() {
            Some(r) => out.push(r?),
            None => anyhow::bail!("a run was skipped after an earlier error"),
        }
    }
    Ok(out)
}

/// Removes the output directory on every exit path, errors included.
struct TmpDir(std::path::PathBuf);

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Quote for POSIX sh.
#[cfg(test)]
pub fn sh_quote(s: &str) -> String {
    crate::config::Shell::Sh.quote(s)
}

#[cfg(test)]
pub fn run(p: &Program, input: &Path, cwd: &Path) -> Result<Outcome> {
    run_variant(p, input, None, cwd)
}

fn shell_command(shell: crate::config::Shell, cmd: &str) -> Command {
    use crate::config::Shell;
    match shell {
        Shell::Sh => {
            let mut c = Command::new("sh");
            c.arg("-c").arg(cmd);
            c
        }
        Shell::Powershell => {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-NonInteractive", "-Command", cmd]);
            c
        }
        Shell::Cmd => {
            let mut c = Command::new("cmd");
            // cmd does its own quote parsing: Rust's backslash escaping would break it.
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                c.arg("/D")
                    .arg("/S")
                    .raw_arg("/C")
                    .raw_arg(format!("\"{cmd}\""));
            }
            #[cfg(not(windows))]
            c.args(["/C", cmd]);
            c
        }
    }
}

pub fn run_variant(
    p: &Program,
    input: &Path,
    variant: Option<&str>,
    cwd: &Path,
) -> Result<Outcome> {
    // Deliberately not quoted: a variant is a piece of shell, like `-n -b`. It goes in first and
    // config validation forbids placeholders inside it.
    if p.shell == crate::config::Shell::Cmd {
        // cmd expands %VAR% even inside double quotes: refuse a path it would rewrite.
        for path in [input.to_string_lossy()] {
            if path.contains(['%', '!']) {
                bail!("{path}: shell = \"cmd\" cannot take a path containing % or !");
            }
        }
    }
    let mut cmd = p
        .run
        .replace("{variant}", variant.unwrap_or(""))
        .replace("{input}", &p.shell.quote(&input.to_string_lossy()));
    // One fixed, emptied directory per run: the path is the same on record and check, so a
    // program that prints it still compares equal. Programs that use {output} are always run one at a time by `run_all`.
    let out_dir = if cmd.contains("{output}") {
        let d = cwd.join(crate::store::DIR).join("tmp");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d)?;
        cmd = cmd.replace(
            "{output}",
            &p.shell.quote(&d.join(&p.output_name).to_string_lossy()),
        );
        Some(TmpDir(d))
    } else {
        None
    };
    // Read before spawning, so an error cannot leave a running child behind.
    let stdin_data = if p.stdin {
        Some(
            std::fs::read(input)
                .with_context(|| format!("cannot read case {}", input.display()))?,
        )
    } else {
        None
    };
    let mut command = shell_command(p.shell, &cmd);
    command
        .current_dir(cwd)
        .stdin(if p.stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    command.process_group(0); // so a timeout kills the whole tree, not just `sh`
    let mut child = command.spawn().with_context(|| {
        format!(
            "cannot start `{cmd}` (is the shell `{:?}` on the PATH?)",
            p.shell
        )
    })?;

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
    let limit = p.max_output_bytes.0;
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    // Read at most `limit` + 1 bytes: one extra byte proves the limit was exceeded.
    fn capped(
        mut pipe: impl Read + Send + 'static,
        limit: usize,
        over: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut v = Vec::new();
            let _ = (&mut pipe)
                .take((limit as u64).saturating_add(1))
                .read_to_end(&mut v);
            if v.len() > limit {
                v.truncate(limit);
                over.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            v
        })
    }
    let t_out = capped(child.stdout.take().unwrap(), limit, over.clone());
    let t_err = capped(child.stderr.take().unwrap(), limit, over.clone());

    let kill = |child: &mut std::process::Child| {
        #[cfg(unix)]
        // SAFETY: plain syscall; the pgid is the child's pid because of process_group(0).
        unsafe {
            libc::kill(-(child.id() as i32), libc::SIGKILL)
        };
        #[cfg(not(unix))]
        {
            // Windows: stop the whole tree (the shell and what it started), or a runaway
            // program keeps the pipes open and the read below never ends.
            let _ = Command::new("taskkill")
                .args(["/F", "/T", "/PID", &child.id().to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            let _ = child.kill();
        }
        let _ = child.wait();
    };
    let deadline = std::time::Instant::now() + Duration::from_millis(p.timeout_ms);
    let (mut exit_code, mut timed_out, mut output_limit) = loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let slice = left.min(Duration::from_millis(50));
        if let Some(status) = child.wait_timeout(slice)? {
            break (status.code(), false, false);
        }
        if over.load(std::sync::atomic::Ordering::Relaxed) {
            kill(&mut child);
            break (None, false, true);
        }
        if left.is_zero() {
            kill(&mut child);
            break (None, true, false);
        }
    };
    // Whatever the shell started and left behind must not keep the pipes (or the output file)
    // open: stop it before reading the results. ESRCH (nothing left) is harmless.
    #[cfg(unix)]
    // SAFETY: plain syscall; the pgid is the child's pid because of process_group(0).
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL)
    };
    if let Some(t) = stdin_thread {
        let _ = t.join();
    }
    let output = match &out_dir {
        Some(d) => {
            let f = d.0.join(&p.output_name);
            // Bounded read: the file may be growing, and a huge one must not fill memory.
            let mut v = Vec::new();
            let read = std::fs::File::open(&f).map(|file| {
                file.take((limit as u64).saturating_add(1))
                    .read_to_end(&mut v)
            });
            match read {
                Ok(Ok(_)) if v.len() > limit => {
                    output_limit = true;
                    None
                }
                Ok(Ok(_)) => Some(v),
                _ => None,
            }
        }
        None => None,
    };
    let stdout = t_out.join().unwrap_or_default();
    let stderr = t_err.join().unwrap_or_default();
    // Only now are both readers done, so the flag is final.
    output_limit |= over.load(std::sync::atomic::Ordering::Relaxed);
    if output_limit {
        // One canonical shape, whichever event came first.
        exit_code = None;
        timed_out = false;
    }
    Ok(Outcome {
        stdout,
        stderr,
        exit_code,
        timed_out,
        output_limit,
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
        assert_eq!(
            crate::config::Shell::Cmd.quote(r"C:\a b\c"),
            r#""C:\a b\c""#
        );
        assert_eq!(crate::config::Shell::Powershell.quote("it's"), "'it''s'");
    }

    fn prog(run: &str, stdin: bool, timeout_ms: u64) -> Program {
        Program {
            run: run.into(),
            stdin,
            timeout_ms,
            output_name: "out.bin".into(),
            max_output_bytes: crate::config::Size(1 << 20),
            shell: Default::default(),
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
    fn run_all_keeps_input_order_in_parallel() {
        let dir = std::env::temp_dir().join(format!("td-runall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let inputs: Vec<_> = (0..20)
            .map(|i| {
                let f = dir.join(format!("{i}.txt"));
                std::fs::write(&f, format!("case {i}")).unwrap();
                (f, None)
            })
            .collect();
        let outs = run_all(
            &prog("cat {input}", false, 5000),
            &inputs,
            &dir,
            6,
            |_, _| {},
            |_, o| Ok(o),
        )
        .unwrap();
        for (i, o) in outs.iter().enumerate() {
            assert_eq!(o.stdout, format!("case {i}").as_bytes());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_all_output_stays_sequential_and_errors_surface() {
        let dir = std::env::temp_dir().join(format!("td-runall2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let inputs: Vec<_> = (0..12)
            .map(|i| {
                let f = dir.join(format!("{i}.txt"));
                std::fs::write(&f, format!("v{i}")).unwrap();
                (f, None)
            })
            .collect();
        let p = prog("cat {input} > {output}; cat {output}", false, 5000);
        let outs = run_all(&p, &inputs, &dir, 8, |_, _| {}, |_, o| Ok(o)).unwrap();
        for (i, o) in outs.iter().enumerate() {
            assert_eq!(o.stdout, format!("v{i}").as_bytes());
            assert_eq!(o.output.as_deref(), Some(format!("v{i}").as_bytes()));
        }
        // An input that cannot be read as stdin makes `run` fail: the error comes back as is.
        let mut bad = inputs.clone();
        bad[5] = (dir.join("missing.txt"), None);
        let err = run_all(
            &prog("cat", true, 5000),
            &bad,
            &dir,
            4,
            |_, _| {},
            |_, o| Ok(o),
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("missing.txt"), "{err:#}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runaway_output_is_stopped() {
        let dir = std::env::temp_dir();
        let mut p = prog("yes", false, 20_000);
        p.max_output_bytes = crate::config::Size(10_000);
        let t = std::time::Instant::now();
        let o = run(&p, Path::new("/dev/null"), &dir).unwrap();
        assert!(o.output_limit && !o.timed_out, "{o:?}");
        assert_eq!(o.stdout.len(), 10_000);
        assert!(t.elapsed() < Duration::from_secs(5));
        // Below the limit nothing changes.
        let o = run(&prog("echo ok", false, 5000), Path::new("/dev/null"), &dir).unwrap();
        assert!(!o.output_limit);
    }

    #[test]
    fn old_recordings_hash_the_same() {
        // A recording made before `output_limit` existed must serialize without the field.
        let o = Outcome {
            stdout: vec![],
            stderr: vec![],
            exit_code: Some(0),
            timed_out: false,
            output_limit: false,
            output: None,
        };
        assert!(!serde_json::to_string(&o).unwrap().contains("output_limit"));
    }

    #[test]
    fn leftover_background_processes_do_not_hang_the_run() {
        let dir = std::env::temp_dir();
        let t = std::time::Instant::now();
        let o = run(
            &prog("echo done; sleep 30 &", false, 20_000),
            Path::new("/dev/null"),
            &dir,
        )
        .unwrap();
        assert_eq!(o.stdout, b"done\n");
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }

    #[test]
    fn timeout() {
        let dir = std::env::temp_dir();
        let o = run(&prog("sleep 5", false, 100), Path::new("/dev/null"), &dir).unwrap();
        assert!(o.timed_out);
        assert_eq!(o.exit_code, None);
    }
}
