## pytest-slow-report — pytest slow test report

**2 report(s)** · **21 unique tests** (42 testcases) · total **7,599.0 ms** (7.60 s)
Outcomes: **36 passed** · **4 failed** · **0 error** · **2 skipped**

### Slowest tests (top 5)

| # | Time (ms) | Share | Outcome | Test |
| ---: | ---: | ---: | :---: | --- |
| 1 | 1,900.0 | 25.0% | passed | `tests.test_db::test_full_scan` |
| 2 | 1,180.0 | 15.5% | passed | `tests.test_report::test_render_table` |
| 3 | 910.0 | 12.0% | passed | `tests.test_db.TestQueries::test_slow_query` |
| 4 | 770.0 | 10.1% | passed | `tests.test_db.TestQueries::test_group_by_day` |
| 5 | 700.0 | 9.2% | passed | `tests.test_db::test_migrate` |

### Slowest files

| File | Tests | Total (ms) | Share |
| --- | ---: | ---: | ---: |
| `tests/test_db.py` | 7 | 5,039.0 | 66.3% |
| `tests/test_report.py` | 5 | 1,459.0 | 19.2% |
| `tests/test_api.py` | 9 | 1,101.0 | 14.5% |

### Slowest classes

| Class | Tests | Total (ms) | Share |
| --- | ---: | ---: | ---: |
| `tests/test_db.py::(module)` | 3 | 2,629.0 | 34.6% |
| `tests/test_db.py::TestQueries` | 4 | 2,410.0 | 31.7% |
| `tests/test_report.py::(module)` | 3 | 1,315.0 | 17.3% |
| `tests/test_api.py::(module)` | 6 | 740.0 | 9.7% |
| `tests/test_api.py::TestAuth` | 3 | 361.0 | 4.8% |
| `tests/test_report.py::TestMarkdown` | 2 | 144.0 | 1.9% |

### Baseline comparison

Baseline `examples/baseline.xml` · thresholds **+100.0 ms** and **+20%** · baseline tests 19 · matched 18 · new 3 · removed 1

**Regressions: 3** (exceed both thresholds)

| Test | Baseline (ms) | Current (ms) | Delta (ms) | Delta % |
| --- | ---: | ---: | ---: | ---: |
| `tests.test_report::test_render_table` | 420.0 | 1,180.0 | +760.0 | +181.0% |
| `tests.test_db::test_full_scan` | 1,200.0 | 1,900.0 | +700.0 | +58.3% |
| `tests.test_db.TestQueries::test_group_by_day` | 305.0 | 770.0 | +465.0 | +152.5% |

**Improvements: 1** (at least 100.0 ms faster)

| Test | Baseline (ms) | Current (ms) | Delta (ms) | Delta % |
| --- | ---: | ---: | ---: | ---: |
| `tests.test_db::test_migrate` | 860.0 | 700.0 | -160.0 | -18.6% |

New tests: `tests.test_api::test_metrics_endpoint`, `tests.test_api::test_webhook_retry`, `tests.test_db.TestQueries::test_pagination`

Removed tests: `tests.test_api::test_legacy_webhook`

### Failures (4)

| Report | Test | Outcome | Message |
| --- | --- | --- | --- |
| `examples/current.xml` | `tests.test_api::test_rate_limit` | failed | AssertionError: 429 != 200 |
| `examples/run2.xml` | `tests.test_api::test_rate_limit` | failed | AssertionError: 429 != 200 |
| `examples/run2.xml` | `tests.test_api::test_webhook_retry` | failed | TimeoutError: webhook not delivered within 5s |
| `examples/run2.xml` | `tests.test_report.TestMarkdown::test_tables` | failed | AssertionError: expected 3 rows, got 2 |

### Flaky candidates (2)

| Test | Pass | Fail | Error | Skip | Failed in |
| --- | ---: | ---: | ---: | ---: | --- |
| `tests.test_api::test_webhook_retry` | 1 | 1 | 0 | 0 | `examples/run2.xml` |
| `tests.test_report.TestMarkdown::test_tables` | 1 | 1 | 0 | 0 | `examples/run2.xml` |

---
<sub>pytest-slow-report 0.1.0</sub>
