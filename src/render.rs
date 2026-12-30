//! Render an [`Analysis`] as text, Markdown (PR comment) or JSON.

use crate::analyze::{Analysis, BaselineComparison, Regression};
use crate::json::{dump_pretty, JsonValue};
use crate::pyfmt::{
    center, collapse_ws, fmt_g, fmt_ms, fmt_pct, fmt_signed_ms, fmt_signed_pct,
    html_escape_no_quote, ljust, rjust, round1, round3,
};
use crate::VERSION;

pub const MESSAGE_MAX: usize = 60;
pub const NAME_LIST_MAX: usize = 10;

fn ms(value: f64) -> String {
    fmt_ms(value)
}

fn pct(value: Option<f64>) -> String {
    fmt_pct(value)
}

fn signed_ms(value: f64) -> String {
    fmt_signed_ms(value)
}

fn signed_pct(value: Option<f64>) -> String {
    fmt_signed_pct(value)
}

/// Collapse whitespace and bound to `limit` characters (default 60).
pub fn truncate(text: &str, limit: usize) -> String {
    let collapsed = collapse_ws(text);
    if collapsed.is_empty() {
        return "-".to_string();
    }
    let chars: Vec<char> = collapsed.chars().collect();
    if chars.len() <= limit {
        return collapsed;
    }
    let mut out: String = chars[..limit - 3].iter().collect();
    out.push_str("...");
    out
}

fn truncate_default(text: &str) -> String {
    truncate(text, MESSAGE_MAX)
}

fn name_list(ids: &[String]) -> String {
    if ids.is_empty() {
        return "-".to_string();
    }
    if ids.len() <= NAME_LIST_MAX {
        return ids.join(", ");
    }
    let shown = ids[..NAME_LIST_MAX].join(", ");
    format!("{} (+{} more)", shown, ids.len() - NAME_LIST_MAX)
}

fn format_cell(cell: &str, align: &str, width: usize) -> String {
    match align {
        "r" => rjust(cell, width),
        "c" => center(cell, width),
        _ => ljust(cell, width),
    }
}

fn table(headers: &[&str], rows: &[Vec<String>], aligns: &[char], indent: &str) -> Vec<String> {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            let len = cell.chars().count();
            if len > widths[i] {
                widths[i] = len;
            }
        }
    }
    let align_str = |i: usize| -> &'static str {
        match aligns.get(i).copied().unwrap_or('l') {
            'r' => "r",
            'c' => "c",
            _ => "l",
        }
    };
    let header_cells: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| format_cell(h, align_str(i), widths[i]))
        .collect();
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("{}{}", indent, header_cells.join("  ").trim_end()));
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(i, c)| format_cell(c, align_str(i), widths[i]))
            .collect();
        lines.push(format!("{}{}", indent, cells.join("  ").trim_end()));
    }
    lines
}

/// Inline code span that survives GFM tables (escaped pipe, backtick-safe).
fn md_code(text: &str) -> String {
    let safe = text.replace('|', "\\|");
    if safe.contains('`') {
        format!("`` {} ``", safe)
    } else {
        format!("`{}`", safe)
    }
}

fn md_text(text: &str) -> String {
    html_escape_no_quote(text).replace('|', "\\|")
}

fn md_table(headers: &[&str], rows: &[Vec<String>], aligns: &[char]) -> Vec<String> {
    let sep = |align: char| -> &'static str {
        match align {
            'r' => "---:",
            'c' => ":---:",
            _ => "---",
        }
    };
    let mut lines: Vec<String> = vec![
        format!("| {} |", headers.join(" | ")),
        format!(
            "| {} |",
            aligns
                .iter()
                .map(|a| sep(*a))
                .collect::<Vec<_>>()
                .join(" | ")
        ),
    ];
    for row in rows {
        lines.push(format!("| {} |", row.join(" | ")));
    }
    lines
}

// --------------------------------------------------------------------------- text

