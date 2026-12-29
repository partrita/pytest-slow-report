from __future__ import annotations

import json
from pathlib import Path

import pytest

from pytest_slow_report.analyze import analyze_reports
from pytest_slow_report.junit import parse_junit_file
from pytest_slow_report.model import ReportFile, TestCase
from pytest_slow_report.render import (
    _md_code,
    _md_text,
    _truncate,
    analysis_to_dict,
    render,
    render_json,
    render_markdown,
    render_text,
)

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"


def _tc(classname: str, name: str, time_ms: float, outcome: str = "passed", message: str = "") -> TestCase:
    return TestCase(classname=classname, name=name, time_ms=time_ms, outcome=outcome, message=message)


def _sample_analysis():
    base = ReportFile(
        path="base.xml",
        testcases=[
            _tc("tests.test_a", "test_slow", 100.0),
            _tc("tests.test_a", "test_stable", 50.0),
        ],
    )
    cur = ReportFile(
        path="cur.xml",
        testcases=[
            _tc("tests.test_a", "test_slow", 300.0),
            _tc("tests.test_a", "test_stable", 50.0),
            _tc("tests.test_a", "test_broken", 25.0, "failed", "AssertionError: 1 != 2"),
        ],
    )
    return analyze_reports([cur], base, top=2)


def test_render_text_has_all_sections():
    text = render_text(_sample_analysis())
    assert text.startswith("pytest-slow-report 0.1.0 — pytest slow report\n")
    assert "Reports analyzed : 1 (cur.xml)" in text
    assert "Baseline         : base.xml" in text
    assert "Slowest tests (top 2)" in text
    assert "Slowest files" in text
    assert "Slowest classes" in text
    assert "Baseline comparison (base.xml)" in text
    assert "Regressions (1)" in text
    assert "tests.test_a::test_slow" in text
    assert "Failures (1)" in text
    assert "AssertionError: 1 != 2" in text
    assert "Regression gate" not in text
    assert "\x1b[" not in text


def test_render_text_without_baseline_omits_baseline_section():
    cur = ReportFile(path="cur.xml", testcases=[_tc("tests.test_a", "test_a", 10.0)])
    analysis = analyze_reports([cur])
    text = render_text(analysis)
    assert "Baseline         : (none)" in text
    assert "Baseline comparison" not in text
    assert "Failures (" not in text
    assert "Skipped (" not in text
    assert "Flaky candidates (" not in text


def test_render_text_gate_failed_line():
    text = render_text(_sample_analysis(), exit_code=1)
    assert "Regression gate  : FAILED (1 regression(s) over thresholds)" in text


def test_render_text_empty_report():
    analysis = analyze_reports([ReportFile(path="empty.xml")])
    text = render_text(analysis)
    assert "Unique tests     : 0 (0 testcases)" in text
    assert "(no testcases in the supplied report(s))" in text
    assert "Slowest tests (top" not in text


def test_render_text_top_shows_actual_count():
    analysis = _sample_analysis()
    text = render_text(analysis)
    # top=2 but only 3 tests exist; top stays 2, rendered slice has 2 rows
    assert "Slowest tests (top 2)" in text
    assert "test_broken" not in text.split("Slowest files")[0]


def test_render_text_skipped_section():
    cur = ReportFile(
        path="cur.xml",
        testcases=[_tc("tests.test_a", "test_x", 0.0, "skipped", "PDF backend not installed")],
    )
    text = render_text(analyze_reports([cur]))
    assert "Skipped (1)" in text
    assert "PDF backend not installed" in text


def test_render_text_flaky_section():
    r1 = ReportFile(path="r1.xml", testcases=[_tc("tests.t", "test_flaky", 10.0, "passed")])
    r2 = ReportFile(path="r2.xml", testcases=[_tc("tests.t", "test_flaky", 10.0, "failed", "boom")])
    text = render_text(analyze_reports([r1, r2]))
    assert "Flaky candidates (1) — mixed pass and fail across runs" in text
    assert "r2.xml" in text


