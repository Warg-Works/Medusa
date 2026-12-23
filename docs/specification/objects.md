# Object model (OOP)

Part of the [Medusa specification](../specification.md). Clause numbers are fixed.

### Object model

Requirements · FR-12 · FR-13 · FR-14 · FR-15

#### OOP.1 Foundational model

Components act on data held in records. Compose behavior through traits and delegation. Only records support field inheritance. Functions, bound methods and constrained type values are first class. None requires dynamic dispatch or heap allocation by default.

#### OOP.2 Record-backed component state

Persistent application data belongs in records. A component may own, borrow or share multiple records, bind services and resource handles directly, or remain stateless. A widget declares its inputs as direct fields (UI.3). Local variables need no record.

```medusa
record CounterState:
    value: int = 0

component Counter:
    state: CounterState

    public:
        write fn increment():
            self.state.value += 1

        fn get() -> int:
            return self.state.value

fn main():
    counter = Counter(CounterState())
    counter.increment()
```

`state: CounterState = CounterState()` supplies a default. `state = record:` introduces an anonymous record with indented fields. Components may also declare named local records. Borrowed state uses `ref[T]` or `ref[write T]` and cannot outlive its source.

#### OOP.3 Construction

Generate constructors for records and components without custom initializers. Required fields follow declaration order. Supply defaulted fields by name or evaluate their defaults independently per instance. Owning fields take values under 3.2, as in `Counter(move existing_state)`. Validate field and record predicates before publication.

Only components may define or overload `fn init(...)`. A fallible `fn init(...) -> result[unit, E]` makes construction return `result[Self, E]`. `init` and `drop` always have exclusive access to `self`. Failure mode alone cannot distinguish overloads. Reject escape, callbacks exposing partial state and whole-instance calls before initialization completes. On failure drop only initialized fields.

#### OOP.N1 Terminology

`record`, `component`, `trait` and `fn` declare data, behavior, capabilities and functions respectively. Contracts describe declaration obligations. There is no `contract` keyword.

#### OOP.4 Cleanup

Only components may define a destructor, `fn drop():`. Invoke it once with all fields valid before field destruction (3.12). A record releases its owned fields recursively. Dropping a borrowed field releases only that reference. A shared field releases one handle (3.7).

#### OOP.5 Encapsulation

Module declarations default to package visibility (`internal`). Record fields default to public within the record's visibility. Component members default to private. Private members are accessible only within their declaration scope. Trait requirements inherit trait visibility. An exported signature cannot expose a less visible type.

Plain `public` fields permit reads and validated writes. `public read` limits external access to reads. `public write` explicitly permits updates. Ordinary field updates require exclusive access. Interior mutation follows 3.9. A record-wide `where` predicate binds the named fields. Validate all affected predicates before commitment. `replace_fields(record_value, low=a, high=b)` checks one joint update and returns a result. Failure preserves the old value. Reject mutable projections that could bypass validation.

#### OOP.5.1 Visibility syntax

Apply `public`, `private` or `internal` to one declaration or group declarations under `public:`, `private:` or `internal:`. Groups end at dedent and introduce no namespace. Visibility and access groups may nest in either order. Reject duplicate or conflicting modifiers on one axis. Method modifier order is visibility, `override`, receiver access or classification, `async` or `unsafe`, then `fn`. Reject access modifiers on static methods.

A component method implementing a requirement must be visible to all callers of the trait on that component. A trait-specific block exposes its entries through the trait's visibility.

#### OOP.6 Instance methods

Instance methods implicitly receive `self`. Use `self.member` for instance members. For private and internal methods, infer receiver access as read, write or owned based on use. A `public` method reads `self` unless marked `write` or `owned`. An implementation of a trait method takes its access from the trait under 3.2. Reject a body that needs more than its declared access. A method taking a read loan may perform only the interior mutations defined in 3.9. Binding a method as a function captures its receiver with those permissions under 1.20. A mounted method in an action slot uses the dispatch rule in UI.4. Protect the whole receiver unless an exported field summary permits narrower access. Concurrent calls require compatible effects across all arguments, captures and receiver regions.

#### OOP.7 Type-associated methods

A method that needs a receiver directly, indirectly or by trait obligation is an instance method. Otherwise infer `static` for private and internal methods. A `public` method is an instance method unless marked `static`. Validate explicit `static fn` or `instance fn` against the body and obligations. `Self` denotes the concrete enclosing type. `Type.method` binds a static method without constructing an instance. Classification is part of the public contract and implies neither purity nor device eligibility. Records cannot declare methods.

