from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"
OUTPUTS = ("report.txt", "report.md", "report.json")


def _run_demo(tmp_path: Path) -> subprocess.CompletedProcess[str]:
    env = dict(os.environ)
    env["PYTEST_SLOW_REPORT_DEMO_OUT"] = str(tmp_path)
    env["PYTEST_SLOW_REPORT_BIN"] = f"{sys.executable} -m pytest_slow_report"
    env["PYTHON"] = sys.executable
    return subprocess.run(
        ["bash", str(EXAMPLES / "run_demo.sh")],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )


def test_run_demo_reproduces_committed_examples(tmp_path):
    result = _run_demo(tmp_path)
    assert result.returncode == 0, result.stderr
    assert "examples regenerated" in result.stdout
    for name in OUTPUTS:
        fresh = (tmp_path / name).read_text(encoding="utf-8")
        committed = (EXAMPLES / name).read_text(encoding="utf-8")
        assert fresh == committed, f"{name} is stale — rerun examples/run_demo.sh"


def test_committed_json_report_values():
    payload = json.loads((EXAMPLES / "report.json").read_text(encoding="utf-8"))
    assert payload["summary"]["reports"] == 2
    assert payload["summary"]["unique_tests"] == 21
    assert payload["summary"]["testcases"] == 42
    assert payload["summary"]["total_ms"] == 7599.0
    assert payload["summary"]["outcomes"] == {"passed": 36, "failed": 4, "error": 0, "skipped": 2}
    assert [t["id"] for t in payload["slowest_tests"]] == [
        "tests.test_db::test_full_scan",
        "tests.test_report::test_render_table",
        "tests.test_db.TestQueries::test_slow_query",
        "tests.test_db.TestQueries::test_group_by_day",
        "tests.test_db::test_migrate",
    ]
    assert [f["share_pct"] for f in payload["slowest_files"]] == [66.3, 19.2, 14.5]
    assert payload["baseline"]["matched"] == 18
    assert payload["baseline"]["new"] == 3
    assert payload["baseline"]["removed"] == 1
    assert [r["id"] for r in payload["baseline"]["regressions"]] == [
        "tests.test_report::test_render_table",
        "tests.test_db::test_full_scan",
        "tests.test_db.TestQueries::test_group_by_day",
    ]
    assert [r["id"] for r in payload["baseline"]["improvements"]] == ["tests.test_db::test_migrate"]
    assert [c["id"] for c in payload["flaky_candidates"]] == [
        "tests.test_api::test_webhook_retry",
        "tests.test_report.TestMarkdown::test_tables",
    ]
    assert payload["exit_code"] == 0


def test_committed_text_report_contents():
    text = (EXAMPLES / "report.txt").read_text(encoding="utf-8")
    assert "Total test time  : 7,599.0 ms (7.60 s)" in text
    assert "Regressions (3)" in text
    assert "tests.test_report::test_render_table" in text
    assert "Flaky candidates (2)" in text
    assert "Failures (4)" in text
    assert "Skipped (2)" in text
    assert "\x1b[" not in text


def test_committed_markdown_report_contents():
    md = (EXAMPLES / "report.md").read_text(encoding="utf-8")
    assert "### Slowest tests (top 5)" in md
    assert "**Regressions: 3**" in md
    assert "**Improvements: 1**" in md
    assert "### Flaky candidates (2)" in md
    assert "| `tests.test_db::test_full_scan` |" in md
