# Security

## What tests-decide runs

`tests-decide.toml` contains shell commands (`run`, `{variant}`), and `record` / `check` execute them on your machine with your permissions. **Treat a config like a script: do not run one from a source you do not trust.** The lock file protects the *proof* (so an agent cannot change what "identical" means to get a pass); it is not a sandbox.

Other things worth knowing:

- Programs run with the current environment and working directory; `{output}` files go to `.tests-decide/tmp`, which is emptied before each run.
- A program that prints without end is stopped at `max_output_bytes`, and a timeout kills its process group (the whole tree on Windows).
- The MCP server (`tests-decide mcp`) exposes `record` (always `--locked`), `check` and `minimize` over stdio and nothing else. It reads and writes only the project directory of the config it is given.

## Reporting a vulnerability

Please use GitHub's private vulnerability reporting (the repository's **Security** tab, "Report a vulnerability") rather than a public issue. You will get an answer within a few days.
