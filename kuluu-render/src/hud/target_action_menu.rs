use bevy::picking::events::PointerPress;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use crate::hud::action_model::{ActionEntry, ActionEntryKind, TargetActionId};
use crate::hud::overlay::ActiveOverlay;
use crate::hud::style::{self, theme};
use crate::input_mode::{InputMode, SubAction};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetActionPointerSet;

const MAX_ROWS: usize = 7;

const SUBMENU_ARROW: &str = ">";

/// First list index the pane shows. The row entities are spawned once and fixed at `MAX_ROWS`,
/// so a longer list — a BST/THF's job abilities plus the pet commands a charmed pet adds —
/// has to scroll or its tail is unreachable. Keeps the cursor centred once the list outgrows
/// the pane, matching `hud::menu::resolve_viewport`.
fn viewport_start(total: usize, cursor: usize) -> usize {
    if total <= MAX_ROWS {
        return 0;
    }
    cursor.saturating_sub(MAX_ROWS / 2).min(total - MAX_ROWS)
}

#[derive(Component)]
pub struct TargetActionMenu;

#[derive(Component)]
pub struct TargetActionRow {
    pub slot: usize,
}

#[derive(Component)]
pub struct TargetActionBreadcrumb;

#[derive(Message, Debug, Clone, Copy)]
pub struct TargetActionActivated {
    pub slot: usize,
}

pub fn entries_for_mode(mode: &InputMode, overlay: &ActiveOverlay) -> Option<Vec<ActionEntry>> {
    match mode {
        InputMode::TargetAction(state) => Some(overlay.0.resolve_target_actions(&state.ctx)),
        _ => None,
    }
}

pub fn entry_count(mode: &InputMode, overlay: &ActiveOverlay) -> usize {
    // The Dismount confirm replaces the rows with its two Yes/No slots, so the
    // mouse hit-test limits to those while it holds.
    if let InputMode::TargetAction(state) = mode {
        if state.dismount_confirm {
            return 2;
        }
    }
    entries_for_mode(mode, overlay)
        .map(|e| e.len())
        .unwrap_or(0)
}

fn entry_text(entry: &ActionEntry) -> String {
    let mut s = match &entry.kind {
        ActionEntryKind::Plain => entry.label.clone(),
        ActionEntryKind::Select { .. } => format!("{} {SUBMENU_ARROW}", entry.label),
    };
    if let Some(hint) = &entry.hint {
        s.push_str("  (");
        s.push_str(hint);
        s.push(')');
    }
    s
}

fn breadcrumb_text(sub: Option<SubAction>) -> Option<String> {
    sub.map(|frame| match frame {
        SubAction::MagicCategory(cat) => format!("Magic / {}", cat.label()),
        SubAction::AbilitiesGroup(group) => format!("Abilities / {}", group.label()),
        SubAction::Items => "Items".to_string(),
        SubAction::ChatCompose => "Chat".to_string(),
    })
    .map(|s| format!("» {s}"))
}

