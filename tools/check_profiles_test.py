"""Run the profile tests and the six named gate 2 checker cases together."""

# @spec FR-1, FR-3, FR-4, FR-54, NFR-2

from pathlib import Path
import re
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
DEV = [sys.executable, "tools/dev.py"]
CASES = ["TYP01", "TYP02", "TYP06", "NUM01", "NUM04", "CLI12"]


def main():
    profiles = subprocess.run(
        [*DEV, "test", "--", "rust", "cli", "check_profiles"], cwd=ROOT
    )
    cases = subprocess.run(
        [*DEV, "cases", "--", *CASES], cwd=ROOT, stdout=subprocess.PIPE, text=True
    )
    print(cases.stdout, end="")
    passed = re.findall(r"^([A-Z]+[0-9]+) passed$", cases.stdout, re.MULTILINE)
    if cases.returncode or sorted(passed) != sorted(CASES):
        sys.exit(f"Expected all six gate 2 cases to pass by name, got {passed}")
    return profiles.returncode


if __name__ == "__main__":
    sys.exit(main())
