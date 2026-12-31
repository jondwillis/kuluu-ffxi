//! The operand lengths and markers of the text codes. Every walker of an entry
//! steps with [`code_len`], so an operand never reads as a code or as the end.

use super::*;

/// `0x05 <n>`: a combat skill name.
const CC_COMBAT_SKILL: u8 = 0x05;
/// `0x0D <n>`, `0x13 <n>`: each is in one zone string. Kuluu prints nothing for them.
const CC_SOUND_TEST: u8 = 0x0d;
const CC_UNKNOWN_13: u8 = 0x13;
/// `0x10 <n>` and `0x16 <n>`: a spell name and a weapon skill name.
const CC_SPELL: u8 = 0x10;
const CC_WEAPON_SKILL: u8 = 0x16;
/// `0x12 <n>` and `0x14 <n>`: a battle parameter as a number and as a duration.
const CC_BATTLE_NUM: u8 = 0x12;
const CC_DURATION: u8 = 0x14;
/// `0x7F <kind> <n>`: event parameter `n` with at least three, four and five digits.
pub(crate) const AUTO_PADDED_NUM3: u8 = 0x98;
pub(crate) const AUTO_PADDED_NUM4: u8 = 0x99;
pub(crate) const AUTO_PADDED_NUM5: u8 = 0x9a;
/// `0x7F 0xB5 <n>`: the feral skill whose id is in event parameter `n`.
const AUTO_FERAL_SKILL: u8 = 0xb5;
/// `0x17 <n>`: a motion of the Mog House Moogle.
pub(crate) const CC_MOOGLE_MOTION: u8 = 0x17;

/// The byte count of the code or character at `at`, operands included.
/// Never 0. A cut-off code can reach past the end of `bytes`.
pub(crate) fn code_len(bytes: &[u8], at: usize) -> usize {
    match bytes[at] {
        CC_INLINE_TAG => inline_tag_len(bytes, at),
        CC_SET_X | CC_SET_Y => 3,
        CC_AUTO => 2 + bytes.get(at + 1).map_or(0, |&kind| auto_operands(kind)),
        CC_COMBAT_SKILL | CC_NUM | CC_CHOICE | CC_SOUND_TEST | CC_MESSAGE_CUE | CC_SPELL
        | CC_SPELL_NAME | CC_BATTLE_NUM | CC_UNKNOWN_13 | CC_DURATION | CC_WEAPON_SKILL
        | CC_MOOGLE_MOTION | CC_MEMBER_NUMBER | CC_ITEM | CC_KEY_ITEM | CC_CHOCOBO_NAME
        | CC_SET_COLOR | CC_LOG_MODE => 2,
        b if is_sjis_lead(b) => 2,
        _ => 1,
    }
}

/// The operand bytes of the `0x7F <kind>` code. A kind outside the table is two
/// bytes long.
fn auto_operands(kind: u8) -> usize {
    match kind {
        PROMPT_VARIANT => 2,
        0x34..=0x36
        | 0x80
        | 0x81
        | 0x84
        | 0x86..=0x88
        | 0x8f
        | 0x92
        | 0x94..=0x9b
        | 0xa0..=0xac
        | 0xb0
        | 0xb1
        | 0xb4
        | 0xb5
        | 0xb7 => 1,
        _ => 0,
    }
}

/// The marker of a one-byte code whose operand the marker carries.
pub(super) fn param_marker(code: u8) -> Option<&'static str> {
    Some(match code {
        CC_NUM => MARKER_NUM,
        CC_CHOICE => MARKER_CHOICE,
        CC_MESSAGE_CUE => MARKER_MESSAGE_CUE,
        CC_SPELL_NAME => MARKER_SPELL_NAME,
        CC_MEMBER_NUMBER => MARKER_NUMBERED_MEMBER_NAME,
        CC_ITEM => MARKER_ITEM,
        CC_KEY_ITEM => MARKER_KEY_ITEM,
        CC_CHOCOBO_NAME => MARKER_CHOCOBO_NAME,
        CC_SET_COLOR => MARKER_SET_COLOR,
        _ => return None,
    })
}

/// The marker of a `0x7F <kind> <n>` code that reads message parameter `n`.
pub(super) fn auto_param_marker(kind: u8) -> Option<&'static str> {
    Some(match kind {
        AUTO_CONCIERGE_NAME => MARKER_CONCIERGE_NAME,
        AUTO_HEX_E => MARKER_HEX_E,
        AUTO_BINARY_E => MARKER_BINARY_E,
        AUTO_HEX_B => MARKER_HEX_B,
        AUTO_PADDED_NUM => MARKER_PADDED_NUM,
        AUTO_PADDED_NUM3 => MARKER_PADDED_NUM3,
        AUTO_PADDED_NUM4 => MARKER_PADDED_NUM4,
        AUTO_PADDED_NUM5 => MARKER_PADDED_NUM5,
        AUTO_FERAL_SKILL => MARKER_FERAL_SKILL,
        AUTO_PLURAL => MARKER_PLURAL,
        AUTO_GIL => MARKER_GIL,
        _ => AUTO_DATE_FIELDS.iter().find(|(k, _)| *k == kind)?.1,
    })
}