pub fn spawn_target_action_menu_as_child(p: &mut ChildSpawnerCommands) {
    p.spawn((
        TargetActionMenu,
        Node {
            align_self: AlignSelf::FlexStart,
            flex_shrink: 0.0,
            width: Val::Auto,
            padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
            border: UiRect::all(Val::Px(1.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(2.0),
            display: Display::None,
            ..default()
        },
        ZIndex(20),
        BackgroundColor(theme::FRAME_BG),
        BorderColor::all(theme::FRAME_EDGE),
    ))
    .with_children(spawn_target_action_rows);
}

fn spawn_target_action_rows(p: &mut ChildSpawnerCommands) {
    p.spawn((
        TargetActionBreadcrumb,
        Node {
            display: Display::None,
            ..default()
        },
        Text::new(""),
        style::text_font(11.0),
        TextColor(theme::MUTED),
    ));
    for slot in 0..MAX_ROWS {
        p.spawn((
            TargetActionRow { slot },
            Button,
            Hovered::default(),
            Node::default(),
            Text::new(""),
            style::text_font(13.0),
            TextColor(theme::MUTED),
        ));
    }
}

pub fn update_target_action_menu(
    mut mode: ResMut<InputMode>,
    overlay: Res<ActiveOverlay>,

    scene: Res<crate::snapshot::SceneState>,
    // Absent without the client's Trade plugin.
    trade: Option<Res<crate::hud::trade::TradeState>>,
    mut panel_q: Query<&mut Node, With<TargetActionMenu>>,
    mut row_q: Query<
        (&TargetActionRow, &mut Node, &mut Text, &mut TextColor),
        (Without<TargetActionMenu>, Without<TargetActionBreadcrumb>),
    >,
    mut crumb_q: Query<
        (&mut Node, &mut Text, &mut TextColor),
        (With<TargetActionBreadcrumb>, Without<TargetActionMenu>),
    >,
) {
    let Ok(mut panel) = panel_q.single_mut() else {
        return;
    };

    if matches!(&*mode, InputMode::TargetAction(state) if state.ctx.modern_mount)
        && !matches!(
            scene.snapshot.self_mount,
            Some(kuluu_snapshot::Mount::Other { .. })
        )
    {
        *mode = InputMode::World;
    }

    // The trade pane replaces the command list while it is open (17f).
    let InputMode::TargetAction(state) = &*mode else {
        if panel.display != Display::None {
            panel.display = Display::None;
        }
        return;
    };
    if trade.is_some_and(|t| t.open) {
        if panel.display != Display::None {
            panel.display = Display::None;
        }
        return;
    }

    panel.display = Display::Flex;

    let sub_active = state.sub.as_ref().and_then(|s| s.current());
    if let Ok((mut node, mut text, mut color)) = crumb_q.single_mut() {
        match breadcrumb_text(sub_active) {
            Some(crumb) => {
                if node.display != Display::Flex {
                    node.display = Display::Flex;
                }
                if **text != crumb {
                    **text = crumb;
                }
                let want = theme::TITLE;
                if color.0 != want {
                    color.0 = want;
                }
            }
            None => {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
        }
    }

    let mut entries = overlay.0.resolve_target_actions(&state.ctx);

    for entry in entries.iter_mut() {
        let cycled = match entry.id {
            TargetActionId::Chat => Some(state.chat_mode_idx),
            TargetActionId::Abilities => Some(state.abilities_group_idx),
            _ => None,
        };
        if let Some(idx) = cycled {
            if let ActionEntryKind::Select { modes, mode_idx } = &mut entry.kind {
                if !modes.is_empty() {
                    *mode_idx = idx % modes.len();
                }
            }
        }
    }
    let cursor = state.cursor;

    if state.dismount_confirm && sub_active.is_none() {
        // The Dismount confirm: Yes/No replace the rows, the breadcrumb names
        // the pending action. Slot 0 is Yes, slot 1 is No; the cursor is the
        // confirm's own 0/1.
        if let Ok((mut node, mut text, mut color)) = crumb_q.single_mut() {
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            if **text != "> Dismount" {
                **text = "> Dismount".into();
            }
            if color.0 != theme::TITLE {
                color.0 = theme::TITLE;
            }
        }
        for (row, mut node, mut text, mut color) in row_q.iter_mut() {
            let (want, want_color) = match row.slot {
                0 => (
                    format!("{}Yes", style::cursor_prefix(cursor == 0)),
                    if cursor == 0 {
                        theme::CURSOR
                    } else {
                        theme::TEXT
                    },
                ),
                1 => (
                    format!("{}No", style::cursor_prefix(cursor == 1)),
                    if cursor == 1 {
                        theme::CURSOR
                    } else {
                        theme::TEXT
                    },
                ),
                _ => {
                    if node.display != Display::None {
                        node.display = Display::None;
                    }
                    continue;
                }
            };
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            if **text != want {
                **text = want;
            }
            if color.0 != want_color {
                color.0 = want_color;
            }
        }
        return;
    }

    if let Some(SubAction::AbilitiesGroup(group)) = sub_active {
        let rows = crate::hud::menu::ability_group_rows(&scene.snapshot, group);
        let sub_cursor = state.sub.as_ref().map(|s| s.cursor).unwrap_or(0);
        let start = viewport_start(rows.len(), sub_cursor);
        for (row, mut node, mut text, mut color) in row_q.iter_mut() {
            let (want, want_color) = if rows.is_empty() {
                if row.slot == 0 {
                    (
                        format!("  {}", crate::hud::menu::ability_group_empty_hint(group)),
                        theme::MUTED,
                    )
                } else {
                    if node.display != Display::None {
                        node.display = Display::None;
                    }
                    continue;
                }
            } else if let Some(leaf) = rows.get(start + row.slot) {
                let is_cursor = start + row.slot == sub_cursor;
                let caret = style::cursor_prefix(is_cursor);
                let now = kuluu_snapshot::recast_now_unix();
                match crate::hud::menu::action_recast_remaining(
                    &scene.snapshot.ability_recasts,
                    &leaf.action,
                    now,
                ) {
                    Some(remaining) => (
                        format!(
                            "{caret}{} ({})",
                            leaf.label,
                            crate::hud::format_timer(remaining)
                        ),
                        theme::MUTED,
                    ),
                    None => {
                        let color = if is_cursor {
                            theme::CURSOR
                        } else {
                            theme::TEXT
                        };
                        (format!("{caret}{}", leaf.label), color)
                    }
                }
            } else {
                if node.display != Display::None {
                    node.display = Display::None;
                }
                continue;
            };
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            if **text != want {
                **text = want;
            }
            if color.0 != want_color {
                color.0 = want_color;
            }
        }
        return;
    }

    let start = viewport_start(entries.len(), cursor);
    for (row, mut node, mut text, mut color) in row_q.iter_mut() {
        match entries.get(start + row.slot) {
            Some(entry) => {
                if node.display != Display::Flex {
                    node.display = Display::Flex;
                }
                let is_cursor = start + row.slot == cursor && sub_active.is_none();
                let caret = style::cursor_prefix(is_cursor);
                let want = format!("{caret}{}", entry_text(entry));
                if **text != want {
                    **text = want;
                }

                let want_color = if !entry.enabled || sub_active.is_some() {
                    theme::MUTED
                } else if is_cursor {
                    theme::CURSOR
                } else {
                    theme::TEXT
                };
                if color.0 != want_color {
                    color.0 = want_color;
                }
            }
            None => {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
        }
    }
}

pub fn target_action_mouse_hover_system(
    mut mode: ResMut<InputMode>,
    overlay: Res<ActiveOverlay>,
    rows: Query<(&Hovered, &TargetActionRow), Changed<Hovered>>,
) {
    let limit = entry_count(&mode, &overlay);
    let InputMode::TargetAction(state) = &mut *mode else {
        return;
    };

    if state.sub.as_ref().and_then(|s| s.current()).is_some() {
        return;
    }
    let start = viewport_start(limit, state.cursor);
    for (interaction, row) in &rows {
        let idx = start + row.slot;
        if interaction.0 && idx < limit && state.cursor != idx {
            state.cursor = idx;
        }
    }
}

pub fn target_action_mouse_click_system(
    mode: Res<InputMode>,
    overlay: Res<ActiveOverlay>,
    rows: Query<&TargetActionRow>,
    mut out: MessageWriter<TargetActionActivated>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_pressed_rows(&mut presses, &rows, &parents);
    let limit = entry_count(&mode, &overlay);
    let InputMode::TargetAction(state) = &*mode else {
        return;
    };
    if state.sub.as_ref().and_then(|s| s.current()).is_some() {
        return;
    }
    let start = viewport_start(limit, state.cursor);
    for row in pressed_rows {
        let idx = start + row.slot;
        if idx < limit {
            out.write(TargetActionActivated { slot: idx });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::action_model::{
        build_target_action_entries, TargetActionContext, TargetActionId, TargetKindLite,
    };
    use crate::hud::overlay::RETAIL;
    use crate::input_mode::TargetActionState;

    fn pc_ctx(in_range: bool) -> TargetActionContext {
        TargetActionContext {
            has_target: true,
            target_kind: TargetKindLite::Pc,
            in_range,
            trusts_available: false,
            engaged: false,
            usable_items_available: true,
            can_fish: false,
            modern_mount: false,
        }
    }

    #[test]
    #[ignore = "requires GPU and KULUU_CAPTURE_DIR; records the pointer/context composition"]
    fn pointer_release_capture() {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::input::{mouse::MouseButtonInput, ButtonState};
        use bevy::picking::{
            backend::HitData,
            events::Pointer,
            pointer::{Location, PointerButton, PointerId},
        };
        use bevy::window::{CursorMoved, WindowEvent};
        let output = std::env::var("KULUU_CAPTURE_DIR").expect("set KULUU_CAPTURE_DIR");
        std::fs::create_dir_all(&output).unwrap();
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>(),
        );
        let mut scene = crate::snapshot::SceneState::default();
        scene.snapshot.self_char_id = Some(7);
        let mut table = crate::entity_table::EntityTable::default();
        table.set_self_id(Some(7));
        app.insert_resource(scene)
            .insert_resource(table)
            .init_resource::<crate::scene::Target>()
            .init_resource::<crate::picking::WorldPickingEnabled>()
            .init_resource::<crate::lock_on::LockOn>()
            .init_resource::<crate::fishing_spot::FishingSpot>()
            .init_resource::<bevy::picking::hover::HoverMap>()
            .init_resource::<crate::picking::PickBridgePointer>()
            .init_resource::<ActiveOverlay>()
            .init_resource::<InputMode>()
            .add_plugins(crate::mouse::MousePlugin)
            .add_message::<PointerClick>()
            .add_systems(
                Update,
                (
                    crate::picking::click_to_target_system,
                    update_target_action_menu,
                )
                    .chain(),
            );
        app.insert_resource(ClearColor(Color::srgb(0.28, 0.23, 0.18)));
        app.finish();
        app.cleanup();
        let mut image = Image::new_target_texture(
            640,
            360,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            None,
        );
        image.texture_descriptor.usage |= bevy::render::render_resource::TextureUsages::COPY_SRC;
        let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.world_mut().spawn((
            Camera2d,
            IsDefaultUiCamera,
            bevy::camera::RenderTarget::Image(target.clone().into()),
        ));
        app.world_mut().spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(16.0),
                top: Val::Px(12.0),
                ..default()
            },
            Text::new("Pointer capture fixture"),
            style::text_font(16.0),
        ));
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(32.0),
                    top: Val::Px(56.0),
                    ..default()
                })
                .with_children(spawn_target_action_menu_as_child);
        });
        let background = app.world_mut().spawn_empty().id();
        let cursor = |x| CursorMoved {
            window: Entity::PLACEHOLDER,
            position: Vec2::new(x, 100.0),
            delta: None,
        };
        let button = |state| MouseButtonInput {
            window: Entity::PLACEHOLDER,
            button: MouseButton::Left,
            state,
        };
        let mut observations = Vec::new();
        for (name, before_release, distance) in [
            ("motion-before-release", true, 9.0),
            ("motion-after-release", false, 9.0),
            ("threshold-click", true, 8.0),
        ] {
            *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
            *app.world_mut().resource_mut::<crate::mouse::MousePointer>() = default();
            app.world_mut().write_message(cursor(100.0));
            app.world_mut()
                .write_message(WindowEvent::CursorMoved(cursor(100.0)));
            app.world_mut().write_message(button(ButtonState::Pressed));
            app.world_mut()
                .write_message(WindowEvent::MouseButtonInput(button(ButtonState::Pressed)));
            app.update();
            let motion = WindowEvent::CursorMoved(cursor(100.0 + distance));
            let release = WindowEvent::MouseButtonInput(button(ButtonState::Released));
            app.world_mut().write_message(cursor(100.0 + distance));
            app.world_mut().write_message(button(ButtonState::Released));
            for event in if before_release {
                [motion, release]
            } else {
                [release, motion]
            } {
                app.world_mut().write_message(event);
            }
            app.world_mut().write_message(PointerClick {
                entity: background,
                pointer: Pointer::new(
                    PointerId::Mouse,
                    Location {
                        target: NormalizedRenderTarget::None {
                            width: 640,
                            height: 360,
                        },
                        position: Vec2::new(100.0, 100.0),
                    },
                ),
                button: PointerButton::Primary,
                hit: HitData::new(Entity::PLACEHOLDER, 1.0, None, None),
                duration: std::time::Duration::from_millis(16),
                count: 1,
            });
            app.update();
            let context = matches!(
                app.world().resource::<InputMode>(),
                InputMode::TargetAction(_)
            );
            observations.push(serde_json::json!({"scenario": name, "context_open": context}));
            super::super::quantity_capture::capture(
                &mut app,
                &target,
                &format!("{output}/{name}.png"),
            );
        }
        std::fs::write(
            format!("{output}/observations.json"),
            serde_json::to_vec_pretty(&observations).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn modern_mount_menu_closes_when_server_mount_disappears() {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::SceneState>()
            .init_resource::<ActiveOverlay>()
            .init_resource::<crate::hud::trade::TradeState>()
            .insert_resource(InputMode::TargetAction(TargetActionState::open(
                TargetActionContext {
                    modern_mount: true,
                    ..default()
                },
            )))
            .add_systems(Update, update_target_action_menu);
        app.world_mut().spawn((TargetActionMenu, Node::default()));
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .self_mount = Some(kuluu_snapshot::Mount::Other { mount_id: u8::MAX });
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::TargetAction(_)
        ));
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .self_mount = None;
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        let mut panel = app
            .world_mut()
            .query_filtered::<&Node, With<TargetActionMenu>>();
        assert_eq!(panel.single(app.world()).unwrap().display, Display::None);
    }

    /// 17f: the open trade pane replaces the command list instead of stacking on it.
    #[test]
    fn open_trade_pane_hides_the_command_list() {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::SceneState>()
            .init_resource::<ActiveOverlay>()
            .insert_resource(crate::hud::trade::TradeState::open(7))
            .insert_resource(InputMode::TargetAction(TargetActionState::open(pc_ctx(
                true,
            ))))
            .add_systems(Update, update_target_action_menu);
        app.world_mut().spawn((TargetActionMenu, Node::default()));
        app.update();
        let mut panel = app
            .world_mut()
            .query_filtered::<&Node, With<TargetActionMenu>>();
        assert_eq!(panel.single(app.world()).unwrap().display, Display::None);

        app.world_mut()
            .resource_mut::<crate::hud::trade::TradeState>()
            .reset();
        app.update();
        let mut panel = app
            .world_mut()
            .query_filtered::<&Node, With<TargetActionMenu>>();
        assert_eq!(panel.single(app.world()).unwrap().display, Display::Flex);
    }

    #[test]
    fn closed_mode_yields_no_entries() {
        let overlay = ActiveOverlay(&RETAIL);
        assert!(entries_for_mode(&InputMode::World, &overlay).is_none());
        assert_eq!(entry_count(&InputMode::World, &overlay), 0);
    }

    #[test]
    fn open_mode_yields_contextual_entries() {
        let overlay = ActiveOverlay(&RETAIL);
        let mode = InputMode::TargetAction(TargetActionState::open(pc_ctx(true)));
        let entries = entries_for_mode(&mode, &overlay).expect("menu open");
        assert!(!entries.is_empty());

        assert!(entries
            .iter()
            .any(|e| e.id == TargetActionId::Chat && e.enabled));
    }

    #[test]
    fn out_of_range_pc_disables_chat_with_hint() {
        let overlay = ActiveOverlay(&RETAIL);
        let mode = InputMode::TargetAction(TargetActionState::open(pc_ctx(false)));
        let entries = entries_for_mode(&mode, &overlay).expect("menu open");
        let chat = entries
            .iter()
            .find(|e| e.id == TargetActionId::Chat)
            .expect("chat present");
        assert!(!chat.enabled);
        assert!(chat.hint.is_some());
    }

    #[test]
    fn select_entry_renders_label_with_submenu_arrow() {
        let overlay = ActiveOverlay(&RETAIL);
        let entries = build_target_action_entries(&pc_ctx(true), overlay.0);
        let chat = entries
            .iter()
            .find(|e| e.id == TargetActionId::Chat)
            .expect("chat present");
        let text = entry_text(chat);
        assert_eq!(text, format!("Chat {SUBMENU_ARROW}"));
        assert!(!text.contains(':'), "mode must not be inlined: {text}");
    }

    #[test]
    fn plain_entry_renders_bare_label() {
        let overlay = ActiveOverlay(&RETAIL);
        let entries = build_target_action_entries(&pc_ctx(true), overlay.0);
        let items = entries
            .iter()
            .find(|e| e.id == TargetActionId::Items)
            .expect("items present");
        assert_eq!(entry_text(items), "Items");
    }

    #[test]
    fn hint_renders_as_suffix() {
        let overlay = ActiveOverlay(&RETAIL);
        let entries = build_target_action_entries(&pc_ctx(false), overlay.0);
        let chat = entries
            .iter()
            .find(|e| e.id == TargetActionId::Chat)
            .expect("chat present");
        let text = entry_text(chat);
        assert!(text.contains("(Target out of range.)"));
    }

    #[test]
    fn short_list_never_scrolls() {
        for cursor in 0..MAX_ROWS {
            assert_eq!(viewport_start(MAX_ROWS, cursor), 0);
        }
    }

    #[test]
    fn long_list_keeps_the_cursor_on_screen() {
        // A BST/THF with a charmed pet: more ability rows than the pane has.
        let total = MAX_ROWS + 6;
        for cursor in 0..total {
            let start = viewport_start(total, cursor);
            assert!(
                (start..start + MAX_ROWS).contains(&cursor),
                "cursor {cursor} fell outside the window [{start}, {})",
                start + MAX_ROWS
            );
            assert!(start + MAX_ROWS <= total, "window ran past the list end");
        }
    }

    #[test]
    fn last_row_is_reachable() {
        let total = MAX_ROWS + 6;
        assert_eq!(viewport_start(total, total - 1), total - MAX_ROWS);
    }

    #[test]
    fn breadcrumb_only_for_active_sub_frame() {
        assert!(breadcrumb_text(None).is_none());
        let crumb = breadcrumb_text(Some(SubAction::Items)).expect("crumb");
        assert!(crumb.contains("Items"));
    }
}
