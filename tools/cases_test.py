"""Check the cases that exist as files through the one entry point, tools/dev.py cases."""

# @spec FR-1, FR-35, NFR-2

from pathlib import Path
import re
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
EXPECTED = ["ABI01", "ABI02", "CLI16", "SYN01", "SYN02", "SYN06", "SYN10", "SYN11"]


def cases(*ids):
    result = subprocess.run(
        [sys.executable, "tools/dev.py", "cases", *(["--", *ids] if ids else [])],
        cwd=ROOT, capture_output=True, text=True,
    )
    if result.returncode:
        print(result.stdout, result.stderr, sep="\n", file=sys.stderr)
    return result


def results(output):
    return re.findall(r"^([A-Z]+\d+) (passed|failed|skipped)", output, re.M)


# Every folder is a case of the specification.
listed = set(re.findall(r'<a id="(\w+)">', (ROOT / "docs/specification/cases.md").read_text("utf-8")))
folders = sorted(folder.name for folder in (ROOT / "cases").iterdir())
unknown = [name for name in folders if name.lower() not in listed]
if unknown:
    sys.exit(f"{unknown} are no cases of the specification")

one = cases("SYN02")
if one.returncode or results(one.stdout) != [("SYN02", "passed")]:
    sys.exit("One case does not run by its name")

everything = cases()
found = results(everything.stdout)
if everything.returncode or [name for name, _ in found] != folders:
    sys.exit(f"Not every case ran: {found}")
missing = [name for name in EXPECTED if (name, "passed") not in found]
if missing:
    sys.exit(f"{missing} did not pass")

wrong = cases("SYN77")
if wrong.returncode != 2 or "SYN77" not in wrong.stderr:
    sys.exit(f"An unknown case gave the status {wrong.returncode}")
print(f"{len(found)} cases passed.")
