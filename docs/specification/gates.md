# Gates and evidence (12.2)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

#### 12.2 Implementation sequence

Work through the gates on Linux first. A gate closes **provisionally** once its cases pass at the level available in 12.2.1, and work continues. It closes **fully** once every deferred check for that gate passes. Require full closure before releasing the features it covers.

The first release covers gates 1 to 4. It provides CPU programs on Linux and Windows and NVIDIA compute on Linux. It also brings the commands `new`, `init`, `lint`, `doc` and `bench`, a language server with a VS Code extension, the documentation site and an installable Linux build (D-14). The Linux workstation and its virtual machine in 12.2.1 can run every case it needs. [What the first release leaves out](first-release.md) lists what is reported as unsupported (0.1). The compiler itself runs on Linux and cross-builds programs for Windows. A compiler that runs on Windows comes last, at gate 11.

| Gate | Scope | Exit criterion |
|---|---|---|
| 1 | Lexer, parser, formatter, elementary types and diagnostics | Round-trip valid sources, including builder blocks, and diagnose malformed input with source spans |
| 2 | A thin program through the whole compiler, then the Rust front end, C++ backend, x86-64, checked arithmetic, ownership, records, enums, unions, components, optionals, results, generic types without bounds, lists, strings, formatting, scalar statistics, automatic checks, modules and the `new`, `init`, `check`, `build`, `run`, `test` and `inspect --compiler` commands, also for single files | Verify the compiler interface, execute B.1 unchanged, explain its nonempty reduction and reject invalid moves, grades and overflow |
| 3 | CPU tensors, guards, trait declarations, `dyn`, overloads, generics, closures, dictionaries, sets, reductions, parallelism, atomics, locks, arenas, optional property checks, `lint`, `doc`, `bench`, the language server and the VS Code extension | Execute B.2 unchanged, match a scalar evaluator in `strict` mode across shapes and layouts and pass VER01–VER11 in B.3. Cross-build B.1 and B.2 for Windows and get the same output in the virtual machine. |
| 4 | NVIDIA kernels, task execution, channels and device events, the website and the installable build | Demonstrate bounds checking, fault reporting and safe cancellation. Check the device protocol and replay its failure traces (12.3.1) |
| 5 | AMD compute, hybrid planning, profiling and plan inspection | Pass placement and fallback tests on NVIDIA hardware, simulated AMD devices and CPU-only hosts. Full closure repeats them on AMD hardware. |
| 6 | External trait implementations, specialization, differentiation, dataframes, random streams, packaging, bridges and programs without an operating system | Verify external conformance, specialization, gradients, foreign ownership and repeatable builds, and run a freestanding program in an emulator |
| 7a | Vulkan graphics and compute, and FP8, on Linux | Validate the SPIR-V path, binding maps, capability failures and FP8 conversions on an NVIDIA GPU and a software Vulkan device. Full closure adds an AMD GPU. |
| 7b | Direct3D 12 | Validate the DXIL path and its binding maps on WARP. Full closure repeats both shader paths on NVIDIA and AMD hardware under Windows. |
| 8 | Compile-time functions, macros, source evaluation and JIT | Match baseline results in `strict` mode, reject invalid expansions, invalidate stale evidence and isolate disallowed effects |
| 9 | Distributed training | Match a reference global update on unequal batches and recover from rank failure at a committed checkpoint. Start with several processes on one machine. Full closure uses two machines. |
| 10a | Declarative builders, widgets, windows, accessibility, plotting and visual graphs on Linux | Execute UI.2 with software and GPU renderers under Wayland. Verify state identity, action delivery, cancellation, graph invalidation and safe shutdown. |
| 10b | The same interface on Windows | Repeat the 10a cases that are not specific to Linux in the virtual machine. Full closure repeats them on Windows hardware. |
| 11 | The compiler and tools running on Windows | Build the toolchain for Windows. With it, repeat the earlier cases that are not specific to Linux in the virtual machine and get the same diagnostics and program output as on Linux. Full closure repeats the device cases on Windows hardware. |

Each acceptance case belongs to one gate, the first that can pass it. Keep earlier cases passing at every later gate.

