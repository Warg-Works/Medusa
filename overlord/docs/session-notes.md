# Session Notes

What the next session needs and no other record says. Keep it under a page: delete what is no longer true.

## Rules from the user

- The project stays in this folder on the Windows-formatted drive. Development happens on Linux only. Build output goes to the Linux file system (D-12).
- Safety and correctness first, clear error messages second. Nothing is cut from the first release.
- The biggest worries are the Rust/C++ link and the ownership checker: prove both early.

## Working on this project

- docs/specification.md is made from draft 0.7.5. The chapters in docs/specification/ keep its clause numbers and case IDs. R01 is FR-1, and so on.
- A Windows 11 virtual machine exists. Ask for its name and access when the cross-build module starts.
- Rust, Clang, CMake, Ninja, LLVM/MLIR and DXC are not installed yet. Fedora 45 has LLVM and MLIR 23.1.8.
- `docs/style-guide-original.png` is the user's own picture, renamed with their consent. It is binding for the website: take colors, shapes and states over exactly, add only what it does not show, and list the additions for them.
- Measured in that picture, light / dark: background #FFFFFF / #101D30, surface #F0F5FA / #172942, text #172942 / #F1FBFF, muted text #415873 / #B3C9DE, action #205C97 / #9CD9FB with text #FFFFFF / #101D30, pointed at #174C80 / #C2E8FF (label underlined), pressed #123A63 / #79BDE9 with an inner line in the background color, focus ring 3 px #0E508D / #F1FBFF at 2 px distance, border #607D9A / #86A5C3, error #A3233A / #FFA9AE, success #00624D / #83E0C1, warning #814600 / #FFD18D. Selected page in the navigation: #DEEEFC with a 3 px bar in the action color, dark value missing. Code: keywords in the action color, strings in the success color. Controls 40 px high. Typefaces look like Segoe UI and Consolas, which are not on Linux and may not be shipped.
- The reference GPU also drives the display, so the driver stops kernels after some seconds.

## Open questions

## Design review notes

- At 2.6 show both previews and name the additions in `docs/style-guide.md` §12. Dark current page is #203F60. The board uses B.1 because native counter examples belong to H. Both local fallback fonts are installed here. Serve `docs/style-guide.html` over HTTP from the project root; render at 1280×946 and 400×1970. Run `work.py style` after changing token tables and before rendering. The board is not the site.
- A fresh reader's 8 faults in the last corrections are worked in (specification-reviews.md). The user approved the design on 2026-12-23, with Q-1, Q-11 and Q-12 as proposed. A message of the user's assistant is no approval.
- For the model of M19: the worker takes an operation from the queue before it calls the driver, and a removal then misses. Two operations on one device are needed to find an early release after a quarantine.

## From 2026-12-23, after the design approval

- The user set all approvals but step 5 to auto, and merges into `dev` too. Do not wait for them at plans, modules, decisions or merges into `dev`: take the recommended option, note it, go on. Anything that goes into `main` needs their own yes, also the setup commit that step 2.7 wants there.
- So `dev` was made from `main` before the setup, and holds the design. Setup and modules are committed there. Nothing was pushed, and a push was not agreed to.
- Who runs which section was already asked and answered (assignments.md): do not ask again in 2.7.
- Name each Cargo package like its folder (`report`, `syntax`, ...): the layers in graph.md and `<crate>::<name>` in the case files use these names.

## Setup, 2.7

- `opencode` is the current harness. Setup uses Rust 1.100.0 and the Fedora 45 SDK. Chose the rootless Fedora Podman image because host packages require credentials and the image can use the same SDK without a host install. `tools/dev.py` falls back to the local image when host build executables are missing. Podman mounts the NTFS checkout read-only; artifacts live in the Linux cache of D-12. No push or change to `main`.
- The automatic WCAG test currently covers the style board in four theme/width states. Wire it to the running site and editor when those modules land; the board is not release evidence.
- Fedora's MLIR 23.1.8 uses shared LLVM. Link the `MLIR` and `LLVM` CMake targets consistently; mixing in `LLVMCore` registered some command-line options twice and aborted the native test. Setup exercises both SDK libraries independently of Rust. M1 still owns the Rust/C++ boundary and lowering.

## M1, planned on 2026-12-23

- The plan is in `overlord/docs/modules/M1.md` (4 features, 15 tasks, full path), with D-26 and D-27 in the specification. Both were decided on auto. `--thin` exists only until M5.
- The planner writes all failing tests of M1 before any code. Written so far, but never compiled or run: `native/tests/support.h`, `header_c11.c`, `versions_test.cpp`, `compile_test.cpp`, `refusals_test.cpp`. No red is recorded for any task.
- Still to write: `native/tests/guards_test.cpp` and the eleven tests of M1.2 to M1.4. Cases meant for the guards test: guard then access, two guards in a row, access on the failure edge, access before its guard in the same block, guard on only one of two joining paths, a copy of one guard on both paths, two copies of an access under different guards, access in a loop before a guard of the same loop, a guard whose two targets are one block, an unreachable block before the access, a guard in the caller only, and the four operations that carry an ID (guard, load, store, call).
- The native tests are not in CMake yet. Planned: `native/tests/CMakeLists.txt` with one target for each test, linked to `medusa_backend` and LLVM, and `header_c11.c` in the target of `versions_test`.
- `tools/dev.py test` takes no arguments yet. Planned: `test -- native <name>` and `test -- rust <crate> <test>`, also through the container, so that one missing part does not stop the other tests. It also has to put the files into the layout of M1.md.
- The checkout is read-only in the container and Cargo runs with `--locked`, so a new crate or dependency needs its `Cargo.lock` written in another way first.
- The trial that the plan rests on is in `/tmp/opencode/spike/src` (dialect, lowering, runtime, link line in `go.sh`). It is not part of the project and may be gone. Its results are in M1.md.

## M1, tests written on 2026-12-23

- This replaces "Still to write", "not in CMake yet" and "takes no arguments yet" above: all 15 tests, `native/tests/CMakeLists.txt` and the choice of one test in `tools/dev.py` are there. Each task has its red.
- The tests were tried against a throwaway implementation in `/tmp/opencode/proof`, outside of the project, and passed. That found five mistakes in them, a missing guard case, and an attribute name that TableGen cannot take. The implementation is quick and careless: do not copy it. It may be gone.
- The crates `report`, `plan`, `backend` and `runtime` exist with a manifest and an empty `lib.rs`. `Cargo.lock` already has `serde_json` (used by `backend` and by tests) and the paths between the crates, so M1 needs no new lock. For another dependency run `cargo generate-lockfile` in the image on a writable copy and copy the lock back.
- `python3 tools/dev.py lint` fails until the tests of all crates compile. For one crate run Clippy on it alone.
- `overlord_check` with an `id` is refused in OpenCode: it asks for the edit permission on `overlord/docs/checks/M1.md`, and the plugin `overlord-guard` denies every edit there. `python3 overlord/tooling/work.py check --id=... --kind=behavior --command=... --file=...` from a shell works and records the same.

