from __future__ import annotations

import json
from pathlib import Path

import pytest

from pytest_slow_report.cli import main

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = ROOT / "examples"

CURRENT = str(EXAMPLES / "current.xml")
BASELINE = str(EXAMPLES / "baseline.xml")
RUN2 = str(EXAMPLES / "run2.xml")


def test_version_subcommand(capsys):
    assert main(["version"]) == 0
    assert capsys.readouterr().out == "pytest-slow-report 0.1.0\n"


def test_version_flag(capsys):
    with pytest.raises(SystemExit) as excinfo:
        main(["--version"])
    assert excinfo.value.code == 0
    assert "pytest-slow-report 0.1.0" in capsys.readouterr().out


def test_analyze_prints_text_by_default(capsys):
    assert main(["analyze", CURRENT, "--top", "3"]) == 0
    out = capsys.readouterr().out
    assert out.startswith("pytest-slow-report 0.1.0 — pytest slow report")
    assert "Slowest tests (top 3)" in out
    assert "Baseline         : (none)" in out


def test_analyze_json_format(capsys):
    assert main(["analyze", CURRENT, RUN2, "--baseline", BASELINE, "--top", "5", "--format", "json"]) == 0
    payload = json.loads(capsys.readouterr().out)
    assert payload["summary"]["unique_tests"] == 21
    assert len(payload["baseline"]["regressions"]) == 3
    assert payload["exit_code"] == 0


def test_analyze_markdown_format(capsys):
    assert main(["analyze", CURRENT, "--format", "markdown"]) == 0
    out = capsys.readouterr().out
    assert out.startswith("## pytest-slow-report")
    assert "### Slowest tests" in out


def test_fail_on_regression_exits_1_and_still_prints(capsys):
    code = main(["analyze", CURRENT, "--baseline", BASELINE, "--fail-on-regression"])
    assert code == 1
    out = capsys.readouterr().out
    assert "Regression gate  : FAILED (3 regression(s) over thresholds)" in out


def test_fail_on_regression_clean_exits_0(capsys):
    assert main(["analyze", BASELINE, "--baseline", BASELINE, "--fail-on-regression"]) == 0
    assert "Regression gate" not in capsys.readouterr().out


def test_fail_on_regression_without_baseline_exits_0(capsys):
    assert main(["analyze", CURRENT, "--fail-on-regression"]) == 0
    assert "Regression gate" not in capsys.readouterr().out


def test_fail_on_regression_thresholds_can_suppress(capsys):
    code = main(
        [
            "analyze",
            CURRENT,
            "--baseline",
            BASELINE,
            "--regress-ms",
            "5000",
            "--fail-on-regression",
        ]
    )
    assert code == 0


def test_output_file_writes_report_and_prints_nothing(capsys, tmp_path):
    out = tmp_path / "report.txt"
    assert main(["analyze", CURRENT, "--top", "3", "--output", str(out)]) == 0
    assert capsys.readouterr().out == ""
    text = out.read_text(encoding="utf-8")
    assert text.startswith("pytest-slow-report 0.1.0 — pytest slow report")
    assert text.endswith("\n")


def test_output_extension_infers_json(tmp_path):
    out = tmp_path / "report.json"
    assert main(["analyze", CURRENT, "--output", str(out)]) == 0
    payload = json.loads(out.read_text(encoding="utf-8"))
    assert payload["tool"] == "pytest-slow-report"


@pytest.mark.parametrize("suffix", [".md", ".markdown", ".MD"])
def test_output_extension_infers_markdown(tmp_path, suffix):
    out = tmp_path / f"report{suffix}"
    assert main(["analyze", CURRENT, "--output", str(out)]) == 0
    assert out.read_text(encoding="utf-8").startswith("## pytest-slow-report")


def test_explicit_format_overrides_extension(tmp_path):
    out = tmp_path / "report.json"
    assert main(["analyze", CURRENT, "--format", "text", "--output", str(out)]) == 0
    assert out.read_text(encoding="utf-8").startswith("pytest-slow-report 0.1.0")


def test_output_exit_code_with_fail_on_regression(tmp_path):
    out = tmp_path / "report.json"
    code = main(
        ["analyze", CURRENT, "--baseline", BASELINE, "--fail-on-regression", "--output", str(out)]
    )
    assert code == 1
    payload = json.loads(out.read_text(encoding="utf-8"))
    assert payload["exit_code"] == 1


def test_missing_file_exits_2(capsys):
    assert main(["analyze", str(EXAMPLES / "missing.xml")]) == 2
    err = capsys.readouterr().err
    assert "error:" in err
    assert "file not found" in err


def test_malformed_xml_exits_2(capsys, tmp_path):
    bad = tmp_path / "bad.xml"
    bad.write_text("<testsuite><testcase></testsuite>", encoding="utf-8")
    assert main(["analyze", str(bad)]) == 2
    assert "invalid XML" in capsys.readouterr().err


def test_missing_baseline_exits_2(capsys):
    assert main(["analyze", CURRENT, "--baseline", str(EXAMPLES / "nope.xml")]) == 2
    assert "file not found" in capsys.readouterr().err


def test_missing_report_among_many_exits_2(capsys):
    assert main(["analyze", CURRENT, str(EXAMPLES / "nope.xml")]) == 2
    assert capsys.readouterr().out == ""


@pytest.mark.parametrize(
    "args",
    [
        ["analyze", CURRENT, "--top", "-1"],
        ["analyze", CURRENT, "--regress-ms", "-5"],
        ["analyze", CURRENT, "--regress-pct", "-0.1"],
        ["analyze", CURRENT, "--regress-ms", "nan"],
        ["analyze", CURRENT, "--regress-pct", "inf"],
    ],
)
def test_invalid_numeric_options_exit_2(capsys, args):
    assert main(args) == 2
    assert "error:" in capsys.readouterr().err


def test_invalid_format_is_argparse_error():
    with pytest.raises(SystemExit) as excinfo:
        main(["analyze", CURRENT, "--format", "yaml"])
    assert excinfo.value.code == 2


def test_unknown_subcommand_is_argparse_error():
    with pytest.raises(SystemExit) as excinfo:
        main(["frobnicate"])
    assert excinfo.value.code == 2


def test_no_subcommand_is_argparse_error():
    with pytest.raises(SystemExit) as excinfo:
        main([])
    assert excinfo.value.code == 2


def test_unwritable_output_exits_2(capsys, tmp_path):
    # a directory path cannot be opened for writing
    assert main(["analyze", CURRENT, "--output", str(tmp_path)]) == 2
    assert "cannot write" in capsys.readouterr().err


def test_top_zero_shows_all_tests(capsys):
    assert main(["analyze", CURRENT, RUN2, "--top", "0", "--format", "json"]) == 0
    payload = json.loads(capsys.readouterr().out)
    assert len(payload["slowest_tests"]) == 21
