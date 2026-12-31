//! PC Armor Display Static (`docs/charts/config-options-without-effect.md#pc-armor-display-static`):
//! other players are drawn in one armour set.
//!
//! The setting acts on a look when it is applied. A switch of the setting alone redraws nobody.
//! The snapshot keeps the server's look; [`ReplacedLook`] marks an actor that draws the set.
//! Not covered: a repeat of the look an actor already has, which the snapshot does not report.

use bevy::prelude::*;
use kuluu_render_core::components::{LookComp, ReplacedLook};
use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};
use kuluu_snapshot::{Entity as WireEntity, EntityKind, EntityLook};

/// The Misc. page opens on Normal.
pub const PC_ARMOR_DISPLAY_INITIAL: u16 = 0;
/// The model of the body, hands, legs and feet in the set. The head is bare.
const STATIC_ARMOR_MODEL: u16 = 8;
const BARE_HEAD_MODEL: u16 = 0;
/// The races a player's armour models exist for; 0 draws as race 1.
const LAST_PERSON_RACE: u8 = 8;
/// NPC and trust ids carry a zone in these bits. A player's id has none.
const NON_PLAYER_ID_BITS: u32 = 0xff00_0000;

pub fn armor_is_static(values: Option<&ConfigFieldValues>) -> bool {
    values.is_some_and(|values| {
        values.get_or(ConfigKey::PC_ARMOR_DISPLAY, PC_ARMOR_DISPLAY_INITIAL) != 0
    })
}

/// `look` in the static armour. `None` for an actor that keeps its look: the player's own
/// character, an NPC or trust, and a costume or monster form, which has no armour.
fn static_armor(wire: &WireEntity, is_self: bool, look: EntityLook) -> Option<EntityLook> {
    if is_self || wire.kind != EntityKind::Pc || wire.id & NON_PLAYER_ID_BITS != 0 {
        return None;
    }
    let EntityLook::Equipped {
        face,
        race: race @ 0..=LAST_PERSON_RACE,
        main,
        sub,
        ranged,
        ..
    } = look
    else {
        return None;
    };
    Some(EntityLook::Equipped {
        face,
        race,
        head: BARE_HEAD_MODEL,
        body: STATIC_ARMOR_MODEL,
        hands: STATIC_ARMOR_MODEL,
        legs: STATIC_ARMOR_MODEL,
        feet: STATIC_ARMOR_MODEL,
        main,
        sub,
        ranged,
    })
}

