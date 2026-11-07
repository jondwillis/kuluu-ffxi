//! Current original chat getter values retain their independent initialization and receipt origins.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatSourceOrigin {
    Initialized,
    Received,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSourceValue<T> {
    pub value: T,
    pub origin: ChatSourceOrigin,
}
impl<T> ChatSourceValue<T> {
    pub fn initialized(value: T) -> Self {
        Self {
            value,
            origin: ChatSourceOrigin::Initialized,
        }
    }
    pub fn received(value: T) -> Self {
        Self {
            value,
            origin: ChatSourceOrigin::Received,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatLinkshellReference {
    pub container: u8,
    pub index: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatLinkshellItem {
    pub item_number: u16,
    pub name: Option<String>,
    pub extdata: Option<[u8; 24]>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatLinkshellSource {
    pub reference: ChatSourceValue<ChatLinkshellReference>,
    pub item: ChatSourceValue<ChatLinkshellItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfChatSources {
    pub self_id: u32,
    pub zone_generation: u64,
    pub epoch: u64,
    pub revision: u64,
    pub linkshells: [ChatLinkshellSource; 2],
    pub linkshell_bypass: ChatSourceValue<u16>,
    pub unity_affiliation: ChatSourceValue<u8>,
    pub unity_ready: ChatSourceValue<bool>,
}
impl SelfChatSources {
    pub fn linkshell(&self, slot: usize) -> Option<bool> {
        let slot = self.linkshells.get(slot)?;
        Some(
            self.linkshell_bypass.value != 0
                || (slot.reference.value.index != 0 && slot.item.value.item_number != 0),
        )
    }
    pub fn linkshell_name(&self, slot: usize) -> Option<&str> {
        if self.linkshell_bypass.value != 0 {
            return None;
        }
        let slot = self.linkshells.get(slot)?;
        (slot.reference.value.index != 0 && slot.item.value.item_number != 0)
            .then_some(slot.item.value.name.as_deref())
            .flatten()
    }
    pub fn unity(&self) -> bool {
        self.unity_ready.value && self.unity_affiliation.value != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_origins_round_trip_without_equating_initialization_with_receipt() {
        let initial = ChatSourceValue::initialized(0u8);
        let received = ChatSourceValue::received(0u8);
        assert_ne!(initial, received);
        let bytes = serde_json::to_vec(&initial).unwrap();
        assert_eq!(
            serde_json::from_slice::<ChatSourceValue<u8>>(&bytes).unwrap(),
            initial
        );
    }
    #[test]
    fn optional_snapshot_source_preserves_origins_and_legacy_omission_is_unknown() {
        let source = SelfChatSources {
            self_id: 7,
            zone_generation: 3,
            epoch: 9,
            revision: 2,
            linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                reference: ChatSourceValue::initialized(ChatLinkshellReference::default()),
                item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
            }),
            linkshell_bypass: ChatSourceValue::initialized(0),
            unity_affiliation: ChatSourceValue::received(0),
            unity_ready: ChatSourceValue::initialized(false),
        };
        let snapshot = crate::SceneSnapshot {
            self_chat_sources: Some(source.clone()),
            ..Default::default()
        };
        let json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(
            serde_json::from_value::<crate::SceneSnapshot>(json.clone())
                .unwrap()
                .self_chat_sources,
            Some(source.clone())
        );
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        assert_eq!(
            postcard::from_bytes::<crate::SceneSnapshot>(&bytes)
                .unwrap()
                .self_chat_sources,
            Some(source)
        );
        let mut legacy = json;
        legacy.as_object_mut().unwrap().remove("self_chat_sources");
        assert!(serde_json::from_value::<crate::SceneSnapshot>(legacy)
            .unwrap()
            .self_chat_sources
            .is_none());
    }
}
