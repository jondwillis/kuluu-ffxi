use std::collections::{BTreeMap, HashMap};

use ffxi_event::{cue::ActorRetention, vm::scene::EventPosition};

use crate::{
    event_bus::EventSender,
    session::event_transport::entity_coordinates,
    state::{AgentEvent, CutsceneActor, CutsceneCue, Vec3},
};

#[derive(Debug, Default)]
pub(crate) struct EventActors {
    flags: HashMap<u32, Retention>,
    poses: BTreeMap<u32, (Option<Vec3>, u8)>,
}

#[derive(Debug, Default)]
struct Retention {
    keep: bool,
    locked: bool,
}

impl EventActors {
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
        self.poses.remove(&id);
    }

    pub(crate) fn entity_update<'a>(
        &mut self,
        sub: &ffxi_proto::framing::SubPacket<'a>,
        slots: &HashMap<u16, u32>,
    ) -> Option<std::borrow::Cow<'a, [u8]>> {
        use ffxi_proto::{decode::PosHead, map::s2c};
        let mut body = std::borrow::Cow::Borrowed(sub.data);
        if self.flags.is_empty() && self.poses.is_empty() {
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
        if (self.flags.contains_key(&id) || self.poses.contains_key(&id))
            && slots.get(&index) != Some(&id)
        {
            self.forget(id);
        }
    }

    pub(super) fn observe(&mut self, cue: &CutsceneCue) {
        match *cue {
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
                let (pos, heading) = entity_coordinates(EventPosition { x, y, z, heading });
                self.poses.insert(server_id, (Some(pos), heading));
            }
            CutsceneCue::ActorFace {
                actor: CutsceneActor::Entity { server_id },
                heading,
            } => {
                let (_, heading) = entity_coordinates(EventPosition {
                    x: 0,
                    y: 0,
                    z: 0,
                    heading,
                });
                self.poses.entry(server_id).or_default().1 = heading;
            }
            _ => {}
        }
    }

    pub(super) fn finish(&mut self, events: &EventSender) {
        for (id, (position, heading)) in std::mem::take(&mut self.poses) {
            if self.keeps(id) {
                let _ = events.send(AgentEvent::EventActorPlaced {
                    id,
                    position,
                    heading,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
                position: Some(Vec3 {
                    x: 1.0,
                    y: 3.0,
                    z: 2.0
                }),
                heading: 64
            })
        ));
        assert!(rx.try_recv().is_err());
        assert!(actors.keeps(NPC));
        actors.finish(&events);
        assert!(rx.try_recv().is_err());
    }
}
