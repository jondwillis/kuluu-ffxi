use super::test_support::dictionary_file;
use super::*;

fn mask(masked: &[&str], allowed: &[&str]) -> WordMask {
    WordMask::from_encrypted(&dictionary_file(masked, allowed)).expect("built dictionary loads")
}

#[test]
fn masks_each_letter_of_a_listed_word_in_any_case() {
    let words = mask(&["zorp"], &[]);
    assert_eq!(words.mask("a Zorp test").as_deref(), Some("a ???? test"));
    assert_eq!(words.mask("zorp zorp").as_deref(), Some("???? ????"));
    assert_eq!(words.mask("hello test"), None);
}

#[test]
fn matches_across_separators_and_inside_longer_words() {
    let words = mask(&["zorp"], &[]);
    assert_eq!(words.mask("z-o rp!").as_deref(), Some("?-? ??!"));
    assert_eq!(words.mask("unzorped").as_deref(), Some("un????ed"));
}

#[test]
fn an_allowed_word_is_exempt() {
    let words = mask(&["zorp"], &["zorpal"]);
    assert_eq!(words.mask("zorpal"), None);
    assert_eq!(words.mask("zorpid").as_deref(), Some("????id"));
}

#[test]
fn other_characters_survive_the_mask() {
    let words = mask(&["zorp"], &[]);
    assert_eq!(words.mask("é ○ zorp").as_deref(), Some("é ○ ????"));
}

#[test]
fn rejects_a_corrupt_file() {
    let mut file = dictionary_file(&["zorp"], &[]);
    file[100] ^= 1;
    assert!(matches!(
        WordMask::from_encrypted(&file),
        Err(WordMaskError::Checksum)
    ));
    assert!(matches!(
        WordMask::from_encrypted(&file[..64]),
        Err(WordMaskError::Size(64))
    ));
}

/// Reads the dictionary of a real install and a probe word from the
/// environment, so no listed word is in the source.
#[test]
#[ignore = "needs an install with PlayOnlineViewer and FFXI_MASK_PROBE"]
fn masks_the_probe_word_with_the_installed_dictionary() {
    let root = std::env::var_os("FFXI_DAT_PATH").expect("FFXI_DAT_PATH");
    let probe = std::env::var("FFXI_MASK_PROBE").expect("FFXI_MASK_PROBE");
    let words = WordMask::load(Path::new(&root)).expect("dictionary loads");
    let masked = "?".repeat(probe.chars().count());
    assert_eq!(
        words.mask(&format!("test {probe} test")),
        Some(format!("test {masked} test"))
    );
    assert_eq!(words.mask("test hello test"), None);
}