## M1.1, native compilation

- The production and testing libraries share `medusa_backend_objects`. Both are identical until M1.4 links fault hooks into the testing library only.
- Serialize evidence before running LLVM optimization: `llvm::json::Value` constructed from `StringRef` borrows strings from functions and metadata that optimization can remove.
- M1.1 uses `tools/dev.py test -- native versions compile refusals guards` as one feature check. The check tool refuses an inline shell loop.

## M1.3.4, copied-executable fixture

- M1.1 and M1.2 are gated. Runtime, `build` and `run` passed and are committed through M1.3.3. `tools/dev.py lint` passed. The native runtime version is now an external `i8` constant with a retained object relocation, matching Rust's `u8` symbol.
- M1.3.4 check `9131c339bf26` failed before the CLI ran: `support/mod.rs:125` got `ETXTBSY` spawning a copied executable. The linker and native-refusal cases failed in three parallel runs. The same test binary and all seven assertions passed in the same Podman image with `RUST_TEST_THREADS=1` supplied via `podman run --env`. The likely cause is an open destination from a fixture copy that a concurrently forked child briefly inherits. Review this through `work.py dispute --id M1.3.4`; no test was edited.

## M1.3.4, dispute decided

- The test was wrong in its fixture only. `Installation::new` now makes a hard link of `medusa`, so ETXTBSY cannot come up. In a scratch copy 40 parallel runs passed; check `aed400c368c7` passed in the project with the default threads. This also covers `abi01.rs`. In new fixtures never write or copy an executable that the same test process then starts.

## M1, implementation ready for validation

- M1.3.4 passed again with all seven tests in parallel. M1.3 and M1.4 are gated. `python3 tools/dev.py test` passed (`df0fbc77ada7`): native and Rust suites, plus a scan and run of the ordinary build with each fault setting. It is feature evidence, not the final M1 check.
- The CLI's `testing` feature forwards to `backend/testing`; only that child selects the testing library and varies the request ABI. Both native libraries share the pipeline objects. The `hooks.cpp` translation unit is built separately: the ordinary library links hidden no-ops, while the testing one can alter the fixed fixture before evidence collection or abort after progress is flushed.
- The next step is the independent M1 bug hunt (3.6-hunt, opencode `openai/gpt-6.2-sol`, effort `max`). No push or merge; `main` is untouched.

## M1, first bug hunt

- Fix the concurrent `run` failure now, rather than defer it: correctness comes first. The independent hunt and the follow-up check both observed one invocation executing the other's fixed program in a shared working directory, in both profiles. The shared `target/<profile>/x86_64-linux/thin` pathname changes between publication and spawn.
- Plan `F Fix: Each concurrent run executes its own build`, with a separate CLI regression test that distinguishes both programs by exit status in one working directory. Preserve the atomic public output, cleanup, and previous output after a failed build. No lock-file or cache work is needed. The other findings are Backlog items in `overlord/docs/reviews/M1.md`.
- `work.py affected --since a63fe3c06020` found the Rust workspace, native tests, and `tools/startup_test.py`. The startup script passed on the code the hunt saw. Include startup together with the suite in the final M1 check after the fix and documentation; do not reuse the prior feature receipt.

## Missed so far

- Concurrent run-after-publish: a shared output name can change between publishing and starting a program. Sequential CLI tests did not show it.

## M1.5, fix of the concurrent run, planned

- Task M1.5.1 has its red (`4afa4c2099ed`): both cases of `crates/cli/tests/overlap.rs` start another build's program. The way to repair it is in `M1.md` under M1.5: open the linked file before the rename, start it through `/proc/self/fd/<number>`.
- Tried in a scratch copy, since removed: with that repair `overlap` passed nine times in a row, and `run`, `build` and `refusals` passed once. No code of the project was changed.
- `work.py check` wants the script that it runs (`tools/dev.py`) in `--file` as well.
- After the gate of M1.5: a second hunt or module check as `resume` says, with `tools/startup_test.py` and the whole suite.

## M1.5, concurrent run fixed

- `backend::build` now opens the staged executable before the atomic rename. `medusa run` executes that file by descriptor on Linux; it keeps the published path for `argv[0]` and diagnostics. No additional artifact is left behind.
- M1.5.1 (`1c79da8e551f`) and M1.5 (`28488049d4ad`) passed. Lint, affected Rust tests, and the ordinary-build check passed. The regression test is unchanged. Next is the second independent M1 hunt, then the final module check with startup. Nothing was pushed or merged.

## M1.5, follow-up hunt passed

- Under auto approval, kept the descriptor-based fix. The independent hunt saw 120 concurrent runs execute the correct file in both profiles, and the overlap test caught a regression to using the shared path. Backlog findings are test gaps or rare cases; the independently repeated probes confirmed that failed publication preserves the destination and removes staging. No code or tests changed.
- Next is M1 documentation (`3.6-docs`, OpenCode Sonnet medium), then a fresh M1 check on the final code. The affected list at `a63fe3c06020` adds headless startup (`tools/startup_test.py`) to the Rust and native compiler tests. `python3 overlord/tooling/pipeline.py --ci` is an existing single command that forces both, if using the full configured pipeline. The hunt evidence does not count for the gate. Nothing was pushed or merged.

## M1, documentation

- Written: a "Try the built-in program" section in `README.md` (commands, results, exit statuses, where the program lands) and the changed test commands. Interfaces stay described in `docs/specification/contracts.md` and the doc comments; no code was touched, so no new hunt is due. `report::summary_json` has no doc comment: add one with the next change of that file.
- Run while writing: `dev.py run` with indexes 1, -1, 3, -4, `build`, `--version`, and `dev.py test -- rust report unplaced`, `native versions`, `release`. All gave what the README says. This is not the module check.

## M1, module check and gate

- Final check `2bd5a3d33b20` passed on Linux and M1 is gated. `tools/check.py` runs the native and Rust suites (including the ordinary-build fault check), the standalone headless startup script, and the affected style-board checks in one command. The affected Python scripts are standalone checks, not pytest cases.
- The only changes to compiler source after the follow-up hunt are traceability comments for FR-35 and NFR-2; no behavior changed. M1 is headless. Next: independent M1 review (`3.6-review`, OpenCode Opus high). Nothing was pushed or merged.

## M1, review passed

