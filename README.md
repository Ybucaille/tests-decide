<p align="center">
  <img src="docs/assets/logo.svg" width="120" height="120" alt="tests-decide logo: a toothed terracotta crown around an equals sign">
</p>

<h1 align="center">tests-decide</h1>

<p align="center"><b>Prove your rewrite behaves exactly like the original. Black-box, byte for byte.<br>For rewrites by people or by coding agents. You don't need the original's source.</b></p>

<p align="center">
<a href="https://github.com/Ybucaille/tests-decide/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Ybucaille/tests-decide/ci.yml?branch=main&style=flat&colorA=0d1117&label=ci" alt="CI status"></a>
<a href="https://github.com/Ybucaille/tests-decide/stargazers"><img src="https://img.shields.io/github/stars/Ybucaille/tests-decide?style=flat&colorA=0d1117&colorB=3fb950&label=stars" alt="GitHub stars"></a>
<a href="#license"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-0d1117?style=flat&colorA=0d1117&colorB=3fb950" alt="MIT or Apache-2.0"></a>
<a href="https://ko-fi.com/pivuche"><img src="https://img.shields.io/badge/support-ko--fi-0d1117?style=flat&colorA=0d1117&colorB=db61a2" alt="Support on Ko-fi"></a>
<a href="https://crates.io/crates/tests-decide"><img src="https://img.shields.io/crates/v/tests-decide?style=flat&colorA=0d1117&colorB=3fb950&label=crates.io" alt="crates.io version"></a>
<a href="https://github.com/Ybucaille/tests-decide/releases/latest"><img src="https://img.shields.io/github/v/release/Ybucaille/tests-decide?style=flat&colorA=0d1117&colorB=3fb950&label=release" alt="latest release"></a>
</p>

> Coding agents made rewriting cheap. The hard part is the question that comes after: **is it the same program?**
> tests-decide runs the original on thousands of inputs, records what it did, replays the same inputs on your rewrite, and runs everything and reports, for every case that differs, the first byte that differs.
> No model inside, no tolerance thresholds, no "close enough".

<p align="center">
  <img src="docs/assets/hero.svg" width="880" alt="tests-decide check on GNU wc 9.4 vs uutils wc: 1000 cases, 316 identical, 684 differing; the first difference is a single 0xc1 byte that GNU wc 9.4 fails to count as a word, a GNU bug fixed in 9.5">
</p>

