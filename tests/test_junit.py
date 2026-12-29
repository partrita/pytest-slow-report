from __future__ import annotations

import pytest

from pytest_slow_report.junit import JunitError, parse_junit_file


def _write(tmp_path, name: str, text: str):
    p = tmp_path / name
    p.write_text(text, encoding="utf-8")
    return p


def test_parse_testsuites_root(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        """<?xml version="1.0" encoding="utf-8"?>
<testsuites name="pytest tests">
  <testsuite name="pytest" tests="2" time="0.5">
    <testcase classname="tests.test_a" name="test_one" time="0.250" />
    <testcase classname="tests.test_b.TestB" name="test_two" time="1.5" />
  </testsuite>
</testsuites>
""",
    )
    report = parse_junit_file(p)
    assert report.path == str(p)
    assert len(report.testcases) == 2
    first, second = report.testcases
    assert first.classname == "tests.test_a"
    assert first.name == "test_one"
    assert first.time_ms == pytest.approx(250.0)
    assert first.outcome == "passed"
    assert first.message == ""
    assert first.id == "tests.test_a::test_one"
    assert second.time_ms == pytest.approx(1500.0)
    assert second.id == "tests.test_b.TestB::test_two"


def test_parse_testsuite_root_directly(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        '<testsuite name="pytest"><testcase classname="t.x" name="test_a" time="0.01"/></testsuite>',
    )
    report = parse_junit_file(p)
    assert [tc.id for tc in report.testcases] == ["t.x::test_a"]


def test_nested_testsuites_are_collected(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        """<testsuites>
  <testsuite name="outer">
    <testsuite name="inner">
      <testcase classname="a" name="test_in" time="0.1"/>
    </testsuite>
    <testcase classname="a" name="test_out" time="0.2"/>
  </testsuite>
</testsuites>""",
    )
    report = parse_junit_file(p)
    assert sorted(tc.name for tc in report.testcases) == ["test_in", "test_out"]


def test_namespaced_xml_is_supported(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        """<testsuites xmlns="http://example.com/junit">
  <testsuite name="s">
    <testcase classname="pkg.test_x" name="test_ns" time="0.5">
      <failure message="boom"/>
    </testcase>
  </testsuite>
</testsuites>""",
    )
    report = parse_junit_file(p)
    assert len(report.testcases) == 1
    assert report.testcases[0].outcome == "failed"
    assert report.testcases[0].message == "boom"


def test_outcome_mapping(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        """<testsuite>
  <testcase classname="c" name="ok" time="0.1"/>
  <testcase classname="c" name="fail" time="0.1"><failure message="assert x"/></testcase>
  <testcase classname="c" name="err" time="0.1"><error message="setup failed"/></testcase>
  <testcase classname="c" name="skip" time="0.1"><skipped message="not installed"/></testcase>
</testsuite>""",
    )
    report = parse_junit_file(p)
    outcomes = {tc.name: tc.outcome for tc in report.testcases}
    assert outcomes == {"ok": "passed", "fail": "failed", "err": "error", "skip": "skipped"}


def test_outcome_precedence_error_over_failure_over_skipped(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        """<testsuite>
  <testcase classname="c" name="xfail_warn" time="0.1">
    <failure message="f"/><skipped message="s"/>
  </testcase>
  <testcase classname="c" name="err_and_fail" time="0.1">
    <failure message="f"/><error message="e"/>
  </testcase>
</testsuite>""",
    )
    report = parse_junit_file(p)
    by_name = {tc.name: tc for tc in report.testcases}
    assert by_name["xfail_warn"].outcome == "failed"
    assert by_name["xfail_warn"].message == "f"
    assert by_name["err_and_fail"].outcome == "error"
    assert by_name["err_and_fail"].message == "e"


def test_failure_message_falls_back_to_first_text_line(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        """<testsuite>
  <testcase classname="c" name="t" time="0.1">
    <failure>tests/test_x.py:10: AssertionError
second line ignored</failure>
  </testcase>
</testsuite>""",
    )
    report = parse_junit_file(p)
    assert report.testcases[0].message == "tests/test_x.py:10: AssertionError"


def test_empty_failure_element_has_empty_message(tmp_path):
    p = _write(tmp_path, "r.xml", '<testsuite><testcase classname="c" name="t"><failure/></testcase></testsuite>')
    report = parse_junit_file(p)
    assert report.testcases[0].outcome == "failed"
    assert report.testcases[0].message == ""


def test_whitespace_in_message_is_collapsed(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        '<testsuite><testcase classname="c" name="t"><failure message="  line one\n   line two  "/></testcase></testsuite>',
    )
    report = parse_junit_file(p)
    assert report.testcases[0].message == "line one line two"