| Gate | Cases |
|---|---|
| 1 | [SYN01](cases.md#syn01)–[SYN02](cases.md#syn02), [SYN06](cases.md#syn06), [SYN10](cases.md#syn10) |
| 2 | [SYN03](cases.md#syn03)–[SYN05](cases.md#syn05), [SYN07](cases.md#syn07)–[SYN09](cases.md#syn09), [SYN11](cases.md#syn11), [TYP01](cases.md#typ01)–[TYP06](cases.md#typ06), [VAL01](cases.md#val01), [VAL04](cases.md#val04)–[VAL07](cases.md#val07), [NUM01](cases.md#num01)–[NUM07](cases.md#num07), [NUM13](cases.md#num13), [NUM15](cases.md#num15), [NUM19](cases.md#num19)–[NUM21](cases.md#num21), [OWN02](cases.md#own02)–[OWN06](cases.md#own06), [OWN08](cases.md#own08)–[OWN10](cases.md#own10), [OWN13](cases.md#own13), [OWN15](cases.md#own15), [OBJ01](cases.md#obj01), [ERR01](cases.md#err01), [LIB01](cases.md#lib01)–[LIB02](cases.md#lib02), [MOD02](cases.md#mod02)–[MOD03](cases.md#mod03), [ABI01](cases.md#abi01)–[ABI02](cases.md#abi02), [TGT04](cases.md#tgt04), [CLI01](cases.md#cli01)–[CLI03](cases.md#cli03), [CLI05](cases.md#cli05)–[CLI06](cases.md#cli06), [CLI07](cases.md#cli07)–[CLI08](cases.md#cli08), [CLI12](cases.md#cli12), [CLI15](cases.md#cli15), [TYP07](cases.md#typ07), [TYP08](cases.md#typ08), [OWN17](cases.md#own17)–[OWN18](cases.md#own18), [CLI16](cases.md#cli16), [LIN01](cases.md#lin01)–[LIN05](cases.md#lin05), [ERR02](cases.md#err02)–[ERR04](cases.md#err04) |
| 3 | [VER01](cases.md#ver01)–[VER11](cases.md#ver11), [VAL02](cases.md#val02)–[VAL03](cases.md#val03), [NUM14](cases.md#num14), [NUM16](cases.md#num16)–[NUM18](cases.md#num18), [TNS01](cases.md#tns01)–[TNS05](cases.md#tns05), [OWN01](cases.md#own01), [OWN07](cases.md#own07), [OWN11](cases.md#own11)–[OWN12](cases.md#own12), [OWN14](cases.md#own14), [SAF01](cases.md#saf01)–[SAF03](cases.md#saf03), [OBJ02](cases.md#obj02)–[OBJ08](cases.md#obj08), [OBJ14](cases.md#obj14), [LIB03](cases.md#lib03), [LIB05](cases.md#lib05), [TGT01](cases.md#tgt01), [TGT03](cases.md#tgt03), [CLI09](cases.md#cli09)–[CLI11](cases.md#cli11), [LSP01](cases.md#lsp01)–[LSP04](cases.md#lsp04), [LIB06](cases.md#lib06), [OBJ17](cases.md#obj17), [OBJ18](cases.md#obj18), [OBJ19](cases.md#obj19), [OWN16](cases.md#own16), [LSP05](cases.md#lsp05), [SAF04](cases.md#saf04), [TST01](cases.md#tst01)–[TST06](cases.md#tst06), [TST08](cases.md#tst08) |
| 4 | [ASY01](cases.md#asy01)–[ASY10](cases.md#asy10), [PLN03](cases.md#pln03)–[PLN04](cases.md#pln04), [GPU01](cases.md#gpu01)–[GPU02](cases.md#gpu02), [CLI04](cases.md#cli04), [EVD01](cases.md#evd01)–[EVD02](cases.md#evd02), [WEB01](cases.md#web01)–[WEB03](cases.md#web03), [INS01](cases.md#ins01), [CLI13](cases.md#cli13)–[CLI14](cases.md#cli14), [GPU20](cases.md#gpu20)–[GPU24](cases.md#gpu24), [SAF05](cases.md#saf05)–[SAF06](cases.md#saf06), [LIN06](cases.md#lin06), [TST07](cases.md#tst07), [TST09](cases.md#tst09)–[TST10](cases.md#tst10), [ASY11](cases.md#asy11)–[ASY12](cases.md#asy12) |
| 5 | [PLN01](cases.md#pln01)–[PLN02](cases.md#pln02), [PLN05](cases.md#pln05), [PLN07](cases.md#pln07), [CMP01](cases.md#cmp01)–[CMP02](cases.md#cmp02), [BUD01](cases.md#bud01) |
| 6 | [OBJ09](cases.md#obj09)–[OBJ13](cases.md#obj13), [OBJ15](cases.md#obj15)–[OBJ16](cases.md#obj16), [LIB04](cases.md#lib04), [AD01](cases.md#ad01), [FFI01](cases.md#ffi01)–[FFI06](cases.md#ffi06), [MOD04](cases.md#mod04), [PKG01](cases.md#pkg01), [TGT02](cases.md#tgt02), [TGT05](cases.md#tgt05), [SVC01](cases.md#svc01)–[SVC02](cases.md#svc02) |
| 7a | [NUM08](cases.md#num08)–[NUM12](cases.md#num12), [PLN06](cases.md#pln06), [GPU03](cases.md#gpu03), [GPU06](cases.md#gpu06)–[GPU08](cases.md#gpu08), [GPU11](cases.md#gpu11), [GPU14](cases.md#gpu14), [GPU16](cases.md#gpu16)–[GPU19](cases.md#gpu19) |
| 7b | [GPU04](cases.md#gpu04)–[GPU05](cases.md#gpu05), [GPU09](cases.md#gpu09)–[GPU10](cases.md#gpu10), [GPU12](cases.md#gpu12)–[GPU13](cases.md#gpu13), [GPU15](cases.md#gpu15) |
| 8 | [MOD01](cases.md#mod01), [JIT01](cases.md#jit01)–[JIT03](cases.md#jit03), [MAC01](cases.md#mac01)–[MAC02](cases.md#mac02), [EVL01](cases.md#evl01)–[EVL03](cases.md#evl03), [SEL01](cases.md#sel01) |
| 9 | [DST01](cases.md#dst01)–[DST08](cases.md#dst08) |
| 10a | [ABI03](cases.md#abi03), [BLD01](cases.md#bld01)–[BLD07](cases.md#bld07), [UI01](cases.md#ui01)–[UI05](cases.md#ui05), [UI07](cases.md#ui07)–[UI21](cases.md#ui21), [HOT01](cases.md#hot01) |
| 10b | [UI06](cases.md#ui06) |
| 11 | [MOD05](cases.md#mod05) |

##### 12.2.1 Development environments and evidence

Most development happens on one Linux workstation with an NVIDIA GPU. Use its simulators, software devices and virtual machine before moving to other hardware. Give every device result one of these evidence levels.

| Level | Source of the result | What it can establish |
|---|---|---|
| `simulated` | A simulated driver, an emulated GPU, or compilation and validation without execution | Protocol order, error paths and results on the modeled device |
| `software` | The real API running on the CPU | Correct API use, valid pipelines and shader results |
| `hardware` | A physical device with its vendor's driver | Driver behavior, timing, cancellation and performance |

| Environment | Use it for | Level | Cannot confirm |
|---|---|---|---|
| Linux workstation with Fedora 45, KDE Plasma on Wayland and an NVIDIA RTX 3060 | Compiler, runtime, CPU code, NVIDIA compute, Vulkan and Linux UI | `hardware` | AMD or Windows behavior |
| llvmpipe on the workstation | A second Vulkan implementation and systems without a GPU | `software` | GPU driver behavior |
| Simulated driver (12.3.1) | Cancellation, quarantine, device loss, missing devices and mixed-vendor placement | `simulated` | Real driver timing |
| [rocjitsu](https://github.com/ROCm/rocm-systems/tree/develop/emulation/rocjitsu) on the workstation | AMD kernels on emulated `gfx1030`, `gfx110x` and `gfx120x` chips | `simulated` | AMD drivers, graphics and speed |
| Windows 11 virtual machine without GPU passthrough | Windows host programs, packaging, UI, Direct3D 12 through [WARP](https://www.nuget.org/packages/Microsoft.Direct3D.WARP) and, at gate 11, the compiler itself | `software` for Direct3D 12 | GPU drivers and frame timing |
| AMD laptop | AMD compute, Vulkan on AMD and distributed runs with the workstation | `hardware` | Chips other than its own |
| Windows installed on a physical machine | Direct3D 12 drivers on NVIDIA, then AMD | `hardware` | Linux behavior |

Results that involve no device, such as B.1 in the Windows virtual machine, need no hardware repeat. The emulator marks these AMD targets as beta. Check early that it accepts generic code objects, and build for an exact chip such as `gfx1100` if it does not. Record the LLVM processor name of the laptop's GPU before planning around it, because that decides which AMD target it can confirm.

- Record the case ID, level, environment, commit and date of each result. Never report a lower level as `hardware`.
- Assign a software device an index in the device map (6.1) to test on it. The runtime reports its results as `software`. An emulated GPU looks like real hardware to the runtime, so set the environment variable `MEDUSA_EVIDENCE` to `simulated` for that run.
- ASY04, ASY05, ASY06, ASY09, ASY10, PLN03 and GPU22 need a driver that hangs, races, refuses or resets on demand. `simulated` is the level that a release needs for them. Also try each on hardware and publish the result, which never blocks the release (D-13).
- Keep a case deferred until it passes at the level its release needs. After a change to the code under test, run its confirmed cases again.
- On a new machine, run the deferred checks for that machine first. Fix failures there, then repeat the affected cases on the workstation.
- Keep vendor and platform differences behind one device interface and one window interface, so that a late fix stays local.
- Share work through version control. The main clone lies on a Windows-formatted drive (D-12), so write build output to a native Linux filesystem. Never share build directories between systems.
- Run the compiler on Linux first. Cross-building a program for Windows needs the Medusa runtime for Windows. It does not need a Windows build of the compiler, which comes last (gate 11).

| Gate | Deferred check | Show first on the workstation | Confirm on |
|---|---|---|---|
| 5 | Placement on both vendors, [PLN05](cases.md#pln05) | Emulated AMD chips and simulated device lists | AMD laptop |
| 5 | Device cases from gate 4 repeated on AMD, such as [GPU02](cases.md#gpu02) and [ASY04](cases.md#asy04) | Emulated AMD chips | AMD laptop |
| 7a | Gate 7a cases on AMD | The NVIDIA GPU and llvmpipe | AMD laptop |
| 7a | [GPU16](cases.md#gpu16) | llvmpipe, which has that limit | A GPU with that limit, if available |
| 7a | Strict Vulkan shaders (7.7) | Rejection only. Neither Vulkan device on the workstation reports subnormal preservation. | A device that reports it, if available |
| 7b | [GPU11](cases.md#gpu11) with Direct3D 12 | Native and Vulkan compute on the NVIDIA GPU | Windows on NVIDIA |
| 7b | [GPU04](cases.md#gpu04), [GPU12](cases.md#gpu12), [GPU13](cases.md#gpu13), [GPU15](cases.md#gpu15) | Validate both outputs. Run Vulkan natively and Direct3D 12 on WARP. | Windows on NVIDIA, then AMD |
| 7b | [GPU10](cases.md#gpu10) | WARP in the virtual machine | Windows on NVIDIA, then AMD |
| 7b | [GPU09](cases.md#gpu09) | A simulated device without mesh shaders | A physical device without them, if available |
| 9 | [DST01](cases.md#dst01)–[DST08](cases.md#dst08) | Several processes on one machine | Workstation and laptop together |
| 10b | [UI06](cases.md#ui06) and the other UI cases on Windows | The virtual machine. The Vulkan step of UI06 waits for hardware. | Windows on NVIDIA |
| 11 | Device cases with the compiler on Windows | The virtual machine, with Direct3D 12 on WARP | Windows on NVIDIA |

Gates 1 to 4 have no deferred checks. The hardware attempts for the simulated cases above are reports, not deferred checks. A check marked "if available" does not block full closure. Report its cases at the level reached.
