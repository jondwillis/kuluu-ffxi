use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::ui::{ComputedNode, Overflow, ScrollPosition};
use bevy::ui_widgets::{Activate, ControlOrientation, Scrollbar, ScrollbarThumb};

use kuluu_render::graphics_settings::{
    GraphicsSection, CONFIG_SECTIONS, DLSS_CONFIG_SECTIONS, GRAPHICS_SECTIONS,
};
use kuluu_render::{GraphicsField, GraphicsSettings, SettingField, SettingsReader, SettingsWriter};

use super::common::{
    hint, panel_node_capped, row, screen_root, spawn_breadcrumb, title, Crumb, DefaultFocusTarget,
    ScrollRegion, SCROLLBAR_THUMB_COLOR, SCROLLBAR_TRACK_COLOR,
};
use super::{GraphicsReturn, LauncherState, ServerInfo};

/// Compact metrics for the graphics list. [`LABEL_WIDTH`]/[`ROW_FONT_SIZE`] are
/// sized so the longest label ("Model Shadow Receiving") stays on one line -
/// wrapped labels were what made the list overflow the window.
const ROW_FONT_SIZE: f32 = 13.0;
const LABEL_WIDTH: f32 = 172.0;
const VALUE_WIDTH: f32 = 110.0;
const ROW_COLUMN_GAP: f32 = 6.0;
const LIST_ROW_GAP: f32 = 4.0;
/// Section titles sit between the 12px hint text and the row labels, in the
/// same cyan family as the panel title so a group reads as structure.
const SECTION_HEADER_FONT_SIZE: f32 = 14.0;
const SECTION_HEADER_COLOR: Color = Color::srgb(0.45, 0.85, 0.9);
const PANEL_WIDTH: f32 = 432.0;

/// Cap the panel at a fraction of the viewport so a tall settings list scrolls
/// inside it instead of spilling off the top and bottom of the window.
const PANEL_MAX_VH: f32 = 90.0;

/// Width of the scrollbar track/thumb reserved to the right of the list.
const SCROLLBAR_WIDTH: f32 = 6.0;
/// Shortest the thumb shrinks to on a long list, so it stays grabbable.
const SCROLLBAR_MIN_THUMB: f32 = 28.0;

/// The main DLSS on/off row, absent when this build cannot run DLSS.
const DLSS_ROW: SettingField = SettingField::Graphics(GraphicsField::Dlss);

#[derive(Component)]
pub(super) struct GraphicsRoot;

/// The `Overflow::scroll_y` region holding the settings rows; scrolled by
/// the shared [`ScrollRegion`] wheel system while the title/hint/footer stay
/// pinned.
#[derive(Component)]
pub(super) struct GraphicsScrollList;

/// The scrollbar track paired with [`GraphicsScrollList`]; hidden by
/// [`update_scrollbar_visibility`] when the list isn't overflowing.
#[derive(Component)]
pub(super) struct GraphicsScrollbar;

#[derive(Component)]
pub(super) struct GraphicsValueText(SettingField);

/// A field row gated behind the "Advanced" disclosure (the indented sky/light
/// sub-knobs). Toggled visible/hidden by [`redraw_advanced_visibility`].
#[derive(Component)]
pub(super) struct AdvancedRow;

/// The disclosure row's label text, swapped between `>` and `v`.
#[derive(Component, Default, Clone)]
pub(super) struct AdvancedToggleLabel;

/// Whether the Advanced sub-knobs are expanded. Persists across visits to the
/// Graphics screen; collapsed by default so the screen stays short.
#[derive(Resource, Default)]
pub(super) struct GraphicsAdvancedOpen(pub bool);

const ADVANCED_COLLAPSED: &str = "> Advanced - light tuning";
const ADVANCED_EXPANDED: &str = "v Advanced - light tuning";

/// A field row inside the "DLSS configuration" disclosure - the launcher's
/// counterpart of the in-game DLSS Config submenu. Same show/hide treatment as
/// [`AdvancedRow`], driven by [`redraw_dlss_visibility`]. The reset row rides the
/// disclosure like the field rows: marker + display toggle on the row node,
/// mirroring spawn_field_row (same layout as common::row(), plus the initial
/// collapsed state).
#[derive(Component)]
pub(super) struct DlssRow;

