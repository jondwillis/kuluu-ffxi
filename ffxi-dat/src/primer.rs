//! The Adventuring Primer's topic and entry lists, read from the install.
//!
//! Provenance (kuluu-next-p67v): the client's FTABLE maps file ids 55677 and
//! 55678 to `ROM/332/48.DAT` and `ROM/332/49.DAT` on game 30261102_0. The
//! Japanese pair is 55557 and 55558 (`ROM/332/46.DAT` and `47.DAT`); the
//! English pair is the next language slot. Each file rotates every byte left
//! by 3 bits. The reference lists these strings in the same order
//! (artifacts/parity-survey-20261111/pairs/r07-primer.png, ref-r1/r08r.png).
//!
//! Layout, read from the install and not from any other implementation: both
//! files hold 0x1400-byte blocks. A block starts with a `u32` id. In the topic
//! file the block then holds a `u16` kind, a `u16` entry count and that many
//! `u32` entry ids, in display order, and its text starts 0x100 bytes into
//! the block. In the entry file the text starts at the block's first byte.
//! Text is a run of zero-ended ASCII strings after a small binary header.
//! A topic carries its name and a description. An entry carries three
//! titles and a description. Entry pages are images that this module does not
//! read.

use std::collections::HashMap;

use crate::archive::DatRoot;

/// File id of the English entry table (`ROM/332/48.DAT` on game 30261102_0).
pub const PRIMER_ENTRY_FILE_ID: u32 = 55677;

/// File id of the English topic table (`ROM/332/49.DAT` on game 30261102_0).
pub const PRIMER_TOPIC_FILE_ID: u32 = 55678;

/// Builds whose tables were read. Others retain safe rejection.
pub const PRIMER_CLIENTS: &[&str] = &["retail-2026-11"];

const BLOCK: usize = 0x1400;
const TOPIC_TEXT_OFFSET: usize = 0x100;
/// The binary header before the first string of a text run.
const TEXT_HEADER: usize = 0x28;
const ROTATION: u32 = 3;

/// One topic of the primer, such as `Basics`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimerTopic {
    pub label: String,
    pub description: String,
    /// Entry ids in display order.
    pub entries: Vec<u32>,
}

/// One entry of a topic, such as `Movement`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimerEntry {
    pub id: u32,
    /// The text of the entry's list row.
    pub label: String,
    pub description: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PrimerTables {
    topics: Vec<PrimerTopic>,
    entries: HashMap<u32, PrimerEntry>,
}

fn decode(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|b| b.rotate_left(ROTATION)).collect()
}

fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        bytes.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

/// Zero-ended printable runs of two bytes or more. Shorter runs are the
/// numeric fields that sit between the strings.
fn strings(block: &[u8], from: usize) -> Vec<String> {
    let mut found = Vec::new();
    let mut start = None;
    for (index, &byte) in block.iter().enumerate().skip(from) {
        match (start, byte) {
            (None, 0x20..=0x7e) if block[index - 1] == 0 => start = Some(index),
            (Some(_), 0x20..=0x7e) => {}
            (Some(first), 0) => {
                if index - first >= 2 {
                    found.push(String::from_utf8_lossy(&block[first..index]).into_owned());
                }
                start = None;
            }
            _ => start = None,
        }
    }
    found
}

impl PrimerTables {
    /// `None` when either table does not have the observed shape.
    pub fn parse(topic_bytes: &[u8], entry_bytes: &[u8]) -> Option<Self> {
        let topic_bytes = decode(topic_bytes);
        let entry_bytes = decode(entry_bytes);
        if topic_bytes.is_empty()
            || !topic_bytes.len().is_multiple_of(BLOCK)
            || entry_bytes.is_empty()
            || !entry_bytes.len().is_multiple_of(BLOCK)
        {
            return None;
        }
        let mut entries = HashMap::new();
        for block in entry_bytes.as_chunks::<BLOCK>().0 {
            let id = u32_at(block, 0)?;
            let text = strings(block, TEXT_HEADER);
            // The header block of the file has no text.
            if let (Some(label), Some(description)) = (text.first(), text.get(3)) {
                entries.insert(
                    id,
                    PrimerEntry {
                        id,
                        label: label.clone(),
                        description: description.clone(),
                    },
                );
            }
        }
        let mut topics = Vec::new();
        for block in topic_bytes.as_chunks::<BLOCK>().0 {
            let count = usize::from(u16_at(block, 6)?);
            let ids = (0..count)
                .map(|index| u32_at(block, 8 + index * 4))
                .collect::<Option<Vec<_>>>()?;
            let text = strings(block, TOPIC_TEXT_OFFSET + TEXT_HEADER);
            // The file pads its last blocks with empty records.
            let (Some(label), Some(description)) = (text.first(), text.get(1)) else {
                continue;
            };
            if ids.iter().any(|id| !entries.contains_key(id)) {
                return None;
            }
            topics.push(PrimerTopic {
                label: label.clone(),
                description: description.clone(),
                entries: ids,
            });
        }
        (!topics.is_empty()).then_some(Self { topics, entries })
    }

