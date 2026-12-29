//! Menu window layouts (DAT section kind 0x30): the placed elements of one
//! menu and the cursor links between them. Decoded from the `keypadus` record
//! of `ROM/119/51.DAT` (docs/software-keyboard-research-20261202.md s4).

use crate::chunk::walk;
use crate::kind::ChunkKind;
use crate::le_read::read_u16_le;

const NAME_LEN: usize = 0x10;
const NAME_PREFIX: &[u8] = b"menu    ";
/// The element count, after the menu name.
const COUNT_OFFSET: usize = 0x11;

mod record {
    pub const LEN: usize = 0x40;
    pub const X: usize = 2;
    pub const Y: usize = 4;
    pub const WIDTH: usize = 10;
    pub const HEIGHT: usize = 12;
    pub const ID: usize = 0x12;
    /// Up, down, right and left element ids, the order the reference's
    /// menu cursor reads them.
    pub const LINKS: usize = 0x17;
    pub const SPRITE_GROUP: usize = 0x24;
}

/// An element with no links holds this in place of each.
const NO_LINK: u8 = 0xFF;

/// The element id the cursor moves to in each direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuLinks {
    pub left: u8,
    pub right: u8,
    pub up: u8,
    pub down: u8,
}

/// One placed element, in layout units from the window's origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuElement {
    pub id: u8,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    /// `None` for an element the cursor cannot reach.
    pub links: Option<MenuLinks>,
}

/// The elements of the menu `name`, such as `keypadus`. `None` when the DAT
/// holds no such menu or its records do not parse.
pub fn find_menu_layout(dat_bytes: &[u8], name: &str) -> Option<Vec<MenuElement>> {
    walk(dat_bytes)
        .flatten()
        .filter(|chunk| chunk.kind == ChunkKind::UiMenu as u8)
        .find(|chunk| menu_name(chunk.data).is_some_and(|found| found == name.as_bytes()))
        .and_then(|chunk| parse_menu_layout(chunk.data))
}

fn menu_name(body: &[u8]) -> Option<&[u8]> {
    let name = body.get(..NAME_LEN)?.strip_prefix(NAME_PREFIX)?;
    let len = name
        .iter()
        .position(|&b| b == 0 || b == b' ')
        .unwrap_or(name.len());
    Some(&name[..len])
}

fn is_record(bytes: &[u8]) -> bool {
    read_u16_le(bytes, 0) == Some(record::LEN as u16)
        && bytes
            .get(record::SPRITE_GROUP..)
            .is_some_and(|rest| rest.starts_with(NAME_PREFIX))
}

/// The element records follow a header of window data whose length is not
/// decoded, so they are found as the first run of `count` whole records.
pub fn parse_menu_layout(body: &[u8]) -> Option<Vec<MenuElement>> {
    let count = usize::from(*body.get(COUNT_OFFSET)?);
    if count == 0 {
        return None;
    }
    let run = count * record::LEN;
    let records = (NAME_LEN..=body.len().checked_sub(run)?).find_map(|start| {
        let records = &body[start..start + run];
        records
            .as_chunks::<{ record::LEN }>()
            .0
            .iter()
            .all(|record| is_record(record))
            .then_some(records)
    })?;
    records
        .as_chunks::<{ record::LEN }>()
        .0
        .iter()
        .map(|record| parse_element(record))
        .collect()
}

fn parse_element(bytes: &[u8]) -> Option<MenuElement> {
    let links = bytes.get(record::LINKS..record::LINKS + 4)?;
    Some(MenuElement {
        id: *bytes.get(record::ID)?,
        x: read_u16_le(bytes, record::X)?,
        y: read_u16_le(bytes, record::Y)?,
        width: read_u16_le(bytes, record::WIDTH)?,
        height: read_u16_le(bytes, record::HEIGHT)?,
        links: links.iter().all(|&id| id != NO_LINK).then(|| MenuLinks {
            up: links[0],
            down: links[1],
            right: links[2],
            left: links[3],
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(id: u8, x: u16, links: [u8; 4]) -> Vec<u8> {
        let mut bytes = vec![0u8; record::LEN];
        bytes[0..2].copy_from_slice(&(record::LEN as u16).to_le_bytes());
        bytes[record::X..record::X + 2].copy_from_slice(&x.to_le_bytes());
        bytes[record::Y..record::Y + 2].copy_from_slice(&5u16.to_le_bytes());
        bytes[record::WIDTH..record::WIDTH + 2].copy_from_slice(&16u16.to_le_bytes());
        bytes[record::HEIGHT..record::HEIGHT + 2].copy_from_slice(&15u16.to_le_bytes());
        bytes[record::ID] = id;
        bytes[record::LINKS..record::LINKS + 4].copy_from_slice(&links);
        bytes[record::SPRITE_GROUP..record::SPRITE_GROUP + NAME_PREFIX.len()]
            .copy_from_slice(NAME_PREFIX);
        bytes
    }

    fn menu(records: &[Vec<u8>]) -> Vec<u8> {
        let mut body = b"menu    sample  ".to_vec();
        body.resize(0x30, 0);
        body[COUNT_OFFSET] = records.len() as u8;
        body.extend(records.iter().flatten());
        body.resize(body.len() + 8, 0);
        body
    }

    #[test]
    fn records_parse_after_the_header_with_their_links() {
        let body = menu(&[element(1, 336, [NO_LINK; 4]), element(2, 25, [1, 2, 3, 4])]);
        let elements = parse_menu_layout(&body).unwrap();
        assert_eq!(menu_name(&body), Some(&b"sample"[..]));
        assert_eq!(elements[0].links, None);
        assert_eq!(
            elements[1],
            MenuElement {
                id: 2,
                x: 25,
                y: 5,
                width: 16,
                height: 15,
                links: Some(MenuLinks {
                    up: 1,
                    down: 2,
                    right: 3,
                    left: 4
                }),
            }
        );
    }

    #[test]
    fn a_short_or_empty_record_run_does_not_parse() {
        let mut body = menu(&[element(1, 0, [1; 4])]);
        body[COUNT_OFFSET] = 2;
        assert_eq!(parse_menu_layout(&body), None);
        body[COUNT_OFFSET] = 0;
        assert_eq!(parse_menu_layout(&body), None);
        assert_eq!(parse_menu_layout(b"menu"), None);
    }
}