/// A top-level DLSS surface (the main "DLSS" on/off row and the "> DLSS configuration"
/// disclosure button) that vanishes entirely when this build can't run DLSS - distinct from
/// [`DlssRow`], which additionally collapses under the disclosure. The disclosure is the
/// launcher's face of the in-game DLSS Config submenu: Quality is the live knob, the rest
/// are inert RenoDX placeholders (permanently N/A). Driven by
/// [`redraw_dlss_visibility`] off `GraphicsSettings::dlss_supported`.
#[derive(Component)]
pub(super) struct DlssGated;

/// The DLSS disclosure row's label text, swapped between `>` and `v`.
#[derive(Component, Default, Clone)]
pub(super) struct DlssToggleLabel;

/// Whether the DLSS config rows are expanded. Persists across visits like
/// [`GraphicsAdvancedOpen`]; collapsed by default.
#[derive(Resource, Default)]
pub(super) struct GraphicsDlssOpen(pub bool);

const DLSS_COLLAPSED: &str = "> DLSS configuration";
const DLSS_EXPANDED: &str = "v DLSS configuration";

pub(super) fn spawn_ui(
    mut commands: Commands,
    settings: SettingsReader,
    server: Res<ServerInfo>,
    advanced: Res<GraphicsAdvancedOpen>,
    dlss_open: Res<GraphicsDlssOpen>,
    back: Option<Res<GraphicsReturn>>,
) {
    // Another screen's return keeps the player signed in; the server crumb
    // would leave that sign-in, so it is not drawn then.
    let from_elsewhere = back.is_some_and(|back| back.0.is_some());
    let open = advanced.0;
    let dlss_open = dlss_open.0;
    let focus_field = first_focusable_field(GRAPHICS_SECTIONS, &settings.graphics);
    commands
        .spawn((GraphicsRoot, screen_root()))
        .with_children(|root| {
            if !from_elsewhere {
                spawn_breadcrumb(root, &server, &[Crumb::Other("Graphics".to_string())]);
            }
            root.spawn(panel_node_capped(PANEL_WIDTH, Val::Vh(PANEL_MAX_VH)))
                .with_children(|panel| {
                    panel.spawn(title("Graphics"));
                    panel.spawn(hint(
                        "Tune the same quality settings as the in-game menu. \
                         Changes apply when you connect and are saved \
                         automatically. Scroll for more; Esc goes back.",
                    ));

                    panel
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Stretch,
                            column_gap: Val::Px(SCROLLBAR_WIDTH),
                            flex_grow: 1.0,
                            min_height: Val::Px(0.0),
                            ..default()
                        })
                        .with_children(|area| {
                            let list = area
                                .spawn((
                                    GraphicsScrollList,
                                    Node {
                                        flex_grow: 1.0,
                                        min_width: Val::Px(0.0),
                                        min_height: Val::Px(0.0),
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::Stretch,
                                        row_gap: Val::Px(LIST_ROW_GAP),
                                        overflow: Overflow::scroll_y(),
                                        ..default()
                                    },
                                    ScrollPosition::default(),
                                    ScrollRegion,
                                ))
                                .with_children(|list| {
                                    for section in GRAPHICS_SECTIONS {
                                        if !section_has_visible_row(section, &settings.graphics) {
                                            continue;
                                        }
                                        list.spawn(section_header(section.header));
                                        for &field in
                                            section.fields.iter().filter(|f| !f.is_advanced())
                                        {
                                            spawn_field_row(
                                                list,
                                                field,
                                                &settings,
                                                RowGroup::Main,
                                                open,
                                                dlss_open,
                                                Some(field) == focus_field,
                                            );
                                        }
                                    }

                                    list.spawn(row()).with_children(|r| {
                                        r.spawn_empty().apply_scene(bsn! {
                                            @FeathersButton {
                                                @variant: ButtonVariant::Normal,
                                                @caption: bsn! {
                                                    Text::new(if open {
                                                    ADVANCED_EXPANDED
                                                    } else {
                                                    ADVANCED_COLLAPSED
                                                    })
                                                    ThemedText
                                                    AdvancedToggleLabel
                                                },
                                            }
                                            Node { flex_grow: 1.0 }
                                            InheritableFont { font: {Handle::<Font>::default()} }
                                        })
                                        .observe(
                                            |_ev: On<Activate>,
                                             mut open: ResMut<GraphicsAdvancedOpen>| {
                                                open.0 = !open.0;
                                            },
                                        );
                                    });

                                    for &field in GRAPHICS_SECTIONS
                                        .iter()
                                        .flat_map(|s| s.fields.iter())
                                        .filter(|f| f.is_advanced())
                                    {
                                        spawn_field_row(
                                            list,
                                            field,
                                            &settings,
                                            RowGroup::Advanced,
                                            open,
                                            dlss_open,
                                            false,
                                        );
                                    }

                                    list.spawn((row(), DlssGated)).with_children(|r| {
                                        r.spawn_empty().apply_scene(bsn! {
                                            @FeathersButton {
                                                @variant: ButtonVariant::Normal,
                                                @caption: bsn! {
                                                    Text::new(if dlss_open {
                                                    DLSS_EXPANDED
                                                    } else {
                                                    DLSS_COLLAPSED
                                                    })
                                                    ThemedText
                                                    DlssToggleLabel
                                                },
                                            }
                                            Node { flex_grow: 1.0 }
                                            InheritableFont { font: {Handle::<Font>::default()} }
                                        })
                                        .observe(
                                            |_ev: On<Activate>,
                                             mut open: ResMut<GraphicsDlssOpen>| {
                                                open.0 = !open.0;
                                            },
                                        );
                                    });

                                    for &field in
                                        DLSS_CONFIG_SECTIONS.iter().flat_map(|s| s.fields.iter())
                                    {
                                        spawn_field_row(
                                            list,
                                            field,
                                            &settings,
                                            RowGroup::Dlss,
                                            open,
                                            dlss_open,
                                            false,
                                        );
                                    }

                                    list.spawn((
                                        Node {
                                            width: Val::Percent(100.0),
                                            flex_direction: FlexDirection::Row,
                                            flex_wrap: FlexWrap::Wrap,
                                            column_gap: Val::Px(8.0),
                                            row_gap: Val::Px(8.0),
                                            align_items: AlignItems::Center,
                                            display: if dlss_open {
                                                Display::Flex
                                            } else {
                                                Display::None
                                            },
                                            ..default()
                                        },
                                        DlssRow,
                                    ))
                                    .with_children(|r| {
                                        r.spawn_empty().apply_scene(bsn! {
                                            @FeathersButton {
                                                @variant: ButtonVariant::Normal,
                                                @caption: bsn! {
                                                    Text::new("Reset DLSS to defaults")
                                                    ThemedText
                                                },
                                            }
                                            Node { flex_grow: 1.0 }
                                            InheritableFont { font: {Handle::<Font>::default()} }
                                        })
                                        .observe(
                                            |_ev: On<Activate>,
                                             mut settings: ResMut<GraphicsSettings>| {
                                                settings.reset_dlss_config();
                                            },
                                        );
                                    });
                                })
                                .id();

                            area.spawn((
                                GraphicsScrollbar,
                                Scrollbar::new(
                                    list,
                                    ControlOrientation::Vertical,
                                    SCROLLBAR_MIN_THUMB,
                                ),
                                Node {
                                    width: Val::Px(SCROLLBAR_WIDTH),
                                    height: Val::Percent(100.0),
                                    flex_shrink: 0.0,
                                    overflow: Overflow::clip(),
                                    border_radius: BorderRadius::all(Val::Px(
                                        SCROLLBAR_WIDTH / 2.0,
                                    )),
                                    ..default()
                                },
                                BackgroundColor(SCROLLBAR_TRACK_COLOR),
                            ))
                            .with_children(|track| {
                                track.spawn((
                                    ScrollbarThumb {
                                        border_radius: BorderRadius::all(Val::Px(
                                            SCROLLBAR_WIDTH / 2.0,
                                        )),
                                        border: UiRect::DEFAULT,
                                    },
                                    Node {
                                        position_type: PositionType::Absolute,
                                        ..default()
                                    },
                                    BackgroundColor(SCROLLBAR_THUMB_COLOR),
                                ));
                            });
                        });

                    panel.spawn(row()).with_children(|r| {
                        r.spawn_empty()
                            .apply_scene(bsn! {
                                @FeathersButton {
                                    @variant: ButtonVariant::Normal,
                                    @caption: bsn! {
                                        Text::new("Reset to Minimum")
                                        ThemedText
                                    },
                                }
                                Node { flex_grow: 1.0 }
                                InheritableFont { font: {Handle::<Font>::default()} }
                            })
                            .observe(
                                |_ev: On<Activate>, mut settings: ResMut<GraphicsSettings>| {
                                    settings.reset_to_minimum();
                                },
                            );

                        r.spawn_empty()
                            .apply_scene(bsn! {
                                @FeathersButton {
                                    @variant: ButtonVariant::Primary,
                                    @caption: bsn! {
                                        Text::new("Back")
                                        ThemedText
                                    },
                                }
                                Node { flex_grow: 1.0 }
                                InheritableFont { font: {Handle::<Font>::default()} }
                            })
                            .observe(
                                |_ev: On<Activate>,
                                 mut back: ResMut<GraphicsReturn>,
                                 mut next: ResMut<NextState<LauncherState>>| {
                                    next.set(return_from(&mut back));
                                },
                            );
                    });
                });
        });
}