/// A `0x7F` code that ends a segment of the text.
pub(super) struct PromptCode {
    pub(super) len: usize,
    pub(super) wait: SegmentWait,
    pub(super) clear_after: bool,
}

/// The prompt code that `bytes` starts with.
pub(super) fn prompt_code(bytes: &[u8]) -> Option<PromptCode> {
    let (&CC_AUTO, &kind) = (bytes.first()?, bytes.get(1)?) else {
        return None;
    };
    let operand = |n: usize| bytes.get(2 + n).copied();
    let mut len = code_len(bytes, 0);
    let (wait, clear_after) = match kind {
        0x31 | 0x37 => (SegmentWait::Confirm, false),
        0x32 => (SegmentWait::Ticks(0), true),
        0x33 => {
            len += usize::from(operand(0) == Some(CC_NEWLINE));
            (SegmentWait::Confirm, true)
        }
        0x35 => {
            let ticks = u32::from(operand(0)?) * TICKS_PER_SECOND;
            (SegmentWait::TicksOrConfirm(ticks), false)
        }
        0x34 | 0x36 => {
            let ticks = u32::from(operand(0)?) * TICKS_PER_SECOND;
            (SegmentWait::Ticks(ticks), false)
        }
        PROMPT_VARIANT => {
            let ticks = u32::from(operand(0)?) + 256 * u32::from(operand(1)?);
            (SegmentWait::Ticks(ticks), false)
        }
        _ => return None,
    };
    Some(PromptCode {
        len,
        wait,
        clear_after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dmsg::tests::synth;

    /// The operand of each code can equal the string end or another code.
    #[test]
    fn an_operand_does_not_end_the_prompt_walk() {
        let codes: [&[u8]; 14] = [
            &[CC_COMBAT_SKILL],
            &[CC_SOUND_TEST],
            &[CC_UNKNOWN_13],
            &[CC_MEMBER_NUMBER],
            &[CC_BATTLE_NUM],
            &[CC_MOOGLE_MOTION],
            &[CC_LOG_MODE],
            &[CC_AUTO, 0x95],
            &[CC_AUTO, 0x96],
            &[CC_AUTO, 0x97],
            &[CC_AUTO, 0x99],
            &[CC_AUTO, 0xb5],
            &[CC_AUTO, 0x84],
            &[CC_LOG_MODE, 0x92, CC_NUM],
        ];
        for code in codes {
            let entry = [
                b"Line ".as_slice(),
                code,
                &[0],
                b"!",
                &[CC_AUTO, 0x31, 0, CC_NEWLINE],
            ]
            .concat();
            let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
            let segments = dat.prompt_segments(0).expect("entry 0");
            assert_eq!(segments.len(), 1, "{code:02x?}");
            assert_eq!(segments[0].wait, SegmentWait::Confirm, "{code:02x?}");
            assert!(segments[0].text.ends_with('!'), "{code:02x?}");
        }
    }

    /// The colour byte of the log mode is not a double-byte lead, and the two
    /// operands of the frame timer print nothing.
    #[test]
    fn operands_do_not_leak_into_the_text() {
        let entry = [
            CC_LOG_MODE,
            0x92,
            b'A',
            CC_AUTO,
            PROMPT_VARIANT,
            b'B',
            b'C',
            b'D',
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("A{Auto:56}D"));
        assert_eq!(dat.log_mode(0), Some(0x92));
    }

    /// The zones whose text holds the codes with operand 0. Every entry that
    /// ends with the confirm code waits for the key.
    #[test]
    fn installed_lines_with_a_confirm_code_wait_for_it() {
        const LINE_END: [u8; 4] = [CC_AUTO, 0x31, 0, CC_NEWLINE];
        const ZONES: [u16; 5] = [71, 210, 233, 256, 267];
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        for zone in ZONES {
            let file_id = crate::zone_dat::string_dat_file_id(zone);
            let path = root.resolve(file_id).expect("resolves").path_under(&root);
            let dat = StringDat::parse(&std::fs::read(path).expect("read")).expect("parse");
            for index in 0..dat.len() {
                if dat.raw(index).is_some_and(|raw| raw.ends_with(&LINE_END)) {
                    assert_ne!(
                        dat.prompt(index),
                        Some(DialogPrompt::Unprompted),
                        "zone {zone} entry {index}"
                    );
                }
            }
        }
    }
}