    /// `None` for an unsupported build or a table that does not parse.
    pub fn open(root: &DatRoot) -> Option<Self> {
        if !PRIMER_CLIENTS.contains(&root.profile().name()) {
            return None;
        }
        let read = |file_id| {
            let location = root.resolve(file_id).ok()?;
            std::fs::read(location.path_under(root)).ok()
        };
        Self::parse(&read(PRIMER_TOPIC_FILE_ID)?, &read(PRIMER_ENTRY_FILE_ID)?)
    }

    /// Tables built from already read topics and entries.
    pub fn from_parts(topics: Vec<PrimerTopic>, entries: Vec<PrimerEntry>) -> Self {
        Self {
            topics,
            entries: entries.into_iter().map(|entry| (entry.id, entry)).collect(),
        }
    }

    pub fn topics(&self) -> &[PrimerTopic] {
        &self.topics
    }

    pub fn entry(&self, id: u32) -> Option<&PrimerEntry> {
        self.entries.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(prefix: &[u8], text_at: usize, strings: &[&str]) -> Vec<u8> {
        let mut block = vec![0u8; BLOCK];
        block[..prefix.len()].copy_from_slice(prefix);
        let mut at = text_at + TEXT_HEADER + 0x28;
        for text in strings {
            block[at..at + text.len()].copy_from_slice(text.as_bytes());
            at += text.len() + 8;
        }
        block
    }

    fn encode(bytes: Vec<u8>) -> Vec<u8> {
        bytes
            .into_iter()
            .map(|b| b.rotate_right(ROTATION))
            .collect()
    }

    #[test]
    fn topics_list_their_entries_in_the_order_the_table_gives() {
        let mut entries = block(&1u32.to_le_bytes(), 0, &["Header only"]);
        entries.extend(block(
            &0xf631u32.to_le_bytes(),
            0,
            &["Movement", "Movement", "Movement", "Walk or run."],
        ));
        entries.extend(block(
            &0xf632u32.to_le_bytes(),
            0,
            &["Camera", "Camera", "Camera", "Look around."],
        ));
        let mut prefix = vec![0u8; 8];
        prefix[6] = 2;
        prefix.extend(0xf632u32.to_le_bytes());
        prefix.extend(0xf631u32.to_le_bytes());
        let topics = block(&prefix, TOPIC_TEXT_OFFSET, &["Basics", "Basic information"]);
        let tables = PrimerTables::parse(&encode(topics), &encode(entries)).unwrap();
        let topic = &tables.topics()[0];
        assert_eq!(topic.label, "Basics");
        assert_eq!(topic.description, "Basic information");
        let labels: Vec<_> = topic
            .entries
            .iter()
            .map(|id| tables.entry(*id).unwrap().label.as_str())
            .collect();
        assert_eq!(labels, ["Camera", "Movement"]);
    }

    #[test]
    fn a_topic_naming_a_missing_entry_is_rejected() {
        let entries = block(&0xf631u32.to_le_bytes(), 0, &["Aa", "Aa", "Aa", "Ab"]);
        let mut prefix = vec![0u8; 8];
        prefix[6] = 1;
        prefix.extend(0xf700u32.to_le_bytes());
        let topics = block(&prefix, TOPIC_TEXT_OFFSET, &["Basics", "Basic information"]);
        assert!(PrimerTables::parse(&encode(topics), &encode(entries)).is_none());
        assert!(PrimerTables::parse(&[1, 2, 3], &[]).is_none());
    }

    #[test]
    fn installed_tables_list_the_six_observed_topics_and_basics_entries() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(tables) = PrimerTables::open(&root) else {
            return;
        };
        let labels: Vec<_> = tables.topics().iter().map(|t| t.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Basics",
                "Growing Your Character",
                "Story Content",
                "Early Content",
                "Intermediate Content",
                "Advanced Content"
            ]
        );
        let basics: Vec<_> = tables.topics()[0]
            .entries
            .iter()
            .take(8)
            .map(|id| tables.entry(*id).unwrap().label.as_str())
            .collect();
        assert_eq!(
            basics,
            [
                "Movement",
                "PCs and NPCs",
                "Targeting",
                "Action Commands",
                "Chatting",
                "Camera",
                "Log Windows",
                "Screenshots"
            ]
        );
    }
}
