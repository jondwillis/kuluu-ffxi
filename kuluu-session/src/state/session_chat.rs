use kuluu_snapshot::ChatHistory;
use serde::{Deserialize, Serialize};

use super::ChatLine;
use crate::wire_translate::chat_to_wire;

/// The session's chat lines with their wire form, kept in step so that each
/// snapshot shares the history and converts no line again.
#[derive(Debug, Clone, Default)]
pub struct SessionChat {
    lines: Vec<ChatLine>,
    wire: ChatHistory,
}

impl SessionChat {
    pub fn push(&mut self, line: ChatLine) {
        self.wire.push(chat_to_wire(&line));
        self.lines.push(line);
    }

    pub fn drop_oldest(&mut self, count: usize) {
        self.lines.drain(..count);
        self.wire.drop_oldest(count);
    }

    /// The history a snapshot carries.
    pub fn wire(&self) -> ChatHistory {
        self.wire.clone()
    }
}

impl std::ops::Deref for SessionChat {
    type Target = [ChatLine];

    fn deref(&self) -> &[ChatLine] {
        &self.lines
    }
}

impl From<Vec<ChatLine>> for SessionChat {
    fn from(lines: Vec<ChatLine>) -> Self {
        let wire = lines.iter().map(chat_to_wire).collect();
        Self { lines, wire }
    }
}

impl FromIterator<ChatLine> for SessionChat {
    fn from_iter<I: IntoIterator<Item = ChatLine>>(lines: I) -> Self {
        lines.into_iter().collect::<Vec<_>>().into()
    }
}

impl<'a> IntoIterator for &'a SessionChat {
    type Item = &'a ChatLine;
    type IntoIter = std::slice::Iter<'a, ChatLine>;

    fn into_iter(self) -> Self::IntoIter {
        self.lines.iter()
    }
}

impl Serialize for SessionChat {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.lines.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SessionChat {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<ChatLine>::deserialize(deserializer).map(Self::from)
    }
}
