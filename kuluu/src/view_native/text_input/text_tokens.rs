//! Send-time text tokens: `<t>`, `<me>` and `<pos>` in the text of a sent line.
//!
//! The reference replaces these tokens when a line is sent, in typed lines and
//! macro lines alike: `/echo T=<t> ME=<me> POS=<pos>` printed
//! `T=Surveysixn ME=Surveysixr POS=(M-5)`, and a macro `/party Current
//! position: <pos>!` sent `Current position: (M-5)!`. Tokens it left alone,
//! such as `<st>` in an `/echo`, stay literal here too.
//!
//! Both input routes submit through `apply_chat_action`, so expansion has one
//! call site there. It rewrites the text of the parsed outcome (chat, tell,
//! echo), not the raw line: an action's target argument such as `/check <t>`
//! must stay a token for the slash parser, which resolves it to an entity id
//! rather than to a name that several monsters can share.

use bevy::prelude::*;
use kuluu_render::minimap::MinimapAabb;
use kuluu_snapshot::SceneSnapshot;

use crate::view_native::slash_commands::SlashOutcome;
use kuluu_session::state::AgentCommand;

/// Selects send-time token expansion. Without it, sent lines keep their
/// tokens literally and chat still works.
pub struct TextTokenPlugin;

impl Plugin for TextTokenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TextTokens>()
            .add_message::<UnresolvedTextToken>();
    }
}

/// Presence marks expansion as selected. The values are read from the scene
/// at send time, so a macro's `/target` line affects its later `<t>` lines.
#[derive(Resource, Debug, Default)]
pub struct TextTokens;

/// A known token that had no value when its line was sent, such as `<t>` with
/// nothing targeted. The token stays literal in the sent text. Sub-target
/// tokens (`<st>`) are not reported; they need the picker, not a value.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedTextToken {
    pub token: String,
}

/// The token values for one send.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenValues {
    pub target_name: Option<String>,
    pub self_name: Option<String>,
    /// The map grid square in the reference's `(M-5)` form.
    pub grid_cell: Option<String>,
}

impl TokenValues {
    /// Values from the published scene. `grid` is the calibrated box of the map
    /// the player is on; without one `<pos>` has no value.
    pub fn from_scene(
        snapshot: &SceneSnapshot,
        target: Option<u32>,
        grid: Option<MinimapAabb>,
    ) -> Self {
        let target_name = target
            .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
            .and_then(|e| e.name.clone())
            .filter(|name| !name.is_empty());
        let self_name = snapshot
            .char_name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| {
                snapshot
                    .self_char_id
                    .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
                    .and_then(|e| e.name.clone())
            });
        let grid_cell = grid.map(|aabb| {
            let world = kuluu_render::scene::ffxi_to_bevy(snapshot.self_pos.pos);
            let (col, row) = aabb.world_to_grid(world);
            format!("({col}-{row})")
        });
        Self {
            target_name,
            self_name,
            grid_cell,
        }
    }

    fn value(&self, token: &str) -> Option<Option<&str>> {
        match token {
            "t" => Some(self.target_name.as_deref()),
            "me" => Some(self.self_name.as_deref()),
            "pos" => Some(self.grid_cell.as_deref()),
            _ => None,
        }
    }
}

/// `text` with every resolvable token replaced, and the known tokens that had
/// no value. Token names match without regard to case. Unknown tokens and
/// unresolved ones stay as typed.
pub fn expand(text: &str, values: &TokenValues) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut unresolved = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after
            .find(['<', '>'])
            .filter(|&i| after.as_bytes()[i] == b'>')
        else {
            out.push('<');
            rest = after;
            continue;
        };
        let name = &after[..close];
        let typed = &rest[open..open + close + 2];
        match values.value(&name.to_ascii_lowercase()) {
            Some(Some(value)) => out.push_str(value),
            Some(None) => {
                unresolved.push(typed.to_string());
                out.push_str(typed);
            }
            None => out.push_str(typed),
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    (out, unresolved)
}

