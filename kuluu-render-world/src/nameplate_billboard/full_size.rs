//! Which overhead names keep the near size at any distance
//! (docs/charts/nameplate-lettering-size.md, "Names that keep full size").

use bevy::prelude::*;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::cutscene_mode::CutsceneMode;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::TargetMarksHidden;
use kuluu_render_ui::input_mode::{CommandReach, CommandSpan, InputMode, SubTargetState};

use super::pulse::open_cursor;
use crate::target_cursor::{placement_span, sub_target_reach};

/// The actors whose names are drawn at full size. It is rebuilt every frame, so a mark that ends
/// gives the name its distance size back at once.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct FullSizeNames(pub Vec<u32>);

impl FullSizeNames {
    pub fn contains(&self, id: u32) -> bool {
        self.0.contains(&id)
    }
}

/// The actor the cursor of a pending command marks, unless it stands beyond the command's range.
/// The mark is the world cursor's candidate, or the member on a party cursor's row.
fn cursor_name(
    cursor: &SubTargetState,
    span_to: impl Fn(u32) -> Option<CommandSpan>,
) -> Option<u32> {
    let (id, reach) = match &cursor.party {
        Some(party) => {
            let id = party.member()?;
            let range = cursor.command_range();
            let reach = range
                .zip(span_to(id))
                .map(|(r, span)| CommandReach::of(span, r));
            (id, reach)
        }
        None => {
            let id = cursor.candidate?;
            (id, span_to(id).map(|span| sub_target_reach(span, cursor)))
        }
    };
    (reach != Some(CommandReach::Beyond)).then_some(id)
}

/// The circle of an area spell and the switches the reference reads for these names.
#[cfg(not(target_arch = "wasm32"))]
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct AreaMarks<'w> {
    members: Option<Res<'w, crate::area_effect_indicator::AreaEffectMembers>>,
    display: Option<Res<'w, crate::area_effect_indicator::AreaEffectDisplay>>,
    expressions: Option<Res<'w, crate::target_strobe::TargetExpressions>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl AreaMarks<'_> {
    /// Target Expressions OFF leaves every name at its distance size.
    fn enabled(&self) -> bool {
        self.expressions.as_deref().is_none_or(|on| on.0)
    }

    /// The actors inside the circle, none of them with Area Display OFF.
    fn members(&self) -> &[u32] {
        self.members
            .as_deref()
            .filter(|_| self.display.as_deref().is_none_or(|on| on.0))
            .map_or(&[], |members| members.0.as_slice())
    }
}