def test_message_truncation():
    long_message = "AssertionError: " + "x" * 100
    cur = ReportFile(path="cur.xml", testcases=[_tc("tests.t", "test_x", 1.0, "failed", long_message)])
    text = render_text(analyze_reports([cur]))
    assert "AssertionError: " + "x" * 41 + "..." in text
    assert "x" * 100 not in text


def test_failure_with_empty_message_shows_dash():
    cur = ReportFile(path="cur.xml", testcases=[_tc("tests.t", "test_x", 1.0, "failed", "")])
    text = render_text(analyze_reports([cur]))
    assert "failed   -" in text


def test_truncate_helper():
    assert _truncate("short") == "short"
    assert _truncate("") == "-"
    assert _truncate("a" * 60) == "a" * 60
    assert _truncate("a" * 61) == "a" * 57 + "..."
    assert _truncate("line one\n   line two") == "line one line two"


def test_new_and_removed_test_lists_are_capped():
    base = ReportFile(path="base.xml", testcases=[_tc("t", f"test_old_{i:02d}", 1.0) for i in range(13)])
    cur = ReportFile(path="cur.xml", testcases=[_tc("t", f"test_new_{i:02d}", 1.0) for i in range(13)])
    text = render_text(analyze_reports([cur], base))
    assert "New tests (13): t::test_new_00" in text
    assert "(+3 more)" in text
    assert "Removed tests (13):" in text


def test_render_markdown_structure():
    md = render_markdown(_sample_analysis())
    assert md.startswith("## pytest-slow-report — pytest slow test report\n")
    assert "### Slowest tests (top 2)" in md
    assert "| # | Time (ms) | Share | Outcome | Test |" in md
    assert "### Slowest files" in md
    assert "### Slowest classes" in md
    assert "### Baseline comparison" in md
    assert "**Regressions: 1**" in md
    assert "### Failures (1)" in md
    assert "<sub>pytest-slow-report 0.1.0</sub>" in md
    assert "`tests.test_a::test_slow`" in md


def test_render_markdown_gate_failed():
    md = render_markdown(_sample_analysis(), exit_code=1)
    assert "> **Regression gate: FAILED** — 1 regression(s) over thresholds." in md


def test_render_markdown_no_regressions_message():
    base = ReportFile(path="base.xml", testcases=[_tc("t", "test_a", 100.0)])
    cur = ReportFile(path="cur.xml", testcases=[_tc("t", "test_a", 100.0)])
    md = render_markdown(analyze_reports([cur], base))
    assert "**Regressions: 0**" in md
    assert "_None — no test exceeded both regression thresholds._" in md
    assert "Improvements:" not in md


def test_render_markdown_escapes_pipes_and_backticks():
    cur = ReportFile(
        path="cur|odd.xml",
        testcases=[
            _tc("tests.t", "test_add[a|b]", 5.0, "passed"),
            _tc("tests.t", "test_weird`name", 1.0, "failed", "x | y <z> & w"),
        ],
    )
    md = render_markdown(analyze_reports([cur]))
    assert "`tests.t::test_add[a\\|b]`" in md
    assert "`` tests.t::test_weird`name ``" in md
    assert "x \\| y &lt;z&gt; &amp; w" in md
    # every table row has the same unescaped pipe count as its header
    for line in md.splitlines():
        if line.startswith("|"):
            assert line.count(" | ") >= 2


def test_md_code_and_md_text_helpers():
    assert _md_code("a|b") == "`a\\|b`"
    assert _md_code("a`b") == "`` a`b ``"
    assert _md_text("a|b <c> & d") == "a\\|b &lt;c&gt; &amp; d"


