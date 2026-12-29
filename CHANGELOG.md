# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project adheres to [Semantic Versioning](https://semver.org/).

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
