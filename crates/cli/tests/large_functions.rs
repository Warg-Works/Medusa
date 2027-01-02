//! M4.5.3: large functions take time in proportion to their size.
//! @spec FR-11, NFR-1
use report::Source;
use std::time::{Duration, Instant};

/// The shortest time of three checks of a program without a message. `all` also asks for
/// the ownership check, else names and types alone.
fn time(source: &str, all: bool) -> Duration {
    let file = Source::new("main.dusa", source);
    let parsed = syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty(), "invalid fixture");
    (0..3)
        .map(|_| {
            let start = Instant::now();
            let checked = match all {
                true => check::check(&file, &parsed),
                false => check::types(&file, &parsed),
            };
            let time = start.elapsed();
            assert!(
                checked.diagnostics.is_empty(),
                "{:?}",
                checked.diagnostics.first().map(|d| (d.code, &d.message))
            );
            if all {
                assert!(checked.left_out().is_empty(), "left out");
            }
            time
        })
        .min()
        .unwrap()
}

/// Under 10 seconds, and at most 2.5 times as long for twice the size.
fn grows_in_proportion(name: &str, size: usize, build: impl Fn(usize) -> String) {
    let (half, whole) = (time(&build(size / 2), true), time(&build(size), true));
    println!("{name}: {half:?} for {}, {whole:?} for {size}", size / 2);
    assert!(whole < Duration::from_secs(10), "{name}: {whole:?}");
    // Times of a few milliseconds say nothing about the growth.
    let floor = Duration::from_millis(40);
    assert!(
        whole.as_secs_f64() <= 2.5 * half.max(floor).as_secs_f64(),
        "{name}: {half:?} for {}, {whole:?} for {size}",
        size / 2
    );
}

fn owners(count: usize) -> String {
    let mut source = String::from("fn f():\n");
    for i in 0..count {
        source.push_str(&format!("    a{i} = [1]\n"));
    }
    for i in 0..count {
        source.push_str(&format!("    b{i} = a{i}\n"));
    }
    source
}

fn branches(count: usize) -> String {
    let mut source = String::from("fn f(c: bool):\n");
    for i in 0..count {
        source.push_str(&format!(
            "    a{i} = [1]\n    b{i} = [2]\n    if c:\n        x{i} = a{i}\n    else:\n        y{i} = b{i}\n"
        ));
    }
    source
}

fn loops(count: usize) -> String {
    let mut source = String::from("fn f(c: bool):\n");
    for i in 0..20 {
        source.push_str(&format!("    v{i} = [1]\n"));
    }
    for i in 0..count {
        source.push_str("    while c:\n");
        for v in 0..20 {
            source.push_str(&format!("        v{v} = v{v}.copy()\n"));
        }
        source.push_str(&format!(
            "        w{i} = v{}\n        v{} = w{i}\n",
            i % 20,
            i % 20
        ));
    }
    source
}

/// Blocks in each other, as deep as the language allows, side by side until there are
/// `count` of them.
fn nested(count: usize) -> String {
    let mut source = String::from("fn f(c: bool):\n    a = [1]\n");
    let depth = 100;
    for block in 0..count {
        let level = block % depth;
        let indent = "    ".repeat(level + 1);
        source.push_str(&format!(
            "{indent}if c:\n{indent}    b = a\n{indent}    a = b\n"
        ));
    }
    source
}

/// One record of `count` fields, each taken and given back.
fn parts(count: usize) -> String {
    let mut source = String::from("record R:\n");
    for i in 0..count {
        source.push_str(&format!("    p{i}: str\n"));
    }
    source.push_str("fn f(write r: R):\n");
    for i in 0..count {
        source.push_str(&format!("    v{i} = r.p{i}\n"));
    }
    for i in 0..count {
        source.push_str(&format!("    r.p{i} = v{i}\n"));
    }
    source
}

#[test]
fn many_owners_each_moved_once() {
    grows_in_proportion("owners", 5_000, owners);
}

#[test]
fn many_branches_behind_each_other() {
    grows_in_proportion("branches", 2_000, branches);
}

#[test]
fn many_loops_behind_each_other() {
    grows_in_proportion("loops", 200, loops);
}

#[test]
fn many_nested_blocks() {
    grows_in_proportion("nested", 500, nested);
}

#[test]
fn one_place_with_many_parts() {
    grows_in_proportion("parts", 1_000, parts);
}

#[test]
fn ownership_costs_no_more_than_names_and_types() {
    let mut source = String::new();
    let mut i = 0;
    while source.lines().count() < 20_000 {
        source.push_str(&format!(
            "fn f{i}(names: list[str], limit: int) -> list[str]:\n    result: list[str] = []\n    total = 0\n    for name in names:\n        if len(name) > limit:\n            result.append(name.copy())\n        else:\n            total += 1\n    i = 0\n    while i < total:\n        i += 1\n    label = \"n\"\n    other = label\n    print($\"{{other}} {{i}}\")\n    return result\n"
        ));
        i += 1;
    }
    let (types, all) = (time(&source, false), time(&source, true));
    println!("20,000 lines: {types:?} for names and types, {all:?} for all");
    assert!(
        all.as_secs_f64() <= 2.0 * types.as_secs_f64(),
        "{types:?} for names and types, {all:?} for all"
    );
}
