use crate::hud::list_hover::ListHover;
use crate::hud::style::pt;
use bevy::picking::events::PointerRelease;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use kuluu_snapshot::DialogState;

use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_grid::{spawn_item_cell, CellOverlay, CELL_GAP_PX, CELL_PX};
use crate::hud::item_ui::transparent_placeholder;
use crate::hud::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use crate::hud::style::{self, theme};
use crate::hud::tinted_text::{add_tinted_text, TintedText};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHideExempt;
use kuluu_render_ui::input_hints::InputHints;
use kuluu_render_ui::input_mode::InputMode;

#[derive(Component)]
pub struct DialogPanel;

#[derive(Component)]
pub struct DialogHeader;

#[derive(Component)]
pub struct DialogBody;

/// One selectable option row in the menu. `choice` is the 0-based index of the
/// choice the row shows; rows without a choice are hidden.
#[derive(Component)]
pub struct DialogChoiceButton {
    pub choice: u32,
}

/// A [`DialogChoiceButton`] that belongs to the centred panel's row pool.
/// Other presentation owners spawn their own choice buttons without it.
#[derive(Component)]
pub struct DialogPanelRow;

/// The panel's list of choices.
#[derive(Component)]
pub struct DialogOptionList;

/// Container for the delivery-box style item grid shown inside the dialog
/// panel when the server exposes a `DialogGrid` in the dialog state.
#[derive(Component)]
pub struct DialogGridBox;

#[derive(Component)]
pub struct DialogGridCellFrame {
    pub index: usize,
}

#[derive(Component)]
pub struct DialogGridIcon {
    pub index: usize,
}

#[derive(Component)]
pub struct DialogGridLabel {
    pub index: usize,
}

/// Retail delivery box is a 2x4 grid.
/// That grid shape is unverified against retail.
pub const MAX_GRID_CELLS: usize = 8;

#[derive(Message, Debug, Clone, Copy)]
pub struct DialogChoiceActivated {
    pub choice: u32,
}

/// Which event frames the centred panel presents. Exactly one presentation
/// owner draws a frame: a plugin that takes over a frame kind narrows this
/// scope, and the panel then stays hidden for the frames that plugin draws.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CentredDialogScope {
    /// Every frame, the enhanced presentation.
    #[default]
    AllFrames,
    /// Only frames [`chat_and_query_frame`] rejects. The baseline event
    /// presentation owns the rest.
    UnobservedKinds,
}

impl CentredDialogScope {
    /// Whether the centred panel is the presentation owner of `dialog`.
    ///
    /// A hidden HUD hides the chat log and the selection window. The
    /// baseline then draws messages as subtitles ([`subtitle_frame`]). The
    /// reference selection under a hidden HUD was not observed, so the panel
    /// presents it.
    pub fn presents(self, dialog: &DialogState, hud_hidden: bool) -> bool {
        self == Self::AllFrames
            || (!chat_and_query_frame(dialog) && !dialog.event_text_entry())
            || (hud_hidden && !subtitle_frame(dialog, hud_hidden))
    }
}

/// Present when the developer diagnostics draw undecoded event frames as their
/// raw packet fields. Without it the centred panel never presents such a
/// frame: the reference has no raw-packet view.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct RawEventFrameDiagnostics;

/// Draws undecoded event frames as raw packet fields in the centred panel.
/// A developer diagnostic, outside every play profile.
pub struct RawEventFrameDiagnosticsPlugin;

impl Plugin for RawEventFrameDiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RawEventFrameDiagnostics>();
    }
}

/// Ordering label for the centred event panel's drawing and pointer systems.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DialogPresentationSet;

/// The pointer answers on every [`DialogChoiceButton`] row: hover moves the
/// dialog cursor, and a left release writes [`DialogChoiceActivated`].
///
/// The centred panel, the baseline selection window and the Mog House menu all
/// carry these rows, so each adds this plugin through
/// [`add_dialog_choice_pointer`] and any one of them can be omitted.
pub struct DialogChoicePointerPlugin;

impl Plugin for DialogChoicePointerPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PointerRelease>()
            .add_message::<DialogChoiceActivated>()
            .add_systems(
                Update,
                (dialog_mouse_hover_system, dialog_mouse_click_system)
                    .in_set(DialogPresentationSet),
            );
    }
}

/// Adds [`DialogChoicePointerPlugin`] once, whichever presenter builds first.
pub(crate) fn add_dialog_choice_pointer(app: &mut App) {
    if !app.is_plugin_added::<DialogChoicePointerPlugin>() {
        app.add_plugins(DialogChoicePointerPlugin);
    }
}

/// Owns the centred event panel: its entities, its body, item grid and
/// choice rows. The pointer intents on its choices come from
/// [`DialogChoicePointerPlugin`].
///
/// The dialogue input owner reconciles the cursor, answers the frame and
/// releases input at event end. Other frame presenters narrow which frames
/// this panel draws through [`CentredDialogScope`] and [`MogHouseMenuOwned`].
pub struct DialogPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl DialogPresentationPlugin {
    /// `schedule` spawns the panel; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for DialogPresentationPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        add_dialog_choice_pointer(app);
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .add_systems(self.spawn_schedule, spawn_dialog_panel)
            .add_systems(
                Update,
                (
                    update_dialog_panel_system,
                    update_dialog_grid_system,
                    update_dialog_options_system
                        .after(update_dialog_panel_system)
                        .before(MenuListSet),
                )
                    .in_set(DialogPresentationSet),
            );
    }
}

/// A frame no event script decoded: it carries no authored text, text entry
/// or item grid, so only its raw packet fields remain to show.
pub fn undecoded_frame(dialog: &DialogState) -> bool {
    dialog.prompt.is_none() && !dialog.text_entry && dialog.grid.is_none()
}

