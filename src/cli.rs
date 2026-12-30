//! Command-line interface for pytest-slow-report (argparse-compatible behaviour:
//! same options, help texts, error messages and exit codes as v0.1.0).
//! Deliberate difference: long options must be spelled out in full (argparse's
//! unambiguous-prefix abbreviation is not supported).

use std::fs;
use std::io::Write;

use crate::analyze::analyze_reports;
use crate::helptext::{
    ANALYZE_HELP, ANALYZE_USAGE, TOP_HELP, TOP_USAGE, VERSION_HELP, VERSION_USAGE,
};
use crate::junit::parse_junit_file;
use crate::pyfmt::parse_py_float;
use crate::render::render;
use crate::{TOOL_NAME, VERSION};

const FORMATS: &[&str] = &["text", "json", "markdown"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubKind {
    Analyze,
    Version,
}

impl SubKind {
    fn usage(self) -> &'static str {
        match self {
            SubKind::Analyze => ANALYZE_USAGE,
            SubKind::Version => VERSION_USAGE,
        }
    }

    fn prog(self) -> &'static str {
        match self {
            SubKind::Analyze => "pytest-slow-report analyze",
            SubKind::Version => "pytest-slow-report version",
        }
    }
}

#[derive(Debug, Clone)]
struct AnalyzeArgs {
    reports: Vec<String>,
    top: i64,
    baseline: Option<String>,
    regress_pct: f64,
    regress_ms: f64,
    fmt: Option<String>,
    fail_on_regression: bool,
    output: Option<String>,
}

