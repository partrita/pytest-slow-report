"""Render an :class:`Analysis` as text, Markdown (PR comment) or JSON."""

from __future__ import annotations

import html
import json

from . import __version__
from .analyze import Analysis, BaselineComparison, Regression

MESSAGE_MAX = 60
NAME_LIST_MAX = 10


def _ms(value: float) -> str:
    return f"{value:,.1f}"


def _pct(value: float | None) -> str:
    return "n/a" if value is None else f"{value:.1f}%"


def _signed_ms(value: float) -> str:
    return f"{value:+,.1f}"


def _signed_pct(value: float | None) -> str:
    return "n/a" if value is None else f"{value:+.1f}%"


def _truncate(text: str, limit: int = MESSAGE_MAX) -> str:
    collapsed = " ".join(text.split())
    if not collapsed:
        return "-"
    if len(collapsed) <= limit:
        return collapsed
    return collapsed[: limit - 3] + "..."


def _name_list(ids: list[str]) -> str:
    if not ids:
        return "-"
    if len(ids) <= NAME_LIST_MAX:
        return ", ".join(ids)
    shown = ", ".join(ids[:NAME_LIST_MAX])
    return f"{shown} (+{len(ids) - NAME_LIST_MAX} more)"


def _table(headers: list[str], rows: list[list[str]], aligns: list[str], indent: str = "  ") -> list[str]:
    widths = [len(h) for h in headers]
    for row in rows:
        for i, cell in enumerate(row):
            widths[i] = max(widths[i], len(cell))

    def fmt(cell: str, i: int) -> str:
        width = widths[i]
        if aligns[i] == "r":
            return cell.rjust(width)
        if aligns[i] == "c":
            return cell.center(width)
        return cell.ljust(width)

    lines = [indent + "  ".join(fmt(h, i) for i, h in enumerate(headers)).rstrip()]
    for row in rows:
        lines.append(indent + "  ".join(fmt(c, i) for i, c in enumerate(row)).rstrip())
    return lines


def _md_code(text: str) -> str:
    """Inline code span that survives GFM tables (escaped pipe, backtick-safe)."""
    safe = text.replace("|", "\\|")
    if "`" in safe:
        return f"`` {safe} ``"
    return f"`{safe}`"


def _md_text(text: str) -> str:
    return html.escape(text, quote=False).replace("|", "\\|")


def _md_table(headers: list[str], rows: list[list[str]], aligns: list[str]) -> list[str]:
    def sep(align: str) -> str:
        if align == "r":
            return "---:"
        if align == "c":
            return ":---:"
        return "---"

    lines = ["| " + " | ".join(headers) + " |", "| " + " | ".join(sep(a) for a in aligns) + " |"]
    for row in rows:
        lines.append("| " + " | ".join(row) + " |")
    return lines


# --------------------------------------------------------------------------- text

def _text_baseline(cmp: BaselineComparison) -> list[str]:
    lines: list[str] = []
    lines.append("")
    lines.append(f"Baseline comparison ({cmp.path})")
    lines.append(f"  Thresholds    : +{_ms(cmp.regress_ms)} ms and +{cmp.regress_pct:g}%")
    lines.append(f"  Baseline tests: {cmp.baseline_tests}")
    lines.append(f"  Matched       : {cmp.matched}   New: {len(cmp.new_tests)}   Removed: {len(cmp.removed_tests)}")
    lines.append(
        f"  Regressions   : {len(cmp.regressions)}   Improvements: {len(cmp.improvements)}"
    )
    if cmp.regressions:
        lines.append("")
        lines.append(f"  Regressions ({len(cmp.regressions)}) — slower than baseline by both thresholds")
        rows = [[r.id, _ms(r.baseline_ms), _ms(r.current_ms), _signed_ms(r.delta_ms), _signed_pct(r.delta_pct)] for r in cmp.regressions]
        lines.extend(
            _table(
                ["TEST", "BASELINE", "CURRENT", "DELTA", "DELTA %"],
                rows,
                ["l", "r", "r", "r", "r"],
                indent="    ",
            )
        )
    if cmp.improvements:
        lines.append("")
        lines.append(
            f"  Improvements ({len(cmp.improvements)}) — at least {_ms(cmp.regress_ms)} ms faster than baseline"
        )
        rows = [[r.id, _ms(r.baseline_ms), _ms(r.current_ms), _signed_ms(r.delta_ms), _signed_pct(r.delta_pct)] for r in cmp.improvements]
        lines.extend(
            _table(
                ["TEST", "BASELINE", "CURRENT", "DELTA", "DELTA %"],
                rows,
                ["l", "r", "r", "r", "r"],
                indent="    ",
            )
        )
    if cmp.new_tests:
        lines.append("")
        lines.append(f"  New tests ({len(cmp.new_tests)}): {_name_list(cmp.new_tests)}")
    if cmp.removed_tests:
        lines.append("")
        lines.append(f"  Removed tests ({len(cmp.removed_tests)}): {_name_list(cmp.removed_tests)}")
    return lines


