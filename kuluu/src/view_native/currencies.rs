//! Status > Currencies ownership (kuluu-next-zdd.9.2): the install's menu text
//! behind [`CurrencyText`], and the c2s 0x10F / 0x115 request each time a list
//! opens. On clients whose menu-table indices are unobserved the list does not
//! open; a chat line says so.

use bevy::prelude::*;
use kuluu_render::hud::currencies::CurrencyText;
use kuluu_render::hud::status_panel::StatusPageOpen;
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_render::snapshot::{system_chat_line, SceneState};

use super::input::CommandTx;
use super::{AppPhase, DatRootRes};
use kuluu_session::state::AgentCommand;

pub const CURRENCIES_UNAVAILABLE: &str = "[menu] Currencies — not observed for this client build";

/// Owns the currency text table and the per-open request. Omitting it leaves
/// the Status Currencies rows closing at once with the chat line above.
pub struct CurrenciesUiPlugin;

impl Plugin for CurrenciesUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CurrencyText>()
            .add_systems(
                Update,
                load_currency_text.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                request_currencies_on_open
                    .after(super::text_input::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

/// Re-reads the tables whenever the launcher swaps the install.
fn load_currency_text(root: Res<DatRootRes>, mut text: ResMut<CurrencyText>) {
    *text = match root.get() {
        Some(root) => CurrencyText {
            labels: ffxi_dat::MenuTextTable::open_from_root(
                root,
                ffxi_dat::menu_text::MENU_LABEL_FILE_ID,
            ),
            help: ffxi_dat::MenuTextTable::open_from_root(
                root,
                ffxi_dat::menu_text::MENU_HELP_FILE_ID,
            ),
        },
        None => CurrencyText::default(),
    };
}

fn open_page(mode: &InputMode) -> Option<u8> {
    match mode {
        InputMode::Menu(stack) => stack.current().and_then(|l| match l.kind {
            MenuKind::Currencies { page } => Some(page),
            _ => None,
        }),
        _ => None,
    }
}

/// Sends one request per open; closes the list again when the text is missing.
/// The Profile page reads Prestige from the first currency page, so opening it
/// requests page 1 too.
pub fn request_currencies_on_open(
    mut mode: ResMut<InputMode>,
    page_open: Option<Res<StatusPageOpen>>,
    text: Res<CurrencyText>,
    cmd_tx: Res<CommandTx>,
    mut scene: ResMut<SceneState>,
    mut was_open: Local<Option<u8>>,
) {
    let menu_page = open_page(&mode);
    let profile_open = page_open.is_some_and(|page| *page == StatusPageOpen::Profile);
    let now = menu_page.or(profile_open.then_some(1));
    if now.is_none() || now == *was_open {
        *was_open = now;
        return;
    }
    let Some(page) = now else { return };
    if !text.is_available() {
        if menu_page.is_some() {
            if let InputMode::Menu(stack) = &mut *mode {
                stack.pop();
            }
            scene.push_local_toast(system_chat_line(CURRENCIES_UNAVAILABLE.into()));
            *was_open = None;
        } else {
            *was_open = now;
        }
        return;
    }
    *was_open = now;
    if let Err(e) = cmd_tx.0.try_send(AgentCommand::RequestCurrencies { page }) {
        tracing::warn!(error = %e, page, "currencies request not queued");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use ffxi_dat::MenuTextTable;
    use kuluu_render::input_mode::MenuStack;

    fn world(available: bool) -> (World, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let mut world = World::new();
        let text = if available {
            CurrencyText {
                labels: MenuTextTable::from_entries(vec!["x".into()]),
                help: MenuTextTable::from_entries(vec!["y".into()]),
            }
        } else {
            CurrencyText::default()
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.push(MenuKind::Currencies { page: 2 });
        world.insert_resource(InputMode::Menu(stack));
        world.insert_resource(StatusPageOpen::None);
        world.insert_resource(text);
        world.insert_resource(CommandTx(tx));
        world.insert_resource(SceneState::default());
        (world, rx)
    }

    #[test]
    fn one_request_per_open() {
        let (mut world, mut rx) = world(true);
        let mut system = IntoSystem::into_system(request_currencies_on_open);
        system.initialize(&mut world);
        system.run((), &mut world).unwrap();
        system.run((), &mut world).unwrap();
        assert_eq!(
            rx.try_recv().ok(),
            Some(AgentCommand::RequestCurrencies { page: 2 })
        );
        assert!(rx.try_recv().is_err(), "held open: no repeat");
    }

    #[test]
    fn profile_open_requests_the_first_page_once() {
        let (mut world, mut rx) = world(true);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        world.insert_resource(InputMode::Menu(stack));
        world.insert_resource(StatusPageOpen::Profile);
        let mut system = IntoSystem::into_system(request_currencies_on_open);
        system.initialize(&mut world);
        system.run((), &mut world).unwrap();
        system.run((), &mut world).unwrap();
        assert_eq!(
            rx.try_recv().ok(),
            Some(AgentCommand::RequestCurrencies { page: 1 })
        );
        assert!(rx.try_recv().is_err(), "held open: no repeat");
        world.insert_resource(StatusPageOpen::None);
        system.run((), &mut world).unwrap();
        world.insert_resource(StatusPageOpen::Profile);
        system.run((), &mut world).unwrap();
        assert_eq!(
            rx.try_recv().ok(),
            Some(AgentCommand::RequestCurrencies { page: 1 })
        );
    }

    #[test]
    fn missing_text_closes_the_list_without_a_chat_line() {
        let (mut world, mut rx) = world(false);
        world.run_system_once(request_currencies_on_open).unwrap();
        let InputMode::Menu(stack) = world.resource::<InputMode>() else {
            panic!("menu closed")
        };
        assert_eq!(stack.current().unwrap().kind, MenuKind::Status);
        assert!(world.resource::<SceneState>().local_toasts.is_empty());
        assert!(rx.try_recv().is_err(), "nothing sent");
    }
}
