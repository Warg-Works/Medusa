"""Run the local Medusa checks with build artifacts on the Linux filesystem."""

import argparse
import hashlib
import os
from pathlib import Path
import re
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
SYSTEM_LIBRARIES = Path("/usr/lib64")
SYSROOT = ("Scrt1.o", "crti.o", "crtn.o", "libc.so.6", "libc_nonshared.a", "libgcc_s.so.1")
STAND_INS = ("other_llvm", "refusing")


def run(command, *, cwd=ROOT, env=None):
    subprocess.run(command, cwd=cwd, env=env, check=True)


def container(action, args):
    # Podman cannot relabel the Windows-formatted checkout. Limit what the
    # rootless container can see and write instead of relabeling host files.
    cache = CACHE / "container"
    cache.mkdir(parents=True, exist_ok=True)
    run([
        "podman", "run", "--rm", "--pull=never", "--userns=keep-id",
        "--ulimit", "core=1:1", "--init",
        "--cap-drop=all", "--security-opt=no-new-privileges",
        "--security-opt=label=disable", "--read-only",
        "--mount", f"type=bind,source={ROOT},target=/src,ro",
        "--mount", f"type=bind,source={cache},target=/build",
        "--workdir", "/src",
        "--env", "MEDUSA_BUILD_DIR=/build",
        "--env", "CARGO_HOME=/build/cargo",
        IMAGE, "python3", "tools/dev.py", action, *(["--", *args] if args else []),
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
        raise RuntimeError(f"missing {', '.join(missing)}; see docs/development.md for the Fedora toolchain")

    if sys.platform == "linux" and action in ("test", "cases"):
        import resource

        # A limit of zero still lets Linux start a piped core handler.
        try:
            resource.setrlimit(resource.RLIMIT_CORE, (1, 1))
        except (OSError, ValueError) as error:
            raise RuntimeError(f"cannot set the one-byte core limit: {error}") from error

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
        test(args, out, env)
        return

    if action == "cases":
        cases(args, out, env)
        return

    build(out, env)
    if action == "run":
        work = out / "work"  # the checkout can be read-only, and target/ is made here
        work.mkdir(exist_ok=True)
        run([out / "cargo-target" / "debug" / "medusa", *args], cwd=work, env=env)


def cmake(out, env, *targets):
    run(["cmake", "--preset", "dev"], cwd=ROOT / "native", env=env)
    run(["cmake", "--build", "--preset", "dev", *(["--target", *targets] if targets else [])],
        cwd=ROOT / "native", env=env)


def build(out, env):
    cmake(out, env)
    run(["cargo", "build", "--workspace", "--locked"], env=env)
    lay_out(out, env)


def lay_out(out, env):
    """Link the parts beside medusa as in the release archive, where it looks for them."""
    target = Path(env["CARGO_TARGET_DIR"])
    libraries = out / "native" / "lib"
    parts = {
        "ld.lld": Path(shutil.which("ld.lld", path=env["PATH"])),
        "medusa/libruntime.a": target / "debug" / "libruntime.a",
        "libmedusa_backend.so": libraries / "libmedusa_backend.so",
        "libmedusa_backend_testing.so": libraries / "libmedusa_backend_testing.so",
        **{f"sysroot/x86_64-linux/{name}": SYSTEM_LIBRARIES / name for name in SYSROOT},
        **{f"stand-ins/{name}.so": libraries / f"lib{name}.so" for name in STAND_INS},
    }
    for name, source in parts.items():
        link = target / "lib" / name
        link.parent.mkdir(parents=True, exist_ok=True)
        link.unlink(missing_ok=True)
        link.symlink_to(source)


def cases(ids, out, env):
    """Build the testing installation separately from the ordinary build and run case files."""
    target = out / "case-target"
    case_env = dict(env, CARGO_TARGET_DIR=str(target))
    cmake(out, env, "medusa_backend", "medusa_backend_testing", *STAND_INS)
    run([
        "cargo", "build", "--locked", "-p", "cli", "--features", "cli/testing",
        "-p", "runtime", "-p", "conformance",
    ], env=case_env)
    lay_out(out, case_env)
    words = (sys.executable, "tools/dev.py", "test", "--", "rust")
    command = [target / "debug" / "conformance", "--medusa", target / "debug" / "medusa",
               "--cases", ROOT / "cases"]
    for word in words:
        command.extend(("--test-command", word))
    run([*command, "--", *ids], env=env)


def test(args, out, env):
    """Run all tests or a named selection: native NAME..., rust (CRATE TEST)..., release."""
    cargo = ["cargo", "test", "--locked"]
    match args:
        case []:
            run(["cmake", "--workflow", "--preset", "dev"], cwd=ROOT / "native", env=env)
            run(["cargo", "build", "--package", "runtime", "--locked"], env=env)
            lay_out(out, env)
            run([*cargo, "--workspace", "--features", "cli/testing"], env=env)
            test(["release"], out, env)
            cases([], out, env)
        case ["native", first, *more]:
            names = [first, *more]
            cmake(out, env, *(f"{name}_test" for name in names))
            selection = "|".join(re.escape(name) for name in names)
            run(["ctest", "--preset", "dev", "--tests-regex", f"^({selection})$"],
                cwd=ROOT / "native", env=env)
        case ["rust", *pairs] if pairs and len(pairs) % 2 == 0:
            if "cli" in pairs[::2]:
                cmake(out, env, "medusa_backend", "medusa_backend_testing", *STAND_INS)
                run(["cargo", "build", "--package", "runtime", "--locked"], env=env)
                lay_out(out, env)
            for crate, name in zip(pairs[::2], pairs[1::2], strict=True):
                features = ["--features", "testing"] if crate == "cli" else []
                run([*cargo, "--package", crate, *features, "--test", name], env=env)
        case ["release"]:
            build(out, env)
            run([sys.executable, "tools/release_build_test.py", out], env=env)
        case _:
            raise RuntimeError("test takes: native NAME [NAME...], rust (CRATE TEST)... or release")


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
        description=__doc__,
        epilog="Pass arguments to Medusa with run -- <arguments>. Select one test with "
               "test -- native NAME, test -- rust CRATE TEST or test -- release. "
               "Select conformance cases with cases -- ID [ID...].",
    )
    parser.add_argument(
        "action", choices=("build", "run", "lint", "test", "cases", "accessibility", "audit"),
    )
    arguments = sys.argv[1:]
    separator = arguments.index("--") if "--" in arguments else len(arguments)
    options = parser.parse_args(arguments[:separator])
    forwarded = arguments[separator + 1:]
    if separator != len(arguments) and options.action not in ("run", "test", "cases"):
        parser.error("only run, test and cases accept arguments, after --")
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
