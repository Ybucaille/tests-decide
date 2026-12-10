# Changelog

## 0.2.0 - 2026-12-10

- `{output}`: compare the file a program writes, exactly or as pixels (PNG, BMP, GIF frames) with a visual diff image.
- `tests-decide.lock` and `record --locked`: the recording and the comparison cannot be changed to get a pass.
- `compare.replace`: regex filters for output that legitimately varies.
- `kind = "json"` case generator.
- `badge`, the GitHub Action, `mcp` (record, minimize, check), `minimize`, `check --json`, `-j`.
- `[cases].variants`: run every case once per option set (`{variant}`), locked per case.
- `max_output_bytes`: a runaway program is stopped and recorded as "output limit exceeded".
- `stdout = "jsonl"` and `json_tolerance`: compare JSON-lines traces by value, floats within a tolerance.
- `check` appends a Markdown verdict to `$GITHUB_STEP_SUMMARY` when GitHub Actions provides it (first 5 failing cases, collapsed).
- `record` runs the original a second time on up to 25 cases and warns when it does not repeat itself (timestamps, PIDs, randomness), (`--no-rerun` skips it) before a proof can fail for reasons no rewrite could fix.
- Performance: 10,000 cases record in 9 s and check in 8 s with `-j 4` (README, `examples/bench`).
- `install.sh` and `cargo binstall` metadata for the prebuilt release binaries.
- `output = "audio"`: compare audio sample by sample through ffmpeg (same rate, channels, length), with `audio_tolerance`.
- `output = "video"`: compare videos frame by frame through ffmpeg, streaming, with the pixel tolerance of `image_tolerance`. A failing case gets a PNG of the first differing frame (original | difference | rewrite).
- Tutorial (`docs/tutorial.md`) replayed by CI from `examples/tutorial`.
- `shell = "cmd"` or `"powershell"` on a program: run Windows commands natively, with `{input}` quoted for that shell (default stays `sh -c`).
- `minimize --min-bytes`, line and column of the first difference, `-j`.
- Builds on Windows (needs `sh`), smoke-tested in CI together with Linux and macOS.
- Case paths are stored relative to the config directory, so a recording can be moved.
- Output files and images are compared as soon as each case finishes, so memory stays flat with `-j`.

## 0.1.0

- `init`, `record`, `check`: stdout, stderr and exit code byte for byte, seeded generator, timeouts.