/// Expand the text a parsed slash outcome sends or prints. Other outcomes,
/// including actions with target tokens, pass through unchanged.
pub fn expand_outcome(outcome: &mut SlashOutcome, values: &TokenValues) -> Vec<String> {
    let mut unresolved = Vec::new();
    let mut apply = |text: &mut String| {
        let (expanded, missing) = expand(text, values);
        *text = expanded;
        unresolved.extend(missing);
    };
    match outcome {
        SlashOutcome::Command(AgentCommand::Chat { text, .. })
        | SlashOutcome::SendChatChannel { text, .. }
        | SlashOutcome::Echo(text) => apply(text),
        SlashOutcome::Command(AgentCommand::Tell { to, text }) => {
            apply(to);
            apply(text);
        }
        _ => {}
    }
    unresolved
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kuluu_snapshot::{Entity as WireEntity, Vec3 as WireVec3};

    pub(crate) fn named_entity(id: u32, name: &str) -> WireEntity {
        WireEntity {
            id,
            act_index: id as u16,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: Some(name.into()),
            pos: WireVec3::default(),
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
        }
    }

    fn values() -> TokenValues {
        TokenValues {
            target_name: Some("Surveysixn".into()),
            self_name: Some("Surveysixr".into()),
            grid_cell: Some("(M-5)".into()),
        }
    }

    #[test]
    fn each_token_takes_its_value() {
        let (text, missing) = expand("T=<t> ME=<me> POS=<pos>", &values());
        assert_eq!(text, "T=Surveysixn ME=Surveysixr POS=(M-5)");
        assert!(missing.is_empty());
    }

    #[test]
    fn the_reference_echo_line_keeps_sub_target_tokens() {
        let (text, missing) = expand("T=<t> ME=<me> POS=<pos> ST=<st> STPC=<stpc>", &values());
        assert_eq!(
            text,
            "T=Surveysixn ME=Surveysixr POS=(M-5) ST=<st> STPC=<stpc>"
        );
        assert!(missing.is_empty());
    }

    #[test]
    fn unknown_tokens_and_stray_brackets_stay_literal() {
        for line in ["<zz> <> a < b > c", "1 < 2", "<<t>", "<t", "x>y"] {
            let (text, _) = expand(line, &TokenValues::default());
            assert_eq!(text, line);
        }
        assert_eq!(expand("<<t>", &values()).0, "<Surveysixn");
    }

    #[test]
    fn token_names_ignore_case() {
        assert_eq!(
            expand("<T> <Me> <POS>", &values()).0,
            "Surveysixn Surveysixr (M-5)"
        );
    }

    #[test]
    fn no_target_leaves_the_token_and_reports_it() {
        let values = TokenValues {
            target_name: None,
            ..values()
        };
        let (text, missing) = expand("Help! I'm being chased by <t> at: <pos>!", &values);
        assert_eq!(text, "Help! I'm being chased by <t> at: (M-5)!");
        assert_eq!(missing, vec!["<t>".to_string()]);
    }

    #[test]
    fn outcomes_with_text_expand_and_actions_do_not() {
        let mut chat = SlashOutcome::Command(AgentCommand::Chat {
            kind: 4,
            text: "Current position: <pos>!".into(),
        });
        expand_outcome(&mut chat, &values());
        assert!(matches!(
            chat,
            SlashOutcome::Command(AgentCommand::Chat { ref text, .. }) if text == "Current position: (M-5)!"
        ));

        let mut tell = SlashOutcome::Command(AgentCommand::Tell {
            to: "<t>".into(),
            text: "I am <me>".into(),
        });
        expand_outcome(&mut tell, &values());
        assert!(matches!(
            tell,
            SlashOutcome::Command(AgentCommand::Tell { ref to, ref text })
                if to == "Surveysixn" && text == "I am Surveysixr"
        ));

        let mut echo = SlashOutcome::Echo("<me>".into());
        expand_outcome(&mut echo, &values());
        assert!(matches!(echo, SlashOutcome::Echo(ref t) if t == "Surveysixr"));

        let mut target = SlashOutcome::SetTarget(Some(7));
        assert!(expand_outcome(&mut target, &values()).is_empty());
    }

    #[test]
    fn values_come_from_the_scene() {
        let mut snapshot = SceneSnapshot {
            char_name: Some("Surveysixr".into()),
            ..Default::default()
        };
        snapshot.entities.push(named_entity(20, "Surveysixn"));
        // Southern San d'Oria's map row, at the Leathercraft guild the clock
        // test in `kuluu_render::minimap::retail` checks as (D-8).
        snapshot.self_pos.pos = WireVec3 {
            x: -187.5,
            y: 15.5,
            z: 0.0,
        };
        // Zone 230's record: size 640, offsets (-288, -272), calibrated the
        // way `zone_map_to_aabb` does it.
        let min = bevy::math::Vec2::new(
            -640.0 * (0.5 + 288.0) / 512.0,
            640.0 * (0.5 - 272.0) / 512.0,
        );
        let aabb = MinimapAabb {
            min,
            max: min + bevy::math::Vec2::splat(640.0),
        };
        let got = TokenValues::from_scene(&snapshot, Some(20), Some(aabb));
        assert_eq!(got.target_name.as_deref(), Some("Surveysixn"));
        assert_eq!(got.self_name.as_deref(), Some("Surveysixr"));
        assert_eq!(got.grid_cell.as_deref(), Some("(D-8)"));

        let none = TokenValues::from_scene(&snapshot, None, None);
        assert_eq!(none.target_name, None);
        assert_eq!(none.grid_cell, None);
    }

    mod composition {
        use super::*;
        use crate::view_native::text_input::{ChatInputPlugin, MacroInputPlugin};
        use crate::view_native::AppPhase;
        use bevy::input::keyboard::{Key, KeyboardInput};
        use bevy::input::ButtonState;
        use kuluu_render::input_mode::ChatBuffer;
        use kuluu_render::{InputMode, SceneState, Target};

        fn app(tokens: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
            let (tx, rx) = tokio::sync::mpsc::channel(16);
            let mut app = super::super::super::cs_input_lock_tests::gate_app(tx);
            app.insert_resource(InputMode::World)
                .add_plugins(bevy::state::app::StatesPlugin)
                .init_state::<AppPhase>()
                .init_resource::<ButtonInput<KeyCode>>()
                .add_plugins((ChatInputPlugin, MacroInputPlugin));
            if tokens {
                app.add_plugins(TextTokenPlugin);
            }
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.char_name = Some("Surveysixr".into());
                scene.snapshot.entities.push(named_entity(20, "Surveysixn"));
            }
            app.world_mut().resource_mut::<Target>().id = Some(20);
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::InGame);
            app.update();
            (app, rx)
        }

        fn submit(app: &mut App, line: &str) {
            app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix(line)));
            app.world_mut()
                .resource_mut::<Messages<KeyboardInput>>()
                .write(KeyboardInput {
                    key_code: KeyCode::Enter,
                    logical_key: Key::Enter,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window: bevy::prelude::Entity::PLACEHOLDER,
                });
            app.update();
        }

        fn sent_texts(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<String> {
            std::iter::from_fn(|| rx.try_recv().ok())
                .filter_map(|c| match c {
                    AgentCommand::Chat { text, .. } => Some(text),
                    _ => None,
                })
                .collect()
        }

        fn echo_lines(app: &App) -> Vec<String> {
            app.world()
                .resource::<SceneState>()
                .local_toasts
                .iter()
                .filter(|l| l.channel == kuluu_snapshot::ChatChannel::Echo)
                .map(|l| l.text.clone())
                .collect()
        }

        #[test]
        fn typed_lines_expand_through_the_plugin() {
            let (mut app, mut rx) = app(true);
            submit(&mut app, "/say Help! I'm being chased by <t>!");
            submit(&mut app, "/echo T=<t> ME=<me> ST=<st>");
            assert_eq!(
                sent_texts(&mut rx),
                ["Help! I'm being chased by Surveysixn!"]
            );
            assert_eq!(echo_lines(&app), ["T=Surveysixn ME=Surveysixr ST=<st>"]);
        }

        #[test]
        fn without_the_plugin_lines_stay_literal_and_chat_still_works() {
            let (mut app, mut rx) = app(false);
            assert!(!app.world().contains_resource::<TextTokens>());
            submit(&mut app, "/say chased by <t>");
            submit(&mut app, "/echo ME=<me>");
            assert_eq!(sent_texts(&mut rx), ["chased by <t>"]);
            assert_eq!(echo_lines(&app), ["ME=<me>"]);
        }

        #[test]
        fn macro_lines_expand_at_send_time_through_the_same_step() {
            let (mut app, mut rx) = app(true);
            app.world_mut()
                .resource_mut::<super::super::super::macros::MacroRun>()
                .start(&[
                    "/target Surveysixn".to_string(),
                    "/wait 0".to_string(),
                    "/party <me> sees <t> at <pos>".to_string(),
                ]);
            app.world_mut().resource_mut::<Target>().id = None;
            let mut cursor = app
                .world()
                .resource::<Messages<UnresolvedTextToken>>()
                .get_cursor();
            let mut reported = Vec::new();
            for _ in 0..4 {
                app.update();
                let messages = app.world().resource::<Messages<UnresolvedTextToken>>();
                reported.extend(cursor.read(messages).map(|m| m.token.clone()));
            }
            // No map grid is published in this app, so `<pos>` stays literal
            // and is reported.
            assert_eq!(sent_texts(&mut rx), ["Surveysixr sees Surveysixn at <pos>"]);
            assert_eq!(reported, ["<pos>"]);
        }

        #[test]
        fn check_with_a_target_token_checks_that_entity() {
            let (mut app, mut rx) = app(true);
            submit(&mut app, "/check <t>");
            let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            assert!(
                sent.iter()
                    .any(|c| matches!(c, AgentCommand::CheckTarget { target_id: 20, .. })),
                "{sent:?}"
            );
        }
    }
}
