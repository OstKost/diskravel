//! Guards the design system: every colour is a token, both themes define the
//! same palette, and the glass/neumorphic surface primitives stay in place.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

fn dist() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist")
}

fn css() -> String {
    fs::read_to_string(dist().join("style.css")).expect("dist/style.css")
}

/// Names of the custom properties declared inside a top-level CSS block.
fn tokens_in(block: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for line in block.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("--") {
            if let Some((name, _)) = rest.split_once(':') {
                names.insert(format!("--{}", name.trim()));
            }
        }
    }
    names
}

fn block_after<'a>(css: &'a str, selector: &str) -> &'a str {
    let start = css
        .find(selector)
        .unwrap_or_else(|| panic!("{selector} block is missing"));
    let open = css[start..].find('{').expect("opening brace") + start;
    let close = css[open..].find('}').expect("closing brace") + open;
    &css[open + 1..close]
}

#[test]
fn both_themes_share_the_token_contract() {
    let css = css();
    let dark = tokens_in(block_after(&css, ":root {"));
    let light = tokens_in(block_after(&css, "html[data-theme=\"light\"] {"));

    for token in [
        "--bg",
        "--surface",
        "--surface-inset",
        "--text",
        "--muted",
        "--accent",
        "--danger",
        "--shadow",
        "--glow",
        "--seg-glow",
        "--focus-ring",
        "--chart-1",
        "--chart-12",
        "--chart-selected",
        "--chart-marked",
    ] {
        assert!(dark.contains(token), "dark theme is missing {token}");
        assert!(light.contains(token), "light theme is missing {token}");
    }

    // Geometry and font stacks live in `:root` and are inherited by both
    // themes; every colour/effect token must be redeclared explicitly.
    let inherited =
        |token: &&String| token.starts_with("--radius") || *token == "--mono" || *token == "--sans";
    let missing: Vec<_> = dark
        .difference(&light)
        .filter(|token| !inherited(token))
        .collect();
    assert!(
        missing.is_empty(),
        "light theme is missing dark-theme tokens: {missing:?}"
    );
}

#[test]
fn colours_are_declared_as_tokens_not_inline() {
    let css = css();
    let mut offenders = Vec::new();
    for (index, line) in css.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("--") || trimmed.starts_with('*') || trimmed.is_empty() {
            continue;
        }
        // A colour literal is a `#` followed by at least three hex digits;
        // selectors such as `#topbar` or `#treemap` start with a letter.
        let mut rest = trimmed;
        let mut has_colour = false;
        while let Some(position) = rest.find('#') {
            let after = &rest[position + 1..];
            let hex_prefix: String = after
                .chars()
                .take_while(|character| character.is_ascii_hexdigit())
                .collect();
            if hex_prefix.len() >= 3 && hex_prefix.len() <= 8 {
                has_colour = true;
                break;
            }
            rest = after;
        }
        if has_colour && !trimmed.starts_with("/*") {
            offenders.push(format!("{}: {}", index + 1, trimmed));
        }
    }
    assert!(
        offenders.is_empty(),
        "colours must go through design tokens: {offenders:#?}"
    );

    let main = fs::read_to_string(dist().join("main.js")).expect("dist/main.js");
    assert!(
        !main.contains("#22d3ee") && !main.contains("#f8fafc"),
        "the Canvas renderer must read chart colours from CSS tokens"
    );
}

#[test]
fn theme_switches_are_accessible_segmented_controls() {
    let html = fs::read_to_string(dist().join("index.html")).expect("dist/index.html");
    assert!(html.contains("id=\"theme-switch\""));
    assert!(html.contains("id=\"lang-switch\""));
    assert_eq!(html.matches("data-theme-choice=").count(), 2);
    assert_eq!(html.matches("data-lang-choice=").count(), 2);
    assert!(
        html.contains("aria-pressed=\"true\""),
        "segmented controls need an initial pressed state"
    );
}
