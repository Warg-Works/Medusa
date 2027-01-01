//! M26.6.1: every later form is reported with its milestone, once.
//! @spec FR-54, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, within, words};
use semantics::{accepts, rejects};

/// One M8005 at the marked form that names its milestone.
fn later(cases: &mut Cases, marked: &str, milestone: &str) {
    cases.case(marked, || {
        let value = within(marked, &["M8005"]);
        let said = words(&value);
        assert!(said.contains(&format!("milestone {milestone}")), "{said}");
    });
}

#[test]
fn a_compile_time_expression() {
    rejects(
        "fn f():\n    _ = «comptime» 1 + 2\n",
        "M8005",
        &["milestone F"],
    );
}

#[test]
fn a_cast_to_an_fp8_format() {
    let mut cases = Cases::default();
    for marked in [
        "fn f():\n    x = «f8e5m2»(1)\n",
        "fn f():\n    x = «f8e4m3fn».try_from(1)\n",
        "fn f():\n    x = [«f8e5m2»(1.0)]\n",
        "fn f(a: list[int]):\n    x = «f8e4m3fn»(a[0])\n",
        "fn f():\n    x: list[«f8e5m2»] = []\n",
        "fn f():\n    x: tuple[int, «f8e4m3fn»]? = None\n",
    ] {
        later(&mut cases, marked, "D");
    }
    cases.finish();
}

#[test]
fn a_local_name_hides_the_format() {
    accepts("fn g(f8e5m2: int) -> int = f8e5m2 + 1\n");
    accepts("fn f():\n    f8e4m3fn = 1\n    _ = f8e4m3fn + 1\n");
}

#[test]
fn a_placement_or_layout_of_a_tensor() {
    let mut cases = Cases::default();
    for marked in [
        "fn f(x: tensor[f32, (2,), «device=gpu»]):\n    pass\n",
        "fn f(x: tensor[f32, (2,), «layout=tiled»]):\n    pass\n",
        "fn f(x: list[tensor[f32, (2,), «device=gpu»]]):\n    pass\n",
        "record R:\n    t: tensor[f32, (2,), «layout=tiled»]\n",
    ] {
        later(&mut cases, marked, "B");
    }
    cases.finish();
}

#[test]
fn a_library_imported_by_name() {
    let mut cases = Cases::default();
    for (marked, milestone) in [
        ("from std import «random»\n", "C"),
        ("from std import «ml»\n", "G"),
        ("from std import «grad»\n", "C"),
        ("from std import «distributed»\n", "G"),
        ("from std import «ffi»\n", "C"),
        ("import «std.random»\n", "C"),
    ] {
        later(&mut cases, marked, milestone);
    }
    cases.finish();
}

#[test]
fn the_forms_that_were_already_reported_stay_reported() {
    let head = "@kernel(workgroup=(1, 1, 1))\nfn run(n: int):\n    pass\n";
    let mut cases = Cases::default();
    for marked in [
        "@builder\ncomponent C:\n    write fn add(x: int):\n        pass\n    owned fn finish() -> int = 1\nfn f():\n    v = «C()»:\n        1\n".to_owned(),
        "trait T:\n    fn go() -> int\nrecord R:\n    x: int\n«impl» T for R:\n    fn go() -> int = 1\n".to_owned(),
        format!("{head}fn f():\n    _ = launch run(1) on «cpu» grid=(1, 1, 1)\n"),
        format!("{head}fn f():\n    _ = launch run(1) on «gpu.amd» grid=(1, 1, 1)\n"),
    ] {
        cases.case(&marked, || {
            within(&marked, &["M8005"]);
        });
    }
    cases.finish();
}