fn text_baseline(cmp: &BaselineComparison) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    lines.push(String::new());
    lines.push(format!("Baseline comparison ({})", cmp.path));
    lines.push(format!(
        "  Thresholds    : +{} ms and +{}%",
        ms(cmp.regress_ms),
        fmt_g(cmp.regress_pct)
    ));
    lines.push(format!("  Baseline tests: {}", cmp.baseline_tests));
    lines.push(format!(
        "  Matched       : {}   New: {}   Removed: {}",
        cmp.matched,
        cmp.new_tests.len(),
        cmp.removed_tests.len()
    ));
    lines.push(format!(
        "  Regressions   : {}   Improvements: {}",
        cmp.regressions.len(),
        cmp.improvements.len()
    ));
    if !cmp.regressions.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "  Regressions ({}) — slower than baseline by both thresholds",
            cmp.regressions.len()
        ));
        let rows: Vec<Vec<String>> = cmp
            .regressions
            .iter()
            .map(|r| {
                vec![
                    r.id.clone(),
                    ms(r.baseline_ms),
                    ms(r.current_ms),
                    signed_ms(r.delta_ms),
                    signed_pct(r.delta_pct),
                ]
            })
            .collect();
        lines.extend(table(
            &["TEST", "BASELINE", "CURRENT", "DELTA", "DELTA %"],
            &rows,
            &['l', 'r', 'r', 'r', 'r'],
            "    ",
        ));
    }
    if !cmp.improvements.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "  Improvements ({}) — at least {} ms faster than baseline",
            cmp.improvements.len(),
            ms(cmp.regress_ms)
        ));
        let rows: Vec<Vec<String>> = cmp
            .improvements
            .iter()
            .map(|r| {
                vec![
                    r.id.clone(),
                    ms(r.baseline_ms),
                    ms(r.current_ms),
                    signed_ms(r.delta_ms),
                    signed_pct(r.delta_pct),
                ]
            })
            .collect();
        lines.extend(table(
            &["TEST", "BASELINE", "CURRENT", "DELTA", "DELTA %"],
            &rows,
            &['l', 'r', 'r', 'r', 'r'],
            "    ",
        ));
    }
    if !cmp.new_tests.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "  New tests ({}): {}",
            cmp.new_tests.len(),
            name_list(&cmp.new_tests)
        ));
    }
    if !cmp.removed_tests.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "  Removed tests ({}): {}",
            cmp.removed_tests.len(),
            name_list(&cmp.removed_tests)
        ));
    }
    lines
}