/// The screen the graphics screen leaves for, used up by leaving.
fn return_from(back: &mut GraphicsReturn) -> LauncherState {
    back.0.take().unwrap_or(LauncherState::ServerSelect)
}

/// Which disclosure a graphics row belongs to: Main rows are shown without a
/// disclosure, Advanced rows collapse under the light-tuning disclosure, Dlss
/// rows under the DLSS-configuration one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RowGroup {
    Main,
    Advanced,
    Dlss,
}

/// A section title above its rows. Styled like `hint` but brighter, so the
/// grouping reads without competing with the row labels.
fn section_header(text: &'static str) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: SECTION_HEADER_FONT_SIZE.into(),
            ..default()
        },
        TextColor(SECTION_HEADER_COLOR),
        ThemedText,
    )
}

/// A section contributes nothing to the main list when every row it owns is
/// hidden (an all-advanced section, or the DLSS row on a build without it).
fn section_has_visible_row(section: &GraphicsSection, settings: &GraphicsSettings) -> bool {
    section
        .fields
        .iter()
        .any(|f| main_row_visible(*f, settings))
}

fn main_row_visible(field: SettingField, settings: &GraphicsSettings) -> bool {
    !field.is_advanced() && (settings.dlss_supported || field != DLSS_ROW)
}