- An independent agent found no serious defect; each finding was confirmed again and is in the Backlog (`overlord/docs/reviews/M1.md`). No code or tests changed, so no new hunt is due.
- The one unrecorded deviation is now D-28, decided on auto: `backend::build` is the only call from plan to program. Section 7 of the specification and `M1.md` are corrected. `gate --verify` reports no problems.
- Tell the user at 3.7: D-26 to D-28 were decided on auto, and the Backlog items they would meet first are `medusa build main.med` saying only `Invalid argument`, no `--help`, and a `.thin-*` folder left behind by an interrupted build.
- Next is 3.7: sign M1 off (auto), then its merge into `dev`. A push was not agreed to, so merge locally. `main` needs the user's own yes.

## M1 signoff and pause before M2

- Rechecked M1 after the reviewed specification update: `3f9b49b98c07` passed the compiler suite, ordinary-build fault check, headless startup, and style-board checks. With module approval set to auto, signed off as `v0.1.0-1`; M1 stays listed for user review.
- Latest instruction: merge the signed-off module into `dev` under the auto policy. At a milestone's last module, also do its tidy-up before handing over; any merge into `main` still requires explicit approval for that merge. Pause after M1's merge before any M2 work so the user can update Overlord to v0.14.2.

## M2, planned, tests written

- The plan is in `M2.md` and the roadmap: 5 features, 17 tasks, full path, no UI step (only messages on the command line). Decided on auto: D-29 (own flat lossless tree), D-30 (formatter prints from the tree), D-31 (one layout, new clause 1.N3, answers Q-2). The grammar, 1.1, 1.2.3, 1.11, 1.12, 11.2 and the formats were made exact where they were open. The specification changed after its second reader read it, and `work.py spec` suggests to let them read larger changes again. That was not done.
- All 17 test files exist, with the cases in `cases/`. Recorded as red: M2.1.1 (`44f11815dd5e`) and M2.1.2 (`deec4e5bb712`). The other 15 have no recorded red yet, from M2.2.1 on.
- Command for a red: `python3 overlord/tooling/work.py check --kind=behavior --id=M2.2.1 --command=python3 --command=tools/dev.py --command=test --command=-- --command=rust --command=syntax --command=characters --file=tools/dev.py --file=Cargo.toml --file=Cargo.lock --file=crates/syntax/tests/characters.rs --file=crates/syntax/tests/support`. The formatter tests also use `crates/syntax/tests/formatting`, M2.5.1 is `rust conformance runner`, and M2.5.2 is `python3 tools/cases_test.py`.
- The tests of `syntax` fail for now because the package is not in the workspace. `crates/syntax` and `crates/conformance` have only a `Cargo.toml` and tests. The builder adds both to `Cargo.toml` and `Cargo.lock`.
- Every Rust test of M2 passed against a throwaway implementation in `/tmp/opencode/m2` (may be gone, and is no model for the code), and so did the five SYN cases through its runner. Not tried: `tools/cases_test.py`, and the cases ABI01, ABI02 and CLI16 through `test = "cli::..."`, because `tools/dev.py cases` does not exist yet.
- Nothing of M2 was pushed. `dev` on this computer is one commit ahead of `origin/dev` (`e5da588`).

## M2, every red recorded

- All 17 tasks of M2 have their red. The last one is M2.5.2 (`8dcb5cd5b183`). `gate --verify` reports no problems. The test files are the same as those that passed against the throwaway implementation; none was changed.
- The reds of `syntax` and `conformance` say only that the package is not in the workspace, because neither has a source file yet. Those of `cli` fail on the missing commands `check` and `fmt`, and `tools/cases_test.py` on the missing action `cases`.
- Still not tried against any implementation: `tools/cases_test.py`, and the cases ABI01, ABI02 and CLI16 through `test = "cli::..."`. If one of them turns out wrong, use `dispute` and leave the test alone.
- Next is the code from M2.1.1 on (`3.4-code`, OpenCode `openai/gpt-6.2-sol`, effort `xhigh`). `crates/syntax` and `crates/conformance` join `Cargo.toml` and `Cargo.lock` with their first source file. Nothing was pushed.

## M2.1 and M2.2.1, report and first lossless syntax

- M2.1 is gated (`3ba9877626f9`), including the existing backend and CLI regressions. M2.2.1 is gated (`e17fed857387`): all 12 character tests passed with those regressions. The native OpenCode check and gate tools worked here.
- `syntax` is in the Cargo workspace; its only production dependency is `report`. `lex.rs` keeps original byte ranges; `parse.rs` builds node intervals over those tokens; `tree.rs` lays nodes out in preorder with a skip index, not nested owning nodes. The parser only implements the productions needed so far. M2.2.2 owns raw/escaped/interpolated strings; M2.2.3 owns bracket recovery, deeper layout rules and comments.
- Kept the approved by-value `Diagnostic` and `Failure` interfaces (an explicit contract over shorter source). Adding spans crossed Clippy's large-error threshold; narrowly scoped expectations in the affected modules keep the API intact. `cargo fmt` and Clippy passed for the affected libraries and binary. No tests changed and nothing was pushed.

## M2.2.2, string test dispute

- Before writing the string implementation, filed a dispute in `overlord/docs/reviews/M2.md`. Section 1.11 gives no digit limit for a valid Unicode scalar escape, but `strings.rs` rejects `\u{0000041}`. The test also marks only four bytes of `\u{4g}`, stopping before `g`, although the module plan says to mark the escape. Let the independent reviewer resolve the contract before any implementation or test changes.

## M2.2.2, dispute decided

- The test was wrong in two rows and is changed (`overlord/docs/reviews/M2.md`): `\u{0000041}` is valid, because 1.11 sets no limit on digits, and `\u{4g}` is marked whole. Section 1.11 and the M1008 row in `M2.md` now say both.
- New rows: `\u{100000041}` (the value passes 32 bits and must not wrap to U+0041) and `\u{41` without a `}`. No implementation has run against the changed rows yet.
- The new red is `b7d60966f82f`, a real one: 8 of 10 tests fail on missing strings, no longer on the missing package. No code of M2.2.2 exists. Nothing was pushed.

## M2.2.2–M2.2.4, strings, layout and expressions built

- M2.2.2 (`a18e202d25d8`), M2.2.3 (`36b5465eb106`) and M2.2.4 (`3e12eed5a5c5`) passed and were gated. The last check ran 46 tests across `expressions`, `lines`, `strings` and `characters`. Syntax formatting and library Clippy passed. The revised Unicode tests passed unchanged.
- `layout.rs` indexes physical indentation and balanced delimiter mates before parsing, and reports tabs and unmatched/mismatched brackets. `parse/expression.rs` handles precedence, closures, generators, launches and bracket items; it keeps repetitions flat except for the right-associative power and conditional nodes. M2.2.5 must extend declarations, parameter/type contexts and name rules; M2.2.7 still owns broad malformed-input recovery, including resuming after unbalanced multi-line constructs. No tests changed during this build and nothing was pushed.