pub fn render_text(analysis: &Analysis, exit_code: i32) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "pytest-slow-report {} — pytest slow report",
        VERSION
    ));
    lines.push(String::new());
    lines.push(format!(
        "Reports analyzed : {} ({})",
        analysis.reports.len(),
        analysis.reports.join(", ")
    ));
    let baseline_path = analysis
        .baseline
        .as_ref()
        .map(|b| b.path.as_str())
        .unwrap_or("(none)");
    lines.push(format!("Baseline         : {}", baseline_path));
    lines.push(format!(
        "Unique tests     : {} ({} testcases)",
        analysis.unique_tests, analysis.testcases
    ));
    lines.push(format!(
        "Total test time  : {} ms ({:.2} s)",
        ms(analysis.total_ms),
        analysis.total_ms / 1000.0
    ));
    if exit_code == 1 {
        let regs = analysis
            .baseline
            .as_ref()
            .map(|b| b.regressions.len())
            .unwrap_or(0);
        lines.push(format!(
            "Regression gate  : FAILED ({} regression(s) over thresholds)",
            regs
        ));
    }

    lines.push(String::new());
    lines.push("Outcomes".to_string());
    let mut width = 4usize;
    for v in analysis.outcomes.iter() {
        width = width.max(v.to_string().chars().count());
    }
    for key in ["passed", "failed", "error", "skipped"] {
        lines.push(format!(
            "  {:<8}{:>width$}",
            key,
            analysis.outcome_count(key),
            width = width
        ));
    }

    if analysis.tests.is_empty() {
        lines.push(String::new());
        lines.push("Slowest tests".to_string());
        lines.push("  (no testcases in the supplied report(s))".to_string());
        if let Some(cmp) = &analysis.baseline {
            lines.extend(text_baseline(cmp));
        }
        return format!("{}\n", lines.join("\n"));
    }

    let slowest = analysis.slowest_tests();
    let top_n = slowest.len();
    lines.push(String::new());
    lines.push(format!("Slowest tests (top {})", top_n));
    let rows: Vec<Vec<String>> = slowest
        .iter()
        .enumerate()
        .map(|(idx, t)| {
            vec![
                (idx + 1).to_string(),
                ms(t.time_ms),
                pct(Some(t.share_pct)),
                t.outcome.to_string(),
                t.id.clone(),
            ]
        })
        .collect();
    lines.extend(table(
        &["#", "TIME (MS)", "SHARE", "OUTCOME", "TEST"],
        &rows,
        &['r', 'r', 'r', 'l', 'l'],
        "  ",
    ));

    lines.push(String::new());
    lines.push("Slowest files".to_string());
    let rows: Vec<Vec<String>> = analysis
        .files
        .iter()
        .map(|f| {
            vec![
                f.file.clone(),
                f.tests.to_string(),
                ms(f.total_ms),
                pct(Some(f.share_pct)),
            ]
        })
        .collect();
    lines.extend(table(
        &["FILE", "TESTS", "TOTAL (MS)", "SHARE"],
        &rows,
        &['l', 'r', 'r', 'r'],
        "  ",
    ));

    lines.push(String::new());
    lines.push("Slowest classes".to_string());
    let rows: Vec<Vec<String>> = analysis
        .classes
        .iter()
        .map(|c| {
            vec![
                c.key.clone(),
                c.tests.to_string(),
                ms(c.total_ms),
                pct(Some(c.share_pct)),
            ]
        })
        .collect();
    lines.extend(table(
        &["CLASS", "TESTS", "TOTAL (MS)", "SHARE"],
        &rows,
        &['l', 'r', 'r', 'r'],
        "  ",
    ));

    if let Some(cmp) = &analysis.baseline {
        lines.extend(text_baseline(cmp));
    }

    if !analysis.failures.is_empty() {
        lines.push(String::new());
        lines.push(format!("Failures ({})", analysis.failures.len()));
        let rows: Vec<Vec<String>> = analysis
            .failures
            .iter()
            .map(|f| {
                vec![
                    f.file.clone(),
                    f.id.clone(),
                    f.outcome.to_string(),
                    truncate_default(&f.message),
                ]
            })
            .collect();
        lines.extend(table(
            &["REPORT", "TEST", "OUTCOME", "MESSAGE"],
            &rows,
            &['l', 'l', 'l', 'l'],
            "  ",
        ));
    }

    if !analysis.skipped.is_empty() {
        lines.push(String::new());
        lines.push(format!("Skipped ({})", analysis.skipped.len()));
        let rows: Vec<Vec<String>> = analysis
            .skipped
            .iter()
            .map(|f| vec![f.file.clone(), f.id.clone(), truncate_default(&f.message)])
            .collect();
        lines.extend(table(
            &["REPORT", "TEST", "REASON"],
            &rows,
            &['l', 'l', 'l'],
            "  ",
        ));
    }

    if !analysis.flaky_candidates.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "Flaky candidates ({}) — mixed pass and fail across runs",
            analysis.flaky_candidates.len()
        ));
        let rows: Vec<Vec<String>> = analysis
            .flaky_candidates
            .iter()
            .map(|c| {
                vec![
                    c.id.clone(),
                    c.passes.to_string(),
                    c.failures.to_string(),
                    c.errors.to_string(),
                    c.skips.to_string(),
                    c.failed_in.join(", "),
                ]
            })
            .collect();
        lines.extend(table(
            &["TEST", "PASS", "FAIL", "ERROR", "SKIP", "FAILED IN"],
            &rows,
            &['l', 'r', 'r', 'r', 'r', 'l'],
            "  ",
        ));
    }

    format!("{}\n", lines.join("\n"))
}

// ----------------------------------------------------------------------- markdown

fn md_regressions(rows: &[Regression]) -> Vec<String> {
    let table_rows: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            vec![
                md_code(&r.id),
                ms(r.baseline_ms),
                ms(r.current_ms),
                signed_ms(r.delta_ms),
                signed_pct(r.delta_pct),
            ]
        })
        .collect();
    md_table(
        &[
            "Test",
            "Baseline (ms)",
            "Current (ms)",
            "Delta (ms)",
            "Delta %",
        ],
        &table_rows,
        &['l', 'r', 'r', 'r', 'r'],
    )
}

