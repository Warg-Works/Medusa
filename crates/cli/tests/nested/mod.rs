//! Values with one empty list up to three levels deep, for M27.5.1 and M27.5.3.
#![allow(dead_code)] // each test uses its own part

/// A value around one empty list.
#[derive(Clone)]
pub enum Shape {
    Empty,
    List(Box<Shape>),
    Tuple(Box<Shape>),
    Dict(Box<Shape>),
    Comp(Box<Shape>),
    DictComp(Box<Shape>),
}

use Shape::{Comp, Dict, DictComp, Empty, List, Tuple};

impl Shape {
    /// The value as a program writes it, with the empty list.
    pub fn literal(&self) -> String {
        match self {
            Empty => "[]".to_owned(),
            List(s) => format!("[{}]", s.literal()),
            Tuple(s) => format!("({}, 1)", s.literal()),
            Dict(s) => format!("{{1: {}}}", s.literal()),
            Comp(s) => format!("[{} for q in d]", s.literal()),
            DictComp(s) => format!("{{q: {} for q in d}}", s.literal()),
        }
    }

    /// The type of the value with this item type of the empty list.
    pub fn ty(&self, item: &str) -> String {
        match self {
            Empty => format!("list[{item}]"),
            List(s) | Comp(s) => format!("list[{}]", s.ty(item)),
            Tuple(s) => format!("tuple[{}, int]", s.ty(item)),
            Dict(s) | DictComp(s) => format!("dict[int, {}]", s.ty(item)),
        }
    }

    /// The same value with this item in the list that was empty.
    pub fn filled(&self, item: &str) -> String {
        match self {
            Empty => format!("[{item}]"),
            List(s) | Comp(s) => format!("[{}]", s.filled(item)),
            Tuple(s) => format!("({}, 1)", s.filled(item)),
            Dict(s) | DictComp(s) => format!("{{1: {}}}", s.filled(item)),
        }
    }

    pub fn inner(&self) -> Option<&Shape> {
        match self {
            Empty => None,
            List(s) | Tuple(s) | Dict(s) | Comp(s) | DictComp(s) => Some(s),
        }
    }

    /// The index that reads the inner value.
    pub fn step(&self) -> &'static str {
        match self {
            Dict(_) | DictComp(_) => "[1]",
            _ => "[0]",
        }
    }

    pub fn list_like(&self) -> bool {
        matches!(self, Empty | List(_) | Comp(_))
    }

    /// Whether the inner value can be written at its index.
    pub fn writable(&self) -> bool {
        !matches!(self, Empty | Tuple(_))
    }

    /// The indexes from the value down to the empty list.
    pub fn path(&self) -> String {
        match self.inner() {
            Some(inner) => format!("{}{}", self.step(), inner.path()),
            None => String::new(),
        }
    }
}

fn wrapped(inner: &[Shape]) -> Vec<Shape> {
    let mut all = Vec::new();
    for kind in [List, Tuple, Dict, Comp, DictComp] {
        for shape in inner {
            all.push(kind(Box::new(shape.clone())));
        }
    }
    all
}

/// Every value up to two levels deep, and every seventh one of three levels.
pub fn shapes() -> Vec<Shape> {
    let one = wrapped(&[Empty]);
    let two = wrapped(&one);
    let three = wrapped(&two);
    let mut all = vec![Empty];
    all.extend(one);
    all.extend(two);
    all.extend(three.into_iter().step_by(7));
    all
}
