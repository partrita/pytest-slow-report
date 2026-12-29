"""Parse pytest JUnit XML (``pytest --junitxml=report.xml``) with the standard library only."""

from __future__ import annotations

import math
import xml.etree.ElementTree as ET
from pathlib import Path

from .model import ReportFile, TestCase


class JunitError(Exception):
    """Raised when a JUnit XML report cannot be read or is not valid JUnit XML."""


def _local(tag: object) -> str:
    """Strip an XML namespace like ``{http://...}testsuite`` if present."""
    if not isinstance(tag, str):
        return ""
    return tag.rsplit("}", 1)[-1]


def _parse_time(raw: str | None, where: str) -> float:
    if raw is None or raw.strip() == "":
        return 0.0
    try:
        value = float(raw)
    except ValueError as exc:
        raise JunitError(f"{where}: invalid time value {raw!r}") from exc
    if math.isnan(value) or math.isinf(value) or value < 0:
        raise JunitError(f"{where}: time must be a finite non-negative number, got {raw!r}")
    return value * 1000.0


def _collapse(text: str) -> str:
    return " ".join(text.split())


def _element_message(elem: ET.Element) -> str:
    attr = _collapse(elem.get("message") or "")
    if attr:
        return attr
    text = (elem.text or "").strip()
    if not text:
        return ""
    return _collapse(text.splitlines()[0])


def _outcome(testcase: ET.Element) -> tuple[str, str]:
    children = {_local(child.tag): child for child in testcase}
    if "error" in children:
        return "error", _element_message(children["error"])
    if "failure" in children:
        return "failed", _element_message(children["failure"])
    if "skipped" in children:
        return "skipped", _element_message(children["skipped"])
    return "passed", ""


def parse_junit_file(path: str | Path, display_path: str | None = None) -> ReportFile:
    """Read *path* and return a :class:`ReportFile`.

    Accepts both ``<testsuites>`` and ``<testsuite>`` roots (with or without an XML
    namespace) and nested ``<testsuite>`` elements.  Raises :class:`JunitError` for
    missing/unreadable files, empty files, malformed XML, a non-JUnit root element or
    invalid ``time`` attributes.
    """
    shown = display_path if display_path is not None else str(path)
    p = Path(path)
    try:
        data = p.read_bytes()
    except FileNotFoundError as exc:
        raise JunitError(f"file not found: {shown}") from exc
    except IsADirectoryError as exc:
        raise JunitError(f"is a directory: {shown}") from exc
    except OSError as exc:
        raise JunitError(f"cannot read {shown}: {exc.strerror or exc}") from exc
    if not data.strip():
        raise JunitError(f"empty file (not valid JUnit XML): {shown}")
    if b"<!ENTITY" in data:
        raise JunitError(f"{shown}: XML entity declarations are not allowed")
    try:
        root = ET.fromstring(data)
    except ET.ParseError as exc:
        raise JunitError(f"invalid XML in {shown}: {exc}") from exc

    root_tag = _local(root.tag)
    if root_tag not in ("testsuites", "testsuite"):
        raise JunitError(f"{shown}: root element <{root_tag}> is not <testsuite> or <testsuites>")

    cases: list[TestCase] = []
    for elem in root.iter():
        if _local(elem.tag) != "testcase":
            continue
        classname = (elem.get("classname") or "").strip()
        name = (elem.get("name") or "").strip() or "(unnamed)"
        where = f"{shown}: testcase '{classname}::{name}'"
        time_ms = _parse_time(elem.get("time"), where)
        outcome, message = _outcome(elem)
        cases.append(
            TestCase(
                classname=classname,
                name=name,
                time_ms=time_ms,
                outcome=outcome,
                message=message,
            )
        )
    return ReportFile(path=shown, testcases=cases)