## M2.2.5, contextual name dispute

- `declarations.rs:184–193` accepts a field declaration named `to`, but §1.1 limits the exception for `to` to function names and member access. Filed the dispute before editing the test or starting M2.2.5 code. The other contextual-word cases do not have that conflict.

## M2.2.5 and M2.2.6, disputes about `to` decided

- Both tests were wrong in one row and are changed (`overlord/docs/reviews/M2.md`): only a function can be named `to`, and only member access can use that name. A field `to` is M1017 at the word. `step = to` and `to = 1` are M1012 at the word, like every reserved word where an expression is expected. Section 1.1 and the M1017 row in `M2.md` say so. The second dispute was found and decided by the same reviewer, who wrote neither test nor code.
- New reds, real ones now: `4bdff3903ad7` (declarations, 11 of 11) and `508a0a88164d` (statements, 10 of 10). No implementation has run against the changed rows. No code of M2.2.5 exists. Nothing was pushed.
- `Parser::name` in `crates/syntax/src/parse.rs` takes every word as a name, so M1017 does not exist yet. `fn to(...)` has to keep working, and `delegate d to e` uses `to` as a separator.

## M2.2, parser feature gated

- Finished and committed M2.2.5–M2.2.8. The feature check `635d5bec28ab` passed all 79 syntax tests, including every specification sample and 20,000 deterministic malformed inputs. Affected report, backend and CLI regressions passed (`030a85ae6803`); syntax library Clippy and the four style-board accessibility states also passed. No tests changed in this build. Nothing was pushed.
- Declarations, statements, expressions and patterns now live in separate parser modules. Statement assignment checks inspect the pending lossless nodes rather than reparse the target text. Recoverable headers keep their suites, balanced lists synchronize at their mate, and over-deep or unrecognized blocks resynchronize at dedent.
- The examples of M1019 and M8004 in `crates/report/codes.toml` are for M2.4: emit `Source is not formatted` with formatting help, and `Cannot read source file "main.med"` with the typed path.

## M2.3.1, shared type spacing dispute

- Before implementing the formatter, filed the disagreement in `layout.rs:44`: it removes the space in `list[shared [Node]]`, but that changes the current parser from a prefix expression to a type argument. The reviewer should decide whether the expected text or the parser's adjacency rule is wrong. No formatter code or test changed.

## M2.3.1, dispute decided

- The test is right and unchanged (`overlord/docs/reviews/M2.md`). A space before the bracket does not decide whether `shared` or `weak` begins a type, the place does. Appendix A, 1.N3 and `M2.md` say so now.
- The parser has to change first, as part of M2.3.1: `shared_type` in `Parser::operand` (`crates/syntax/src/parse/expression.rs:75-78`) drops the comparison of token positions. In a copy with only that change all 79 tests of M2.2 passed. No code was changed in the project, and no formatter exists yet. Nothing was pushed.

## M2.3, formatter feature gated

- Corrected the parser's `shared`/`weak` adjacency check as decided. M2.3 passed `0cbe603be4e5`: all 112 syntax tests (33 formatter and 79 parser/diagnostic). This includes 5,000 generated expressions, comment insertion across a whole fixture, and every specification sample. No tests changed and nothing was pushed.
- The formatter assigns spacing and structural line boundaries from tree nodes, measures bracket widths, then writes lines; interpolated strings remain opaque. Optional trailing commas are measured as absent before a decision to break, so inserting one does not change the second layout. The zero-width newline after a block comment is not counted as a blank line.

## M2.4 and M2.5, CLI and conformance features gated

- M2.4 passed `191098a6642d`: `medusa check` and `fmt` use the shared diagnostic writer, which preserves the exit status when stderr fails. Write-mode `fmt` stages a private file beside the canonical target, preserves permissions and the symlink, and publishes by rename; `fmt --check` writes nothing. CLI Clippy passed.
- M2.5 passed `09415cbeeb09`: `python3 tools/check.py` ran the native and Rust suites, ordinary-build check, all eight conformance cases, case selection and unknown-ID handling, headless startup and accessibility. This is the feature receipt; M2 still needs the independent hunt, documentation and a fresh module check.
- Case builds use a separate Cargo target from the ordinary CLI. The runner validates selected manifests before executing any case, copies fixtures into private scratch storage, and applies the deadline to the child process group. The scratch folder is a working copy, not a security sandbox for running untrusted executables.
- Finished all planned M2 tasks without modifying their tests in the build. Nothing was pushed or merged. Next: 3.6-hunt in a fresh OpenCode GPT-6.2 Sol session at `max` effort.

## M2, validation resumed

- The user confirmed OpenCode. `gate --verify` reported no problems with the existing feature evidence, and the rootless toolchain launched `medusa --version` successfully. Neither is the module check.
- `work.py affected --since e5da588bb420` named the backend, CLI, conformance, report and syntax suites, plus the case-selection and headless-startup scripts and the style-board check. `python3 tools/check.py` already runs these standalone scripts and suites together. Rerun it for the module after the hunt, any repairs and documentation.

## M2.6, intentional aborts and the host crash reporter

- The user reported load around 100 and more than 1,000 system crash reports from intentional abort tests. The host has a piped `core_pattern`; a zero core limit is not enough. Before the next long check, complete M2.6.1: Podman `--ulimit core=1:1 --init`, and exact soft/hard `RLIMIT_CORE` of one byte for native `test` and `cases`. Use non-aborting probes for the red and green. No system-wide setting changes.
- For later modules: run expected-abort tests through `tools/dev.py` (`test` or `cases`), or explicitly set the same one-byte limit on other Linux launchers; never assume zero suppresses a piped crash reporter. Keep the checks for the expected signals and statuses. The independent M2 hunter was told to omit aborting and long tests until the harness repair passes.

## Missed so far

- Test launch resource limits: check the exact limit inherited by a child, not just the command's exit status, before running expected-failure fixtures.

## M2, first hunt returned while M2.6 is open

- The [pending hunt report](hunts/M2-first.md) has three independently reproduced blockers: `fmt` inserts a forbidden comma in an entry policy, `check` rejects a valid multiline entry policy, and a closure rejects untyped contextual identifiers. Reproductions after the pause used capped, non-aborting probes; no suite was started.
- Finish M2.6 first. The hunt tool refuses to record a result while that feature is unticked; after its bounded check and gate, record `work.py hunt --id M2 --outcome failed --markdown-file overlord/docs/hunts/M2-first.md` and plan the three test-first repairs before M2's final check. No product code changed here.
- Missed so far: format-then-check must read the rewritten file through the CLI, and grammar tests must cover a newline within balanced delimiters and contextual words without a modifier operand.