def render_text(analysis: Analysis, exit_code: int = 0) -> str:
    lines: list[str] = []
    lines.append(f"pytest-slow-report {__version__} — pytest slow report")
    lines.append("")
    lines.append(f"Reports analyzed : {len(analysis.reports)} ({', '.join(analysis.reports)})")
    baseline_path = analysis.baseline.path if analysis.baseline else "(none)"
    lines.append(f"Baseline         : {baseline_path}")
    lines.append(f"Unique tests     : {analysis.unique_tests} ({analysis.testcases} testcases)")
    lines.append(f"Total test time  : {_ms(analysis.total_ms)} ms ({analysis.total_ms / 1000:.2f} s)")
    if exit_code == 1:
        regs = len(analysis.baseline.regressions) if analysis.baseline else 0
        lines.append(f"Regression gate  : FAILED ({regs} regression(s) over thresholds)")

    lines.append("")
    lines.append("Outcomes")
    width = max([4] + [len(str(v)) for v in analysis.outcomes.values()])
    for key in ("passed", "failed", "error", "skipped"):
        lines.append(f"  {key:<8}{str(analysis.outcomes[key]):>{width}}")

    if not analysis.tests:
        lines.append("")
        lines.append("Slowest tests")
        lines.append("  (no testcases in the supplied report(s))")
        if analysis.baseline is not None:
            lines.extend(_text_baseline(analysis.baseline))
        return "\n".join(lines) + "\n"

    top_n = len(analysis.slowest_tests)
    lines.append("")
    lines.append(f"Slowest tests (top {top_n})")
    rows = [
        [
            str(rank),
            _ms(t.time_ms),
            _pct(t.share_pct),
            t.outcome,
            t.id,
        ]
        for rank, t in enumerate(analysis.slowest_tests, start=1)
    ]
    lines.extend(_table(["#", "TIME (MS)", "SHARE", "OUTCOME", "TEST"], rows, ["r", "r", "r", "l", "l"]))

    lines.append("")
    lines.append("Slowest files")
    rows = [[f.file, str(f.tests), _ms(f.total_ms), _pct(f.share_pct)] for f in analysis.files]
    lines.extend(_table(["FILE", "TESTS", "TOTAL (MS)", "SHARE"], rows, ["l", "r", "r", "r"]))

    lines.append("")
    lines.append("Slowest classes")
    rows = [[c.key, str(c.tests), _ms(c.total_ms), _pct(c.share_pct)] for c in analysis.classes]
    lines.extend(_table(["CLASS", "TESTS", "TOTAL (MS)", "SHARE"], rows, ["l", "r", "r", "r"]))

    if analysis.baseline is not None:
        lines.extend(_text_baseline(analysis.baseline))

    if analysis.failures:
        lines.append("")
        lines.append(f"Failures ({len(analysis.failures)})")
        rows = [
            [f.file, f.id, f.outcome, _truncate(f.message)]
            for f in analysis.failures
        ]
        lines.extend(_table(["REPORT", "TEST", "OUTCOME", "MESSAGE"], rows, ["l", "l", "l", "l"]))

    if analysis.skipped:
        lines.append("")
        lines.append(f"Skipped ({len(analysis.skipped)})")
        rows = [[f.file, f.id, _truncate(f.message)] for f in analysis.skipped]
        lines.extend(_table(["REPORT", "TEST", "REASON"], rows, ["l", "l", "l"]))

    if analysis.flaky_candidates:
        lines.append("")
        lines.append(f"Flaky candidates ({len(analysis.flaky_candidates)}) — mixed pass and fail across runs")
        rows = [
            [
                c.id,
                str(c.passes),
                str(c.failures),
                str(c.errors),
                str(c.skips),
                ", ".join(c.failed_in),
            ]
            for c in analysis.flaky_candidates
        ]
        lines.extend(
            _table(
                ["TEST", "PASS", "FAIL", "ERROR", "SKIP", "FAILED IN"],
                rows,
                ["l", "r", "r", "r", "r", "l"],
            )
        )

    return "\n".join(lines) + "\n"


