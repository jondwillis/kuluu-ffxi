//! The area of a spell while its target is chosen: the reference draws the effect of
//! [`cursor_effect`] around the sub-target when Area Display is on, and with
//! Target Expressions also on it pulses the party or monsters inside
//! (docs/november-field-survey-20261120.json trial "Army's Paeon";
//! docs/area-cursor-monster-pulse-paired-observations-20261208.json and the other
//! docs/area-cursor-*.json records).
//!
//! [`AreaEffectIndicatorPlugin`] owns [`AreaEffectPreview`], [`AreaEffectMembers`], the
//! geometry and the pulse.
//! The pick, the spell catalogue, the Target Expressions switch and the marks of
//! [`crate::actor_marks`] stay with their owners; the plugin only reads them. Omitting the
//! plugin leaves target selection and the cast unchanged.

mod cursor_effect;

use bevy::prelude::*;
use std::f32::consts::TAU;

use ffxi_dat::spell_catalog::SpellId;
use ffxi_vocab::valid_target::TargetFlags;
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::spell_catalog::OriginalSpellCatalog;
use kuluu_render_gfx::skinned_ffxi_material::FfxiSkinRegistry;
use kuluu_render_ui::input_mode::{GroundPoint, InputMode, SubTargetAction};
use kuluu_snapshot::EntityKind;

use crate::actor_marks::{ActorMarksSet, MarkedActors};
use cursor_effect::{draw_indicator_system, CursorEffect};

/// Seconds of one reference pulse of an actor inside the area.
const PULSE_PERIOD_SECONDS: f32 = 0.72;
/// The spell record bit of a spell placed on the ground.
pub const GROUND_SPELL_FLAG: u8 = 0x20;
/// Yalms of the ring around a ground-target point.
const GROUND_RING_RADIUS: f32 = 6.0;

const MAX_PULSED_ACTORS: usize = 40;
const MAX_PULSE_HEIGHT_GAP: f32 = 8.0;

/// Applied Area Display switch. `ClientOptions` reads and writes it through its consumer slot.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaEffectDisplay(pub bool);

impl Default for AreaEffectDisplay {
    fn default() -> Self {
        Self(true)
    }
}

/// Which actors an area cursor picks out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AreaSide {
    #[default]
    Players,
    Monsters,
}

impl AreaSide {
    /// The side of a spell, from the actors it may target.
    pub fn of(flags: TargetFlags) -> Self {
        const FRIENDLY: u16 = TargetFlags::SELF | TargetFlags::PLAYER | TargetFlags::PLAYER_PARTY;
        if flags.0 & TargetFlags::ENEMY != 0 && flags.0 & FRIENDLY == 0 {
            Self::Monsters
        } else {
            Self::Players
        }
    }

    /// `allies` is the caster and its party: the reference pulses no other player
    /// (docs/area-cursor-paired-observations-20261222.json).
    fn picks(self, id: u32, kind: EntityKind, allies: &[u32]) -> bool {
        match self {
            Self::Players => allies.contains(&id),
            Self::Monsters => kind == EntityKind::Mob,
        }
    }
}

/// The actors inside the circle that the pulse picks out. `center` and the actor
/// positions are render-space: y is up.
pub fn area_members(
    center: Vec3,
    radius: f32,
    side: AreaSide,
    allies: &[u32],
    actors: impl IntoIterator<Item = (u32, EntityKind, Vec3)>,
) -> Vec<u32> {
    actors
        .into_iter()
        .filter(|(id, kind, at)| {
            side.picks(*id, *kind, allies)
                && Vec2::new(at.x - center.x, at.z - center.z).length() <= radius
                && (at.y - center.y).abs() <= MAX_PULSE_HEIGHT_GAP
        })
        .map(|(id, _, _)| id)
        .take(MAX_PULSED_ACTORS)
        .collect()
}

/// The phase of the pulse `seconds` in, from 0 (dark) to 1 (brightest).
pub fn pulse_phase(seconds: f32) -> f32 {
    0.5 * (1.0 - (seconds / PULSE_PERIOD_SECONDS * TAU).cos())
}

