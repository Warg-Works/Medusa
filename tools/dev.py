"""Run the local Medusa checks with build artifacts on the Linux filesystem."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
CACHE = (
    Path.home()
    / ".cache"
    / "medusa-build"
    / hashlib.sha256(os.fsencode(ROOT)).hexdigest()[:12]
)
IMAGE = "localhost/medusa-dev:fedora45"
WEB = ROOT / "tools" / "accessibility"


def run(command, *, cwd=ROOT, env=None):
    subprocess.run(command, cwd=cwd, env=env, check=True)


def container(action, args):
    # Podman cannot relabel the Windows-formatted checkout. Limit what the
    # rootless container can see and write instead of relabeling host files.
    cache = CACHE / "container"
    cache.mkdir(parents=True, exist_ok=True)
    run([
        "podman", "run", "--rm", "--pull=never", "--userns=keep-id",
        "--cap-drop=all", "--security-opt=no-new-privileges",
        "--security-opt=label=disable", "--read-only",
        "--mount", f"type=bind,source={ROOT},target=/src,ro",
        "--mount", f"type=bind,source={cache},target=/build",
        "--workdir", "/src",
        "--env", "MEDUSA_BUILD_DIR=/build",
        "--env", "CARGO_HOME=/build/cargo",
        IMAGE, "python3", "tools/dev.py", action, *(["--", *args] if action == "run" else []),
    ])


def native(action, args):
    env = os.environ.copy()
    # rustup-init may have installed tools without editing the shell profile.
    rust_bin = Path(env.get("CARGO_HOME", Path.home() / ".cargo")) / "bin"
    env["PATH"] = os.pathsep.join((str(rust_bin), env.get("PATH", os.defpath)))
    tools = ["rustup", "cargo", "clang", "clang++", "ld.lld", "cmake", "ninja"]
    missing = [tool for tool in tools if not shutil.which(tool, path=env["PATH"])]
    if missing:
        if not os.environ.get("MEDUSA_BUILD_DIR") and shutil.which("podman") and subprocess.run(
            ["podman", "image", "exists", IMAGE], cwd=ROOT
        ).returncode == 0:
            container(action, args)
            return
        raise RuntimeError(f"missing {', '.join(missing)}; see README.md for the Fedora toolchain")

    out = Path(env.get("MEDUSA_BUILD_DIR", CACHE / "host")).resolve()
    if out.is_relative_to(ROOT):
        raise RuntimeError("the build directory must be outside the checkout (D-12)")
    out.mkdir(parents=True, exist_ok=True)
    env.update(MEDUSA_BUILD_DIR=str(out), CARGO_TARGET_DIR=str(out / "cargo-target"))
    if action == "lint":
        run(["cargo", "fmt", "--all", "--", "--check"], env=env)
        run(["cargo", "clippy", "--workspace", "--all-targets", "--locked", "--",
             "-D", "warnings"], env=env)
        return

    if action == "test":
        run(["cmake", "--workflow", "--preset", "dev"], cwd=ROOT / "native", env=env)
        run(["cargo", "test", "--workspace", "--locked"], env=env)
        return

    run(["cmake", "--preset", "dev"], cwd=ROOT / "native", env=env)
    run(["cmake", "--build", "--preset", "dev"], cwd=ROOT / "native", env=env)
    run(["cargo", "build", "--workspace", "--locked"], env=env)
    if action == "run":
        run([out / "cargo-target" / "debug" / "medusa", *args], env=env)


def web(action):
    deps = CACHE / "accessibility"
    deps.mkdir(parents=True, exist_ok=True)
    for name in ("package.json", "package-lock.json"):
        shutil.copyfile(WEB / name, deps / name)
    npm = ["npm", "--prefix", str(deps)]
    if action == "audit":
        run([*npm, "audit", "--package-lock-only", "--audit-level=low"])
        return
    run([*npm, "ci", "--ignore-scripts", "--no-audit", "--no-fund"])
    run(["node", WEB / "style-guide.test.cjs", deps])


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, epilog="Pass arguments to Medusa with run -- <arguments>."
    )
    parser.add_argument("action", choices=("build", "run", "lint", "test", "accessibility", "audit"))
    arguments = sys.argv[1:]
    separator = arguments.index("--") if "--" in arguments else len(arguments)
    options = parser.parse_args(arguments[:separator])
    forwarded = arguments[separator + 1:]
    if separator != len(arguments) and options.action != "run":
        parser.error("only run accepts arguments, after --")
    try:
        if options.action in ("accessibility", "audit"):
            web(options.action)
        else:
            native(options.action, forwarded)
    except subprocess.CalledProcessError as error:
        return error.returncode if error.returncode >= 0 else 128 - error.returncode
    except (OSError, RuntimeError) as error:
        print(f"Medusa development: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
