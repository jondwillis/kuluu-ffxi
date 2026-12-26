//! What the quick Commands list is opened on.

use crate::input_mode::{EngagedActionMenuToken, WorldCommandsEntry};

/// The reach of the rows that act on a nearby target.
pub const NPC_INTERACT_YALMS: f32 = 6.0;

/// Reach of a door-look object, which covers doors and the lift levers. The
/// reference pulled the Fort Ghelsba lever at 3.9 yalms and refused it at 4.1.
pub const DOOR_INTERACT_YALMS: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CommandsTargetKind {
    /// No target, or one that adds no rows, such as a pet.
    #[default]
    None,
    SelfPc,
    Pc,
    Npc,
    Mob,
    Door,
}

/// The state the Commands rows come from. It is taken when the list opens.
/// Afterwards the mount fields follow the world and the engaged-menu owner
/// sets the fight fields. The list closes when `entry` or `target` stops
/// matching the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CommandsContext {
    pub entry: WorldCommandsEntry,
    /// The target selected when the list opened.
    pub target: Option<u32>,
    pub target_kind: CommandsTargetKind,
    /// The target is within [`NPC_INTERACT_YALMS`].
    pub in_range: bool,
    pub engaged: bool,
    /// The fishing gate holds: idle, a rod equipped, and water in reach.
    pub can_fish: bool,
    /// The party's treasure pool holds at least one item.
    pub treasure: bool,
    pub mounted: bool,
    /// The mount is a chocobo, which can dig.
    pub chocobo: bool,
    /// The `/dig` rule refuses here, so the list leaves Dig out. The Commands
    /// route owner writes it; `observe` leaves it false.
    pub dig_refused: bool,
    /// The player is a monipulator, which shortens the self action list.
    pub monipulator: bool,
    /// Set while the engaged-menu owner keeps the list open through a fight.
    pub engaged_menu: Option<EngagedActionMenuToken>,
}

impl CommandsContext {
    /// The context for `target` in the current scene. `None` until the player
    /// is in a zone with a character id.
    pub fn observe(
        snapshot: &kuluu_snapshot::SceneSnapshot,
        target: Option<u32>,
        engaged: bool,
        can_fish: bool,
    ) -> Option<Self> {
        use kuluu_snapshot::EntityKind;

        if snapshot.stage != kuluu_snapshot::Stage::InZone {
            return None;
        }
        let self_id = snapshot.self_char_id.filter(|id| *id != 0)?;
        let entity = target.and_then(|id| snapshot.entities.iter().find(|e| e.id == id));
        let (target_kind, in_range) = match entity {
            Some(e) => {
                let kind = if matches!(e.look, Some(kuluu_snapshot::EntityLook::Door { .. })) {
                    CommandsTargetKind::Door
                } else {
                    match e.kind {
                        EntityKind::Pc if e.id == self_id => CommandsTargetKind::SelfPc,
                        EntityKind::Pc => CommandsTargetKind::Pc,
                        EntityKind::Npc => CommandsTargetKind::Npc,
                        EntityKind::Mob => CommandsTargetKind::Mob,
                        EntityKind::Pet | EntityKind::Other => CommandsTargetKind::None,
                    }
                };
                let here = snapshot.self_pos.pos;
                let (dx, dy, dz) = (e.pos.x - here.x, e.pos.y - here.y, e.pos.z - here.z);
                let yalms = if kind == CommandsTargetKind::Door {
                    DOOR_INTERACT_YALMS
                } else {
                    NPC_INTERACT_YALMS
                };
                let reach = yalms * yalms;
                // The reference opens the Mog House exit door from the room
                // centre, about 8 yalms away (docs/mog-house-exit-destinations-
                // observations-20261215.json); the room holds no farther spot.
                let in_room_door = e.id == kuluu_snapshot::MH_DOOR_NPC_ID;
                (kind, in_room_door || dx * dx + dy * dy + dz * dz <= reach)
            }
            None => (CommandsTargetKind::None, false),
        };
        Some(Self {
            entry: WorldCommandsEntry {
                self_id,
                zone_generation: snapshot.zone_generation,
            },
            target: entity.map(|e| e.id),
            target_kind,
            in_range,
            engaged,
            can_fish,
            treasure: !snapshot.treasure_pool.is_empty(),
            mounted: snapshot.self_mount.is_some(),
            chocobo: snapshot.self_mount.is_some_and(|mount| mount.is_chocobo()),
            dig_refused: false,
            monipulator: snapshot.is_monipulator(),
            engaged_menu: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> kuluu_snapshot::SceneSnapshot {
        kuluu_snapshot::SceneSnapshot {
            stage: kuluu_snapshot::Stage::InZone,
            self_char_id: Some(3),
            zone_generation: 9,
            ..Default::default()
        }
    }

    fn entity(id: u32, kind: kuluu_snapshot::EntityKind, x: f32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind,
            name: None,
            pos: kuluu_snapshot::Vec3 { x, y: 0.0, z: 0.0 },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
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
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    #[test]
    fn no_context_before_the_player_is_in_a_zone() {
        let mut early = snapshot();
        early.stage = kuluu_snapshot::Stage::default();
        assert!(CommandsContext::observe(&early, None, false, false).is_none());
        let mut anonymous = snapshot();
        anonymous.self_char_id = Some(0);
        assert!(CommandsContext::observe(&anonymous, None, false, false).is_none());
    }

    #[test]
    fn the_target_kind_and_reach_come_from_the_scene() {
        use kuluu_snapshot::EntityKind;
        let mut scene = snapshot();
        scene.entities = vec![
            entity(3, EntityKind::Pc, 0.0),
            entity(4, EntityKind::Pc, 5.0),
            entity(5, EntityKind::Mob, 7.0),
            entity(6, EntityKind::Pet, 1.0),
        ];
        let kind = |id| {
            let context = CommandsContext::observe(&scene, Some(id), false, false).unwrap();
            (context.target, context.target_kind, context.in_range)
        };
        assert_eq!(kind(3), (Some(3), CommandsTargetKind::SelfPc, true));
        assert_eq!(kind(4), (Some(4), CommandsTargetKind::Pc, true));
        assert_eq!(kind(5), (Some(5), CommandsTargetKind::Mob, false));
        assert_eq!(kind(6), (Some(6), CommandsTargetKind::None, true));
        // A target that left the scene is no target.
        assert_eq!(kind(99), (None, CommandsTargetKind::None, false));
        let untargeted = CommandsContext::observe(&scene, None, false, true).unwrap();
        assert_eq!(untargeted.entry.self_id, 3);
        assert_eq!(untargeted.entry.zone_generation, 9);
        assert!(untargeted.can_fish && !untargeted.mounted);
    }

    #[test]
    fn the_mog_house_exit_door_is_in_reach_from_across_the_room() {
        use kuluu_snapshot::EntityKind;
        let mut scene = snapshot();
        let mut door = entity(kuluu_snapshot::MH_DOOR_NPC_ID, EntityKind::Npc, 8.0);
        door.look = Some(kuluu_snapshot::EntityLook::Door {
            size: 0,
            door_id: None,
        });
        let lever = kuluu_snapshot::Entity {
            id: 12,
            ..door.clone()
        };
        scene.entities = vec![entity(3, EntityKind::Pc, 0.0), door, lever];
        let reach = |id| {
            CommandsContext::observe(&scene, Some(id), false, false)
                .unwrap()
                .in_range
        };
        assert!(reach(kuluu_snapshot::MH_DOOR_NPC_ID));
        assert!(!reach(12), "another door keeps the 4 yalm reach");
    }
}