def test_missing_time_attribute_defaults_to_zero(tmp_path):
    p = _write(tmp_path, "r.xml", '<testsuite><testcase classname="c" name="t"/></testsuite>')
    report = parse_junit_file(p)
    assert report.testcases[0].time_ms == 0.0


def test_empty_time_attribute_defaults_to_zero(tmp_path):
    p = _write(tmp_path, "r.xml", '<testsuite><testcase classname="c" name="t" time=""/></testsuite>')
    report = parse_junit_file(p)
    assert report.testcases[0].time_ms == 0.0


def test_scientific_notation_time_is_accepted(tmp_path):
    p = _write(tmp_path, "r.xml", '<testsuite><testcase classname="c" name="t" time="1.5e-3"/></testsuite>')
    report = parse_junit_file(p)
    assert report.testcases[0].time_ms == pytest.approx(1.5)


@pytest.mark.parametrize("bad", ["abc", "-1", "inf", "-inf", "nan"])
def test_invalid_time_values_raise(tmp_path, bad):
    p = _write(tmp_path, "r.xml", f'<testsuite><testcase classname="c" name="t" time="{bad}"/></testsuite>')
    with pytest.raises(JunitError):
        parse_junit_file(p)


def test_missing_classname_and_name_defaults(tmp_path):
    p = _write(tmp_path, "r.xml", '<testsuite><testcase time="0.1"/></testsuite>')
    report = parse_junit_file(p)
    tc = report.testcases[0]
    assert tc.classname == ""
    assert tc.name == "(unnamed)"
    assert tc.id == "::(unnamed)"


def test_attributes_are_stripped(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        '<testsuite><testcase classname=" tests.test_a " name=" test_one " time="0.1"/></testsuite>',
    )
    report = parse_junit_file(p)
    assert report.testcases[0].id == "tests.test_a::test_one"


def test_empty_testsuites_element_is_valid_with_zero_cases(tmp_path):
    p = _write(tmp_path, "r.xml", "<testsuites/>")
    report = parse_junit_file(p)
    assert report.testcases == []


def test_empty_testsuite_element_is_valid_with_zero_cases(tmp_path):
    p = _write(tmp_path, "r.xml", '<testsuite name="pytest" tests="0"/>')
    report = parse_junit_file(p)
    assert report.testcases == []


def test_malformed_xml_raises(tmp_path):
    p = _write(tmp_path, "r.xml", "<testsuite><testcase></testsuite>")
    with pytest.raises(JunitError, match="invalid XML"):
        parse_junit_file(p)


def test_empty_file_raises(tmp_path):
    p = _write(tmp_path, "r.xml", "")
    with pytest.raises(JunitError, match="empty file"):
        parse_junit_file(p)


def test_whitespace_only_file_raises(tmp_path):
    p = _write(tmp_path, "r.xml", "   \n\t\n")
    with pytest.raises(JunitError, match="empty file"):
        parse_junit_file(p)


def test_non_junit_root_raises(tmp_path):
    p = _write(tmp_path, "r.xml", "<report><testcase name='x'/></report>")
    with pytest.raises(JunitError, match="root element"):
        parse_junit_file(p)


def test_testcase_root_is_rejected(tmp_path):
    p = _write(tmp_path, "r.xml", '<testcase classname="c" name="t" time="0.1"/>')
    with pytest.raises(JunitError, match="root element"):
        parse_junit_file(p)


def test_entity_declarations_are_rejected(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        '<?xml version="1.0"?><!DOCTYPE x [<!ENTITY a "aaaa">]><testsuite><testcase classname="c" name="&a;"/></testsuite>',
    )
    with pytest.raises(JunitError, match="entity declarations"):
        parse_junit_file(p)


def test_missing_file_raises(tmp_path):
    with pytest.raises(JunitError, match="file not found"):
        parse_junit_file(tmp_path / "nope.xml")


def test_directory_raises(tmp_path):
    with pytest.raises(JunitError, match="is a directory"):
        parse_junit_file(tmp_path)


def test_display_path_is_used_for_errors_and_report_path(tmp_path):
    p = _write(tmp_path, "r.xml", '<testsuite><testcase classname="c" name="t" time="0.1"/></testsuite>')
    report = parse_junit_file(p, display_path="examples/r.xml")
    assert report.path == "examples/r.xml"
    with pytest.raises(JunitError, match="examples/missing.xml"):
        parse_junit_file(tmp_path / "missing.xml", display_path="examples/missing.xml")


def test_unknown_children_are_ignored(tmp_path):
    p = _write(
        tmp_path,
        "r.xml",
        """<testsuite>
  <testcase classname="c" name="t" time="0.1">
    <system-out>hello</system-out>
    <properties><property name="k" value="v"/></properties>
  </testcase>
</testsuite>""",
    )
    report = parse_junit_file(p)
    assert report.testcases[0].outcome == "passed"
