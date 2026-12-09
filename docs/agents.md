# Using tests-decide with a coding agent

The idea: the agent may change the rewrite, never the proof. `check` is the only definition of "done".

## 1. Set up the proof once (you, not the agent)

```sh
tests-decide init
# edit tests-decide.toml: [original] = the program to match, [rewrite] = the port, [cases]
tests-decide record        # runs the ORIGINAL on every case
git add tests-decide.toml tests-decide.lock && git commit -m "Pin the proof"
```

From now on `check` refuses to run if the recording, `[original]`, `[cases]` or `[compare]` changed, and `record --locked` refuses to re-record a changed proof. Review any diff to `tests-decide.toml` or `tests-decide.lock` like code.

## 2. Give the agent the stopping rule

**With a shell** (Claude Code, Codex, Cursor), paste:

```text
Port <tool> to Rust in ./port. The original is `<command>`.
The proof is already set up: tests-decide.toml and tests-decide.lock. Do not edit either.
Build the port, then run `tests-decide check --show 3`. You are done only when it exits 0.
When a case differs, fix the cause in the port. Never touch the recording, the config or the lock.
```

**With MCP**, register the server once. Claude Code:

```sh
claude mcp add tests-decide -- tests-decide mcp --config /path/to/tests-decide.toml
```

Other clients: command `tests-decide`, args `["mcp", "--config", "/path/to/tests-decide.toml"]`. The agent then calls `check` and stops when it returns `done: true`. `record` is also exposed but runs in locked mode, and `minimize` shrinks a failing case to a short counterexample (it runs the original live, so it needs the original on the same machine; it cannot make `check` pass).

## 3. In CI

```yaml
- uses: Ybucaille/tests-decide@main
  with:
    badge: docs/proof.svg
```

or `tests-decide record --locked && tests-decide check --json > report.json` in any pipeline.

## What this does not stop

A port that shells out to the original, or replays the recording, passes. tests-decide proves behavior on the cases you recorded, not that the code is an honest rewrite. Add cases (`generate`, your own `inputs`), and read the port.