pub fn render_markdown(analysis: &Analysis, exit_code: i32) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("## pytest-slow-report — pytest slow test report".to_string());
    lines.push(String::new());
    let total_s = analysis.total_ms / 1000.0;
    lines.push(format!(
        "**{} report(s)** · **{} unique tests** ({} testcases) · total **{} ms** ({:.2} s)",
        analysis.reports.len(),
        analysis.unique_tests,
        analysis.testcases,
        ms(analysis.total_ms),
        total_s
    ));
    lines.push(format!(
        "Outcomes: **{} passed** · **{} failed** · **{} error** · **{} skipped**",
        analysis.outcome_count("passed"),
        analysis.outcome_count("failed"),
        analysis.outcome_count("error"),
        analysis.outcome_count("skipped")
    ));
    if exit_code == 1 {
        let regs = analysis
            .baseline
            .as_ref()
            .map(|b| b.regressions.len())
            .unwrap_or(0);
        lines.push(String::new());
        lines.push(format!(
            "> **Regression gate: FAILED** — {} regression(s) over thresholds.",
            regs
        ));
    }
    lines.push(String::new());

    if analysis.tests.is_empty() {
        lines.push("_No testcases in the supplied report(s)._".to_string());
        lines.push(String::new());
    } else {
        let slowest = analysis.slowest_tests();
        lines.push(format!("### Slowest tests (top {})", slowest.len()));
        lines.push(String::new());
        let rows: Vec<Vec<String>> = slowest
            .iter()
            .enumerate()
            .map(|(idx, t)| {
                vec![
                    (idx + 1).to_string(),
                    ms(t.time_ms),
                    pct(Some(t.share_pct)),
                    t.outcome.to_string(),
                    md_code(&t.id),
                ]
            })
            .collect();
        lines.extend(md_table(
            &["#", "Time (ms)", "Share", "Outcome", "Test"],
            &rows,
            &['r', 'r', 'r', 'c', 'l'],
        ));
        lines.push(String::new());

        lines.push("### Slowest files".to_string());
        lines.push(String::new());
        let rows: Vec<Vec<String>> = analysis
            .files
            .iter()
            .map(|f| {
                vec![
                    md_code(&f.file),
                    f.tests.to_string(),
                    ms(f.total_ms),
                    pct(Some(f.share_pct)),
                ]
            })
            .collect();
        lines.extend(md_table(
            &["File", "Tests", "Total (ms)", "Share"],
            &rows,
            &['l', 'r', 'r', 'r'],
        ));
        lines.push(String::new());

        lines.push("### Slowest classes".to_string());
        lines.push(String::new());
        let rows: Vec<Vec<String>> = analysis
            .classes
            .iter()
            .map(|c| {
                vec![
                    md_code(&c.key),
                    c.tests.to_string(),
                    ms(c.total_ms),
                    pct(Some(c.share_pct)),
                ]
            })
            .collect();
        lines.extend(md_table(
            &["Class", "Tests", "Total (ms)", "Share"],
            &rows,
            &['l', 'r', 'r', 'r'],
        ));
        lines.push(String::new());
    }

    if let Some(cmp) = &analysis.baseline {
        lines.push("### Baseline comparison".to_string());
        lines.push(String::new());
        lines.push(format!(
                "Baseline {} · thresholds **+{} ms** and **+{}%** · baseline tests {} · matched {} · new {} · removed {}",
                md_code(&cmp.path),
                ms(cmp.regress_ms),
                fmt_g(cmp.regress_pct),
                cmp.baseline_tests,
                cmp.matched,
                cmp.new_tests.len(),
                cmp.removed_tests.len()
            ));
        lines.push(String::new());
        lines.push(format!(
            "**Regressions: {}** (exceed both thresholds)",
            cmp.regressions.len()
        ));
        lines.push(String::new());
        if !cmp.regressions.is_empty() {
            lines.extend(md_regressions(&cmp.regressions));
        } else {
            lines.push("_None — no test exceeded both regression thresholds._".to_string());
        }
        lines.push(String::new());
        if !cmp.improvements.is_empty() {
            lines.push(format!(
                "**Improvements: {}** (at least {} ms faster)",
                cmp.improvements.len(),
                ms(cmp.regress_ms)
            ));
            lines.push(String::new());
            lines.extend(md_regressions(&cmp.improvements));
            lines.push(String::new());
        }
        if !cmp.new_tests.is_empty() {
            lines.push(format!(
                "New tests: {}",
                cmp.new_tests
                    .iter()
                    .map(|t| md_code(t))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            lines.push(String::new());
        }
        if !cmp.removed_tests.is_empty() {
            lines.push(format!(
                "Removed tests: {}",
                cmp.removed_tests
                    .iter()
                    .map(|t| md_code(t))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            lines.push(String::new());
        }
    }

    if !analysis.failures.is_empty() {
        lines.push(format!("### Failures ({})", analysis.failures.len()));
        lines.push(String::new());
        let rows: Vec<Vec<String>> = analysis
            .failures
            .iter()
            .map(|f| {
                vec![
                    md_code(&f.file),
                    md_code(&f.id),
                    f.outcome.to_string(),
                    md_text(&truncate_default(&f.message)),
                ]
            })
            .collect();
        lines.extend(md_table(
            &["Report", "Test", "Outcome", "Message"],
            &rows,
            &['l', 'l', 'l', 'l'],
        ));
        lines.push(String::new());
    }

    if !analysis.flaky_candidates.is_empty() {
        lines.push(format!(
            "### Flaky candidates ({})",
            analysis.flaky_candidates.len()
        ));
        lines.push(String::new());
        let rows: Vec<Vec<String>> = analysis
            .flaky_candidates
            .iter()
            .map(|c| {
                vec![
                    md_code(&c.id),
                    c.passes.to_string(),
                    c.failures.to_string(),
                    c.errors.to_string(),
                    c.skips.to_string(),
                    c.failed_in
                        .iter()
                        .map(|p| md_code(p))
                        .collect::<Vec<_>>()
                        .join(", "),
                ]
            })
            .collect();
        lines.extend(md_table(
            &["Test", "Pass", "Fail", "Error", "Skip", "Failed in"],
            &rows,
            &['l', 'r', 'r', 'r', 'r', 'l'],
        ));
        lines.push(String::new());
    }

    lines.push("---".to_string());
    lines.push(format!("<sub>pytest-slow-report {}</sub>", VERSION));
    format!("{}\n", lines.join("\n"))
}

// --------------------------------------------------------------------------- json

fn reg_dict(row: &Regression) -> JsonValue {
    JsonValue::Object(vec![
        ("id".into(), JsonValue::Str(row.id.clone())),
        ("baseline_ms".into(), JsonValue::Float(row.baseline_ms)),
        ("current_ms".into(), JsonValue::Float(row.current_ms)),
        ("delta_ms".into(), JsonValue::Float(row.delta_ms)),
        (
            "delta_pct".into(),
            match row.delta_pct {
                Some(v) => JsonValue::Float(v),
                None => JsonValue::Null,
            },
        ),
    ])
}

pub fn analysis_to_dict(analysis: &Analysis, exit_code: i32) -> JsonValue {
    let slowest: Vec<JsonValue> = analysis
        .slowest_tests()
        .iter()
        .enumerate()
        .map(|(idx, t)| {
            JsonValue::Object(vec![
                ("rank".into(), JsonValue::Int((idx + 1) as i64)),
                ("id".into(), JsonValue::Str(t.id.clone())),
                ("classname".into(), JsonValue::Str(t.classname.clone())),
                ("name".into(), JsonValue::Str(t.name.clone())),
                ("file".into(), JsonValue::Str(t.file.clone())),
                ("class".into(), JsonValue::Str(t.cls.clone())),
                ("time_ms".into(), JsonValue::Float(round1(t.time_ms))),
                ("share_pct".into(), JsonValue::Float(t.share_pct)),
                ("outcome".into(), JsonValue::Str(t.outcome.to_string())),
                ("runs".into(), JsonValue::Int(t.runs as i64)),
            ])
        })
        .collect();

    let slowest_files: Vec<JsonValue> = analysis
        .files
        .iter()
        .map(|f| {
            JsonValue::Object(vec![
                ("file".into(), JsonValue::Str(f.file.clone())),
                ("tests".into(), JsonValue::Int(f.tests as i64)),
                ("total_ms".into(), JsonValue::Float(f.total_ms)),
                ("share_pct".into(), JsonValue::Float(f.share_pct)),
            ])
        })
        .collect();

    let slowest_classes: Vec<JsonValue> = analysis
        .classes
        .iter()
        .map(|c| {
            JsonValue::Object(vec![
                ("class".into(), JsonValue::Str(c.cls.clone())),
                ("file".into(), JsonValue::Str(c.file.clone())),
                ("tests".into(), JsonValue::Int(c.tests as i64)),
                ("total_ms".into(), JsonValue::Float(c.total_ms)),
                ("share_pct".into(), JsonValue::Float(c.share_pct)),
            ])
        })
        .collect();

    let baseline = match &analysis.baseline {
        None => JsonValue::Null,
        Some(cmp) => JsonValue::Object(vec![
            ("path".into(), JsonValue::Str(cmp.path.clone())),
            (
                "thresholds".into(),
                JsonValue::Object(vec![
                    ("regress_ms".into(), JsonValue::Float(cmp.regress_ms)),
                    ("regress_pct".into(), JsonValue::Float(cmp.regress_pct)),
                ]),
            ),
            (
                "baseline_tests".into(),
                JsonValue::Int(cmp.baseline_tests as i64),
            ),
            ("matched".into(), JsonValue::Int(cmp.matched as i64)),
            ("new".into(), JsonValue::Int(cmp.new_tests.len() as i64)),
            (
                "removed".into(),
                JsonValue::Int(cmp.removed_tests.len() as i64),
            ),
            (
                "regressions".into(),
                JsonValue::Array(cmp.regressions.iter().map(reg_dict).collect()),
            ),
            (
                "improvements".into(),
                JsonValue::Array(cmp.improvements.iter().map(reg_dict).collect()),
            ),
            (
                "new_tests".into(),
                JsonValue::Array(
                    cmp.new_tests
                        .iter()
                        .map(|t| JsonValue::Str(t.clone()))
                        .collect(),
                ),
            ),
            (
                "removed_tests".into(),
                JsonValue::Array(
                    cmp.removed_tests
                        .iter()
                        .map(|t| JsonValue::Str(t.clone()))
                        .collect(),
                ),
            ),
        ]),
    };

    let failures: Vec<JsonValue> = analysis
        .failures
        .iter()
        .map(|f| {
            JsonValue::Object(vec![
                ("file".into(), JsonValue::Str(f.file.clone())),
                ("id".into(), JsonValue::Str(f.id.clone())),
                ("outcome".into(), JsonValue::Str(f.outcome.to_string())),
                ("message".into(), JsonValue::Str(f.message.clone())),
            ])
        })
        .collect();

    let skipped: Vec<JsonValue> = analysis
        .skipped
        .iter()
        .map(|f| {
            JsonValue::Object(vec![
                ("file".into(), JsonValue::Str(f.file.clone())),
                ("id".into(), JsonValue::Str(f.id.clone())),
                ("reason".into(), JsonValue::Str(f.message.clone())),
            ])
        })
        .collect();

    let flaky: Vec<JsonValue> = analysis
        .flaky_candidates
        .iter()
        .map(|c| {
            JsonValue::Object(vec![
                ("id".into(), JsonValue::Str(c.id.clone())),
                ("classname".into(), JsonValue::Str(c.classname.clone())),
                ("name".into(), JsonValue::Str(c.name.clone())),
                ("passes".into(), JsonValue::Int(c.passes as i64)),
                ("failures".into(), JsonValue::Int(c.failures as i64)),
                ("errors".into(), JsonValue::Int(c.errors as i64)),
                ("skips".into(), JsonValue::Int(c.skips as i64)),
                ("runs".into(), JsonValue::Int(c.runs as i64)),
                (
                    "files".into(),
                    JsonValue::Array(c.files.iter().map(|f| JsonValue::Str(f.clone())).collect()),
                ),
                (
                    "failed_in".into(),
                    JsonValue::Array(
                        c.failed_in
                            .iter()
                            .map(|f| JsonValue::Str(f.clone()))
                            .collect(),
                    ),
                ),
            ])
        })
        .collect();

    JsonValue::Object(vec![
        (
            "tool".into(),
            JsonValue::Str("pytest-slow-report".to_string()),
        ),
        ("version".into(), JsonValue::Str(VERSION.to_string())),
        (
            "reports".into(),
            JsonValue::Array(
                analysis
                    .reports
                    .iter()
                    .map(|r| JsonValue::Str(r.clone()))
                    .collect(),
            ),
        ),
        ("top".into(), JsonValue::Int(analysis.top)),
        (
            "summary".into(),
            JsonValue::Object(vec![
                (
                    "reports".into(),
                    JsonValue::Int(analysis.reports.len() as i64),
                ),
                (
                    "unique_tests".into(),
                    JsonValue::Int(analysis.unique_tests as i64),
                ),
                (
                    "testcases".into(),
                    JsonValue::Int(analysis.testcases as i64),
                ),
                (
                    "total_ms".into(),
                    // An empty test list sums to the int 0 in Python (sum([]) == 0),
                    // and round(0, 1) stays an int, so json.dumps writes `0`, not `0.0`.
                    if analysis.tests.is_empty() {
                        JsonValue::Int(0)
                    } else {
                        JsonValue::Float(round1(analysis.total_ms))
                    },
                ),
                (
                    "total_s".into(),
                    JsonValue::Float(round3(analysis.total_ms / 1000.0)),
                ),
                (
                    "outcomes".into(),
                    JsonValue::Object(vec![
                        (
                            "passed".into(),
                            JsonValue::Int(analysis.outcome_count("passed") as i64),
                        ),
                        (
                            "failed".into(),
                            JsonValue::Int(analysis.outcome_count("failed") as i64),
                        ),
                        (
                            "error".into(),
                            JsonValue::Int(analysis.outcome_count("error") as i64),
                        ),
                        (
                            "skipped".into(),
                            JsonValue::Int(analysis.outcome_count("skipped") as i64),
                        ),
                    ]),
                ),
            ]),
        ),
        ("slowest_tests".into(), JsonValue::Array(slowest)),
        ("slowest_files".into(), JsonValue::Array(slowest_files)),
        ("slowest_classes".into(), JsonValue::Array(slowest_classes)),
        ("baseline".into(), baseline),
        ("failures".into(), JsonValue::Array(failures)),
        ("skipped".into(), JsonValue::Array(skipped)),
        ("flaky_candidates".into(), JsonValue::Array(flaky)),
        ("exit_code".into(), JsonValue::Int(exit_code as i64)),
    ])
}

pub fn render_json(analysis: &Analysis, exit_code: i32) -> String {
    format!("{}\n", dump_pretty(&analysis_to_dict(analysis, exit_code)))
}

pub fn render(analysis: &Analysis, fmt: &str, exit_code: i32) -> String {
    match fmt {
        "json" => render_json(analysis, exit_code),
        "markdown" => render_markdown(analysis, exit_code),
        _ => render_text(analysis, exit_code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze::analyze_reports;
    use crate::model::{ReportFile, TestCase};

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

    fn sample_analysis() -> Analysis {
        let base = ReportFile {
            path: "base.xml".to_string(),
            testcases: vec![
                tc("tests.test_a", "test_slow", 100.0, "passed", ""),
                tc("tests.test_a", "test_stable", 50.0, "passed", ""),
            ],
        };
        let cur = ReportFile {
            path: "cur.xml".to_string(),
            testcases: vec![
                tc("tests.test_a", "test_slow", 300.0, "passed", ""),
                tc("tests.test_a", "test_stable", 50.0, "passed", ""),
                tc(
                    "tests.test_a",
                    "test_broken",
                    25.0,
                    "failed",
                    "AssertionError: 1 != 2",
                ),
            ],
        };
        analyze_reports(&[cur], Some(&base), 2, 100.0, 20.0)
    }

    #[test]
    fn text_report_has_all_sections() {
        let text = render_text(&sample_analysis(), 0);
        assert!(text.starts_with("pytest-slow-report 0.2.0 — pytest slow report\n"));
        assert!(text.contains("Reports analyzed : 1 (cur.xml)"));
        assert!(text.contains("Baseline         : base.xml"));
        assert!(text.contains("Slowest tests (top 2)"));
        assert!(text.contains("Slowest files"));
        assert!(text.contains("Slowest classes"));
        assert!(text.contains("Baseline comparison (base.xml)"));
        assert!(text.contains("Regressions (1)"));
        assert!(text.contains("tests.test_a::test_slow"));
        assert!(text.contains("Failures (1)"));
        assert!(text.contains("AssertionError: 1 != 2"));
        assert!(!text.contains("Regression gate"));
        assert!(!text.contains("\u{1b}["));
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn text_report_without_baseline_omits_baseline_section() {
        let cur = ReportFile {
            path: "cur.xml".to_string(),
            testcases: vec![tc("tests.test_a", "test_a", 10.0, "passed", "")],
        };
        let analysis = analyze_reports(&[cur], None, 10, 100.0, 20.0);
        let text = render_text(&analysis, 0);
        assert!(text.contains("Baseline         : (none)"));
        assert!(!text.contains("Baseline comparison"));
        assert!(!text.contains("Failures ("));
        assert!(!text.contains("Skipped ("));
        assert!(!text.contains("Flaky candidates ("));
    }

    #[test]
    fn text_report_gate_failed_line() {
        let text = render_text(&sample_analysis(), 1);
        assert!(text.contains("Regression gate  : FAILED (1 regression(s) over thresholds)"));
    }

    #[test]
    fn text_report_empty_report() {
        let analysis = analyze_reports(
            &[ReportFile {
                path: "empty.xml".to_string(),
                testcases: vec![],
            }],
            None,
            10,
            100.0,
            20.0,
        );
        let text = render_text(&analysis, 0);
        assert!(text.contains("Unique tests     : 0 (0 testcases)"));
        assert!(text.contains("(no testcases in the supplied report(s))"));
        assert!(!text.contains("Slowest tests (top"));
    }

    #[test]
    fn text_top_zero_shows_all_and_top_slices() {
        let cur = ReportFile {
            path: "cur.xml".to_string(),
            testcases: (0..5)
                .map(|i| {
                    tc(
                        "tests.t",
                        &format!("test_{i}"),
                        (i as f64) * 10.0 + 1.0,
                        "passed",
                        "",
                    )
                })
                .collect(),
        };
        let limited = analyze_reports(std::slice::from_ref(&cur), None, 3, 100.0, 20.0);
        let text = render_text(&limited, 0);
        assert!(text.contains("Slowest tests (top 3)"));
        assert!(text.contains("test_4"));
        assert!(!text.contains("test_0"));
        let all = analyze_reports(&[cur], None, 0, 100.0, 20.0);
        assert!(render_text(&all, 0).contains("Slowest tests (top 5)"));
    }

    #[test]
    fn text_report_skipped_and_flaky_sections() {
        let r1 = ReportFile {
            path: "r1.xml".to_string(),
            testcases: vec![tc("tests.t", "test_flaky", 10.0, "passed", "")],
        };
        let r2 = ReportFile {
            path: "r2.xml".to_string(),
            testcases: vec![
                tc("tests.t", "test_flaky", 10.0, "failed", "boom"),
                tc(
                    "tests.t",
                    "test_skip",
                    0.0,
                    "skipped",
                    "PDF backend not installed",
                ),
            ],
        };
        let text = render_text(&analyze_reports(&[r1, r2], None, 10, 100.0, 20.0), 0);
        assert!(text.contains("Flaky candidates (1) — mixed pass and fail across runs"));
        assert!(text.contains("r2.xml"));
        assert!(text.contains("Skipped (1)"));
        assert!(text.contains("PDF backend not installed"));
    }

    #[test]
    fn message_truncation_is_60_chars() {
        let long_message = format!("AssertionError: {}", "x".repeat(100));
        let cur = ReportFile {
            path: "cur.xml".to_string(),
            testcases: vec![tc("tests.t", "test_x", 1.0, "failed", &long_message)],
        };
        let text = render_text(&analyze_reports(&[cur], None, 10, 100.0, 20.0), 0);
        assert!(text.contains(&format!("AssertionError: {}...", "x".repeat(41))));
        assert_eq!(truncate("", 60), "-");
        assert_eq!(truncate("  a\n b  ", 60), "a b");
    }

    #[test]
    fn markdown_report_structure() {
        let md = render_markdown(&sample_analysis(), 1);
        assert!(md.starts_with("## pytest-slow-report — pytest slow test report\n"));
        assert!(md.contains("> **Regression gate: FAILED** — 1 regression(s) over thresholds."));
        assert!(md.contains("### Slowest tests (top 2)"));
        assert!(md.contains("### Baseline comparison"));
        assert!(md.contains("**Regressions: 1** (exceed both thresholds)"));
        assert!(md.contains("### Failures (1)"));
        assert!(md.contains("<sub>pytest-slow-report 0.2.0</sub>\n"));
        assert!(md.contains("| ---: |"));
    }

    #[test]
    fn markdown_escapes_text_and_code() {
        assert_eq!(md_code("a|b"), "`a\\|b`");
        assert_eq!(md_code("a`b"), "`` a`b ``");
        assert_eq!(md_text("a < b & c | d"), "a &lt; b &amp; c \\| d");
    }

    #[test]
    fn name_list_truncates_after_ten() {
        let ids: Vec<String> = (0..12).map(|i| format!("t{i}")).collect();
        assert_eq!(
            name_list(&ids),
            "t0, t1, t2, t3, t4, t5, t6, t7, t8, t9 (+2 more)"
        );
        assert_eq!(name_list(&[]), "-");
        assert_eq!(name_list(&["a".to_string()]), "a");
    }

    #[test]
    fn json_report_values_and_key_order() {
        let json = render_json(&sample_analysis(), 0);
        assert!(json.starts_with("{\n  \"tool\": \"pytest-slow-report\",\n  \"version\": \"0.2.0\",\n  \"reports\": [\n    \"cur.xml\"\n  ],\n  \"top\": 2,\n"));
        let parsed = crate::json::parse(&json).unwrap();
        assert_eq!(parsed.get("top"), Some(&JsonValue::Int(2)));
        let summary = parsed.get("summary").unwrap();
        assert_eq!(summary.get("reports"), Some(&JsonValue::Int(1)));
        assert_eq!(summary.get("unique_tests"), Some(&JsonValue::Int(3)));
        assert_eq!(summary.get("testcases"), Some(&JsonValue::Int(3)));
        assert_eq!(summary.get("total_ms"), Some(&JsonValue::Float(375.0)));
        assert_eq!(summary.get("total_s"), Some(&JsonValue::Float(0.375)));
        let baseline = parsed.get("baseline").unwrap();
        assert_eq!(baseline.get("matched"), Some(&JsonValue::Int(2)));
        assert_eq!(baseline.get("new"), Some(&JsonValue::Int(1)));
        assert_eq!(baseline.get("removed"), Some(&JsonValue::Int(0)));
        let reg = &baseline.get("regressions").unwrap().as_array().unwrap()[0];
        assert_eq!(
            reg.get("id").unwrap().as_str(),
            Some("tests.test_a::test_slow")
        );
        assert_eq!(reg.get("delta_pct"), Some(&JsonValue::Float(200.0)));
        assert_eq!(parsed.get("exit_code"), Some(&JsonValue::Int(0)));
    }
}
