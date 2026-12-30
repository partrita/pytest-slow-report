//! Parse pytest JUnit XML (`pytest --junitxml=report.xml`) with no dependencies.

use std::fmt;
use std::fs;
use std::path::Path;

use crate::model::{ReportFile, TestCase};
use crate::pyfmt::{collapse_ws, parse_py_float, py_repr_str};
use crate::xml::{self, Element};

/// Raised when a JUnit XML report cannot be read or is not valid JUnit XML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JunitError(pub String);

impl fmt::Display for JunitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for JunitError {}

fn os_error_text(err: &std::io::Error) -> String {
    match err.raw_os_error() {
        Some(2) => "No such file or directory".to_string(),
        Some(13) => "Permission denied".to_string(),
        Some(21) => "Is a directory".to_string(),
        Some(20) => "Not a directory".to_string(),
        Some(36) => "File name too long".to_string(),
        _ => err.to_string(),
    }
}

fn py_splitlines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut iter = text.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        let end = if ch == '\r' {
            if let Some(&(next_idx, '\n')) = iter.peek() {
                iter.next();
                next_idx + 1
            } else {
                idx + 1
            }
        } else {
            idx + ch.len_utf8()
        };
        lines.push(&text[start..idx]);
        start = end;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn parse_time(
    raw: Option<&str>,
    shown: &str,
    classname: &str,
    name: &str,
) -> Result<f64, JunitError> {
    let Some(raw) = raw else {
        return Ok(0.0);
    };
    if raw.trim().is_empty() {
        return Ok(0.0);
    }
    let Some(value) = parse_py_float(raw) else {
        return Err(JunitError(format!(
            "{}: testcase '{}::{}': invalid time value {}",
            shown,
            classname,
            name,
            py_repr_str(raw)
        )));
    };
    if value.is_nan() || value.is_infinite() || value < 0.0 {
        return Err(JunitError(format!(
            "{}: testcase '{}::{}': time must be a finite non-negative number, got {}",
            shown,
            classname,
            name,
            py_repr_str(raw)
        )));
    }
    Ok(value * 1000.0)
}

fn element_message(elem: &Element) -> String {
    let attr = collapse_ws(elem.attr("message").unwrap_or(""));
    if !attr.is_empty() {
        return attr;
    }
    let text = elem.text.trim();
    if text.is_empty() {
        return String::new();
    }
    let first_line = py_splitlines(text).into_iter().next().unwrap_or("");
    collapse_ws(first_line)
}

fn outcome_of(testcase: &Element) -> (&'static str, String) {
    // Python builds {local: child} so the last child with a given local name wins.
    let mut error_child: Option<&Element> = None;
    let mut failure_child: Option<&Element> = None;
    let mut skipped_child: Option<&Element> = None;
    for child in &testcase.children {
        match child.local() {
            "error" => error_child = Some(child),
            "failure" => failure_child = Some(child),
            "skipped" => skipped_child = Some(child),
            _ => {}
        }
    }
    if let Some(child) = error_child {
        return ("error", element_message(child));
    }
    if let Some(child) = failure_child {
        return ("failed", element_message(child));
    }
    if let Some(child) = skipped_child {
        return ("skipped", element_message(child));
    }
    ("passed", String::new())
}

