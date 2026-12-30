# User interfaces (UI)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### User interfaces

Requirements · FR-30 · FR-31 · FR-32 · FR-33 · FR-40

#### UI.1 Architecture

`std.ui` provides native, declarative Host interfaces. A render call produces an owned description. The runtime retains mounted components, layout, focus and rendering resources across frames. Link only reachable UI services. A program without a UI dependency requires no window system or UI event loop.

| Module | Responsibility |
|---|---|
| `std.ui` | Applications, views, widgets, layout, themes, events, background jobs and animation |
| `std.window` | Displays, windows, input, surfaces and lifecycle |
| `std.graphics` | Devices, pipelines, textures, submissions and synchronization |
| `std.graphics.draw2d`, `std.graphics.scene3d` | Paths, text, images, cameras, meshes and materials |
| `std.plot` | Axes, series, charts and interaction |
| `std.ui.nodes` | Visual graphs, typed ports and execution plans |
| `std.ui.accessibility` | Semantic nodes, focus and platform actions |

A frame dispatches queued events, commits state changes, updates affected views, resolves layout and accessibility, records drawing commands and presents completed output. Dispatch and state commits run on the window's owner thread. Publish a consistent tree before dispatching another event.

#### UI.2 Declarative hierarchy

Use 1.21 for applications, windows and containers. `App` accepts windows. `Window` accepts one root. `Row`, `Column`, `Stack` and `Grid` accept ordered children. Leaf constructors produce views. A child may also be a component implementing `Widget`. The parent takes ownership of each installed child. Reject invalid child types and statically invalid counts. Check dynamic counts before committing the tree.

The following single-file program displays a counter.

```medusa
from std.ui import App, Window, Widget, View, Column, Row, Text, Button

record CounterState:
    count: i64 = 0

component Counter implements Widget:
    @state
    state: CounterState = CounterState()

    write fn increment():
        self.state.count += 1

    write fn decrement():
        self.state.count -= 1

    write fn reset():
        self.state.count = 0

    public read fn render() -> View:
        return Column(spacing=16, padding=24):
            Text($"Count: {self.state.count}", size=32)
            Row(spacing=8):
                Button("-", on_click=self.decrement)
                Button("Reset", on_click=self.reset)
                Button("+", on_click=self.increment)

fn main():
    App():
        Window(title="Counter", width=400, height=300):
            Counter()
```

Clicking `+` twice, `-` once and `Reset` displays 1, 2, 1 and 0. Each click changes the same mounted record. Updating the text preserves the three buttons and their focus.

#### UI.3 Components, state and identity

`Widget` requires `read fn render() -> View`. Store persistent application state in records under OOP.2. Render may read tracked inputs and construct descriptions. Prohibit state mutation, I/O, suspension and device submission during render. Returned descriptions must own their data or hold valid shared resources. A render loan ends before event dispatch.

Match children within a parent by type and key, or by type and call site when unkeyed. A call site inside a loop also uses its iteration index. Adding or removing a conditional child therefore leaves its siblings mounted. Set a key with a `key(value):` block around one child. Keys must be stable, hashable values. Reject duplicate sibling keys before replacing any child. Reordering keyed rows preserves their state, selection and focus. Use explicit keys for reorderable data. A changed type or key creates a new mount generation.

Mark each record that a widget owns with `@state`. Every other field is an input from the parent. On a match, keep the `@state` fields and replace every input with its value in the new description, using the default for an omitted one. A value supplied for a `@state` field only initializes it at mount. Reject writes by a widget to its own inputs.

Track reads of state fields, inputs and inherited settings. A committed write invalidates dependent views. If the dependency set is unknown, invalidate the enclosing component. Coalesce invalidations before layout and update only changed properties.

#### UI.4 Events and ownership

Route input to the focused, captured or hit-tested target. Dispatch capture from root to parent, then the target, then bubble from parent to root. Stopping propagation ends traversal. Preventing the default action suppresses the widget's built-in response. Queue reentrant events until the current dispatch finishes.

An event parameter of type `Action[T]` accepts a compatible function, a lifetime-safe closure or a method of the mounted component. `Action[unit]` takes no arguments. Other handlers take one payload of type `T`. Handlers return `unit`. Reject consuming receivers for repeatable events.

