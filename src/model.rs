//! Core data types shared by the parser, the analyzer and the renderers.

pub const OUTCOMES: [&str; 4] = ["passed", "failed", "error", "skipped"];
pub const UNKNOWN_FILE: &str = "(unknown)";
pub const MODULE_CLASS: &str = "(module)";

/// Canonical test identifier used to match tests across reports: `classname::name`.
pub fn make_id(classname: &str, name: &str) -> String {
    format!("{}::{}", classname, name)
}

/// Best-effort `(file, class)` split of a pytest JUnit `classname` attribute.
///
/// pytest writes dotted module paths (`tests.test_api`) and appends class names
/// (`tests.test_api.TestAuth`). The first dot-separated segment that starts with
/// an uppercase letter marks the start of the class part; the dotted module path
/// before it becomes `a/b/c.py`. A classname that already looks like a path
/// (contains `/` or ends with `.py`) is used as the file as-is.
pub fn split_classname(classname: &str) -> (String, String) {
    let raw = classname.trim();
    if raw.is_empty() {
        return (UNKNOWN_FILE.to_string(), MODULE_CLASS.to_string());
    }
    if raw.contains('/') || raw.ends_with(".py") {
        return (raw.to_string(), MODULE_CLASS.to_string());
    }
    let parts: Vec<&str> = raw.split('.').collect();
    for (idx, part) in parts.iter().enumerate() {
        if part
            .chars()
            .next()
            .map(|c| c.is_uppercase())
            .unwrap_or(false)
        {
            let module = parts[..idx].join(".");
            let cls = parts[idx..].join(".");
            let file_key = if module.is_empty() {
                UNKNOWN_FILE.to_string()
            } else {
                format!("{}.py", module.replace('.', "/"))
            };
            return (file_key, cls);
        }
    }
    (
        format!("{}.py", raw.replace('.', "/")),
        MODULE_CLASS.to_string(),
    )
}

/// One `<testcase>` occurrence read from a JUnit XML report.
#[derive(Debug, Clone, PartialEq)]
pub struct TestCase {
    pub classname: String,
    pub name: String,
    pub time_ms: f64,
    pub outcome: &'static str,
    pub message: String,
}

impl TestCase {
    pub fn id(&self) -> String {
        make_id(&self.classname, &self.name)
    }
}

/// One parsed JUnit XML file.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportFile {
    pub path: String,
    pub testcases: Vec<TestCase>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_classname_matches_python() {
        let cases: &[(&str, (&str, &str))] = &[
            ("tests.test_api", ("tests/test_api.py", "(module)")),
            ("tests.test_api.TestAuth", ("tests/test_api.py", "TestAuth")),
            (
                "tests.test_api.TestAuth.TestInner",
                ("tests/test_api.py", "TestAuth.TestInner"),
            ),
            (
                "tests.unit.test_math",
                ("tests/unit/test_math.py", "(module)"),
            ),
            (
                "tests.unit.test_math.TestCalc",
                ("tests/unit/test_math.py", "TestCalc"),
            ),
            ("test_top_level", ("test_top_level.py", "(module)")),
            ("TestAuth", ("(unknown)", "TestAuth")),
            ("", ("(unknown)", "(module)")),
            ("   ", ("(unknown)", "(module)")),
            ("tests/test_api.py", ("tests/test_api.py", "(module)")),
            (
                "tests/test_api.py::TestAuth",
                ("tests/test_api.py::TestAuth", "(module)"),
            ),
            ("  tests.test_api  ", ("tests/test_api.py", "(module)")),
        ];
        for (classname, expected) in cases {
            let (file, cls) = split_classname(classname);
            assert_eq!((file.as_str(), cls.as_str()), *expected, "{classname:?}");
        }
    }

    #[test]
    fn make_id_joins_with_double_colon() {
        assert_eq!(
            make_id("tests.test_api", "test_health"),
            "tests.test_api::test_health"
        );
    }

    #[test]
    fn testcase_id_property() {
        let tc = TestCase {
            classname: "c".into(),
            name: "n".into(),
            time_ms: 1.0,
            outcome: "passed",
            message: String::new(),
        };
        assert_eq!(tc.id(), "c::n");
    }
}
