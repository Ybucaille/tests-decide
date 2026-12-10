# Tutorial: rewrite a tool and prove it

This walks through a whole rewrite in about five minutes, with a real tool small enough to read: a Python script that prints the three most frequent words of its input. The files are in [`examples/tutorial`](https://github.com/Ybucaille/tests-decide/tree/main/examples/tutorial), and `sh examples/tutorial/run.sh` replays everything below. You need Python 3, awk and `tests-decide`.

## 1. The original is the oracle

`original.py` reads stdin and prints `count word` for the three most frequent words (ASCII letters, case-insensitive, ties broken alphabetically). We do not need to understand it beyond "it runs". The configuration says how to run each side and what inputs to use:

```toml
[original]
run = "python3 original.py"
stdin = true

[rewrite]
run = "awk -f rewrite.awk"
stdin = true

[cases]
generate = { kind = "lines", count = 300, max_size = "2KiB", seed = 3 }
```

`generate` makes 300 seeded text inputs (always including the empty input and a maximal one), so the proof is reproducible. You can add your own files with `inputs = "corpus/**/*"`.

## 2. Record what the original does

```console
$ tests-decide record
recorded 300 cases from the original into .tests-decide/recordings.jsonl
```

This ran the original on every case and saved stdout, stderr and exit code, with a hash of each input. It also ran the original a second time on a sample: if it were nondeterministic (timestamps, randomness) `record` would warn here, because no rewrite could match it.

## 3. The first attempt fails, and says where

`rewrite.awk` is what a coding agent usually writes first. It looks right and passes a quick manual try:

```console
$ tests-decide check --show 1
  recorded cases        300
  identical              22
  differing             278
  compared         stdout, stderr, exit code, byte for byte

✗ generated #2 (seed 3)  (2048 bytes, sha256 3e3b53ed595e…)
    stdout       first difference at byte 1 (original 15 bytes, rewrite 13 bytes)
      original  16 c\n15 m\n14 h\n
      rewrite   11 M\n9 T\n9 a\n

… and 277 more (use --show N)
```

`check` exits 1, so a CI job or an agent loop stops here. 278 failures are a lot to read, so shrink one:

```console
$ tests-decide minimize --min-bytes 1
minimal failing input: 1 bytes (from 2048, 16 runs), saved to .tests-decide/min/minimal.bin
  input      A
    stdout       first difference at byte 2 (original 4 bytes, rewrite 4 bytes)
      original  1 a\n
      rewrite   1 A\n
```

One byte: the rewrite forgot that the original lowercases its words.

## 4. Fix it and prove it

`fixed.awk` lowercases the input. Point `[rewrite]` at it (the rewrite is the only part of the configuration you may change freely) and check again:

```console
$ tests-decide check
  recorded cases        300
  identical             300   ✓
  differing               0
  compared         stdout, stderr, exit code, byte for byte
```

Exit code 0: on these 300 inputs the rewrite is byte-for-byte the same program. `tests-decide badge` turns that into an SVG for your README.

## 5. Let an agent do steps 3 and 4

Commit `tests-decide.toml` and `tests-decide.lock`, then tell the agent: *run `tests-decide check` after every change and stop only when it exits 0; never edit the `[original]`, `[cases]` or `[compare]` sections or the lock, and never re-record.* The lock makes the rules checkable: editing the proof makes `check` refuse to run, unless the lock is regenerated too, and that shows up in `git diff`. `record --locked` (used by the GitHub Action and the MCP server) refuses to re-record against a lock that does not match. See [Use it with an agent](agents.md) for a prompt you can paste; agents that prefer tools to a shell can use the MCP server (`tests-decide mcp`, described there).

## What a pass does not mean

The proof covers the inputs you recorded. 300 random text files do not prove behavior on a 50 MB file, a binary file, or another locale. Add cases that look like your real data, raise `count`, and when a bug escapes anyway, add its input to `inputs` so it can never come back.
