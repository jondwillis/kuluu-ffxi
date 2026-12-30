//! The actors that a pending command marks. The reference sets one mark, and its overhead names
//! and its model pulse both read it (docs/charts/nameplate-lettering-size.md, "Names that keep
//! full size").
//!
//! [`ActorMarksPlugin`] owns [`MarkedActors`] and changes no target. Without the plugin the readers
//! find nobody marked: names keep their distance size and models do not pulse.

use bevy::prelude::*;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::cutscene_mode::CutsceneMode;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::TargetMarksHidden;
use kuluu_render_ui::input_mode::{CommandReach, CommandSpan, InputMode, SubTargetState};

use crate::target_cursor::{placement_span, sub_target_reach};

/// The marked actors of this frame. It is rebuilt every frame, so a mark ends with its cause.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct MarkedActors {
    /// The actor under the command's cursor, in range of the command.
    pub cursor: Option<u32>,
    /// The world cursor's candidate beyond the range, under a red arrow. It is not marked: its name
    /// keeps the distance size. Its model pulses three times and goes flat, as each new target of
    /// the reference does (docs/charts/nameplate-lettering-size.md, "Model pulse").
    pub red_candidate: Option<u32>,
    /// The actors inside the command's area circle. The cursor's actor can be one of them.
    pub area: Vec<u32>,
}

impl MarkedActors {
    pub fn contains(&self, id: u32) -> bool {
        self.cursor == Some(id) || self.area.contains(&id)
    }

    /// The actor whose model pulses for the cursor. Only a marked one keeps on.
    pub fn cursor_pulse(&self) -> Option<u32> {
        self.cursor.or(self.red_candidate)
    }

    /// Whether a mark keeps the cursor's pulse going. A red candidate inside the circle is
    /// marked by the circle.
    pub fn cursor_pulse_marked(&self) -> bool {
        self.cursor_pulse().is_some_and(|id| self.contains(id))
    }

    /// The area members that the circle's pulse lifts. The reference keeps one pulse for each
    /// actor, so the cursor's actor takes the cursor's pulse only
    /// (docs/charts/nameplate-lettering-size.md, "Model pulse").
    pub fn area_pulse_actors(&self) -> impl Iterator<Item = u32> + '_ {
        let cursor = self.cursor_pulse();
        self.area
            .iter()
            .copied()
            .filter(move |id| Some(*id) != cursor)
    }
}

/// Publishes [`MarkedActors`]. A reader in `Update` runs after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActorMarksSet;

/// Publishes the marked actors once a frame, after entity sync and the area circle.
pub struct ActorMarksPlugin;

impl Plugin for ActorMarksPlugin {
    fn build(&self, app: &mut App) {
        let publish = publish_marked_actors
            .in_set(ActorMarksSet)
            .after(kuluu_render_actors::scene::sync_entities_system);
        #[cfg(not(target_arch = "wasm32"))]
        let publish = publish.after(crate::area_effect_indicator::AreaEffectPreviewSet);
        app.init_resource::<MarkedActors>()
            .add_systems(Update, publish);
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<crate::target_strobe::TargetExpressions>();
    }
}

/// The open sub-target cursor, also under a chat line.
pub(crate) fn open_cursor(mode: Option<&InputMode>) -> Option<&SubTargetState> {
    match mode {
        Some(InputMode::SubTarget(state)) => Some(state),
        Some(InputMode::Chat(buffer)) => buffer.under_sub_target.as_deref(),
        _ => None,
    }
}

/// The marks of a pending command's cursor: the world cursor's candidate, or the member on a party
/// cursor's row.
fn cursor_marks(
    cursor: &SubTargetState,
    span_to: impl Fn(u32) -> Option<CommandSpan>,
) -> MarkedActors {
    let (actor, reach) = match &cursor.party {
        Some(party) => {
            let member = party.member();
            let reach = member
                .and_then(&span_to)
                .zip(cursor.command_range())
                .map(|(span, range)| CommandReach::of(span, range));
            (member, reach)
        }
        None => {
            let reach = cursor
                .candidate
                .and_then(&span_to)
                .map(|span| sub_target_reach(span, cursor));
            (cursor.candidate, reach)
        }
    };
    let beyond = reach == Some(CommandReach::Beyond);
    MarkedActors {
        cursor: actor.filter(|_| !beyond),
        red_candidate: actor.filter(|_| beyond && cursor.party.is_none()),
        area: Vec::new(),
    }
}

