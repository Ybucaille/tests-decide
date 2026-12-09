# Changelog

## 0.2.0 (not released yet)

- `{output}`: compare the file a program writes, exactly or as pixels (PNG, BMP, GIF frames) with a visual diff image.
- `tests-decide.lock` and `record --locked`: the recording and the comparison cannot be changed to get a pass.
- `compare.replace`: regex filters for output that legitimately varies.
- `kind = "json"` case generator.
- `badge`, the GitHub Action, `mcp` (record, minimize, check), `minimize`, `check --json`, `-j`.
- Output files and images are compared as soon as each case finishes, so memory stays flat with `-j`.

## 0.1.0

- `init`, `record`, `check`: stdout, stderr and exit code byte for byte, seeded generator, timeouts.