enum SubFlow {
    Help(&'static str),
    Error { usage: &'static str, msg: String },
    Unrecognized(String),
}

fn is_negative_number(tok: &str) -> bool {
    let bytes = tok.as_bytes();
    if bytes.first() != Some(&b'-') || bytes.len() < 2 {
        return false;
    }
    let body = &tok[1..];
    if body.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    match body.split_once('.') {
        Some((int_part, frac)) => {
            int_part.chars().all(|c| c.is_ascii_digit())
                && !frac.is_empty()
                && frac.chars().all(|c| c.is_ascii_digit())
        }
        None => false,
    }
}

fn looks_like_option(tok: &str) -> bool {
    // argparse treats a token containing a space as a positional, never an option.
    tok.starts_with('-') && tok != "-" && !is_negative_number(tok) && !tok.contains(' ')
}

fn parse_py_int(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (sign, body) = if let Some(rest) = trimmed.strip_prefix('+') {
        (1i64, rest)
    } else if let Some(rest) = trimmed.strip_prefix('-') {
        (-1i64, rest)
    } else {
        (1i64, trimmed)
    };
    if body.is_empty() {
        return None;
    }
    let chars: Vec<char> = body.chars().collect();
    let mut digits = String::new();
    let mut last_was_digit = false;
    for (i, &c) in chars.iter().enumerate() {
        if c.is_ascii_digit() {
            digits.push(c);
            last_was_digit = true;
        } else if c == '_' {
            if !last_was_digit || i + 1 >= chars.len() || !chars[i + 1].is_ascii_digit() {
                return None;
            }
            last_was_digit = false;
        } else {
            return None;
        }
    }
    let value: i128 = digits.parse().ok()?;
    let signed = value * sign as i128;
    if signed < i64::MIN as i128 || signed > i64::MAX as i128 {
        return None;
    }
    Some(signed as i64)
}

fn validate_choice(name: &str, value: &str, choices: &[&str]) -> Result<(), String> {
    if choices.contains(&value) {
        Ok(())
    } else {
        Err(format!(
            "argument {}: invalid choice: '{}' (choose from {})",
            name,
            value,
            choices.join(", ")
        ))
    }
}

fn take_value(
    args: &[String],
    i: &mut usize,
    name: &str,
    inline: Option<String>,
    kind: SubKind,
) -> Result<String, SubFlow> {
    match inline {
        Some(v) => {
            *i += 1;
            Ok(v)
        }
        None => {
            if *i + 1 >= args.len() || looks_like_option(&args[*i + 1]) {
                return Err(SubFlow::Error {
                    usage: kind.usage(),
                    msg: format!("argument {}: expected one argument", name),
                });
            }
            let v = args[*i + 1].clone();
            *i += 2;
            Ok(v)
        }
    }
}

fn analyze_error(msg: String) -> SubFlow {
    SubFlow::Error {
        usage: ANALYZE_USAGE,
        msg,
    }
}

fn parse_analyze(args: &[String]) -> Result<AnalyzeArgs, SubFlow> {
    let mut reports: Vec<(usize, String)> = Vec::new();
    let mut extras: Vec<(usize, String)> = Vec::new();
    let mut top: i64 = 10;
    let mut baseline: Option<String> = None;
    let mut regress_pct: f64 = 20.0;
    let mut regress_ms: f64 = 100.0;
    let mut fmt: Option<String> = None;
    let mut fail_on_regression = false;
    let mut output: Option<String> = None;

    let mut i = 0usize;
    let mut only_positional = false;
    while i < args.len() {
        let tok = args[i].as_str();
        if !only_positional && tok == "--" {
            only_positional = true;
            i += 1;
            continue;
        }
        if !only_positional && (tok == "-h" || tok == "--help") {
            return Err(SubFlow::Help(ANALYZE_HELP));
        }
        let option_like = !only_positional && looks_like_option(tok);
        if option_like && tok.starts_with("--") && tok.len() > 2 {
            let (name, inline) = match tok.find('=') {
                Some(pos) => (&tok[..pos], Some(tok[pos + 1..].to_string())),
                None => (tok, None),
            };
            match name {
                "--top" => {
                    let value = take_value(args, &mut i, name, inline, SubKind::Analyze)?;
                    match parse_py_int(&value) {
                        Some(v) => top = v,
                        None => {
                            return Err(analyze_error(format!(
                                "argument --top: invalid int value: '{}'",
                                value
                            )))
                        }
                    }
                }
                "--baseline" => {
                    let value = take_value(args, &mut i, name, inline, SubKind::Analyze)?;
                    baseline = Some(value);
                }
                "--regress-pct" => {
                    let value = take_value(args, &mut i, name, inline, SubKind::Analyze)?;
                    match parse_py_float(&value) {
                        Some(v) => regress_pct = v,
                        None => {
                            return Err(analyze_error(format!(
                                "argument --regress-pct: invalid float value: '{}'",
                                value
                            )))
                        }
                    }
                }
                "--regress-ms" => {
                    let value = take_value(args, &mut i, name, inline, SubKind::Analyze)?;
                    match parse_py_float(&value) {
                        Some(v) => regress_ms = v,
                        None => {
                            return Err(analyze_error(format!(
                                "argument --regress-ms: invalid float value: '{}'",
                                value
                            )))
                        }
                    }
                }
                "--format" => {
                    let value = take_value(args, &mut i, name, inline, SubKind::Analyze)?;
                    if let Err(msg) = validate_choice(name, &value, FORMATS) {
                        return Err(analyze_error(msg));
                    }
                    fmt = Some(value);
                }
                "--output" => {
                    let value = take_value(args, &mut i, name, inline, SubKind::Analyze)?;
                    output = Some(value);
                }
                "--fail-on-regression" => {
                    if let Some(value) = inline {
                        return Err(analyze_error(format!(
                            "argument --fail-on-regression: ignored explicit argument '{}'",
                            value
                        )));
                    }
                    fail_on_regression = true;
                    i += 1;
                }
                _ => {
                    extras.push((i, tok.to_string()));
                    i += 1;
                }
            }
            continue;
        }
        if option_like {
            extras.push((i, tok.to_string()));
            i += 1;
            continue;
        }
        reports.push((i, tok.to_string()));
        i += 1;
    }

    if reports.is_empty() {
        return Err(analyze_error(
            "the following arguments are required: junit.xml".to_string(),
        ));
    }
    if !extras.is_empty() {
        extras.sort_by_key(|(idx, _)| *idx);
        let joined = extras
            .iter()
            .map(|(_, tok)| tok.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return Err(SubFlow::Unrecognized(joined));
    }
    reports.sort_by_key(|(idx, _)| *idx);
    Ok(AnalyzeArgs {
        reports: reports.into_iter().map(|(_, r)| r).collect(),
        top,
        baseline,
        regress_pct,
        regress_ms,
        fmt,
        fail_on_regression,
        output,
    })
}

fn parse_version_sub(args: &[String]) -> Result<(), SubFlow> {
    let mut extras: Vec<(usize, String)> = Vec::new();
    let mut only_positional = false;
    for (i, tok) in args.iter().enumerate() {
        let tok = tok.as_str();
        if !only_positional && tok == "--" {
            only_positional = true;
            continue;
        }
        if !only_positional && (tok == "-h" || tok == "--help") {
            return Err(SubFlow::Help(VERSION_HELP));
        }
        extras.push((i, tok.to_string()));
    }
    if !extras.is_empty() {
        let joined = extras
            .iter()
            .map(|(_, tok)| tok.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return Err(SubFlow::Unrecognized(joined));
    }
    Ok(())
}

fn infer_format(output: Option<&str>) -> String {
    let Some(output) = output else {
        return "text".to_string();
    };
    if output.is_empty() {
        return "text".to_string();
    }
    let lowered = output.to_lowercase();
    if lowered.ends_with(".json") {
        return "json".to_string();
    }
    if lowered.ends_with(".md") || lowered.ends_with(".markdown") {
        return "markdown".to_string();
    }
    "text".to_string()
}

fn validate(args: &AnalyzeArgs) -> Option<String> {
    if args.top < 0 {
        return Some("--top must be >= 0".to_string());
    }
    for (name, value) in [
        ("--regress-ms", args.regress_ms),
        ("--regress-pct", args.regress_pct),
    ] {
        if !value.is_finite() || value < 0.0 {
            return Some(format!("{} must be a finite number >= 0", name));
        }
    }
    None
}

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

fn cli_error(message: &str) -> i32 {
    eprintln!("{}: error: {}", TOOL_NAME, message);
    2
}

fn run_analyze(args: &AnalyzeArgs) -> i32 {
    if let Some(problem) = validate(args) {
        return cli_error(&problem);
    }
    let mut reports = Vec::new();
    for path in &args.reports {
        match parse_junit_file(path, Some(path)) {
            Ok(report) => reports.push(report),
            Err(err) => return cli_error(&err.0),
        }
    }
    let baseline = match &args.baseline {
        Some(path) => match parse_junit_file(path, Some(path)) {
            Ok(report) => Some(report),
            Err(err) => return cli_error(&err.0),
        },
        None => None,
    };

    let analysis = analyze_reports(
        &reports,
        baseline.as_ref(),
        args.top,
        args.regress_ms,
        args.regress_pct,
    );
    let exit_code = if args.fail_on_regression
        && analysis
            .baseline
            .as_ref()
            .map(|b| !b.regressions.is_empty())
            .unwrap_or(false)
    {
        1
    } else {
        0
    };
    let fmt = match &args.fmt {
        Some(f) => f.clone(),
        None => infer_format(args.output.as_deref()),
    };
    let rendered = render(&analysis, &fmt, exit_code);

    match &args.output {
        Some(output) => {
            let write_result = fs::File::create(output).and_then(|mut file| {
                file.write_all(rendered.as_bytes())?;
                file.flush()
            });
            if let Err(err) = write_result {
                return cli_error(&format!("cannot write {}: {}", output, os_error_text(&err)));
            }
        }
        None => {
            let mut stdout = std::io::stdout();
            let _ = stdout.write_all(rendered.as_bytes());
            let _ = stdout.flush();
        }
    }
    exit_code
}

fn run_sub(kind: SubKind, args: &[String]) -> i32 {
    match kind {
        SubKind::Version => match parse_version_sub(args) {
            Err(SubFlow::Help(text)) => {
                print!("{}", text);
                let _ = std::io::stdout().flush();
                0
            }
            Err(SubFlow::Error { usage, msg }) => {
                eprintln!("{}{}: error: {}", usage, kind.prog(), msg);
                2
            }
            Err(SubFlow::Unrecognized(joined)) => {
                eprintln!(
                    "{}{}: error: unrecognized arguments: {}",
                    TOP_USAGE, TOOL_NAME, joined
                );
                2
            }
            Ok(()) => {
                println!("{} {}", TOOL_NAME, VERSION);
                0
            }
        },
        SubKind::Analyze => match parse_analyze(args) {
            Err(SubFlow::Help(text)) => {
                print!("{}", text);
                let _ = std::io::stdout().flush();
                0
            }
            Err(SubFlow::Error { usage, msg }) => {
                eprintln!("{}{}: error: {}", usage, kind.prog(), msg);
                2
            }
            Err(SubFlow::Unrecognized(joined)) => {
                eprintln!(
                    "{}{}: error: unrecognized arguments: {}",
                    TOP_USAGE, TOOL_NAME, joined
                );
                2
            }
            Ok(parsed) => run_analyze(&parsed),
        },
    }
}

fn top_error(message: &str) -> i32 {
    eprintln!("{}{}: error: {}", TOP_USAGE, TOOL_NAME, message);
    2
}

/// Run the CLI with `args` (without argv[0]) and return the process exit code.
pub fn run(args: &[String]) -> i32 {
    if args.is_empty() {
        return top_error("the following arguments are required: command");
    }
    let first = args[0].as_str();
    if first == "-h" || first == "--help" {
        print!("{}", TOP_HELP);
        let _ = std::io::stdout().flush();
        return 0;
    }
    if first == "--version" {
        println!("{} {}", TOOL_NAME, VERSION);
        return 0;
    }
    let kind = match first {
        "analyze" => SubKind::Analyze,
        "version" => SubKind::Version,
        other => {
            if other.starts_with('-') && other != "-" && !other.contains(' ') {
                return top_error(&format!("unrecognized arguments: {}", args.join(" ")));
            }
            return top_error(&format!(
                "argument command: invalid choice: '{}' (choose from analyze, version)",
                other
            ));
        }
    };
    run_sub(kind, &args[1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_number_matcher_matches_argparse() {
        assert!(is_negative_number("-1"));
        assert!(is_negative_number("-0.5"));
        assert!(!is_negative_number("-x"));
        assert!(!is_negative_number("-1e5"));
        assert!(!is_negative_number("-"));
        assert!(is_negative_number("-.5"));
    }

    #[test]
    fn int_parsing_accepts_underscores_and_signs() {
        assert_eq!(parse_py_int("10"), Some(10));
        assert_eq!(parse_py_int(" -1 "), Some(-1));
        assert_eq!(parse_py_int("+5"), Some(5));
        assert_eq!(parse_py_int("1_000"), Some(1000));
        assert_eq!(parse_py_int("abc"), None);
        assert_eq!(parse_py_int("1.5"), None);
        assert_eq!(parse_py_int("1__0"), None);
        assert_eq!(parse_py_int(""), None);
    }

    #[test]
    fn format_inference_from_output_extension() {
        assert_eq!(infer_format(None), "text");
        assert_eq!(infer_format(Some("report.json")), "json");
        assert_eq!(infer_format(Some("REPORT.JSON")), "json");
        assert_eq!(infer_format(Some("report.md")), "markdown");
        assert_eq!(infer_format(Some("report.markdown")), "markdown");
        assert_eq!(infer_format(Some("report.MD")), "markdown");
        assert_eq!(infer_format(Some("report.txt")), "text");
        assert_eq!(infer_format(Some("")), "text");
    }

    #[test]
    fn validation_rules() {
        let base = AnalyzeArgs {
            reports: vec!["a.xml".into()],
            top: 10,
            baseline: None,
            regress_pct: 20.0,
            regress_ms: 100.0,
            fmt: None,
            fail_on_regression: false,
            output: None,
        };
        assert!(validate(&base).is_none());
        let mut bad = base.clone();
        bad.top = -1;
        assert_eq!(validate(&bad).as_deref(), Some("--top must be >= 0"));
        let mut bad = base.clone();
        bad.regress_ms = -5.0;
        assert_eq!(
            validate(&bad).as_deref(),
            Some("--regress-ms must be a finite number >= 0")
        );
        let mut bad = base.clone();
        bad.regress_pct = f64::NAN;
        assert_eq!(
            validate(&bad).as_deref(),
            Some("--regress-pct must be a finite number >= 0")
        );
        let mut bad = base;
        bad.regress_ms = f64::INFINITY;
        assert_eq!(
            validate(&bad).as_deref(),
            Some("--regress-ms must be a finite number >= 0")
        );
    }
}
