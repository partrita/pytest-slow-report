# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-30

### Changed

- **Rewritten in pure Rust** — the CLI is now a single statically linked binary (x86_64 Linux musl,
  710,744 B / 0.71 MB, stripped) with **zero dependencies** — no crates, no Python runtime, no libc and no
  C compiler needed. The v0.1.0 Python implementation remains in git history at tag `v0.1.0`.
- CLI parity preserved 1:1: `analyze` and `version`, every flag (`--top`, `--baseline`, `--regress-pct`,
  `--regress-ms`, `--format`, `--fail-on-regression`, `--output`, `--version`, `--help`), output-extension
  format inference, the text / Markdown / JSON report formats, help/usage/error messages and exit codes
  (`0`/`1`/`2`) are byte-identical to v0.1.0 output (only the embedded version string changed to `0.2.0`) —
  verified by a 109-case Python-vs-Rust parity harness (109/109 identical stdout, stderr, exit codes and
  generated files, including malformed-XML error messages/positions, unicode names, pipes/backticks/HTML
  escaping, retries, flaky candidates, empty reports and seeded random JUnit corpora). Deliberate
  difference: long options must be spelled out in full (argparse's unambiguous prefix abbreviation is not
  accepted).
- JUnit XML parsing: in-crate XML parser (no external crate) accepting `<testsuites>` / `<testsuite>` roots,
  namespaces and nested suites, comments, processing instructions, CDATA, predefined and numeric character
  references, attribute whitespace normalisation and `<testcase>` pre-order collection; malformed input
  reports expat-style messages and positions (`mismatched tag`, `no element found`, `unclosed token`,
  `junk after document element`, `duplicate attribute`, `undefined entity`, …), `<!ENTITY` declarations are
  rejected, and empty/non-JUnit/read errors carry the same wording as v0.1.0.
- Analysis and renderers unchanged: same aggregation (`classname::name` identity, per-report deduplication),
  per-file/per-class totals, baseline regressions (flagged only when both the absolute and relative
  threshold are exceeded), improvements, new/removed tests, failures/skipped lists and flaky detection with
  identical ordering and tie-breaks.
- Python-exact number handling in the crate: `sum()` over floats uses CPython 3.12's Neumaier compensation,
  `round(x, 1)` / `round(x, 3)` round the binary value half-to-even, `f"{x:,.1f}"` / `:+,.1f` / `:+.1f%` /
  `:g` formatting, `html.escape(quote=False)`, `str.center/rjust/ljust` padding and Python `repr()` /
  `float()` parsing reproduce v0.1.0 output byte-for-byte (empty reports keep integer `"total_ms": 0`).
- Crate layout: `Cargo.toml`, `src/lib.rs` + `lib`/`main`, `tests/` (Rust integration tests replace the
  pytest suite), obsolete Python packaging (`pyproject.toml`, `src/pytest_slow_report/`, pytest tests,
  wheel/sdist) removed.
- `examples/run_demo.sh` runs the Rust binary (`PYTEST_SLOW_REPORT_BIN` or `target/.../pytest-slow-report`)
  and all committed `examples/` outputs were regenerated for `0.2.0` (only the version string changed).
- `ci/ci.yml` rewritten for Rust CI: `cargo fmt --check`, `cargo clippy --all-targets -D warnings`,
  `cargo test --locked`, release build, demo-reproducibility diff, CLI exit-code smoke tests, and a static
  `x86_64-unknown-linux-musl` build job that uploads the binary as an artifact.

### Added

- **Benchmarks (Python v0.1.0 → Rust v0.2.0, warm median of 3 runs, byte-identical output):** synthetic
  deterministic JUnit XML (seed 20261230): three reports of 80,000 unique tests each (8.9 MB per file)
  across 120 modules / 5 classes with failures, errors, skips and retries.
  - `analyze run1.xml --top 20` text: **1.165 s → 0.412 s (2.8×)**
  - `analyze run1 run2 --baseline baseline.xml --top 20` text: **3.224 s → 1.051 s (3.1×)**
  - same inputs, JSON (10.9 MB output): **3.349 s → 1.101 s (3.0×)**
  - same inputs, Markdown: **3.056 s → 1.012 s (3.0×)**
  - same inputs `--fail-on-regression --regress-ms 50 --regress-pct 10`, JSON (exit 1): **3.324 s → 1.058 s (3.1×)**
  - `analyze run1 run2 --top 0` Markdown (9.2 MB output): **2.308 s → 0.750 s (3.1×)**
- 96 Rust tests (69 unit: XML parser, JUnit loader, classname split, aggregation, baseline comparison,
  flaky detection, Python-compatible formatting, renderers; 23 CLI end-to-end tests; 4 bundled demo/examples
  tests) replacing the v0.1.0 pytest suite (127 tests).
- Prebuilt static binary asset attached to the GitHub Release:
  `pytest-slow-report-x86_64-unknown-linux-musl`.

## [0.1.0] - 2026-12-30

### Added

- `pytest-slow-report analyze <junit.xml...> [--top N] [--baseline OLD.xml] [--regress-ms N] [--regress-pct N] [--format text|json|markdown] [--fail-on-regression] [--output FILE]`
  — parses pytest JUnit XML (`<testsuites>` or `<testsuite>` root, nested suites, namespaces) and reports
  the slowest tests, per-file and per-class cumulative time, baseline regressions (flagged only when
  both the absolute and the relative threshold are exceeded), improvements, new/removed tests,
  failures/skipped summary and flaky candidates across multiple reports or in-report retries.
- Output formats: plain text, PR-comment-ready Markdown and JSON; `--format` is inferred from
  `--output` when omitted (`.json`, `.md`).
- Exit codes: `0` success, `1` regression detected with `--fail-on-regression`, `2` input/option errors.
- Zero runtime dependencies (standard library only), Python 3.10+.
- Bundled examples (`examples/baseline.xml`, `current.xml`, `run2.xml`, `run_demo.sh`) with
  byte-reproducible committed outputs (`report.txt`, `report.md`, `report.json`).
- `ci/ci.yml` workflow (matrix on Python 3.10–3.13, ruff, pytest, demo reproducibility, CLI smoke tests).
