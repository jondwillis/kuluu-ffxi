//! The motions that the Mog House Moogle plays with its lines.

/// The routines of the Moogle's own model by the operand of code `0x17`, from
/// the table at 0x1035e518 of game 30261102_0.
const MOTIONS: [&[u8; 4]; 21] = [
    b"exp0", b"exp1", b"gak0", b"gak1", b"job0", b"job1", b"hap0", b"hap1", b"new0", b"new1",
    b"tlk0", b"tlk1", b"dan0", b"dae0", b"dan1", b"dae1", b"dan2", b"dae2", b"dan3", b"dae3",
    b"daz0",
];

/// The routine that code `0x17 <number>` starts.
pub(super) fn motion(number: u8) -> Option<[u8; 4]> {
    MOTIONS.get(usize::from(number)).map(|name| **name)
}

#[cfg(test)]
mod tests {
    use crate::sysmes::{SysMesDat, SysMesParams};

    #[test]
    fn installed_moogle_lines_carry_their_motion() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let dat = SysMesDat::open(&root).expect("system message table");
        for (entry, start, motion) in [
            (46, "I'll look after your items", Some(b"exp0")),
            (47, "You have new deliveries", Some(b"new0")),
            (48, "You should take the items out", Some(b"exp1")),
            (50, "Chaaange...job!", Some(b"job0")),
            (52, "This plant is growing well", None),
            (54, "You can place new furnishings", Some(b"hap0")),
            (55, "Be careful, master!", Some(b"tlk0")),
            (57, "It's dangerous to pile things", Some(b"dan3")),
        ] {
            let line = dat
                .message(entry, &SysMesParams::default())
                .expect("a Moogle entry");
            assert!(line.to_plain().starts_with(start), "{entry}: {line:?}");
            assert_eq!(line.moogle_motion, motion.copied(), "{entry}");
        }
    }
}
