//! The Wide Scan tracking target the HUD shows after the player chooses Track.
//!
//! The reference closes the map on Track, draws a cyan arrow on the compass
//! rim toward the creature and puts the creature's name after the clock
//! coordinates (docs/wide-scan-tracking-observations-20261120.json). The
//! session owns the raw 0x0F5 stream. This module owns what the HUD does with
//! it: the displayed name, and the end of tracking when the creature
//! disappears nearby. The compass arrow, the clock name and the map marker
//! read [`WideScanTracking`] and nothing else, so omitting
//! [`WideScanTrackingPlugin`] leaves the ordinary compass, clock and map.
//!
//! Tracking ends on a stop request, a 0x0F5 Lose, a zone change (the session
//! clears its model) or a nearby disappearance. Walking out of entity range
//! does not end it.

use bevy::prelude::*;
use kuluu_snapshot::{SceneSnapshot, WidescanTracked};

use crate::snapshot::SceneState;

/// A tracked creature that vanishes from the local entity list while it was
/// within this horizontal distance counts as disappeared. The reference kept
/// tracking at 87 and 150 yalms with the entity removed and cleared it within
/// three seconds of a GM despawn beside the player. The threshold sits between
/// those cases and is not measured.
pub const NEARBY_DISAPPEAR_YALMS: f32 = 30.0;

/// Orders [`update_widescan_tracking`] before the arrow, name and marker
/// presentation.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WideScanTrackingSet;

#[derive(Debug, Clone, PartialEq)]
struct ActiveTrack {
    act_index: u16,
    name: String,
    /// Horizontal distance at the last frame the creature was a local entity.
    last_local_distance: Option<f32>,
}

/// The target the HUD presents. Updated once per frame from the session model.
#[derive(Resource, Debug, Default)]
pub struct WideScanTracking {
    active: Option<ActiveTrack>,
    /// The session still reports this target, but the HUD ended it.
    dismissed: Option<u16>,
}

impl WideScanTracking {
    /// The tracked creature's name, empty while it is unknown.
    pub fn name(&self) -> Option<&str> {
        self.active.as_ref().map(|a| a.name.as_str())
    }

    /// The session's tracked position while the HUD still shows tracking.
    pub fn effective(&self, session: Option<WidescanTracked>) -> Option<WidescanTracked> {
        let active = self.active.as_ref()?;
        session.filter(|t| t.act_index == active.act_index)
    }

    /// Fold one frame of the session model into the HUD state.
    pub fn observe(&mut self, snap: &SceneSnapshot) {
        let Some(tracked) = snap.widescan.tracked else {
            self.active = None;
            self.dismissed = None;
            return;
        };
        if self.dismissed == Some(tracked.act_index) {
            self.active = None;
            return;
        }
        self.dismissed = None;
        let local = local_sighting(snap, tracked.act_index);
        let active = match &mut self.active {
            Some(a) if a.act_index == tracked.act_index => a,
            slot => slot.insert(ActiveTrack {
                act_index: tracked.act_index,
                name: String::new(),
                last_local_distance: None,
            }),
        };
        if active.name.is_empty() {
            active.name = tracked_name(snap, tracked.act_index);
        }
        match local {
            Some(distance) => active.last_local_distance = Some(distance),
            None if active
                .last_local_distance
                .is_some_and(|d| d <= NEARBY_DISAPPEAR_YALMS) =>
            {
                self.dismissed = Some(tracked.act_index);
                self.active = None;
            }
            None => {}
        }
    }
}

/// Horizontal distance from the player to the local entity, when both exist.
fn local_sighting(snap: &SceneSnapshot, act_index: u16) -> Option<f32> {
    let me = snap
        .entities
        .iter()
        .find(|e| Some(e.id) == snap.self_char_id)?;
    let target = snap.entities.iter().find(|e| e.act_index == act_index)?;
    let me = crate::scene::ffxi_to_bevy(me.pos);
    let target = crate::scene::ffxi_to_bevy(target.pos);
    Some(Vec2::new(target.x - me.x, target.z - me.z).length())
}

/// The server's list name, else the local entity's name.
fn tracked_name(snap: &SceneSnapshot, act_index: u16) -> String {
    let listed = snap
        .widescan
        .entries
        .iter()
        .find(|e| e.act_index == act_index)
        .map(|e| e.name.clone())
        .filter(|n| !n.is_empty());
    listed
        .or_else(|| {
            snap.entities
                .iter()
                .find(|e| e.act_index == act_index)
                .and_then(|e| e.name.clone())
        })
        .unwrap_or_default()
}

