from __future__ import annotations

import pytest

from pytest_slow_report.analyze import analyze_reports
from pytest_slow_report.model import ReportFile, TestCase


def _tc(classname: str, name: str, time_ms: float, outcome: str = "passed", message: str = "") -> TestCase:
    return TestCase(classname=classname, name=name, time_ms=time_ms, outcome=outcome, message=message)


def _report(path: str, *cases: TestCase) -> ReportFile:
    return ReportFile(path=path, testcases=list(cases))


def test_single_report_basic_aggregation():
    report = _report(
        "run.xml",
        _tc("tests.test_a", "test_fast", 10.0),
        _tc("tests.test_a", "test_slow", 100.0, "failed", "boom"),
        _tc("tests.test_a", "test_mid", 40.0, "error", "setup"),
        _tc("tests.test_a", "test_skip", 0.0, "skipped", "xfail"),
    )
    analysis = analyze_reports([report], top=10)
    assert analysis.unique_tests == 4
    assert analysis.testcases == 4
    assert analysis.total_ms == pytest.approx(150.0)
    assert analysis.outcomes == {"passed": 1, "failed": 1, "error": 1, "skipped": 1}
    assert [t.id for t in analysis.tests] == [
        "tests.test_a::test_slow",
        "tests.test_a::test_mid",
        "tests.test_a::test_fast",
        "tests.test_a::test_skip",
    ]
    assert [t.outcome for t in analysis.tests] == ["failed", "error", "passed", "skipped"]
    assert analysis.tests[0].share_pct == pytest.approx(66.7)
    assert analysis.tests[1].share_pct == pytest.approx(26.7)
    assert analysis.baseline is None


def test_slowest_tests_ties_break_by_id():
    report = _report(
        "run.xml",
        _tc("b", "test_x", 50.0),
        _tc("a", "test_y", 50.0),
        _tc("a", "test_x", 50.0),
    )
    analysis = analyze_reports([report])
    assert [t.id for t in analysis.tests] == ["a::test_x", "a::test_y", "b::test_x"]


def test_top_slices_slowest_tests():
    report = _report("run.xml", *[_tc("m", f"test_{i}", float(i)) for i in range(1, 8)])
    analysis = analyze_reports([report], top=3)
    assert len(analysis.tests) == 7
    assert [t.name for t in analysis.slowest_tests] == ["test_7", "test_6", "test_5"]


def test_top_zero_returns_all_tests():
    report = _report("run.xml", *[_tc("m", f"test_{i}", float(i)) for i in range(1, 6)])
    analysis = analyze_reports([report], top=0)
    assert analysis.slowest_tests == analysis.tests


def test_multi_report_uses_max_time_and_counts_runs():
    r1 = _report(
        "run1.xml",
        _tc("tests.t", "test_a", 100.0, "passed"),
        _tc("tests.t", "test_b", 50.0, "passed"),
    )
    r2 = _report(
        "run2.xml",
        _tc("tests.t", "test_a", 150.0, "passed"),
        _tc("tests.t", "test_b", 20.0, "failed", "flaky boom"),
    )
    analysis = analyze_reports([r1, r2])
    by_id = {t.id: t for t in analysis.tests}
    a = by_id["tests.t::test_a"]
    b = by_id["tests.t::test_b"]
    assert a.time_ms == pytest.approx(150.0)
    assert a.runs == 2
    assert a.occurrences == 2
    assert a.passes == 2
    assert a.outcome == "passed"
    assert a.failed_in == []
    assert b.time_ms == pytest.approx(50.0)
    assert b.runs == 2
    assert b.occurrences == 2
    assert b.passes == 1
    assert b.failures == 1
    assert b.outcome == "flaky"
    assert b.failed_in == ["run2.xml"]
    assert b.run_names == ["run1.xml", "run2.xml"]
    # total = max per test (150 + 50); outcomes count occurrences
    assert analysis.total_ms == pytest.approx(200.0)
    assert analysis.outcomes == {"passed": 3, "failed": 1, "error": 0, "skipped": 0}
    assert analysis.testcases == 4
    assert analysis.unique_tests == 2


def test_within_file_retry_marks_flaky_and_uses_max_time():
    report = _report(
        "run.xml",
        _tc("tests.t", "test_retry", 30.0, "failed", "first attempt"),
        _tc("tests.t", "test_retry", 70.0, "passed"),
    )
    analysis = analyze_reports([report])
    assert analysis.unique_tests == 1
    assert analysis.testcases == 2
    agg = analysis.tests[0]
    assert agg.outcome == "flaky"
    assert agg.time_ms == pytest.approx(70.0)
    assert agg.runs == 1
    assert agg.occurrences == 2
    assert agg.passes == 1
    assert agg.failures == 1
    assert agg.failed_in == ["run.xml"]
    assert len(analysis.flaky_candidates) == 1
    assert analysis.outcomes == {"passed": 1, "failed": 1, "error": 0, "skipped": 0}


