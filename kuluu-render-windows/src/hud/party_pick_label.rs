//! The picked member's name at the lower left while Chg. Leader or Rmv.
//! Member waits for a member on the party list.
//!
//! The reference showed the name in small text beside the compass and clock,
//! level with the clock, while the picker marker sat on a member in the same
//! zone. It showed nothing on the own row or on a member in another zone
//! (docs/party-menu-observations.json `member_picker.label`).

use bevy::prelude::*;

use crate::hud::style::{self, space, theme};
use kuluu_render_ui::input_mode::InputMode;

/// Draws the picked member's name from `MenuStack::party_pick`.
pub struct PartyPickLabelPlugin;

impl Plugin for PartyPickLabelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, update_party_pick_label);
    }
}

/// The node that shows or hides the label.
#[derive(Component)]
pub struct PartyPickLabel;

#[derive(Component)]
struct PartyPickLabelText;

/// Spawns the hidden label into the lower-left tool row, after the compass
/// and clock column. It sits at the row's bottom, level with the clock.
pub fn spawn_party_pick_label_as_child(row: &mut ChildSpawnerCommands) {
    style::spawn_outlined(
        row,
        Node {
            align_self: AlignSelf::FlexEnd,
            margin: UiRect {
                left: space::MARGIN.times(4.0).val(),
                bottom: space::GUTTER.val(),
                ..default()
            },
            display: Display::None,
            ..default()
        },
        PartyPickLabelText,
        "",
        12.0,
        theme::TEXT,
    );
}

/// The name the label shows: the picked member's, when the picker is open on
/// another member who is in the player's zone.
pub fn picked_name(mode: &InputMode, snap: &kuluu_snapshot::SceneSnapshot) -> Option<String> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let id = stack.party_pick.as_ref()?.member()?;
    if snap.self_char_id == Some(id) {
        return None;
    }
    let member = snap.party.iter().find(|member| member.id == id)?;
    if crate::hud::party_frame::member_out_of_zone(member, snap) {
        return None;
    }
    member.name.clone()
}

fn update_party_pick_label(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mut texts: Query<(&mut Text, &ChildOf), With<PartyPickLabelText>>,
    mut nodes: Query<&mut Node>,
) {
    let name = match (mode, scene) {
        (Some(mode), Some(scene)) => picked_name(&mode, &scene.snapshot),
        _ => None,
    };
    for (mut text, parent) in &mut texts {
        if let Some(name) = name.as_deref() {
            if text.0 != name {
                text.0 = name.to_string();
            }
        }
        let display = if name.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if let Ok(mut node) = nodes.get_mut(parent.parent()) {
            if node.display != display {
                node.display = display;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::party_menu::{PartyMemberPick, PartyMemberPickRows, PartyPickAction};
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};
    use kuluu_snapshot::{PartyMember, SceneSnapshot};

    fn member(id: u32, name: &str, zone_no: u16) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: Some(name.into()),
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: id == 1,
            is_alliance_leader: false,
            party_no: 0,
            in_mog_house: false,
        }
    }

    fn picking(snap: &SceneSnapshot, down: usize) -> InputMode {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(crate::hud::party_menu::PartyRole::Leader));
        let mut pick = PartyMemberPick::open(PartyPickAction::ChangeLeader, snap);
        for _ in 0..down {
            pick.step(true);
        }
        stack.party_pick = Some(pick);
        InputMode::Menu(stack)
    }

    #[test]
    fn the_label_names_an_in_zone_member_under_the_picker() {
        let mut snap = SceneSnapshot {
            self_char_id: Some(1),
            zone_id: Some(230),
            party: vec![member(1, "One", 230), member(2, "Two", 0)],
            ..Default::default()
        };
        assert_eq!(picked_name(&picking(&snap, 0), &snap), None, "own row");
        assert_eq!(
            picked_name(&picking(&snap, 1), &snap).as_deref(),
            Some("Two")
        );
        snap.party[1].zone_no = 230;
        assert_eq!(
            picked_name(&picking(&snap, 1), &snap).as_deref(),
            Some("Two"),
            "an absolute zone equal to ours is in zone"
        );
        snap.party[1].zone_no = 101;
        assert_eq!(
            picked_name(&picking(&snap, 1), &snap),
            None,
            "a member in another zone"
        );
        let mut closed = picking(&snap, 1);
        if let InputMode::Menu(stack) = &mut closed {
            stack.party_pick = None;
        }
        snap.party[1].zone_no = 0;
        assert_eq!(picked_name(&closed, &snap), None, "no picker");
        assert_eq!(picked_name(&InputMode::World, &snap), None);
    }

    #[test]
    fn the_label_shows_and_hides_with_the_picker() {
        let mut app = App::new();
        app.add_plugins(PartyPickLabelPlugin);
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.zone_id = Some(230);
        scene.snapshot.party = vec![member(1, "One", 230), member(2, "Two", 0)];
        let snap = scene.snapshot.clone();
        app.insert_resource(scene);
        app.insert_resource(picking(&snap, 1));
        app.world_mut()
            .commands()
            .spawn(Node::default())
            .with_children(spawn_party_pick_label_as_child);
        app.world_mut().flush();
        app.update();

        let shown = |app: &mut App| {
            let mut q = app
                .world_mut()
                .query_filtered::<(&Text, &ChildOf), With<PartyPickLabelText>>();
            let (text, parent) = q.single(app.world()).unwrap();
            let text = text.0.clone();
            let display = app.world().get::<Node>(parent.parent()).unwrap().display;
            (display, text)
        };
        assert_eq!(shown(&mut app), (Display::Flex, "Two".to_string()));
        app.insert_resource(picking(&snap, 0));
        app.update();
        assert_eq!(shown(&mut app).0, Display::None);
    }
}