## M2.6.1, test written

- `tools/core_limit_test.py` has its red (`e3d061877f00`). It runs the real `tools/dev.py` with stand-ins for Podman and the toolchain on an otherwise empty PATH, so it takes a second and builds, tests and aborts nothing. It needs no container and is safe to run at any time.
- Tried in a scratch copy, since removed: all 4 tests passed with `--init --ulimit core=1:1` in the launch and `setrlimit(RLIMIT_CORE, (1, 1))` in `native()` before `test` and `cases`. With zero instead of one byte all fail. No project code was changed.
- `setrlimit` raises `ValueError` when the hard limit is lower than one byte. `main()` does not catch that: turn it into the one-line `Medusa development: ...` message that names the core limit.
- The test does not check that `tools/check.py` runs it first, before the compiler suites. The builder adds that and the feature check has to show it. Nothing was pushed.

## M2.6, test launcher fix gated

- M2.6.1 and M2.6 passed (`6d1e04c096f8`, `40cc9806f9d1`). The Podman launch sets `--ulimit core=1:1 --init`; native Linux `test` and `cases` set exact soft and hard limits of one byte or fail before running tests. Lowering both limits, rather than proceeding with an unsafe default, follows safety and correctness over finishing sooner.
- A real non-aborting Podman probe read `(1, 1)` and saw `podman-init` as PID 1. A bounded probe of `tools/check.py` ran the smoke test first and verified that a failing smoke test starts no suite. Headless startup and the eight conformance cases also passed. No full suite was started, no abort assertions changed, and no system settings changed.
- Recorded the failed independent M2 hunt from `overlord/docs/hunts/M2-first.md` after the M2.6 gate. At 3.3 the planner should add a fix feature with a separate regression for each of the three confirmed defects: the forbidden formatter comma, valid multiline entry policies, and bare contextual closure binders. Nothing was pushed or merged.

## M2.7, repairs of the first hunt planned, tests written

- M2.7 has one task for each defect of `hunts/M2-first.md`, in this order: M2.7.1 (`49fbf842c42b`), M2.7.2 (`0c33f8b03902`), M2.7.3 (`4f969e7cea47`). All three reds fail for the defect itself. No product code changed. M2.7.3 needs M2.7.1 first, because it formats a policy onto several lines.
- Two defects reach further than the hunt said, and the tests cover that: access words as names also fail in an anonymous `fn` and at the start of an index (`a[write to n]`), and `fmt` also puts a comma after the index of `on gpu[0]`. A line break inside brackets fails only in the target policy: this was tried at every gap of a file with every construct and of every specification example.
- Appendix A and 1.N3 now say both rules, with a row in the history. The grammar itself is unchanged. Four smaller findings of this step went to the Backlog.
- All ten new tests passed together against a throwaway fix in a scratch copy, since removed, with the tests `expressions`, `declarations`, `statements`, `layout`, `comments`, `breaking`, `recovery`, `codes`, `lines` and `cli fmt`. After M2.7 comes the module's second hunt or its check, as `resume` says.
- Still open for M2: the documentation, a fresh module check and the review. `work.py spec` still suggests a second reader for the changed specification. Nothing was pushed.

## M2.7, all three repairs built and gated

- M2.7.1 (`c99b51bfed8e`) moves policy lookahead inside the opened signature group, so balanced line breaks are treated the same as spaces. M2.7.2 (`9debb3df806a`) leaves bare access words and `copy` as binders; for a `write` index it uses the expression operator lookup to distinguish a variable from a modifier.
- M2.7.3 (`0fd85a79d4d4`) avoids adding the trailing comma for target policies and indices of places after `on`, based on the tree. All three CLI round-trip tests passed, alongside `fmt`, `layout`, `comments` and `breaking`. No regression test changed; the separately backlogged parser acceptance of a comma in a path index is untouched.
- Stopped at the user's safe point after gating M2.7.3. The combined M2.7 feature check and gate are next; rerun the syntax and CLI regressions through the protected launcher before the second hunt. Nothing pushed or merged.

## M2.7, feature gated

- The combined M2.7 check (`a0ed1fe31296`) passed every syntax and CLI integration test target through the protected `tools/dev.py test` launcher, including the policy, binder and on-disk formatter round-trip regressions. This is the feature check, not the fresh M2 module check.
- Next is the independent second M2 hunt in a fresh OpenCode GPT-6.2 Sol session at `max` effort. Documentation, the M2 module check and review still follow. Nothing pushed or merged.

## M2, second hunt failed

- Recorded [the second hunt](hunts/M2-second.md). The independently repeated blocker is a call to `write` inside an index: `a[write(0)]` and `a[write()]` fail in both `check` and `fmt`, and a place after `on` fails for the same reason. Genuine access modifiers and callable types must still parse, and whitespace must not decide the meaning.
- Under auto approval, fix this in M2 with a new test-first feature and hunt the fix. Safety and correctness take precedence over finishing sooner. The two test gaps go to the Backlog; the accepted path-index comma was already there.
- `affected --since e5da588bb420` now also names `tools/core_limit_test.py`; `python3 tools/check.py` runs it first and still covers the affected tests. The non-aborting smoke test, real Podman child limits `(1, 1)` with `podman-init`, and headless startup passed. None is the M2 gate check. Documentation, the fresh module check and review are still open. No product files changed, and nothing was pushed or merged.

## Missed so far

- In an index that can also take type arguments, keyword-as-name tests covered bare references and infix operands but omitted invocation postfixes. Compare the call outline against real access modifiers, not just exit status or spelling.

## M2.8, repair of the second hunt planned, test written

- One task, M2.8.1, red `ed0c29790680`: six of its seven tests fail for the defect, and `write T` without parentheses already passes. No product code changed.
- Decided on auto: `write (` in an index is always the call in the tree, and its parentheses also hold types. A text such as `a[write (b)]` has both meanings, so M3 decides, as it already does for `a[b]`. The other choice, a type first, needs the parser to try and go back, and gives `a[write(b).c]` the wrong tree. Appendix A and `M2.md` say so. The outline of `G[write (T)]` changes from `Parameter` to the call, and so does its layout, to `G[write(T)]`.
- Before planning, 61 forms of an expression with 26 contextual words in 34 places were compared with the same text under an ordinary name. Only this defect was left, and `on is b` as a statement (Backlog). The next hunt need not repeat that.
- A small fix in a scratch copy, since removed, passed the new test and all other tests of `syntax`: drop the `(` from the condition for the access in `item`, and give the parentheses directly after such a `write` a mode of their own that accepts types.
- `tools/dev.py lint` failed on a line wrap in `declarations.rs`. It is corrected, no assertion changed, and lint with Clippy passes for the whole workspace. Run lint before each gate: a wrong format stops it before Clippy.
- The Backlog row about `write fn` in an index is gone, because `write_call.rs` asserts it. Documentation, the third hunt, the module check and the review of M2 are open. Nothing was pushed.

