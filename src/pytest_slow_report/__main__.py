"""Allow ``python -m pytest_slow_report``."""

from .cli import main

if __name__ == "__main__":
    raise SystemExit(main())