#### OOP.8 Data inheritance

`record Employee inherit Person, Contact:` extends fields at compile time. Each base supplies all fields unless `include` selects a subset, as in `include Contact.email`. Rename with `rename Person.id as person_id`. Preserve types, defaults, access and constraints. Reject cycles and selections that discard an invariant on a retained field. An explicit `override` may replace a field default subject to the same constraints.

#### OOP.9 Field conflicts and projection

Merge compatible paths to the same original field. Resolve distinct origins sharing a name or incompatible inherited definitions by selection or renaming. Declaration order never resolves conflicts.

Only a complete inherited base may project implicitly for reading. Matching unrelated fields confer no conversion. A borrowed projection maps fields without copying or assuming contiguous layout. A writable projection must preserve every derived invariant (OOP.5). `project[Base](move derived)` consumes its source under the move rules. `project[Base](derived.copy())` consumes an independent copy. Drop unused fields under 3.12.

#### OOP.10 Traits and capability interfaces

Declare conformance on a component with `implements Trait`, or for any type in an external `impl` block (OOP.15). Matching signatures alone confer no capability. Traits can require methods, supply defaults and declare associated types or constants. An associated type can have bounds, as in `type Output: Numeric`. They store no instance data. `trait Trainable requires Predictor:` requires every Predictor obligation. Reject cycles. Bind each associated member exactly once per capability.

```medusa
trait Predictor:
    type Input
    type Output

    fn predict(x: Self.Input) -> Self.Output

fn infer[M: Predictor](model: M, x: M.Input) -> M.Output:
    return model.predict(x)
```

In a Predictor implementation, `type Input = tensor[f32, (28, 28)]` and `type Output = tensor[f32, (10,)]` bind existing types. A `(32, 32)` input fails shape checking. An associated constant such as `WIDTH: int` requires a compile-time value.

#### OOP.11 Access for required trait methods

Bodyless trait methods default to instance methods unless marked `static`. An unmarked required instance method borrows `self` for reading. `write` requires exclusive access and `owned` consumes the receiver. Apply modifiers individually or in indented groups. Methods with bodies follow OOP.6, using the visibility of the trait.

```medusa
trait Model:
    fn predict(x: f32) -> f32

    write:
        fn train(x: f32, target: f32)
        fn reset()

    owned fn into_weights() -> list[f32]

    fn predicts_positive(x: f32) -> bool:
        return self.predict(x) >= 0.5
```

Implementation bodies need no repeated access modifiers. Incrementing an ordinary counter in `predict` violates its read contract. A read-only body may satisfy a write requirement. Trait callers still grant exclusivity. An owned entry consumes the receiver even if its body only reads it.

#### OOP.12 Overrides and independent trait implementations

Select the implementation for each pair of trait and target type (OOP.15–OOP.16). Resolve its methods by trait identity, name and signature, independent of declaration order. Check parameter and return types, access, lifetimes, errors, effects and numerical policy against every satisfied requirement.

1. Merge equivalent paths to the same original default. Independent declarations remain distinct.
2. Bind trait-specific implementations to their own entries first. Apply compatible component-wide methods to remaining matching entries. Apply delegation (OOP.13), then defaults. Reject unsatisfied requirements.
3. Implement a required method with `fn`. Replacing any matching default requires `override fn`. Reject `override` without a matching default. One override can satisfy multiple compatible entries. A method cannot replace a default through an incompatible signature.
4. Resolve an unqualified call to a matching component method, an explicit `use Trait.method` selection or the sole applicable implementation. Reject competing selectors, a selector competing with a component method, or any remaining ambiguity. A selector changes only unqualified lookup.
5. `server.Database.connect()` calls the effective Database entry. A generic call uses its bound's entry. Qualify ambiguous bounds. Inside an implementation, `Trait.method(self)` calls that original default directly. Reject a direct call without a default or without sufficient permissions.

```medusa
trait Database:
    write fn connect()

trait Network:
    write fn connect()

component Server implements Database, Network:
    use Database.connect

    Database:
        fn connect():
            print("Database connected")

    Network:
        fn connect():
            print("Network connected")

fn main():
    server = Server()
    server.connect()
    server.Network.connect()
```

Removing `use Database.connect` makes only the first call ambiguous. The second always calls Network.

