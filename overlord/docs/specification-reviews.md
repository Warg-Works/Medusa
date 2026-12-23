# What the second reader found in the specification

## 2026-12-23: what and why, passed

A sub-agent that did not write the document read it twice, against the draft: first all of part 1 with the chapters that the first release needs, then the corrections.

First reading, 15 findings, all worked in:
1. GPU scope: the user decided that only `launch` uses the GPU (D-17). 2. What is later: first-release.md. 3. Library names: open question Q-1, a chapter in step 2.4. 4. Table of device states: late timeouts and lost contexts corrected. 5. GPU failures: names in 6.5, cases GPU21 to GPU23. 6. Freestanding programs: the user moved them to milestone C. 7. Single files: FR-56, provisional (Q-8). 8. Newcomer test: NFR-6, provisional (Q-9), and the main flows in NFR-5. 9. Speed check: sizes and rule. 10. Trap message: 4.1 and CLI02. 11. Strict kernels: GPU20. 12. NFR-2 limited to what has a source position. 13. Only `add` in `reduce`, LIB06. 14. Gates. 15. A configuration for each planted defect, all run with TLC.

Second look, 9 points, all worked in: errors after queueing (6.5, GPU22), copies as part of the submitted work and always invalid after a failure (first-release.md), CLI14 against the page, library split (proposal, Q-10), cases for enums, unions, overloads, operators, `dyn`, arenas, locks and channels, `ExecutionFailed`, FR-57 and FR-45, plan reports later, `lsp`, `--version` and the place of a built single file. These last corrections were not read again by the second reader.

<!-- overlord-spec-review what passed c1750a7f3cdf -->

## 2026-12-23: the whole document, passed

A sub-agent that did not write the document read all of it before the design approval, with part 2, the formats and the library names as its subject, then looked once at the corrections.

First reading, 15 findings, all worked in: interface between program and runtime, fault record of kernels, refusals after a missed removal, ASY09 through an unverified teardown, `launch` never waits (D-25), accesses and bindings in the metadata, no folded guards (D-19), progress for CLI16, fields for cases and a test build, `Arena.place` and the guards of `cell`, the sample diagnostic, migration of spawned tasks, `MEDUSA_WINDOWS_SDK`, SAF06 and generic types in gate 2, marks at proposed numbers. The numbers of NFR-4 keep their place without a mark: the user called them goals at intake.

Second look, 8 points, all worked in: a guard counts only when it dominates the access, and IDs travel as LLVM metadata, new module M7 for generic types and raw memory before the library, exact moment of Submitted, devices are opened before `main`, runtime functions take only simple values, one module for each kernel with a fixed layout of parameters, `cancel()` of a launch takes effect at once, M1 has a small `build` and `run`. These last corrections were checked by script where possible and not read again.

<!-- overlord-spec-review how passed 16cc189a002b -->

## 2026-12-23: the whole document, passed

A fresh reader read only the last eight corrections, on a copy of 03:08, and found 8 faults. The user's assistant passed the report on while the user was away. All 8 were checked against the documents and are real. This is no approval.

1. Two moments for Submitted: the driver's answer decides now, and accepting after a missed removal or a quarantine is no internal fault. 2. A loan could end while the device writes: queued work is released only after a confirmed removal, also when another operation is lost. For a verified teardown (line 21) the early release could not happen with one worker thread, but the table did not say so, so it has the same rule. 3. A small `check` in M2. 4. Operations for `ptr[T]`: a proposal, open as Q-11. 5. M4 knows the signatures of the library types as built in, and M6 that of `cell` (TYP05). 6. Parameters of kernels: a proposal, open as Q-12. 7. Guards count within one function, decided after bodies are split. This also covers tasks, whose lowering is planned in M18. 8. An access with copies lists only what holds for each copy, and copies of a guard count together.

From the remarks: NUM02, NUM03 and NUM06 moved from M5 to M6, where results exist. D-19, section 5 and 8.1 made exact, ABI02 repeated with a kernel in M20. "Generic types without bounds" in gate 2 stays, since nothing is blocked by it.

Found while correcting: a submission of which the driver accepted a part gives a ticket, never `SubmissionFailed`, because the accepted copies may still read the storage. Collections written with raw pointers would have had no `Send`, so `std` marks what they own.

Points 1 and 2 were checked with TLC in a model of two operations on one device: the corrected rules hold in all 305 states, and each of the three old rules fails. That model is a scratch file. The model of the project gains the same in M19. The other corrections were checked by script where possible and not read again.

<!-- overlord-spec-review how passed 4ce207262c44 -->
