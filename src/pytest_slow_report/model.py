"""Core data types shared by the parser, the analyzer and the renderers."""

from __future__ import annotations

from dataclasses import dataclass, field

OUTCOMES = ("passed", "failed", "error", "skipped")
UNKNOWN_FILE = "(unknown)"
MODULE_CLASS = "(module)"


def make_id(classname: str, name: str) -> str:
    """Canonical test identifier used to match tests across reports: ``classname::name``."""
    return f"{classname}::{name}"


def split_classname(classname: str) -> tuple[str, str]:
    """Best-effort ``(file, class)`` split of a pytest JUnit ``classname`` attribute.

    pytest writes dotted module paths (``tests.test_api``) and appends class names
    (``tests.test_api.TestAuth``).  The first dot-separated segment that starts with an
    uppercase letter marks the start of the class part; the dotted module path before it
    becomes ``a/b/c.py``.  A classname that already looks like a path (contains ``/`` or
    ends with ``.py``) is used as the file as-is.  This is a heuristic, documented in the
    README — JUnit XML does not record the source file name separately.
    """
    raw = (classname or "").strip()
    if not raw:
        return UNKNOWN_FILE, MODULE_CLASS
    if "/" in raw or raw.endswith(".py"):
        return raw, MODULE_CLASS
    parts = raw.split(".")
    for idx, part in enumerate(parts):
        if part[:1].isupper():
            module = ".".join(parts[:idx])
            cls = ".".join(parts[idx:])
            file_key = module.replace(".", "/") + ".py" if module else UNKNOWN_FILE
            return file_key, cls
    return raw.replace(".", "/") + ".py", MODULE_CLASS


@dataclass(frozen=True)
class TestCase:
    """One ``<testcase>`` occurrence read from a JUnit XML report."""

    __test__ = False

    classname: str
    name: str
    time_ms: float
    outcome: str
    message: str = ""

    @property
    def id(self) -> str:
        return make_id(self.classname, self.name)


@dataclass
class ReportFile:
    """One parsed JUnit XML file."""

    path: str
    testcases: list[TestCase] = field(default_factory=list)
