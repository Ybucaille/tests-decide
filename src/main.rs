mod config;
mod diff;
mod generate;
mod run;
mod store;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use config::{CONFIG_FILE, Config, Mode};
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
    Record,
    /// Replay every recorded case on the rewrite and diff everything.
    Check {
        /// How many differing cases to print in full.
        #[arg(long, default_value_t = 5)]
        show: usize,
    },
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
        Cmd::Record => {
            let (cfg, root) = load(&cli.config)?;
            record(&cfg, &root)?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Check { show } => {
            let (cfg, root) = load(&cli.config)?;
            check(&cfg, &root, show)
        }
    }
}

fn load(path: &Path) -> Result<(Config, PathBuf)> {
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

fn record(cfg: &Config, root: &Path) -> Result<()> {
    let cases = store::materialize_cases(cfg, root)?;
    if cases.is_empty() {
        bail!("no cases: `inputs` matched no file and nothing was generated");
    }
    let mut recs = Vec::with_capacity(cases.len());
    let mut timeouts = 0;
    for (i, c) in cases.iter().enumerate() {
        let out = run::run(&cfg.original, &c.path, root)?;
        if out.timed_out {
            timeouts += 1;
        }
        recs.push(store::Recording {
            case: c.clone(),
            outcome: out,
        });
        progress("recording", i + 1, cases.len());
    }
    end_progress();
    store::save(root, &recs)?;
    println!(
        "recorded {} cases from the original into {}",
        recs.len(),
        store::RECORDINGS
    );
    if timeouts > 0 {
        println!(
            "warning: {timeouts} cases timed out on the original; they are kept and must time out on the rewrite too"
        );
    }
    Ok(())
}

fn check(cfg: &Config, root: &Path, show: usize) -> Result<ExitCode> {
    let recs = store::load(root)?;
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
            failures.push((r, diffs));
        }
        progress("checking", i + 1, recs.len());
    }
    end_progress();

    let total = recs.len();
    let bad = failures.len();
    println!("  recorded cases   {total:>8}");
    println!(
        "  identical        {:>8}   {}",
        total - bad,
        if bad == 0 { "✓" } else { "" }
    );
    println!("  differing        {bad:>8}");
    println!("  compared         {}", describe(&cfg.compare));

    for (r, diffs) in failures.iter().take(show) {
        println!();
        println!("✗ {}", r.case.label());
        for d in diffs {
            println!("{d}");
        }
    }
    if bad > show {
        println!("\n… and {} more (use --show N)", bad - show);
    }
    Ok(if bad == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn describe(c: &config::Compare) -> String {
    let mut v = Vec::new();
    for (name, m) in [
        ("stdout", c.stdout),
        ("stderr", c.stderr),
        ("exit code", c.exit_code),
    ] {
        if m == Mode::Exact {
            v.push(name);
        }
    }
    if v.is_empty() {
        "nothing (every comparison is set to ignore)".into()
    } else {
        format!("{}, byte for byte", v.join(", "))
    }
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
