mod audio;
mod badge;
mod check;
mod config;
mod diff;
mod generate;
mod lock;
mod mcp;
mod run;
mod store;
mod video;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use config::{CONFIG_FILE, Config};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "tests-decide",
    version,
    about = "Prove your rewrite behaves exactly like the original. Black-box, byte for byte."
)]
struct Cli {
    /// Path to the config file.
    #[arg(short, long, global = true, default_value = CONFIG_FILE)]
    config: PathBuf,
    /// Run this many cases at once in `record` and `check` (default 1, capped at 4x the CPUs). Programs that use `{output}` stay sequential.
    /// Timing-sensitive programs may time out under load: raise `timeout_ms` with it.
    #[arg(short, long, global = true, default_value_t = 1)]
    jobs: usize,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Write a starter tests-decide.toml.
    Init {
        #[arg(long)]
        force: bool,
    },
    /// Run the original on every case and save what it did.
    Record {
        /// Fail if tests-decide.lock exists and [original], [cases] or [compare] changed.
        /// Use it in CI and for agents: re-recording cannot loosen the proof.
        #[arg(long)]
        locked: bool,
        /// Skip the second run of the original on up to 25 cases (the nondeterminism warning).
        #[arg(long)]
        no_rerun: bool,
    },
    /// Replay every recorded case on the rewrite and diff everything.
    Check {
        /// How many differing cases to print in full.
        #[arg(long, default_value_t = 5)]
        show: usize,
        /// Print the report as JSON on stdout (same exit codes), for scripts and CI.
        #[arg(long)]
        json: bool,
    },
    /// Shrink a failing case to the smallest input that still differs (runs both programs live).
    Minimize {
        /// Index of the recorded case (default: the first one that differs).
        #[arg(long)]
        case: Option<usize>,
        /// Stop after this many runs of the rewrite (the original runs alongside).
        #[arg(long, default_value_t = 2000)]
        max_runs: usize,
        /// Never go below this many bytes (e.g. 1 to skip the empty input, which often differs for
        /// a boring reason).
        #[arg(long, default_value_t = 0)]
        min_bytes: usize,
    },
    /// Write an SVG proof badge from the last `check` (run `check` first).
    Badge {
        /// Where to write the SVG.
        #[arg(short, long, default_value = "tests-decide-badge.svg")]
        out: PathBuf,
        #[arg(long, default_value = "tests-decide")]
        label: String,
    },
    /// Serve `record`, `minimize` and `check` as MCP tools on stdio, for coding agents.
    Mcp,
}