pub(super) fn publish_full_size_names(
    mode: Option<Res<InputMode>>,
    hidden: Option<Res<TargetMarksHidden>>,
    cutscene: Option<Res<CutsceneMode>>,
    table: Option<Res<EntityTable>>,
    scene: Option<Res<SceneState>>,
    actors: Query<(&Transform, &WorldEntity)>,
    #[cfg(not(target_arch = "wasm32"))] area: AreaMarks,
    mut names: ResMut<FullSizeNames>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let (enabled, members) = (area.enabled(), area.members());
    #[cfg(target_arch = "wasm32")]
    let (enabled, members): (bool, &[u32]) = (true, &[]);

    // The reference marks the actor while it draws the cursor, so a hidden cursor marks none.
    let cursor_hidden =
        hidden.is_some_and(|hidden| hidden.0) || cutscene.is_some_and(|cutscene| cutscene.active);
    let position = |id: u32| {
        actors
            .iter()
            .find(|(_, actor)| actor.id == id)
            .map(|(placement, _)| placement.translation)
    };
    let span_to = |id: u32| {
        let own = table.as_deref()?.self_id()?;
        let radii = scene
            .as_deref()
            .map_or(0.0, |scene| CommandSpan::radii_of(&scene.snapshot, own, id));
        Some(placement_span(position(own)?, position(id)?, radii))
    };
    let mut next = Vec::new();
    if enabled {
        next.extend(
            open_cursor(mode.as_deref())
                .filter(|_| !cursor_hidden)
                .and_then(|cursor| cursor_name(cursor, span_to)),
        );
        for id in members {
            if !next.contains(id) {
                next.push(*id);
            }
        }
    }
    names.set_if_neq(FullSizeNames(next));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area_effect_indicator::{AreaEffectDisplay, AreaEffectMembers};
    use crate::target_strobe::TargetExpressions;
    use kuluu_render_actors::scene::Target;
    use kuluu_render_ui::input_mode::{
        CommandRange, PartyRowCursor, SubTargetAction, ALLIANCE_ROWS, PARTY_ROWS,
    };
    use kuluu_snapshot::EntityKind;

    const OWN: u32 = 1;
    const OTHER: u32 = 9;
    const CURE_YALMS: f32 = 20.0;

    /// The player at the origin and another actor `distance` yalms away.
    fn world(distance: f32, kind: EntityKind) -> App {
        let mut app = App::new();
        app.init_resource::<FullSizeNames>()
            .init_resource::<EntityTable>()
            .init_resource::<InputMode>()
            .add_systems(Update, publish_full_size_names);
        app.world_mut()
            .resource_mut::<EntityTable>()
            .set_self_id(Some(OWN));
        for (id, x, kind) in [(OWN, 0.0, EntityKind::Pc), (OTHER, distance, kind)] {
            app.world_mut().spawn((
                Transform::from_xyz(x, 0.0, 0.0),
                WorldEntity {
                    id,
                    act_index: id as u16,
                    kind,
                },
            ));
        }
        app
    }

    fn cure_cursor() -> SubTargetState {
        let mut cursor = SubTargetState::open(SubTargetAction::Spell(1), 0, InputMode::World);
        cursor.pick_range = Some(CommandRange {
            yalms: CURE_YALMS,
            uses_height: false,
        });
        cursor
    }

    fn cure_on(candidate: u32) -> InputMode {
        InputMode::SubTarget(SubTargetState {
            candidate: Some(candidate),
            ..cure_cursor()
        })
    }

    fn names(app: &mut App, mode: InputMode) -> Vec<u32> {
        app.insert_resource(mode);
        app.update();
        app.world().resource::<FullSizeNames>().0.clone()
    }

    #[test]
    fn a_candidate_keeps_full_size_up_to_the_end_of_the_range_band() {
        for kind in [EntityKind::Pc, EntityKind::Npc, EntityKind::Mob] {
            for (distance, want) in [
                (CURE_YALMS - 1.0, vec![OTHER]),
                (CURE_YALMS + 0.2, vec![OTHER]),
                (CURE_YALMS + 1.0, vec![]),
            ] {
                let mut app = world(distance, kind);
                assert_eq!(names(&mut app, cure_on(OTHER)), want, "{kind:?} {distance}");
            }
        }
    }

    #[test]
    fn the_mark_follows_the_cursor_and_ends_with_it() {
        let mut app = world(10.0, EntityKind::Pc);
        app.insert_resource(Target { id: Some(OTHER) });
        assert!(
            names(&mut app, InputMode::World).is_empty(),
            "a main target keeps its distance size"
        );
        assert_eq!(names(&mut app, cure_on(OTHER)), [OTHER]);
        assert_eq!(names(&mut app, cure_on(OWN)), [OWN]);
        assert!(names(&mut app, InputMode::World).is_empty());
        assert!(names(&mut app, InputMode::SubTarget(cure_cursor())).is_empty());
    }

    #[test]
    fn a_party_row_cursor_marks_the_member_in_range() {
        let mut rows = [None; ALLIANCE_ROWS];
        rows[0] = Some(OWN);
        rows[1] = Some(OTHER);
        let mut party = PartyRowCursor::new(PARTY_ROWS, Some(OTHER));
        party.publish(rows);
        let mode = InputMode::SubTarget(SubTargetState {
            party: Some(party),
            ..cure_cursor()
        });
        let mut near = world(CURE_YALMS + 0.2, EntityKind::Pc);
        assert_eq!(names(&mut near, mode.clone()), [OTHER]);
        let mut far = world(CURE_YALMS + 1.0, EntityKind::Pc);
        assert!(names(&mut far, mode).is_empty());
    }

    #[test]
    fn a_hidden_cursor_and_target_expressions_off_mark_nobody() {
        let mut app = world(10.0, EntityKind::Pc);
        app.insert_resource(TargetMarksHidden(true));
        assert!(names(&mut app, cure_on(OTHER)).is_empty());
        app.insert_resource(TargetMarksHidden(false));
        assert_eq!(names(&mut app, cure_on(OTHER)), [OTHER]);
        app.insert_resource(AreaEffectMembers(vec![OWN]));
        app.insert_resource(TargetExpressions(false));
        assert!(names(&mut app, cure_on(OTHER)).is_empty());
    }

    #[test]
    fn an_area_marks_its_members_beside_the_candidate() {
        let mut app = world(CURE_YALMS + 1.0, EntityKind::Pc);
        app.insert_resource(AreaEffectMembers(vec![OWN, OTHER]));
        assert_eq!(
            names(&mut app, cure_on(OTHER)),
            [OWN, OTHER],
            "the circle does not read the range"
        );
        app.insert_resource(AreaEffectDisplay(false));
        assert!(names(&mut app, cure_on(OTHER)).is_empty());
    }
}
