//! Passive current chat getter projection; menu input and default-mode writes remain separate owners.

use crate::view_native::AppPhase;
use bevy::prelude::*;
use kuluu_render::{hud::menu_navigation::MenuNavigationSet, SceneState};
use kuluu_snapshot::{ChatSourceOrigin, SceneSnapshot, SelfChatSources, Stage};

#[derive(Resource, Clone, Default, Debug, PartialEq, Eq)]
pub struct SelfChatAvailability(Option<SelfChatSources>);
impl SelfChatAvailability {
    #[cfg(test)]
    pub fn of(source: SelfChatSources) -> Self {
        Self(Some(source))
    }
    /// None means that this provider has no qualified current source.
    pub fn linkshell_bypass(&self) -> Option<bool> {
        Some(self.0.as_ref()?.linkshell_bypass.value != 0)
    }
    /// Slots are zero-based. None means that this provider has no qualified current source.
    pub fn linkshell(&self, slot: usize) -> Option<bool> {
        self.0.as_ref()?.linkshell(slot)
    }
    pub fn linkshell_index(&self, slot: usize) -> Option<u8> {
        self.0.as_ref()?.linkshell_index(slot)
    }
    pub fn linkshell_name(&self, slot: usize) -> Option<&str> {
        self.0.as_ref()?.linkshell_name(slot)
    }
    pub fn unity(&self) -> Option<bool> {
        Some(self.0.as_ref()?.unity())
    }
    /// The current Unity, zero for none. None until the Unity receipt is ready.
    pub fn unity_affiliation(&self) -> Option<u8> {
        let source = self.0.as_ref()?;
        source
            .unity_ready
            .value
            .then_some(source.unity_affiliation.value)
    }
    /// The group colour of the equipped item in a zero-based slot: red, green
    /// and blue levels from 0 to 15. None without a current named item.
    pub fn linkshell_colour(&self, slot: usize) -> Option<[u8; 3]> {
        let source = self.0.as_ref()?;
        source.linkshell_name(slot)?;
        let bytes = source
            .linkshells
            .get(slot)?
            .item
            .value
            .metadata
            .current_bytes()?;
        Some(ffxi_proto::self_chat::linkshell_colour_levels(bytes))
    }
    pub fn identity(&self) -> Option<(u32, u64, u64)> {
        let source = self.0.as_ref()?;
        Some((source.self_id, source.zone_generation, source.epoch))
    }
    pub fn revision(&self) -> Option<u64> {
        Some(self.0.as_ref()?.revision)
    }
}

/// The Unity chat setting from the latest s2c 0x061: true for Active. The
/// Unity Info page shows it, and the Chat selector dims the Unity name while
/// it is false. None until the current chat source has received one.
#[derive(Resource, Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct UnityChatPreference(pub Option<bool>);

