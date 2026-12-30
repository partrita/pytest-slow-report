//! Aggregate parsed JUnit reports: slow tests, per-file/class totals, baseline
//! and flaky detection.

use std::collections::HashMap;

use crate::model::{split_classname, ReportFile};
use crate::pyfmt::{py_sum, round1};

const EPS_MS: f64 = 1e-6;
const EPS_PCT: f64 = 1e-9;

/// One unique test (`classname::name`) aggregated over the supplied reports.
#[derive(Debug, Clone)]
pub struct TestAggregate {
    pub classname: String,
    pub name: String,
    pub id: String,
    pub file: String,
    pub cls: String,
    pub time_ms: f64,
    pub share_pct: f64,
    pub occurrences: usize,
    pub passes: usize,
    pub failures: usize,
    pub errors: usize,
    pub skips: usize,
    pub runs: usize,
    pub outcome: &'static str,
    /// Indices of the reports (in the `reports` slice) this test ran in.
    pub run_indices: Vec<usize>,
    pub failed_in: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct FileStat {
    pub file: String,
    pub tests: usize,
    pub total_ms: f64,
    pub share_pct: f64,
}

#[derive(Debug, Clone)]
pub struct ClassStat {
    pub file: String,
    pub cls: String,
    pub key: String,
    pub tests: usize,
    pub total_ms: f64,
    pub share_pct: f64,
}

#[derive(Debug, Clone)]
pub struct Regression {
    pub id: String,
    pub baseline_ms: f64,
    pub current_ms: f64,
    pub delta_ms: f64,
    pub delta_pct: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct FailureEntry {
    pub file: String,
    pub id: String,
    pub outcome: &'static str,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct FlakyCandidate {
    pub id: String,
    pub classname: String,
    pub name: String,
    pub passes: usize,
    pub failures: usize,
    pub errors: usize,
    pub skips: usize,
    pub runs: usize,
    pub files: Vec<String>,
    pub failed_in: Vec<String>,
}

impl FlakyCandidate {
    pub fn failures_total(&self) -> usize {
        self.failures + self.errors
    }
}

#[derive(Debug, Clone)]
pub struct BaselineComparison {
    pub path: String,
    pub regress_ms: f64,
    pub regress_pct: f64,
    pub baseline_tests: usize,
    pub matched: usize,
    pub new_tests: Vec<String>,
    pub removed_tests: Vec<String>,
    pub regressions: Vec<Regression>,
    pub improvements: Vec<Regression>,
}

#[derive(Debug, Clone)]
pub struct Analysis {
    pub reports: Vec<String>,
    pub top: i64,
    pub testcases: usize,
    pub unique_tests: usize,
    pub total_ms: f64,
    /// Counts in the fixed order: passed, failed, error, skipped.
    pub outcomes: [usize; 4],
    pub tests: Vec<TestAggregate>,
    pub files: Vec<FileStat>,
    pub classes: Vec<ClassStat>,
    pub failures: Vec<FailureEntry>,
    pub skipped: Vec<FailureEntry>,
    pub flaky_candidates: Vec<FlakyCandidate>,
    pub baseline: Option<BaselineComparison>,
}

impl Analysis {
    /// The slowest tests slice (`top <= 0` → all).
    pub fn slowest_tests(&self) -> &[TestAggregate] {
        if self.top <= 0 {
            &self.tests
        } else {
            let n = (self.top as usize).min(self.tests.len());
            &self.tests[..n]
        }
    }

