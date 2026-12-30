//! End-to-end CLI tests against the compiled binary (stdout, stderr, exit codes, files).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use pytest_slow_report::json::{self, JsonValue};

const BIN: &str = env!("CARGO_BIN_EXE_pytest-slow-report");

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn examples() -> PathBuf {
    root().join("examples")
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> TempDir {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path =
            std::env::temp_dir().join(format!("psr_cli_{}_{}_{}", std::process::id(), tag, n));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TempDir { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let target = self.path.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&target, content).unwrap();
        target
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .current_dir(root())
        .args(args)
        .output()
        .expect("binary runs")
}

fn run_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN)
        .current_dir(dir)
        .args(args)
        .output()
        .expect("binary runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn code(out: &Output) -> i32 {
    out.status.code().unwrap_or(-1)
}

fn parse(json_text: &str) -> JsonValue {
    json::parse(json_text).expect("valid JSON")
}

fn ex(name: &str) -> String {
    examples().join(name).to_string_lossy().into_owned()
}

#[test]
fn version_subcommand_and_flag() {
    let out = run(&["version"]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), "pytest-slow-report 0.2.0\n");
    let out = run(&["--version"]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), "pytest-slow-report 0.2.0\n");
}

#[test]
fn help_texts_match_argparse() {
    for (args, needles) in [
        (
            vec!["--help"],
            vec![
                "Analyze pytest JUnit XML reports offline",
                "analyze",
                "version",
            ],
        ),
        (
            vec!["analyze", "--help"],
            vec![
                "--top N",
                "--fail-on-regression",
                "--output FILE",
                "junit.xml",
            ],
        ),
        (
            vec!["version", "--help"],
            vec!["usage: pytest-slow-report version [-h]"],
        ),
    ] {
        let out = run(&args);
        assert_eq!(code(&out), 0, "{args:?}");
        let text = stdout(&out);
        assert!(text.starts_with("usage: pytest-slow-report"), "{text}");
        for needle in needles {
            assert!(text.contains(needle), "{args:?} missing {needle}");
        }
        assert_eq!(stderr(&out), "");
    }
}

#[test]
fn analyze_prints_text_by_default() {
    let current = ex("current.xml");
    let out = run(&["analyze", &current, "--top", "3"]);
    assert_eq!(code(&out), 0);
    let text = stdout(&out);
    assert!(text.starts_with("pytest-slow-report 0.2.0 — pytest slow report"));
    assert!(text.contains("Slowest tests (top 3)"));
    assert!(text.contains("Baseline         : (none)"));
}

