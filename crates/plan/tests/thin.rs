//! The plan of the thin program holds its contract, its places and its settings.
//! @spec FR-35

use plan::{Plan, Profile, thin};

const SOURCE: &str = include_str!("../src/thin.dusa");

fn plans() -> Vec<(i64, Plan)> {
    [1, 0, -1, 3, -4, i64::MIN, i64::MAX]
        .into_iter()
        .flat_map(|index| {
            [Profile::Dev, Profile::Release].map(|profile| (index, thin(index, profile)))
        })
        .collect()
}

#[test]
fn the_source_is_the_program_of_the_plan() {
    assert_eq!(
        SOURCE,
        "fn pick(values: array[i32, 3], index: int) -> i32:\n    \
             return values[index]\n\
         \n\
         fn main() -> i32:\n    \
             value = pick([7, 42, 9], 1)\n    \
             print(\"picked\")\n    \
             return value\n"
    );
}

#[test]
fn the_contract_is_the_same_for_every_index_and_profile() {
    for (index, plan) in plans() {
        let contract = &plan.contract;
        assert_eq!(contract.triple, "x86_64-unknown-linux-gnu", "{index}");
        assert_eq!(contract.cpu, "x86-64-v2");
        assert_eq!(contract.capabilities, ["x86-64-v2"]);
        assert_eq!(contract.guards, ["pick#0/g0"]);

        assert_eq!(contract.entries.len(), 1);
        let entry = &contract.entries[0];
        assert_eq!(entry.symbol, "main");
        assert_eq!(entry.signature, "(i32, ptr) -> i32");
        assert_eq!(entry.mode, "standard");

        assert_eq!(contract.accesses.len(), 1);
        let access = &contract.accesses[0];
        assert_eq!(access.id, "pick#0/a0");
        assert_eq!(access.region, "values[]");
        assert_eq!(access.kind, "read");
        assert_eq!(access.guards, ["pick#0/g0"]);
    }
}

#[test]
fn every_id_has_its_place_in_the_source() {
    for (_, plan) in plans() {
        let ids: Vec<&str> = plan.places.keys().map(String::as_str).collect();
        assert_eq!(ids, ["pick#0/a0", "pick#0/g0"]);
        for place in plan.places.values() {
            assert_eq!(place.file, "thin.dusa");
            assert_eq!((place.line, place.column), (2, 12));
            assert_eq!(place.text, "values[index]");
            let line = SOURCE.lines().nth(place.line as usize - 1).unwrap();
            assert!(line[place.column as usize - 1..].starts_with(&place.text));
        }
    }
}

#[test]
fn the_profile_decides_optimization_and_debug_information() {
    let dev = thin(1, Profile::Dev);
    assert_eq!((dev.optimize, dev.debug_info), (0, true));
    let release = thin(1, Profile::Release);
    assert_eq!((release.optimize, release.debug_info), (3, false));
}

#[test]
fn the_module_states_the_contract_and_the_index_as_written() {
    for (index, plan) in plans() {
        for part in [
            "medusa.contract = {",
            "\"medusa.guard\"(",
            "\"medusa.access\"(",
            "\"medusa.trap\"(",
            "id = \"pick#0/g0\"",
            "medusa.id = \"pick#0/a0\"",
            "sym_name = \"pick#0\"",
            "sym_name = \"main#0\"",
            "sym_name = \"main\"",
            "md_rt_version_1",
            "loc(\"thin.dusa\":2:12)",
        ] {
            assert!(plan.module.contains(part), "no {part} in {}", plan.module);
        }
        assert!(
            plan.module.contains(&format!("value = {index} : i64")),
            "no index {index} in {}",
            plan.module
        );
    }
}

#[test]
fn every_operation_has_a_location() {
    let module = thin(1, Profile::Dev).module;
    // In the generic form an operation is a quoted name directly before "(".
    let operations = module.matches("\"(").count();
    assert!(operations > 10, "{module}");
    assert!(
        module.matches("loc(\"thin.dusa\":").count() >= operations,
        "{module}"
    );
}

#[test]
fn the_same_request_gives_the_same_module() {
    assert_eq!(thin(-1, Profile::Dev).module, thin(-1, Profile::Dev).module);
}
