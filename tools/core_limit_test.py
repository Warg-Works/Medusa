"""Check that test programs inherit a core limit of one byte, without aborting any program."""

# Linux starts a piped core handler even at a limit of zero, but not at one byte.
# Stand-ins replace Podman and the toolchain, so nothing is compiled, tested or aborted.

import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
IMAGE = "localhost/medusa-dev:fedora45"
TOOLCHAIN = ("rustup", "cargo", "clang", "clang++", "ld.lld", "cmake", "ninja", "ctest")
ONE_BYTE = [1, 1]
STAND_IN = """#!{python} -IS
import json, resource, sys
with open({log!r}, "a", encoding="utf-8") as log:
    print(json.dumps([sys.argv[0].rpartition("/")[2], sys.argv[1:],
                      resource.getrlimit(resource.RLIMIT_CORE)]), file=log)
"""


class CoreLimit(unittest.TestCase):
    """Runs tools/dev.py with stand-ins that record their arguments and the limit they inherit."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name)
        self.bin = self.home / "bin"
        self.bin.mkdir()
        self.build = self.home / "build"
        self.log = self.home / "log"

    def stand_in(self, path):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(STAND_IN.format(python=sys.executable, log=str(self.log)), "utf-8")
        path.chmod(0o755)

    def toolchain(self):
        for name in TOOLCHAIN:
            self.stand_in(self.bin / name)
        self.stand_in(self.build / "case-target" / "debug" / "conformance")

    def dev(self, *args, hard=None, **env):
        """Start from a soft limit of zero, which looks safe and is not."""
        if hard is None:
            hard = resource.getrlimit(resource.RLIMIT_CORE)[1]
        self.log.write_text("", "utf-8")
        result = subprocess.run(
            [sys.executable, "tools/dev.py", *args],
            cwd=ROOT,
            # The real tools are not on this PATH, so a stand-in can never be missed.
            env={"HOME": str(self.home), "CARGO_HOME": str(self.home / "cargo"),
                 "PATH": str(self.bin), **env},
            capture_output=True,
            text=True,
            timeout=60,
            preexec_fn=lambda: resource.setrlimit(resource.RLIMIT_CORE, (0, hard)),
        )
        return result, [json.loads(line) for line in self.log.read_text("utf-8").splitlines()]

    def test_podman_gives_the_container_one_byte_and_an_init_process(self):
        self.stand_in(self.bin / "podman")
        for args in (["test"], ["cases", "--", "SYN02"]):
            with self.subTest(args):
                result, seen = self.dev(*args)
                self.assertEqual(result.returncode, 0, result.stderr)
                launches = [argv for name, argv, _ in seen if name == "podman" and argv[0] == "run"]
                self.assertEqual(len(launches), 1, seen)
                # What stands after the image goes to the program and not to Podman.
                options = launches[0][:launches[0].index(IMAGE)]
                self.assertIn("--init", options)
                self.assertEqual(options.count("--ulimit"), 1, options)
                self.assertEqual(options[options.index("--ulimit") + 1], "core=1:1")

    def test_native_test_programs_inherit_one_byte(self):
        self.toolchain()
        for args, runner, start in (
            (["test", "--", "native", "versions"], "ctest", ["--preset"]),
            (["test", "--", "rust", "report", "unplaced"], "cargo", ["test"]),
            (["cases", "--", "SYN02"], "conformance", ["--medusa"]),
        ):
            with self.subTest(args):
                result, seen = self.dev(*args, MEDUSA_BUILD_DIR=str(self.build))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(self.limits(seen, runner, start), [ONE_BYTE], seen)

    def test_all_native_tests_inherit_one_byte(self):
        self.toolchain()
        # This run fails after the suites: the stand-ins leave no build for release_build_test.py.
        _, seen = self.dev("test", MEDUSA_BUILD_DIR=str(self.build))
        self.assertEqual(self.limits(seen, "cmake", ["--workflow"]), [ONE_BYTE], seen)
        self.assertEqual(self.limits(seen, "cargo", ["test"]), [ONE_BYTE], seen)

    def test_no_test_starts_when_the_limit_cannot_be_installed(self):
        self.toolchain()
        # Without privileges a hard limit of zero can never be raised to one byte.
        for args in (["test"], ["test", "--", "native", "versions"],
                     ["test", "--", "rust", "report", "unplaced"], ["cases", "--", "SYN02"]):
            with self.subTest(args):
                result, seen = self.dev(*args, hard=0, MEDUSA_BUILD_DIR=str(self.build))
                started = [argv for name, argv, _ in seen if name in ("ctest", "conformance")
                           or argv[:1] in (["test"], ["--workflow"])]
                self.assertEqual(started, [])
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertRegex(result.stderr, r"\AMedusa development: .*\bcore\b.*\n\Z")

    @staticmethod
    def limits(seen, program, start):
        return [limit for name, argv, limit in seen
                if name == program and argv[:len(start)] == start]


if __name__ == "__main__":
    unittest.main()