/// The circle the current pick would affect.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct AreaEffectPreview {
    pub spell: Option<u16>,
    pub target: Option<u32>,
    pub center: Vec2,
    pub ground_y: f32,
    pub radius: f32,
    pub side: AreaSide,
    /// The circle follows a ground-target point and pulses nobody.
    pub ground: bool,
    /// Seconds since this spell and target opened the circle.
    pub age: f32,
}

/// The actors the current pick's circle would affect, whatever the applied switches say.
/// [`crate::actor_marks`] marks them.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct AreaEffectMembers(pub Vec<u32>);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AreaEffectPreviewSet;

pub struct AreaEffectIndicatorPlugin;

impl Plugin for AreaEffectIndicatorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AreaEffectDisplay>()
            .init_resource::<MarkedActors>()
            .init_resource::<AreaEffectPreview>()
            .init_resource::<AreaEffectMembers>()
            .init_resource::<CursorEffect>()
            .add_systems(
                Update,
                (
                    publish_preview_system,
                    draw_indicator_system,
                    pick_area_members_system,
                )
                    .chain()
                    .in_set(AreaEffectPreviewSet)
                    .in_set(kuluu_render_core::schedule_sets::ActorPresentationSet::Attachments)
                    .after(kuluu_render_actors::scene::sync_entities_system),
            )
            .add_systems(
                Update,
                pulse_area_actors_system
                    .in_set(kuluu_render_core::schedule_sets::ActorPresentationSet::Attachments)
                    .after(ActorMarksSet),
            );
    }
}

fn publish_preview_system(
    time: Res<Time>,
    mode: Res<InputMode>,
    catalog: Option<Res<OriginalSpellCatalog>>,
    table: Res<EntityTable>,
    state: Res<SceneState>,
    world_q: Query<(
        &Transform,
        &WorldEntity,
        Option<&kuluu_render_core::components::ActorVisualPosition>,
    )>,
    mut preview: ResMut<AreaEffectPreview>,
) {
    let mut next = (|| {
        // A chat line over the cursor keeps the circle up.
        let cursor = match &*mode {
            InputMode::SubTarget(state) => state,
            InputMode::Chat(buffer) => buffer.under_sub_target.as_deref()?,
            _ => return None,
        };
        let SubTargetAction::Spell(spell) = cursor.action else {
            return None;
        };
        if kuluu_render_core::snapshot::is_dead(&state) {
            return None;
        }
        let entry = catalog.as_deref()?.entry(SpellId(spell)).ok()?;
        let ground = entry.cost_restriction_flags & GROUND_SPELL_FLAG != 0;
        let radius = if ground {
            GROUND_RING_RADIUS
        } else {
            f32::from(entry.area_circle_yalms?)
        };
        let center_id = cursor.candidate.or(table.self_id())?;
        let (tr, _, visual) = world_q.iter().find(|(_, w, _)| w.id == center_id)?;
        let mut placement = visual.map_or(*tr, |p| p.transform(tr));
        if let Some(point) = GroundPoint::of(cursor).filter(|_| ground) {
            placement.translation = kuluu_render_core::coords::ffxi_to_bevy(point.at);
        }
        Some(AreaEffectPreview {
            spell: Some(spell),
            target: cursor.candidate,
            center: Vec2::new(placement.translation.x, placement.translation.z),
            ground_y: placement.translation.y,
            radius,
            side: AreaSide::of(crate::sub_target::action_flags(cursor.action)),
            ground,
            age: 0.0,
        })
    })()
    .unwrap_or_default();
    if next.spell.is_some() && next.spell == preview.spell && next.target == preview.target {
        next.age = preview.age + time.delta_secs();
    }
    if *preview != next {
        *preview = next;
    }
}

