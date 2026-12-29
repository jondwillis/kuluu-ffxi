//! Composes the delivery box lines from a real install's system-message table
//! and compares them with the texts the pinned reference printed
//! (docs/delivery-box-0x04b.md). Self-skips without an install.

use ffxi_dat::sysmes::delivery::{DeliveryLine, ItemNames};
use ffxi_dat::sysmes::{SpanKind, SysMesDat};

fn open() -> Option<SysMesDat> {
    let root = ffxi_dat::archive::open_test_install()?;
    let dat = SysMesDat::open(&root);
    if dat.is_none() {
        eprintln!("SKIP: install has no usable system-message table");
    }
    dat
}

fn compose(dat: &SysMesDat, line: DeliveryLine) -> (Option<u8>, String, Vec<String>) {
    let line = line.compose(dat).expect("entry composes");
    let items = line
        .lines
        .iter()
        .flatten()
        .filter(|s| s.kind == SpanKind::Item)
        .map(|s| s.text.clone())
        .collect();
    (line.log_mode, line.to_plain(), items)
}

const HIDE: ItemNames = ItemNames {
    singular: "rabbit hide",
    plural: "rabbit hides",
};
const ANTIDOTE: ItemNames = ItemNames {
    singular: "antidote",
    plural: "antidotes",
};

#[test]
fn slot_lines_print_the_reference_texts() {
    let Some(dat) = open() else { return };
    assert_eq!(
        compose(
            &dat,
            DeliveryLine::SlotAuctionProceeds {
                slot: 1,
                gil: 5,
                item: HIDE,
                count: 1,
            }
        ),
        (
            Some(121),
            "Slot 1:\nThe money the buyer paid for the rabbit hide you put on auction, 5 gil."
                .into(),
            vec!["rabbit hide".into()]
        )
    );
    assert_eq!(
        compose(
            &dat,
            DeliveryLine::SlotAuctionProceeds {
                slot: 4,
                gil: 15,
                item: ANTIDOTE,
                count: 3,
            }
        )
        .1,
        "Slot 4:\nThe money the buyer paid for the 3 antidotes you put on auction, 15 gil."
    );
    assert_eq!(
        compose(
            &dat,
            DeliveryLine::SlotGilSent {
                slot: 3,
                gil: 300,
                sender: "Shadenative",
            }
        ),
        (
            Some(121),
            "Slot 3:\n300 gil, sent to you by Shadenative.".into(),
            vec![]
        )
    );
}

#[test]
fn take_and_return_lines_print_the_reference_texts() {
    let Some(dat) = open() else { return };
    let pie = ItemNames {
        singular: "apple pie",
        plural: "apple pies",
    };
    assert_eq!(
        compose(
            &dat,
            DeliveryLine::TakeItem {
                slot: 2,
                item: pie,
                count: 1,
            }
        ),
        (
            Some(121),
            "You take the apple pie out of delivery slot 2.".into(),
            vec!["apple pie".into()]
        )
    );
    assert_eq!(
        compose(&dat, DeliveryLine::TakeGil { slot: 3, gil: 300 }).1,
        "You take the 300 gil out of delivery slot 3."
    );
    assert_eq!(
        compose(
            &dat,
            DeliveryLine::ReturnItem {
                slot: 3,
                item: ANTIDOTE,
            }
        ),
        (
            Some(121),
            "You return the antidote in delivery slot 3 to its sender.".into(),
            vec!["antidote".into()]
        )
    );
    // Not observed in the reference; the table supplies the wording.
    assert_eq!(
        compose(
            &dat,
            DeliveryLine::TakeItem {
                slot: 1,
                item: ANTIDOTE,
                count: 3,
            }
        )
        .1,
        "You take the 3 antidotes out of delivery slot 1."
    );
    assert_eq!(
        compose(&dat, DeliveryLine::ReturnGil { slot: 1, gil: 20 }).1,
        "You return the 20 gil in delivery slot 1 to its sender."
    );
}

/// The reference printed "You dispose of the fire crystal in delivery slot 2."
/// when Drop was confirmed on a player parcel.
#[test]
fn dispose_lines_print_the_reference_texts() {
    let Some(dat) = open() else { return };
    let crystal = ItemNames {
        singular: "fire crystal",
        plural: "fire crystals",
    };
    assert_eq!(
        compose(
            &dat,
            DeliveryLine::DisposeItem {
                slot: 2,
                item: crystal,
                count: 1,
            }
        ),
        (
            Some(121),
            "You dispose of the fire crystal in delivery slot 2.".into(),
            vec!["fire crystal".into()]
        )
    );
    assert_eq!(
        compose(
            &dat,
            DeliveryLine::DisposeItem {
                slot: 1,
                item: ANTIDOTE,
                count: 3,
            }
        )
        .1,
        "You dispose of the 3 antidotes in delivery slot 1."
    );
    assert_eq!(
        compose(&dat, DeliveryLine::DisposeGil { slot: 4, gil: 20 }).1,
        "You dispose of the 20 gil in delivery slot 4."
    );
}
