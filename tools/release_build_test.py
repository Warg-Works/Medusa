"""Check that the ordinary build contains no planted faults. Takes the build folder."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile


FAULTS = (b"MEDUSA_TEST_FAULT", b"drop-guard", b"detach-access", b"abort-in", b"abi-version")

target = Path(sys.argv[1]) / "cargo-target"
medusa = target / "debug" / "medusa"
native = target / "lib" / "libmedusa_backend.so"
testing = target / "lib" / "libmedusa_backend_testing.so"

for path in (medusa, native):
    content = path.read_bytes()
    found = [name.decode() for name in (*FAULTS, testing.name.encode()) if name in content]
    if found:
        sys.exit(f"{path} contains {', '.join(found)}")
# The search has to find the names where they belong, or it proves nothing.
if b"MEDUSA_TEST_FAULT" not in testing.read_bytes():
    sys.exit(f"{testing} does not contain MEDUSA_TEST_FAULT")

for fault in ("drop-guard:pick#0/g0", "detach-access:pick#0/a0", "abort-in:pick#0", "abi-version:7"):
    with tempfile.TemporaryDirectory(dir=target) as folder:
        result = subprocess.run(
            [medusa, "run", "--thin", "1"],
            cwd=folder,
            env={**os.environ, "MEDUSA_TEST_FAULT": fault},
            capture_output=True,
            text=True,
        )
    if (result.returncode, result.stdout, result.stderr) != (42, "picked\n", ""):
        sys.exit(f"{fault} changed the ordinary build: {result}")
print("The ordinary build contains no planted faults.")