/// Present while a dedicated plugin draws the Mog House root menu, its safe
/// choosers and the Layout levels. The generic frame owners then leave those
/// frames to it, except under a hidden HUD.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct MogHouseMenuOwned;

/// Whether the dedicated Mog House menu owner presents `dialog`.
pub fn mog_house_menu_frame(
    dialog: &DialogState,
    owned: Option<&MogHouseMenuOwned>,
    hud_hidden: bool,
) -> bool {
    owned.is_some() && !hud_hidden && dialog.mog_house_menu_level().is_some()
}

/// Frames the reference was observed to draw as unboxed text over the scene:
/// authored messages without a selection while the HUD is hidden
/// (docs/event-mines-opening-live-observations.json).
pub fn subtitle_frame(dialog: &DialogState, hud_hidden: bool) -> bool {
    hud_hidden && chat_and_query_frame(dialog) && dialog.choices.is_empty()
}

/// Frames the reference was observed to present as chat-log text and a
/// lower-left selection window (docs/event-homepoint-live-observations.json):
/// authored messages and selections. A message that names an item is chat-log
/// text too (docs/event-mines-opening-live-observations.json). Every
/// selection takes the window whatever its row count or item rows: the
/// reference scrolls Dremi, Mog Cowboy and Erudite Moogle lists through three
/// rows (docs/9mxi-lock-bundle-paired-observations-4-20261202.json). Grid,
/// text-entry and undecoded frames were not observed, so they are not claimed
/// here.
pub fn chat_and_query_frame(dialog: &DialogState) -> bool {
    dialog.prompt.is_some() && !dialog.text_entry && dialog.grid.is_none()
}

const DIALOG_PANEL_WIDTH_PX: f32 = 420.0;
const CONTINUE_MARKER: &str = "▶";
/// Pooled option rows spawned once and shown/hidden per menu. The widest known
/// menu is the Orchestrion song list (19 rows); the dialog data addresses up to
/// 64 row positions, so the pool and the cursor clamp stop there. Longer lists
/// are clamped at the input.
pub const MAX_OPTION_ROWS: u32 = 64;
const _: () = assert!(MAX_OPTION_ROWS >= 19);

pub fn spawn_dialog_panel(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = transparent_placeholder(&mut images);
    let (mut node, fill, chrome) = crate::hud::chrome::menu_frame();
    node.width = pt(DIALOG_PANEL_WIDTH_PX);
    node.padding = UiRect::axes(pt(10.0), pt(8.0));
    node.border = UiRect::all(pt(1.0));
    node.row_gap = pt(4.0);
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            // HIDE_HUD (0x67) suppresses the HUD but keeps the event message
            // windows drawn (docs/event-hud-hide-owner-observations-20261215.json),
            // so the panel must survive apply_hud_hidden.
            HudHideExempt,
            DialogPanel,
            crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::Centre),
            style::window_layer(),
            node,
            fill,
            chrome,
        ))
        .with_children(|p| {
            p.spawn((
                DialogHeader,
                Text::new(""),
                style::text_font(14.0),
                TextColor(theme::TITLE),
            ));
            p.spawn((
                DialogBody,
                TintedText::default(),
                style::text_font(13.0),
                TextColor(theme::TEXT),
            ));

            p.spawn((
                DialogGridBox,
                Node {
                    display: Display::None,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: pt(CELL_GAP_PX),
                    row_gap: pt(CELL_GAP_PX),
                    margin: UiRect {
                        top: pt(6.0),
                        ..default()
                    },
                    ..default()
                },
            ))
            .with_children(|g| {
                for index in 0..MAX_GRID_CELLS {
                    spawn_item_cell(
                        g,
                        DialogGridCellFrame { index },
                        DialogGridIcon { index },
                        DialogGridLabel { index },
                        CellOverlay::StackCount,
                        placeholder.clone(),
                    );
                }
            });

            p.spawn((
                DialogOptionList,
                MenuList::default(),
                menu_list::CursorRow::Plain,
                Node {
                    flex_direction: FlexDirection::Column,
                    margin: UiRect {
                        top: pt(6.0),
                        ..default()
                    },
                    ..default()
                },
            ))
            .with_children(|list| {
                menu_list::spawn_slots(list, MAX_OPTION_ROWS as usize, |row, slot| {
                    row.insert((
                        DialogChoiceButton {
                            choice: slot as u32,
                        },
                        DialogPanelRow,
                    ));
                });
            });
        });
}

