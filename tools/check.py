"""Run the compiler, case runner, startup, and style-board checks from one command."""

from pathlib import Path
import subprocess
import sys


def main():
    root = Path(__file__).resolve().parents[1]
    for label, script, *args in (
        ("Test child core limits", "tools/core_limit_test.py"),
        ("Native and Rust tests, including the ordinary build", "tools/dev.py", "test"),
        ("Case selection and installed test build", "tools/cases_test.py"),
        ("Headless startup", "tools/startup_test.py"),
        ("Style-board accessibility", "tools/dev.py", "accessibility"),
    ):
        print(f"== {label} ==", flush=True)
        result = subprocess.run([sys.executable, script, *args], cwd=root)
        if result.returncode:
            return result.returncode if result.returncode > 0 else 128 - result.returncode
    return 0


if __name__ == "__main__":
    sys.exit(main())
