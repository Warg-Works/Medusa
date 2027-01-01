//! M26.13.2: a later form is named in every type position.
//! @spec FR-54, NFR-2
mod every;
mod semantics;
mod support;
use every::{Cases, answer, within, words};
use semantics::Example;

/// One M8005 at the marked form, which names its milestone.
fn later(cases: &mut Cases, marked: &str, milestone: &str) {
    cases.case(marked, || {
        let value = within(marked, &["M8005"]);
        let said = words(&value);
        assert!(said.contains(&format!("milestone {milestone}")), "{said}");
    });
}

#[test]
fn an_fp8_format_as_the_operand_of_a_type_function() {
    let mut cases = Cases::default();
    for format in ["f8e5m2", "f8e4m3fn"] {
        for form in [
            "sizeof(«@»)",
            "sizeof(list[«@»])",
            "sizeof(tuple[int, «@»])",
            "sizeof(dict[str, «@»])",
            "alignof(«@»)",
            "alignof(list[«@»])",
            "parse[«@»](\"1\")",
            "bitcast[«@»](1.0)",
            "«@».max",
        ] {
            let form = form.replace('@', format);
            later(&mut cases, &format!("fn f():\n    _ = {form}\n"), "D");
        }
        later(
            &mut cases,
            &format!("fn id[T](v: T) -> T = v\nfn f():\n    _ = id[«{format}»](1)\n"),
            "D",
        );
    }
    cases.finish();
}

#[test]
fn an_fp8_format_as_a_type_argument_of_a_list() {
    let mut cases = Cases::default();
    for format in ["f8e5m2", "f8e4m3fn"] {
        let marked = format!("fn f():\n    _ = list[«{format}»]()\n");
        cases.case(&marked, || {
            let example = Example::new(&marked);
            let found = answer(&example.source);
            let named: Vec<_> = found
                .messages
                .iter()
                .filter(|(code, ..)| *code == "M8005")
                .collect();
            assert_eq!(named.len(), 1, "{:?}", found.messages);
            assert_eq!(named[0].1, example.primary[0], "{:?}", found.messages);
            assert!(!found.codes().contains(&"M2002"), "{:?}", found.messages);
        });
    }
    cases.finish();
}

#[test]
fn a_local_name_hides_the_format() {
    let mut cases = Cases::default();
    for source in [
        "fn f():\n    f8e5m2 = 1\n    _ = sizeof(f8e5m2)\n",
        "fn f():\n    f8e5m2 = 1\n    _ = f8e5m2.max\n",
        "fn g(f8e4m3fn: int) -> int = f8e4m3fn.max\n",
        "fn g(f8e4m3fn: int):\n    _ = alignof(f8e4m3fn)\n",
    ] {
        cases.case(source, || {
            let found = answer(source);
            assert!(!found.codes().contains(&"M8005"), "{:?}", found.messages);
        });
    }
    cases.finish();
}

#[test]
fn a_placement_or_layout_inside_any_type_position() {
    let mut cases = Cases::default();
    for option in ["device=gpu", "layout=tiled"] {
        for form in [
            "tensor[f32, 3, «@»](1)",
            "tensor[f32, (3,), «@»](1)",
            "sizeof(tensor[f32, (3,), «@»])",
            "alignof(tensor[f32, (3,), «@»])",
            "sizeof(list[tensor[f32, (3,), «@»]])",
            "parse[tensor[f32, (3,), «@»]](\"1\")",
        ] {
            let form = form.replace('@', option);
            later(&mut cases, &format!("fn f():\n    x = {form}\n"), "B");
        }
        later(
            &mut cases,
            &format!("fn f():\n    x: list[tensor[f32, (3,), «{option}»]] = []\n"),
            "B",
        );
    }
    cases.finish();
}

#[test]
fn each_form_has_its_own_message() {
    let marked = "fn f():\n    x = tensor[f32, (3,), «device=gpu», «layout=tiled»](1)\n";
    let example = Example::new(marked);
    let found = answer(&example.source);
    assert_eq!(found.codes(), ["M8005", "M8005"], "{:?}", found.messages);
    for (message, mark) in found.messages.iter().zip(&example.primary) {
        assert_eq!(&message.1, mark, "{:?}", found.messages);
    }
}
