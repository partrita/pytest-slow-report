from __future__ import annotations

import pytest

from pytest_slow_report.model import make_id, split_classname


@pytest.mark.parametrize(
    ("classname", "expected"),
    [
        ("tests.test_api", ("tests/test_api.py", "(module)")),
        ("tests.test_api.TestAuth", ("tests/test_api.py", "TestAuth")),
        ("tests.test_api.TestAuth.TestInner", ("tests/test_api.py", "TestAuth.TestInner")),
        ("tests.unit.test_math", ("tests/unit/test_math.py", "(module)")),
        ("tests.unit.test_math.TestCalc", ("tests/unit/test_math.py", "TestCalc")),
        ("test_top_level", ("test_top_level.py", "(module)")),
        ("TestAuth", ("(unknown)", "TestAuth")),
        ("", ("(unknown)", "(module)")),
        ("   ", ("(unknown)", "(module)")),
        ("tests/test_api.py", ("tests/test_api.py", "(module)")),
        ("tests/test_api.py::TestAuth", ("tests/test_api.py::TestAuth", "(module)")),
        ("  tests.test_api  ", ("tests/test_api.py", "(module)")),
    ],
)
def test_split_classname(classname, expected):
    assert split_classname(classname) == expected


def test_make_id():
    assert make_id("tests.test_api", "test_health") == "tests.test_api::test_health"