## M2.8, repair built and gated

- M2.8.1 (`9a31e2be0c01`) keeps `write (` in an index a call, independent of trivia. Only the first argument list on bare `write` in index mode gets the type-aware argument grammar; subsequent and ordinary calls retain value arguments. `write T` and `write fn(...)` retain their earlier parsing. Formatting already prints the resulting call with no space before `(`.
- `tools/dev.py lint` passed and the feature check (`36d29c0c188a`) passed every syntax and CLI integration test target through the protected launcher. No regression test changed in the build. This is the M2.8 feature receipt, not the module check.
- Next is the independent third M2 hunt for the change since the second hunt. Documentation, a fresh `tools/check.py` module check and review follow. Nothing was pushed or merged.

## M2, third hunt failed; M23 queued

- Independently confirmed [the third hunt](hunts/M2-third.md): on `table[write(shared [1], 0)]` the tree treats `shared [1]` as type syntax and `fmt` removes the required space. `check` and `fmt --check` still pass. The same regression affects a generic default. The ordinary-call and single-type controls, the invalid argument acceptances, and the surviving first-postfix mutation were each rechecked in scratch.
- Recorded the hunt as failed. Under auto approval, Overlord created M23 (M2 leftovers) for the serious finding after reaching its hunt limit. Plan it test first against the tree and exact on-disk layout, with a valid single-type control. Two narrower gaps are in the Backlog. No product code or tests changed.
- Next is the M2 documentation (OpenCode Sonnet medium). The fresh M2 module check and independent review still follow. `affected --since e5da588bb420` confirms `python3 tools/check.py` covers the affected suites and scripts, including the one-byte-core-limit preflight. That smoke test, a real Podman limit probe and headless startup passed separately; none is the M2 module check. Nothing pushed or merged.

## Missed so far

- A call permitted to carry one type spreads type parsing to unmistakable value arguments. Check the outline and exact layout of a multi-argument prefix expression; format/reparse/idempotence alone pass with the wrong tree.

## M2, documentation

- Written in `README.md`: the new "Check and format a file" section (build and name `medusa`, `check`, `fmt`, `fmt --check`, limits, exit statuses), the known `write(` formatter fault from the third hunt (M23; drop the note when M23 repairs it), and the `dev.py cases` and `tools/check.py` commands. No code touched.
- Run while writing: the README example through the built binary, `check`, `fmt`, `fmt --check`, error cases, the known fault, and `dev.py cases` (8 of 8 passed). `tools/check.py` and the full test command were not run; this is not the module check.

## M2, Linux module check gated

- Confirmed `tools/check.py` covers the affected backend, CLI, conformance, report and syntax tests, all three named Python checks and the style-board check. Workspace lint passed.
- Fresh module check `f18e931e62a7` passed: one-byte core-limit preflight, five native tests, Rust workspace suite, ordinary build, eight conformance cases and case selection, headless startup, and four style-board accessibility configurations. The M2 gate accepted the evidence. This does not close the documented formatter defect tracked in M23.
- Next: independent review in a fresh OpenCode Opus session at `high` effort. M2 has not been signed off, pushed or merged.

## M2, review failed; M2.9 opened

- The independent review of M2 found four serious defects, all in the formatter, recorded in [reviews/M2.md](reviews/M2.md) and each run again with the built `medusa`: an unstable choice between equally wide brackets, the wrong empty line removed between comments, detached documentation attached to the next member, and a comma added to a parenthesized pattern. 13 smaller findings went to the Backlog. The review tool tests nothing: no check was run for a gate here.
- M2 is reopened and M2.9 has no tasks yet. The planner adds one task with its own regression for each defect, test first. Assert the exact text of the first `fmt`, that a second `fmt` changes nothing, that `fmt --check` passes, and that the outline of the tree and the M1014 warning are the same before and after. Say the rule for a tie in 1.N3, and in Appendix A that `(p)` in a pattern is a group.
- M23 (call of `write` with several arguments) is untouched. After M2.9: hunt or review of the fixes as `resume` says, documentation, a fresh `tools/check.py` module check, and the review of the fixes.
- To run the built `medusa` by hand, use the image that `tools/dev.py` names. Another local Python image prints a harmless glibc warning on standard error.
- No product code or test changed. Nothing pushed or merged.

## Missed so far

- Formatter tests that leave out commas or compare words pass when a comma or an empty line changes the meaning. Compare the outline and the diagnostics before and after `fmt`.
- Tests of formatting twice had no ties: several equally wide brackets with different numbers of tokens, and several groups of comments at the start of a block or before `else`.

## M2.9, repairs of the review planned, tests written

- Four tasks, one for each defect of the review: M2.9.1 `ties.rs` (`e207263a66b3`), M2.9.2 `gaps.rs` (`6344b26759ec`), M2.9.3 `detached.rs` (`6f2e2df4ec98`), M2.9.4 `pattern_group.rs` (`d942701b25f5`). Each red fails for its defect. No product code changed.
- `formatted` in `tests/formatting/mod.rs` now also compares the outline and the warnings before and after `fmt`. The older tests of the formatter pass with it on the unchanged code. This closes the Backlog row about comparing trees.
- Decided on auto, in 1.N3: of equally long brackets the middle one by count breaks, of an even number the first behind the middle. An empty line between a comment and what follows it stays, also between the head of a file and its first function, so that Backlog row is closed too. In Appendix A: `(p)` with one unnamed pattern is a group, `(x=p)` a tuple.
- A small fix in a scratch copy, since removed, passed all tests of `syntax`, 60,000 random files and 40,000 random patterns: choose from the list of the widest brackets by its middle index; in `print` keep the first comment since the last code row (start of a block), the first one of the same depth (branch, behind a block) and the first one that touches the declaration apart; let a documentation token of a suite carry the start of the block; finish a pattern group as `Paren`.
- Two new Backlog rows: a line of 101 columns before a bracket that breaks, and no empty line between a block and a comment at the end of the file or detached documentation.
- Open for M2 after M2.9: what `resume` says about a hunt, documentation, a fresh `tools/check.py` module check, and the review of the fixes. `work.py spec` still suggests a second reader. M23 is untouched. Nothing was pushed.