pub fn update_dialog_panel_system(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    scope: Option<Res<CentredDialogScope>>,
    #[cfg(not(target_arch = "wasm32"))] map: Option<Res<super::map_screen::MapScreenState>>,
    hud_hidden: Option<Res<kuluu_render_ui::hud_hide::HudHidden>>,
    house_menu: Option<Res<MogHouseMenuOwned>>,
    raw_frames: Option<Res<RawEventFrameDiagnostics>>,
    hints: Option<Res<InputHints>>,
    mut panel_q: Query<&mut Node, With<DialogPanel>>,
    mut header_q: Query<&mut Text, (With<DialogHeader>, Without<DialogBody>)>,
    mut body_q: Query<&mut TintedText, (With<DialogBody>, Without<DialogHeader>)>,
) {
    let hud_changed = hud_hidden
        .as_ref()
        .is_some_and(|hidden| hidden.is_changed());
    let hints_changed = hints.as_ref().is_some_and(|hints| hints.is_changed());
    let hints = hints.as_deref().copied().unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    let map_changed = map.as_ref().is_some_and(|map| map.is_changed());
    #[cfg(target_arch = "wasm32")]
    let map_changed = false;
    if !state.is_changed() && !mode.is_changed() && !hud_changed && !map_changed && !hints_changed {
        return;
    }

    let Ok(mut panel_node) = panel_q.single_mut() else {
        return;
    };

    let snap = &state.snapshot;
    // The dedicated delivery screen owns the UI while a box is open; suppress
    // the generic dialog panel so a settling Mog-menu frame can't double-render.
    let scope = scope.map(|scope| *scope).unwrap_or_default();
    let hud_hidden = hud_hidden.is_some_and(|hidden| hidden.any());
    #[cfg(not(target_arch = "wasm32"))]
    let event_map_open =
        super::map_screen::map_open(&mode) && map.is_some_and(|map| map.event_view);
    #[cfg(target_arch = "wasm32")]
    let event_map_open = false;
    let dialog = snap.dialog.as_ref().filter(|dialog| {
        !event_map_open
            && snap.delivery_box.is_none()
            && scope.presents(dialog, hud_hidden)
            && !mog_house_menu_frame(dialog, house_menu.as_deref(), hud_hidden)
            && (raw_frames.is_some() || !undecoded_frame(dialog))
    });
    let Some(dialog) = dialog else {
        if panel_node.display != Display::None {
            panel_node.display = Display::None;
        }
        return;
    };

    if panel_node.display == Display::None {
        panel_node.display = Display::Flex;
    }

    let npc_name = dialog
        .npc_name
        .clone()
        .or_else(|| {
            snap.entities
                .iter()
                .find(|e| e.id == dialog.npc_id)
                .and_then(|e| e.name.clone())
        })
        .unwrap_or_else(|| format!("#{:08X}", dialog.npc_id));

    if let Ok(mut text) = header_q.single_mut() {
        if **text != npc_name {
            **text = npc_name;
        }
    }

    if let Ok(mut text) = body_q.single_mut() {
        let (cursor, entry) = match mode.dialog_cursor() {
            Some(c) => (Some(c.cursor), c.entry.as_deref()),
            None => (None, None),
        };
        let want = format_body(&hints, dialog, cursor, entry);
        if **text != want {
            **text = want;
        }
    }
}

/// The edge of an item grid cell: the cursor edge on the chosen one.
fn cell_edge(selected: bool) -> BorderColor {
    crate::hud::chrome::grid_cell_colors(selected, true).1
}

#[allow(clippy::too_many_arguments)]
pub fn update_dialog_grid_system(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut box_q: Query<&mut Node, With<DialogGridBox>>,
    mut cell_q: Query<
        (&DialogGridCellFrame, &mut Node, &mut BorderColor),
        (Without<DialogGridBox>, Without<DialogGridIcon>),
    >,
    mut icon_q: Query<
        (&DialogGridIcon, &mut Node, &mut ImageNode),
        (Without<DialogGridBox>, Without<DialogGridCellFrame>),
    >,
    mut label_q: Query<
        (&DialogGridLabel, &mut Text, &mut Node),
        (
            Without<DialogGridBox>,
            Without<DialogGridCellFrame>,
            Without<DialogGridIcon>,
        ),
    >,
) {
    if !state.is_changed() && !mode.is_changed() {
        return;
    }
    let Ok(mut box_node) = box_q.single_mut() else {
        return;
    };
    let grid = state.snapshot.dialog.as_ref().and_then(|d| d.grid.as_ref());
    let Some(grid) = grid else {
        if box_node.display != Display::None {
            box_node.display = Display::None;
        }
        return;
    };

    let cols = grid.cols.max(1) as f32;
    let want_width = pt(cols * CELL_PX + (cols - 1.0) * CELL_GAP_PX);
    if box_node.width != want_width {
        box_node.width = want_width;
    }
    if box_node.display != Display::Flex {
        box_node.display = Display::Flex;
    }

    let cursor = mode.dialog_cursor().map(|c| c.cursor);

    for (frame, mut node, mut border) in &mut cell_q {
        let cell = grid.cells.get(frame.index);
        let display = if cell.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let selected = cell
            .and_then(|c| c.choice)
            .is_some_and(|choice| Some(choice) == cursor);
        let want_border = cell_edge(selected);
        if *border != want_border {
            *border = want_border;
        }
    }

    for (icon, mut node, mut image) in &mut icon_q {
        let cell = grid.cells.get(icon.index);
        let item = cell.and_then(|c| c.item_no);
        let handle = item.and_then(|n| icon_cache.ensure(n, &dat_root, &mut images));
        match handle {
            Some(h) => {
                if image.image != h {
                    image.image = h;
                }
                let want_color = if cell.is_some_and(|c| c.sent) {
                    theme::SENT_ICON_TINT
                } else {
                    Color::WHITE
                };
                if image.color != want_color {
                    image.color = want_color;
                }
                if node.display != Display::Flex {
                    node.display = Display::Flex;
                }
            }
            None => {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
        }
    }

    for (label, mut text, mut node) in &mut label_q {
        let cell = grid.cells.get(label.index);
        let want = match cell {
            Some(c) if c.item_no.is_some() && c.quantity > 1 => c.quantity.to_string(),
            _ => String::new(),
        };
        let display = if want.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if **text != want {
            **text = want;
        }
        if node.display != display {
            node.display = display;
        }
    }
}

/// The choices the list rows show, in order. Grid cells navigate and highlight
/// their own choices, so the list leaves those out.
fn listed_choices(dialog: &DialogState) -> impl Iterator<Item = u32> + '_ {
    (0..dialog.choices.len().min(MAX_OPTION_ROWS as usize) as u32).filter(|&choice| {
        !dialog
            .grid
            .as_ref()
            .is_some_and(|g| g.cells.iter().any(|c| c.choice == Some(choice)))
    })
}