**Contents:** [Why](#why) · [Install](#install) · [Try it in 60 seconds](#try-it-in-60-seconds) · [Results](#results) · [How it works](#how-it-works) · [Configuration](#configuration) · [Use it with an agent](#use-it-with-an-agent) · [Performance](#performance) · [Roadmap](#roadmap) · [Limits](#limits) · [Sponsors](#sponsors) · [License](#license)

## Why

- **Done means same behavior, not "it compiles" or "the tests I wrote pass".** `check` exits 0 only when every recorded case matches on every stream you did not set to `ignore` (stdout, stderr, exit code, and the output file if you use `{output}`).
- **Black-box.** The original can be a binary from 2009, a shell pipeline, a Python script or a closed-source tool. If it runs, it can be the oracle.
- **Any target language.** Rust, Zig, Go, C, TypeScript. tests-decide only sees processes.
- **Reproducible.** Generated inputs come from a fixed seed, recordings are plain JSON lines, and every case is hashed: if an input changes after recording, `check` refuses to run.
- **Finds real divergences.** On GNU `wc` 9.4 it finds a word-counting bug that upstream fixed in 9.5 ([Results](#results)).

See also [how this differs from snapshot tests, fuzzers and property tests](docs/comparison.md).

## Install

```sh
# from crates.io (Rust 1.88 or later)
cargo install --locked tests-decide

# or a prebuilt binary, sha256 checked (Linux x86_64, macOS arm64 and x86_64)
curl -fsSL https://raw.githubusercontent.com/Ybucaille/tests-decide/main/install.sh | sh

# or, if you use cargo-binstall
cargo binstall tests-decide
```

The binaries are attached to each [release](https://github.com/Ybucaille/tests-decide/releases). Linux and macOS (both run in CI). Windows builds and has a smoke test in CI; commands run through `sh -c` by default (Git for Windows provides `sh`); set `shell = "cmd"` or `shell = "powershell"` on `[original]` and `[rewrite]` (part of the lock for the original) to run native Windows commands instead (smoke-tested in CI). Limits: with `cmd`, a case path containing `%` or `!` is refused (cmd would expand it); with `powershell`, `-Command` reports only 0 or 1 as exit code, so end your command with `; exit $LASTEXITCODE` if the exact code matters. A timeout kills the whole process tree with `taskkill`.

## Try it in 60 seconds

For a walk-through of a whole rewrite (a failing first attempt, a one-byte minimal case, the fix), see the [tutorial](docs/tutorial.md). A compiled rewrite is in [`examples/python-to-rust`](examples/python-to-rust/run.sh): a Python script and its Rust port, proven identical on 1,000 inputs in one `sh` script.

The repository ships a fake port of `cat` with one planted bug: it prints a stray newline on empty input. tests-decide must catch it.

```sh
git clone https://github.com/Ybucaille/tests-decide && cd tests-decide
cargo build --release
cd examples/planted-bug
../../target/release/tests-decide record     # runs the original on 1000 generated cases
../../target/release/tests-decide check      # replays them on the port; exits 1
```

```
  recorded cases       1000
  identical             985
  differing              15
  compared         stdout, stderr, exit code, byte for byte

✗ generated #0 (seed 1)  (0 bytes, sha256 e3b0c44298fc…)
    stdout       first difference at byte 0 (original 0 bytes, rewrite 1 bytes)
      original
      rewrite   \n
```

<p align="center">
  <img src="docs/assets/demo.gif" width="760" alt="Terminal recording: tests-decide record, then check reports 15 of 1000 cases differ with the first differing byte; after the fix, 1000 of 1000 identical and exit code 0">
</p>

### With your own program

```sh
mkdir demo && cd demo
tests-decide init                 # writes tests-decide.toml
```

Edit the two commands, for example your Rust `cat` against the real one:

```toml
[original]
run = "cat -A {input}"

[rewrite]
run = "./target/release/my-cat -A {input}"

[cases]
inputs   = "corpus/**/*"                                          # your own files, if any
generate = { kind = "bytes", count = 1000, max_size = "8KiB", seed = 1 }
```

Then `tests-decide record` and `tests-decide check`. `check` exits 0 when every case matches, 1 when something differs, and 2 when tests-decide itself cannot run (missing config, lock or recording, a changed input). A rewrite that is missing or crashes counts as differing.

## Results

GNU coreutils 9.4 against [uutils coreutils](https://github.com/uutils/coreutils) 0.13, 1,000 generated inputs per command (seed 1, up to 8 KiB each). The full report, with 41 invocations of 32 commands and a proof badge for each, is in [`examples/coreutils/REPORT.md`](examples/coreutils/REPORT.md); CI regenerates it and fails if it drifts. Reproduce it with [`examples/coreutils/run.sh`](examples/coreutils/run.sh).

| Command | Inputs | Identical |
|---|---|---|
| `cat -A` | random bytes | **1000 / 1000** ✓ |
| `cut -d' ' -f2,4` | text lines | **1000 / 1000** ✓ |
| `base64` | random bytes | **1000 / 1000** ✓ |
| `fold -w 17 -s` | text lines | **1000 / 1000** ✓ |
| `nl -ba` | text lines | **1000 / 1000** ✓ |
| `tac` | text lines | **1000 / 1000** ✓ |
| `od -c` | random bytes | **1000 / 1000** ✓ |
| `wc` (stdin) | text lines | **1000 / 1000** ✓ |
| `LC_ALL=C sort` | text lines | **1000 / 1000** ✓ |
| `LC_ALL=C uniq -c` | text lines | **1000 / 1000** ✓ |
| `head -n 3` | text lines | **1000 / 1000** ✓ |
| `tail -n 3` | text lines | **1000 / 1000** ✓ |
| `expand -t 4` | text lines | **1000 / 1000** ✓ |
| `unexpand -a` | text lines | **1000 / 1000** ✓ |
| `paste -s -d,` | text lines | **1000 / 1000** ✓ |
| `md5sum` | random bytes | **1000 / 1000** ✓ |
| `sha256sum` | random bytes | **1000 / 1000** ✓ |
| `cksum` | random bytes | **1000 / 1000** ✓ |
| `wc FILE` | random bytes | **316 / 1000** ✗ GNU 9.4 bug, see below |

The `wc` cases differ in the word count: GNU `wc` 9.4 does not count a non-printable byte (such as `0x00`, `0x7f` or `0xc1`) as part of a word, and uutils does. Here uutils is right. This is a known GNU bug, fixed in coreutils 9.5 ([NEWS](https://lists.gnu.org/archive/html/coreutils-announce/2024-03/msg00000.html): "wc no longer fails to count unprintable characters as parts of words"), and Ubuntu 24.04 still ships 9.4. That is the point of an oracle: it tells you *that* two programs differ and exactly where, and you decide which one is wrong. Before calling a difference a bug in the rewrite, check that the original is the version you mean to match.

### sd against sed

[sd](https://github.com/chmln/sd) 1.0.0 (Rust) against GNU sed 4.9 (`LC_ALL=C sed -E`), 1,000 generated text files per rule, both reading the case on stdin. sd is not a sed clone, so this is a test of how far it can stand in for sed on find and replace. Reproduce it with [`examples/sd-vs-sed/run.sh`](examples/sd-vs-sed/run.sh).

| sed -E | sd | Identical |
|---|---|---|
| `s/ab/X/g` | `'ab' 'X'` | **1000 / 1000** ✓ |
| `s/[0-9]+/#/g` | `'[0-9]+' '#'` | **1000 / 1000** ✓ |
| `s/^(.)/>\1/` | `'^(.)' '>$1'` | **1000 / 1000** ✓ |
| `s/ +/ /g` | `' +' ' '` | **1000 / 1000** ✓ |
| `s/([a-z])([A-Z])/\2\1/g` | `'([a-z])([A-Z])' '$2$1'` | **1000 / 1000** ✓ |
| `s/a/$/g` | `'a' '$$'` | **1000 / 1000** ✓ |
| `s/x*/-/g` | `'x*' '-'` | 318 / 1000 ✗ |

Only the pattern that can match the empty string differs. `tests-decide minimize --case 2 --min-bytes 1` (case #0 is the empty input) shrinks a failing case to its essence: the input `\n` gives `-\n` with sed and `-\n-` with sd, because sd also matches the empty string after the final newline and sed does not. The empty input shows the same thing (sed prints nothing, sd prints `-`).

### ripgrep against grep

[ripgrep](https://github.com/BurntSushi/ripgrep) 15.1.0 (Rust) against GNU grep 3.12 (`LC_ALL=C grep -E`), 1,000 generated text files per flag set, both reading the case on stdin. Reproduce it with [`examples/rg-vs-grep/run.sh`](examples/rg-vs-grep/run.sh).

| grep -E | rg | Identical |
|---|---|---|
| `'ab'` | `'ab'` | **1000 / 1000** ✓ |
| `-n 'ab'` | `-n 'ab'` | **1000 / 1000** ✓ |
| `-n '[0-9]+'` | `-n '[0-9]+'` | **1000 / 1000** ✓ |
| `-n '^a\|b$'` | `-n '^a\|b$'` | **1000 / 1000** ✓ |
| `-n -i 'ab'` | `-n -i 'ab'` | **1000 / 1000** ✓ |
| `-n -w 'ab'` | `-n -w 'ab'` | **1000 / 1000** ✓ |
| `-n -v 'ab'` | `-n -v 'ab'` | **1000 / 1000** ✓ |
| `-o '[a-z]+'` | `-o '[a-z]+'` | **1000 / 1000** ✓ |
| `-c 'a'` | `-c 'a'` | 735 / 1000 ✗ |

The only difference is `-c` on input with no match: grep prints `0`, ripgrep prints nothing (and exits 1 in both cases).

### bat against cat

[bat](https://github.com/sharkdp/bat) 0.27.0 (Rust) against GNU cat 9.4, 1,000 generated inputs per mode, files given as an argument. bat is not a cat clone: this shows how far it goes as a drop-in when its output is a pipe, and where its formatting flags start. Reproduce it with [`examples/bat-vs-cat/run.sh`](examples/bat-vs-cat/run.sh).

| cat | bat | Inputs | Identical |
|---|---|---|---|
| (none) | `--plain` | text lines | **1000 / 1000** ✓ |
| (none) | `--plain` | random bytes | **1000 / 1000** ✓ |
| `-A` | `--show-all --plain` | random bytes | 23 / 1000 ✗ |
| `-n` | `--number --style=numbers` | text lines | 12 / 1000 ✗ |

When its output is not a terminal, bat is a byte-exact `cat`, including on binary data (with or without `--plain`; on a terminal it refuses binary files). The two flags that format output differ by design, and `minimize` names how: for the single byte `0xC1`, `cat -A` prints `M-A` and bat prints `\xC1`; for the input `t` with no final newline, `cat -n` prints `     1<TAB>t` and bat prints `   1 t` plus a newline it adds.

### choose against awk

[choose](https://github.com/theryangeary/choose) 1.3.7 (Rust) against GNU awk 5.2.1, 1,000 generated text files per field selection, both reading the case on stdin. choose is not an awk clone: this shows where selecting fields gives the same bytes. Reproduce it with [`examples/choose-vs-awk/run.sh`](examples/choose-vs-awk/run.sh).

| awk | choose | Identical |
|---|---|---|
| `{print $1}` | `0` | **1000 / 1000** ✓ |
| `{print $2}` | `1` | **1000 / 1000** ✓ |
| `{print $2, $4}` | `1 3` | **1000 / 1000** ✓ |
| `{print $NF}` | `-1` | 453 / 1000 ✗ |
| fields 2 to 4, space-separated | `1:3` | 22 / 1000 ✗ |

Both failures come from lines with fewer fields than selected (none at all, for `$NF`), and `minimize` shrinks them to one byte: on an input holding a single tab, `awk '{print $NF}'` prints the line itself (there are no fields, so `$NF` is `$0`) and `choose -1` prints an empty line; and when a range runs past the last field, awk still prints a separator for each missing field while choose prints only what exists.

### uutils diffutils against GNU diffutils

[uutils diffutils](https://github.com/uutils/diffutils) 0.6.0, the release on crates.io (Rust; the development branch is newer, see below), against GNU diffutils, 1,000 generated inputs per row, run in the POSIX locale (`LC_ALL=C`, where GNU's messages are plain ASCII). Each input is compared with a modified copy of itself, so every case has a difference to report: its lines reversed with one line appended for `diff`, and one byte appended or prepended for `cmp`. Timestamps in `diff` headers are blanked with `compare.replace` (in both the ISO form and the ctime form). The table gives two references, because the answer depends on the GNU version; each script run prints the reference version and the locale it used. Reproduce it with [`examples/diffutils/run.sh`](examples/diffutils/run.sh).

| GNU | uutils | Identical, GNU 3.10 | Identical, GNU 3.12 |
|---|---|---|---|
| `diff` (normal) | `diffutils diff` | 401 / 1000 ✗ | 401 / 1000 ✗ |
| `diff -u` | `diffutils diff -u` | 605 / 1000 ✗ | 605 / 1000 ✗ |
| `diff -c` | `diffutils diff -c` | 605 / 1000 ✗ | 605 / 1000 ✗ |
| `diff -q` | `diffutils diff -q` | **1000 / 1000** ✓ | **1000 / 1000** ✓ |
| `cmp` (second file one byte longer) | `diffutils cmp` | 0 / 1000 ✗ | **1000 / 1000** ✓ |
| `cmp` (second file starts with another byte) | `diffutils cmp` | 990 / 1000 ✗ | **1000 / 1000** ✓ |
| `cmp -l` (same) | `diffutils cmp -l` | 0 / 1000 ✗ | **1000 / 1000** ✓ |

What is left once the version and the locale are accounted for (`minimize` shrinks each to a few bytes):

- **A redundant range in normal diffs (fixed on uutils main, not yet released).** When a hunk adds one line, GNU (3.10 and 3.12 alike) prints `0a1` and uutils 0.6.0 prints `0a1,1`; uutils `main` (74864b7) prints `0a1` like GNU, so this one is already fixed upstream and will go away with the next uutils release.
- **Which edit script.** On some inputs both tools print a valid but different script (different hunks), in every output format; `-u` and `-c` agree on the same 605 cases.

Two things that look like differences but are not uutils bugs:

- **`cmp` messages depend on the GNU version.** GNU 3.10 prints `cmp: EOF on other after byte 100, in line 1`, with the file name unquoted; GNU 3.12 quotes it with plain quotes in the POSIX locale (`'other'`, as uutils does) and with Unicode quotes (`‘other’`) in a UTF-8 locale. Against 3.10, uutils differs on every EOF message (the `differ: char 1, line 1` messages are the same in both).
- **`diff -c` dates depend on the locale.** In the POSIX locale GNU prints the header time as `Thu Dec 10 05:15:47 2026`, in a UTF-8 locale as the ISO form `-u` uses, and uutils always prints the ISO form. The comparison above blanks both forms, so it measures the rest; with the dates left in, every `-c` case differs in the POSIX locale.

### fd against find

[fd](https://github.com/sharkdp/fd) 10.5.2 (Rust) against GNU find 4.9.0, 200 generated directory trees per query (each case is a text file whose first 40 lines become file names, `_` meaning a directory level), output sorted so only the set of paths counts. Reproduce it with [`examples/fd-vs-find/run.sh`](examples/fd-vs-find/run.sh).

| find | fd | Identical |
|---|---|---|
| `-type f` | `--type f` | **200 / 200** ✓ |
| `-mindepth 1 -type d` | `--type d` | **200 / 200** ✓ |
| `-mindepth 1` | (no filter) | **200 / 200** ✓ |
| `-mindepth 1 -maxdepth 1` | `--max-depth 1` | **200 / 200** ✓ |
| `-type f -name '*a*'` | `--type f --glob '*a*'` | 71 / 200 ✗ |

The differing query is the one with a pattern: for a file named `A`, fd lists it and find does not, because fd matches case-insensitively when the pattern is all lowercase (its "smart case"), and `find -name` is always case-sensitive. (fd is run with `--hidden --no-ignore`, so its default ignore rules do not apply.)

### jq against jaq

[jq](https://github.com/jqlang/jq) 1.7.1 (C, Ubuntu 24.04 package) against [jaq](https://github.com/01mf02/jaq) 3.2.0 (Rust), 1,000 generated JSON cases per filter: 999 documents plus the empty file (`kind = "json"`, seed 1, up to about 4 KiB, nested containers, escapes, unicode, numbers from `1e-20` to `1e319`; no whitespace, nesting depth around 6). Reproduce it with [`examples/jq-vs-jaq/run.sh`](examples/jq-vs-jaq/run.sh).

| `jq -c FILTER` | Identical |
|---|---|
| `[.. \| strings] \| length` | **1000 / 1000** ✓ |
| `[.. \| type]` | **1000 / 1000** ✓ |
| `keys? // empty` | **1000 / 1000** ✓ |
| `[.. \| numbers] \| length` | **1000 / 1000** ✓ |
| `.` | 318 / 1000 ✗ |
| `[.. \| numbers] \| sort` | 318 / 1000 ✗ |
| `[.. \| numbers] \| add` | 321 / 1000 ✗ |

Structure, strings and types match everywhere. The differences are all about numbers. jq 1.7 canonicalizes number literals (`82e4` becomes `8.2E+5`, `17e-6` becomes `0.000017`, `1e0` becomes `1`) and jaq copies them as written. On computed results jq prints `1e+205` and jaq `1e205`, and an integer-valued sum is `-4619051003574447` in jq and `-4619051003574447.0` in jaq. A few cases are real divergences: when a sum overflows, jq prints the largest double (`1.7976931348623157e+308`) and jaq prints `Infinity`, which is not valid JSON. Whether any of this matters depends on who reads the output, which is the point: tests-decide tells you where two programs differ, and you decide whether to match them or hide the difference with `compare.replace`.

## How it works

<p align="center">
  <img src="docs/assets/how-it-works.svg" width="880" alt="Cases go to the original (record) and to the rewrite (check). The recording and the replay are compared; check passes only with 0 differing cases.">
</p>

1. **Cases.** Your own files (`inputs`, a glob) and generated ones (`generate`). Generated cases always include the empty input, a 1-byte input and a max-size input, and lean toward small sizes, where most edge cases live.
2. **`record`** runs the original on each case through a shell (`sh -c` by default, see `shell`), with `{input}` replaced by the quoted path, or the case piped on stdin with `stdin = true`. It saves stdout, stderr, exit code and timeouts to `.tests-decide/recordings.jsonl`, with the sha256 of each input. It then runs the original again on up to 25 of the cases and warns if the results differ: a nondeterministic original cannot be proven against (`record --no-rerun` skips this for a very slow original).
3. **`check`** verifies each input is unchanged, runs the rewrite on it, and compares. For each differing case it prints the first differing byte with context (and its line and column when it is past the first line: for a program that prints one line per step, such as an emulator or a simulation, that line is the step where the two diverge), escaping non-printable bytes so binary output stays exact. It exits `0` when everything matches, `1` when something differs and `2` when tests-decide itself cannot run, so it works as a CI gate as is.

## Configuration

```toml
[original]
run = "gzip -c {input}"     # shell command; {input} = path of the case
stdin = false               # true: pipe the case on stdin instead
shell = "sh"                # sh | cmd | powershell (the shell that runs `run`)
timeout_ms = 10000          # a timeout is recorded and must happen on the rewrite too
max_output_bytes = "64MiB"  # a program printing more is stopped; recorded too (memory guard). The original's value applies to both

[rewrite]
run = "./target/release/mygzip -c {input}"

[cases]
inputs = "corpus/**/*"
generate = { kind = "bytes", count = 5000, max_size = "1MiB", seed = 42 }   # kind: bytes | lines | json
variants = ["-n", "-b", "-s"]   # optional: run every case once per entry; {variant} in `run` becomes the entry

[compare]
stdout = "exact"            # exact | ignore | jsonl (one JSON value per line, compared by value)
stderr = "exact"
exit_code = "exact"
replace = [{ pattern = "pid \\d+", with = "pid N" }]   # hide what legitimately varies (regex, stdout and stderr)
output = "exact"            # the file the program writes to {output}: exact | image | video | ignore
json_tolerance = 0         # stdout = "jsonl" only: allowed float difference (absolute or relative), 0 to below 1
image_tolerance = 0         # output = "image" or "video": allowed difference per colour channel (0-255)
audio_tolerance = 0         # output = "audio": allowed difference per sample, 0 to below 1 (full scale is 1.0)
```

**Options.** `variants` runs every case once per entry, with `{variant}` replaced in `run` by the entry as shell text (not quoted: `"-n -b"` is two options). Cases are labelled `name [variant]`, so a failure tells you which option set broke, and `minimize` prints the variant of the case it shrank. `{variant}` must appear in both commands, and `variants` must be set whenever it does. A variant cannot contain `{input}`, `{output}` or `{variant}`, and each one must be unique. Variants are part of `[cases]` and of every recorded case, so the lock covers them (they are shell text: review changes to them like code). `minimize --case N` counts every input once per variant, in that order.

**Traces and floats.** `stdout = "jsonl"` parses each line as JSON and compares values, not bytes, so key order and number spelling (`1.0` vs `1`) do not matter, and with `json_tolerance = 1e-9` floats may differ by that much. Integers written without a decimal point or exponent are compared digit for digit (any size); if either side is written as a float, both are compared as floats. Line structure stays strict: the same lines, blank lines, final newline and line endings, and the same whitespace around each value. A line with a repeated key in one object is reported, not collapsed. A failure names the path: `line 2: $.pos[1]: original 2.5, rewrite 2.6`. Use it for simulations and solvers that print one state per step.

**Programs that write a file** (an image renderer, a compressor, an exporter): put `{output}` in the command. tests-decide replaces it with a path in an emptied scratch directory (the same path on every run), named `output_name` (default `out.bin`, set `output_name = "out.png"` when the tool picks the format from the extension), and compares the file afterwards. With `output = "image"` both files are decoded (PNG, BMP, GIF) and compared pixel by pixel; animated GIFs must have the same number of frames and every frame is compared (`frame 3 of 3: …`), but not the frame delays or loop count, so two PNG encoders that draw the same picture pass, and a real difference is reported at its first pixel: `333 of 333 pixels differ (largest channel delta 248.0 of 255); first at x=0, y=0: original rgba[…], rewrite rgba[…]`. When pixels differ, `check` also writes a PNG for each of the first 50 failing cases (same size, up to 4 megapixels) to `.tests-decide/diffs/` with three panels, **original | difference | rewrite** (matching pixels dimmed, differing pixels red), and prints its path. See [`examples/image-diff/run.sh`](examples/image-diff/run.sh).

**Videos.** `output = "video"` decodes both files with `ffmpeg` (any version that accepts `-fps_mode` or `-vsync`; checked when the config loads) into 8-bit RGBA frames and compares them as they stream: same frame count, same size for every frame, and every channel (alpha included) within `image_tolerance`. The first difference is named (`3 of 10 frames differ; frame 3: first difference at x=0, y=0 (…)`). A re-encode into another codec or container that keeps the pictures passes. Not compared: timestamps, audio, bit rate, metadata; the first video stream is the one that counts, deeper-than-8-bit samples are reduced to 8, and the colour tags a file carries are applied by ffmpeg when it converts to RGB, so two files that differ only in their tag can differ. A file ffmpeg cannot fully decode (truncated, corrupt) fails the case instead of ending early. There is no time limit on the decoding, and both files are also written to the temporary directory while they are compared.

**Audio.** `output = "audio"` decodes both files with `ffmpeg` into 64-bit float samples (exact for any integer depth up to 32 bits) and compares them as they stream: same sample rate, same channel count, same length, and every sample within `audio_tolerance` (absolute; 0 means sample for sample after decoding, and a lossless re-encode, say WAV to FLAC, passes). A rate or channel layout that changes in the middle of a file is converted by ffmpeg to the first one, without a word. The first difference is named with its frame, time and channel. Not compared: container, codec, tags, video; the first audio stream is the one that counts. A lossy re-encode (MP3, AAC) changes samples: use a tolerance, or compare before the lossy step. Like video, it has no time limit and writes both files to the temporary directory while comparing.

| Command | What it does |
|---|---|
| `tests-decide init` | Write a starter `tests-decide.toml` |
| `tests-decide record` | Run the original on every case and save what it did |
| `tests-decide check [--show N] [--json]` | Replay on the rewrite, print the first N differing cases, exit 1 if any differ. `--json` prints the report instead (exact counts, first 50 failures) |
| `tests-decide -j N record` / `check` | Run N cases at once (default 1, capped at 4 times the CPU count; `{output}` programs stay sequential). Same results as sequential for programs that do not share files between runs and are not timing-sensitive (a timeout caused by load is recorded as part of the proof: use `-j 1` if `record` reports timeouts) |
| `tests-decide minimize [--case N] [--max-runs N] [--min-bytes N]` | Shrink a failing case until no single byte can be removed and the rewrite still differs from the original (delta debugging; runs both programs live, so the original must be available) |
| `tests-decide badge [-o FILE] [--label TEXT]` | Write an SVG proof badge from the last `check` |
| `tests-decide mcp` | Serve `record`, `minimize` and `check` as MCP tools on stdio |

### Lockfile: a pass you can trust

`record` also writes `tests-decide.lock` next to the config (commit it): a hash of `[original]`, `[cases]` and `[compare]`, everything that defines "identical", and a hash of the recording (without machine-specific paths). `check` refuses to run without a lock, if the recording was edited, or if that part of the config changed since `record`; only `[rewrite]` may change freely. `record --locked` (used by the GitHub Action and by the MCP `record` tool) refuses to re-record when the committed lock does not match the config, so re-recording cannot loosen the proof either. The point is to stop an agent from "fixing" a failure by editing the proof instead of the code. A plain `record` rewrites the lock: the protection comes from committing it and reviewing its diff.

The lock is a hash, not a signature: someone who rewrites config, recording and lock together can still do it, so review changes to `tests-decide.toml` and `tests-decide.lock` like code. The recording stays in `.tests-decide/` (not committed), so CI runs `record --locked` on the original first.

### Proof badge and GitHub Action

In GitHub Actions, `check` also appends a verdict to the job summary (`$GITHUB_STEP_SUMMARY`): identical or not, and the first failing cases in collapsed blocks.

`tests-decide badge` turns the last `check` into a flat SVG (`1000/1000 identical` in green, `15/1000 differ` in red). It is generated locally from the report in `.tests-decide/report.json`: no service, nothing to host. Commit it, or let CI publish it:

```yaml
- uses: actions/checkout@v4
- uses: Ybucaille/tests-decide@main
  with:
    working-directory: .
    badge: docs/proof.svg      # then commit or upload this file
```

| Input | Default | Meaning |
|---|---|---|
| `working-directory` | `.` | Directory that contains the configuration |
| `config` | `tests-decide.toml` | Path of the configuration, relative to `working-directory` (so is `badge`) |
| `record` | `true` | Run `record --locked` first; `true` or `false` exactly. With `false` the recording must already be in the working tree (an earlier step, a cache or an artifact: `.tests-decide/` is not committed) and the original need not be installed |
| `jobs` | `1` | Cases run in parallel (`-j`) |
| `show` | `5` | Failing cases printed in full (the job summary keeps the first five) |
| `badge` | `tests-decide-badge.svg` | SVG proof badge to write; empty to skip |

The action builds tests-decide from the ref you wrote after `uses:` (about a minute on a cold runner), runs `record --locked` (the original must be available in CI, and the committed lock must match the config), runs `check`, writes the badge, and fails the job when anything differs. This repository's CI runs it against a passing and a failing example on every push.

## Use it with an agent

`check` is a stopping rule the agent cannot change without it showing up in `git diff`. Paste this into Claude Code, Codex or Cursor:

```text
Port <tool> to Rust in ./port. The original is `<command>`.
The proof is already set up (tests-decide.toml and tests-decide.lock): do not edit either, and never re-record.
You are done only when `tests-decide check` exits 0. When a case differs, fix the cause in the port.
```

Or give the agent tools instead of a shell command. `tests-decide mcp` is an MCP server (stdio) with three tools:

```json
{ "mcpServers": { "tests-decide": { "command": "tests-decide", "args": ["mcp", "--config", "tests-decide.toml"] } } }
```

`record` runs the original on every case. `minimize` shrinks the first failing case to a minimal counterexample. `check` replays the rewrite and returns `done: true` only when every case is identical; otherwise it returns the first differing cases with the first differing byte and tells the agent to fix the rewrite, not the recording. Claude Code: `claude mcp add tests-decide -- tests-decide mcp`.

For a step-by-step guide see [docs/agents.md](docs/agents.md).

## Performance

10,000 generated cases (random bytes up to 8 KiB) through `sha256sum` on both sides, on a 4-vCPU Intel Xeon at 2.3 GHz, release build. Reproduce it with [`examples/bench/run.sh`](examples/bench/run.sh).

| | `record` | `check` |
|---|---|---|
| `-j 1` | 25.5 s | 23.7 s |
| `-j 4` | 8.9 s | 7.6 s |
| `-j 16` | 9.0 s | 7.4 s |

That is about 2.5 ms per case sequentially, almost all of it starting `sh` and the program, and it scales with the number of cores. Peak memory stayed around 60 MiB (outputs are compared as each case finishes), and the cases plus the recording took 58 MB on disk. A bare shell loop running `sha256sum` once per file took 15.4 s (1.5 ms per case) on the same machine: the extra millisecond per case is the `sh -c` wrapper plus reading, hashing, comparing and storing the outcome.

## Roadmap

| | Feature |
|---|---|
| ✅ v0.1 | `init`, `record`, `check`; stdout, stderr and exit code, byte for byte; seeded generator; timeouts; CI gate |
| ✅ v0.2 | `output = "audio"` (sample by sample, through ffmpeg), `output = "video"` (frame by frame, through ffmpeg, with a visual diff of the first differing frame), `stdout = "jsonl"` with `json_tolerance` (JSON-state traces, see [`examples/float-trace`](examples/float-trace/run.sh)), `{output}`, pixel comparison for PNG, BMP and GIF with a visual diff, lockfile, `compare.replace`, JSON generator, badge, GitHub Action, MCP server, `minimize`, `-j`, `check --json` |
| 🔜 next | a spectrogram diff for audio; more case studies |
| 🔜 later | a visual diff for videos whose frame sizes differ |

## Limits

- **You only prove what you recorded.** Inputs no case covers are not proven. More cases and your own corpus help; nothing makes it exhaustive.
- **Deterministic programs only.** Output that depends on time, randomness, PIDs or absolute paths will differ for honest reasons. Hide the varying part with `compare.replace` (a Rust-syntax regex, no `\p{..}` classes, rewritten on both sides before comparing; it is part of the lock, so it cannot be added after a failure without re-recording), or set the stream to `ignore`.
- **A rewrite that cheats can pass.** `[rewrite].run` can point at the original, or replay the recording. tests-decide proves behavior on the cases, not honesty; the lock only protects the proof itself.
- **Behavior, not speed, concurrency or security.** Those need their own tests.
- **Don't use a rewrite to change a license.** A port that matches the original's behavior case by case is still closely tied to it. Keep the original license unless you truly wrote it from scratch.

## Sponsors

tests-decide is built and maintained by one person, [Yann Bucaille](https://github.com/Ybucaille). If it saved you a migration week, you can [sponsor it on GitHub](https://github.com/sponsors/Ybucaille) or [support it on Ko-fi](https://ko-fi.com/pivuche).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