def test_pass_plus_error_is_flaky_but_fail_plus_error_is_not():
    r1 = _report(
        "run1.xml",
        _tc("tests.t", "test_pe", 10.0, "passed"),
        _tc("tests.t", "test_fe", 10.0, "failed", "f"),
    )
    r2 = _report(
        "run2.xml",
        _tc("tests.t", "test_pe", 10.0, "error", "setup"),
        _tc("tests.t", "test_fe", 10.0, "error", "setup"),
    )
    analysis = analyze_reports([r1, r2])
    flaky_ids = [c.id for c in analysis.flaky_candidates]
    assert flaky_ids == ["tests.t::test_pe"]
    by_id = {t.id: t for t in analysis.tests}
    assert by_id["tests.t::test_fe"].outcome == "error"
    assert by_id["tests.t::test_fe"].errors == 1
    assert by_id["tests.t::test_fe"].failures == 1


def test_skips_do_not_make_a_test_flaky():
    r1 = _report("run1.xml", _tc("tests.t", "test_s", 10.0, "passed"))
    r2 = _report("run2.xml", _tc("tests.t", "test_s", 0.0, "skipped", "xfail"))
    analysis = analyze_reports([r1, r2])
    assert analysis.flaky_candidates == []
    assert analysis.tests[0].outcome == "passed"
    assert analysis.tests[0].skips == 1


def test_flaky_candidates_sorted_by_failure_count_then_id():
    r1 = _report(
        "run1.xml",
        _tc("tests.t", "test_b", 10.0, "passed"),
        _tc("tests.t", "test_a", 10.0, "passed"),
        _tc("tests.t", "test_c", 10.0, "passed"),
    )
    r2 = _report(
        "run2.xml",
        _tc("tests.t", "test_b", 10.0, "failed", "f"),
        _tc("tests.t", "test_a", 10.0, "failed", "f"),
        _tc("tests.t", "test_c", 10.0, "failed", "f"),
    )
    r3 = _report(
        "run3.xml",
        _tc("tests.t", "test_b", 10.0, "error", "e"),
        _tc("tests.t", "test_a", 10.0, "passed"),
        _tc("tests.t", "test_c", 10.0, "passed"),
    )
    analysis = analyze_reports([r1, r2, r3])
    ids = [c.id for c in analysis.flaky_candidates]
    assert ids == ["tests.t::test_b", "tests.t::test_a", "tests.t::test_c"]
    top = analysis.flaky_candidates[0]
    assert top.passes == 1
    assert top.failures == 1
    assert top.errors == 1
    assert top.failed_in == ["run2.xml", "run3.xml"]
    assert top.runs == 3


def test_file_and_class_grouping_and_shares():
    report = _report(
        "run.xml",
        _tc("tests.test_a", "test_1", 100.0),
        _tc("tests.test_a.TestCls", "test_2", 200.0),
        _tc("tests.test_a.TestCls", "test_3", 50.0),
        _tc("tests.test_b", "test_4", 650.0),
    )
    analysis = analyze_reports([report])
    assert [f.file for f in analysis.files] == ["tests/test_b.py", "tests/test_a.py"]
    assert analysis.files[0].tests == 1
    assert analysis.files[0].total_ms == pytest.approx(650.0)
    assert analysis.files[0].share_pct == pytest.approx(65.0)
    assert analysis.files[1].tests == 3
    assert analysis.files[1].total_ms == pytest.approx(350.0)
    assert analysis.files[1].share_pct == pytest.approx(35.0)

    classes = {c.key: c for c in analysis.classes}
    assert classes["tests/test_a.py::(module)"].tests == 1
    assert classes["tests/test_a.py::(module)"].total_ms == pytest.approx(100.0)
    assert classes["tests/test_a.py::TestCls"].tests == 2
    assert classes["tests/test_a.py::TestCls"].total_ms == pytest.approx(250.0)
    assert classes["tests/test_b.py::(module)"].total_ms == pytest.approx(650.0)
    assert [c.key for c in analysis.classes] == [
        "tests/test_b.py::(module)",
        "tests/test_a.py::TestCls",
        "tests/test_a.py::(module)",
    ]


def test_unknown_classname_groups_under_unknown_file():
    report = _report("run.xml", _tc("", "test_orphan", 25.0))
    analysis = analyze_reports([report])
    assert analysis.files[0].file == "(unknown)"
    assert analysis.classes[0].key == "(unknown)::(module)"
    assert analysis.tests[0].id == "::test_orphan"


