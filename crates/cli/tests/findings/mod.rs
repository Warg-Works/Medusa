//! What the tests of the findings share: several messages of one program.
#![allow(dead_code)] // each test uses its own part
use crate::semantics::{Example, FILE, observe, save};
use crate::support::Folder;
use serde_json::Value;

/// One message with the text of its main and of its related places.
pub struct Told {
    pub value: Value,
    pub at: String,
    pub related: Vec<String>,
}

impl Told {
    /// Message, cause and help in one text.
    pub fn words(&self) -> String {
        let mut words = self.value["message"].as_str().unwrap().to_owned();
        words.push('\n');
        words.push_str(self.value["cause"].as_str().unwrap_or_default());
        for item in self.value["help"].as_array().unwrap() {
            words.push('\n');
            words.push_str(item["message"].as_str().unwrap());
        }
        words
    }

    pub fn code(&self) -> &str {
        self.value["code"].as_str().unwrap()
    }
}

fn range(place: &Value) -> std::ops::Range<usize> {
    let offset = |end: &str| place["span"][end]["offset"].as_u64().unwrap() as usize;
    offset("start")..offset("end")
}

/// Checks a source and returns its errors, however many places they relate.
pub fn report(source: &str, errors: usize) -> Vec<Told> {
    let example = Example::new(source);
    let folder = Folder::new();
    save(&folder, &example.source);
    let (_, values) = observe(&folder, &["check", FILE], errors, 0);
    values
        .into_iter()
        .map(|value| Told {
            at: example.source[range(&value)].to_owned(),
            related: value["related"]
                .as_array()
                .unwrap()
                .iter()
                .map(|place| example.source[range(place)].to_owned())
                .collect(),
            value,
        })
        .collect()
}

/// Expects one error at each «marked» place, in source order, with these codes.
/// Text and JSON have to agree. Which places are related is returned, not assumed.
pub fn at(marked: &str, codes: &[&str]) -> Vec<Told> {
    let example = Example::new(marked);
    assert_eq!(example.primary.len(), codes.len(), "marks in {marked}");
    let folder = Folder::new();
    save(&folder, &example.source);
    let (plain, values) = observe(&folder, &["check", FILE], codes.len(), 0);
    values
        .into_iter()
        .zip(codes)
        .enumerate()
        .map(|(index, (value, code))| {
            let related: Vec<_> = value["related"]
                .as_array()
                .unwrap()
                .iter()
                .map(range)
                .collect();
            example.compare(&plain, &value, code, index, &related);
            Told {
                at: example.source[example.primary[index].clone()].to_owned(),
                related: related
                    .iter()
                    .map(|place| example.source[place.clone()].to_owned())
                    .collect(),
                value,
            }
        })
        .collect()
}

/// `at` for a single error that has to relate exactly the ‹marked› places.
pub fn related(marked: &str, code: &str) -> Told {
    let example = Example::new(marked);
    let mut found = at(marked, &[code]);
    let found = found.pop().unwrap();
    let expected: Vec<_> = example
        .related
        .iter()
        .map(|place| example.source[place.clone()].to_owned())
        .collect();
    assert_eq!(found.related, expected, "{marked}");
    found
}
