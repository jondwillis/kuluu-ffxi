use std::collections::{BTreeMap, HashMap};

use ffxi_event::{cue::ActorRetention, vm::scene::EventPosition};
use ffxi_proto::decode::animation::EVENT_DOOR_STATUSES;

use crate::{
    event_bus::EventSender,
    session::event_transport::entity_coordinates,
    state::{AgentEvent, CutsceneActor, CutsceneCue},
};

#[derive(Debug, Default)]
pub(crate) struct EventActors {
    running: bool,
    server_restore: bool,
    local_restore: bool,
    server: HashMap<u32, EventPosition>,
    committed: BTreeMap<u32, EventPosition>,
    flags: HashMap<u32, Retention>,
    poses: BTreeMap<u32, EventPosition>,
    /// The last door status that the running event wrote for each actor.
    door_statuses: BTreeMap<u32, u8>,
}

#[derive(Debug, Default)]
struct Retention {
    keep: bool,
    locked: bool,
}

impl EventActors {
    pub(crate) fn server_position(&mut self, id: u32, pos: EventPosition) {
        self.server.insert(id, pos);
        self.committed.remove(&id);
    }

    pub(super) fn begin(&mut self, mode: u16, working: &mut HashMap<u32, EventPosition>) {
        self.running = true;
        self.server_restore = mode & 0x8000 != 0;
        self.local_restore = false;
        working.extend(self.server.iter().map(|(&id, &pos)| (id, pos)));
        working.extend(self.committed.iter().map(|(&id, &pos)| (id, pos)));
    }

    pub(super) fn has_event(&self) -> bool {
        self.running
    }

    pub(super) fn change(&mut self, id: u32, change: ActorRetention) {
        let flags = self.flags.entry(id).or_default();
        match change {
            ActorRetention::Keep => flags.keep = true,
            ActorRetention::Release => flags.keep = false,
            ActorRetention::LockPosition => flags.locked = true,
        }
        if !flags.keep && !flags.locked {
            self.flags.remove(&id);
        }
    }

    pub(crate) fn keeps(&self, id: u32) -> bool {
        self.flags.get(&id).is_some_and(|flags| flags.keep)
    }

    pub(crate) fn locks_position(&self, id: u32) -> bool {
        self.flags
            .get(&id)
            .is_some_and(|flags| flags.keep && flags.locked)
    }

    pub(crate) fn forget(&mut self, id: u32) {
        self.flags.remove(&id);
        self.server.remove(&id);
        self.committed.remove(&id);
        self.poses.remove(&id);
        self.door_statuses.remove(&id);
    }