/// Writes the panel's choice list and names the choice each row answers. A
/// hidden panel keeps no rows, so the shared pointer cannot stay on it.
pub(super) fn update_dialog_options_system(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    panel: Query<Ref<Node>, With<DialogPanel>>,
    mut rows: Query<&mut DialogChoiceButton, With<DialogPanelRow>>,
    mut lists: Query<(&mut MenuList, &Children), With<DialogOptionList>>,
) {
    let Ok(panel) = panel.single() else {
        return;
    };
    if !state.is_changed() && !mode.is_changed() && !panel.is_changed() {
        return;
    }
    let Ok((mut list, children)) = lists.single_mut() else {
        return;
    };
    let dialog = state
        .snapshot
        .dialog
        .as_ref()
        .filter(|_| panel.display != Display::None);
    let Some(dialog) = dialog else {
        list.set_if_neq(MenuList::default());
        return;
    };
    let listed: Vec<u32> = listed_choices(dialog).collect();
    let cursor = mode.dialog_cursor().map_or(0, |c| c.cursor);
    let cursor_row = listed.iter().position(|&choice| choice == cursor);

    let row_entities: Vec<Entity> = children
        .iter()
        .filter(|&child| rows.contains(child))
        .collect();
    for (&row, &choice) in row_entities.iter().zip(&listed) {
        if let Ok(mut button) = rows.get_mut(row) {
            if button.choice != choice {
                button.choice = choice;
            }
        }
    }

    let want = MenuList {
        rows: listed
            .iter()
            .map(|&choice| {
                let label = dialog.choices[choice as usize].as_str();
                MenuListRow {
                    enabled: choice == cursor || !dialog.choice_unavailable(choice as usize),
                    ..MenuListRow::game_text(label)
                }
            })
            .collect(),
        cursor: cursor_row,
        focused: cursor_row.is_some(),
        ..default()
    };
    list.set_if_neq(want);
}

pub fn dialog_mouse_hover_system(
    mut mode: ResMut<InputMode>,
    mut hover: ListHover,
    q: Query<(Entity, &Hovered, &DialogChoiceButton)>,
) {
    let pointed = hover.take(q.iter().map(|(row, hovered, _)| (row, hovered.0)));
    let InputMode::Dialog(cursor) = &mut *mode else {
        return;
    };
    if let Some((_, _, btn)) = pointed.and_then(|row| q.get(row).ok()) {
        if cursor.cursor != btn.choice {
            cursor.cursor = btn.choice;
        }
    }
}

pub fn dialog_mouse_click_system(
    mode: Res<InputMode>,
    q: Query<&DialogChoiceButton>,
    mut out: MessageWriter<DialogChoiceActivated>,
    mut releases: MessageReader<PointerRelease>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_released_rows(&mut releases, &q, &parents);
    if !matches!(*mode, InputMode::Dialog(_)) {
        return;
    }
    for btn in pressed_rows {
        {
            out.write(DialogChoiceActivated { choice: btn.choice });
        }
    }
}

fn format_body(
    hints: &InputHints,
    d: &DialogState,
    cursor: Option<u32>,
    entry: Option<&str>,
) -> String {
    let confirm = hints.confirm.unwrap_or("Confirm");
    if d.text_entry {
        // Free-text frame (delivery-box recipient prompt): show the typed line
        // with a caret, reference style (unverified lead).
        let prompt = d.prompt.as_deref().unwrap_or("Enter a name.");
        let typed = entry.unwrap_or("");
        let cancel = hints.cancel.unwrap_or("Cancel");
        return format!("{prompt}\n\n{typed}_\n\n{confirm} send · {cancel} cancel");
    }
    if let Some(prompt) = d
        .prompt
        .as_deref()
        .map(kuluu_render_ui::ui_font::drawable_text)
    {
        // A menu's options render as separate rows, so the body is the prompt
        // alone; plain speech gets an advance hint, except a frame that advances on
        // its own clock. That the reference shows no prompt there is observed for
        // the `7F 34 NN` narration code
        // (docs/event-prompt-codes-paired-observations-20261202.json) and unverified
        // for the other timed codes.
        if d.choices.is_empty() {
            if d.auto_advance.is_some() {
                return prompt.into_owned();
            }
            return format!("{prompt}\n\n{CONTINUE_MARKER} {confirm} to continue");
        }
        return prompt.into_owned();
    }

    // Only `RawEventFrameDiagnostics` lets an undecoded frame reach this
    // point: show its raw packet params.
    let mut out = format!("mode={}  para={}", d.mode, d.event_para);
    if d.event_num2 != 0 || d.event_para2 != 0 {
        out.push_str(&format!("  para2={}/{}", d.event_num2, d.event_para2));
    }
    if !d.strings.is_empty() {
        out.push_str("\nstrings: ");
        out.push_str(&d.strings.join(" | "));
    }
    if !d.nums.is_empty() {
        out.push_str("\nnums: ");
        let parts: Vec<String> = d.nums.iter().map(|n| n.to_string()).collect();
        out.push_str(&parts.join(", "));
    }
    if let Some(c) = cursor {
        out.push_str(&format!(
            "\n\n→ choice = {c}  (↑↓ adjust · Enter send · Esc skip)",
        ));
    }
    out
}

#[cfg(test)]
pub(crate) fn test_dialog() -> DialogState {
    tests::d()
}

