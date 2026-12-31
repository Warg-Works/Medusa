//! CLI12 distinguishes later constructs from unknown attributes and ordinary names.
//! @spec FR-54, NFR-2
mod semantics;
mod support;
use semantics::{accepts, rejects};

#[test]
fn cli12_names_the_attribute_and_the_planned_release() {
    for (name, cause) in [
        (
            "@proc_macro",
            "Procedural macros are planned for milestone F.",
        ),
        (
            "@vertex",
            "Vertex shaders are planned for Vulkan in milestone D and Direct3D 12 in milestone E.",
        ),
    ] {
        let error = rejects(
            &format!("«{name}»\nfn example():\n    pass\n"),
            "M8005",
            &[name],
        );
        assert_eq!(
            error["message"],
            format!("{name} is unsupported in this release")
        );
        assert_eq!(error["cause"], cause);
    }
}

#[test]
fn unknown_is_different_from_planned() {
    for name in ["@vertx", "@runtime"] {
        let error = rejects(
            &format!("«{name}»\nfn example():\n    pass\n"),
            "M8006",
            &[name],
        );
        assert_eq!(error["message"], format!("Unknown attribute {name}"));
        assert!(!error.to_string().contains("milestone"));
    }
}

#[test]
fn later_forms_are_recognized_at_their_grammatical_position() {
    for (attribute, milestone) in [
        ("@target(cpu)", "B"),
        ("@no_transfer", "B"),
        ("@priority(compute)", "H"),
        ("@jit", "F"),
        ("@reflect", "F"),
        ("@link(library=\"lib\")", "C"),
        ("@compare", "B"),
        ("@budget(heap_allocations=1)", "B"),
    ] {
        rejects(
            &format!("«{attribute}»\nfn example():\n    pass\n"),
            "M8005",
            &[&format!("milestone {milestone}")],
        );
    }
    for (source, milestone) in [
        ("alias Tiny = «f8e5m2»\n", "D"),
        ("alias Tiny = «f8e4m3fn»\n", "D"),
        ("fn main(«target=gpu»):\n    pass\n", "B"),
        ("fn run():\n    «on gpu»:\n        pass\n", "B"),
        ("«extern» \"C\" fn get() -> int\n", "C"),
        ("«comptime» fn get() -> int = 1\n", "F"),
        ("import «std.syntax»\n", "F"),
        ("import «std.grad»\n", "C"),
        ("import «std.ml»\n", "G"),
        ("import «std.ffi»\n", "C"),
        ("import «std.service»\n", "C"),
        ("import «std.data»\n", "C"),
        ("import «std.random»\n", "C"),
        ("import «std.distributed»\n", "G"),
    ] {
        rejects(source, "M8005", &[&format!("milestone {milestone}")]);
    }
}

#[test]
fn ordinary_spellings_and_supported_syntax_do_not_trigger_release_errors() {
    accepts(
        "fn main(target=cpu):\n    # @proc_macro on gpu\n    vertex = '@vertex'\n    extern = 2\n    jit = extern\n    gpu = 'std.ffi'\n    print(vertex, gpu, jit)\n",
    );
    accepts(
        "@kernel(workgroup=(1, 1, 1))\nfn run(n: int):\n    pass\nfn submit():\n    outcome = launch run(1) on gpu grid=(1, 1, 1)\n",
    );
    accepts("@test\n@budget(heap_allocations=0)\nfn test_value():\n    pass\n");
}
