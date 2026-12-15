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
pub enum ChatItemMetadata {
    #[default]
    Unknown,
    InitializedZero,
    ClearedZero,
    Received([u8; 24]),
}

impl ChatItemMetadata {
    pub fn current_bytes(&self) -> Option<&[u8; 24]> {
        match self {
            Self::Unknown => None,
            Self::InitializedZero | Self::ClearedZero => Some(&[0; 24]),
            Self::Received(bytes) => Some(bytes),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatLinkshellItem {
    pub item_number: u16,
    /// Projection from current metadata bytes; unknown metadata cannot qualify a cached name.
    pub name: Option<String>,
    #[serde(default)]
    pub metadata: ChatItemMetadata,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldLinkshellItem {
    pub container: u8,
    pub index: u8,
    pub item: ChatSourceValue<ChatLinkshellItem>,
}

/// Scoped item receipts. An empty list does not establish that inventory loading is complete.
/// Consumers must join these receipts to the current inventory by identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldLinkshellItems {
    pub self_id: u32,
    pub zone_generation: u64,
    pub epoch: u64,
    pub revision: u64,
    pub items: Vec<HeldLinkshellItem>,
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
    /// The s2c 0x061 Unity chat setting. Zero dims the Unity name; it does not change availability.
    pub unity_chat_preference: ChatSourceValue<u32>,
}
impl SelfChatSources {
    pub fn linkshell(&self, slot: usize) -> Option<bool> {
        let slot = self.linkshells.get(slot)?;
        Some(
            self.linkshell_bypass.value != 0
                || (slot.reference.value.index != 0 && slot.item.value.item_number != 0),
        )
    }
    /// The inventory index of the item equipped in a zero-based slot.
    pub fn linkshell_index(&self, slot: usize) -> Option<u8> {
        let index = self.linkshells.get(slot)?.reference.value.index;
        u8::try_from(index).ok().filter(|index| *index != 0)
    }
    pub fn linkshell_name(&self, slot: usize) -> Option<&str> {
        if self.linkshell_bypass.value != 0 {
            return None;
        }
        let slot = self.linkshells.get(slot)?;
        if slot.item.value.metadata.current_bytes()?[9] == 0 {
            return None;
        }
        (slot.reference.value.index != 0 && slot.item.value.item_number != 0)
            .then_some(slot.item.value.name.as_deref())
            .flatten()
    }
    pub fn unity(&self) -> bool {
        self.unity_ready.value && self.unity_affiliation.value != 0
    }
    pub fn unity_chat_active(&self) -> bool {
        self.unity_chat_preference.value != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_receipts_roundtrip_with_identity_and_scope() {
        let held = HeldLinkshellItems {
            self_id: 7,
            zone_generation: 3,
            epoch: 9,
            revision: 2,
            items: vec![HeldLinkshellItem {
                container: 0,
                index: 5,
                item: ChatSourceValue::received(ChatLinkshellItem {
                    item_number: 513,
                    name: None,
                    metadata: ChatItemMetadata::Unknown,
                }),
            }],
        };
        let snapshot = crate::SceneSnapshot {
            held_linkshell_items: Some(held.clone()),
            ..Default::default()
        };
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        let decoded: crate::SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(decoded.held_linkshell_items, Some(held));
        let mut json = serde_json::to_value(snapshot).unwrap();
        json.as_object_mut().unwrap().remove("held_linkshell_items");
        assert!(serde_json::from_value::<crate::SceneSnapshot>(json)
            .unwrap()
            .held_linkshell_items
            .is_none());
    }

    #[test]
    fn current_metadata_origins_roundtrip_and_legacy_name_cannot_qualify_unknown_bytes() {
        let origins = [
            ChatItemMetadata::Unknown,
            ChatItemMetadata::InitializedZero,
            ChatItemMetadata::ClearedZero,
            ChatItemMetadata::Received([0; 24]),
        ];
        for (index, metadata) in origins.iter().enumerate() {
            for other in &origins[index + 1..] {
                assert_ne!(metadata, other);
            }
            assert_eq!(
                serde_json::from_value::<ChatItemMetadata>(serde_json::to_value(metadata).unwrap())
                    .unwrap(),
                *metadata
            );
            assert_eq!(
                postcard::from_bytes::<ChatItemMetadata>(&postcard::to_allocvec(metadata).unwrap())
                    .unwrap(),
                *metadata
            );
            assert_eq!(metadata.current_bytes(), (index != 0).then_some(&[0; 24]));
        }
        let legacy: ChatLinkshellItem = serde_json::from_value(serde_json::json!({
            "item_number": 513, "name": "Stale", "extdata": vec![0; 24]
        }))
        .unwrap();
        assert_eq!(legacy.metadata, ChatItemMetadata::Unknown);
        let mut source = SelfChatSources {
            self_id: 7,
            zone_generation: 1,
            epoch: 1,
            revision: 1,
            linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                reference: ChatSourceValue::received(ChatLinkshellReference {
                    container: 0,
                    index: 1,
                }),
                item: ChatSourceValue::received(legacy.clone()),
            }),
            linkshell_bypass: ChatSourceValue::initialized(0),
            unity_affiliation: ChatSourceValue::received(2),
            unity_ready: ChatSourceValue::received(true),
            unity_chat_preference: ChatSourceValue::initialized(0),
        };
        assert_eq!(source.linkshell(0), Some(true));
        assert_eq!(source.linkshell_name(0), None);
        assert!(source.unity());
        source.linkshells[0].item.value.metadata = ChatItemMetadata::ClearedZero;
        assert_eq!(source.linkshell_name(0), None);
    }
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
            unity_chat_preference: ChatSourceValue::initialized(0),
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