#[cfg(test)]
mod plugin_tests {
    use super::*;

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    /// The plugin spawns one hidden panel on the host schedule, shows it for
    /// an open frame, and hides it when the frame ends.
    #[test]
    fn the_plugin_owns_one_panel_that_follows_the_frame() {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Image>();
        app.add_message::<PointerRelease>()
            .init_resource::<SceneState>()
            .insert_resource(InputMode::World);
        app.init_schedule(EnterGame);
        app.add_plugins(DialogPresentationPlugin::new(EnterGame));
        let displays = |app: &mut App| {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, With<DialogPanel>>();
            q.iter(world).map(|node| node.display).collect::<Vec<_>>()
        };

        app.update();
        assert!(displays(&mut app).is_empty());
        app.world_mut().run_schedule(EnterGame);
        app.update();
        assert_eq!(displays(&mut app), [Display::None]);

        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            prompt: Some("Welcome.".into()),
            ..test_dialog()
        });
        app.update();
        assert_eq!(displays(&mut app), [Display::Flex]);

        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        app.update();
        assert_eq!(displays(&mut app), [Display::None]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_cell_takes_the_cursor_edge_only_when_chosen() {
        assert_eq!(cell_edge(true), BorderColor::all(theme::CURSOR));
        assert_eq!(cell_edge(false), BorderColor::all(theme::CELL_EDGE));
    }

    pub(super) fn d() -> DialogState {
        DialogState {
            maze_view: None,
            event_id: 0xDEAD_BEEF,
            npc_id: 0x1234,
            npc_name: None,
            act_index: 7,
            event_num: 42,
            event_para: 1,
            mode: 0,
            event_num2: 0,
            event_para2: 0,
            strings: vec![],
            nums: vec![],
            prompt: None,
            choices: vec![],
            text_entry: false,
            concierge_list: false,
            area_picker: None,
            text_max_len: None,
            grid: None,
            cancel_armed: true,
            speaker_index: None,
            contains_item: false,
            auto_advance: None,
            placement: None,
            default_choice: None,
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_row_data: Vec::new(),
            item_card: None,
            choice_item_tags: Vec::new(),
            prompt_item_tag: None,
            prompt_colors: Vec::new(),
            choice_colors: Vec::new(),
            query_serial: 0,
        }
    }

    #[test]
    fn body_with_no_extras_is_just_mode_para() {
        assert_eq!(
            format_body(&InputHints::default(), &d(), None, None),
            "mode=0  para=1"
        );
    }

    #[test]
    fn body_includes_para2_only_when_nonzero() {
        let mut x = d();
        x.event_num2 = 5;
        let body = format_body(&InputHints::default(), &x, None, None);
        assert!(body.contains("para2=5/0"));
    }

    #[test]
    fn body_includes_strings_and_nums_when_present() {
        let mut x = d();
        x.strings = vec!["Selh".into(), "Bastok".into()];
        x.nums = vec![100, 0, -1];
        let body = format_body(&InputHints::default(), &x, None, None);
        assert!(body.contains("strings: Selh | Bastok"));
        assert!(body.contains("nums: 100, 0, -1"));
    }

    #[test]
    fn body_shows_cursor_and_hint_when_in_dialog_mode() {
        let body = format_body(&InputHints::default(), &d(), Some(2), None);
        assert!(body.contains("→ choice = 2"), "got: {body}");
        assert!(body.contains("Enter send"));
    }

    #[test]
    fn message_body_is_speech_plus_advance_hint() {
        let mut x = d();
        x.prompt = Some("Good luck, citizen.".into());
        let body = format_body(&InputHints::default(), &x, None, None);
        assert!(body.starts_with("Good luck, citizen."), "got: {body}");
        assert!(body.contains("Enter to continue"));
    }

    /// An auto-prompt (unverified lead: reference) frame (the `7F 34/35/36 NN` code) dismisses itself
    /// on the session's clock, so the box shows no ▼ prompt of its own.
    #[test]
    fn auto_advance_body_shows_no_advance_hint() {
        let mut x = d();
        x.prompt = Some("The year is 1156.".into());
        x.auto_advance = Some(5);
        let body = format_body(&InputHints::default(), &x, None, None);
        assert_eq!(body, "The year is 1156.");
        assert!(!body.contains("Enter to continue"));
    }

    #[test]
    fn menu_body_is_prompt_only_options_render_as_rows() {
        let mut x = d();
        x.prompt = Some("What do you want?".into());
        x.choices = vec!["Cast Signet".into(), "Set home point".into()];
        let body = format_body(&InputHints::default(), &x, Some(0), None);
        assert_eq!(body, "What do you want?");
        assert!(!body.contains("Cast Signet"));
    }

    #[test]
    fn text_entry_body_shows_prompt_typed_line_and_caret() {
        let mut x = d();
        x.text_entry = true;
        x.prompt = Some("Who will you send it to?".into());
        let body = format_body(&InputHints::default(), &x, Some(0), Some("Selh"));
        assert!(body.starts_with("Who will you send it to?"), "got: {body}");
        assert!(body.contains("Selh_"), "got: {body}");
        assert!(body.contains("Enter send · Esc cancel"));
        // Choice-cursor hint must not leak into the text-entry frame.
        assert!(!body.contains("→ choice"));
    }

    #[test]
    fn text_entry_body_defaults_prompt_and_empty_line() {
        let mut x = d();
        x.text_entry = true;
        let body = format_body(&InputHints::default(), &x, None, None);
        assert!(body.starts_with("Enter a name."), "got: {body}");
        assert!(body.contains("\n\n_\n"), "got: {body}");
    }

    // Headless draw-level proof for event 503 (Southern San d'Oria new-character
    // CS): feed the render systems the session's REAL recorded frames and assert
    // the panel nodes actually flip visible with the right text — a drawn box,
    // not just an emitted event. Frames are the post-PT-fix decodes of
    // ROM/25/39.DAT entries 7668+, recorded against local LSB.
    mod event503_draw {
        use super::*;
        use crate::hud::menu_list::{probe, MenuListSlot};
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render_ui::input_mode::{DialogCursor, InputMode};

        /// Event 503's first narration frame (ROM/25/39.DAT entry 7668), as the
        /// session emits it: speakerless line carries a blank header, no choices.
        fn narration_frame() -> DialogState {
            let mut x = d();
            x.event_id = (6u32 << 16) | 503;
            x.npc_id = 6;
            x.npc_name = Some(String::new());
            x.act_index = 1024;
            x.event_para = 503;
            x.prompt = Some(
                "The fortress city of San d'Oria lies to the\nnorth on the great continent of Quon. The\nbeating heart of an ancient kingdom, it is\nhome to a thousand legends past."
                    .to_string(),
            );
            x
        }

        /// Event 503's second choice menu (G4a), exact recorded strings.
        fn g4a_menu_frame() -> DialogState {
            let mut x = narration_frame();
            x.prompt = Some("What would you like to hear about?".into());
            x.choices = vec![
                "Helping people.".into(),
                "Hunting monsters.".into(),
                "Making easy money.".into(),
                "Working for my country.".into(),
            ];
            x
        }

        /// Bare world with the panel spawned hidden, as `add_hud_spawners` leaves it.
        fn app_with_panel() -> App {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .init_resource::<SceneState>()
                .insert_resource(InputMode::default());
            probe::add_draw(&mut app);
            app.world_mut().run_system_once(spawn_dialog_panel).unwrap();
            app
        }

        /// The two systems that own the panel's visible state; in the live app
        /// they run after `dialog_mode_sync_system` has already flipped World→Dialog.
        fn run_draw(app: &mut App) {
            app.world_mut()
                .run_system_once(update_dialog_panel_system)
                .unwrap();
            app.world_mut()
                .run_system_once(update_dialog_options_system)
                .unwrap();
            app.update();
        }

        fn panel_display(world: &mut World) -> Display {
            world
                .query_filtered::<&Node, With<DialogPanel>>()
                .iter(world)
                .next()
                .expect("panel root spawned")
                .display
        }

        fn header_text(world: &mut World) -> String {
            world
                .query_filtered::<&Text, (With<DialogHeader>, Without<DialogBody>)>()
                .iter(world)
                .next()
                .expect("header spawned")
                .0
                .clone()
        }

        fn body_text(world: &mut World) -> String {
            world
                .query_filtered::<&TintedText, (With<DialogBody>, Without<DialogHeader>)>()
                .iter(world)
                .next()
                .expect("body spawned")
                .0
                .clone()
        }

        fn option_list(world: &mut World) -> Entity {
            world
                .query_filtered::<Entity, With<DialogOptionList>>()
                .iter(world)
                .next()
                .expect("option list spawned")
        }

        fn shown_rows(world: &mut World) -> Vec<probe::Shown> {
            let list = option_list(world);
            probe::shown(world, list)
        }

        fn row_labels(world: &mut World) -> Vec<String> {
            shown_rows(world).into_iter().map(|row| row.label).collect()
        }

        fn row_choices(world: &mut World) -> Vec<u32> {
            shown_rows(world)
                .into_iter()
                .map(|row| {
                    world
                        .get::<DialogChoiceButton>(row.entity)
                        .expect("row answers a choice")
                        .choice
                })
                .collect()
        }

        /// With the Mog House menu plugin omitted, the root frame's rows show
        /// in this panel and each answers its own choice. With the plugin the
        /// panel leaves the frame to it.
        #[test]
        fn the_mog_menu_rows_answer_without_the_mog_house_plugin() {
            let rows = ["Storage", "Delivery Box", "Change Jobs", "Remodel"];
            let mog_root = || {
                let mut x = d();
                x.npc_id = kuluu_snapshot::MOG_MENU_NPC_ID;
                x.prompt = Some(kuluu_snapshot::MOG_MENU_ROOT_PROMPT.into());
                x.choices = rows.map(String::from).into();
                x
            };
            let show = |owned: bool| {
                let mut app = app_with_panel();
                if owned {
                    app.init_resource::<MogHouseMenuOwned>();
                }
                app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(mog_root());
                app.insert_resource(InputMode::Dialog(DialogCursor::default()));
                run_draw(&mut app);
                app
            };

            let mut app = show(false);
            let world = app.world_mut();
            assert_eq!(panel_display(world), Display::Flex);
            assert_eq!(row_labels(world), rows);
            assert_eq!(row_choices(world), [0, 1, 2, 3]);

            let mut app = show(true);
            assert_eq!(panel_display(app.world_mut()), Display::None);
        }

        /// The header compares its raw name with the folded text, so it writes
        /// the name on every run. That write must not lay the header out again.
        #[test]
        fn an_unchanged_folded_speaker_name_is_one_header_change() {
            #[derive(Resource, Default)]
            struct Changes(usize);
            fn count(
                mut changes: ResMut<Changes>,
                headers: Query<(), (Changed<Text>, With<DialogHeader>)>,
            ) {
                changes.0 += headers.iter().count();
            }
            let mut app = app_with_panel();
            app.add_plugins(kuluu_render_ui::ui_font::GameTextFoldPlugin)
                .init_resource::<Changes>()
                .add_systems(Update, update_dialog_panel_system)
                .add_systems(Last, count);
            app.insert_resource(InputMode::Dialog(DialogCursor::default()));
            let mut frame = narration_frame();
            frame.npc_name = Some("Kupo\u{FF01}".into());
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(frame);
            app.update();
            assert_eq!(header_text(app.world_mut()), "Kupo!");
            app.world_mut().resource_mut::<Changes>().0 = 0;
            for _ in 0..2 {
                app.world_mut().resource_mut::<SceneState>().set_changed();
                app.update();
            }
            assert_eq!(app.world().resource::<Changes>().0, 0);
            assert_eq!(header_text(app.world_mut()), "Kupo!");
        }

        #[test]
        fn panel_spawns_hidden_and_stays_there_without_a_frame() {
            let mut app = app_with_panel();
            run_draw(&mut app);
            assert_eq!(panel_display(app.world_mut()), Display::None);
            assert!(shown_rows(app.world_mut()).is_empty());
        }

        #[test]
        fn event_map_hides_the_centred_frame_until_dismissed() {
            let mut app = app_with_panel();
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(narration_frame());
            let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
            stack.push(kuluu_render_ui::input_mode::MenuKind::Map);
            app.insert_resource(InputMode::Menu(stack));
            let mut map = crate::hud::map_screen::MapScreenState::default();
            map.enter_event_view();
            app.insert_resource(map);
            run_draw(&mut app);
            assert_eq!(panel_display(app.world_mut()), Display::None);
            app.insert_resource(InputMode::World);
            run_draw(&mut app);
            assert_eq!(panel_display(app.world_mut()), Display::Flex);
        }

        #[test]
        fn event503_narration_frame_draws_the_panel() {
            let mut app = app_with_panel();
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.dialog = Some(narration_frame());
            }
            app.world_mut()
                .insert_resource(InputMode::Dialog(DialogCursor {
                    cursor: 0,
                    entry: None,
                    ..Default::default()
                }));
            run_draw(&mut app);

            assert_eq!(
                panel_display(app.world_mut()),
                Display::Flex,
                "panel root must flip visible (same-frame: dialog_mode_sync_system already flipped the mode)"
            );
            assert_eq!(
                header_text(app.world_mut()),
                "",
                "narration header must be blank (speakerless, not the player's name)"
            );
            let want_body = format!(
                "The fortress city of San d'Oria lies to the\nnorth on the great continent of Quon. The\nbeating heart of an ancient kingdom, it is\nhome to a thousand legends past.\n\n{CONTINUE_MARKER} Enter to continue"
            );
            assert_eq!(body_text(app.world_mut()), want_body);
            assert!(
                shown_rows(app.world_mut()).is_empty(),
                "no choices: every pooled row stays hidden"
            );
        }

        #[test]
        fn event503_g4a_menu_draws_four_rows_with_cursor_on_first() {
            let mut app = app_with_panel();
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.dialog = Some(g4a_menu_frame());
            }
            app.world_mut()
                .insert_resource(InputMode::Dialog(DialogCursor {
                    cursor: 0,
                    entry: None,
                    ..Default::default()
                }));
            run_draw(&mut app);

            assert_eq!(panel_display(app.world_mut()), Display::Flex);
            assert_eq!(
                body_text(app.world_mut()),
                "What would you like to hear about?",
                "a menu's body is the prompt alone; options render as rows"
            );

            assert_eq!(
                row_labels(app.world_mut()),
                [
                    "Helping people.",
                    "Hunting monsters.",
                    "Making easy money.",
                    "Working for my country."
                ]
            );
            let rows = shown_rows(app.world_mut());
            assert_eq!(
                rows[0].color,
                theme::LIST_TEXT,
                "the choice menu keeps the cursor row's label colour"
            );
            assert!(
                rows[0].pointer,
                "the cursor row asks for the shared pointer"
            );
            for row in &rows[1..] {
                assert_eq!(row.color, theme::LIST_TEXT);
                assert!(!row.pointer);
            }
        }

        #[test]
        fn event503_menu_cursor_move_moves_the_shared_cursor() {
            let mut app = app_with_panel();
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.dialog = Some(g4a_menu_frame());
            }
            app.world_mut()
                .insert_resource(InputMode::Dialog(DialogCursor {
                    cursor: 0,
                    entry: None,
                    ..Default::default()
                }));
            run_draw(&mut app);

            let mut mode = app.world_mut().resource_mut::<InputMode>();
            if let InputMode::Dialog(c) = &mut *mode {
                c.cursor = 2;
            } else {
                panic!("expected Dialog mode");
            }
            run_draw(&mut app);

            let pointers: Vec<bool> = shown_rows(app.world_mut())
                .iter()
                .map(|row| row.pointer)
                .collect();
            assert_eq!(pointers, [false, false, true, false]);
        }

        /// The panel rows are the shared list rows: they sit in a `MenuList`
        /// and draw no box of their own.
        #[test]
        fn the_panel_options_are_shared_list_rows() {
            let mut app = app_with_panel();
            let world = app.world_mut();
            let rows = world
                .query_filtered::<(&MenuListSlot, &DialogChoiceButton), With<DialogPanelRow>>()
                .iter(world)
                .count();
            assert_eq!(rows, MAX_OPTION_ROWS as usize);
            let boxed = world
                .query_filtered::<&BackgroundColor, With<DialogPanelRow>>()
                .iter(world)
                .filter(|fill| fill.0 != Color::NONE)
                .count();
            assert_eq!(boxed, 0);
        }

        /// Choices that grid cells carry stay off the list, and each list row
        /// answers the choice it shows.
        #[test]
        fn rows_answer_the_choices_outside_the_grid() {
            use kuluu_snapshot::{DialogGrid, DialogGridCell};

            let mut app = app_with_panel();
            let mut frame = g4a_menu_frame();
            frame.grid = Some(DialogGrid {
                cols: 2,
                rows: 1,
                cells: vec![DialogGridCell {
                    choice: Some(1),
                    ..Default::default()
                }],
            });
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(frame);
            app.world_mut()
                .insert_resource(InputMode::Dialog(DialogCursor {
                    cursor: 2,
                    ..Default::default()
                }));
            run_draw(&mut app);

            assert_eq!(row_choices(app.world_mut()), [0, 2, 3]);
            assert_eq!(
                row_labels(app.world_mut()),
                [
                    "Helping people.",
                    "Making easy money.",
                    "Working for my country."
                ]
            );
            let pointers: Vec<bool> = shown_rows(app.world_mut())
                .iter()
                .map(|row| row.pointer)
                .collect();
            assert_eq!(pointers, [false, true, false]);
        }

        /// The centred panel draws an unavailable row muted unless the cursor
        /// is on it.
        #[test]
        fn an_unavailable_row_draws_muted_in_the_panel() {
            let mut app = app_with_panel();
            let mut frame = g4a_menu_frame();
            frame.choice_colors = vec![Vec::new(); frame.choices.len()];
            frame.choice_colors[2] = vec![kuluu_snapshot::ChoiceColorRun {
                start: 0,
                end: 1,
                code: kuluu_snapshot::CHOICE_RUN_UNAVAILABLE,
            }];
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(frame);
            app.world_mut()
                .insert_resource(InputMode::Dialog(DialogCursor::default()));
            run_draw(&mut app);
            let rows = shown_rows(app.world_mut());
            assert_eq!(rows[1].color, theme::LIST_TEXT);
            assert_eq!(rows[2].color, theme::DISABLED_LIST_TEXT);
        }

        /// Event 503's A6 HIDE_HUD is live through every narration beat (B1–B8)
        /// and the gate approach; the reference keeps (unverified lead) the event-message box drawable
        /// through it, so the panel root must survive `apply_hud_hidden` while a
        /// plain HUD root hides.
        #[test]
        fn cutscene_hud_hide_keeps_the_dialog_panel_visible() {
            use kuluu_render_ui::hud_hide::{apply_hud_hidden, HudHidden, HudHideStash};
            let mut app = app_with_panel();
            app.init_resource::<HudHidden>()
                .init_resource::<HudHideStash>();

            // Node requires Visibility (bevy_ui ui_node.rs #[require]), so the
            // panel root carries a default Inherited in any world — same as live.
            let panel = app
                .world_mut()
                .query_filtered::<Entity, With<DialogPanel>>()
                .iter(app.world())
                .next()
                .expect("panel root");
            assert!(app.world().get::<Visibility>(panel).is_some());
            let plain_root = app
                .world_mut()
                .spawn((Node::default(), Visibility::Inherited))
                .id();

            app.world_mut().resource_mut::<HudHidden>().cutscene = true;
            app.world_mut().run_system_once(apply_hud_hidden).unwrap();

            let panel_vis = *app
                .world()
                .get::<Visibility>(panel)
                .expect("panel root visibility");
            assert_eq!(
                panel_vis,
                Visibility::Inherited,
                "retail keeps the event-message box visible through HIDE_HUD"
            );
            let plain_vis = *app
                .world()
                .get::<Visibility>(plain_root)
                .expect("plain root visibility");
            assert_eq!(plain_vis, Visibility::Hidden, "plain HUD roots still hide");
        }

        #[test]
        fn closing_the_dialog_hides_the_panel_again() {
            let mut app = app_with_panel();
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.dialog = Some(g4a_menu_frame());
            }
            app.world_mut()
                .insert_resource(InputMode::Dialog(DialogCursor {
                    cursor: 0,
                    entry: None,
                    ..Default::default()
                }));
            run_draw(&mut app);
            assert_eq!(panel_display(app.world_mut()), Display::Flex);

            // EventEnded clears the dialog (state.rs AgentEvent::EventEnded arm).
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.dialog = None;
            run_draw(&mut app);

            assert_eq!(
                panel_display(app.world_mut()),
                Display::None,
                "panel must hide on close"
            );
            assert!(shown_rows(app.world_mut()).is_empty());
        }

        #[test]
        fn grid_draw_runs_with_disjoint_node_queries() {
            use kuluu_snapshot::{DialogGrid, DialogGridCell};

            let mut app = app_with_panel();
            app.world_mut().init_resource::<ItemDatRoot>();
            app.world_mut().init_resource::<ItemIconCache>();
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                let mut frame = d();
                frame.grid = Some(DialogGrid {
                    cols: 2,
                    rows: 1,
                    cells: vec![
                        DialogGridCell {
                            choice: Some(0),
                            item_no: Some(4096),
                            quantity: 3,
                            sent: false,
                        },
                        DialogGridCell::default(),
                    ],
                });
                state.snapshot.dialog = Some(frame);
            }
            // B0001: the box/frame/icon/label queries all take &mut Node, so the
            // system only initializes if their filters keep them disjoint.
            app.world_mut()
                .run_system_once(update_dialog_grid_system)
                .unwrap();

            let box_node = app
                .world_mut()
                .query_filtered::<&Node, With<DialogGridBox>>()
                .iter(app.world())
                .next()
                .expect("grid box spawned")
                .clone();
            assert_eq!(box_node.display, Display::Flex);
            let want_cols = 2.0;
            assert_eq!(
                box_node.width,
                pt(want_cols * CELL_PX + (want_cols - 1.0) * CELL_GAP_PX)
            );

            let mut counts: Vec<String> = app
                .world_mut()
                .query_filtered::<(&DialogGridLabel, &Text), ()>()
                .iter(app.world())
                .filter(|(l, _)| l.index < 2)
                .map(|(l, t)| format!("{}:{}", l.index, t.as_str()))
                .collect();
            counts.sort();
            assert_eq!(counts, vec!["0:3".to_string(), "1:".to_string()]);
        }
    }
}