## M2, user-approved source extension change

- The user explicitly approved replacing `.med` with `.dusa` as the sole Medusa source-file extension, before M2 signoff. Add it as M2.10 beside M2.9; keep the existing formatter repairs and their red tests intact. This is not approval of any other name change.
- Update FR-56, the relevant specification chapters and examples, and add a short decision and history row. Apply the spelling to the compiler and its tools, diagnostics, test fixtures and case manifests, README and current documentation. Rename tracked source files with `git mv` (six syntax case files and `crates/plan/src/thin.med`). Preserve `docs/Medusa_Technical_Specification.md` and past records. No `.med` alias or fallback; keep or clarify the existing wrong-argument diagnostic. Later commands retain their planned implementation scope.
- The filename audit found no separate derived extension needing a rename. Leave `Medusa.toml`, `Medusa.lock`, the `.medusa-fmt-` temporary prefix, and `.medusa.*` native sections alone. Propose and ask before touching any other name. In the specification, don't attribute `.dusa` to the old draft; it is the user's new decision.
- Plan a test through the real CLI: accept `.dusa` with `check` and `fmt` (including `--check`), reject the old extension even when the source contents are valid, and keep the existing M8002 invocation failure. Then run affected tests and the conformance cases through the protected launcher; M2 needs a fresh full check and independent review before signoff. No implementation has been changed for this request yet.

## M2.10, source extension `.dusa` planned, test written

- D-32 stands in the specification, with FR-56, 8.1, 9.1, 11.1, 11.2, the formats, cases, examples and the style guide in the new spelling, and a row in the history. The old draft and past records keep `.med`. The user asked for this change; `auto-choices.md` says "approved by the agent" only because the 3-plan approval is auto.
- Open for the user: `work.py spec --approved` was refused, because the user has not seen the new words of FR-56. They were shown in the reply of this session. Run it only after their yes. Building goes on meanwhile, the signoff of M2 waits for it.
- One task, M2.10.1, `crates/cli/tests/extension.rs`, red `ee8c6dc9ab93`: all five tests fail for the old extension. No product code changed, no file renamed yet. Build it after M2.9, because it changes `crates/syntax/tests/support`, which the reds of M2.9 cover. The steps and the final `git grep` stand in `M2.md`.
- A trial in a scratch copy, since removed, did only the renames, the replacement and the `"med"` in `is_source_path`. Without the four unbuilt tests of M2.9 it passed lint, `tools/dev.py test` with eight cases, `tools/cases_test.py` and `tools/startup_test.py`.
- The README changes with the build, because until then `medusa` still reads `.med`. The documentation step of M2 follows. Nothing was pushed.

## README, what the user wants

- The user's words: "readmes are for humans; agents tend to write very verbose and pointless readmes that overexplain things that don't need to be explained; they should write what needs to be told to the user and that's it. Does a user need to know medusa was developed on fedora? No. Readmes should be for humans to understand the project; helpful and useful but also straightforward and concise." It holds for every README from now on.
- They agreed that the long README is rewritten in M2's documentation step, after M2.9 and M2.10. What goes in, what goes out and where the rest goes stands in `M2.md` under "Documentation of M2". The Backlog row of M1 about the README is part of that and gone.
- `cargo install --locked --path crates/cli` gives `medusa` by its name, so no change to `tools/dev.py` was planned for it.

## M2.9 and M2.10, built and gated

- M2.9.1 (`172057790d5d`) counts tied brackets by position among the equally wide candidates; adding a trailing comma no longer changes the choice. M2.9.2 (`81dc7142a75a`) keeps the separate blank-line rules for block starts, branches, before a block declaration, and after a file-level block. M2.9.3 (`65a06b835add`) treats a detached documentation token as the start of its suite. M2.9.4 (`74a00c7bda8e`) parses a single unnamed pattern in parentheses without a comma as a group. The M2.9 feature check (`80f3ca9a12f0`) passed all syntax and CLI integration targets except the still-red M2.10 extension test, which was scheduled next.
- M2.10.1 (`fb8aee09fbd1`) passed all five CLI extension tests, including case-sensitive rejection before reading the file, no `.med` fallback, and `thin.dusa` in the trap. Seven tracked sources moved with identical contents; the remaining implementation edits were spelling-only. Verified no tracked `.med` sources and no old spelling in active code or fixtures other than the deliberate rejection tests. The old draft and the historical example names in backlog records stay unchanged.
- M2.10 feature check (`313ac458460a`) passed five native tests, the Rust workspace, ordinary build and all eight conformance cases. Case selection and lint passed separately. These are feature receipts, not the fresh M2 module check.
- Next: the concise README and accompanying docs as agreed in M2.md, then a fresh Linux module check and independent review. `resume` is not approval of FR-56's new wording, so do not run `work.py spec --approved` until the user's explicit yes to the wording shown. Signoff is not done; M23 stays open. Nothing was pushed or merged.

## M2, documentation rewritten as agreed

- Done as `M2.md` under "Documentation of M2": short `README.md`, new `docs/commands.md` (holds the known `write(` fault of M23 and what `fmt` does with read-only files and hard links, both tried) and `docs/development.md`, `.gitignore` with `/target/`, and the message in `tools/dev.py` names `docs/development.md`.
- Run: the README install and example in the image on a clone, every `tools/dev.py` command of `development.md`, the full `test`, `lint` and `tools/check.py`, all as expected. Not run: `git clone` from GitHub, `podman build`, the host `dnf`/`rustup` setup and `pipeline.py --ci`. These runs are not the module check.
- FR-56: the user was asked again for their yes to the new words (`.med` to `.dusa`, CLI15 `b1.dusa`). Run `work.py spec --approved` only after it; signoff waits.

## M2, finish and pause the project

- The user confirmed the revised FR-56 wording: `.dusa` is the only source extension, including `b1.dusa` in CLI15. Record this explicit approval with `work.py spec --approved`; it no longer needs to hold M2 signoff.
- Finish M2's tests, gate, independent review and signoff. Before any push to the public repository, inspect the outgoing files and history for private paths, addresses, and names of the user's other projects. Merge the signed-off module into `dev` under the configured auto policy, then hand over and stop. Do not plan or begin M3; the project rests after M2. Do not merge into `main`.
- `work.py spec --approved` accepted the wording; FR-56 is the only changed requirement in the acceptance record. Fresh Linux M2 module check `77df166f5c0d` passed on the finished code and documentation, including the one-byte core-limit preflight, five native tests, Rust workspace, ordinary build, eight cases and case selection, headless startup and four accessibility configurations. The M2 gate accepted that receipt and advanced to independent review. No old `.med` source files remain; `.med` appears in active code only in rejection tests.
- Next is the independent review of the fixes in a fresh OpenCode Opus session at `high` effort. M2 is not yet signed off, pushed or merged. M23 stays open.

