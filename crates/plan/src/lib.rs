//! The plan of a program and the MLIR text that is written from it.

use std::collections::BTreeMap;

const TRIPLE: &str = "x86_64-unknown-linux-gnu";
const CPU: &str = "x86-64-v2";
const GUARD: &str = "pick#0/g0";
const ACCESS: &str = "pick#0/a0";
const REGION: &str = "values[]";
const KIND: &str = "read";
const ENTRY: &str = "main";
const MODE: &str = "standard";
const SOURCE: &str = "thin.dusa";

/// The two build profiles supported by the compiler driver.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Profile {
    Dev,
    Release,
}

/// A request prepared in Rust, including the independent expected evidence.
#[derive(Debug)]
pub struct Plan {
    pub module: String,
    pub contract: Contract,
    pub places: BTreeMap<String, Place>,
    pub optimize: u32,
    pub debug_info: bool,
}

/// The target and the invariants the native object must satisfy.
#[derive(Debug)]
pub struct Contract {
    pub triple: String,
    pub cpu: String,
    pub entries: Vec<Entry>,
    pub capabilities: Vec<String>,
    pub guards: Vec<String>,
    pub accesses: Vec<Access>,
}

/// An externally visible function and its expected LLVM signature and mode.
#[derive(Debug)]
pub struct Entry {
    pub symbol: String,
    pub signature: String,
    pub mode: String,
}

/// A read or write and the guards that must hold at it.
#[derive(Debug)]
pub struct Access {
    pub id: String,
    pub region: String,
    pub kind: String,
    pub guards: Vec<String>,
}

/// The source operation corresponding to an ID in the contract.
#[derive(Clone, Debug)]
pub struct Place {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub text: String,
}

/// Plan the temporary fixed program while the source compiler is being built.
pub fn thin(index: i64, profile: Profile) -> Plan {
    let place = Place {
        file: SOURCE.into(),
        line: 2,
        column: 12,
        text: "values[index]".into(),
    };
    let contract = Contract {
        triple: TRIPLE.into(),
        cpu: CPU.into(),
        entries: vec![Entry {
            symbol: ENTRY.into(),
            signature: "(i32, ptr) -> i32".into(),
            mode: MODE.into(),
        }],
        capabilities: vec![CPU.into()],
        guards: vec![GUARD.into()],
        accesses: vec![Access {
            id: ACCESS.into(),
            region: REGION.into(),
            kind: KIND.into(),
            guards: vec![GUARD.into()],
        }],
    };
    let (optimize, debug_info) = match profile {
        Profile::Dev => (0, true),
        Profile::Release => (3, false),
    };
    let module = include_str!("thin.mlir")
        .replace("$INDEX", &index.to_string())
        .replace("$GUARD", GUARD)
        .replace("$ACCESS", ACCESS)
        .replace("$REGION", REGION)
        .replace("$KIND", KIND)
        .replace("$ENTRY", ENTRY)
        .replace("$CPU", CPU)
        .replace("$MODE", MODE)
        .replace("$FILE", &place.file)
        .replace("$LINE", &place.line.to_string())
        .replace("$COLUMN", &place.column.to_string())
        .replace("$OPERATION", &place.text);
    Plan {
        module,
        contract,
        places: BTreeMap::from([(GUARD.into(), place.clone()), (ACCESS.into(), place)]),
        optimize,
        debug_info,
    }
}
