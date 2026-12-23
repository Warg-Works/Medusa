"""Check that the approved headless launch builds and reports Medusa's version."""

from pathlib import Path
import subprocess
import sys
import tomllib


ROOT = Path(__file__).resolve().parents[1]
manifest = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
expected = "medusa " + manifest["workspace"]["package"]["version"]
result = subprocess.run(
    [sys.executable, "tools/dev.py", "run", "--", "--version"],
    cwd=ROOT,
    stdout=subprocess.PIPE,
    text=True,
)
print(result.stdout, end="")
if result.returncode or result.stdout.splitlines()[-1:] != [expected]:
    sys.exit(f"Startup: expected {expected!r} after a successful build.")
