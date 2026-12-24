//! The kind 0x5E model chunk (`ChunkKind::Blur`, named `effe` on Monoceros and `carv` on an
//! avatar model).
//!
//! Identified binary (the FFXiMain build behind reference pin 4cb22de1), recorded in
//! docs/actor-fixed-ambient-0x5e-implement-f3aa-w4-20261214.json: an actor whose model carries
//! this chunk draws with a fixed grey ambient instead of the area ambient. Bit 0x02 of payload
//! byte 0 keeps the actor's directional and point lights; without it they are switched off.
//!
//! The same chunk lists the tinted copies of the body that the reference draws as an outline
//! around it ([`ModelOutline`], docs/atomos-rim-cause-implement-084c-w49-20261224.json). The
//! bytes that neither type reads have no known reader.

/// The ambient that replaces the area entity ambient, per channel (0x70 of 0xFF).
pub const FIXED_AMBIENT: f32 = 112.0 / 255.0;

const KEEPS_LIGHTS: u8 = 0x02;

/// The lighting rule of a model that carries a kind 0x5E chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedLight {
    /// Whether the actor's directional and point lights stay on beside the fixed ambient.
    pub keeps_lights: bool,
}

impl FixedLight {
    /// Reads the flag byte of a kind 0x5E chunk payload. `None` for an empty payload.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let flags = *payload.first()?;
        Some(Self {
            keeps_lights: flags & KEEPS_LIGHTS != 0,
        })
    }
}

/// Payload offset of the entry count.
const OUTLINE_COUNT_AT: usize = 0x01;
/// Payload offset of the first outline entry.
const OUTLINE_ENTRIES_AT: usize = 0x0c;
const OUTLINE_ENTRY_BYTES: usize = 8;
/// Entries that the payload has room for.
pub const MAX_OUTLINE_ENTRIES: usize = 8;

/// One entry of the outline list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlineEntry {
    /// Distance of the copy from the body, in sixteenths of a pixel.
    pub radius: f32,
    /// Tint and opacity, as the stored R, G, B and A bytes.
    pub rgba: [u8; 4],
}

/// The outline list of a kind 0x5E chunk, in payload order.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelOutline {
    entries: Vec<OutlineEntry>,
}

impl ModelOutline {
    /// Reads the counted entries. `None` when the payload is too short for its own count, or
    /// when the count is above [`MAX_OUTLINE_ENTRIES`].
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let count = usize::from(*payload.get(OUTLINE_COUNT_AT)?);
        if count > MAX_OUTLINE_ENTRIES {
            return None;
        }
        let end = OUTLINE_ENTRIES_AT + count * OUTLINE_ENTRY_BYTES;
        let entries = payload
            .get(OUTLINE_ENTRIES_AT..end)?
            .as_chunks::<OUTLINE_ENTRY_BYTES>()
            .0
            .iter()
            .map(|&[r0, r1, r2, r3, r, g, b, a]| OutlineEntry {
                radius: f32::from_le_bytes([r0, r1, r2, r3]),
                rgba: [r, g, b, a],
            })
            .collect();
        Some(Self { entries })
    }

    /// The counted entries. The ring angle divides the circle by this number.
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// The entries drawn as shifted, tinted copies. The last counted entry is not one of them:
    /// the reference draws it as the untinted body and ignores its radius and colour.
    pub fn ring(&self) -> &[OutlineEntry] {
        self.entries.split_last().map_or(&[], |(_, copies)| copies)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A payload with the head and entries that the record lists for a model.
    fn payload(flags: u8, entries: &[(f32, [u8; 4])]) -> Vec<u8> {
        let mut bytes = vec![0; OUTLINE_ENTRIES_AT];
        bytes[0] = flags;
        bytes[OUTLINE_COUNT_AT] = entries.len() as u8;
        for (radius, rgba) in entries {
            bytes.extend(radius.to_le_bytes());
            bytes.extend(rgba);
        }
        bytes
    }

    #[test]
    fn the_last_counted_entry_is_not_a_ring_copy() {
        const PURPLE: [u8; 4] = [0x81, 0x1a, 0xff, 0x0d];
        let atomos = ModelOutline::parse(&payload(0x0b, &[(98.0, PURPLE); 8])).unwrap();
        assert_eq!(atomos.entry_count(), 8);
        assert_eq!(
            atomos.ring(),
            [OutlineEntry {
                radius: 98.0,
                rgba: PURPLE
            }; 7]
        );
        let avatar = [
            (50.0, [0x00, 0x00, 0xff, 0x1e]),
            (70.0, [0x62, 0x62, 0xff, 0x0f]),
            (50.0, [0x00, 0x00, 0xff, 0x14]),
            (80.0, [0x66, 0x66, 0xff, 0x14]),
        ];
        let avatar = ModelOutline::parse(&payload(0x09, &avatar)).unwrap();
        assert_eq!(avatar.ring().len(), 3);
        assert_eq!(avatar.ring()[1].radius, 70.0);
        assert_eq!(avatar.ring()[1].rgba, [0x62, 0x62, 0xff, 0x0f]);
    }

    #[test]
    fn entries_past_the_count_are_not_read() {
        let mut bytes = payload(0x0b, &[(30.0, [0xff, 0x00, 0xff, 0x10]); 8]);
        bytes[OUTLINE_COUNT_AT] = 5;
        let monoceros = ModelOutline::parse(&bytes).unwrap();
        assert_eq!(monoceros.entry_count(), 5);
        assert_eq!(monoceros.ring().len(), 4);
    }

    #[test]
    fn a_payload_too_short_for_its_count_has_no_outline() {
        let whole = payload(0x0b, &[(98.0, [1, 2, 3, 4]); 8]);
        assert_eq!(ModelOutline::parse(&whole[..whole.len() - 1]), None);
        assert_eq!(ModelOutline::parse(&[0x0b]), None);
        let mut many = whole;
        many[OUTLINE_COUNT_AT] = 9;
        assert_eq!(ModelOutline::parse(&many), None);
        let none = ModelOutline::parse(&payload(0x0b, &[])).unwrap();
        assert!(none.ring().is_empty());
    }

    #[test]
    fn bit_0x02_of_byte_0_keeps_the_lights() {
        assert_eq!(
            FixedLight::parse(&[0x0b, 0x05]),
            Some(FixedLight { keeps_lights: true })
        );
        assert_eq!(
            FixedLight::parse(&[0x09, 0x04]),
            Some(FixedLight {
                keeps_lights: false
            })
        );
        assert_eq!(FixedLight::parse(&[]), None);
    }
}
