//! Guards the List / Grid folder view: markup, persistence and lazy rendering.

use std::fs;
use std::path::PathBuf;

fn dist() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("dist")
}

#[test]
fn list_grid_switch_and_cards_are_wired() {
    let html = fs::read_to_string(dist().join("index.html")).expect("dist/index.html");
    let main = fs::read_to_string(dist().join("main.js")).expect("dist/main.js");
    let css = fs::read_to_string(dist().join("style.css")).expect("dist/style.css");

    assert!(html.contains("id=\"list-switch\""));
    assert_eq!(html.matches("data-list-choice=").count(), 2);
    assert!(html.contains("id=\"folder-strip\""));
    assert!(main.contains("function createCard"));
    assert!(main.contains("function setLayout"));
    assert!(main.contains("case \"m\":"));
    assert!(main.contains("layout: state.layout"));
    assert!(main.contains("saved.layout"));
    assert!(css.contains(".file-list.grid"));
    assert!(css.contains(".card.folder::before"));
}

#[test]
fn grid_rendering_is_lazy_and_keyboard_aware() {
    let main = fs::read_to_string(dist().join("main.js")).expect("dist/main.js");
    assert!(main.contains("const GRID_BATCH"));
    assert!(main.contains("IntersectionObserver"));
    assert!(main.contains("function appendGridBatch"));
    assert!(main.contains("function ensureGridRendered"));
    assert!(main.contains("function updateListDecorations"));
    assert!(main.contains("state.layout === \"grid\" ? gridColumns() : 1"));
}
