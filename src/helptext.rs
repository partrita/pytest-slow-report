//! Verbatim `--help` texts and usage lines (argparse wording from v0.1.0).

pub const TOP_USAGE: &str = "usage: pytest-slow-report [-h] [--version] {analyze,version} ...\n";

pub const TOP_HELP: &str = r#"usage: pytest-slow-report [-h] [--version] {analyze,version} ...

Analyze pytest JUnit XML reports offline: slowest tests, per-file/class
totals, baseline regressions, failures/skips and flaky candidates. Zero
dependencies.

positional arguments:
  {analyze,version}
    analyze          Analyze one or more pytest JUnit XML reports
    version          print the version

options:
  -h, --help         show this help message and exit
  --version          show program's version number and exit
"#;

pub const ANALYZE_USAGE: &str = r#"usage: pytest-slow-report analyze [-h] [--top N] [--baseline OLD.xml]
                                  [--regress-pct N] [--regress-ms N]
                                  [--format {text,json,markdown}]
                                  [--fail-on-regression] [--output FILE]
                                  junit.xml [junit.xml ...]
"#;

pub const ANALYZE_HELP: &str = r#"usage: pytest-slow-report analyze [-h] [--top N] [--baseline OLD.xml]
                                  [--regress-pct N] [--regress-ms N]
                                  [--format {text,json,markdown}]
                                  [--fail-on-regression] [--output FILE]
                                  junit.xml [junit.xml ...]

Read one or more JUnit XML files (pytest --junitxml=report.xml). Multiple
files are treated as repeated runs of the suite: a test that passed in one and
failed in another becomes a flaky candidate.

positional arguments:
  junit.xml             JUnit XML file(s)

options:
  -h, --help            show this help message and exit
  --top N               show the N slowest tests (default 10; 0 = all)
  --baseline OLD.xml    older JUnit XML to compare against
  --regress-pct N       relative slowdown threshold in percent (default 20)
  --regress-ms N        absolute slowdown threshold in milliseconds (default
                        100)
  --format {text,json,markdown}
                        output format (default: text, or inferred from
                        --output extension)
  --fail-on-regression  exit 1 when any test exceeds both regression
                        thresholds (requires --baseline)
  --output FILE         write the report to FILE instead of stdout
"#;

pub const VERSION_USAGE: &str = "usage: pytest-slow-report version [-h]\n";

pub const VERSION_HELP: &str = r#"usage: pytest-slow-report version [-h]

options:
  -h, --help  show this help message and exit
"#;