## M2, second review failed; M2.11 opened

- The independent review of M2.9, M2.10 and the documentation found one serious defect, recorded in [reviews/M2.md](reviews/M2.md) and run with the built `medusa`: when the last element of a bracket is broken at its operators, has no comma, and a comment line follows, a second `fmt` changes the text and `fmt --check` fails right after `fmt`. It is older than M2.9. The four defects of the first review are repaired. Four smaller findings went to the Backlog.
- M2 is reopened and M2.11 has no task yet. The planner adds one, test first, for one and for several elements, each with and without the last comma in the source, with a comment before the closing bracket. By 1.N3 a comment is no element: it stands as deep as the elements and does not make the operators of an only element go deeper. Say so in 1.N3 if the rule needs a sentence.
- Worth adding to that test: generated brackets in a common style with `#` comments. That found the defect in 2 % of the files, while mixtures of random lines hardly met it.
- After M2.11: what `resume` says about hunt and documentation, a fresh `tools/check.py` module check, and the review of this fix only. The plan of the user stays: then sign off, look for private details in what goes out, merge into `dev`, hand over and stop before M3.
- No product code or test changed. Nothing pushed or merged.

## M2.11, repairs of the second review planned, tests written

- Three tasks, all in `broken` and `paint` of `crates/syntax/src/format/wrap.rs`: M2.11.1 `last_comment.rs` (`e1b364e3a70a`), M2.11.2 `comma_width.rs` (`67c614127809`), M2.11.3 `operator_comment.rs` (`ad2d9f8fde35`). Each red fails for its defect. No product code changed. What to do stands in `M2.md`.
- Decided on auto: M2.11.2 was a Backlog row of the review and M2.11.3 is new, and both are done now, because they break the same rules of 1.N3 in the same lines. 1.N3 got two clarifications, with a row in the history. FR-1 is unchanged, so nothing waits for the user.
- A trial in a scratch copy, since removed, passed all tests of `syntax`. Before M2.11.2, all 90 unstable files of 144,613 with block comments were gone with that one change; files with only `#` comments were stable with M2.11.1 alone.
- After M2.11: what `resume` says about hunt and documentation, a fresh `tools/check.py` module check, and the review of this fix only. The plan of the user stays: then sign off, look for private details in what goes out, merge into `dev`, hand over and stop before M3.
- Worth telling the user at the signoff: the Backlog row about the README, whose `git clone` gives `main`, which has no code before Milestone A ends.

## M2.11, formatter repairs built and gated

- M2.11.1 (`6f6ed0f9993d`) lays out comment lines before the closing bracket separately from the elements. M2.11.2 (`f710b05b6eb2`) counts a pending comma in the measured range even with an inline block comment behind it. M2.11.3 (`9beb501b8804`) keeps an own-line comment with its following operator when wrapping, without moving an end-of-line comment. The regression tests were unchanged.
- Workspace lint and the combined syntax and CLI feature check (`53bdaa76a55d`) passed, including all nine M2.11 regression tests and the `.dusa` tests. The feature is gated and committed locally; the check is not the fresh M2 module receipt.
- The cursor requires documentation for the new fixes before the fresh Linux module check and independent review of M2.11. FR-56 is already approved. Nothing pushed or merged. After signoff, check the outgoing files and history for private details before any push, merge into `dev` under the existing policy, hand over and stop before M3. M23 remains open.

## M2, documentation after M2.11

- M2.11 only repairs where `fmt` puts comments and commas, so `docs/commands.md` and `docs/development.md` stay as they are. The README install now clones `dev` (`git clone -b dev`), because `main` has no code before Milestone A ends; this closes that Backlog row. Change it back to a plain clone when Milestone A goes into `main`.
- The README example gave its shown result with the current build. Not run: the clone from GitHub, which needs the push of `dev`. This is not the module check.

## M2, module re-gated after M2.11

- Fresh Linux module check `5e4df21030ab` passed on `0f5bac5`: the one-byte core-limit preflight, all five native tests, Rust workspace, ordinary build, eight conformance cases and case selection, headless startup, and the four style-board accessibility configurations. The M2 gate accepted this receipt.
- Next: independent review of M2.11, then delegated signoff if it passes. The README now points to `dev`; the public clone has not been verified. M23 remains open. Nothing pushed or merged; audit the outgoing tree, history and commit metadata before any public push, then merge only into `dev` and stop before M3.

## M2, third review passed

- The independent review of M2.11 found no serious defect. Three defects of `fmt` that need rare input and one gap in the tests went to the Backlog; the three were run again with the built `medusa`. No code or test changed, so no new hunt, documentation or module check is due.
- Repair the first of them first, with M23 or the next change of `wrap.rs`: M2.11.3 brought it in, and two block comments on lines of their own before an operator make `fmt --check` fail right after `fmt`.
- The unpushed commits from `origin/dev` on were searched for private details, in files, history, messages and authors. There are no credentials, home paths or addresses other than the author's, which is already public. One finding: a note of the first review, from `c406038` on, names a local container image of another project of the user. Nothing goes to GitHub until the user has decided about it.
- The user decided: the name is out of the current file, the history stays as it is, and `dev` may be pushed with it. Do not ask about it again. Before the push search only what was committed after this note.

## Pause after each module

- The user reaffirmed: merge the signed-off module into `dev` under the configured auto policy. After a milestone's last module, do its tidy-up and merge that into `dev` too. Then hand over and stop without planning or starting the next module. M2 is not the last module of Milestone A, so no milestone tidy-up is due now. A merge into `main` still requires explicit approval of that exact merge.

## M2, merged and paused

- Signed off M2 under the configured auto approval after the passing Linux module check (`5e4df21030ab`) and the third independent review. Audited the additional commits and their metadata against the public baseline; no new private details found.
- `python3 tools/check.py` passed again on signoff commit `1518e7d`. GitHub PR #2 merged into `dev` as `e11da13`; the merge tree matches the checked branch. The public tag `v0.1.0-2` points to that merge, and local `dev` was fast-forwarded to it. `main` was not changed.
- Verified the README's GitHub clone of `dev` and, in the Linux development image with an isolated install directory, its Cargo install, exact formatted example, clean `fmt --check`, and tab diagnostic. The host has no Cargo.
- M23 remains open for the contextual `write(...)` ambiguity. The first finding in M2's third review (consecutive standalone block comments before a wrapped operator) takes priority when revisiting the formatter. The user confirmed to finish the PR and tag before stopping. No M3 planning or implementation began; wait for the user to resume.