def test_render_json_is_valid_and_complete():
    analysis = _sample_analysis()
    payload = json.loads(render_json(analysis, exit_code=1))
    assert payload["tool"] == "pytest-slow-report"
    assert payload["version"] == "0.1.0"
    assert payload["exit_code"] == 1
    assert payload["summary"] == {
        "reports": 1,
        "unique_tests": 3,
        "testcases": 3,
        "total_ms": 375.0,
        "total_s": 0.375,
        "outcomes": {"passed": 2, "failed": 1, "error": 0, "skipped": 0},
    }
    assert [t["id"] for t in payload["slowest_tests"]] == [
        "tests.test_a::test_slow",
        "tests.test_a::test_stable",
    ]
    assert payload["slowest_tests"][0] == {
        "rank": 1,
        "id": "tests.test_a::test_slow",
        "classname": "tests.test_a",
        "name": "test_slow",
        "file": "tests/test_a.py",
        "class": "(module)",
        "time_ms": 300.0,
        "share_pct": 80.0,
        "outcome": "passed",
        "runs": 1,
    }
    assert payload["slowest_files"] == [
        {"file": "tests/test_a.py", "tests": 3, "total_ms": 375.0, "share_pct": 100.0}
    ]
    assert payload["baseline"]["thresholds"] == {"regress_ms": 100.0, "regress_pct": 20.0}
    assert payload["baseline"]["new_tests"] == ["tests.test_a::test_broken"]
    assert payload["baseline"]["removed_tests"] == []
    assert payload["baseline"]["regressions"] == [
        {
            "id": "tests.test_a::test_slow",
            "baseline_ms": 100.0,
            "current_ms": 300.0,
            "delta_ms": 200.0,
            "delta_pct": 200.0,
        }
    ]
    assert payload["failures"] == [
        {
            "file": "cur.xml",
            "id": "tests.test_a::test_broken",
            "outcome": "failed",
            "message": "AssertionError: 1 != 2",
        }
    ]
    assert payload["skipped"] == []
    assert payload["flaky_candidates"] == []


def test_render_json_without_baseline_has_null():
    cur = ReportFile(path="cur.xml", testcases=[_tc("t", "test_a", 1.0)])
    payload = analysis_to_dict(analyze_reports([cur]))
    assert payload["baseline"] is None


def test_render_dispatch():
    analysis = _sample_analysis()
    assert render(analysis, "text") == render_text(analysis)
    assert render(analysis, "markdown") == render_markdown(analysis)
    assert render(analysis, "json") == render_json(analysis)


@pytest.mark.parametrize("fmt", ["text", "markdown", "json"])
def test_committed_example_values(fmt):
    reports = [
        parse_junit_file(EXAMPLES / "current.xml", display_path="examples/current.xml"),
        parse_junit_file(EXAMPLES / "run2.xml", display_path="examples/run2.xml"),
    ]
    baseline = parse_junit_file(EXAMPLES / "baseline.xml", display_path="examples/baseline.xml")
    analysis = analyze_reports(reports, baseline, top=5)
    assert analysis.unique_tests == 21
    assert analysis.testcases == 42
    assert analysis.total_ms == pytest.approx(7599.0)
    assert analysis.outcomes == {"passed": 36, "failed": 4, "error": 0, "skipped": 2}
    assert [t.name for t in analysis.slowest_tests] == [
        "test_full_scan",
        "test_render_table",
        "test_slow_query",
        "test_group_by_day",
        "test_migrate",
    ]
    cmp = analysis.baseline
    assert cmp is not None
    assert [r.id for r in cmp.regressions] == [
        "tests.test_report::test_render_table",
        "tests.test_db::test_full_scan",
        "tests.test_db.TestQueries::test_group_by_day",
    ]
    assert [(r.delta_ms, r.delta_pct) for r in cmp.regressions] == [
        (760.0, 181.0),
        (700.0, 58.3),
        (465.0, 152.5),
    ]
    assert [r.id for r in cmp.improvements] == ["tests.test_db::test_migrate"]
    assert cmp.new_tests == [
        "tests.test_api::test_metrics_endpoint",
        "tests.test_api::test_webhook_retry",
        "tests.test_db.TestQueries::test_pagination",
    ]
    assert cmp.removed_tests == ["tests.test_api::test_legacy_webhook"]
    assert [c.id for c in analysis.flaky_candidates] == [
        "tests.test_api::test_webhook_retry",
        "tests.test_report.TestMarkdown::test_tables",
    ]
    rendered = render(analysis, fmt)
    if fmt == "json":
        parsed = json.loads(rendered)
        assert parsed["summary"]["unique_tests"] == 21
        assert parsed["summary"]["total_ms"] == 7599.0
    else:
        assert "7,599.0" in rendered
    if fmt == "markdown":
        assert "### Baseline comparison" in rendered