def test_failures_and_skipped_entries_keep_input_order():
    r1 = _report(
        "r1.xml",
        _tc("a", "test_fail", 10.0, "failed", "m1"),
        _tc("a", "test_skip", 0.0, "skipped", "why"),
    )
    r2 = _report(
        "r2.xml",
        _tc("a", "test_err", 10.0, "error", "m2"),
    )
    analysis = analyze_reports([r1, r2])
    assert [(f.file, f.id, f.outcome, f.message) for f in analysis.failures] == [
        ("r1.xml", "a::test_fail", "failed", "m1"),
        ("r2.xml", "a::test_err", "error", "m2"),
    ]
    assert [(f.file, f.id, f.message) for f in analysis.skipped] == [("r1.xml", "a::test_skip", "why")]


def test_empty_reports_analysis_does_not_crash():
    analysis = analyze_reports([_report("empty.xml")])
    assert analysis.unique_tests == 0
    assert analysis.testcases == 0
    assert analysis.total_ms == 0.0
    assert analysis.tests == []
    assert analysis.files == []
    assert analysis.classes == []
    assert analysis.slowest_tests == []
    assert analysis.flaky_candidates == []
    assert analysis.outcomes == {"passed": 0, "failed": 0, "error": 0, "skipped": 0}


# ------------------------------------------------------------------ baseline


def _baseline():
    return _report(
        "base.xml",
        _tc("t", "test_flat", 500.0),
        _tc("t", "test_faster", 500.0),
        _tc("t", "test_new", 100.0),
        _tc("t", "test_zero", 0.0),
    )


def test_baseline_regressions_require_both_thresholds():
    current = _report(
        "cur.xml",
        _tc("t", "test_flat", 650.0),  # +150 ms, +30% -> regression
        _tc("t", "test_faster", 400.0),  # -100 ms -> improvement
        _tc("t", "test_zero", 150.0),  # baseline 0 -> +150 ms, pct n/a -> regression
        _tc("t", "test_added", 900.0),  # new test
    )
    analysis = analyze_reports([current], _baseline(), regress_ms=100.0, regress_pct=20.0)
    cmp = analysis.baseline
    assert cmp is not None
    assert cmp.baseline_tests == 4
    assert cmp.matched == 3
    assert cmp.new_tests == ["t::test_added"]
    assert cmp.removed_tests == ["t::test_new"]
    assert [r.id for r in cmp.regressions] == ["t::test_flat", "t::test_zero"]
    assert cmp.regressions[0].baseline_ms == pytest.approx(500.0)
    assert cmp.regressions[0].current_ms == pytest.approx(650.0)
    assert cmp.regressions[0].delta_ms == pytest.approx(150.0)
    assert cmp.regressions[0].delta_pct == pytest.approx(30.0)
    assert cmp.regressions[1].delta_ms == pytest.approx(150.0)
    assert cmp.regressions[1].delta_pct is None
    assert [r.id for r in cmp.improvements] == ["t::test_faster"]
    assert cmp.improvements[0].delta_ms == pytest.approx(-100.0)
    assert cmp.improvements[0].delta_pct == pytest.approx(-20.0)


def test_absolute_threshold_met_but_percent_below_is_not_regression():
    current = _report("cur.xml", _tc("t", "test_flat", 610.0))  # +110 ms, +22% -> regression with pct 20
    base = _report("base.xml", _tc("t", "test_flat", 500.0))
    cmp = analyze_reports([current], base, regress_ms=100.0, regress_pct=30.0).baseline
    assert cmp is not None
    assert cmp.regressions == []
    assert cmp.improvements == []


def test_percent_threshold_met_but_absolute_below_is_not_regression():
    base = _report("base.xml", _tc("t", "test_small", 10.0))
    current = _report("cur.xml", _tc("t", "test_small", 40.0))  # +30 ms, +300%
    cmp = analyze_reports([current], base, regress_ms=50.0, regress_pct=20.0).baseline
    assert cmp is not None
    assert cmp.regressions == []


def test_exact_threshold_boundary_is_a_regression():
    base = _report("base.xml", _tc("t", "test_edge", 400.0))
    current = _report("cur.xml", _tc("t", "test_edge", 500.0))  # +100 ms and +25% exactly
    cmp = analyze_reports([current], base, regress_ms=100.0, regress_pct=25.0).baseline
    assert cmp is not None
    assert [r.id for r in cmp.regressions] == ["t::test_edge"]