    pub fn outcome_count(&self, name: &str) -> usize {
        match name {
            "passed" => self.outcomes[0],
            "failed" => self.outcomes[1],
            "error" => self.outcomes[2],
            "skipped" => self.outcomes[3],
            _ => 0,
        }
    }
}

fn outcome_index(outcome: &str) -> Option<usize> {
    match outcome {
        "passed" => Some(0),
        "failed" => Some(1),
        "error" => Some(2),
        "skipped" => Some(3),
        _ => None,
    }
}

struct AggregateResult {
    tests: Vec<TestAggregate>,
    outcomes: [usize; 4],
    testcases: usize,
}

fn aggregate(reports: &[ReportFile]) -> AggregateResult {
    let mut tests: Vec<TestAggregate> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut outcomes = [0usize; 4];
    let mut testcases = 0usize;

    for (report_idx, report) in reports.iter().enumerate() {
        // Insertion-ordered per-file grouping: id -> items (indices in the report).
        let mut per_file: Vec<(String, Vec<usize>)> = Vec::new();
        let mut per_file_index: HashMap<String, usize> = HashMap::new();
        for (tc_idx, tc) in report.testcases.iter().enumerate() {
            testcases += 1;
            if let Some(oi) = outcome_index(tc.outcome) {
                outcomes[oi] += 1;
            }
            let tid = tc.id();
            match per_file_index.get(&tid) {
                Some(&pos) => per_file[pos].1.push(tc_idx),
                None => {
                    per_file_index.insert(tid.clone(), per_file.len());
                    per_file.push((tid, vec![tc_idx]));
                }
            }
        }
        for (tid, item_indices) in &per_file {
            let first = &report.testcases[item_indices[0]];
            let agg_pos = match index.get(tid) {
                Some(&pos) => pos,
                None => {
                    let (file_key, cls_key) = split_classname(&first.classname);
                    let pos = tests.len();
                    tests.push(TestAggregate {
                        classname: first.classname.clone(),
                        name: first.name.clone(),
                        id: tid.clone(),
                        file: file_key,
                        cls: cls_key,
                        time_ms: 0.0,
                        share_pct: 0.0,
                        occurrences: 0,
                        passes: 0,
                        failures: 0,
                        errors: 0,
                        skips: 0,
                        runs: 0,
                        outcome: "passed",
                        run_indices: Vec::new(),
                        failed_in: Vec::new(),
                    });
                    index.insert(tid.clone(), pos);
                    pos
                }
            };
            let agg = &mut tests[agg_pos];
            agg.runs += 1;
            agg.run_indices.push(report_idx);
            let max_time = item_indices
                .iter()
                .map(|&i| report.testcases[i].time_ms)
                .fold(f64::NEG_INFINITY, f64::max);
            if max_time > agg.time_ms {
                agg.time_ms = max_time;
            }
            agg.occurrences += item_indices.len();
            let mut passes = 0usize;
            let mut failures = 0usize;
            let mut errors = 0usize;
            let mut skips = 0usize;
            for &i in item_indices {
                match report.testcases[i].outcome {
                    "passed" => passes += 1,
                    "failed" => failures += 1,
                    "error" => errors += 1,
                    "skipped" => skips += 1,
                    _ => {}
                }
            }
            agg.passes += passes;
            agg.failures += failures;
            agg.errors += errors;
            agg.skips += skips;
            if failures + errors > 0 {
                agg.failed_in.push(report.path.clone());
            }
        }
    }

    for agg in tests.iter_mut() {
        agg.outcome = if agg.passes > 0 && (agg.failures > 0 || agg.errors > 0) {
            "flaky"
        } else if agg.errors > 0 {
            "error"
        } else if agg.failures > 0 {
            "failed"
        } else if agg.passes > 0 {
            "passed"
        } else {
            "skipped"
        };
    }
    AggregateResult {
        tests,
        outcomes,
        testcases,
    }
}

fn baseline_compare(
    baseline: &ReportFile,
    tests: &[TestAggregate],
    index: &HashMap<String, usize>,
    regress_ms: f64,
    regress_pct: f64,
) -> BaselineComparison {
    let mut base_times: HashMap<String, f64> = HashMap::new();
    for tc in &baseline.testcases {
        let tid = tc.id();
        let entry = base_times.entry(tid).or_insert(0.0);
        if tc.time_ms > *entry {
            *entry = tc.time_ms;
        }
    }
    let mut base_ids: Vec<&String> = base_times.keys().collect();
    base_ids.sort();
    let mut cur_ids: Vec<&String> = index.keys().collect();
    cur_ids.sort();

    let mut matched_ids: Vec<String> = Vec::new();
    let mut new_tests: Vec<String> = Vec::new();
    let mut removed_tests: Vec<String> = Vec::new();
    for tid in &base_ids {
        if index.contains_key(*tid) {
            matched_ids.push((*tid).clone());
        } else {
            removed_tests.push((*tid).clone());
        }
    }
    for tid in &cur_ids {
        if !base_times.contains_key(*tid) {
            new_tests.push((*tid).clone());
        }
    }
    matched_ids.sort();
    new_tests.sort();
    removed_tests.sort();

    let mut regressions: Vec<(f64, Regression)> = Vec::new();
    let mut improvements: Vec<(f64, Regression)> = Vec::new();

    for tid in &matched_ids {
        let base = base_times[tid];
        let current = tests[index[tid]].time_ms;
        let delta = current - base;
        let pct: Option<f64> = if base > 0.0 {
            Some(delta / base * 100.0)
        } else {
            None
        };
        let row = Regression {
            id: tid.clone(),
            baseline_ms: round1(base),
            current_ms: round1(current),
            delta_ms: round1(delta),
            delta_pct: pct.map(round1),
        };
        if delta > 0.0
            && delta >= regress_ms - EPS_MS
            && (pct.is_none() || pct.unwrap() >= regress_pct - EPS_PCT)
        {
            regressions.push((delta, row));
        } else if delta < 0.0 && -delta >= regress_ms - EPS_MS {
            improvements.push((delta, row));
        }
    }

    regressions.sort_by(|a, b| {
        (-a.0)
            .partial_cmp(&(-b.0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.id.cmp(&b.1.id))
    });
    improvements.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.id.cmp(&b.1.id))
    });
    BaselineComparison {
        path: baseline.path.clone(),
        regress_ms,
        regress_pct,
        baseline_tests: base_times.len(),
        matched: matched_ids.len(),
        new_tests,
        removed_tests,
        regressions: regressions.into_iter().map(|(_, row)| row).collect(),
        improvements: improvements.into_iter().map(|(_, row)| row).collect(),
    }
}