In an action slot, lower `self.increment` to the mount identity, generation and checked method entry. Lower a closure that uses `self` in the same way. Evaluate its other captures during render and store them by value, with `move` for a noncopyable owner. Thus `() => self.select(item.id)` binds the identifier of one row. The binding holds no receiver loan. At dispatch, validate both the event target and the receiver against their mount generations. Acquire the required receiver access, invoke the method or closure and release access before the next handler. Drop events for removed or replaced targets. Ordinary bound methods still follow OOP.6 and 1.20. An escaping closure cannot retain a temporary render borrow.

An `Action` is a copyable handle that a parent can pass to its children. Calling one queues the event like any reentrant event and returns `unit`.

```medusa
from std.ui import Action, Button, Column, Row, Text, View, Widget, key

record Todo:
    id: int
    title: str

record TodoState:
    items: list[Todo]
    selected: int? = None

component TodoRow implements Widget:
    id: int
    title: str
    on_select: Action[int]

    public read fn render() -> View:
        return Row(spacing=8):
            Text(self.title.copy())
            Button("Select", on_click=() => self.on_select(self.id))

component TodoList implements Widget:
    @state
    state: TodoState

    write fn select(id: int):
        self.state.selected = Some(id)

    public read fn render() -> View:
        return Column(spacing=4):
            for item in self.state.items:
                key(item.id):
                    TodoRow(item.id, item.title.copy(), on_select=self.select)
```

Clicking `Select` calls `TodoList.select` with the identifier of that row. Reordering `items` keeps every row mounted.

#### UI.5 Layout and positioning

Lengths use logical pixels unless explicitly expressed as fractions or percentages. Measure under parent minimum and maximum constraints. Arrange children within the resulting bounds. Scale to physical pixels at the surface boundary and round shared edges consistently.

| Container | Rule |
|---|---|
| `Row`, `Column` | Lay out along the horizontal or vertical axis. Subtract padding, gaps and fixed sizes. Divide positive free space by flex weight. |
| `Grid` | Resolve fixed tracks, then intrinsic tracks, then fractional tracks from remaining space. |
| `Stack` | Overlay aligned children in declaration order. Hit-test in reverse paint order. |
| `Scroll` | Constrain the viewport and allow content to extend on enabled axes. Clip to the viewport. |

Resolve percentages against a definite parent extent. Reject cyclic dependencies without a finite solution. Respect minimum sizes on overflow. Apply the container's declared clip or scroll policy. Exclude clipped regions from hit testing.

#### UI.6 Styles and themes

Resolve each property in increasing precedence from widget defaults, inherited theme, matching state rules and explicit local values. Later rules at equal precedence win. Type-check lengths, colors, fonts and brushes. A layout property change triggers measurement. A paint-only change preserves layout. Propagate display scale, contrast and text-size changes to affected descendants.

#### UI.7 Standard widgets

Provide text, images, buttons, inputs, toggles, sliders, progress indicators, menus, tabs, lists, tables and dialogs. Expose focus, enabled state and semantic actions consistently across keyboard, pointer and accessibility input. Disabled controls cannot activate.

`Slider` requires finite ordered bounds. Clamp interaction to the range and send the proposed value to `on_change`. A bound value changes when its owner commits the update. A determinate `ProgressBar` requires a positive maximum. Virtualized lists preserve item identity by key when recycling visual rows.

#### UI.8 Windows and displays

`App():` accepts one or more `Window` blocks. It opens the windows, runs the native event loop on the owner thread and returns `unit` after the last window closes. `try_app():` returns `result[unit, WindowError]` for recoverable setup or presentation failures. The infallible form traps on those failures. A `Window(...):` block describes a window and its root without opening it. A handler can call `open_window(move window)` to open another window on the same loop. It returns `result[WindowHandle, WindowError]`, and `close()` on the handle starts the close sequence below. Reject nested event loops.

| Surface | Default renderer order when the project omits `graphics` |
|---|---|
| Windows | Direct3D 12, Vulkan, software |
| Linux | Vulkan, software |
| Offscreen | Compatible offscreen GPU surface, then software |

For automatic UI selection, try packaged GPU variants in the configured order, then software if all required operations are supported. Software uses the CPU and requires no GPU driver. The entry compute target under 6.1 does not choose a window renderer. Specify `renderer="software"`, `renderer="directx12"` or `renderer="vulkan"` on `Window` to require one renderer. A requested GPU backend must be packaged. A required GPU feature excludes incompatible software paths. Apply 7.7 to GPU variants. Offscreen rendering requires no display server.

On Linux, `std.window` uses Wayland directly and requires no X11 server. An X11 backend is optional. Wayland leaves several choices to the compositor.