pub struct ChatAvailabilityPlugin;
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChatAvailabilitySet;
impl Plugin for ChatAvailabilityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelfChatAvailability>()
            .init_resource::<UnityChatPreference>()
            .configure_sets(
                Update,
                ChatAvailabilitySet.before(MenuNavigationSet::Providers),
            )
            .add_systems(Update, project.in_set(ChatAvailabilitySet))
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}
fn resolved(snapshot: &SceneSnapshot) -> Option<SelfChatSources> {
    let source = snapshot.self_chat_sources.as_ref()?;
    (source.epoch != 0
        && snapshot.stage == Stage::InZone
        && snapshot.self_char_id == Some(source.self_id)
        && source.self_id != 0
        && source.zone_generation == snapshot.zone_generation)
        .then(|| source.clone())
}
fn project(
    scene: Option<Res<SceneState>>,
    phase: Option<Res<State<AppPhase>>>,
    mut output: ResMut<SelfChatAvailability>,
    mut preference: ResMut<UnityChatPreference>,
) {
    let next = if phase.is_some_and(|phase| *phase.get() == AppPhase::InGame) {
        scene.as_deref().and_then(|scene| resolved(&scene.snapshot))
    } else {
        None
    };
    let active = UnityChatPreference(
        next.as_ref()
            .filter(|source| source.unity_chat_preference.origin == ChatSourceOrigin::Received)
            .map(SelfChatSources::unity_chat_active),
    );
    if output.0 != next {
        output.0 = next;
    }
    preference.set_if_neq(active);
}
fn reset(mut output: ResMut<SelfChatAvailability>, mut preference: ResMut<UnityChatPreference>) {
    output.0 = None;
    preference.0 = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{
        ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource, ChatSourceValue,
    };
    fn initialized() -> SelfChatSources {
        SelfChatSources {
            self_id: 7,
            zone_generation: 3,
            epoch: 9,
            revision: 1,
            linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                reference: ChatSourceValue::initialized(ChatLinkshellReference::default()),
                item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
            }),
            linkshell_bypass: ChatSourceValue::initialized(0),
            unity_affiliation: ChatSourceValue::initialized(0),
            unity_ready: ChatSourceValue::initialized(false),
            unity_chat_preference: ChatSourceValue::initialized(0),
        }
    }
    #[test]
    fn projection_distinguishes_legacy_omission_from_initialized_empty_and_rejects_stale_identity()
    {
        let mut snapshot = SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(7),
            zone_generation: 3,
            ..Default::default()
        };
        assert!(resolved(&snapshot).is_none());
        snapshot.self_chat_sources = Some(initialized());
        let frame = SelfChatAvailability(resolved(&snapshot));
        assert_eq!(frame.linkshell(0), Some(false));
        assert_eq!(frame.linkshell(1), Some(false));
        assert_eq!(frame.unity(), Some(false));
        snapshot.self_char_id = Some(8);
        assert!(resolved(&snapshot).is_none());
        snapshot.self_char_id = Some(7);
        snapshot.zone_generation += 1;
        assert!(resolved(&snapshot).is_none());
        snapshot.zone_generation = 3;
        snapshot.stage = Stage::Disconnected;
        assert!(resolved(&snapshot).is_none());
    }
    #[test]
    fn optional_passive_plugin_owns_no_input_or_menu_provider_and_cleans_phase_loss() {
        let mut omitted = App::new();
        omitted.update();
        assert!(!omitted.world().contains_resource::<SelfChatAvailability>());
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<AppPhase>();
        app.add_plugins(ChatAvailabilityPlugin);
        app.update();
        assert_eq!(app.world().resource::<SelfChatAvailability>().unity(), None);
        assert!(!app.world().contains_resource::<kuluu_render::InputMode>());
        assert!(!app
            .world()
            .contains_resource::<kuluu_render::hud::menu_navigation::MenuProviders>());
        app.world_mut().resource_mut::<SelfChatAvailability>().0 = Some(initialized());
        app.update();
        assert_eq!(app.world().resource::<SelfChatAvailability>().unity(), None);
    }
    #[test]
    fn bypass_preserves_unknown_and_uses_the_full_current_nonzero_word() {
        assert_eq!(SelfChatAvailability::default().linkshell_bypass(), None);
        for (word, expected) in [(0, false), (1, true), (256, true), (65535, true)] {
            let mut source = initialized();
            source.linkshell_bypass = ChatSourceValue::received(word);
            let frame = SelfChatAvailability(Some(source));
            assert_eq!(frame.linkshell_bypass(), Some(expected));
            assert_eq!(frame.linkshell(0), Some(expected));
            assert_eq!(frame.linkshell(1), Some(expected));
        }
        let mut snapshot = SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(7),
            zone_generation: 3,
            self_chat_sources: Some(initialized()),
            ..Default::default()
        };
        snapshot
            .self_chat_sources
            .as_mut()
            .unwrap()
            .linkshell_bypass = ChatSourceValue::received(65535);
        assert_eq!(
            SelfChatAvailability(resolved(&snapshot)).linkshell_bypass(),
            Some(true)
        );
        snapshot.zone_generation += 1;
        assert_eq!(
            SelfChatAvailability(resolved(&snapshot)).linkshell_bypass(),
            None
        );
    }
}