fn pick_area_members_system(
    preview: Res<AreaEffectPreview>,
    state: Res<SceneState>,
    world_q: Query<(
        &Transform,
        &WorldEntity,
        Option<&kuluu_render_core::components::ActorVisualPosition>,
    )>,
    mut members: ResMut<AreaEffectMembers>,
) {
    let next = if preview.spell.is_some() && !preview.ground {
        let kinds = &state.snapshot.entities;
        let allies: Vec<u32> = state
            .snapshot
            .self_char_id
            .into_iter()
            .chain(state.snapshot.party.iter().map(|member| member.id))
            .collect();
        area_members(
            Vec3::new(preview.center.x, preview.ground_y, preview.center.y),
            preview.radius,
            preview.side,
            &allies,
            world_q.iter().filter_map(|(tr, w, visual)| {
                let kind = kinds.iter().find(|e| e.id == w.id)?.kind;
                let at = visual.map_or(*tr, |p| p.transform(tr)).translation;
                Some((w.id, kind, at))
            }),
        )
    } else {
        Vec::new()
    };
    members.set_if_neq(AreaEffectMembers(next));
}

fn pulse_area_actors_system(
    time: Res<Time>,
    marks: Res<MarkedActors>,
    actors: Query<&FfxiRenderActor>,
    registry: Option<ResMut<FfxiSkinRegistry>>,
    mut lit: Local<Vec<u32>>,
) {
    let Some(mut registry) = registry else {
        return;
    };
    let members: Vec<u32> = marks.area_pulse_actors().collect();
    let phase = pulse_phase(time.elapsed_secs());
    for actor in &actors {
        let id = actor.world_id;
        let value = if members.contains(&id) {
            phase
        } else if lit.contains(&id) {
            0.0
        } else {
            continue;
        };
        for &slot in actor.instance_slots() {
            registry.instance_mut(slot).area_pulse = value;
        }
    }
    *lit = members;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_is_empty_by_default() {
        assert!(AreaEffectPreview::default().spell.is_none());
        assert!(AreaEffectDisplay::default().0);
    }

    fn roster() -> Vec<(u32, EntityKind, Vec3)> {
        vec![
            (1, EntityKind::Pc, Vec3::new(0.0, 0.0, 0.0)),
            (2, EntityKind::Pc, Vec3::new(9.9, 0.0, 0.0)),
            (3, EntityKind::Pc, Vec3::new(10.1, 0.0, 0.0)),
            (4, EntityKind::Mob, Vec3::new(0.0, 0.0, 6.0)),
            (5, EntityKind::Mob, Vec3::new(0.0, 0.0, 19.0)),
            (6, EntityKind::Mob, Vec3::new(0.0, 9.0, 1.0)),
            (7, EntityKind::Npc, Vec3::new(1.0, 0.0, 1.0)),
        ]
    }

    #[test]
    fn a_friendly_area_picks_only_the_party_inside_the_radius() {
        let got = area_members(Vec3::ZERO, 10.0, AreaSide::Players, &[1, 2, 3], roster());
        assert_eq!(got, [1, 2], "a party member beyond the radius stays flat");
        let got = area_members(Vec3::ZERO, 10.0, AreaSide::Players, &[1], roster());
        assert_eq!(got, [1], "a player outside the party stays flat");
    }

    #[test]
    fn a_hostile_area_picks_only_monsters_inside_the_radius_and_height() {
        let got = area_members(Vec3::ZERO, 10.0, AreaSide::Monsters, &[], roster());
        assert_eq!(got, [4]);
    }

    #[test]
    fn a_spell_that_takes_only_enemies_is_hostile() {
        assert_eq!(
            AreaSide::of(TargetFlags(TargetFlags::ENEMY)),
            AreaSide::Monsters
        );
        assert_eq!(
            AreaSide::of(TargetFlags(TargetFlags::SELF | TargetFlags::PLAYER_PARTY)),
            AreaSide::Players
        );
    }

    #[test]
    fn the_pulse_repeats_each_period_from_dark() {
        assert!(pulse_phase(0.0).abs() < 1e-6);
        assert!((pulse_phase(PULSE_PERIOD_SECONDS * 0.5) - 1.0).abs() < 1e-6);
        assert!(pulse_phase(PULSE_PERIOD_SECONDS * 3.0).abs() < 1e-4);
    }
}