pub fn update_widescan_tracking(scene: Res<SceneState>, mut tracking: ResMut<WideScanTracking>) {
    tracking.observe(&scene.snapshot);
}

/// Present while a Wide Scan provider owns the map's Wide Scan keys, the
/// Track request and the rows that open them. Kuluu's key dispatch reads it;
/// without it the map's Wide Scan row does nothing.
#[derive(Resource, Debug, Default)]
pub struct WideScanInputOwner;

/// Wide Scan tracking presentation state. One owner: the compass arrow, the
/// clock name and the map marker all follow this resource.
pub struct WideScanTrackingPlugin;

impl Plugin for WideScanTrackingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WideScanTracking>()
            .init_resource::<WideScanInputOwner>()
            .add_systems(Update, update_widescan_tracking.in_set(WideScanTrackingSet));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{Entity, EntityKind, Vec3 as Wire, WidescanEntry, WidescanList};

    fn entity(id: u32, act_index: u16, name: &str, x: f32) -> Entity {
        Entity {
            id,
            act_index,
            kind: EntityKind::Mob,
            name: Some(name.to_string()),
            pos: Wire { x, y: 0.0, z: 0.0 },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
        }
    }

    fn snap(tracked: Option<u16>, others: Vec<Entity>) -> SceneSnapshot {
        let mut entities = vec![entity(1, 1, "Me", 0.0)];
        entities.extend(others);
        SceneSnapshot {
            self_char_id: Some(1),
            entities,
            widescan: WidescanList {
                entries: vec![WidescanEntry {
                    act_index: 60,
                    level: 3,
                    kind: 2,
                    rel_x: 0,
                    rel_z: 0,
                    name: "Forest Hare".to_string(),
                }],
                tracked: tracked.map(|act_index| WidescanTracked {
                    act_index,
                    x: 10.0,
                    y: 0.0,
                    z: 10.0,
                }),
            },
            ..Default::default()
        }
    }

    #[test]
    fn tracking_takes_the_listed_name() {
        let mut t = WideScanTracking::default();
        t.observe(&snap(Some(60), vec![]));
        assert_eq!(t.name(), Some("Forest Hare"));
    }

    #[test]
    fn the_name_survives_the_entry_list_being_replaced() {
        let mut t = WideScanTracking::default();
        let mut s = snap(Some(60), vec![]);
        t.observe(&s);
        s.widescan.entries.clear();
        t.observe(&s);
        assert_eq!(t.name(), Some("Forest Hare"));
    }

    #[test]
    fn range_removal_keeps_tracking() {
        let mut t = WideScanTracking::default();
        t.observe(&snap(Some(60), vec![entity(2, 60, "Forest Hare", 48.0)]));
        t.observe(&snap(Some(60), vec![]));
        assert_eq!(t.name(), Some("Forest Hare"));
        t.observe(&snap(Some(60), vec![entity(2, 60, "Forest Hare", 31.0)]));
        assert_eq!(t.name(), Some("Forest Hare"));
    }

    #[test]
    fn nearby_disappearance_ends_tracking_until_the_session_clears() {
        let mut t = WideScanTracking::default();
        t.observe(&snap(Some(60), vec![entity(2, 60, "Forest Hare", 5.0)]));
        t.observe(&snap(Some(60), vec![]));
        assert_eq!(t.name(), None);
        let session = snap(Some(60), vec![]).widescan.tracked;
        assert_eq!(t.effective(session), None);
        t.observe(&snap(Some(60), vec![entity(2, 60, "Forest Hare", 5.0)]));
        assert_eq!(t.name(), None, "a dismissed target stays dismissed");
        t.observe(&snap(None, vec![]));
        t.observe(&snap(Some(60), vec![entity(2, 60, "Forest Hare", 5.0)]));
        assert_eq!(t.name(), Some("Forest Hare"), "a new Track starts again");
    }

    #[test]
    fn stop_zone_change_and_lose_clear_tracking() {
        let mut t = WideScanTracking::default();
        t.observe(&snap(Some(60), vec![]));
        assert!(t.name().is_some());
        t.observe(&snap(None, vec![]));
        assert_eq!(t.name(), None);
        assert_eq!(t.effective(None), None);
    }

    #[test]
    fn a_new_target_replaces_the_old_name() {
        let mut t = WideScanTracking::default();
        t.observe(&snap(Some(60), vec![]));
        t.observe(&snap(Some(70), vec![entity(3, 70, "Tunnel Worm", 20.0)]));
        assert_eq!(t.name(), Some("Tunnel Worm"));
    }

    fn tracking_app(plugins: bevy::app::PluginGroupBuilder) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .add_plugins(plugins);
        app
    }

    fn lone_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .add_plugins(WideScanTrackingPlugin);
        app
    }

    #[test]
    fn one_plugin_owns_tracking_inside_the_map_group() {
        let group = crate::minimap::MapPlugins.build();
        let app = tracking_app(group);
        assert!(app.is_plugin_added::<WideScanTrackingPlugin>());
        assert!(app.world().contains_resource::<WideScanTracking>());
        // Adding the group twice must not be possible; the plugin is unique.
        assert!(WideScanTrackingPlugin.is_unique());
    }

    #[test]
    fn omitting_the_plugin_leaves_the_map_data_and_minimap() {
        let app = tracking_app(
            crate::minimap::MapPlugins
                .build()
                .disable::<WideScanTrackingPlugin>(),
        );
        let world = app.world();
        assert!(!world.contains_resource::<WideScanTracking>());
        assert!(world.contains_resource::<crate::minimap::MinimapState>());
        assert!(world.contains_resource::<crate::minimap::MinimapView>());
    }

    #[test]
    fn the_update_system_follows_the_session_and_clears_on_zone_change() {
        let mut app = lone_app();
        app.world_mut().resource_mut::<SceneState>().snapshot = snap(Some(60), vec![]);
        app.update();
        assert_eq!(
            app.world().resource::<WideScanTracking>().name(),
            Some("Forest Hare")
        );
        // Zone replacement and logout clear the session's tracked target.
        app.world_mut().resource_mut::<SceneState>().snapshot = SceneSnapshot::default();
        app.update();
        let t = app.world().resource::<WideScanTracking>();
        assert_eq!(t.name(), None);
        assert_eq!(t.effective(None), None);
    }

    #[test]
    fn presentation_ordered_after_the_set_sees_the_same_frame() {
        #[derive(Resource, Default)]
        struct Seen(Option<String>);
        fn read(t: Res<WideScanTracking>, mut seen: ResMut<Seen>) {
            seen.0 = t.name().map(str::to_string);
        }
        let mut app = lone_app();
        app.init_resource::<Seen>()
            .add_systems(Update, read.after(WideScanTrackingSet));
        app.world_mut().resource_mut::<SceneState>().snapshot = snap(Some(60), vec![]);
        app.update();
        assert_eq!(
            app.world().resource::<Seen>().0.as_deref(),
            Some("Forest Hare")
        );
    }

    #[test]
    fn the_plugin_is_the_only_input_owner_and_a_second_provider_replaces_it() {
        let app = lone_app();
        assert!(app.world().contains_resource::<WideScanInputOwner>());

        // A replacement provider disables the first and supplies the same contracts.
        struct OtherProvider;
        impl Plugin for OtherProvider {
            fn build(&self, app: &mut App) {
                app.init_resource::<WideScanTracking>()
                    .init_resource::<WideScanInputOwner>();
            }
        }
        let app = tracking_app(
            crate::minimap::MapPlugins
                .build()
                .disable::<WideScanTrackingPlugin>()
                .add(OtherProvider),
        );
        assert!(!app.is_plugin_added::<WideScanTrackingPlugin>());
        assert!(app.is_plugin_added::<OtherProvider>());
        assert!(app.world().contains_resource::<WideScanInputOwner>());
        assert!(app.world().contains_resource::<WideScanTracking>());
    }

    #[test]
    fn omitting_the_provider_removes_the_input_owner_but_keeps_map_and_clock_data() {
        let app = tracking_app(
            crate::minimap::MapPlugins
                .build()
                .disable::<WideScanTrackingPlugin>(),
        );
        assert!(!app.world().contains_resource::<WideScanInputOwner>());
        assert!(app
            .world()
            .contains_resource::<crate::minimap::MinimapState>());
    }
}
