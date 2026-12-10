# How is this different from…

tests-decide answers one question: *does this program behave exactly like that program, on these inputs?* Other tools answer neighbouring questions. This page says where each one fits, so you can pick the right one, or use two.

## …unit tests you write yourself

Your tests check the behavior you thought of. When you rewrite a program, the behavior that matters most is the behavior nobody wrote down: the odd flag, the empty input, the error message another script parses. tests-decide takes the original as the specification and generates the inputs, so it finds differences you did not think to test. It does not replace unit tests for new behavior: the original cannot tell you what the rewrite should do *better*.

## …snapshot or golden-file tests

A snapshot test stores an output once and compares later runs to it. tests-decide does the same with a recording of the original, with three differences that matter for rewrites:

- the recording is made by running the real original, on many inputs, not by hand;
- inputs are generated from a seed (or taken from your corpus) instead of being written one by one;
- a hash of the proof (`tests-decide.lock`) makes it detectable when someone edits the expectations to get a green check, which is the easy way out for an agent that is told "make the tests pass".

If you only have a handful of cases you wrote yourself, a snapshot test is simpler and enough.

## …differential fuzzers (cargo-fuzz, AFL, libFuzzer)

Fuzzers explore inputs guided by coverage, which finds inputs you would never generate. libFuzzer and cargo-fuzz need an in-process harness in the language of the code under test, and AFL can drive a standalone binary, but differential fuzzing always means writing the harness that runs both programs and compares them. tests-decide is black-box: it runs two *commands* and compares what they print, so the original can be a binary from 2009, a Python script or a closed tool, and the rewrite can be in any language. The price is that its inputs are random (or yours), not coverage-guided. They are complementary: let a fuzzer find the strange input, then add it to `inputs` so it stays proven forever.

## …property-based tests

A property test states a law ("decode(encode(x)) == x") and searches for counterexamples. For a rewrite the law is "same as the original", which is exactly what tests-decide checks, without needing the original to be a library you can call. `tests-decide minimize` plays the role of a shrinker: it reduces a failing input to a minimal one.

## …"it compiles" and "the tests pass"

A rewrite by a person or by an agent often compiles, passes its own tests, and still differs from the original on inputs nobody tried. tests-decide is the stopping rule for that situation: the work is done when `check` exits 0 on recordings of the original, and the rule cannot be weakened without showing up in `git diff`.

## What it does not do

- It does not prove behavior on inputs it has not seen (see [Limits](../README.md#limits)).
- It does not understand your program: it compares bytes (or pixels, frames, JSON values when you ask), so "same meaning, different bytes" is a failure unless you configure a looser comparison (`compare.replace`, `image`, `video`, `jsonl`).
- It does not explore state: each case is one run of one command. A program whose behavior depends on a long sequence of calls needs the sequence in the input.
