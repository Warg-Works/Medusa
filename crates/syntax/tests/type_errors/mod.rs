//! Check the marked token in a malformed alias and recovery at the next alias.
use crate::support::{parsed, problems};
use report::Severity;

pub fn invalid(marked: &str) -> String {
    let (before, rest) = marked.split_once('«').unwrap();
    let (bad, after) = rest.split_once('»').unwrap();
    let prefix = format!("alias A = {before}");
    let input = format!("{prefix}{bad}{after}\nalias Next = int\n");
    let start = prefix.len();
    let end = start + bad.len();
    assert_eq!(
        problems(&input),
        [format!("M1012 1:{}-1:{}", start + 1, end + 1)],
        "{input}"
    );
    let result = parsed(&input);
    assert!(
        format!("{:?}", result.tree).contains("(Alias alias Next = int)"),
        "{input}"
    );
    let diagnostic = &result.diagnostics[0];
    assert!(matches!(diagnostic.severity, Severity::Error));
    let text = diagnostic.text();
    assert!(text.starts_with("error[M1012]: "));
    assert!(text.contains(&format!("--> a.dusa:1:{}\n", start + 1)));
    let marker = format!("| {}{}", " ".repeat(start), "^".repeat(bad.len()));
    assert!(
        text.lines().any(|line| line.trim_start() == marker),
        "{text}"
    );
    let json: String = diagnostic
        .json()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    for fact in [
        r#""code":"M1012""#.to_string(),
        r#""file":"a.dusa""#.into(),
        r#""related":[]"#.into(),
    ] {
        assert!(json.contains(&fact), "{fact} absent from {json}");
    }
    for (key, offset) in [("start", start), ("end", end)] {
        let prefix = format!(r#""{key}":{{"#);
        let (_, rest) = json.split_once(&prefix).unwrap();
        let (fields, _) = rest.split_once('}').unwrap();
        let mut found: Vec<_> = fields.split(',').collect();
        found.sort_unstable();
        assert_eq!(
            found,
            [
                format!(r#""column":{}"#, offset + 1),
                r#""line":1"#.into(),
                format!(r#""offset":{offset}"#)
            ],
            "{json}"
        );
    }
    diagnostic.message.clone()
}