# ----------------------------------------------------------------------- markdown

def _md_regressions(rows: list[Regression]) -> list[str]:
    table_rows = [
        [
            _md_code(r.id),
            _ms(r.baseline_ms),
            _ms(r.current_ms),
            _signed_ms(r.delta_ms),
            _signed_pct(r.delta_pct),
        ]
        for r in rows
    ]
    return _md_table(
        ["Test", "Baseline (ms)", "Current (ms)", "Delta (ms)", "Delta %"],
        table_rows,
        ["l", "r", "r", "r", "r"],
    )


def render_markdown(analysis: Analysis, exit_code: int = 0) -> str:
    lines: list[str] = []
    lines.append("## pytest-slow-report — pytest slow test report")
    lines.append("")
    total_s = analysis.total_ms / 1000.0
    lines.append(
        f"**{len(analysis.reports)} report(s)** · **{analysis.unique_tests} unique tests** "
        f"({analysis.testcases} testcases) · total **{_ms(analysis.total_ms)} ms** ({total_s:.2f} s)"
    )
    o = analysis.outcomes
    lines.append(
        f"Outcomes: **{o['passed']} passed** · **{o['failed']} failed** · "
        f"**{o['error']} error** · **{o['skipped']} skipped**"
    )
    if exit_code == 1:
        regs = len(analysis.baseline.regressions) if analysis.baseline else 0
        lines.append("")
        lines.append(f"> **Regression gate: FAILED** — {regs} regression(s) over thresholds.")
    lines.append("")

    if not analysis.tests:
        lines.append("_No testcases in the supplied report(s)._")
        lines.append("")
    else:
        lines.append(f"### Slowest tests (top {len(analysis.slowest_tests)})")
        lines.append("")
        rows = [
            [str(rank), _ms(t.time_ms), _pct(t.share_pct), t.outcome, _md_code(t.id)]
            for rank, t in enumerate(analysis.slowest_tests, start=1)
        ]
        lines.extend(_md_table(["#", "Time (ms)", "Share", "Outcome", "Test"], rows, ["r", "r", "r", "c", "l"]))
        lines.append("")

        lines.append("### Slowest files")
        lines.append("")
        rows = [
            [_md_code(f.file), str(f.tests), _ms(f.total_ms), _pct(f.share_pct)]
            for f in analysis.files
        ]
        lines.extend(_md_table(["File", "Tests", "Total (ms)", "Share"], rows, ["l", "r", "r", "r"]))
        lines.append("")

        lines.append("### Slowest classes")
        lines.append("")
        rows = [
            [_md_code(c.key), str(c.tests), _ms(c.total_ms), _pct(c.share_pct)]
            for c in analysis.classes
        ]
        lines.extend(_md_table(["Class", "Tests", "Total (ms)", "Share"], rows, ["l", "r", "r", "r"]))
        lines.append("")

    cmp = analysis.baseline
    if cmp is not None:
        lines.append("### Baseline comparison")
        lines.append("")
        lines.append(
            f"Baseline {_md_code(cmp.path)} · thresholds **+{_ms(cmp.regress_ms)} ms** and "
            f"**+{cmp.regress_pct:g}%** · baseline tests {cmp.baseline_tests} · matched {cmp.matched} · "
            f"new {len(cmp.new_tests)} · removed {len(cmp.removed_tests)}"
        )
        lines.append("")
        lines.append(
            f"**Regressions: {len(cmp.regressions)}** (exceed both thresholds)"
        )
        lines.append("")
        if cmp.regressions:
            lines.extend(_md_regressions(cmp.regressions))
        else:
            lines.append("_None — no test exceeded both regression thresholds._")
        lines.append("")
        if cmp.improvements:
            lines.append(
                f"**Improvements: {len(cmp.improvements)}** (at least {_ms(cmp.regress_ms)} ms faster)"
            )
            lines.append("")
            lines.extend(_md_regressions(cmp.improvements))
            lines.append("")
        if cmp.new_tests:
            lines.append("New tests: " + ", ".join(_md_code(t) for t in cmp.new_tests))
            lines.append("")
        if cmp.removed_tests:
            lines.append("Removed tests: " + ", ".join(_md_code(t) for t in cmp.removed_tests))
            lines.append("")

    if analysis.failures:
        lines.append(f"### Failures ({len(analysis.failures)})")
        lines.append("")
        rows = [
            [_md_code(f.file), _md_code(f.id), f.outcome, _md_text(_truncate(f.message))]
            for f in analysis.failures
        ]
        lines.extend(_md_table(["Report", "Test", "Outcome", "Message"], rows, ["l", "l", "l", "l"]))
        lines.append("")

    if analysis.flaky_candidates:
        lines.append(f"### Flaky candidates ({len(analysis.flaky_candidates)})")
        lines.append("")
        rows = [
            [
                _md_code(c.id),
                str(c.passes),
                str(c.failures),
                str(c.errors),
                str(c.skips),
                ", ".join(_md_code(p) for p in c.failed_in),
            ]
            for c in analysis.flaky_candidates
        ]
        lines.extend(
            _md_table(["Test", "Pass", "Fail", "Error", "Skip", "Failed in"], rows, ["l", "r", "r", "r", "r", "l"])
        )
        lines.append("")

    lines.append("---")
    lines.append(f"<sub>pytest-slow-report {__version__}</sub>")
    return "\n".join(lines) + "\n"