    pub(crate) fn entity_update<'a>(
        &mut self,
        sub: &ffxi_proto::framing::SubPacket<'a>,
        slots: &HashMap<u16, u32>,
    ) -> Option<std::borrow::Cow<'a, [u8]>> {
        use ffxi_proto::{decode::PosHead, map::s2c};
        let mut body = std::borrow::Cow::Borrowed(sub.data);
        if self.server.is_empty() && self.flags.is_empty() && self.poses.is_empty() {
            return Some(body);
        }
        if matches!(sub.opcode, s2c::CHAR_PC | s2c::CHAR_NPC) && sub.data.len() >= 7 {
            let id = u32::from_le_bytes(sub.data[..4].try_into().unwrap());
            let index = u16::from_le_bytes(sub.data[4..6].try_into().unwrap());
            self.observe_slot(index, id, slots);
            if PosHead::is_entity_despawn(sub.opcode, sub.data) {
                if sub.opcode == s2c::CHAR_NPC && self.keeps(id) {
                    return None;
                }
                self.forget(id);
            } else if sub.opcode == s2c::CHAR_NPC && sub.data[6] & 1 != 0 && self.locks_position(id)
            {
                body.to_mut()[6] &= !1;
            }
        }
        Some(body)
    }

    fn observe_slot(&mut self, index: u16, id: u32, slots: &HashMap<u16, u32>) {
        if let Some(&previous) = slots.get(&index).filter(|&&previous| previous != id) {
            self.forget(previous);
        }
        if (self.server.contains_key(&id)
            || self.flags.contains_key(&id)
            || self.poses.contains_key(&id)
            || self.door_statuses.contains_key(&id))
            && slots.get(&index) != Some(&id)
        {
            self.forget(id);
        }
    }

    pub(super) fn observe(&mut self, cue: &CutsceneCue) {
        match *cue {
            CutsceneCue::LocalMode { mode } => self.local_restore = mode & 0x8000 != 0,
            // A mount id names a mount, not a door state.
            CutsceneCue::Mount {
                target: CutsceneActor::Entity { server_id },
                status_event,
                mount_id: None,
            } if EVENT_DOOR_STATUSES.contains(&status_event) => {
                self.door_statuses.insert(server_id, status_event);
            }
            CutsceneCue::ActorPlace {
                actor: CutsceneActor::Entity { server_id },
                x,
                y,
                z,
                heading,
            }
            | CutsceneCue::ActorTransform {
                actor: CutsceneActor::Entity { server_id },
                x,
                y,
                z,
                heading,
            } => {
                self.poses
                    .insert(server_id, EventPosition { x, y, z, heading });
            }
            CutsceneCue::ActorFace {
                actor: CutsceneActor::Entity { server_id },
                heading,
            }
            | CutsceneCue::ActorTurn {
                actor: CutsceneActor::Entity { server_id },
                heading,
            }
            | CutsceneCue::ActorLookAt {
                actor: CutsceneActor::Entity { server_id },
                heading: Some(heading),
                ..
            } => {
                if let Some(pose) = self.poses.get_mut(&server_id) {
                    pose.heading = heading;
                } else if let Some(mut pose) = self.entity_pose(server_id) {
                    pose.heading = heading;
                    self.poses.insert(server_id, pose);
                }
            }
            _ => {}
        }
    }

    fn entity_pose(&self, id: u32) -> Option<EventPosition> {
        self.committed
            .get(&id)
            .or_else(|| self.server.get(&id))
            .copied()
    }

    pub(super) fn finish(&mut self, events: &EventSender) {
        let mut changed = BTreeMap::new();
        let flags = &self.flags;
        self.committed.retain(|id, _| {
            let keep = flags.get(id).is_some_and(|f| f.keep);
            let locked = flags.get(id).is_some_and(|f| f.locked);
            if ((self.server_restore || self.local_restore) && !keep) || (keep && locked) {
                if let Some(&raw) = self.server.get(id) {
                    changed.insert(*id, raw);
                    return false;
                }
            }
            true
        });
        for (id, pose) in std::mem::take(&mut self.poses) {
            if self.keeps(id) {
                self.committed.insert(id, pose);
                changed.insert(id, pose);
            }
        }
        // The reference stores a kept entity's event status as its own status
        // (docs/mog-garden-event-end-actor-budget-implement-084c-w370-20261225.json,
        // `rule_b_door_status`).
        for (id, status) in std::mem::take(&mut self.door_statuses) {
            if self.keeps(id) {
                let _ = events.send(AgentEvent::CutsceneCue {
                    cue: CutsceneCue::DoorStatusKept {
                        actor: CutsceneActor::Entity { server_id: id },
                        status,
                    },
                });
            }
        }
        self.running = false;
        self.server_restore = false;
        self.local_restore = false;
        for (id, pose) in changed {
            let (position, heading) = entity_coordinates(pose);
            let _ = events.send(AgentEvent::EventActorPlaced {
                id,
                position,
                heading,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Vec3;
    use ffxi_proto::{framing::SubPacket, map::s2c};
    const NPC: u32 = 0x0100_0123;
    const INDEX: u16 = 0x123;

    #[test]
    fn retention_gates_npc_updates_and_resets_on_replacement() {
        let mut actors = EventActors::default();
        let slots = HashMap::from([(INDEX, NPC)]);
        let packet = |opcode, id: u32, mask, actors: &mut EventActors| {
            let mut body = [0; 8];
            body[..4].copy_from_slice(&id.to_le_bytes());
            body[4..6].copy_from_slice(&INDEX.to_le_bytes());
            body[6] = mask;
            actors
                .entity_update(
                    &SubPacket {
                        opcode,
                        sequence: 0,
                        data: &body,
                    },
                    &slots,
                )
                .map(|b| b[6])
        };
        actors.change(NPC, ActorRetention::Keep);
        assert_eq!(packet(s2c::CHAR_NPC, NPC, 0x20, &mut actors), None);
        assert_eq!(packet(s2c::CHAR_NPC, NPC, 0x05, &mut actors), Some(0x05));
        actors.change(NPC, ActorRetention::LockPosition);
        assert_eq!(packet(s2c::CHAR_NPC, NPC, 0x05, &mut actors), Some(0x04));
        assert_eq!(packet(s2c::CHAR_PC, NPC, 0x05, &mut actors), Some(0x05));
        actors.change(NPC, ActorRetention::Release);
        assert_eq!(packet(s2c::CHAR_NPC, NPC, 0x05, &mut actors), Some(0x05));
        actors.change(NPC, ActorRetention::Keep);
        assert!(actors.locks_position(NPC));
        assert_eq!(
            packet(s2c::CHAR_NPC, NPC + 1, 0x05, &mut actors),
            Some(0x05)
        );
        assert!(!actors.keeps(NPC));
    }

    #[test]
    fn restore_modes_and_position_updates_replace_a_committed_event_pose() {
        let (events, _rx) = EventSender::channel(16);
        let mut actors = EventActors::default();
        let mut working = HashMap::new();
        let server = EventPosition {
            x: 1000,
            ..Default::default()
        };
        let walked = EventPosition {
            x: 4000,
            ..Default::default()
        };
        actors.server_position(NPC, server);
        for (server_mode, local_mode) in [(0x8000, 0x2013), (0, 0xa013)] {
            actors.change(NPC, ActorRetention::Keep);
            actors.poses.insert(NPC, walked);
            actors.finish(&events);
            actors.begin(server_mode, &mut working);
            assert_eq!(working[&NPC], walked);
            actors.change(NPC, ActorRetention::Release);
            actors.observe(&CutsceneCue::LocalMode { mode: local_mode });
            actors.finish(&events);
            actors.begin(0, &mut working);
            assert_eq!(working[&NPC], server);
        }
        actors.change(NPC, ActorRetention::Keep);
        actors.change(NPC, ActorRetention::LockPosition);
        actors.poses.insert(NPC, walked);
        actors.finish(&events);
        assert_eq!(actors.entity_pose(NPC), Some(walked));
        actors.finish(&events);
        assert_eq!(actors.entity_pose(NPC), Some(server));
        actors.server_position(NPC, walked);
        actors.begin(0, &mut working);
        assert_eq!(working[&NPC], walked);
    }

    #[test]
    fn retention_commits_only_the_kept_actor_and_persists_across_events() {
        let mut actors = EventActors::default();
        let (events, mut rx) = EventSender::channel(8);
        for id in [NPC, NPC + 1] {
            actors.observe(&CutsceneCue::ActorTransform {
                actor: CutsceneActor::Entity { server_id: id },
                x: 1000,
                y: 2000,
                z: 3000,
                heading: 1024,
            });
        }
        actors.change(NPC, ActorRetention::Keep);
        actors.finish(&events);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentEvent::EventActorPlaced {
                id: NPC,
                position: Vec3 {
                    x: 1.0,
                    y: 3.0,
                    z: 2.0
                },
                heading: 64
            })
        ));
        assert!(rx.try_recv().is_err());
        assert!(actors.keeps(NPC));
        actors.finish(&events);
        assert!(rx.try_recv().is_err());
    }
}