Defaults never run in combination implicitly. A combining override specifies each call in order. Check each against prior moves and outstanding loans.

```medusa
trait LossTracker:
    write fn clear_loss()

    write fn reset():
        self.clear_loss()

trait AccuracyTracker:
    write fn clear_accuracy()

    write fn reset():
        self.clear_accuracy()

record TrainingState:
    loss: f64 = 0.0
    accuracy: f64 = 0.0

component Trainer implements LossTracker, AccuracyTracker:
    state: TrainingState = TrainingState()

    public:
        fn clear_loss():
            self.state.loss = 0.0

        fn clear_accuracy():
            self.state.accuracy = 0.0

        override fn reset():
            LossTracker.reset(self)
            AccuracyTracker.reset(self)
```

Both trait entries call the combined override. It clears loss before accuracy.

#### OOP.13 Composition and delegation

`delegate Predictor to model` forwards that capability and its associated bindings to an accessible dependency. The enclosing component must declare `implements Predictor`. `delegate model.predict as classify` forwards one method, private unless exported. No wildcard forwarding.

A delegated trait forwards the dependency's effective entries. A local replacement of a default still needs `override`. Reject cycles and competing providers. Check forwarding like a direct call, including access, consumption, visibility, effects and result lifetimes. A read-only dependency cannot forward an operation that requires mutable access.

#### OOP.14 Dispatch and type values

Dispatch statically unless explicitly requested with `dyn`. Bind all associated types required by dynamic calls, as in `dyn Predictor[Input=Image, Output=u32]`. A borrowed dynamic handle carries a data pointer and method table. Owning handles require explicit storage and destruction metadata. Only owning handles may consume the receiver. Table layout is compiler-private.

Dynamic entries need a fixed calling convention and representable argument and result layouts after binding. Exclude static methods, unbound generic methods and unsized `Self` returns. A `type[T]` value supports statically checked factories. Runtime selection among unrelated product types requires a tagged union or a common dynamic interface.

#### OOP.15 External and conditional trait implementations

A module-level `impl Trait for Type:` supplies a trait outside the type's declaration. The target may be a component, record, enum, distinct type or built-in type. The package must define the trait or the target, so only the trait's package can implement it for a built-in type. Resolve aliases before checking ownership. Records, enums and distinct types still declare no methods of their own. Record inheritance does not carry implementations over. A refinement uses those of its base, except for a trait with a method that writes or returns a `Self` value, because the result could break the predicate. An implementation may bind associated members and implement trait methods. It adds no fields and grants no access to private members outside their declaring scope. Methods inherit trait visibility. Reject a visibility modifier on `impl`.

Bind every implementation parameter through the trait or target type. Require all generic bounds, parent traits and any compile-time `where` condition. A generic caller must prove conformance from its declared constraints. Reject circular proofs. Check all inline and external declarations across the resolved package graph. Import order cannot select an implementation.

```medusa
trait Width:
    static fn width() -> int

component Scalar implements Width:
    public static fn width() -> int = 1

component Pair[T]:
    pass

@label(pair_width)
impl[T: Width] Width for Pair[T]:
    static fn width() -> int = 2 * T.width()

@specializes(pair_width)
impl Width for Pair[Scalar]:
    static fn width() -> int = 2
```

`Pair[Scalar].width()` selects the specialized body. `Pair[Pair[Scalar]].width()` uses the general body and returns 4. Reject `Pair[T].width()` if `T` does not implement `Width`.

#### OOP.16 User-defined specialization precedence

`@label(name)` assigns a package-unique identifier to a generic function or external implementation. `@specializes(name)` identifies the single immediate parent of a child in that package. A child can carry its own label. The compiler must prove that the child's type pattern and static constraints select a strict subset of the parent's cases. Reject equal domains, cycles and unproven containment.

- A function child implements the same name and substituted signature. Type-check each body against its own bounds. A trait child supplies a complete implementation of the same trait and preserves the parent's associated bindings after substitution.
- Within one function family or trait-target pair, every overlapping pair must lie on one explicit ancestor chain. Reject unordered overlap, including an overlap with inline conformance. Treat unknown disjointness as overlap.
- At instantiation select the deepest applicable child, otherwise the root. Preserve the parent contract, including access, effects, errors and numerical policy. Bind `dyn` entries when constructing the handle. Placement and runtime profiling cannot change this selection.