/// Aggregate `reports` (current runs) and optionally compare them against `baseline`.
pub fn analyze_reports(
    reports: &[ReportFile],
    baseline: Option<&ReportFile>,
    top: i64,
    regress_ms: f64,
    regress_pct: f64,
) -> Analysis {
    let AggregateResult {
        mut tests,
        outcomes,
        testcases,
        ..
    } = aggregate(reports);

    // sorted(tests.values(), key=lambda t: (-t.time_ms, t.id)) — stable sort.
    let mut test_list: Vec<TestAggregate> = std::mem::take(&mut tests);
    test_list.sort_by(|a, b| {
        b.time_ms
            .partial_cmp(&a.time_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    let total_ms = py_sum(&test_list.iter().map(|t| t.time_ms).collect::<Vec<_>>());

    for agg in test_list.iter_mut() {
        agg.share_pct = if total_ms > 0.0 {
            round1(agg.time_ms / total_ms * 100.0)
        } else {
            0.0
        };
    }

    // Position of each test id in the sorted test_list (used by baseline matching).
    let mut index: HashMap<String, usize> = HashMap::with_capacity(test_list.len());
    for (pos, agg) in test_list.iter().enumerate() {
        index.insert(agg.id.clone(), pos);
    }

    // Insertion-ordered groupings over test_list (borrowing file/class names).
    let mut file_groups: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut file_index: HashMap<&str, usize> = HashMap::new();
    let mut class_groups: Vec<((&str, &str), Vec<usize>)> = Vec::new();
    let mut class_index: HashMap<(&str, &str), usize> = HashMap::new();
    for (pos, agg) in test_list.iter().enumerate() {
        match file_index.get(agg.file.as_str()) {
            Some(&g) => file_groups[g].1.push(pos),
            None => {
                file_index.insert(agg.file.as_str(), file_groups.len());
                file_groups.push((agg.file.as_str(), vec![pos]));
            }
        }
        let key = (agg.file.as_str(), agg.cls.as_str());
        match class_index.get(&key) {
            Some(&g) => class_groups[g].1.push(pos),
            None => {
                class_index.insert(key, class_groups.len());
                class_groups.push((key, vec![pos]));
            }
        }
    }

    let mut file_rows: Vec<(f64, FileStat)> = Vec::new();
    for (file_key, positions) in &file_groups {
        let total = py_sum(
            &positions
                .iter()
                .map(|&i| test_list[i].time_ms)
                .collect::<Vec<_>>(),
        );
        let stat = FileStat {
            file: file_key.to_string(),
            tests: positions.len(),
            total_ms: round1(total),
            share_pct: if total_ms > 0.0 {
                round1(total / total_ms * 100.0)
            } else {
                0.0
            },
        };
        file_rows.push((total, stat));
    }
    file_rows.sort_by(|a, b| {
        (-a.0)
            .partial_cmp(&(-b.0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.file.cmp(&b.1.file))
    });

    let mut class_rows: Vec<(f64, ClassStat)> = Vec::new();
    for ((file_key, cls_key), positions) in &class_groups {
        let total = py_sum(
            &positions
                .iter()
                .map(|&i| test_list[i].time_ms)
                .collect::<Vec<_>>(),
        );
        let stat = ClassStat {
            file: file_key.to_string(),
            cls: cls_key.to_string(),
            key: format!("{}::{}", file_key, cls_key),
            tests: positions.len(),
            total_ms: round1(total),
            share_pct: if total_ms > 0.0 {
                round1(total / total_ms * 100.0)
            } else {
                0.0
            },
        };
        class_rows.push((total, stat));
    }
    class_rows.sort_by(|a, b| {
        (-a.0)
            .partial_cmp(&(-b.0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.key.cmp(&b.1.key))
    });

    let mut failures: Vec<FailureEntry> = Vec::new();
    let mut skipped: Vec<FailureEntry> = Vec::new();
    for report in reports {
        for tc in &report.testcases {
            if tc.outcome == "failed" || tc.outcome == "error" {
                failures.push(FailureEntry {
                    file: report.path.clone(),
                    id: tc.id(),
                    outcome: tc.outcome,
                    message: tc.message.clone(),
                });
            } else if tc.outcome == "skipped" {
                skipped.push(FailureEntry {
                    file: report.path.clone(),
                    id: tc.id(),
                    outcome: tc.outcome,
                    message: tc.message.clone(),
                });
            }
        }
    }

    // flaky: every aggregated test classified as flaky, sorted by total failures then id.
    // (The sort key is total because ids are unique, so the pre-sort order does not matter.)
    let mut flaky: Vec<FlakyCandidate> = test_list
        .iter()
        .filter(|agg| agg.outcome == "flaky")
        .map(|agg| FlakyCandidate {
            id: agg.id.clone(),
            classname: agg.classname.clone(),
            name: agg.name.clone(),
            passes: agg.passes,
            failures: agg.failures,
            errors: agg.errors,
            skips: agg.skips,
            runs: agg.runs,
            files: agg
                .run_indices
                .iter()
                .map(|&i| reports[i].path.clone())
                .collect(),
            failed_in: agg.failed_in.clone(),
        })
        .collect();
    flaky.sort_by(|a, b| {
        (-(a.failures_total() as i64))
            .cmp(&(-(b.failures_total() as i64)))
            .then_with(|| a.id.cmp(&b.id))
    });

    let comparison =
        baseline.map(|b| baseline_compare(b, &test_list, &index, regress_ms, regress_pct));

    Analysis {
        reports: reports.iter().map(|r| r.path.clone()).collect(),
        top,
        testcases,
        unique_tests: test_list.len(),
        total_ms,
        outcomes,
        tests: test_list,
        files: file_rows.into_iter().map(|(_, s)| s).collect(),
        classes: class_rows.into_iter().map(|(_, s)| s).collect(),
        failures,
        skipped,
        flaky_candidates: flaky,
        baseline: comparison,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TestCase;

    fn tc(
        classname: &str,
        name: &str,
        time_ms: f64,
        outcome: &'static str,
        message: &str,
    ) -> TestCase {
        TestCase {
            classname: classname.to_string(),
            name: name.to_string(),
            time_ms,
            outcome,
            message: message.to_string(),
        }
    }

    fn report(path: &str, testcases: Vec<TestCase>) -> ReportFile {
        ReportFile {
            path: path.to_string(),
            testcases,
        }
    }

    #[test]
    fn aggregation_basics() {
        let r1 = report(
            "r1.xml",
            vec![
                tc("tests.t", "test_a", 10.0, "passed", ""),
                tc("tests.t", "test_b", 20.0, "failed", "boom"),
            ],
        );
        let r2 = report(
            "r2.xml",
            vec![
                tc("tests.t", "test_a", 15.0, "passed", ""),
                tc("tests.t", "test_b", 12.0, "passed", ""),
            ],
        );
        let analysis = analyze_reports(&[r1, r2], None, 10, 100.0, 20.0);
        assert_eq!(analysis.testcases, 4);
        assert_eq!(analysis.unique_tests, 2);
        assert_eq!(analysis.outcomes, [3, 1, 0, 0]);
        // total is over aggregated (per-test max) times: 20.0 + 15.0
        assert_eq!(analysis.total_ms, 35.0);
        // slowest: test_b (max 20.0), test_a (15.0)
        assert_eq!(analysis.tests[0].id, "tests.t::test_b");
        assert_eq!(analysis.tests[0].time_ms, 20.0);
        assert_eq!(analysis.tests[0].share_pct, 57.1);
        assert_eq!(analysis.tests[0].outcome, "flaky");
        assert_eq!(analysis.tests[0].failed_in, vec!["r1.xml"]);
        assert_eq!(analysis.tests[1].outcome, "passed");
        assert_eq!(analysis.tests[1].share_pct, 42.9);
    }

    #[test]
    fn outcome_classification() {
        let r = report(
            "r.xml",
            vec![
                tc("t", "pass", 1.0, "passed", ""),
                tc("t", "fail", 1.0, "failed", ""),
                tc("t", "err", 1.0, "error", ""),
                tc("t", "skip", 1.0, "skipped", ""),
            ],
        );
        let analysis = analyze_reports(&[r], None, 10, 100.0, 20.0);
        let outcomes: HashMap<&str, &str> = analysis
            .tests
            .iter()
            .map(|t| (t.name.as_str(), t.outcome))
            .collect();
        assert_eq!(outcomes["pass"], "passed");
        assert_eq!(outcomes["fail"], "failed");
        assert_eq!(outcomes["err"], "error");
        assert_eq!(outcomes["skip"], "skipped");
    }

    #[test]
    fn baseline_regressions_improvements_and_new_removed() {
        let base = report(
            "base.xml",
            vec![
                tc("tests.test_a", "test_slow", 100.0, "passed", ""),
                tc("tests.test_a", "test_stable", 50.0, "passed", ""),
                tc("tests.test_a", "test_removed", 10.0, "passed", ""),
            ],
        );
        let cur = report(
            "cur.xml",
            vec![
                tc("tests.test_a", "test_slow", 300.0, "passed", ""),
                tc("tests.test_a", "test_stable", 51.0, "passed", ""),
                tc(
                    "tests.test_a",
                    "test_broken",
                    25.0,
                    "failed",
                    "AssertionError: 1 != 2",
                ),
            ],
        );
        let analysis = analyze_reports(&[cur], Some(&base), 2, 100.0, 20.0);
        let cmp = analysis.baseline.as_ref().unwrap();
        assert_eq!(cmp.baseline_tests, 3);
        assert_eq!(cmp.matched, 2);
        assert_eq!(cmp.new_tests, vec!["tests.test_a::test_broken"]);
        assert_eq!(cmp.removed_tests, vec!["tests.test_a::test_removed"]);
        assert_eq!(cmp.regressions.len(), 1);
        let reg = &cmp.regressions[0];
        assert_eq!(reg.id, "tests.test_a::test_slow");
        assert_eq!(reg.baseline_ms, 100.0);
        assert_eq!(reg.current_ms, 300.0);
        assert_eq!(reg.delta_ms, 200.0);
        assert_eq!(reg.delta_pct, Some(200.0));
        // delta 1.0 < 100 ms threshold → not a regression
        assert!(cmp.improvements.is_empty());
    }

    #[test]
    fn improvements_sorted_by_delta() {
        let base = report(
            "base.xml",
            vec![
                tc("t", "a", 500.0, "passed", ""),
                tc("t", "b", 300.0, "passed", ""),
            ],
        );
        let cur = report(
            "cur.xml",
            vec![
                tc("t", "a", 100.0, "passed", ""),
                tc("t", "b", 150.0, "passed", ""),
            ],
        );
        let analysis = analyze_reports(&[cur], Some(&base), 10, 100.0, 20.0);
        let cmp = analysis.baseline.as_ref().unwrap();
        assert_eq!(cmp.improvements.len(), 2);
        // sorted by delta ascending: -400 (a), -150 (b)
        assert_eq!(cmp.improvements[0].id, "t::a");
        assert_eq!(cmp.improvements[1].id, "t::b");
    }

    #[test]
    fn zero_baseline_has_no_percentage() {
        let base = report("base.xml", vec![tc("t", "a", 0.0, "passed", "")]);
        let cur = report("cur.xml", vec![tc("t", "a", 150.0, "passed", "")]);
        let analysis = analyze_reports(&[cur], Some(&base), 10, 100.0, 20.0);
        let cmp = analysis.baseline.as_ref().unwrap();
        assert_eq!(cmp.regressions.len(), 1);
        assert_eq!(cmp.regressions[0].delta_pct, None);
    }

    #[test]
    fn top_zero_returns_all_and_top_limits() {
        let r = report(
            "r.xml",
            (0..5)
                .map(|i| tc("t", &format!("test_{i}"), (i as f64) + 1.0, "passed", ""))
                .collect(),
        );
        let all = analyze_reports(std::slice::from_ref(&r), None, 0, 100.0, 20.0);
        assert_eq!(all.slowest_tests().len(), 5);
        let limited = analyze_reports(&[r], None, 2, 100.0, 20.0);
        assert_eq!(limited.slowest_tests().len(), 2);
        assert_eq!(limited.slowest_tests()[0].name, "test_4");
    }

    #[test]
    fn empty_report_is_handled() {
        let r = report("empty.xml", vec![]);
        let analysis = analyze_reports(&[r], None, 10, 100.0, 20.0);
        assert_eq!(analysis.unique_tests, 0);
        assert_eq!(analysis.total_ms, 0.0);
        assert!(analysis.tests.is_empty());
        assert!(analysis.files.is_empty());
        assert!(analysis.classes.is_empty());
    }

    #[test]
    fn file_and_class_totals_and_shares() {
        let r = report(
            "r.xml",
            vec![
                tc("tests.test_api", "test_a", 100.0, "passed", ""),
                tc("tests.test_api.TestAuth", "test_b", 300.0, "passed", ""),
                tc("tests.test_db", "test_c", 600.0, "passed", ""),
            ],
        );
        let analysis = analyze_reports(&[r], None, 10, 100.0, 20.0);
        assert_eq!(analysis.total_ms, 1000.0);
        assert_eq!(analysis.files.len(), 2);
        assert_eq!(analysis.files[0].file, "tests/test_db.py");
        assert_eq!(analysis.files[0].tests, 1);
        assert_eq!(analysis.files[0].total_ms, 600.0);
        assert_eq!(analysis.files[0].share_pct, 60.0);
        assert_eq!(analysis.files[1].file, "tests/test_api.py");
        assert_eq!(analysis.files[1].tests, 2);
        assert_eq!(analysis.files[1].total_ms, 400.0);
        assert_eq!(analysis.files[1].share_pct, 40.0);
        assert_eq!(analysis.classes.len(), 3);
        // the same file with a module and a class → two class rows
        assert_eq!(analysis.classes[0].key, "tests/test_db.py::(module)");
        assert_eq!(analysis.classes[1].key, "tests/test_api.py::TestAuth");
        assert_eq!(analysis.classes[1].total_ms, 300.0);
        assert_eq!(analysis.classes[2].key, "tests/test_api.py::(module)");
    }

    #[test]
    fn failures_and_skipped_lists() {
        let r = report(
            "r.xml",
            vec![
                tc("t", "a", 1.0, "failed", "boom"),
                tc("t", "b", 1.0, "error", "setup"),
                tc("t", "c", 1.0, "skipped", "not installed"),
                tc("t", "d", 1.0, "passed", ""),
            ],
        );
        let analysis = analyze_reports(&[r], None, 10, 100.0, 20.0);
        assert_eq!(analysis.failures.len(), 2);
        assert_eq!(analysis.failures[0].outcome, "failed");
        assert_eq!(analysis.failures[1].outcome, "error");
        assert_eq!(analysis.skipped.len(), 1);
        assert_eq!(analysis.skipped[0].message, "not installed");
    }

    #[test]
    fn flaky_sorted_by_failure_total_then_id() {
        let r1 = report(
            "r1.xml",
            vec![
                tc("t", "z", 1.0, "passed", ""),
                tc("t", "a", 1.0, "passed", ""),
            ],
        );
        let r2 = report(
            "r2.xml",
            vec![
                tc("t", "z", 1.0, "failed", ""),
                tc("t", "a", 1.0, "failed", ""),
                tc("t", "a", 1.0, "error", ""),
            ],
        );
        let analysis = analyze_reports(&[r1, r2], None, 10, 100.0, 20.0);
        let ids: Vec<&str> = analysis
            .flaky_candidates
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(ids, vec!["t::a", "t::z"]);
        assert_eq!(analysis.flaky_candidates[0].failures_total(), 2);
        assert_eq!(analysis.flaky_candidates[0].runs, 2);
        assert_eq!(analysis.flaky_candidates[0].failed_in, vec!["r2.xml"]);
    }
}
