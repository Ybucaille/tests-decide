# Contributing

Thanks for looking. tests-decide is small on purpose: it runs two programs on the same inputs and says whether they behave the same. Changes that keep it black-box, byte-exact by default and easy to audit are the ones that fit.

## Build and test

```sh
cargo build --release
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test            # unit tests plus end-to-end tests that run the real binary
cargo llvm-cov --summary-only   # CI fails below 80 % of lines (about 90 % today)
```

Rust 1.88 or later (edition 2024). CI runs the same on Linux, macOS and Windows, and reproduces the case studies in `examples/` against pinned tools, so the numbers in the README are measured, not typed.

## What makes a good change

- **A test that fails without it.** End-to-end tests in `tests/cli.rs` are tiny proofs: a config, a rewrite, an expected verdict. Add one for every behaviour change.
- **The proof must not get weaker by accident.** Anything that decides what "identical" means belongs in `[original]`, `[cases]` or `[compare]`, so the lock covers it. `[rewrite]` is the only part that may change freely.
- **Failures must say where.** A diff that names the first differing byte, line, pixel or JSON path is worth more than a bigger feature.
- **New comparison modes are opt-in** and documented in the README Configuration section and the CHANGELOG.

## Documentation site

`sh docs/book/build.sh` builds an mdBook site into `target/book/` from the README (the guide), `docs/agents.md`, the coreutils report and the changelog; edit those files, not the generated `docs/book/src/`. The `docs` workflow builds it on every push.

## Case studies

A new original/rewrite pair is welcome as `examples/<name>/run.sh` (see `examples/sd-vs-sed`). It needs to run unattended in CI, print one `identical N` line per case set, and the workflow should assert the numbers. Differences you find are interesting whichever side is right: say which side the tool's own documentation or a newer release supports.

## Commits

Small, logical commits with a message that says why. Nothing is merged with a red CI.
