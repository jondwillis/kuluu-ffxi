//! Key-item examine text contract.
//!
//! The reference opens "Examine <name>?" on a Key Items row; Yes replaces the
//! list with a bullet + name line and the description lines. The text is
//! the reference in-text name and newline-split description, supplied through
//! [`KeyItemDescriptions`] by the DAT adapter owner (`KeyItemsUiPlugin`).

use bevy::prelude::*;
use ffxi_dat::KeyItemTextTable;
use kuluu_render_ui::ui_font::drawable_text;

/// Retail key-item names and descriptions keyed by global key-item id. Empty
/// until the owner loads the install's table; rendering then falls back to the
/// scraped LSB name with an empty body.
#[derive(Resource, Default, Clone)]
pub struct KeyItemDescriptions(pub KeyItemTextTable);

/// The in-text name the confirm prompt uses ("job gesture: warrior"); the
/// scraped LSB name when the install table lacks the id. Full-width forms are folded, because the
/// list faces do not draw them.
pub fn key_item_in_text_name(id: u16, texts: Option<&KeyItemDescriptions>) -> String {
    texts
        .and_then(|t| t.0.get(id))
        .map(|t| drawable_text(&t.name).into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| super::menu::key_item_row_label(id))
}

/// List rows and the detail heading: the in-text name with its first letter
/// capitalised ("Job gesture: warrior", reference frame 39).
pub fn key_item_display_name(id: u16, texts: Option<&KeyItemDescriptions>) -> String {
    capitalise_first(&key_item_in_text_name(id, texts))
}

/// Frame 40: `Examine job gesture: warrior?`.
pub fn key_item_examine_prompt(id: u16, texts: Option<&KeyItemDescriptions>) -> String {
    format!("Examine {}?", key_item_in_text_name(id, texts))
}

/// Frame 42: the capitalised name behind a bullet, one blank line, then the
/// description lines, folded as the name is. A leading empty description line (older story
/// items) is kept. An id without a description yields only the name line.
pub fn key_item_detail_lines(id: u16, texts: Option<&KeyItemDescriptions>) -> Vec<String> {
    let name = key_item_display_name(id, texts);
    let mut lines = vec![format!("\u{2022} {name}")];
    let description = texts
        .and_then(|t| t.0.get(id))
        .map(|t| t.description.as_slice())
        .unwrap_or_default();
    if !description.is_empty() {
        lines.push(String::new());
        lines.extend(
            description
                .iter()
                .map(|line| drawable_text(line).into_owned()),
        );
    }
    lines
}

fn capitalise_first(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::KeyItemText;
    use std::collections::BTreeMap;

    fn warrior() -> KeyItemDescriptions {
        let mut entries = BTreeMap::new();
        entries.insert(
            1738,
            KeyItemText {
                category: 2,
                section: Some(1),
                name: "job gesture: warrior".into(),
                plural: String::new(),
                description: vec!["Strike a pose befitting a mighty".into(), "warrior.".into()],
            },
        );
        KeyItemDescriptions(KeyItemTextTable::from_entries(entries))
    }

    #[test]
    fn prompt_uses_the_in_text_name() {
        assert_eq!(
            key_item_examine_prompt(1738, Some(&warrior())),
            "Examine job gesture: warrior?"
        );
    }

    #[test]
    fn detail_shows_bullet_name_blank_and_description_lines() {
        assert_eq!(
            key_item_detail_lines(1738, Some(&warrior())),
            [
                "\u{2022} Job gesture: warrior",
                "",
                "Strike a pose befitting a mighty",
                "warrior.",
            ]
        );
    }

    #[test]
    fn full_width_forms_fold_in_the_name_and_the_description() {
        let mut entries = BTreeMap::new();
        entries.insert(
            297,
            KeyItemText {
                category: 2,
                section: Some(1),
                name: "ve\u{FF5E}ry".into(),
                plural: String::new(),
                description: vec![
                    "\u{203B}Match level restrictions may".into(),
                    "\u{3000}prevent the exchange.".into(),
                ],
            },
        );
        let texts = KeyItemDescriptions(KeyItemTextTable::from_entries(entries));
        assert_eq!(key_item_examine_prompt(297, Some(&texts)), "Examine ve~ry?");
        assert_eq!(
            key_item_detail_lines(297, Some(&texts)),
            [
                "\u{2022} Ve~ry",
                "",
                "\u{203B}Match level restrictions may",
                "  prevent the exchange.",
            ]
        );
    }

    #[test]
    fn missing_description_shows_the_name_with_an_empty_body() {
        let lines = key_item_detail_lines(1, Some(&warrior()));
        assert_eq!(lines, ["\u{2022} Zeruhn Report"]);
        assert_eq!(key_item_detail_lines(1, None), lines);
    }
}