/// Read `path` and return a [`ReportFile`].
///
/// Accepts both `<testsuites>` and `<testsuite>` roots (with or without an XML
/// namespace) and nested `<testsuite>` elements. Returns an error for
/// missing/unreadable files, empty files, malformed XML, a non-JUnit root
/// element or invalid `time` attributes.
pub fn parse_junit_file(path: &str, display_path: Option<&str>) -> Result<ReportFile, JunitError> {
    let shown = display_path.unwrap_or(path);
    let p = Path::new(path);
    if p.is_dir() {
        return Err(JunitError(format!("is a directory: {}", shown)));
    }
    let data = match fs::read(p) {
        Ok(bytes) => bytes,
        Err(err) => {
            if err.kind() == std::io::ErrorKind::NotFound {
                return Err(JunitError(format!("file not found: {}", shown)));
            }
            return Err(JunitError(format!(
                "cannot read {}: {}",
                shown,
                os_error_text(&err)
            )));
        }
    };
    let trimmed: &[u8] = data.trim_ascii();
    if trimmed.is_empty() {
        return Err(JunitError(format!(
            "empty file (not valid JUnit XML): {}",
            shown
        )));
    }
    if data.windows(8).any(|window| window == b"<!ENTITY") {
        return Err(JunitError(format!(
            "{}: XML entity declarations are not allowed",
            shown
        )));
    }
    let text = match std::str::from_utf8(&data) {
        Ok(text) => text,
        Err(_) => {
            return Err(JunitError(format!(
                "invalid XML in {}: not well-formed (invalid token): line 1, column 0",
                shown
            )))
        }
    };
    let root = xml::parse_document(text)
        .map_err(|err| JunitError(format!("invalid XML in {}: {}", shown, err)))?;

    let root_tag = root.local();
    if root_tag != "testsuites" && root_tag != "testsuite" {
        return Err(JunitError(format!(
            "{}: root element <{}> is not <testsuite> or <testsuites>",
            shown, root_tag
        )));
    }

    let mut all = Vec::new();
    root.iter_preorder(&mut all);
    let mut cases: Vec<TestCase> = Vec::new();
    for elem in all {
        if elem.local() != "testcase" {
            continue;
        }
        let classname = elem.attr("classname").unwrap_or("").trim().to_string();
        let raw_name = elem.attr("name").unwrap_or("").trim();
        let name = if raw_name.is_empty() {
            "(unnamed)".to_string()
        } else {
            raw_name.to_string()
        };
        let time_ms = parse_time(elem.attr("time"), shown, &classname, &name)?;
        let (outcome, message) = outcome_of(elem);
        cases.push(TestCase {
            classname,
            name,
            time_ms,
            outcome,
            message,
        });
    }
    Ok(ReportFile {
        path: shown.to_string(),
        testcases: cases,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_tmp(name: &str, content: &str) -> String {
        let dir = std::env::temp_dir().join(format!("psr_junit_unit_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        fs::write(&p, content).unwrap();
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn parses_testsuites_root() {
        let p = write_tmp(
            "r1.xml",
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<testsuites name=\"pytest tests\">\n  <testsuite name=\"pytest\" tests=\"2\" time=\"0.5\">\n    <testcase classname=\"tests.test_a\" name=\"test_one\" time=\"0.250\" />\n    <testcase classname=\"tests.test_b.TestB\" name=\"test_two\" time=\"1.5\" />\n  </testsuite>\n</testsuites>\n",
        );
        let report = parse_junit_file(&p, None).unwrap();
        assert_eq!(report.path, p);
        assert_eq!(report.testcases.len(), 2);
        let first = &report.testcases[0];
        assert_eq!(first.classname, "tests.test_a");
        assert_eq!(first.name, "test_one");
        assert_eq!(first.time_ms, 250.0);
        assert_eq!(first.outcome, "passed");
        assert_eq!(first.message, "");
        assert_eq!(first.id(), "tests.test_a::test_one");
        assert_eq!(report.testcases[1].time_ms, 1500.0);
    }

    #[test]
    fn nested_suites_and_namespaces() {
        let p = write_tmp(
            "r2.xml",
            "<testsuites>\n  <testsuite name=\"outer\"><testsuite name=\"inner\"><testcase classname=\"a\" name=\"test_in\" time=\"0.1\"/></testsuite><testcase classname=\"a\" name=\"test_out\" time=\"0.2\"/></testsuite>\n</testsuites>",
        );
        let report = parse_junit_file(&p, None).unwrap();
        let mut names: Vec<&str> = report.testcases.iter().map(|t| t.name.as_str()).collect();
        names.sort();
        assert_eq!(names, vec!["test_in", "test_out"]);

        let p = write_tmp(
            "r3.xml",
            "<testsuites xmlns=\"http://example.com/junit\"><testsuite name=\"s\"><testcase classname=\"pkg.test_x\" name=\"test_ns\" time=\"0.5\"><failure message=\"boom\"/></testcase></testsuite></testsuites>",
        );
        let report = parse_junit_file(&p, None).unwrap();
        assert_eq!(report.testcases.len(), 1);
        assert_eq!(report.testcases[0].outcome, "failed");
        assert_eq!(report.testcases[0].message, "boom");
    }

    #[test]
    fn outcome_mapping_and_precedence() {
        let p = write_tmp(
            "r4.xml",
            "<testsuite>\n  <testcase classname=\"c\" name=\"ok\" time=\"0.1\"/>\n  <testcase classname=\"c\" name=\"fail\" time=\"0.1\"><failure message=\"assert x\"/></testcase>\n  <testcase classname=\"c\" name=\"err\" time=\"0.1\"><error message=\"setup failed\"/></testcase>\n  <testcase classname=\"c\" name=\"skip\" time=\"0.1\"><skipped message=\"not installed\"/></testcase>\n  <testcase classname=\"c\" name=\"xfail_warn\" time=\"0.1\"><failure message=\"f\"/><skipped message=\"s\"/></testcase>\n  <testcase classname=\"c\" name=\"err_and_fail\" time=\"0.1\"><failure message=\"f\"/><error message=\"e\"/></testcase>\n</testsuite>",
        );
        let report = parse_junit_file(&p, None).unwrap();
        let by_name: Vec<(&str, &str, &str)> = report
            .testcases
            .iter()
            .map(|t| (t.name.as_str(), t.outcome, t.message.as_str()))
            .collect();
        assert_eq!(
            by_name,
            vec![
                ("ok", "passed", ""),
                ("fail", "failed", "assert x"),
                ("err", "error", "setup failed"),
                ("skip", "skipped", "not installed"),
                ("xfail_warn", "failed", "f"),
                ("err_and_fail", "error", "e"),
            ]
        );
    }

    #[test]
    fn failure_message_falls_back_to_first_text_line() {
        let p = write_tmp(
            "r5.xml",
            "<testsuite><testcase classname=\"c\" name=\"t\" time=\"0.1\"><failure>tests/test_x.py:10: AssertionError\nsecond line ignored</failure></testcase>\n<testcase classname=\"c\" name=\"t2\"><failure/></testcase>\n<testcase classname=\"c\" name=\"t3\"><failure message=\"  line one\n   line two  \"/></testcase></testsuite>",
        );
        let report = parse_junit_file(&p, None).unwrap();
        assert_eq!(
            report.testcases[0].message,
            "tests/test_x.py:10: AssertionError"
        );
        assert_eq!(report.testcases[1].outcome, "failed");
        assert_eq!(report.testcases[1].message, "");
        assert_eq!(report.testcases[2].message, "line one line two");
    }

    #[test]
    fn time_attribute_rules() {
        let p = write_tmp(
            "r6.xml",
            "<testsuite><testcase classname=\"c\" name=\"a\"/><testcase classname=\"c\" name=\"b\" time=\"\"/><testcase classname=\"c\" name=\"c\" time=\"1.5e-3\"/><testcase classname=\"c\" name=\"d\" time=\" 2 \"/></testsuite>",
        );
        let report = parse_junit_file(&p, None).unwrap();
        assert_eq!(report.testcases[0].time_ms, 0.0);
        assert_eq!(report.testcases[1].time_ms, 0.0);
        assert_eq!(report.testcases[2].time_ms, 1.5);
        assert_eq!(report.testcases[3].time_ms, 2000.0);
        for bad in ["abc", "-1", "inf", "-inf", "nan"] {
            let p = write_tmp(
                "r7.xml",
                &format!(
                    "<testsuite><testcase classname=\"c\" name=\"t\" time=\"{}\"/></testsuite>",
                    bad
                ),
            );
            let err = parse_junit_file(&p, None).unwrap_err();
            let msg = err.0;
            assert!(msg.contains("testcase 'c::t'"), "{msg}");
            assert!(msg.contains(&py_repr_str(bad)), "{msg}");
            if bad == "abc" {
                assert!(msg.contains("invalid time value"), "{msg}");
            } else {
                assert!(msg.contains("finite non-negative"), "{msg}");
            }
        }
    }

    #[test]
    fn missing_name_and_classname_defaults() {
        let p = write_tmp(
            "r8.xml",
            "<testsuite><testcase time=\"0.1\"/><testcase classname=\" tests.test_a \" name=\" test_one \" time=\"0.1\"/></testsuite>",
        );
        let report = parse_junit_file(&p, None).unwrap();
        let tc = &report.testcases[0];
        assert_eq!(tc.classname, "");
        assert_eq!(tc.name, "(unnamed)");
        assert_eq!(tc.id(), "::(unnamed)");
        assert_eq!(report.testcases[1].id(), "tests.test_a::test_one");
    }

    #[test]
    fn empty_roots_are_valid() {
        for content in ["<testsuites/>", "<testsuite name=\"pytest\" tests=\"0\"/>"] {
            let p = write_tmp("r9.xml", content);
            let report = parse_junit_file(&p, None).unwrap();
            assert!(report.testcases.is_empty());
        }
    }

    #[test]
    fn error_conditions() {
        let p = write_tmp("e1.xml", "<testsuite><testcase></testsuite>");
        assert!(parse_junit_file(&p, None)
            .unwrap_err()
            .0
            .contains("invalid XML"));
        let p = write_tmp("e2.xml", "");
        assert!(parse_junit_file(&p, None)
            .unwrap_err()
            .0
            .contains("empty file"));
        let p = write_tmp("e3.xml", "   \n\t\n");
        assert!(parse_junit_file(&p, None)
            .unwrap_err()
            .0
            .contains("empty file"));
        let p = write_tmp("e4.xml", "<report><testcase name='x'/></report>");
        assert!(parse_junit_file(&p, None)
            .unwrap_err()
            .0
            .contains("root element"));
        let p = write_tmp(
            "e5.xml",
            "<testcase classname=\"c\" name=\"t\" time=\"0.1\"/>",
        );
        assert!(parse_junit_file(&p, None)
            .unwrap_err()
            .0
            .contains("root element"));
        let p = write_tmp(
            "e6.xml",
            "<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY a \"aaaa\">]><testsuite><testcase classname=\"c\" name=\"&a;\"/></testsuite>",
        );
        assert!(parse_junit_file(&p, None)
            .unwrap_err()
            .0
            .contains("entity declarations"));
        let missing = std::env::temp_dir().join("psr_does_not_exist_12345.xml");
        let err =
            parse_junit_file(missing.to_str().unwrap(), Some("examples/missing.xml")).unwrap_err();
        assert_eq!(err.0, "file not found: examples/missing.xml");
        let dir = std::env::temp_dir();
        let err = parse_junit_file(dir.to_str().unwrap(), Some("examples")).unwrap_err();
        assert_eq!(err.0, "is a directory: examples");
    }

    #[test]
    fn display_path_is_used() {
        let p = write_tmp(
            "r10.xml",
            "<testsuite><testcase classname=\"c\" name=\"t\" time=\"0.1\"/></testsuite>",
        );
        let report = parse_junit_file(&p, Some("examples/r.xml")).unwrap();
        assert_eq!(report.path, "examples/r.xml");
        let missing = std::env::temp_dir().join("psr_missing_display.xml");
        let err =
            parse_junit_file(missing.to_str().unwrap(), Some("examples/missing.xml")).unwrap_err();
        assert!(err.0.contains("examples/missing.xml"));
    }

    #[test]
    fn unknown_children_are_ignored() {
        let p = write_tmp(
            "r11.xml",
            "<testsuite><testcase classname=\"c\" name=\"t\" time=\"0.1\"><system-out>hello</system-out><properties><property name=\"k\" value=\"v\"/></properties></testcase></testsuite>",
        );
        let report = parse_junit_file(&p, None).unwrap();
        assert_eq!(report.testcases[0].outcome, "passed");
    }
}
