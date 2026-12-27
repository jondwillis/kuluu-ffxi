use super::*;
use kuluu_render::hud::status_panel::CIPHER_BRACELET_KEY_ITEM;

fn category(id: u16, name: &str) -> AlterEgoCategory {
    AlterEgoCategory {
        id,
        name: name.into(),
        description: format!("about {name}"),
        cap: 60,
    }
}

fn tables() -> AlterEgoTables {
    // A made-up question with the install entry's code layout.
    let mut question = b"Pay ".to_vec();
    question.extend([0xFA, 0x40, 0x8B, 1, 0x81]);
    question.extend(b" for ");
    question.extend([0xFA, 0x40, 0x8C, 3, 0x80, 0x80]);
    AlterEgoTables {
        groups: vec![AlterEgoGroup {
            id: 1,
            name: "HP/MP".into(),
            description: "group".into(),
            categories: vec![category(8, "Max HP"), category(9, "Max MP")],
        }],
        next_label: "NEXT".into(),
        question,
    }
}

/// In the Mog House with 50 points, Max HP 3 (cost 4) and Max MP maxed.
fn snap() -> SceneSnapshot {
    let mut values = AlterEgoValues {
        points: 50,
        ..Default::default()
    };
    values.upgrades[8] = 3;
    values.upgrades[9] = 60;
    values.costs[8] = 4;
    let mut snap = SceneSnapshot {
        stage: Stage::InZone,
        myroom: Some(kuluu_snapshot::MyRoom {
            model: 0,
            sub_map: 0,
        }),
        key_items: vec![CIPHER_BRACELET_KEY_ITEM],
        received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 1,
            main_level: 99,
            sub_job: 0,
            sub_level: 0,
        }),
        ..Default::default()
    };
    snap.progression.alter_ego = Some(values);
    snap
}

fn in_hp_mp() -> MenuStack {
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Status);
    stack.push(kind(ALTER_EGO_GROUPS));
    stack.push(kind(category_page(0)));
    stack
}

fn run(stack: &mut MenuStack, action: Action, snap: &SceneSnapshot) -> Effect {
    step(stack, action, snap, &tables(), &mut OpenQuestion::default())
}

fn texts(row: &AlterEgoRow) -> Vec<(&str, CellTone)> {
    [
        Some(&row.name),
        row.level.as_ref(),
        row.cap.as_ref(),
        row.cost.as_ref(),
    ]
    .into_iter()
    .flatten()
    .map(|cell| (cell.text.as_str(), cell.tone))
    .collect()
}

#[test]
fn the_mog_house_table_colours_maxed_and_unaffordable_rows() {
    use CellTone::{Dim, Highlight, Normal};
    let mut snap = snap();
    let view = view_for(&in_hp_mp(), &snap, &tables());
    assert_eq!(
        texts(&view.rows[0]),
        [
            ("Max HP", Normal),
            ("3", Normal),
            ("/60", Normal),
            ("NEXT 4 P", Normal)
        ]
    );
    assert_eq!(
        texts(&view.rows[1]),
        [("Max MP", Normal), ("60", Highlight), ("/60", Highlight)]
    );
    assert_eq!(view.balance.text, "50/1000");
    assert_eq!(view.balance.tone, Normal);
    snap.progression.alter_ego.as_mut().unwrap().points = 3;
    let poor = view_for(&in_hp_mp(), &snap, &tables());
    assert_eq!(poor.rows[0].name.tone, Normal);
    assert_eq!(poor.rows[0].cost.as_ref().unwrap().tone, Dim);
    snap.progression.alter_ego.as_mut().unwrap().points = 1000;
    assert_eq!(
        view_for(&in_hp_mp(), &snap, &tables()).balance.tone,
        Highlight
    );
}

#[test]
fn outside_the_mog_house_or_before_the_table_every_column_is_dim_without_a_cost() {
    let mut outside = snap();
    outside.myroom = None;
    let mut unreceived = snap();
    unreceived.progression.alter_ego = None;
    for snap in [outside, unreceived] {
        let view = view_for(&in_hp_mp(), &snap, &tables());
        for row in &view.rows {
            assert!(texts(row).iter().all(|(_, tone)| *tone == CellTone::Dim));
            assert!(row.cost.is_none());
        }
    }
}

