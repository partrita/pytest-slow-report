# pytest-slow-report

[![CI](https://github.com/partrita/pytest-slow-report/actions/workflows/ci.yml/badge.svg)](https://github.com/partrita/pytest-slow-report/actions/workflows/ci.yml)
[![GitHub release](https://img.shields.io/github/v/release/partrita/pytest-slow-report?color=blue)](https://github.com/partrita/pytest-slow-report/releases)
[![Rust 1.80+](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust&logoColor=white)](Cargo.toml)
[![pure Rust](https://img.shields.io/badge/pure%20Rust-single%20binary-brightgreen.svg)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/license-MIT-yellow.svg)](LICENSE)

**Your CI got three minutes slower this week and nobody knows which test did it.**

`pytest-slow-report` **v0.2.0 — a pure Rust rewrite (single static binary)** — reads the JUnit XML pytest
already writes (`pytest --junitxml=report.xml`) and tells you, offline and with **zero dependencies**
(no crates, no Python runtime, no libc):

- the **slowest N tests** and their share of total test time,
- **cumulative time per file and per class**,
- **regressions against a baseline run** — a test is flagged only when it got slower by **both** an
  absolute (`--regress-ms`, default `100` ms) and a relative (`--regress-pct`, default `20`%) threshold,
- a **skipped / failed / error summary** with failure messages,
- **flaky candidates** — a test that passed in one report and failed/errored in another (or was
  retried inside one report) — when you pass multiple JUnit files.

Output is plain **text**, PR-comment-ready **Markdown**, or **JSON**. Exit code `1` with
`--fail-on-regression` turns the comparison into a CI gate.

<sub>v0.2.0 is a pure Rust rewrite of the v0.1.0 Python CLI (the Python baseline is preserved at git tag `v0.1.0`).
The crate has **zero dependencies** — no C compiler, no Python runtime, no libc (the release asset is a
~0.71 MB statically linked x86_64 Linux musl binary). Fully offline; nothing is uploaded anywhere.</sub>

## Install

**Prebuilt static binary (Linux x86_64, musl — no libc, no Python):** download the
`pytest-slow-report-x86_64-unknown-linux-musl` asset from the
[v0.2.0 release](https://github.com/partrita/pytest-slow-report/releases/tag/v0.2.0), `chmod +x` it and run it:

```bash
curl -LO https://github.com/partrita/pytest-slow-report/releases/download/v0.2.0/pytest-slow-report-x86_64-unknown-linux-musl
chmod +x pytest-slow-report-x86_64-unknown-linux-musl
mv pytest-slow-report-x86_64-unknown-linux-musl ~/.local/bin/pytest-slow-report
pytest-slow-report analyze junit.xml --top 10
```

**From source** (Rust 1.80+):

```bash
git clone https://github.com/partrita/pytest-slow-report && cd pytest-slow-report
cargo build --release            # target/release/pytest-slow-report
# or a fully static musl build:
rustup target add x86_64-unknown-linux-musl
cargo build --release --target x86_64-unknown-linux-musl
```

## Quick start

```bash
pytest-slow-report analyze <junit.xml...> [--top N] [--baseline OLD.xml] [--regress-ms N] [--regress-pct N]
                            [--format text|json|markdown] [--fail-on-regression] [--output FILE]
pytest-slow-report version
```

```bash
# 1) Where did the time go? Top 15 slowest tests of the current run
pytest-slow-report analyze junit.xml --top 15

# 2) Compare against the baseline from main and gate CI on regressions
pytest-slow-report analyze junit.xml --baseline baseline.xml --fail-on-regression

# 3) Retried suite? Pass every report: tests that flip between pass and fail become flaky candidates
pytest-slow-report analyze run1.xml run2.xml --baseline baseline.xml --top 10

# 4) Ready-to-post Markdown for a PR comment / step summary, and machine-readable JSON
pytest-slow-report analyze junit.xml --baseline baseline.xml --format markdown --output slow-report.md
pytest-slow-report analyze junit.xml --baseline baseline.xml --format json --output slow-report.json
```

- `--format` defaults to `text`, or is inferred from `--output` (`.json` → JSON, `.md`/`.markdown` → Markdown).
- `--top 0` shows every test. `--top` defaults to `10`.
- Defaults: `--regress-ms 100`, `--regress-pct 20`.
- Both `<testsuites>` and `<testsuite>` roots are accepted (nested suites and XML namespaces too).

### Exit codes

| Code | Meaning |
|---:|---|
| `0` | Success (no regression with `--fail-on-regression`, or the flag was not given) |
| `1` | `--fail-on-regression` and at least one test exceeded both regression thresholds (the report is still printed/written before exiting) |
| `2` | Error: missing/unreadable file, empty file, malformed XML, non-JUnit root element, invalid `time` value, bad option, unwritable `--output` |

### How the numbers are computed

- **Test identity** is `classname::name` exactly as pytest writes it into `<testcase>` attributes.
- **Time** is converted from the JUnit `time` attribute (seconds) to milliseconds. When the same test
  appears in several reports (or is retried inside one report), its time is the **maximum single
  occurrence** — so with one ordinary report it is simply the test's time. `total_ms` is the sum of
  those per-test times, and `share_pct` is relative to `total_ms`.
- **Outcomes** (`passed` / `failed` / `error` / `skipped`) are counted per `<testcase>` occurrence:
  `<error>` wins over `<failure>`, which wins over `<skipped>`; anything else is passed. pytest `xfail`
  markers show up as `<skipped>` and count as skipped.
- **File / class grouping** is a documented heuristic, because JUnit XML stores only a dotted
  `classname` (`tests.test_api.TestAuth`), not the source file separately: the first dot-separated
  segment starting with an uppercase letter begins the class part, and the dotted module path before
  it becomes `a/b/c.py`. Module-level tests are grouped under `(module)`; an empty classname goes to
  `(unknown)`. A `classname` that already contains `/` or ends with `.py` is used as the file path as-is.
- **Regression**: a matched test (present in both current reports and `--baseline`) is flagged when
  `delta_ms > 0`, `delta_ms >= --regress-ms` **and** `delta_pct >= --regress-pct`, where
  `delta_ms = current_ms - baseline_ms` and `delta_pct = delta_ms / baseline_ms * 100`. A baseline of
  `0` ms crosses any percent threshold (reported as `n/a`), so only the absolute threshold applies.
  Setting a threshold to `0` disables that threshold (both `0` → any slowdown is a regression).
- **Improvements** are matched tests at least `--regress-ms` faster than baseline.
- **Flaky candidate**: across all occurrences in all supplied reports, the test has at least one
  `passed` outcome **and** at least one `failed`/`error` outcome. `skipped` outcomes are ignored; a
  test that only ever fails is broken, not flaky. Sorted by failure count, then test id.
- **New / removed tests** (present only in current / baseline) are counted and listed but never
  flagged as regressions.
- Output ordering is deterministic: slowest first, ties broken by test id / file / class name.

### In CI (GitHub Actions)

```yaml
- name: Run tests with JUnit XML
  run: pytest --junitxml=junit.xml

- name: Slow-test report + regression gate
  if: always()
  run: |
    pytest-slow-report analyze junit.xml \
      --baseline baseline.xml --top 10 --format markdown --output slow-report.md --fail-on-regression
    # Markdown is ready for the Step Summary or a PR comment:
    cat slow-report.md >> "$GITHUB_STEP_SUMMARY"
```

Post `slow-report.md` as a PR comment with `gh pr comment "$PR" --body-file slow-report.md` (or
`marocchino/sticky-pull-request-comment`) if you prefer it inline in the review. The step exits `1`
when any test crosses both regression thresholds, while `if: always()` still writes the report.

### Enabling the bundled CI workflow

GitHub Actions workflows cannot be pushed with the Pickle GitHub App token (no `workflows`
permission), so the workflow lives at [`ci/ci.yml`](ci/ci.yml). To enable it, either:

1. **GitHub web UI** — *Add file → Create new file*, path `.github/workflows/ci.yml`, paste the
   contents of `ci/ci.yml`, commit on `main`; or
2. **A token with `workflow` scope**:

```bash
mkdir -p .github/workflows
cp ci/ci.yml .github/workflows/ci.yml
git add .github/workflows/ci.yml
git commit -m "ci: enable GitHub Actions workflow"
git push
```

## Example output (from the bundled demo)

`examples/run_demo.sh` runs the CLI on three bundled JUnit XML files — `examples/baseline.xml` (19 tests
from the previous run), `examples/current.xml` (21 tests, first current run) and `examples/run2.xml`
(21 tests, a retry; a `<testsuite>` root without the `<testsuites>` wrapper) — and regenerates every
committed output byte-for-byte. CI verifies `git diff --exit-code -- examples/`.

```bash
bash examples/run_demo.sh
```

`pytest-slow-report analyze examples/current.xml examples/run2.xml --baseline examples/baseline.xml --top 5 --format text --output examples/report.txt` (`examples/report.txt`):

```text
pytest-slow-report 0.2.0 — pytest slow report

Reports analyzed : 2 (examples/current.xml, examples/run2.xml)
Baseline         : examples/baseline.xml
Unique tests     : 21 (42 testcases)
Total test time  : 7,599.0 ms (7.60 s)

Outcomes
  passed    36
  failed     4
  error      0
  skipped    2

Slowest tests (top 5)
  #  TIME (MS)  SHARE  OUTCOME  TEST
  1    1,900.0  25.0%  passed   tests.test_db::test_full_scan
  2    1,180.0  15.5%  passed   tests.test_report::test_render_table
  3      910.0  12.0%  passed   tests.test_db.TestQueries::test_slow_query
  4      770.0  10.1%  passed   tests.test_db.TestQueries::test_group_by_day
  5      700.0   9.2%  passed   tests.test_db::test_migrate

Slowest files
  FILE                  TESTS  TOTAL (MS)  SHARE
  tests/test_db.py          7     5,039.0  66.3%
  tests/test_report.py      5     1,459.0  19.2%
  tests/test_api.py         9     1,101.0  14.5%

Slowest classes
  CLASS                               TESTS  TOTAL (MS)  SHARE
  tests/test_db.py::(module)              3     2,629.0  34.6%
  tests/test_db.py::TestQueries           4     2,410.0  31.7%
  tests/test_report.py::(module)          3     1,315.0  17.3%
  tests/test_api.py::(module)             6       740.0   9.7%
  tests/test_api.py::TestAuth             3       361.0   4.8%
  tests/test_report.py::TestMarkdown      2       144.0   1.9%

Baseline comparison (examples/baseline.xml)
  Thresholds    : +100.0 ms and +20%
  Baseline tests: 19
  Matched       : 18   New: 3   Removed: 1
  Regressions   : 3   Improvements: 1

  Regressions (3) — slower than baseline by both thresholds
    TEST                                          BASELINE  CURRENT   DELTA  DELTA %
    tests.test_report::test_render_table             420.0  1,180.0  +760.0  +181.0%
    tests.test_db::test_full_scan                  1,200.0  1,900.0  +700.0   +58.3%
    tests.test_db.TestQueries::test_group_by_day     305.0    770.0  +465.0  +152.5%

  Improvements (1) — at least 100.0 ms faster than baseline
    TEST                         BASELINE  CURRENT   DELTA  DELTA %
    tests.test_db::test_migrate     860.0    700.0  -160.0   -18.6%

  New tests (3): tests.test_api::test_metrics_endpoint, tests.test_api::test_webhook_retry, tests.test_db.TestQueries::test_pagination

  Removed tests (1): tests.test_api::test_legacy_webhook

Failures (4)
  REPORT                TEST                                         OUTCOME  MESSAGE
  examples/current.xml  tests.test_api::test_rate_limit              failed   AssertionError: 429 != 200
  examples/run2.xml     tests.test_api::test_rate_limit              failed   AssertionError: 429 != 200
  examples/run2.xml     tests.test_api::test_webhook_retry           failed   TimeoutError: webhook not delivered within 5s
  examples/run2.xml     tests.test_report.TestMarkdown::test_tables  failed   AssertionError: expected 3 rows, got 2

Skipped (2)
  REPORT                TEST                                REASON
  examples/current.xml  tests.test_report::test_pdf_export  PDF backend not installed
  examples/run2.xml     tests.test_report::test_pdf_export  PDF backend not installed

Flaky candidates (2) — mixed pass and fail across runs
  TEST                                         PASS  FAIL  ERROR  SKIP  FAILED IN
  tests.test_api::test_webhook_retry              1     1      0     0  examples/run2.xml
  tests.test_report.TestMarkdown::test_tables     1     1      0     0  examples/run2.xml
```

`... --format markdown --output examples/report.md` (`examples/report.md`) — ready to paste into a PR comment:

```markdown
## pytest-slow-report — pytest slow test report

**2 report(s)** · **21 unique tests** (42 testcases) · total **7,599.0 ms** (7.60 s)
Outcomes: **36 passed** · **4 failed** · **0 error** · **2 skipped**

### Slowest tests (top 5)

| # | Time (ms) | Share | Outcome | Test |
| ---: | ---: | ---: | :---: | --- |
| 1 | 1,900.0 | 25.0% | passed | `tests.test_db::test_full_scan` |
| 2 | 1,180.0 | 15.5% | passed | `tests.test_report::test_render_table` |
| 3 | 910.0 | 12.0% | passed | `tests.test_db.TestQueries::test_slow_query` |
| 4 | 770.0 | 10.1% | passed | `tests.test_db.TestQueries::test_group_by_day` |
| 5 | 700.0 | 9.2% | passed | `tests.test_db::test_migrate` |

### Slowest files

| File | Tests | Total (ms) | Share |
| --- | ---: | ---: | ---: |
| `tests/test_db.py` | 7 | 5,039.0 | 66.3% |
| `tests/test_report.py` | 5 | 1,459.0 | 19.2% |
| `tests/test_api.py` | 9 | 1,101.0 | 14.5% |

### Slowest classes

| Class | Tests | Total (ms) | Share |
| --- | ---: | ---: | ---: |
| `tests/test_db.py::(module)` | 3 | 2,629.0 | 34.6% |
| `tests/test_db.py::TestQueries` | 4 | 2,410.0 | 31.7% |
| `tests/test_report.py::(module)` | 3 | 1,315.0 | 17.3% |
| `tests/test_api.py::(module)` | 6 | 740.0 | 9.7% |
| `tests/test_api.py::TestAuth` | 3 | 361.0 | 4.8% |
| `tests/test_report.py::TestMarkdown` | 2 | 144.0 | 1.9% |

### Baseline comparison

Baseline `examples/baseline.xml` · thresholds **+100.0 ms** and **+20%** · baseline tests 19 · matched 18 · new 3 · removed 1

**Regressions: 3** (exceed both thresholds)

| Test | Baseline (ms) | Current (ms) | Delta (ms) | Delta % |
| --- | ---: | ---: | ---: | ---: |
| `tests.test_report::test_render_table` | 420.0 | 1,180.0 | +760.0 | +181.0% |
| `tests.test_db::test_full_scan` | 1,200.0 | 1,900.0 | +700.0 | +58.3% |
| `tests.test_db.TestQueries::test_group_by_day` | 305.0 | 770.0 | +465.0 | +152.5% |

**Improvements: 1** (at least 100.0 ms faster)

| Test | Baseline (ms) | Current (ms) | Delta (ms) | Delta % |
| --- | ---: | ---: | ---: | ---: |
| `tests.test_db::test_migrate` | 860.0 | 700.0 | -160.0 | -18.6% |

New tests: `tests.test_api::test_metrics_endpoint`, `tests.test_api::test_webhook_retry`, `tests.test_db.TestQueries::test_pagination`

Removed tests: `tests.test_api::test_legacy_webhook`

### Failures (4)

| Report | Test | Outcome | Message |
| --- | --- | --- | --- |
| `examples/current.xml` | `tests.test_api::test_rate_limit` | failed | AssertionError: 429 != 200 |
| `examples/run2.xml` | `tests.test_api::test_rate_limit` | failed | AssertionError: 429 != 200 |
| `examples/run2.xml` | `tests.test_api::test_webhook_retry` | failed | TimeoutError: webhook not delivered within 5s |
| `examples/run2.xml` | `tests.test_report.TestMarkdown::test_tables` | failed | AssertionError: expected 3 rows, got 2 |

### Flaky candidates (2)

| Test | Pass | Fail | Error | Skip | Failed in |
| --- | ---: | ---: | ---: | ---: | --- |
| `tests.test_api::test_webhook_retry` | 1 | 1 | 0 | 0 | `examples/run2.xml` |
| `tests.test_report.TestMarkdown::test_tables` | 1 | 1 | 0 | 0 | `examples/run2.xml` |

---
<sub>pytest-slow-report 0.2.0</sub>
```

`... --format json --output examples/report.json` (`examples/report.json`) — excerpt (summary + top slowest tests):

```json
{
  "tool": "pytest-slow-report",
  "version": "0.2.0",
  "reports": [
    "examples/current.xml",
    "examples/run2.xml"
  ],
  "top": 5,
  "summary": {
    "reports": 2,
    "unique_tests": 21,
    "testcases": 42,
    "total_ms": 7599.0,
    "total_s": 7.599,
    "outcomes": {
      "passed": 36,
      "failed": 4,
      "error": 0,
      "skipped": 2
    }
  },
  "slowest_tests": [
    {
      "rank": 1,
      "id": "tests.test_db::test_full_scan",
      "classname": "tests.test_db",
      "name": "test_full_scan",
      "file": "tests/test_db.py",
      "class": "(module)",
      "time_ms": 1900.0,
      "share_pct": 25.0,
      "outcome": "passed",
      "runs": 2
    },
    {
      "rank": 2,
      "id": "tests.test_report::test_render_table",
      "classname": "tests.test_report",
      "name": "test_render_table",
      "file": "tests/test_report.py",
      "class": "(module)",
      "time_ms": 1180.0,
      "share_pct": 15.5,
      "outcome": "passed",
      "runs": 2
    },
    {
      "rank": 3,
      "id": "tests.test_db.TestQueries::test_slow_query",
      "classname": "tests.test_db.TestQueries",
      "name": "test_slow_query",
      "file": "tests/test_db.py",
      "class": "TestQueries",
      "time_ms": 910.0,
      "share_pct": 12.0,
      "outcome": "passed",
      "runs": 2
    },
    {
      "rank": 4,
      "id": "tests.test_db.TestQueries::test_group_by_day",
      "classname": "tests.test_db.TestQueries",
      "name": "test_group_by_day",
      "file": "tests/test_db.py",
      "class": "TestQueries",
      "time_ms": 770.0,
      "share_pct": 10.1,
      "outcome": "passed",
      "runs": 2
    },
    {
      "rank": 5,
      "id": "tests.test_db::test_migrate",
      "classname": "tests.test_db",
      "name": "test_migrate",
      "file": "tests/test_db.py",
      "class": "(module)",
      "time_ms": 700.0,
      "share_pct": 9.2,
      "outcome": "passed",
      "runs": 2
    }
  ],
  ...
}
```

The demo also checks the exit codes: `analyze current.xml --baseline baseline.xml --fail-on-regression`
exits `1`, `analyze baseline.xml --baseline baseline.xml --fail-on-regression` exits `0`, and missing /
malformed inputs, bad `--format`, `--top -1` and `--regress-ms -5` exit `2`.

## Design notes & limitations

- **JUnit XML only** — no pytest plugin needed, works with any runner that emits JUnit XML, but the
  file/class split relies on pytest's dotted `classname` convention (see the heuristic above).
- **The whole XML document is parsed in memory** with an in-crate XML parser; very large reports
  (hundreds of MB) are not streamed. XML entity declarations (`<!ENTITY`) are rejected.
- **Long options must be spelled out in full** (no argparse prefix abbreviation; v0.1.0 accepted
  `--form json`). Parse errors carry the same expat-style messages and positions as v0.1.0.
- **Slowdown thresholds are relative to a single baseline file**; there is no multi-baseline / median
  comparison.
- Timings are whatever the runner wrote into `time="..."`; tests with no `time` attribute count as
  `0.0` ms. A negative, non-numeric, `NaN` or infinite `time` is an error (exit `2`).
- Tables truncate failure messages to 60 characters; the JSON output keeps the full first-line message.
- Only `<testcase>`, `<failure>`, `<error>`, `<skipped>` are interpreted; `<system-out>` and
  `<properties>` are ignored.

## Benchmarks — Python v0.1.0 vs Rust v0.2.0

Warm median of 3 runs, byte-identical output verified on every run (stdout and exit code; only the embedded
version string is normalised). Synthetic deterministic JUnit XML (seed 20261230): three reports
(`baseline.xml`, `run1.xml`, `run2.xml`), each with 80,000 unique tests (8.9 MB per file) spread over 120
modules and 5 classes, with ~10% failures/errors, ~3% skips and in-report retries. Scripts and raw results
live in `work/rust-migration/benchmarks/` of the workspace that built this release.

| Workload | Python v0.1.0 | Rust v0.2.0 | Speed-up |
|---|---:|---:|---:|
| `analyze run1.xml --top 20` (text) | 1.165 s | 0.412 s | **2.8×** |
| `analyze run1.xml run2.xml --baseline baseline.xml --top 20` (text) | 3.224 s | 1.051 s | **3.1×** |
| same inputs, `--format json` (10.9 MB output) | 3.349 s | 1.101 s | **3.0×** |
| same inputs, `--format markdown` | 3.056 s | 1.012 s | **3.0×** |
| same inputs `--fail-on-regression --regress-ms 50 --regress-pct 10`, JSON (exit 1) | 3.324 s | 1.058 s | **3.1×** |
| `analyze run1.xml run2.xml --top 0`, Markdown (all 80k rows, 9.2 MB output) | 2.308 s | 0.750 s | **3.1×** |

## Development

```bash
cargo fmt --check
cargo clippy --target x86_64-unknown-linux-musl --all-targets -- -D warnings
cargo test --locked --target x86_64-unknown-linux-musl   # 96 tests (unit + CLI + bundled demo)
bash examples/run_demo.sh   # regenerate examples/ (then `git diff --exit-code -- examples/`)
cargo build --release --target x86_64-unknown-linux-musl  # static binary
```

Test suite: 96 Rust tests — 69 unit (XML parser, JUnit loader, classname split, aggregation, baseline
comparison, flaky detection, Python-compatible number formatting, renderers), 23 CLI end-to-end tests and
4 bundled demo/examples tests.

## License

MIT © 2026 Taeyoon Kim — see [LICENSE](LICENSE).
