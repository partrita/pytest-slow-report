"""Aggregate parsed JUnit reports: slow tests, per-file/class totals, baseline and flaky detection."""

from __future__ import annotations

from dataclasses import dataclass, field

from .model import OUTCOMES, ReportFile, split_classname

_EPS_MS = 1e-6
_EPS_PCT = 1e-9


@dataclass
class TestAggregate:
    """One unique test (``classname::name``) aggregated over the supplied reports."""

    classname: str
    name: str
    id: str
    file: str
    cls: str
    time_ms: float = 0.0
    share_pct: float = 0.0
    occurrences: int = 0
    passes: int = 0
    failures: int = 0
    errors: int = 0
    skips: int = 0
    runs: int = 0
    outcome: str = "passed"
    run_names: list[str] = field(default_factory=list)
    failed_in: list[str] = field(default_factory=list)


@dataclass
class FileStat:
    file: str
    tests: int
    total_ms: float
    share_pct: float


@dataclass
class ClassStat:
    file: str
    cls: str
    key: str
    tests: int
    total_ms: float
    share_pct: float


@dataclass
class Regression:
    id: str
    baseline_ms: float
    current_ms: float
    delta_ms: float
    delta_pct: float | None


@dataclass
class FailureEntry:
    file: str
    id: str
    outcome: str
    message: str


@dataclass
class FlakyCandidate:
    id: str
    classname: str
    name: str
    passes: int
    failures: int
    errors: int
    skips: int
    runs: int
    files: list[str]
    failed_in: list[str]

    @property
    def failures_total(self) -> int:
        return self.failures + self.errors


@dataclass
class BaselineComparison:
    path: str
    regress_ms: float
    regress_pct: float
    baseline_tests: int
    matched: int
    new_tests: list[str]
    removed_tests: list[str]
    regressions: list[Regression]
    improvements: list[Regression]


@dataclass
class Analysis:
    reports: list[str]
    top: int
    testcases: int
    unique_tests: int
    total_ms: float
    outcomes: dict[str, int]
    tests: list[TestAggregate]
    files: list[FileStat]
    classes: list[ClassStat]
    failures: list[FailureEntry]
    skipped: list[FailureEntry]
    flaky_candidates: list[FlakyCandidate]
    baseline: BaselineComparison | None

    @property
    def slowest_tests(self) -> list[TestAggregate]:
        if self.top <= 0:
            return list(self.tests)
        return self.tests[: self.top]


def _aggregate(reports: list[ReportFile]) -> tuple[dict[str, TestAggregate], dict[str, int], int]:
    tests: dict[str, TestAggregate] = {}
    outcomes = {key: 0 for key in OUTCOMES}
    testcases = 0
    for report in reports:
        per_file: dict[str, list] = {}
        for tc in report.testcases:
            testcases += 1
            if tc.outcome in outcomes:
                outcomes[tc.outcome] += 1
            per_file.setdefault(tc.id, []).append(tc)
        for tid, items in per_file.items():
            first = items[0]
            agg = tests.get(tid)
            if agg is None:
                file_key, cls_key = split_classname(first.classname)
                agg = TestAggregate(
                    classname=first.classname,
                    name=first.name,
                    id=tid,
                    file=file_key,
                    cls=cls_key,
                )
                tests[tid] = agg
            agg.runs += 1
            agg.run_names.append(report.path)
            agg.time_ms = max(agg.time_ms, max(t.time_ms for t in items))
            agg.occurrences += len(items)
            passes = sum(1 for t in items if t.outcome == "passed")
            failures = sum(1 for t in items if t.outcome == "failed")
            errors = sum(1 for t in items if t.outcome == "error")
            skips = sum(1 for t in items if t.outcome == "skipped")
            agg.passes += passes
            agg.failures += failures
            agg.errors += errors
            agg.skips += skips
            if failures + errors > 0:
                agg.failed_in.append(report.path)

    for agg in tests.values():
        if agg.passes and (agg.failures or agg.errors):
            agg.outcome = "flaky"
        elif agg.errors:
            agg.outcome = "error"
        elif agg.failures:
            agg.outcome = "failed"
        elif agg.passes:
            agg.outcome = "passed"
        else:
            agg.outcome = "skipped"
    return tests, outcomes, testcases