#[test]
fn each_list_has_its_title_one_help_line_and_the_row_description() {
    let tables = tables();
    for page in [
        group_page(&tables, "Pick a group."),
        categories_page(&tables.groups[0], "Spend here."),
    ] {
        assert_eq!(page.title, "Categories");
        assert!(page.presentation.retain_route_root);
        let help = page.rows[0].help.as_str();
        assert!(!help.is_empty());
        assert!(page.rows.iter().all(|row| row.help == help));
    }

    let mut stack = MenuStack::root();
    stack.push(kind(ALTER_EGO_GROUPS));
    let groups = view_for(&stack, &snap(), &tables);
    assert_eq!(groups.heading, None);
    assert_eq!(groups.balance_heading, "Alter Ego Points");
    assert_eq!(groups.detail.name, "HP/MP");
    assert_eq!(groups.detail.description, "group");

    stack.push(kind(category_page(0)));
    stack.current_mut().unwrap().cursor = 1;
    let categories = view_for(&stack, &snap(), &tables);
    assert_eq!(categories.heading.as_deref(), Some("Alter Ego Points"));
    assert_eq!(categories.detail.name, "Max MP");
    assert_eq!(categories.detail.description, "about Max MP");
}

#[test]
fn enter_asks_only_on_an_affordable_unmaxed_category_and_opens_on_no() {
    let mut stack = in_hp_mp();
    let mut question = OpenQuestion::default();
    let effect = step(
        &mut stack,
        Action::Select(8),
        &snap(),
        &tables(),
        &mut question,
    );
    assert_eq!(effect, Effect::None);
    assert_eq!(stack.current().unwrap().kind, kind(prompt_page(8)));
    assert_eq!(stack.current().unwrap().cursor, 1);
    assert_eq!(question.0.as_deref(), Some("Pay 4 for Max HP"));

    let mut poor = snap();
    poor.progression.alter_ego.as_mut().unwrap().points = 3;
    let mut unreceived = snap();
    unreceived.progression.alter_ego = None;
    for (action, snap) in [
        (Action::Select(9), snap()),
        (Action::Select(8), poor),
        (Action::Select(8), unreceived),
    ] {
        let mut stack = in_hp_mp();
        assert_eq!(run(&mut stack, action, &snap), Effect::None);
        assert_eq!(stack.current().unwrap().kind, kind(category_page(0)));
    }
}

#[test]
fn enter_outside_the_mog_house_refuses() {
    let mut snap = snap();
    snap.myroom = None;
    let mut stack = in_hp_mp();
    assert_eq!(run(&mut stack, Action::Select(8), &snap), Effect::Refuse);
    assert_eq!(stack.current().unwrap().kind, kind(category_page(0)));
}

#[test]
fn a_monipulator_in_the_mog_house_only_views() {
    let mut snap = snap();
    snap.received_clistatus_main_job = Some(23);
    assert!(snap.self_in_mog_house() && snap.is_monipulator());
    let view = view_for(&in_hp_mp(), &snap, &tables());
    for row in &view.rows {
        assert!(texts(row).iter().all(|(_, tone)| *tone == CellTone::Dim));
        assert!(row.cost.is_none());
    }
    let mut stack = in_hp_mp();
    assert_eq!(run(&mut stack, Action::Select(8), &snap), Effect::Refuse);
    assert_eq!(stack.current().unwrap().kind, kind(category_page(0)));
}

#[test]
fn yes_spends_and_no_sends_nothing_and_both_keep_the_list() {
    for (answer, effect) in [
        (
            Action::Yes(8),
            Effect::Send(AgentCommand::SpendAlterEgoPoint { category: 8 }),
        ),
        (Action::No, Effect::None),
    ] {
        let mut stack = in_hp_mp();
        run(&mut stack, Action::Select(8), &snap());
        assert_eq!(run(&mut stack, answer, &snap()), effect);
        assert_eq!(stack.current().unwrap().kind, kind(category_page(0)));
    }
}

#[test]
fn each_list_requests_the_table_until_one_arrives() {
    let mut unreceived = snap();
    unreceived.progression.alter_ego = None;
    let request = Effect::Send(AgentCommand::RequestAlterEgoPoints);
    let mut stack = MenuStack::root();
    assert_eq!(run(&mut stack, Action::OpenGroups, &unreceived), request);
    assert_eq!(run(&mut stack, Action::OpenGroup(0), &unreceived), request);
    assert_eq!(run(&mut stack, Action::OpenGroup(0), &snap()), Effect::None);
}

#[test]
fn the_action_ids_round_trip() {
    for action in [
        Action::OpenGroups,
        Action::No,
        Action::OpenGroup(2),
        Action::Select(18),
        Action::Yes(8),
    ] {
        assert_eq!(Action::of(action.id()), Some(action));
    }
}
