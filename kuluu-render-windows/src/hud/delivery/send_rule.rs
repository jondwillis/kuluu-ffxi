//! The colour rule of the delivery send item list. One rule covers both the
//! row colour and whether Confirm stages the row, as the reference does
//! (kuluu-next-i0cp; docs/delivery-fixture-paired-observations-survey-5ef9-w27-20261203.json).

use ffxi_proto::decode::lock_flg;

/// Item DAT flag word bits read by the rule.
const CAN_SEND_ACCT: u16 = ffxi_vocab::item_flags::CAN_SEND_ACCT as u16;
const NODELIVERY: u16 = ffxi_vocab::item_flags::NODELIVERY as u16;
/// An augmented Alt item without this bit is grey even for a same-account recipient.
const AUGMENTED_ALT_SENDABLE: u16 = 0x0001;

/// The facts about one bag row that decide its colour.
#[derive(Debug, Clone, Copy, Default)]
pub struct SendRowFacts {
    /// The item DAT flag word.
    pub flags: u16,
    /// Augmented, and the augment sub-kind adds Ex (the Aug badge test).
    pub aug_ex: bool,
    /// The last recipient check found the recipient on the sender's account.
    pub same_account: bool,
    pub equipped: bool,
    /// The item in linkshell slot No.1.
    pub linkshell_one: bool,
    /// The raw lock flag of the slot.
    pub lock_flg: u8,
}

/// Whether the send list draws the row grey and refuses to stage it. Ex and
/// Rare are not inputs.
pub fn send_row_grey(row: SendRowFacts) -> bool {
    let barred = if row.flags & CAN_SEND_ACCT != 0 {
        !row.same_account || (row.aug_ex && row.flags & AUGMENTED_ALT_SENDABLE == 0)
    } else {
        row.flags & NODELIVERY != 0 || row.aug_ex
    };
    barred
        || row.equipped
        || row.linkshell_one
        || !matches!(row.lock_flg, 0 | lock_flg::NO_DROP | lock_flg::MANNEQUIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(flags: u16, same_account: bool) -> bool {
        send_row_grey(SendRowFacts {
            flags,
            same_account,
            ..Default::default()
        })
    }

    #[test]
    fn recipient_on_another_account_greys_alt_and_nodelivery_but_not_ex() {
        for (word, grey) in [
            (0xB054, true),
            (0x3050, true),
            (0x7840, true),
            (0xD040, false),
            (0x3040, true),
            (0x8000, false),
            (0x9004, false),
        ] {
            assert_eq!(flags(word, false), grey, "{word:#06X}");
        }
    }

    #[test]
    fn a_same_account_recipient_clears_alt_but_not_nodelivery() {
        assert!(!flags(0x3050, true));
        assert!(!flags(0xB054, true));
        assert!(flags(0x7840, true));
    }

    #[test]
    fn augments_equipment_linkshell_and_lock_flags_grey() {
        let base = SendRowFacts {
            flags: 0x0010,
            same_account: true,
            ..Default::default()
        };
        assert!(!send_row_grey(base));
        assert!(send_row_grey(SendRowFacts {
            aug_ex: true,
            ..base
        }));
        assert!(!send_row_grey(SendRowFacts {
            flags: 0x0011,
            aug_ex: true,
            ..base
        }));
        assert!(send_row_grey(SendRowFacts {
            flags: 0,
            aug_ex: true,
            ..base
        }));
        assert!(send_row_grey(SendRowFacts {
            equipped: true,
            ..base
        }));
        assert!(send_row_grey(SendRowFacts {
            linkshell_one: true,
            ..base
        }));
        for (lock, grey) in [(0x05, false), (0x1B, false), (0x0F, true), (0x13, true)] {
            assert_eq!(
                send_row_grey(SendRowFacts {
                    lock_flg: lock,
                    ..base
                }),
                grey,
                "{lock:#04X}"
            );
        }
    }
}