def _baseline_compare(
    baseline: ReportFile,
    tests: dict[str, TestAggregate],
    regress_ms: float,
    regress_pct: float,
) -> BaselineComparison:
    base_times: dict[str, float] = {}
    for tc in baseline.testcases:
        base_times[tc.id] = max(base_times.get(tc.id, 0.0), tc.time_ms)

    base_ids = set(base_times)
    cur_ids = set(tests)
    matched_ids = sorted(base_ids & cur_ids)
    new_tests = sorted(cur_ids - base_ids)
    removed_tests = sorted(base_ids - cur_ids)

    regressions: list[tuple[float, Regression]] = []
    improvements: list[tuple[float, Regression]] = []

    for tid in matched_ids:
        base = base_times[tid]
        current = tests[tid].time_ms
        delta = current - base
        pct: float | None = (delta / base * 100.0) if base > 0 else None
        row = Regression(
            id=tid,
            baseline_ms=round(base, 1),
            current_ms=round(current, 1),
            delta_ms=round(delta, 1),
            delta_pct=round(pct, 1) if pct is not None else None,
        )
        if delta > 0 and delta >= regress_ms - _EPS_MS and (pct is None or pct >= regress_pct - _EPS_PCT):
            regressions.append((delta, row))
        elif delta < 0 and -delta >= regress_ms - _EPS_MS:
            improvements.append((delta, row))

    regressions.sort(key=lambda pair: (-pair[0], pair[1].id))
    improvements.sort(key=lambda pair: (pair[0], pair[1].id))
    return BaselineComparison(
        path=baseline.path,
        regress_ms=regress_ms,
        regress_pct=regress_pct,
        baseline_tests=len(base_ids),
        matched=len(matched_ids),
        new_tests=new_tests,
        removed_tests=removed_tests,
        regressions=[row for _, row in regressions],
        improvements=[row for _, row in improvements],
    )


def analyze_reports(
    reports: list[ReportFile],
    baseline: ReportFile | None = None,
    *,
    top: int = 10,
    regress_ms: float = 100.0,
    regress_pct: float = 20.0,
) -> Analysis:
    """Aggregate *reports* (current runs) and optionally compare them against *baseline*."""
    tests, outcomes, testcases = _aggregate(reports)
    test_list = sorted(tests.values(), key=lambda t: (-t.time_ms, t.id))
    total_ms = sum(t.time_ms for t in test_list)

    for agg in test_list:
        agg.share_pct = round(agg.time_ms / total_ms * 100.0, 1) if total_ms > 0 else 0.0

    file_groups: dict[str, list[TestAggregate]] = {}
    class_groups: dict[tuple[str, str], list[TestAggregate]] = {}
    for agg in test_list:
        file_groups.setdefault(agg.file, []).append(agg)
        class_groups.setdefault((agg.file, agg.cls), []).append(agg)

    file_rows: list[tuple[float, FileStat]] = []
    for file_key, items in file_groups.items():
        total = sum(item.time_ms for item in items)
        stat = FileStat(
            file=file_key,
            tests=len(items),
            total_ms=round(total, 1),
            share_pct=round(total / total_ms * 100.0, 1) if total_ms > 0 else 0.0,
        )
        file_rows.append((total, stat))
    file_rows.sort(key=lambda pair: (-pair[0], pair[1].file))

    class_rows: list[tuple[float, ClassStat]] = []
    for (file_key, cls_key), items in class_groups.items():
        total = sum(item.time_ms for item in items)
        stat = ClassStat(
            file=file_key,
            cls=cls_key,
            key=f"{file_key}::{cls_key}",
            tests=len(items),
            total_ms=round(total, 1),
            share_pct=round(total / total_ms * 100.0, 1) if total_ms > 0 else 0.0,
        )
        class_rows.append((total, stat))
    class_rows.sort(key=lambda pair: (-pair[0], pair[1].key))

    failures: list[FailureEntry] = []
    skipped: list[FailureEntry] = []
    for report in reports:
        for tc in report.testcases:
            if tc.outcome in ("failed", "error"):
                failures.append(FailureEntry(file=report.path, id=tc.id, outcome=tc.outcome, message=tc.message))
            elif tc.outcome == "skipped":
                skipped.append(FailureEntry(file=report.path, id=tc.id, outcome=tc.outcome, message=tc.message))

    flaky = [
        FlakyCandidate(
            id=agg.id,
            classname=agg.classname,
            name=agg.name,
            passes=agg.passes,
            failures=agg.failures,
            errors=agg.errors,
            skips=agg.skips,
            runs=agg.runs,
            files=list(agg.run_names),
            failed_in=list(agg.failed_in),
        )
        for agg in tests.values()
        if agg.outcome == "flaky"
    ]
    flaky.sort(key=lambda c: (-c.failures_total, c.id))

    comparison = (
        _baseline_compare(baseline, tests, regress_ms, regress_pct) if baseline is not None else None
    )

    return Analysis(
        reports=[report.path for report in reports],
        top=top,
        testcases=testcases,
        unique_tests=len(test_list),
        total_ms=total_ms,
        outcomes=outcomes,
        tests=test_list,
        files=[stat for _, stat in file_rows],
        classes=[stat for _, stat in class_rows],
        failures=failures,
        skipped=skipped,
        flaky_candidates=flaky,
        baseline=comparison,
    )
