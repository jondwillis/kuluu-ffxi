//! The names the Chat selector's Tell row steps through.

use super::*;

/// The names the Tell row steps through: the Tell mode's name, the current
/// target, then the recent list, newest first. The mode's name is listed again
/// at its place in the list.
fn tell_choices(
    mode_name: Option<&str>,
    target: Option<&str>,
    recent: &[String],
) -> Vec<(String, ChatDetailTint)> {
    mode_name
        .map(|name| (name.to_owned(), chat_detail_tint::TELL_MODE))
        .into_iter()
        .chain(target.map(|name| (name.to_owned(), chat_detail_tint::TELL)))
        .chain(
            recent
                .iter()
                .map(|name| (name.clone(), chat_detail_tint::NAME)),
        )
        .collect()
}

/// The name the Tell row shows after `step` presses of Right.
pub(super) fn tell_recipient(
    step: usize,
    default_chat: Option<&DefaultChatMode>,
    tells: Option<&RecentTells>,
    snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
    target: Option<u32>,
) -> Option<(String, ChatDetailTint)> {
    let mode_name = tells
        .filter(|_| default_chat.is_some_and(|mode| mode.0 == ChatComposeChannel::Tell))
        .and_then(RecentTells::mode_name);
    let target = target
        .and_then(|id| snapshot?.entities.iter().find(|entity| entity.id == id))
        .and_then(|entity| entity.name.as_deref())
        .filter(|name| !name.is_empty());
    let mut choices = tell_choices(mode_name, target, tells.map_or(&[], RecentTells::names));
    let index = step.checked_rem(choices.len())?;
    Some(choices.swap_remove(index))
}

#[cfg(test)]
mod tests {
    use super::super::fixture::*;
    use super::*;

    fn press(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: KeyCode::KeyA,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    #[test]
    fn the_tell_row_lists_the_mode_name_the_target_and_the_recent_names() {
        let recent = ["Cid".to_owned(), "Bo".to_owned()];
        let mode = |name: &str| (name.to_owned(), chat_detail_tint::TELL_MODE);
        let target = |name: &str| (name.to_owned(), chat_detail_tint::TELL);
        let listed = |name: &str| (name.to_owned(), chat_detail_tint::NAME);
        assert_eq!(
            tell_choices(Some("Bo"), Some("Ann"), &recent),
            [mode("Bo"), target("Ann"), listed("Cid"), listed("Bo")]
        );
        assert_eq!(
            tell_choices(None, Some("Ann"), &recent),
            [target("Ann"), listed("Cid"), listed("Bo")]
        );
        assert_eq!(
            tell_choices(Some("Bo"), None, &[]),
            [mode("Bo")],
            "no target and no list"
        );
        assert!(tell_choices(None, None, &[]).is_empty());
    }

    #[test]
    fn right_steps_the_tell_row_and_confirm_starts_the_tell_mode() {
        let (mut app, mut rx) = commands_app();
        let mut tells = RecentTells::default();
        tells.record("Bo");
        tells.record("Cid");
        app.insert_resource(tells);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_chat_sources = Some(chat_sources());
        app.update();
        app.update();
        let shown = |app: &App| {
            app.world()
                .resource::<ChatModeDetails>()
                .get(WorldChatMode::Tell)
                .map(|detail| (detail.text.clone(), detail.tint))
        };
        let listed = |name: &str| Some((name.to_owned(), chat_detail_tint::NAME));

        open_on(&mut app, None);
        press(&mut app, Key::ArrowRight);
        press(&mut app, Key::ArrowDown);
        assert_eq!(shown(&app), listed("Cid"));
        press(&mut app, Key::ArrowRight);
        assert_eq!(shown(&app), listed("Bo"));
        press(&mut app, Key::ArrowRight);
        assert_eq!(shown(&app), listed("Cid"), "the row wraps");
        press(&mut app, Key::ArrowRight);
        press(&mut app, Key::ArrowLeft);
        press(&mut app, Key::ArrowRight);
        assert_eq!(shown(&app), listed("Cid"), "a reopened row starts over");

        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowRight);
        press(&mut app, Key::Enter);
        assert!(
            matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.channel == Some(ChatComposeChannel::Tell) && buffer.text.is_empty())
        );
        assert_eq!(
            app.world().resource::<RecentTells>().mode_name(),
            Some("Bo")
        );
        assert!(rx.try_recv().is_err(), "choosing a name sends nothing");

        press(&mut app, Key::Character("h".into()));
        press(&mut app, Key::Character("i".into()));
        press(&mut app, Key::Enter);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Tell { to, text }) if to == "Bo" && text == "hi"
        ));
        assert_eq!(app.world().resource::<RecentTells>().names(), ["Bo", "Cid"]);

        open_on(&mut app, None);
        press(&mut app, Key::ArrowRight);
        assert_eq!(
            shown(&app),
            Some(("Bo".to_owned(), chat_detail_tint::TELL_MODE))
        );
    }
}