/// Applies the server's `look` to `actor`, in the static armour when `is_static`.
pub(crate) fn apply_look(
    actor: &mut EntityCommands,
    wire: &WireEntity,
    is_self: bool,
    look: EntityLook,
    is_static: bool,
) {
    let drawn = is_static
        .then(|| static_armor(wire, is_self, look))
        .flatten();
    match drawn {
        Some(drawn) => {
            actor.try_insert((LookComp(drawn), ReplacedLook(look)));
        }
        None => {
            actor
                .try_insert(LookComp(look))
                .try_remove::<ReplacedLook>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{sync_entity_looks_system, TrackedEntities};
    use kuluu_render_core::components::IsSelf;
    use kuluu_render_core::snapshot::SceneState;

    const PEER: u32 = 21;

    fn gear(body: u16) -> EntityLook {
        EntityLook::Equipped {
            face: 3,
            race: 2,
            head: 40,
            body,
            hands: 41,
            legs: 42,
            feet: 43,
            main: 44,
            sub: 45,
            ranged: 46,
        }
    }

    fn set() -> EntityLook {
        EntityLook::Equipped {
            face: 3,
            race: 2,
            head: 0,
            body: 8,
            hands: 8,
            legs: 8,
            feet: 8,
            main: 44,
            sub: 45,
            ranged: 46,
        }
    }

    fn wire(id: u32, kind: &str, look: EntityLook) -> WireEntity {
        let record: WireEntity = serde_json::from_value(serde_json::json!({
            "id": id, "act_index": 1025, "kind": kind, "name": "Peer",
            "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
            "bt_target_id": 0
        }))
        .expect("a minimal entity");
        WireEntity {
            look: Some(look),
            ..record
        }
    }

    #[test]
    fn only_another_player_in_gear_takes_the_set() {
        let look = gear(50);
        let of = |id, kind, is_self, look| static_armor(&wire(id, kind, look), is_self, look);
        assert_eq!(of(PEER, "pc", false, look), Some(set()));
        assert_eq!(of(PEER, "pc", true, look), None, "own character");
        assert_eq!(of(0x010E_6001, "npc", false, look), None, "NPC or trust");
        assert_eq!(of(0x010E_6001, "pc", false, look), None, "event actor");
        let costume = EntityLook::Standard { modelid: 564 };
        assert_eq!(of(PEER, "pc", false, costume), None, "costume");
    }

    struct Scene {
        app: App,
        actor: Entity,
    }

    impl Scene {
        fn new(is_self: bool) -> Self {
            let mut app = App::new();
            app.init_resource::<SceneState>()
                .init_resource::<TrackedEntities>()
                .init_resource::<ConfigFieldValues>()
                .add_systems(Update, sync_entity_looks_system);
            let actor = app.world_mut().spawn_empty().id();
            if is_self {
                app.world_mut().entity_mut(actor).insert(IsSelf);
            }
            app.world_mut()
                .resource_mut::<TrackedEntities>()
                .by_id
                .insert(PEER, actor);
            Self { app, actor }
        }

        fn display(&mut self, value: u16) {
            self.app
                .world_mut()
                .resource_mut::<ConfigFieldValues>()
                .set(ConfigKey::PC_ARMOR_DISPLAY, value);
        }

        /// Publishes the peer in `entity` and returns the look it draws.
        fn publish(&mut self, entity: WireEntity) -> EntityLook {
            let mut state = self.app.world_mut().resource_mut::<SceneState>();
            state.snapshot.entities = vec![entity.clone()];
            state.dirty = true;
            self.app.update();
            let snapshot = &self.app.world().resource::<SceneState>().snapshot;
            assert_eq!(snapshot.entities[0].look, entity.look);
            self.app.world().get::<LookComp>(self.actor).unwrap().0
        }
    }

    #[test]
    fn the_setting_acts_at_the_next_look_and_not_at_the_switch() {
        let mut scene = Scene::new(false);
        let peer = |body| wire(PEER, "pc", gear(body));
        assert_eq!(scene.publish(peer(50)), gear(50));
        scene.display(1);
        assert_eq!(scene.publish(peer(50)), gear(50), "switch to Static alone");
        assert_eq!(scene.publish(peer(51)), set());
        assert_eq!(scene.publish(peer(51)), set(), "a repeat keeps the set");
        scene.display(0);
        assert_eq!(scene.publish(peer(51)), set(), "switch to Normal alone");
        assert_eq!(scene.publish(peer(52)), gear(52));
        assert!(scene.app.world().get::<ReplacedLook>(scene.actor).is_none());
    }

    #[test]
    fn a_costume_draws_under_static_and_the_set_returns_after_it() {
        let mut scene = Scene::new(false);
        scene.display(1);
        let peer = wire(PEER, "pc", gear(50));
        assert_eq!(scene.publish(peer.clone()), set());
        let costumed = WireEntity {
            costume: Some(564),
            ..peer.clone()
        };
        assert_eq!(
            scene.publish(costumed),
            EntityLook::Standard { modelid: 564 }
        );
        assert_eq!(scene.publish(peer), set());
    }

    #[test]
    fn the_own_character_keeps_its_look_under_static() {
        let mut scene = Scene::new(true);
        scene.display(1);
        assert_eq!(scene.publish(wire(PEER, "pc", gear(50))), gear(50));
    }

    #[test]
    fn an_actor_that_becomes_the_own_character_takes_its_look_back() {
        let mut scene = Scene::new(false);
        scene.display(1);
        assert_eq!(scene.publish(wire(PEER, "pc", gear(50))), set());
        scene.app.world_mut().entity_mut(scene.actor).insert(IsSelf);
        assert_eq!(scene.publish(wire(PEER, "pc", gear(50))), gear(50));
    }
}