/// Where the pad's focus ring lands when the screen opens: the first stepper
/// the player can actually see, so a pad reaches the list without first
/// walking past the trailing buttons.
fn first_focusable_field(
    sections: &[GraphicsSection],
    settings: &GraphicsSettings,
) -> Option<SettingField> {
    sections
        .iter()
        .flat_map(|s| s.fields.iter())
        .copied()
        .find(|f| main_row_visible(*f, settings))
}

/// One settings row. The main "DLSS" on/off row and the whole DLSS-configuration
/// block are absent (not just N/A) when this build can't run DLSS - see
/// redraw_dlss_visibility.
/// A row whose graphics enhancement plugin is absent reads N/A and refuses steps.
fn spawn_field_row(
    panel: &mut ChildSpawnerCommands,
    field: SettingField,
    settings: &SettingsReader,
    group: RowGroup,
    advanced_open: bool,
    dlss_open: bool,
    default_focus: bool,
) {
    let value_color = crate::view_native::widgets::BODY_TEXT;
    let owners = settings.graphics.owners();
    let dlss_supported = settings.graphics.dlss_supported;
    let visible = match group {
        RowGroup::Main => !(field == DLSS_ROW && !dlss_supported),
        RowGroup::Advanced => advanced_open,
        RowGroup::Dlss => dlss_open && dlss_supported,
    };
    let mut row_cmd = panel.spawn(Node {
        width: Val::Percent(100.0),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: Val::Px(ROW_COLUMN_GAP),
        display: if visible {
            Display::Flex
        } else {
            Display::None
        },
        ..default()
    });
    match group {
        RowGroup::Main => {}
        RowGroup::Advanced => {
            row_cmd.insert(AdvancedRow);
        }
        RowGroup::Dlss => {
            row_cmd.insert(DlssRow);
        }
    }
    if field == DLSS_ROW {
        row_cmd.insert(DlssGated);
    }
    row_cmd.with_children(|rowc| {
        rowc.spawn((
            Node {
                width: Val::Px(LABEL_WIDTH),
                flex_shrink: 0.0,
                ..default()
            },
            Text::new(field.label().to_string()),
            TextFont {
                font_size: ROW_FONT_SIZE.into(),
                ..default()
            },
            ThemedText,
        ));

        let mut dec = rowc.spawn_empty();

        dec.apply_scene(bsn! {
            @FeathersButton {
                @caption: bsn! {
                    Text::new("<")
                    ThemedText
                },
            }
            Node { flex_grow: 1.0 }
            InheritableFont { font: {Handle::<Font>::default()} }
        });
        if default_focus {
            dec.insert(DefaultFocusTarget);
        }
        dec.observe(move |_ev: On<Activate>, mut settings: SettingsWriter| {
            settings.edit().cycle(owners, field, -1);
        });

        rowc.spawn((
            Node {
                width: Val::Px(VALUE_WIDTH),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Text::new(settings.value_label(field)),
            TextFont {
                font_size: ROW_FONT_SIZE.into(),
                ..default()
            },
            TextColor(value_color),
            GraphicsValueText(field),
            ThemedText,
        ));

        rowc.spawn_empty()
            .apply_scene(bsn! {
                @FeathersButton {
                    @caption: bsn! {
                        Text::new(">")
                        ThemedText
                    },
                }
                Node { flex_grow: 1.0 }
                InheritableFont { font: {Handle::<Font>::default()} }
            })
            .observe(move |_ev: On<Activate>, mut settings: SettingsWriter| {
                settings.edit().cycle(owners, field, 1);
            });
    });
}

pub(super) fn redraw_graphics_system(
    settings: SettingsReader,
    mut q: Query<(&GraphicsValueText, &mut Text)>,
) {
    if !settings.is_changed() {
        return;
    }
    for (cell, mut text) in q.iter_mut() {
        let want = settings.value_label(cell.0);
        if text.0 != want {
            text.0 = want;
        }
    }
}

/// Show/hide the Advanced sub-knob rows and flip the `>`/`v` disclosure label when
/// the user toggles the Advanced row.
pub(super) fn redraw_advanced_visibility(
    open: Res<GraphicsAdvancedOpen>,
    mut rows: Query<&mut Node, With<AdvancedRow>>,
    mut labels: Query<&mut Text, With<AdvancedToggleLabel>>,
) {
    if !open.is_changed() {
        return;
    }
    let display = if open.0 { Display::Flex } else { Display::None };
    for mut node in rows.iter_mut() {
        if node.display != display {
            node.display = display;
        }
    }
    let want = if open.0 {
        ADVANCED_EXPANDED
    } else {
        ADVANCED_COLLAPSED
    };
    for mut text in labels.iter_mut() {
        if text.0 != want {
            text.0 = want.to_string();
        }
    }
}

/// Show/hide the DLSS surfaces and flip the `>`/`v` disclosure label. Top-level
/// surfaces ([`DlssGated`: the main "DLSS" row + the "> DLSS configuration" disclosure)
/// vanish entirely when this build can't run DLSS (`dlss_supported` false - not built with
/// the feature, or no RTX/Vulkan/DLLs); the config sub-rows ([`DlssRow`]) additionally
/// collapse under the disclosure. Runs every frame (idempotent writes) so a late
/// `dlss_supported` flip from `update_dlss_availability_system` is picked up even if it lands
/// after this system in the frame. The markers are exclusive by construction (top-level
/// surface vs collapsible sub-row), so the mutual Without keeps the two queries provably
/// disjoint - Bevy rejects two &mut Node queries that could share an entity. The
/// disclosure label is updated even while hidden; it only matters while its row is
/// visible.
pub(super) fn redraw_dlss_visibility(
    settings: Res<GraphicsSettings>,
    open: Res<GraphicsDlssOpen>,
    mut gated: Query<&mut Node, (With<DlssGated>, Without<DlssRow>)>,
    mut rows: Query<&mut Node, (With<DlssRow>, Without<DlssGated>)>,
    mut labels: Query<&mut Text, With<DlssToggleLabel>>,
) {
    let supported = settings.dlss_supported;
    for mut node in gated.iter_mut() {
        let want = if supported {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    let sub_display = if supported && open.0 {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in rows.iter_mut() {
        if node.display != sub_display {
            node.display = sub_display;
        }
    }
    let want_label = if open.0 {
        DLSS_EXPANDED
    } else {
        DLSS_COLLAPSED
    };
    for mut text in labels.iter_mut() {
        if text.0 != want_label {
            text.0 = want_label.to_string();
        }
    }
}

/// Hide the scrollbar track when the list fits, so a full-height thumb never
/// sits there implying scroll on a list that has none.
pub(super) fn update_scrollbar_visibility(
    lists: Query<&ComputedNode, With<GraphicsScrollList>>,
    mut bars: Query<&mut Node, With<GraphicsScrollbar>>,
) {
    let Ok(list) = lists.single() else {
        return;
    };
    let want = if list.content_size.y > list.size.y + 0.5 {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in bars.iter_mut() {
        if node.display != want {
            node.display = want;
        }
    }
}

pub(super) fn spawn_config_ui(
    mut commands: Commands,
    settings: SettingsReader,
    server: Res<ServerInfo>,
) {
    let focus_field = first_focusable_field(CONFIG_SECTIONS, &settings.graphics);
    commands
        .spawn((GraphicsRoot, screen_root()))
        .with_children(|root| {
            spawn_breadcrumb(root, &server, &[Crumb::Other("Config".to_string())]);
            root.spawn(panel_node_capped(PANEL_WIDTH, Val::Vh(PANEL_MAX_VH)))
                .with_children(|panel| {
                    panel.spawn(title("Config"));
                    panel.spawn(hint(
                        "Interface preferences. Changes are saved automatically.",
                    ));
                    for section in CONFIG_SECTIONS {
                        panel.spawn(section_header(section.header));
                        for &field in section.fields {
                            spawn_field_row(
                                panel,
                                field,
                                &settings,
                                RowGroup::Main,
                                false,
                                false,
                                Some(field) == focus_field,
                            );
                        }
                    }
                    panel
                        .spawn_empty()
                        .apply_scene(bsn! {
                            @FeathersButton {
                                @variant: ButtonVariant::Primary,
                                @caption: bsn! {
                                    Text::new("Back")
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        })
                        .observe(
                            |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                                next.set(LauncherState::ServerSelect);
                            },
                        );
                });
        });
}

pub(super) fn despawn_ui(mut commands: Commands, q: Query<Entity, With<GraphicsRoot>>) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

pub(super) fn keyboard_input_system(
    mut events: MessageReader<KeyboardInput>,
    mut back: ResMut<GraphicsReturn>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if matches!(ev.logical_key, Key::Escape) {
            next.set(return_from(&mut back));
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_returns_to_the_opener_once() {
        let mut back = GraphicsReturn(Some(LauncherState::TitleMenu));
        assert_eq!(return_from(&mut back), LauncherState::TitleMenu);
        assert_eq!(return_from(&mut back), LauncherState::ServerSelect);
    }
}
