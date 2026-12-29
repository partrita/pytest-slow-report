"""Command-line interface for pytest-slow-report."""

from __future__ import annotations

import argparse
import math
import sys

from . import __version__
from .analyze import Analysis, analyze_reports
from .junit import JunitError, parse_junit_file
from .render import render

_FORMATS = ("text", "json", "markdown")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="pytest-slow-report",
        description=(
            "Analyze pytest JUnit XML reports offline: slowest tests, per-file/class totals, "
            "baseline regressions, failures/skips and flaky candidates. Zero dependencies."
        ),
    )
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    sub = parser.add_subparsers(dest="command", required=True)

    analyze_p = sub.add_parser(
        "analyze",
        help="Analyze one or more pytest JUnit XML reports",
        description=(
            "Read one or more JUnit XML files (pytest --junitxml=report.xml). Multiple files are "
            "treated as repeated runs of the suite: a test that passed in one and failed in "
            "another becomes a flaky candidate."
        ),
    )
    analyze_p.add_argument("reports", nargs="+", metavar="junit.xml", help="JUnit XML file(s)")
    analyze_p.add_argument(
        "--top",
        type=int,
        default=10,
        metavar="N",
        help="show the N slowest tests (default 10; 0 = all)",
    )
    analyze_p.add_argument("--baseline", metavar="OLD.xml", help="older JUnit XML to compare against")
    analyze_p.add_argument(
        "--regress-pct",
        type=float,
        default=20.0,
        metavar="N",
        help="relative slowdown threshold in percent (default 20)",
    )
    analyze_p.add_argument(
        "--regress-ms",
        type=float,
        default=100.0,
        metavar="N",
        help="absolute slowdown threshold in milliseconds (default 100)",
    )
    analyze_p.add_argument(
        "--format",
        choices=_FORMATS,
        dest="fmt",
        help="output format (default: text, or inferred from --output extension)",
    )
    analyze_p.add_argument(
        "--fail-on-regression",
        action="store_true",
        help="exit 1 when any test exceeds both regression thresholds (requires --baseline)",
    )
    analyze_p.add_argument("--output", metavar="FILE", help="write the report to FILE instead of stdout")

    sub.add_parser("version", help="print the version")
    return parser


def _infer_format(output: str | None) -> str:
    if not output:
        return "text"
    lowered = output.lower()
    if lowered.endswith(".json"):
        return "json"
    if lowered.endswith(".md") or lowered.endswith(".markdown"):
        return "markdown"
    return "text"


def _validate(args: argparse.Namespace) -> str | None:
    if args.top < 0:
        return "--top must be >= 0"
    for name, value in (("--regress-ms", args.regress_ms), ("--regress-pct", args.regress_pct)):
        if not math.isfinite(value) or value < 0:
            return f"{name} must be a finite number >= 0"
    return None


def _run_analyze(args: argparse.Namespace) -> int:
    problem = _validate(args)
    if problem:
        print(f"pytest-slow-report: error: {problem}", file=sys.stderr)
        return 2
    try:
        reports = [parse_junit_file(path, display_path=path) for path in args.reports]
        baseline = (
            parse_junit_file(args.baseline, display_path=args.baseline) if args.baseline else None
        )
    except JunitError as exc:
        print(f"pytest-slow-report: error: {exc}", file=sys.stderr)
        return 2

    analysis: Analysis = analyze_reports(
        reports,
        baseline,
        top=args.top,
        regress_ms=args.regress_ms,
        regress_pct=args.regress_pct,
    )
    exit_code = 1 if (args.fail_on_regression and analysis.baseline and analysis.baseline.regressions) else 0
    fmt = args.fmt or _infer_format(args.output)
    rendered = render(analysis, fmt, exit_code)

    if args.output:
        try:
            with open(args.output, "w", encoding="utf-8", newline="\n") as fh:
                fh.write(rendered)
        except OSError as exc:
            print(
                f"pytest-slow-report: error: cannot write {args.output}: {exc.strerror or exc}",
                file=sys.stderr,
            )
            return 2
    else:
        sys.stdout.write(rendered)
    return exit_code


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command == "version":
        print(f"pytest-slow-report {__version__}")
        return 0
    if args.command == "analyze":
        return _run_analyze(args)
    parser.error(f"unknown command: {args.command}")
    return 2  # pragma: no cover - argparse.error raises SystemExit(2)