#[test]
fn analyze_json_format() {
    let current = ex("current.xml");
    let run2 = ex("run2.xml");
    let baseline = ex("baseline.xml");
    let out = run(&[
        "analyze",
        &current,
        &run2,
        "--baseline",
        &baseline,
        "--top",
        "5",
        "--format",
        "json",
    ]);
    assert_eq!(code(&out), 0);
    let payload = parse(&stdout(&out));
    assert_eq!(
        payload.get("summary").unwrap().get("unique_tests"),
        Some(&JsonValue::Int(21))
    );
    let baseline_obj = payload.get("baseline").unwrap();
    assert_eq!(
        baseline_obj
            .get("regressions")
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(payload.get("exit_code"), Some(&JsonValue::Int(0)));
}

#[test]
fn analyze_markdown_format() {
    let current = ex("current.xml");
    let out = run(&["analyze", &current, "--format", "markdown"]);
    assert_eq!(code(&out), 0);
    let text = stdout(&out);
    assert!(text.starts_with("## pytest-slow-report"));
    assert!(text.contains("### Slowest tests"));
    assert!(text.contains("<sub>pytest-slow-report 0.2.0</sub>"));
}

#[test]
fn fail_on_regression_exits_1_and_still_prints() {
    let current = ex("current.xml");
    let baseline = ex("baseline.xml");
    let out = run(&[
        "analyze",
        &current,
        "--baseline",
        &baseline,
        "--fail-on-regression",
    ]);
    assert_eq!(code(&out), 1);
    assert!(stdout(&out).contains("Regression gate  : FAILED (3 regression(s) over thresholds)"));
}

#[test]
fn fail_on_regression_clean_exits_0() {
    let baseline = ex("baseline.xml");
    let out = run(&[
        "analyze",
        &baseline,
        "--baseline",
        &baseline,
        "--fail-on-regression",
    ]);
    assert_eq!(code(&out), 0);
    assert!(!stdout(&out).contains("Regression gate"));
}

#[test]
fn fail_on_regression_without_baseline_exits_0() {
    let current = ex("current.xml");
    let out = run(&["analyze", &current, "--fail-on-regression"]);
    assert_eq!(code(&out), 0);
    assert!(!stdout(&out).contains("Regression gate"));
}

#[test]
fn fail_on_regression_thresholds_can_suppress() {
    let current = ex("current.xml");
    let baseline = ex("baseline.xml");
    let out = run(&[
        "analyze",
        &current,
        "--baseline",
        &baseline,
        "--regress-ms",
        "5000",
        "--fail-on-regression",
    ]);
    assert_eq!(code(&out), 0);
}

#[test]
fn output_file_writes_report_and_prints_nothing() {
    let dir = TempDir::new("out");
    let current = ex("current.xml");
    let out_path = dir.path().join("report.txt");
    let out = run(&[
        "analyze",
        &current,
        "--top",
        "3",
        "--output",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 0);
    assert_eq!(stdout(&out), "");
    let text = fs::read_to_string(&out_path).unwrap();
    assert!(text.starts_with("pytest-slow-report 0.2.0 — pytest slow report"));
    assert!(text.ends_with('\n'));
}

#[test]
fn output_extension_inference() {
    let dir = TempDir::new("infer");
    let current = ex("current.xml");
    let json_path = dir.path().join("report.json");
    let out = run(&["analyze", &current, "--output", json_path.to_str().unwrap()]);
    assert_eq!(code(&out), 0);
    let payload = parse(&fs::read_to_string(&json_path).unwrap());
    assert_eq!(
        payload.get("tool").unwrap().as_str(),
        Some("pytest-slow-report")
    );
    for suffix in [".md", ".markdown", ".MD"] {
        let md_path = dir.path().join(format!("report{suffix}"));
        let out = run(&["analyze", &current, "--output", md_path.to_str().unwrap()]);
        assert_eq!(code(&out), 0, "{suffix}");
        assert!(fs::read_to_string(&md_path)
            .unwrap()
            .starts_with("## pytest-slow-report"));
    }
}

#[test]
fn explicit_format_overrides_extension() {
    let dir = TempDir::new("override");
    let current = ex("current.xml");
    let out_path = dir.path().join("report.json");
    let out = run(&[
        "analyze",
        &current,
        "--format",
        "text",
        "--output",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 0);
    assert!(fs::read_to_string(&out_path)
        .unwrap()
        .starts_with("pytest-slow-report 0.2.0"));
}

#[test]
fn output_exit_code_with_fail_on_regression() {
    let dir = TempDir::new("outfail");
    let current = ex("current.xml");
    let baseline = ex("baseline.xml");
    let out_path = dir.path().join("report.json");
    let out = run(&[
        "analyze",
        &current,
        "--baseline",
        &baseline,
        "--fail-on-regression",
        "--output",
        out_path.to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 1);
    let payload = parse(&fs::read_to_string(&out_path).unwrap());
    assert_eq!(payload.get("exit_code"), Some(&JsonValue::Int(1)));
}

#[test]
fn missing_and_malformed_inputs_exit_2() {
    let missing = examples().join("missing.xml");
    let out = run(&["analyze", missing.to_str().unwrap()]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("error:"));
    assert!(stderr(&out).contains("file not found"));

    let dir = TempDir::new("bad");
    let bad = dir.write("bad.xml", "<testsuite><testcase></testsuite>");
    let out = run(&["analyze", bad.to_str().unwrap()]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("invalid XML"));

    let current = ex("current.xml");
    let nope = examples().join("nope.xml");
    let out = run(&["analyze", &current, "--baseline", nope.to_str().unwrap()]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("file not found"));

    let out = run(&["analyze", &current, nope.to_str().unwrap()]);
    assert_eq!(code(&out), 2);
    assert_eq!(stdout(&out), "");

    let dir_xml = TempDir::new("dirxml");
    let out = run(&["analyze", dir_xml.path().to_str().unwrap()]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("is a directory"));
}

#[test]
fn invalid_numeric_options_exit_2() {
    let current = ex("current.xml");
    for extra in [
        vec!["--top", "-1"],
        vec!["--regress-ms", "-5"],
        vec!["--regress-pct", "-0.1"],
        vec!["--regress-ms", "nan"],
        vec!["--regress-pct", "inf"],
    ] {
        let mut args = vec!["analyze", current.as_str()];
        args.extend(extra.iter().copied());
        let out = run(&args);
        assert_eq!(code(&out), 2, "{extra:?}");
        assert!(stderr(&out).contains("error:"), "{extra:?}");
    }
}

#[test]
fn argparse_errors_exit_2() {
    let current = ex("current.xml");
    let out = run(&["analyze", &current, "--format", "yaml"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out)
        .contains("argument --format: invalid choice: 'yaml' (choose from text, json, markdown)"));
    let out = run(&["frobnicate"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out)
        .contains("argument command: invalid choice: 'frobnicate' (choose from analyze, version)"));
    let out = run(&[]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("the following arguments are required: command"));
    let out = run(&["analyze"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("the following arguments are required: junit.xml"));
    let out = run(&["analyze", &current, "--top", "abc"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("argument --top: invalid int value: 'abc'"));
    let out = run(&["analyze", &current, "--regress-ms", "abc"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("argument --regress-ms: invalid float value: 'abc'"));
    let out = run(&["analyze", &current, "--bogus"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("unrecognized arguments: --bogus"));
    let out = run(&["analyze", &current, "--top"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("argument --top: expected one argument"));
    let out = run(&["version", "extra"]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("unrecognized arguments: extra"));
}

#[test]
fn unwritable_output_exits_2() {
    let current = ex("current.xml");
    let dir = TempDir::new("unwritable");
    let out = run(&[
        "analyze",
        &current,
        "--output",
        dir.path().to_str().unwrap(),
    ]);
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("cannot write"));
}

#[test]
fn top_zero_shows_all_tests() {
    let current = ex("current.xml");
    let run2 = ex("run2.xml");
    let out = run(&["analyze", &current, &run2, "--top", "0", "--format", "json"]);
    assert_eq!(code(&out), 0);
    let payload = parse(&stdout(&out));
    assert_eq!(
        payload
            .get("slowest_tests")
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        21
    );
    let out = run(&["analyze", &current, "--format", "json"]);
    let payload = parse(&stdout(&out));
    assert_eq!(
        payload
            .get("slowest_tests")
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        10
    );
}

#[test]
fn equals_form_options_are_accepted() {
    let current = ex("current.xml");
    let baseline = ex("baseline.xml");
    let out = run(&[
        "analyze",
        &current,
        "--format=json",
        "--top=4",
        &format!("--baseline={}", baseline),
    ]);
    assert_eq!(code(&out), 0);
    let payload = parse(&stdout(&out));
    assert_eq!(payload.get("top"), Some(&JsonValue::Int(4)));
    assert_eq!(
        payload
            .get("slowest_tests")
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn flaky_candidates_and_retries_are_reported() {
    let dir = TempDir::new("flaky");
    let r1 = dir.write(
        "r1.xml",
        "<testsuite><testcase classname='t' name='test_flaky' time='0.01'/></testsuite>",
    );
    let r2 = dir.write(
        "r2.xml",
        "<testsuite><testcase classname='t' name='test_flaky' time='0.02'><failure message='boom'/></testcase></testsuite>",
    );
    let out = run(&[
        "analyze",
        r1.to_str().unwrap(),
        r2.to_str().unwrap(),
        "--format",
        "json",
    ]);
    assert_eq!(code(&out), 0);
    let payload = parse(&stdout(&out));
    let flaky = payload.get("flaky_candidates").unwrap().as_array().unwrap();
    assert_eq!(flaky.len(), 1);
    assert_eq!(flaky[0].get("id").unwrap().as_str(), Some("t::test_flaky"));
    assert_eq!(flaky[0].get("runs"), Some(&JsonValue::Int(2)));
}

#[test]
fn invalid_time_attribute_is_reported_with_location() {
    let dir = TempDir::new("badtime");
    let bad = dir.write(
        "bad.xml",
        "<testsuite><testcase classname='c' name='t' time='abc'/></testsuite>",
    );
    let out = run(&["analyze", bad.to_str().unwrap()]);
    assert_eq!(code(&out), 2);
    let err = stderr(&out);
    assert!(
        err.contains("testcase 'c::t': invalid time value 'abc'"),
        "{err}"
    );
}

#[test]
fn json_output_has_stable_shape() {
    let current = ex("current.xml");
    let out = run(&["analyze", &current, "--format", "json"]);
    let text = stdout(&out);
    assert!(text.starts_with("{\n  \"tool\": \"pytest-slow-report\",\n  \"version\": \"0.2.0\",\n"));
    let payload = parse(&text);
    for key in [
        "tool",
        "version",
        "reports",
        "top",
        "summary",
        "slowest_tests",
        "slowest_files",
        "slowest_classes",
        "baseline",
        "failures",
        "skipped",
        "flaky_candidates",
        "exit_code",
    ] {
        assert!(payload.get(key).is_some(), "missing {key}");
    }
    assert!(payload.get("baseline").unwrap().is_null());
}

#[test]
fn output_to_missing_directory_reports_error() {
    let dir = TempDir::new("missingdir");
    let current = ex("current.xml");
    let target = dir.path().join("no_such_dir").join("report.json");
    let out = run_in(
        dir.path(),
        &["analyze", &current, "--output", target.to_str().unwrap()],
    );
    assert_eq!(code(&out), 2);
    assert!(stderr(&out).contains("cannot write"));
    assert!(stderr(&out).contains("No such file or directory"));
}
