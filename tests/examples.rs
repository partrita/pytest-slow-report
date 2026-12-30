//! Bundled demo checks: committed examples/ outputs must reproduce byte-for-byte with
//! the Rust binary, must not leak machine paths, and must match the documented figures.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use pytest_slow_report::json::{self, JsonValue};

const BIN: &str = env!("CARGO_BIN_EXE_pytest-slow-report");
const OUTPUTS: [&str; 3] = ["report.txt", "report.md", "report.json"];
const INPUTS: [&str; 4] = ["baseline.xml", "current.xml", "run2.xml", "run_demo.sh"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn examples() -> PathBuf {
    root().join("examples")
}

#[test]
fn run_demo_reproduces_committed_examples() {
    let work = std::env::temp_dir().join(format!("psr_demo_{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(work.join("examples")).unwrap();
    fs::create_dir_all(work.join("out")).unwrap();
    for name in INPUTS {
        fs::copy(examples().join(name), work.join("examples").join(name)).unwrap();
    }
    let output = Command::new("bash")
        .arg(work.join("examples").join("run_demo.sh"))
        .env("PYTEST_SLOW_REPORT_BIN", BIN)
        .env("PYTEST_SLOW_REPORT_DEMO_OUT", work.join("out"))
        .output()
        .expect("bash available");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "demo failed: {stdout}\n{stderr}");
    assert!(stdout.contains("examples regenerated"));
    for name in OUTPUTS {
        let fresh = fs::read_to_string(work.join("out").join(name)).unwrap();
        let committed = fs::read_to_string(examples().join(name)).unwrap();
        assert_eq!(
            fresh, committed,
            "{name} is stale — rerun examples/run_demo.sh"
        );
    }
    let _ = fs::remove_dir_all(&work);
}

#[test]
fn committed_json_report_values() {
    let text = fs::read_to_string(examples().join("report.json")).unwrap();
    let payload = json::parse(&text).unwrap();
    let summary = payload.get("summary").unwrap();
    assert_eq!(summary.get("reports"), Some(&JsonValue::Int(2)));
    assert_eq!(summary.get("unique_tests"), Some(&JsonValue::Int(21)));
    assert_eq!(summary.get("testcases"), Some(&JsonValue::Int(42)));
    assert_eq!(summary.get("total_ms"), Some(&JsonValue::Float(7599.0)));
    let outcomes = summary.get("outcomes").unwrap();
    assert_eq!(outcomes.get("passed"), Some(&JsonValue::Int(36)));
    assert_eq!(outcomes.get("failed"), Some(&JsonValue::Int(4)));
    assert_eq!(outcomes.get("error"), Some(&JsonValue::Int(0)));
    assert_eq!(outcomes.get("skipped"), Some(&JsonValue::Int(2)));
    let ids: Vec<&str> = payload
        .get("slowest_tests")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.get("id").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        vec![
            "tests.test_db::test_full_scan",
            "tests.test_report::test_render_table",
            "tests.test_db.TestQueries::test_slow_query",
            "tests.test_db.TestQueries::test_group_by_day",
            "tests.test_db::test_migrate",
        ]
    );
    let shares: Vec<f64> = payload
        .get("slowest_files")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|f| match f.get("share_pct").unwrap() {
            JsonValue::Float(v) => *v,
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(shares, vec![66.3, 19.2, 14.5]);
    let baseline = payload.get("baseline").unwrap();
    assert_eq!(baseline.get("matched"), Some(&JsonValue::Int(18)));
    assert_eq!(baseline.get("new"), Some(&JsonValue::Int(3)));
    assert_eq!(baseline.get("removed"), Some(&JsonValue::Int(1)));
    let reg_ids: Vec<&str> = baseline
        .get("regressions")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.get("id").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(
        reg_ids,
        vec![
            "tests.test_report::test_render_table",
            "tests.test_db::test_full_scan",
            "tests.test_db.TestQueries::test_group_by_day",
        ]
    );
    let imp_ids: Vec<&str> = baseline
        .get("improvements")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.get("id").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(imp_ids, vec!["tests.test_db::test_migrate"]);
    let flaky_ids: Vec<&str> = payload
        .get("flaky_candidates")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.get("id").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(
        flaky_ids,
        vec![
            "tests.test_api::test_webhook_retry",
            "tests.test_report.TestMarkdown::test_tables",
        ]
    );
    assert_eq!(payload.get("exit_code"), Some(&JsonValue::Int(0)));
}

#[test]
fn committed_text_and_markdown_contents() {
    let text = fs::read_to_string(examples().join("report.txt")).unwrap();
    assert!(text.contains("Total test time  : 7,599.0 ms (7.60 s)"));
    assert!(text.contains("Regressions (3)"));
    assert!(text.contains("tests.test_report::test_render_table"));
    assert!(text.contains("Flaky candidates (2)"));
    assert!(text.contains("Failures (4)"));
    assert!(text.contains("Skipped (2)"));
    assert!(!text.contains("\u{1b}["));
    let md = fs::read_to_string(examples().join("report.md")).unwrap();
    assert!(md.contains("### Slowest tests (top 5)"));
    assert!(md.contains("**Regressions: 3**"));
    assert!(md.contains("**Improvements: 1**"));
    assert!(md.contains("### Flaky candidates (2)"));
    assert!(md.contains("| `tests.test_db::test_full_scan` |"));
    assert!(!md.contains("\u{1b}["));
}

#[test]
fn committed_reports_do_not_leak_machine_paths() {
    let repo = root().to_string_lossy().to_string();
    for name in OUTPUTS {
        let text = fs::read_to_string(examples().join(name)).unwrap();
        assert!(!text.contains(&repo), "{name} leaks the repository path");
        assert!(
            !text.contains("/workspace"),
            "{name} leaks the workspace path"
        );
        assert!(!text.contains("/tmp/"), "{name} leaks a temp path");
    }
}