/// The circle of an area spell and the switches the reference reads for the marks.
#[cfg(not(target_arch = "wasm32"))]
#[derive(bevy::ecs::system::SystemParam)]
struct AreaMarks<'w> {
    members: Option<Res<'w, crate::area_effect_indicator::AreaEffectMembers>>,
    display: Option<Res<'w, crate::area_effect_indicator::AreaEffectDisplay>>,
    expressions: Option<Res<'w, crate::target_strobe::TargetExpressions>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl AreaMarks<'_> {
    /// Target Expressions OFF marks nobody.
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

fn publish_marked_actors(
    mode: Option<Res<InputMode>>,
    hidden: Option<Res<TargetMarksHidden>>,
    cutscene: Option<Res<CutsceneMode>>,
    table: Option<Res<EntityTable>>,
    scene: Option<Res<SceneState>>,
    actors: Query<(&Transform, &WorldEntity)>,
    #[cfg(not(target_arch = "wasm32"))] area: AreaMarks,
    mut marks: ResMut<MarkedActors>,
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
    let next = if enabled {
        let cursor = open_cursor(mode.as_deref()).filter(|_| !cursor_hidden);
        MarkedActors {
            area: members.to_vec(),
            ..cursor
                .map(|cursor| cursor_marks(cursor, span_to))
                .unwrap_or_default()
        }
    } else {
        MarkedActors::default()
    };
    marks.set_if_neq(next);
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
        app.init_resource::<MarkedActors>()
            .init_resource::<EntityTable>()
            .init_resource::<InputMode>()
            .add_systems(Update, publish_marked_actors);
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

    fn marks(app: &mut App, mode: InputMode) -> MarkedActors {
        app.insert_resource(mode);
        app.update();
        app.world().resource::<MarkedActors>().clone()
    }

    fn cursor(app: &mut App, mode: InputMode) -> Option<u32> {
        marks(app, mode).cursor
    }

    #[test]
    fn a_candidate_is_marked_up_to_the_end_of_the_range_band() {
        for kind in [EntityKind::Pc, EntityKind::Npc, EntityKind::Mob] {
            for (distance, want) in [
                (CURE_YALMS - 1.0, Some(OTHER)),
                (CURE_YALMS + 0.2, Some(OTHER)),
                (CURE_YALMS + 1.0, None),
            ] {
                let mut app = world(distance, kind);
                assert_eq!(
                    cursor(&mut app, cure_on(OTHER)),
                    want,
                    "{kind:?} {distance}"
                );
            }
        }
    }

    #[test]
    fn a_red_candidate_pulses_without_a_mark() {
        let mut app = world(CURE_YALMS + 1.0, EntityKind::Pc);
        let red = marks(&mut app, cure_on(OTHER));
        assert!(!red.contains(OTHER), "the name keeps its distance size");
        assert_eq!(red.cursor_pulse(), Some(OTHER));
        app.insert_resource(TargetExpressions(false));
        assert_eq!(marks(&mut app, cure_on(OTHER)), MarkedActors::default());
    }

    #[test]
    fn the_mark_follows_the_cursor_and_ends_with_it() {
        let mut app = world(10.0, EntityKind::Pc);
        app.insert_resource(Target { id: Some(OTHER) });
        assert_eq!(
            cursor(&mut app, InputMode::World),
            None,
            "a main target has no mark"
        );
        assert_eq!(cursor(&mut app, cure_on(OTHER)), Some(OTHER));
        assert_eq!(cursor(&mut app, cure_on(OWN)), Some(OWN));
        assert_eq!(cursor(&mut app, InputMode::World), None);
        assert_eq!(cursor(&mut app, InputMode::SubTarget(cure_cursor())), None);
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
        assert_eq!(cursor(&mut near, mode.clone()), Some(OTHER));
        assert_eq!(marks(&mut near, mode.clone()).cursor_pulse(), Some(OTHER));
        let mut far = world(CURE_YALMS + 1.0, EntityKind::Pc);
        assert_eq!(
            marks(&mut far, mode),
            MarkedActors::default(),
            "a member beyond the range neither pulses nor keeps the name size"
        );
    }

    #[test]
    fn a_hidden_cursor_and_target_expressions_off_mark_nobody() {
        let mut app = world(10.0, EntityKind::Pc);
        app.insert_resource(TargetMarksHidden(true));
        assert_eq!(cursor(&mut app, cure_on(OTHER)), None);
        app.insert_resource(TargetMarksHidden(false));
        app.insert_resource(AreaEffectMembers(vec![OWN]));
        let on = marks(&mut app, cure_on(OTHER));
        assert!(on.contains(OTHER) && on.contains(OWN));
        app.insert_resource(TargetExpressions(false));
        assert_eq!(marks(&mut app, cure_on(OTHER)), MarkedActors::default());
    }

    #[test]
    fn the_cursors_actor_inside_the_circle_takes_one_pulse() {
        for (distance, kind) in [
            (CURE_YALMS - 1.0, EntityKind::Mob),
            (CURE_YALMS + 1.0, EntityKind::Mob),
        ] {
            let mut app = world(distance, kind);
            app.insert_resource(AreaEffectMembers(vec![OWN, OTHER]));
            let got = marks(&mut app, cure_on(OTHER));
            assert_eq!(got.cursor_pulse(), Some(OTHER), "{distance}");
            assert!(got.cursor_pulse_marked(), "the circle marks it {distance}");
            assert_eq!(got.area_pulse_actors().collect::<Vec<_>>(), [OWN]);
        }
    }

    #[test]
    fn an_area_marks_its_members_only_while_area_display_is_on() {
        let mut app = world(CURE_YALMS + 1.0, EntityKind::Pc);
        app.insert_resource(AreaEffectMembers(vec![OWN, OTHER]));
        let on = marks(&mut app, cure_on(OTHER));
        assert_eq!(on.cursor, None);
        assert_eq!(on.area, [OWN, OTHER], "the circle does not read the range");
        app.insert_resource(AreaEffectDisplay(false));
        assert!(marks(&mut app, cure_on(OTHER)).area.is_empty());
        assert_eq!(
            cursor(&mut app, cure_on(OWN)),
            Some(OWN),
            "Area Display does not change the cursor's mark"
        );
    }
}
