//! When the client asks the server for the player's abilities again
//! (docs/charts/packet-requests-not-sent.md#ability-list-again). The session
//! holds the send interval.

use super::*;
use crate::view_native::command_surface::CommandSurface;
use crate::view_native::input::CommandTx;
use crate::view_native::slash_commands::split_command_args;

/// The job ability and pet ability lists one Pet Command view was built from.
type HeldAbilities = (Vec<u16>, Vec<u16>);

fn pet_page_open(mode: &InputMode) -> bool {
    matches!(
        mode,
        InputMode::Menu(stack) if stack.current().is_some_and(|level| matches!(
            level.kind,
            MenuKind::Provided { route: MenuRoute::Abilities, page }
                if page == AbilityCategory::Pet.page()
        ))
    )
}

/// Asks once when Pet Command opens, or its abilities change while it is open,
/// and the player has a pet but the list has no row.
pub(super) fn ask_for_empty_pet_list(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    providers: Res<MenuProviders>,
    command_tx: Option<Res<CommandTx>>,
    mut built_from: Local<Option<HeldAbilities>>,
) {
    let (Some(mode), Some(scene)) = (mode, scene) else {
        *built_from = None;
        return;
    };
    if !pet_page_open(&mode) {
        *built_from = None;
        return;
    }
    let Some(page) = providers.projection(MenuRoute::Abilities, AbilityCategory::Pet.page()) else {
        return;
    };
    let snapshot = &scene.snapshot;
    if built_from.as_ref().is_some_and(|(job, pet)| {
        *job == snapshot.job_abilities_known && *pet == snapshot.pet_abilities_known
    }) {
        return;
    }
    *built_from = Some((
        snapshot.job_abilities_known.clone(),
        snapshot.pet_abilities_known.clone(),
    ));
    if page.rows.is_empty() && snapshot.self_pet_targid.is_some() {
        if let Some(command_tx) = command_tx {
            let _ = command_tx.0.try_send(AgentCommand::RequestAbilityList);
        }
    }
}

/// Whether a typed line names an ability in a way that makes the client ask.
/// `word` is the canonical command word. A line refused before its name was
/// looked up does not ask.
pub(in crate::view_native::text_input) fn typed_line_asks(
    word: Option<&str>,
    line: &str,
    surface: &CommandSurface,
    snapshot: &SceneSnapshot,
) -> bool {
    let healing = snapshot.self_server_status == ffxi_proto::decode::animation::HEALING;
    let refused = snapshot.dialog.is_some() || (healing && word != Some("recast"));
    if snapshot.self_pet_targid.is_none() || refused {
        return false;
    }
    let rest = line
        .trim()
        .split_once(char::is_whitespace)
        .map_or("", |(_, rest)| rest);
    let args = split_command_args(rest);
    let (Some(word), Some(name)) = (word, args.first()) else {
        return false;
    };
    match word {
        "jobability" | "pet" => {}
        // A number names the pet's nth move without a name lookup.
        "bstpet" if name.parse::<usize>().is_err() => {}
        "recast" if !recast_reads_a_spell(surface, snapshot, name) => {}
        _ => return false,
    }
    let none_held =
        snapshot.job_abilities_known.is_empty() && snapshot.pet_abilities_known.is_empty();
    surface
        .pet_commands()
        .is_some_and(|abilities| abilities.name_lookup_asks(name, none_held))
}

/// `/recast` looks for an ability only when no spell the player knows has the name.
fn recast_reads_a_spell(surface: &CommandSurface, snapshot: &SceneSnapshot, name: &str) -> bool {
    surface
        .spells()
        .and_then(|spells| spells.by_name(name))
        .is_some_and(|spell| snapshot.spells_known.contains(&spell.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::command_surface::{PetCommandEntry, PetCommandVocabulary};

    fn surface() -> CommandSurface {
        let entry = |ordinal, kind, name: &str| PetCommandEntry {
            ordinal,
            kind,
            name: name.into(),
        };
        CommandSurface::default().with_pet_commands(PetCommandVocabulary::new(vec![
            entry(512 + 69, 2, "Fight"),
            entry(512 + 85, 1, "Call Beast"),
            entry(1024 + 1, 6, "Poison Nails"),
        ]))
    }

    fn held(job: &[u16]) -> SceneSnapshot {
        SceneSnapshot {
            self_pet_targid: Some(0x701),
            job_abilities_known: job.to_vec(),
            ..Default::default()
        }
    }

    fn asks(line: &str, snapshot: &SceneSnapshot) -> bool {
        let word = line.trim_start_matches('/').split(' ').next();
        typed_line_asks(word, line, &surface(), snapshot)
    }

    #[test]
    fn a_named_job_ability_asks_each_time_a_pet_is_out() {
        let snapshot = held(&[69, 85]);
        assert!(asks("/jobability \"Call Beast\" <me>", &snapshot));
        assert!(asks("/pet \"call beast\" <me>", &snapshot));
        assert!(asks("/recast \"Call Beast\"", &snapshot));
        let no_pet = SceneSnapshot {
            self_pet_targid: None,
            ..held(&[69, 85])
        };
        assert!(!asks("/jobability \"Call Beast\" <me>", &no_pet));
        let healing = SceneSnapshot {
            self_server_status: ffxi_proto::decode::animation::HEALING,
            ..held(&[69, 85])
        };
        assert!(!asks("/jobability \"Call Beast\" <me>", &healing));
    }

    #[test]
    fn a_pet_ability_asks_only_when_no_ability_is_held() {
        assert!(!asks("/pet Fight <t>", &held(&[69])));
        assert!(!asks("/pet \"Poison Nails\" <t>", &held(&[69])));
        assert!(asks("/pet Fight <t>", &held(&[])));
        assert!(asks("/bstpet \"Poison Nails\" <t>", &held(&[])));
    }

    #[test]
    fn other_lines_do_not_ask() {
        let snapshot = held(&[]);
        for line in [
            "/pet",
            "/pet Nonsense <t>",
            "/bstpet 1 <t>",
            "/weaponskill \"Call Beast\" <t>",
            "/magic \"Call Beast\" <t>",
        ] {
            assert!(!asks(line, &snapshot), "{line}");
        }
    }

    fn pet_page_app(
        pet: Option<u16>,
        rows: Vec<MenuProviderRow>,
    ) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Abilities, ABILITIES).unwrap();
        providers
            .publish_presented(
                MenuRoute::Abilities,
                ABILITIES,
                AbilityCategory::Pet.page(),
                MenuPageContent {
                    title: "Abilities".into(),
                    rows,
                    vertical: MenuVerticalPolicy::Wrap,
                    presentation: MenuPresentation::default(),
                },
            )
            .unwrap();
        let mut scene = SceneState::default();
        scene.snapshot.self_pet_targid = pet;
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: AbilityCategory::Pet.page(),
        })))
        .insert_resource(scene)
        .insert_resource(providers)
        .insert_resource(CommandTx(tx))
        .add_systems(Update, ask_for_empty_pet_list);
        (app, rx)
    }

    #[test]
    fn an_empty_pet_command_list_asks_once_until_the_abilities_change() {
        let (mut app, mut rx) = pet_page_app(Some(0x701), Vec::new());
        app.update();
        app.update();
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::RequestAbilityList)
        ));
        assert!(rx.try_recv().is_err());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .job_abilities_known = vec![5];
        app.update();
        assert!(rx.try_recv().is_ok());
        let (mut app, mut rx) = pet_page_app(None, Vec::new());
        app.update();
        assert!(rx.try_recv().is_err());
    }
}
