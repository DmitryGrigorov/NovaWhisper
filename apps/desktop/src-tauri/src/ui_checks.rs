//! Checks of the web UI sources that need no browser: the settings window
//! must have an input for every config field, and every text shown from
//! script must have a Russian translation.

const INDEX: &str = include_str!("../../ui/index.html");
const HUD: &str = include_str!("../../ui/hud.html");

/// String literals passed directly to `tr("…")`.
fn tr_literals(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(start) = rest.find("tr(\"") {
        // `str("…")` and the like are other functions.
        let other_name = rest[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        rest = &rest[start + 4..];
        if other_name {
            continue;
        }
        let mut literal = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    literal.push(c);
                    literal.extend(chars.next());
                }
                '"' => break,
                _ => literal.push(c),
            }
        }
        found.push(literal);
    }
    found
}

/// The body of the `const RU = { … };` dictionary.
fn ru_dictionary(source: &str) -> &str {
    let start = source.find("const RU = {").expect("RU dictionary");
    let body = &source[start..];
    &body[..body.find("\n  };").expect("end of RU dictionary")]
}

fn untranslated(source: &str) -> Vec<String> {
    let dictionary = ru_dictionary(source);
    tr_literals(source)
        .into_iter()
        .filter(|text| !dictionary.contains(&format!("\"{text}\":")))
        .collect()
}

/// Config fields deliberately left out of the settings window.
const NO_INPUT: [&str; 2] = [
    "chunk_ms",  // wire-level tuning, not a user choice
    "auto_stop", // read but not wired to the VAD yet (docs/STRUCTURE.md)
];

#[test]
fn every_config_field_has_an_input() {
    let config = serde_json::to_value(whispr_core::AppConfig::default()).unwrap();
    let missing: Vec<&String> = config
        .as_object()
        .unwrap()
        .keys()
        .filter(|field| !NO_INPUT.contains(&field.as_str()))
        .filter(|field| !INDEX.contains(&format!("id=\"{field}\"")))
        .collect();
    assert!(missing.is_empty(), "no input in index.html for {missing:?}");
}

#[test]
fn settings_window_texts_are_translated() {
    let literals = tr_literals(INDEX);
    assert!(
        literals.len() > 40,
        "tr() calls not found: {}",
        literals.len()
    );
    assert_eq!(untranslated(INDEX), Vec::<String>::new());
}

#[test]
fn hud_texts_are_translated() {
    assert!(tr_literals(HUD).len() >= 5);
    assert_eq!(untranslated(HUD), Vec::<String>::new());
}

#[test]
fn literal_scanner_reads_escapes() {
    let source = r#"a(tr("One")); tr("Two {n}", { n }); tr("say \"hi\"") str("no")"#;
    assert_eq!(tr_literals(source), ["One", "Two {n}", r#"say \"hi\""#]);
}
