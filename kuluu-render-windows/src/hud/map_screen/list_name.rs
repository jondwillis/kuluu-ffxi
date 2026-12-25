//! Marker names as the Markers list column shows them.

/// Cells a Markers list name may fill, the ellipsis included. The reference
/// cuts a longer name to its first glyphs and an ellipsis ("Melody M...").
pub(super) const LIST_NAME_CELLS: usize = 11;
const LIST_NAME_ELLIPSIS: &str = "...";

/// Glyphs a party page member name shows whole. The reference cut the ten-letter
/// "Surveythrr" to eight letters and an ellipsis, and listed the nine-letter
/// "Shantotto" whole (docs/full-map-party-cases-paired-observations-implement-b978-w40-20261222.json).
const PARTY_NAME_GLYPHS: usize = 9;

/// A marker name as the Markers list shows it: whole when it fits the column,
/// else cut with an ellipsis.
pub(crate) fn list_name(name: &str) -> String {
    shortened(name, LIST_NAME_CELLS)
}

/// A member name on a party page of the Markers list.
pub(crate) fn party_list_name(name: &str) -> String {
    shortened(name, PARTY_NAME_GLYPHS)
}

/// `name` whole when it has at most `whole` glyphs, else its first glyphs and an
/// ellipsis, as wide as `LIST_NAME_CELLS` allows.
fn shortened(name: &str, whole: usize) -> String {
    if name.chars().count() <= whole {
        return name.to_string();
    }
    let keep = LIST_NAME_CELLS - LIST_NAME_ELLIPSIS.len();
    let head: String = name.chars().take(keep).collect();
    format!("{}{LIST_NAME_ELLIPSIS}", head.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_marker_name_ends_with_an_ellipsis_inside_the_list_column() {
        assert_eq!(list_name("Melody Minstrel"), "Melody M...");
        assert!(list_name("Melody Minstrel").chars().count() <= LIST_NAME_CELLS);
        assert_eq!(list_name("Arva"), "Arva");
        assert_eq!(list_name("ItemDepos"), "ItemDepos");
    }

    #[test]
    fn a_ten_letter_member_name_is_cut_on_a_party_page() {
        assert_eq!(party_list_name("Surveythrr"), "Surveyth...");
        assert_eq!(party_list_name("Shantotto"), "Shantotto");
        assert_eq!(party_list_name("Arva"), "Arva");
    }
}
