//! End-to-end tests: run the real binary on tiny proofs.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_tests-decide")
}

struct Proof {
    dir: PathBuf,
}

impl Proof {
    fn new(name: &str, rewrite: &str, extra: &str) -> Proof {
        let dir = std::env::temp_dir().join(format!("td-e2e-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let toml = format!(
            "[original]\nrun = \"cat {{input}}\"\n[rewrite]\nrun = \"{rewrite}\"\n[cases]\ngenerate = {{ kind = \"lines\", count = 40, max_size = 300, seed = 5 }}\n{extra}"
        );
        std::fs::write(dir.join("tests-decide.toml"), toml).unwrap();
        Proof { dir }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(bin())
            .args(args)
            .current_dir(&self.dir)
            .output()
            .unwrap()
    }

    fn code(&self, args: &[&str]) -> i32 {
        self.run(args).status.code().unwrap()
    }

    fn path(&self, p: &str) -> PathBuf {
        self.dir.join(p)
    }
}

impl Drop for Proof {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn identical_rewrite_passes_and_gets_a_green_badge() {
    let p = Proof::new("pass", "cat {input}", "");
    assert_eq!(p.code(&["record"]), 0);
    let out = p.run(&["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("✓"), "{}", text(&out));
    assert_eq!(p.code(&["badge", "--out", "b.svg"]), 0);
    let svg = std::fs::read_to_string(p.path("b.svg")).unwrap();
    assert!(svg.contains("40/40 identical"), "{svg}");
}

#[test]
fn differing_rewrite_fails_with_json_report_and_minimal_case() {
    let p = Proof::new(
        "fail",
        "cat {input}; if grep -q '!' {input}; then echo; fi",
        "",
    );
    assert_eq!(p.code(&["record"]), 0);
    assert_eq!(p.code(&["check"]), 1);
    let out = p.run(&["check", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["total"], 40);
    assert!(v["differing"].as_u64().unwrap() > 0);
    let m = p.run(&["minimize"]);
    assert_eq!(m.status.code(), Some(0), "{}", text(&m));
    assert!(
        text(&m).contains("minimal failing input: 1 bytes"),
        "{}",
        text(&m)
    );
    assert_eq!(
        std::fs::read(p.path(".tests-decide/min/minimal.bin")).unwrap(),
        b"!"
    );
    assert_eq!(p.code(&["badge"]), 0);
}

#[test]
fn missing_rewrite_counts_as_differing_not_as_an_error() {
    let p = Proof::new("missing", "./does-not-exist {input}", "");
    assert_eq!(p.code(&["record"]), 0);
    assert_eq!(p.code(&["check"]), 1);
}

#[test]
fn editing_the_recording_or_the_comparison_is_refused() {
    let p = Proof::new("lock", "cat {input}", "");
    assert_eq!(p.code(&["record"]), 0);
    // Loosen the comparison after the fact.
    let toml = std::fs::read_to_string(p.path("tests-decide.toml")).unwrap();
    std::fs::write(
        p.path("tests-decide.toml"),
        format!("{toml}[compare]\nstdout = \"ignore\"\n"),
    )
    .unwrap();
    assert_eq!(p.code(&["check"]), 2);
    assert_eq!(p.code(&["record", "--locked"]), 2);
    // Edit the recording itself.
    std::fs::write(p.path("tests-decide.toml"), toml).unwrap();
    assert_eq!(p.code(&["check"]), 0);
    let rec = p.path(".tests-decide/recordings.jsonl");
    let data = std::fs::read_to_string(&rec).unwrap();
    std::fs::write(&rec, data.replacen("\"exit_code\":0", "\"exit_code\":1", 1)).unwrap();
    assert_eq!(p.code(&["check"]), 2);
    // Without a lock there is no check.
    assert_eq!(p.code(&["record"]), 0);
    std::fs::remove_file(p.path("tests-decide.lock")).unwrap();
    assert_eq!(p.code(&["check"]), 2);
}

#[test]
fn replace_hides_only_what_it_names() {
    let p = Proof::new(
        "replace",
        "cat {input}; echo pid 9",
        "[compare]\nreplace = [{ pattern = \"pid \\\\d+\", with = \"pid N\" }]\n",
    );
    // The original prints no pid line, so the rewrite's extra line must still be caught.
    assert_eq!(p.code(&["record"]), 0);
    assert_eq!(p.code(&["check"]), 1);

    // When only the number differs, the filter makes it pass.
    let q = Proof::new(
        "replace-ok",
        "cat {input}; echo pid 9",
        "[compare]\nreplace = [{ pattern = \"pid \\\\d+\", with = \"pid N\" }]\n",
    );
    let toml = std::fs::read_to_string(q.path("tests-decide.toml")).unwrap();
    std::fs::write(
        q.path("tests-decide.toml"),
        toml.replace("run = \"cat {input}\"", "run = \"cat {input}; echo pid 1\""),
    )
    .unwrap();
    assert_eq!(q.code(&["record"]), 0);
    assert_eq!(q.code(&["check"]), 0);
}

#[test]
fn minimize_respects_min_bytes() {
    let p = Proof::new("minbytes", "cat {input}; echo", "");
    assert_eq!(p.code(&["record"]), 0);
    // Every case differs (an extra newline), including the empty one.
    let m = p.run(&["minimize"]);
    assert!(
        text(&m).contains("minimal failing input: 0 bytes"),
        "{}",
        text(&m)
    );
    let m = p.run(&["minimize", "--min-bytes", "1"]);
    assert!(
        text(&m).contains("minimal failing input: 1 bytes"),
        "{}",
        text(&m)
    );
    assert_eq!(p.code(&["minimize", "--case", "0", "--min-bytes", "1"]), 2);
}

#[test]
fn inputs_outside_the_config_directory_keep_working() {
    let base = std::env::temp_dir().join(format!("td-e2e-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("data")).unwrap();
    std::fs::create_dir_all(base.join("proj")).unwrap();
    std::fs::write(base.join("data/a.txt"), "hello").unwrap();
    std::fs::write(
        base.join("proj/tests-decide.toml"),
        "[original]\nrun = \"cat {input}\"\n[rewrite]\nrun = \"cat {input}\"\n[cases]\ninputs = \"../data/*.txt\"\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        Command::new(bin())
            .args(args)
            .current_dir(base.join("proj"))
            .status()
            .unwrap()
            .code()
    };
    assert_eq!(run(&["record"]), Some(0));
    assert_eq!(run(&["check"]), Some(0));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn parallel_runs_give_the_same_report() {
    let p = Proof::new(
        "jobs",
        "cat {input}; if grep -q '!' {input}; then echo; fi",
        "",
    );
    assert_eq!(p.code(&["-j", "4", "record"]), 0);
    let a = p.run(&["check", "--json"]);
    let b = p.run(&["-j", "4", "check", "--json"]);
    assert_eq!(a.stdout, b.stdout);
}

#[test]
fn recordings_survive_moving_the_directory() {
    let p = Proof::new("move", "cat {input}", "");
    assert_eq!(p.code(&["record"]), 0);
    let moved = std::env::temp_dir().join(format!("td-e2e-moved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&moved);
    let rec = std::fs::read_to_string(p.path(".tests-decide/recordings.jsonl")).unwrap();
    assert!(
        !rec.contains(p.dir.to_str().unwrap()),
        "absolute path in the recording"
    );
    copy_dir(&p.dir, &moved);
    std::fs::remove_dir_all(&p.dir).unwrap(); // the original location must not be needed
    let code = Command::new(bin())
        .arg("check")
        .current_dir(&moved)
        .status()
        .unwrap()
        .code();
    let _ = std::fs::remove_dir_all(&moved);
    assert_eq!(code, Some(0));
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

#[test]
fn mcp_check_says_done_only_when_everything_matches() {
    use std::io::Write;
    for (rewrite, done) in [("cat {input}", true), ("cat {input}; echo", false)] {
        let p = Proof::new(if done { "mcp-ok" } else { "mcp-bad" }, rewrite, "");
        assert_eq!(p.code(&["record"]), 0);
        let mut child = Command::new(bin())
            .arg("mcp")
            .current_dir(&p.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{}}}}"#
        )
        .unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
        )
        .unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"check","arguments":{{}}}}}}"#).unwrap();
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        let lines: Vec<serde_json::Value> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2, "notifications get no answer");
        let body: serde_json::Value =
            serde_json::from_str(lines[1]["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(body["done"], done, "{body}");
    }
}

#[test]
fn variants_run_every_case_once_per_option_set() {
    let p = Proof::new("variants", "x", "");
    // Original: wc with options. Rewrite: same, but wrong for -w (prints the line count).
    let toml = "[original]\nrun = \"wc {variant}\"\nstdin = true\n[rewrite]\nrun = \"if [ '{variant}' = '-w' ]; then wc -l; else wc {variant}; fi\"\nstdin = true\n[cases]\ngenerate = { kind = \"lines\", count = 10, max_size = 200, seed = 2 }\nvariants = [\"-l\", \"-w\", \"-c\"]\n";
    std::fs::write(p.path("tests-decide.toml"), toml).unwrap();
    assert_eq!(p.code(&["record"]), 0);
    let out = p.run(&["check", "--json", "--show", "100"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["total"], 30, "10 cases x 3 variants");
    let failing: Vec<String> = v["failures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["case"].as_str().unwrap().to_string())
        .collect();
    assert!(!failing.is_empty());
    assert!(failing.iter().all(|c| c.contains("[-w]")), "{failing:?}");
    // A variants list without {variant} in the commands is a config error.
    std::fs::write(
        p.path("tests-decide.toml"),
        toml.replace("wc {variant}", "wc"),
    )
    .unwrap();
    assert_eq!(p.code(&["record"]), 2);
}

#[test]
fn variants_are_locked_and_minimize_reports_them() {
    let p = Proof::new("variants2", "x", "");
    let toml = "[original]\nrun = \"cat {variant} {input}\"\n[rewrite]\nrun = \"cat {variant} {input}; if [ '{variant}' = '-n' ]; then echo; fi\"\n[cases]\ngenerate = { kind = \"lines\", count = 5, max_size = 100, seed = 3 }\nvariants = [\"-e\", \"-n\"]\n";
    std::fs::write(p.path("tests-decide.toml"), toml).unwrap();
    assert_eq!(p.code(&["record"]), 0);
    let m = p.run(&["minimize"]);
    assert_eq!(m.status.code(), Some(0), "{}", text(&m));
    assert!(text(&m).contains("variant    -n"), "{}", text(&m));
    // Rewriting the variant of a recorded case (shell text!) must be caught by the lock.
    let rec = p.path(".tests-decide/recordings.jsonl");
    let data = std::fs::read_to_string(&rec).unwrap();
    std::fs::write(
        &rec,
        data.replace("\"variant\":\"-n\"", "\"variant\":\"-e\""),
    )
    .unwrap();
    assert_eq!(p.code(&["check"]), 2);
}

#[test]
fn variant_placeholder_rules() {
    let p = Proof::new("variants3", "x", "");
    let base = "[original]\nrun = \"cat {variant} {input}\"\n[rewrite]\nrun = \"cat {variant} {input}\"\n[cases]\ngenerate = { kind = \"lines\", count = 2, max_size = 10, seed = 1 }\n";
    for bad in [
        "variants = [\"-n\", \"-n\"]\n",
        "variants = [\"{output}\"]\n",
        "",
    ] {
        std::fs::write(p.path("tests-decide.toml"), format!("{base}{bad}")).unwrap();
        assert_eq!(p.code(&["record"]), 2, "{bad}");
    }
}

#[test]
fn runaway_output_is_a_recorded_outcome_not_an_out_of_memory() {
    let p = Proof::new("limit", "x", "");
    let toml = |rewrite: &str| {
        format!(
            "[original]\nrun = \"yes\"\nmax_output_bytes = \"2KiB\"\n[rewrite]\nrun = \"{rewrite}\"\n[cases]\ngenerate = {{ kind = \"lines\", count = 3, max_size = 10, seed = 1 }}\n"
        )
    };
    std::fs::write(p.path("tests-decide.toml"), toml("yes")).unwrap();
    assert_eq!(p.code(&["record"]), 0);
    assert_eq!(p.code(&["check"]), 0);
    // A rewrite that stops early must differ from an original that never does.
    std::fs::write(p.path("tests-decide.toml"), toml("head -c 100 /dev/zero")).unwrap();
    let out = p.run(&["check", "--show", "1"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(
        text(&out).contains("output limit exceeded"),
        "{}",
        text(&out)
    );
}

#[test]
fn jsonl_compares_values_with_a_tolerance() {
    let p = Proof::new("jsonl", "x", "");
    let toml = |rewrite: &str, tol: &str| {
        format!(
            "[original]\nrun = \"echo '{{\\\"a\\\":[1,2.5]}}'\"\n[rewrite]\nrun = \"{rewrite}\"\n[cases]\ngenerate = {{ kind = \"lines\", count = 2, max_size = 10, seed = 1 }}\n[compare]\nstdout = \"jsonl\"\n{tol}"
        )
    };
    std::fs::write(
        p.path("tests-decide.toml"),
        toml(
            "echo '{\\\"a\\\":[1.0,2.5000001]}'",
            "json_tolerance = 1e-3\n",
        ),
    )
    .unwrap();
    assert_eq!(p.code(&["record"]), 0);
    assert_eq!(p.code(&["check"]), 0);
    std::fs::write(
        p.path("tests-decide.toml"),
        toml("echo '{\\\"a\\\":[1.0,2.6]}'", "json_tolerance = 1e-3\n"),
    )
    .unwrap();
    let out = p.run(&["check", "--show", "1"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("$.a[1]"), "{}", text(&out));
}

#[test]
fn github_step_summary_is_written_when_asked() {
    let p = Proof::new("summary", "cat {input}", "");
    assert_eq!(p.code(&["record"]), 0);
    let file = p.path("summary.md");
    let out = Command::new(bin())
        .arg("check")
        .env("GITHUB_STEP_SUMMARY", &file)
        .current_dir(&p.dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let md = std::fs::read_to_string(&file).unwrap();
    assert!(md.contains("tests-decide: ✅ identical"), "{md}");
}

#[test]
fn record_warns_when_the_original_is_not_deterministic() {
    let p = Proof::new("flaky", "cat {input}", "");
    std::fs::write(
        p.path("tests-decide.toml"),
        "[original]\nrun = \"od -An -N8 -tu8 /dev/urandom; cat {input}\"\n[rewrite]\nrun = \"cat {input}\"\n[cases]\ngenerate = { kind = \"lines\", count = 5, max_size = 10, seed = 1 }\n",
    )
    .unwrap();
    let out = p.run(&["record"]);
    assert!(text(&out).contains("not deterministic"), "{}", text(&out));
    assert!(!text(&p.run(&["record", "--no-rerun"])).contains("not deterministic"));
    let stable = Proof::new("stable", "cat {input}", "");
    assert!(!text(&stable.run(&["record"])).contains("not deterministic"));
}

#[test]
fn mcp_record_minimize_and_protocol_errors() {
    use std::io::Write;
    let p = Proof::new("mcp-tools", "cat {input}; echo", "");
    let mut child = Command::new(bin())
        .arg("mcp")
        .current_dir(&p.dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for line in [
        "not json",
        r#"[{"jsonrpc":"2.0","id":9,"method":"ping"}]"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"record","arguments":{}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"minimize","arguments":{"max_runs":50}}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"nope","arguments":{}}}"#,
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let lines: Vec<serde_json::Value> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert_eq!(lines[0]["error"]["code"], -32700);
    assert_eq!(lines[1]["error"]["code"], -32600);
    let text = |i: usize| lines[i]["result"]["content"][0]["text"].to_string();
    assert!(text(2).contains("recorded"), "{}", text(2));
    assert!(
        text(3).contains("minimal") || text(3).contains("path"),
        "{}",
        text(3)
    );
    assert_eq!(lines[4]["result"]["isError"], true, "{}", lines[4]);
}

fn have_ffmpeg() -> bool {
    ["ffmpeg", "ffprobe"].iter().all(|t| {
        Command::new(t)
            .arg("-version")
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

#[test]
fn videos_are_compared_frame_by_frame() {
    if !have_ffmpeg() {
        eprintln!("ffmpeg not installed: skipping");
        return;
    }
    let p = Proof::new("video", "x", "");
    let gen_ = |extra: &str, codec: &str, name: &str| {
        format!(
            "ffmpeg -y -v error -nostdin -f lavfi -i testsrc=size=64x48:rate=10:duration=1 {extra} {codec} {{output}} #{name}"
        )
    };
    let toml = |rewrite: String| {
        format!(
            "[original]\nrun = \"{}\"\noutput_name = \"out.mkv\"\n[rewrite]\nrun = \"{}\"\noutput_name = \"out.nut\"\n[cases]\ngenerate = {{ kind = \"lines\", count = 2, max_size = 5, seed = 1 }}\n[compare]\noutput = \"video\"\n",
            gen_("", "-pix_fmt yuv444p -c:v ffv1", "o"),
            rewrite
        )
    };
    // Same frames in another codec and container: a pass.
    std::fs::write(
        p.path("tests-decide.toml"),
        toml(gen_("", "-pix_fmt yuv444p -c:v ffv1 -level 1", "r")),
    )
    .unwrap();
    assert_eq!(p.code(&["record"]), 0);
    let out = p.run(&["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    // A different picture in one frame, then a different length: both are named.
    std::fs::write(
        p.path("tests-decide.toml"),
        toml(gen_(
            "-vf drawbox=x=0:y=0:w=8:h=8:color=red:t=fill",
            "-pix_fmt yuv444p -c:v ffv1 -level 1",
            "r",
        )),
    )
    .unwrap();
    let out = p.run(&["check", "--show", "1"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("frame 0"), "{}", text(&out));
    assert!(text(&out).contains("visual diff"), "{}", text(&out));
    let png = std::fs::read_dir(p.path(".tests-decide/diffs"))
        .expect("diffs dir")
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with(".png"))
        .expect("a png");
    let img = image::open(png.path()).unwrap();
    assert_eq!((img.width(), img.height()), (3 * 64 + 8, 48));
    let rgba = img.to_rgba8();
    // The middle panel starts at x = 64 + 4: red where the box was drawn, dimmed elsewhere.
    assert_eq!(rgba.get_pixel(64 + 4 + 1, 1).0, [255, 0, 0, 255]);
    assert_ne!(rgba.get_pixel(64 + 4 + 40, 40).0, [255, 0, 0, 255]);
    std::fs::write(
        p.path("tests-decide.toml"),
        toml(gen_("-t 0.5", "-pix_fmt yuv444p -c:v ffv1 -level 1", "r")),
    )
    .unwrap();
    let out = p.run(&["check", "--show", "1"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("frame count differs"), "{}", text(&out));
    assert!(!text(&out).contains("visual diff"), "{}", text(&out));
}

#[test]
fn audio_is_compared_sample_by_sample() {
    if !have_ffmpeg() {
        eprintln!("ffmpeg not installed: skipping");
        return;
    }
    let p = Proof::new("audio", "x", "");
    let gen_ = |src: &str, codec: &str| {
        format!("ffmpeg -y -v error -nostdin -f lavfi -i {src} {codec} {{output}}")
    };
    let tone = "sine=frequency=440:duration=1:sample_rate=16000";
    let toml = |rewrite: String, extra: &str| {
        format!(
            "[original]\nrun = \"{}\"\noutput_name = \"out.wav\"\n[rewrite]\nrun = \"{}\"\noutput_name = \"out.flac\"\n[cases]\ngenerate = {{ kind = \"lines\", count = 2, max_size = 5, seed = 1 }}\n[compare]\noutput = \"audio\"\n{extra}",
            gen_(tone, "-c:a pcm_s16le"),
            rewrite
        )
    };
    let write = |s: String| std::fs::write(p.path("tests-decide.toml"), s).unwrap();
    // The same samples in another codec and container: a pass.
    write(toml(gen_(tone, "-c:a flac"), ""));
    assert_eq!(p.code(&["record"]), 0);
    let out = p.run(&["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    // Another pitch: the first differing sample is named.
    write(toml(
        gen_(
            "sine=frequency=441:duration=1:sample_rate=16000",
            "-c:a flac",
        ),
        "",
    ));
    let out = p.run(&["check", "--show", "1"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("samples differ"), "{}", text(&out));
    // A different length, a different rate.
    write(toml(
        gen_(
            "sine=frequency=440:duration=0.5:sample_rate=16000",
            "-c:a flac",
        ),
        "",
    ));
    let out = p.run(&["check", "--show", "1"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("length differs"), "{}", text(&out));
    write(toml(
        gen_(
            "sine=frequency=440:duration=1:sample_rate=8000",
            "-c:a flac",
        ),
        "",
    ));
    let out = p.run(&["check", "--show", "1"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(text(&out).contains("format differs"), "{}", text(&out));
    // Slightly quieter: caught exactly, forgiven by a tolerance.
    let quiet = format!("{} -af volume=0.999", gen_(tone, "-c:a flac"));
    let quiet = quiet
        .replace(" -af volume=0.999", "")
        .replace("-c:a flac", "-af volume=0.999 -c:a flac");
    write(toml(quiet.clone(), ""));
    assert_eq!(p.run(&["check"]).status.code(), Some(1));
    write(toml(quiet, "audio_tolerance = 0.01\n"));
    assert_eq!(p.code(&["record"]), 0);
    let out = p.run(&["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

/// A 2x1 24-bit BMP with the given first pixel (b, g, r) and a black second pixel.
fn bmp(first: [u8; 3]) -> Vec<u8> {
    let mut v = b"BM".to_vec();
    v.extend(62u32.to_le_bytes()); // file size
    v.extend([0u8; 4]);
    v.extend(54u32.to_le_bytes()); // pixel data offset
    v.extend(40u32.to_le_bytes()); // DIB header size
    v.extend(2i32.to_le_bytes()); // width
    v.extend(1i32.to_le_bytes()); // height
    v.extend(1u16.to_le_bytes());
    v.extend(24u16.to_le_bytes());
    v.extend([0u8; 24]); // no compression, default sizes and resolution
    v.extend(first);
    v.extend([0, 0, 0]);
    v.extend([0, 0]); // the row is padded to a multiple of 4 bytes
    v
}

#[test]
fn image_differences_get_a_visual_diff_and_tolerance_forgives_small_ones() {
    let p = Proof::new("image", "x", "");
    std::fs::write(p.path("a.bmp"), bmp([10, 20, 30])).unwrap();
    std::fs::write(p.path("b.bmp"), bmp([200, 20, 30])).unwrap();
    std::fs::write(p.path("c.bmp"), bmp([12, 20, 30])).unwrap();
    let toml = |rewrite: &str, extra: &str| {
        format!(
            "[original]\nrun = \"cat a.bmp > {{output}}\"\noutput_name = \"out.bmp\"\n[rewrite]\nrun = \"cat {rewrite} > {{output}}\"\noutput_name = \"out.bmp\"\n[cases]\ngenerate = {{ kind = \"lines\", count = 3, max_size = 5, seed = 1 }}\n[compare]\noutput = \"image\"\n{extra}"
        )
    };
    std::fs::write(p.path("tests-decide.toml"), toml("b.bmp", "")).unwrap();
    assert_eq!(p.code(&["record"]), 0);
    let out = p.run(&["check", "--show", "1"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    assert!(
        text(&out).contains("1 of 2 pixels differ"),
        "{}",
        text(&out)
    );
    assert!(text(&out).contains("visual diff"), "{}", text(&out));
    assert!(
        std::fs::read_dir(p.path(".tests-decide/diffs"))
            .unwrap()
            .any(|e| e.unwrap().path().extension().is_some_and(|x| x == "png"))
    );
    // A difference of 2 per channel passes with a tolerance of 2, and the summary says so.
    std::fs::write(
        p.path("tests-decide.toml"),
        toml("c.bmp", "image_tolerance = 2\n"),
    )
    .unwrap();
    assert_eq!(p.code(&["record"]), 0);
    let out = p.run(&["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(
        text(&out).contains("tolerance 2 per channel"),
        "{}",
        text(&out)
    );
}