- Pace frames with the compositor's frame callbacks. A hidden window keeps its size but may receive no callbacks, so pause its rendering. Never block the owner thread waiting for a frame.
- Let the compositor place windows. Treat a requested position as a hint on every platform.
- Apply the compositor's fractional scale and round at the surface boundary (UI.5).
- Request server-side decorations. Draw a title bar if the compositor declines.

Report changes to size, scale, focus, display and surface availability. Suspend presentation for zero-sized or hidden surfaces. Recreate dependent targets on resize and retain in-flight resources until completion. On close, stop new input, invalidate event targets, cancel and drain owned tasks, then release the surface under UI.16.

#### UI.9 Animation

Sample active transitions from a monotonic frame timestamp. Use the same timestamp for all views in a frame. For positive duration, clamp elapsed time divided by duration to `[0, 1]` before easing. A zero duration selects the endpoint immediately. Reject negative durations. Interpolate supported properties in their declared space. A replacement starts from the current sampled value. Honor reduced-motion settings and stop scheduling frames when idle.

#### UI.10 Drawing and scenes

`std.graphics.draw2d` records paths, text, images, gradients, clips and affine transforms. Preserve painter order for overlapping transparent draws. Use premultiplied alpha for compositing. Declare color spaces at image and surface boundaries.

`std.graphics.scene3d` draws indexed meshes with explicit camera, transform, material, depth and lighting state. Compose scene output into a view through a compatible target or an explicit copy. Declare producer and consumer access under 7.3. A CPU readback requires completion and visibility.

#### UI.11 Scientific visualization

`std.plot` accepts typed series and tensor views with explicit axis mappings. Validate lengths, units, domains and scale constraints before drawing. Render missing or nonfinite line samples as gaps. Preserve source indices for inspection. Downsampling affects display only. A plot must retain a valid data loan, immutable snapshot or versioned resource until the draw completes.

```medusa
from std.ui import View, Column, Text, ProgressBar
from std.plot import LineChart

record TrainingSnapshot:
    epoch: u32
    epochs: u32
    loss: f32
    history: list[f32]

fn training_panel(owned report: TrainingSnapshot) -> View:
    return Column(spacing=12):
        Text($"Epoch {report.epoch} of {report.epochs}")
        Text($"Loss: {report.loss:.4f}")
        ProgressBar(value=report.epoch, maximum=report.epochs)
        LineChart(data=move report.history, title="Training loss")
```

The worker publishes a completed snapshot with `epochs > 0`. The chart consumes its history. Training can continue in separate storage without invalidating the displayed series.

#### UI.12 Visual node graphs

`std.ui.nodes` separates editor state from computation. Nodes expose typed input and output ports. `connect(output, input)` produces an edge description. A `NodeGraph` block registers connected endpoints by identity and accepts standalone nodes. Its result owns the graph and can be mounted as a widget. Reusing an endpoint handle refers to the same node.

```medusa
from std.ui.nodes import NodeGraph, connect

graph = NodeGraph():
    loader = ModelLoader("model.safetensors")
    prompt = TextEncoder("A mountain landscape")
    sampler = Sampler(steps=30)
    decoder = ImageDecoder()
    preview = ImagePreview()

    connect(loader.model, sampler.model)
    connect(prompt.embeddings, sampler.conditioning)
    connect(sampler.latent, decoder.latent)
    connect(decoder.image, preview.image)
```

The five node constructors in this fragment are application-defined. Validate port direction, required inputs, single-producer constraints, dtype, shape, placement and acyclic dependencies before execution. Reject known mismatches statically. Validate dynamic edits against a candidate graph and preserve the last valid graph on failure. Guard unknown dimensions before consuming data.

Schedule independent nodes under chapter 6. Cache only reusable outputs by operation identity, parameters, input versions, numerical policy, device compatibility and explicit random stream position. Invalidate changed computations and their dependents. Moving a node on the canvas affects only layout. Releasing cached device storage follows 5.3.

Serialize a versioned graph of node types, stable IDs, parameters, edges and separate editor metadata. Resolve node types against registered implementations and revalidate on load. Static graphs use the AOT planner. Edited graphs can invoke packaged operations with JIT disabled. Optional JIT specialization follows 6.6.

#### UI.13 Asynchronous work and priorities

The UI loop owns a task group for each mount. A synchronous handler submits work to that group through `std.ui.submit`, which transfers a task and returns a copyable `Job` handle.