def test_just_below_absolute_threshold_is_not_regression():
    base = _report("base.xml", _tc("t", "test_edge", 400.0))
    current = _report("cur.xml", _tc("t", "test_edge", 499.0))  # +99 ms, +24.75%
    cmp = analyze_reports([current], base, regress_ms=100.0, regress_pct=20.0).baseline
    assert cmp is not None
    assert cmp.regressions == []


def test_zero_thresholds_flag_any_slowdown():
    base = _report("base.xml", _tc("t", "test_a", 100.0), _tc("t", "test_b", 100.0))
    current = _report("cur.xml", _tc("t", "test_a", 101.0), _tc("t", "test_b", 100.0))
    cmp = analyze_reports([current], base, regress_ms=0.0, regress_pct=0.0).baseline
    assert cmp is not None
    assert [r.id for r in cmp.regressions] == ["t::test_a"]


def test_unchanged_test_is_not_regression():
    base = _report("base.xml", _tc("t", "test_same", 123.0))
    current = _report("cur.xml", _tc("t", "test_same", 123.0))
    cmp = analyze_reports([current], base).baseline
    assert cmp is not None
    assert cmp.regressions == []
    assert cmp.improvements == []


def test_baseline_zero_but_small_delta_is_not_regression():
    base = _report("base.xml", _tc("t", "test_zero", 0.0))
    current = _report("cur.xml", _tc("t", "test_zero", 50.0))
    cmp = analyze_reports([current], base, regress_ms=100.0, regress_pct=20.0).baseline
    assert cmp is not None
    assert cmp.regressions == []


def test_baseline_zero_delta_is_exact_new_test_case():
    base = _report("base.xml", _tc("t", "test_zero", 0.0))
    current = _report("cur.xml", _tc("t", "test_zero", 100.0))
    cmp = analyze_reports([current], base, regress_ms=100.0, regress_pct=20.0).baseline
    assert cmp is not None
    assert [r.id for r in cmp.regressions] == ["t::test_zero"]
    assert cmp.regressions[0].delta_pct is None
    assert cmp.regressions[0].delta_ms == pytest.approx(100.0)


def test_baseline_uses_max_time_when_current_has_multiple_runs():
    base = _report("base.xml", _tc("t", "test_a", 100.0))
    r1 = _report("r1.xml", _tc("t", "test_a", 300.0))
    r2 = _report("r2.xml", _tc("t", "test_a", 120.0))
    cmp = analyze_reports([r1, r2], base).baseline
    assert cmp is not None
    assert cmp.regressions[0].current_ms == pytest.approx(300.0)
    assert cmp.regressions[0].delta_ms == pytest.approx(200.0)


def test_baseline_duplicate_testcase_uses_max_time():
    base = _report("base.xml", _tc("t", "test_a", 100.0), _tc("t", "test_a", 250.0))
    current = _report("cur.xml", _tc("t", "test_a", 400.0))
    cmp = analyze_reports([current], base).baseline
    assert cmp is not None
    assert cmp.baseline_tests == 1
    assert cmp.matched == 1
    assert cmp.regressions[0].baseline_ms == pytest.approx(250.0)
    assert cmp.regressions[0].delta_ms == pytest.approx(150.0)


def test_regressions_sorted_by_delta_then_id():
    base = _report("base.xml", _tc("t", "test_a", 100.0), _tc("t", "test_b", 100.0), _tc("t", "test_c", 100.0))
    current = _report(
        "cur.xml",
        _tc("t", "test_a", 300.0),
        _tc("t", "test_b", 400.0),
        _tc("t", "test_c", 300.0),
    )
    cmp = analyze_reports([current], base).baseline
    assert cmp is not None
    assert [r.id for r in cmp.regressions] == ["t::test_b", "t::test_a", "t::test_c"]


def test_improvements_sorted_most_negative_first():
    base = _report("base.xml", _tc("t", "test_a", 500.0), _tc("t", "test_b", 500.0), _tc("t", "test_c", 500.0))
    current = _report(
        "cur.xml",
        _tc("t", "test_a", 300.0),
        _tc("t", "test_b", 100.0),
        _tc("t", "test_c", 250.0),
    )
    cmp = analyze_reports([current], base).baseline
    assert cmp is not None
    assert [r.id for r in cmp.improvements] == ["t::test_b", "t::test_c", "t::test_a"]


def test_baseline_empty_or_no_overlap():
    base = _report("base.xml")
    current = _report("cur.xml", _tc("t", "test_a", 10.0))
    cmp = analyze_reports([current], base).baseline
    assert cmp is not None
    assert cmp.baseline_tests == 0
    assert cmp.matched == 0
    assert cmp.new_tests == ["t::test_a"]
    assert cmp.removed_tests == []
    assert cmp.regressions == []
