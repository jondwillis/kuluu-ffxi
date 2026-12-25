//! What Rearrange adds to the own party's rows while it picks: each member's
//! jobs left of the list, and the mark of its first pick. Focus adds neither.

use bevy::prelude::*;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::menu_nav::PartyPickAction;
use kuluu_snapshot::PartyMember;

use super::{owned_art, ROW_POINTER_AT, ROW_POINTER_SIZE};
use crate::hud::status_panel::{job_abbrev, job_slot_blank};
use crate::hud::style::{self, pt, theme};

/// The jobs left of a member's row. Its text is spawned on the first pick.
#[derive(Component)]
pub(super) struct PartyJobColumn {
    id: u32,
    text: String,
}

/// The mark on the row of Rearrange's first pick.
#[derive(Component)]
pub(super) struct PartyRowMark(u32);

pub(super) fn spawn_pick_columns(line: &mut ChildSpawnerCommands, m: &PartyMember) {
    line.spawn((
        PartyRowMark(m.id),
        Node {
            position_type: PositionType::Absolute,
            left: pt(ROW_POINTER_AT.x),
            top: pt(ROW_POINTER_AT.y),
            width: pt(ROW_POINTER_SIZE.x),
            height: pt(ROW_POINTER_SIZE.y),
            ..default()
        },
        Visibility::Hidden,
    ))
    .with_children(owned_art::spawn_row_mark);
    line.spawn((
        PartyJobColumn {
            id: m.id,
            text: job_column_text(m),
        },
        Node {
            position_type: PositionType::Absolute,
            right: Val::Percent(100.0),
            // Clear of the row pointer.
            margin: UiRect::right(pt(-ROW_POINTER_AT.x)),
            ..default()
        },
        Visibility::Hidden,
    ));
}

/// "[WHM99/WAR49]". An unknown or Monstrosity job is blank at the same width.
fn job_column_text(m: &PartyMember) -> String {
    let side = |job: u8, level: u8| {
        if job_slot_blank(job) {
            " ".repeat(5)
        } else {
            format!("{}{level:2}", job_abbrev(job))
        }
    };
    format!(
        "[{}/{}]",
        side(m.main_job, m.main_job_lv),
        side(m.sub_job, m.sub_job_lv)
    )
}

pub(super) fn update_party_pick_columns_system(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    mut jobs: Query<
        (Entity, &PartyJobColumn, Option<&Children>, &mut Visibility),
        Without<PartyRowMark>,
    >,
    mut marks: Query<(&PartyRowMark, &mut Visibility), Without<PartyJobColumn>>,
) {
    let pick = match mode.as_deref() {
        Some(InputMode::Menu(stack)) => stack
            .party_pick
            .as_ref()
            .filter(|pick| pick.action == PartyPickAction::Rearrange),
        _ => None,
    };
    let want = |shown: bool| {
        if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for (entity, column, children, mut visibility) in &mut jobs {
        let shown = pick.is_some_and(|pick| pick.rows.contains(&column.id));
        if shown && children.is_none() {
            commands.entity(entity).with_children(|column_node| {
                style::spawn_outlined(
                    column_node,
                    Node::default(),
                    (),
                    &column.text,
                    style::text_size::NAME.pt(),
                    theme::TEXT,
                );
            });
        }
        visibility.set_if_neq(want(shown));
    }
    let marked = pick.and_then(|pick| pick.marked_member());
    for (mark, mut visibility) in &mut marks {
        visibility.set_if_neq(want(marked == Some(mark.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render_ui::input_mode::MenuStack;
    use kuluu_render_ui::menu_nav::PartyMemberPick;
    use kuluu_snapshot::SceneSnapshot;

    fn job_member() -> PartyMember {
        PartyMember {
            id: 1,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 3,
            main_job_lv: 99,
            sub_job: 1,
            sub_job_lv: 49,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    /// The job column's visibility and whether its text was spawned, while
    /// `action` picks on a one-row list.
    fn job_column_while_picking(action: PartyPickAction) -> (Visibility, bool) {
        let member = job_member();
        let mut world = World::new();
        world
            .commands()
            .spawn(Node::default())
            .with_children(|line| spawn_pick_columns(line, &member));
        world.flush();
        let mut stack = MenuStack::root();
        stack.party_pick = Some(PartyMemberPick::open_with_rows(
            action,
            &SceneSnapshot::default(),
            vec![member.id],
        ));
        world.insert_resource(InputMode::Menu(stack));
        world
            .run_system_once(update_party_pick_columns_system)
            .unwrap();
        let mut columns =
            world.query_filtered::<(&Visibility, Option<&Children>), With<PartyJobColumn>>();
        let (visibility, children) = columns.single(&world).unwrap();
        (*visibility, children.is_some())
    }

    #[test]
    fn only_rearrange_draws_the_job_column() {
        assert_eq!(
            job_column_while_picking(PartyPickAction::Rearrange),
            (Visibility::Inherited, true)
        );
        assert_eq!(
            job_column_while_picking(PartyPickAction::Focus),
            (Visibility::Hidden, false)
        );
    }

    /// The reference draws the thirteen characters of the job column 86 px wide
    /// (artifacts/implement-084c-w351/r20_ref.png), which the value text size gives.
    #[test]
    fn the_job_column_takes_the_value_text_size() {
        let member = job_member();
        let mut world = World::new();
        world
            .commands()
            .spawn(Node::default())
            .with_children(|line| spawn_pick_columns(line, &member));
        world.flush();
        let mut stack = MenuStack::root();
        stack.party_pick = Some(PartyMemberPick::open_with_rows(
            PartyPickAction::Rearrange,
            &SceneSnapshot::default(),
            vec![member.id],
        ));
        world.insert_resource(InputMode::Menu(stack));
        world
            .run_system_once(update_party_pick_columns_system)
            .unwrap();
        world.flush();
        let sizes: Vec<_> = world
            .query::<&TextFont>()
            .iter(&world)
            .map(|font| font.font_size)
            .collect();
        let want = bevy::text::FontSize::from(style::text_size::VALUE);
        assert!(!sizes.is_empty());
        assert!(sizes.iter().all(|size| *size == want), "{sizes:?}");
    }

    #[test]
    fn an_unknown_job_keeps_the_column_width() {
        let mut member = job_member();
        assert_eq!(job_column_text(&member), "[WHM99/WAR49]");
        member.main_job = 0;
        member.sub_job = 0;
        assert_eq!(job_column_text(&member), "[     /     ]");
        // A Monstrosity slot is blank whatever its level.
        member.main_job = 13;
        member.main_job_lv = 99;
        member.sub_job = 23;
        member.sub_job_lv = 1;
        assert_eq!(job_column_text(&member), "[NIN99/     ]");
        member.main_job = 23;
        assert_eq!(job_column_text(&member), "[     /     ]");
    }
}