# --------------------------------------------------------------------------- json

def analysis_to_dict(analysis: Analysis, exit_code: int = 0) -> dict:
    cmp = analysis.baseline

    def reg_dict(row: Regression) -> dict:
        return {
            "id": row.id,
            "baseline_ms": row.baseline_ms,
            "current_ms": row.current_ms,
            "delta_ms": row.delta_ms,
            "delta_pct": row.delta_pct,
        }

    return {
        "tool": "pytest-slow-report",
        "version": __version__,
        "reports": analysis.reports,
        "top": analysis.top,
        "summary": {
            "reports": len(analysis.reports),
            "unique_tests": analysis.unique_tests,
            "testcases": analysis.testcases,
            "total_ms": round(analysis.total_ms, 1),
            "total_s": round(analysis.total_ms / 1000.0, 3),
            "outcomes": dict(analysis.outcomes),
        },
        "slowest_tests": [
            {
                "rank": rank,
                "id": t.id,
                "classname": t.classname,
                "name": t.name,
                "file": t.file,
                "class": t.cls,
                "time_ms": round(t.time_ms, 1),
                "share_pct": t.share_pct,
                "outcome": t.outcome,
                "runs": t.runs,
            }
            for rank, t in enumerate(analysis.slowest_tests, start=1)
        ],
        "slowest_files": [
            {"file": f.file, "tests": f.tests, "total_ms": f.total_ms, "share_pct": f.share_pct}
            for f in analysis.files
        ],
        "slowest_classes": [
            {
                "class": c.cls,
                "file": c.file,
                "tests": c.tests,
                "total_ms": c.total_ms,
                "share_pct": c.share_pct,
            }
            for c in analysis.classes
        ],
        "baseline": None
        if cmp is None
        else {
            "path": cmp.path,
            "thresholds": {"regress_ms": cmp.regress_ms, "regress_pct": cmp.regress_pct},
            "baseline_tests": cmp.baseline_tests,
            "matched": cmp.matched,
            "new": len(cmp.new_tests),
            "removed": len(cmp.removed_tests),
            "regressions": [reg_dict(r) for r in cmp.regressions],
            "improvements": [reg_dict(r) for r in cmp.improvements],
            "new_tests": list(cmp.new_tests),
            "removed_tests": list(cmp.removed_tests),
        },
        "failures": [
            {"file": f.file, "id": f.id, "outcome": f.outcome, "message": f.message}
            for f in analysis.failures
        ],
        "skipped": [
            {"file": f.file, "id": f.id, "reason": f.message}
            for f in analysis.skipped
        ],
        "flaky_candidates": [
            {
                "id": c.id,
                "classname": c.classname,
                "name": c.name,
                "passes": c.passes,
                "failures": c.failures,
                "errors": c.errors,
                "skips": c.skips,
                "runs": c.runs,
                "files": list(c.files),
                "failed_in": list(c.failed_in),
            }
            for c in analysis.flaky_candidates
        ],
        "exit_code": exit_code,
    }


def render_json(analysis: Analysis, exit_code: int = 0) -> str:
    return json.dumps(analysis_to_dict(analysis, exit_code), indent=2, ensure_ascii=False) + "\n"


def render(analysis: Analysis, fmt: str, exit_code: int = 0) -> str:
    if fmt == "json":
        return render_json(analysis, exit_code)
    if fmt == "markdown":
        return render_markdown(analysis, exit_code)
    return render_text(analysis, exit_code)