fn main() -> ExitCode {
    match real_main() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn real_main() -> Result<ExitCode> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Init { force } => {
            if cli.config.exists() && !force {
                bail!(
                    "{} already exists (use --force to overwrite)",
                    cli.config.display()
                );
            }
            std::fs::write(&cli.config, config::TEMPLATE)?;
            println!(
                "wrote {}. Edit [original] and [rewrite], then run `tests-decide record`.",
                cli.config.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Record { locked, no_rerun } => {
            let (mut cfg, root) = load(&cli.config)?;
            cfg.jobs = cli.jobs.max(1);
            let r = record(&cfg, &root, locked, !no_rerun, progress)?;
            end_progress();
            println!(
                "recorded {} cases from the original into {}",
                r.recorded,
                store::RECORDINGS
            );
            if r.timeouts > 0 {
                println!(
                    "warning: {} cases timed out on the original; they are kept and must time out on the rewrite too",
                    r.timeouts
                );
                if cli.jobs > 1 {
                    println!(
                        "         you used -j {}: a timeout caused by load becomes part of the proof, run `record` with -j 1 to be sure",
                        cli.jobs
                    );
                }
            }
            if !r.unstable.is_empty() {
                println!(
                    "warning: the original gave a different result when run again on {} of {} sampled cases, e.g.\n  {}\n         it is not deterministic: hide what varies (compare.replace for stdout and stderr) or set that comparison to ignore, then record again",
                    r.unstable.len(),
                    r.sampled,
                    r.unstable[0]
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Minimize {
            case,
            max_runs,
            min_bytes,
        } => {
            let (cfg, root) = load(&cli.config)?;
            let m = check::minimize(&cfg, &root, case, max_runs, min_bytes)?;
            if m.minimal {
                println!(
                    "minimal failing input: {} bytes (from {}, {} runs), saved to {}",
                    m.bytes, m.from_bytes, m.runs, m.path
                );
            } else {
                println!(
                    "smaller failing input: {} bytes (from {}), NOT minimal: the budget of {max_runs} runs ran out. Saved to {}",
                    m.bytes, m.from_bytes, m.path
                );
            }
            if let Some(v) = &m.variant {
                println!("  variant    {v}");
            }
            println!("  input      {}", m.input_escaped);
            for d in &m.diffs {
                println!("{d}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Badge { out, label } => {
            let (_, root) = load(&cli.config)?;
            let p = root.join(check::REPORT_FILE);
            let text = std::fs::read_to_string(&p)
                .with_context(|| format!("no {} (run `tests-decide check` first)", p.display()))?;
            let report: check::Report = serde_json::from_str(&text)?;
            std::fs::write(&out, badge::svg(&label, &report))?;
            println!("wrote {} ({})", out.display(), badge::message(&report).0);
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Mcp => {
            mcp::serve(&cli.config)?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Check { show, json } => {
            let (mut cfg, root) = load(&cli.config)?;
            cfg.jobs = cli.jobs.max(1);
            check_cmd(&cfg, &root, show, json)
        }
    }
}

pub fn load(path: &Path) -> Result<(Config, PathBuf)> {
    let cfg = Config::load(path)?;
    let root = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let root = root
        .canonicalize()
        .context("cannot resolve config directory")?;
    Ok((cfg, root))
}

pub struct Recorded {
    pub recorded: usize,
    pub timeouts: usize,
    /// Cases (out of `sampled`) where a second run of the original gave a different result.
    pub unstable: Vec<String>,
    pub sampled: usize,
}

/// How many recorded cases the original is run on a second time to catch nondeterminism.
const STABILITY_SAMPLE: usize = 25;

pub fn record(
    cfg: &Config,
    root: &Path,
    locked: bool,
    rerun: bool,
    tick: impl FnMut(&str, usize, usize) + Send,
) -> Result<Recorded> {
    if locked {
        lock::check_unchanged_config(&cfg.lock_path, &cfg.raw)?;
    }
    let cases = store::materialize_cases(cfg, root)?;
    if cases.is_empty() {
        bail!("no cases: `inputs` matched no file and nothing was generated");
    }
    let inputs: Vec<_> = cases
        .iter()
        .map(|c| (c.path.clone(), c.variant.clone()))
        .collect();
    let tick = std::sync::Mutex::new(tick);
    let outcomes = run::run_all(
        &cfg.original,
        &inputs,
        root,
        cfg.jobs,
        |i, n| (tick.lock().unwrap())("recording", i, n),
        |_, o| Ok(o),
    )?;
    let timeouts = outcomes.iter().filter(|o| o.timed_out).count();
    let recs: Vec<store::Recording> = cases
        .iter()
        .zip(outcomes)
        .map(|(c, outcome)| store::Recording {
            case: c.clone(),
            outcome,
        })
        .collect();
    // Save first: the check below only warns, and a slow original should not be run twice over.
    store::save(root, &recs)?;
    lock::write(root, &cfg.lock_path, &cfg.raw, recs.len())?;
    // A recording from another run makes the old report meaningless.
    let _ = std::fs::remove_file(root.join(check::REPORT_FILE));
    // A program that does not repeat itself would fail the proof for reasons no rewrite can fix.
    let picks: Vec<usize> = {
        let ok: Vec<usize> = (0..recs.len())
            .filter(|&i| !recs[i].outcome.timed_out)
            .collect();
        let ok = if rerun { ok } else { Vec::new() };
        let step = ok.len().div_ceil(STABILITY_SAMPLE).max(1);
        // Variants of one input are stored side by side: shift the pick so that a step that is a
        // multiple of their number does not always land on the same variant.
        let nv = cfg.cases.variants.len().max(1);
        let mut v: Vec<usize> = (0..ok.len().div_ceil(step))
            .map(|k| (k * step + k % nv).min(ok.len() - 1))
            .map(|j| ok[j])
            .collect();
        v.dedup();
        v
    };
    let again: Vec<_> = picks.iter().map(|&i| inputs[i].clone()).collect();
    let unstable: Vec<String> = run::run_all(
        &cfg.original,
        &again,
        root,
        cfg.jobs,
        |i, n| (tick.lock().unwrap())("re-running the original", i, n),
        |k, o| {
            let r = &recs[picks[k]];
            Ok(diff::compare(&cfg.compare, &r.outcome, &o)
                .first()
                .map(|d| {
                    let text = d
                        .to_string()
                        .replace("original", "first run")
                        .replace("rewrite", "second run");
                    format!("{}: {}", r.case.label(), text.trim())
                }))
        },
    )?
    .into_iter()
    .flatten()
    .collect();
    Ok(Recorded {
        recorded: recs.len(),
        timeouts,
        sampled: picks.len(),
        unstable,
    })
}

fn check_cmd(cfg: &Config, root: &Path, show: usize, json: bool) -> Result<ExitCode> {
    let r = check::run_check(cfg, root, |i, n| progress("checking", i, n))?;
    end_progress();
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        // Best effort: a summary that cannot be written must not change the verdict.
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
        {
            let _ = f.write_all(step_summary(&r, show).as_bytes());
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&r)?);
        return Ok(if r.passed() {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        });
    }
    println!("  recorded cases   {:>8}", r.total);
    println!(
        "  identical        {:>8}   {}",
        r.identical,
        if r.passed() { "✓" } else { "" }
    );
    println!("  differing        {:>8}", r.differing);
    println!("  compared         {}", r.compared);
    for f in r.failures.iter().take(show) {
        println!();
        println!("✗ {}", f.case);
        for d in &f.diffs {
            println!("{d}");
        }
    }
    let shown = r.failures.len().min(show);
    if r.differing > shown {
        println!("\n… and {} more (use --show N)", r.differing - shown);
        if r.differing > r.failures.len() && show > r.failures.len() {
            println!(
                "(only the first {} are kept in the report)",
                check::MAX_KEPT
            );
        }
    }
    Ok(if r.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

/// Markdown for the GitHub Actions job summary.
fn step_summary(r: &check::Report, show: usize) -> String {
    let mut m = format!(
        "### tests-decide: {}\n\n{} of {} recorded cases identical ({}).\n",
        if r.passed() {
            "✅ identical"
        } else {
            "❌ differs"
        },
        r.identical,
        r.total,
        r.compared
    );
    for f in r.failures.iter().take(show.min(5)) {
        // Program output is untrusted text: keep it inside a fence it cannot close.
        let body = f.diffs.join("\n").replace("```", "`\u{200b}``");
        let case = f.case.replace(['<', '>', '&'], "?");
        m.push_str(&format!(
            "\n<details><summary>{case}</summary>\n\n```\n{body}\n```\n</details>\n"
        ));
    }
    m
}

fn progress(what: &str, i: usize, n: usize) {
    use std::io::IsTerminal;
    if std::io::stderr().is_terminal() && (i == n || i.is_multiple_of(25)) {
        eprint!("\r  {what} {i}/{n}");
    }
}

fn end_progress() {
    use std::io::IsTerminal;
    if std::io::stderr().is_terminal() {
        eprintln!();
    }
}