| Argument | Contract |
|---|---|
| `work` | A `task[T]`. For a job that reports progress, a function that takes a `Progress[P]` and returns a `task[T]`. |
| `on_done` | An `Action[T]` that receives the completion value. Required unless `T` is `unit`. |
| `on_progress` | An optional `Action[P]` that receives the latest progress value. |
| `on_cancel` | An optional `Action[unit]` for a job cancelled while its mount exists. |

`Progress[P]` is a copyable handle that workers may share. `progress.send(value)` never blocks. `job.cancel()` requests cancellation under 5.1. Each job delivers at most one of `on_done` and `on_cancel`. The executor manages spawning and joining under 5.1. Workers receive owned inputs or permitted shared handles. Cross-thread values must satisfy 5.2. Never hold a component write loan across suspension.

Give each job one delivery slot for progress and one for its outcome. A newer progress value replaces an undelivered one. The outcome always has its own slot, so a worker never waits for the owner thread. Dispatch on the owner thread after checking the mount generation and job ID. On removal, cancel children, drain completions and release undeliverable payloads.

```medusa
from std.ui import Button, Column, Job, Text, View, Widget, submit

record TrainingState:
    epoch: u32 = 0
    message: str = "Ready"
    job: Job? = None

component TrainingView implements Widget:
    @state
    state: TrainingState = TrainingState()

    write fn start():
        self.state.job = Some(submit(progress => train_model(progress), on_progress=self.show, on_done=self.finish))

    write fn stop():
        match self.state.job:
            case Some(job):
                job.cancel()
            case None:
                pass

    write fn show(epoch: u32):
        self.state.epoch = epoch

    write fn finish(outcome: result[unit, TrainError]):
        self.state.job = None
        match outcome:
            case Ok(_):
                self.state.message = "Finished"
            case Err(error):
                self.state.message = $"Failed: {error}"

    public read fn render() -> View:
        return Column(spacing=8):
            Text($"Epoch {self.state.epoch}. {self.state.message}")
            Button("Start", on_click=self.start)
            Button("Stop", on_click=self.stop)
```

Here `train_model` is an application-defined `async fn` that takes a `Progress[u32]` and returns `result[unit, TrainError]`.

`@priority(interactive)`, `@priority(compute)` and `@priority(background)` classify host tasks and eligible submissions. Prefer ready input and presentation work, then compute, then background work. Use bounded service intervals for lower priorities when work is ready and resources permit. Priorities cannot override dependency order, placement, safety, deterministic schedules or numerical policy. Device preemption and frame deadlines are not guaranteed.

#### UI.14 Accessibility and internationalization

Publish a semantic tree with stable identities, roles, names, values, bounds, state and supported actions. Preserve logical focus order across updates. Restore focus to a valid ancestor or next eligible control after removal. Support keyboard traversal, screen readers, text composition, bidirectional layout, locale-aware formatting and font fallback. Text edits respect grapheme boundaries. Custom controls must expose equivalent actions and focus behavior. Publish the tree through AT-SPI on Linux and UI Automation on Windows. Compose text through the Wayland text-input protocol on Linux and Text Services Framework on Windows.

#### UI.15 Custom widgets and shaders

A custom `Widget` implements the same rendering, lifetime and event contracts as a built-in control. A drawing widget declares its bounds, input behavior, semantic role, resources and pipeline. Validate custom shader interfaces under 7.5–7.7. A custom shader requires a compatible GPU backend or an explicitly provided software implementation. Reject a required unsupported effect before presenting a partial frame.

#### UI.16 Resource lifetime and performance

Cache layout, glyphs, pipelines and reusable draw data by their actual dependencies. Invalidate affected entries on changes to content, scale, fonts, theme or device generation. Batch only compatible draws that preserve visible ordering. Bound caches by configured memory budgets.

Unmounting invalidates callbacks immediately. Reclaim backing resources only after outstanding loans, tasks and device events complete. Device loss invalidates dependent resources. Recreate from valid sources or surface a failure under 6.5. Never replay partially completed state changes. Expose input latency, frame times, redraw counts, queue depth and live resource bytes through profiling.

#### UI.17 Changing a running interface

A development build of a UI program can take over changed source while it runs, with `medusa run --reload`. Check the whole package first. When it has an error, the old program goes on and the error is shown. Otherwise drain or cancel the outstanding work of changed components under UI.13 and 5.3, then mount the new tree. State stays where the identity (UI.4) and the type of the state are the same. Any other state starts new, and the report names it. When a change cannot be taken over, such as another entry or layout of a shared type, restart the program and say so. A release build contains none of this.
