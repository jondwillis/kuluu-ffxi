//! The Quests > Vana'Bout objective detail pane and its removal prompt.
//!
//! The Quests owner describes the open objective in [`VanaboutDetailView`].
//! This plugin draws it while the owner's detail page or the Vana'Bout list is
//! the top menu level:
//! the objective title after a round mark, the indented description,
//! `Number Required : count/required`, the reward heading with the repeatable
//! flag, and the rewards. The last three stay at the window's foot while the
//! description clips above them. A down triangle after the last description
//! line's text marks a second page; the owner passes whichever page is shown, and the
//! triangle stays on both. The question stands in a second box under the pane,
//! with pill Yes and No answers
//! (docs/ui-check-fixed-pitch-surfaces-implement-084c-w336-20261225.json). The
//! reference shows two questions in turn: `Remove
//! objective?` with the cursor on Yes, then a hold prompt with the cursor on
//! No at the bottom of the screen. While its cursor is on Yes a gauge window
//! stands over it and fills while Yes stays pressed (see
//! docs/charts/quests-roe-hold-to-confirm.md,
//! docs/lock-bundle-ak76-paired-observations-w103-20261203.json and
//! docs/lock-bundle-ak76-paired-observations-20261204-w46.json).
//!
//! A Records of Eminence objective opens the same pane through
//! [`QuestsDetailOverlay`], with the `Set objective?`, `Remove objective?` or
//! `Receive rewards?` question (docs/roe-observations.json). Yes to the remove
//! question of an objective with progress asks a second one.
//!
//! The pane follows the reference's order and grouping. Layout is flexbox
//! with the shared spacing tokens; no reference pixel positions are used.

use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineHeight};

use super::menu_list::{self, MenuList, MenuListRow, WrappedQuestion};
use super::menu_navigation::{MenuPageId, MenuRoute};
use super::pixel_shape::{apex_triangle, spawn_shape};
use super::style::{self, space, text_size, theme, Length};
use super::typography::ProportionalFace;
use super::vanabout_list::{rgb8, row_mark, VanaboutRowClass, ROE_DOT_MARK, VANABOUT_PAGE};
use super::{chrome, item_screen::CoversCompassClock};
use crate::hud::window_effect::{WindowCut, WindowIdentity};
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

/// The detail page of the Quests route.
pub const VANABOUT_DETAIL_PAGE: MenuPageId = MenuPageId(5);

/// The first question (77.DAT entry 115).
pub const REMOVE_QUESTION: &str = "Remove objective?";
/// The question before a Records of Eminence objective is set.
pub const SET_QUESTION: &str = "Set objective?";
/// The second question before a Records of Eminence objective with progress is
/// removed, after Yes to [`REMOVE_QUESTION`].
pub const RESET_QUESTION: &str =
    "Your progress will be reset if you cancel this objective. Are you sure?";
/// The question before a completed objective's rewards are claimed.
pub const CLAIM_QUESTION: &str = "Receive rewards?";
/// The hold question (77.DAT entry 525).
pub const HOLD_QUESTION: &str =
    "Deselecting the objective will clear your progress. Select and hold Yes to proceed.";
/// 77.DAT entries 129, 131 and 132.
pub const REQUIRED_LABEL: &str = "Number Required";
pub const REWARDS_LABEL: &str = "Rewards:";
pub const NOT_REPEATABLE: &str = "(Not Repeatable)";

const PANE_WIDTH: Length = Length::points(366.0);
/// The reference line pitch of the pane's text.
const LINE_PITCH: f32 = 16.0;
const NOT_REPEATABLE_COLOR: Color = rgb8(255, 140, 190);
const GAUGE_WIDTH: Length = Length::points(120.0);
const GAUGE_HEIGHT: Length = Length::points(7.0);
const GAUGE_TRACK: Color = theme::CELL_EDGE;
const GAUGE_FILL: Color = rgb8(255, 130, 130);
/// Room for "100 %", so the window keeps its width as the number grows.
const GAUGE_NUMBER_WIDTH: Length = Length::points(44.0);
const DONE_COUNT: Color = rgb8(97, 224, 255);
/// The pane's insets give the reference's indents and line rows at 1280x720:
/// footer lines 20 and title mark 32 from the frame, description 38, title text
/// 48, and footer lines 20 apart
/// (docs/ui-check-fixed-pitch-surfaces-implement-084c-w336-20261225.json).
const FOOTER_INSET: Length = space::GUTTER.times(10.0);
const END_INSET: Length = space::GUTTER.times(5.0);
const TOP_INSET: Length = space::MARGIN.plus(space::GUTTER.times(2.0));
const BOTTOM_INSET: Length = space::GUTTER.times(5.0);
const LINE_GAP: Length = space::GUTTER.times(2.0);
/// Room between the title line and the description.
const TITLE_GAP: Length = space::MARGIN;
// The mark and the indents are offsets from [`FOOTER_INSET`].
const MARK_LEFT: Length = space::GUTTER.times(6.0);
const TITLE_INDENT: Length = space::GUTTER.times(14.0);
const DESCRIPTION_INDENT: Length = space::MARGIN.plus(space::GUTTER);
// The next-page triangle, sized and spaced as the reference draws it.
const NEXT_ARROW_WIDTH: f32 = 13.0;
const NEXT_ARROW_ROWS: u8 = 12;
const NEXT_ARROW_GAP: Length = space::GUTTER.times(4.0);
const NEXT_ARROW_BOTTOM: Length = space::GUTTER;

/// The row of Yes in the question box.
const YES_ROW: usize = 0;

/// The question over the Yes | No row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DetailQuestion {
    Set,
    #[default]
    Remove,
    /// The Vana'Bout hold question, drawn with its gauge.
    Hold,
    Claim,
    /// Removing a Records of Eminence objective discards its progress.
    Reset,
}

/// Where the objective stands, which sets the title colour.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DetailState {
    /// A white title: the record is not in the log, or the pane's colour for
    /// it has not been observed, as for Vana'Bout.
    #[default]
    Plain,
    InLog,
    /// In the log with its count reached, so the rewards can be claimed.
    Claimable,
    /// Completed and not repeatable: the title dims and the count reads as done.
    Done,
}

/// What the pane shows. `prompt` is false for a fixed Vana'Bout Domain row,
/// whose detail has no question or answers. `hold` is the filled part of the
/// hold gauge, from 0 to 1. `hold_bar` is false while a lock end has closed
/// the hold gauge and the dialog stays without it
/// (docs/charts/hud-hold-confirm-lock.md).
#[derive(Debug, Clone, PartialEq)]
pub struct VanaboutDetail {
    pub title: String,
    pub description: String,
    pub count: u32,
    pub required: u32,
    pub rewards: String,
    pub repeatable: bool,
    pub state: DetailState,
    /// The record has been completed at least once, which draws the small tan
    /// dot whatever the log state is.
    pub completed: bool,
    /// The record has a second description page, marked by the down triangle on
    /// either page.
    pub has_next_page: bool,
    pub prompt: bool,
    pub question: DetailQuestion,
    pub hold: f32,
    pub hold_bar: bool,
}

impl VanaboutDetail {
    pub fn question(&self) -> &'static str {
        match self.question {
            DetailQuestion::Set => SET_QUESTION,
            DetailQuestion::Remove => REMOVE_QUESTION,
            DetailQuestion::Hold => HOLD_QUESTION,
            DetailQuestion::Claim => CLAIM_QUESTION,
            DetailQuestion::Reset => RESET_QUESTION,
        }
    }

    fn count_text(&self) -> String {
        format!("{}/{}", self.count, self.required)
    }

    pub fn required_line(&self) -> String {
        format!("{REQUIRED_LABEL} :  {}", self.count_text())
    }
}

/// The open objective, or `None` while no detail is open.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct VanaboutDetailView(pub Option<VanaboutDetail>);

/// A detail that another Quests owner draws over its own pages: the prompt
/// level `prompt_page`, and `list_page` once the prompt has closed.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestsDetailOverlayView {
    pub detail: VanaboutDetail,
    pub prompt_page: MenuPageId,
    pub list_page: MenuPageId,
}

/// The open overlay detail, or `None`.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct QuestsDetailOverlay(pub Option<QuestsDetailOverlayView>);

/// Present while this plugin draws the detail page.
#[derive(Resource)]
pub struct VanaboutDetailPresentationAvailable;

#[derive(Component)]
struct Surface(DrawKey);

/// The Yes answer of the question box, which the removal owner reads for a
/// mouse hold.
#[derive(Component)]
pub struct VanaboutYesAnswer;

/// The filled part of the hold gauge, resized in place.
#[derive(Component)]
struct GaugeFill;

/// The number beside the hold gauge, rewritten in place.
#[derive(Component)]
struct GaugeNumber;

/// The down triangle of a description with a second page.
#[derive(Component)]
struct NextPageArrow;

/// The description's share of the detail window, which clips a long one.
#[derive(Component)]
struct DescriptionViewport;

#[derive(Clone, PartialEq)]
struct DrawKey {
    detail: VanaboutDetail,
    cursor: usize,
}

impl DrawKey {
    /// Whether `other` draws the same windows. The hold gauge is left out: a
    /// respawn on each frame of a hold would drop the pointer's hover on Yes.
    fn same_windows(&self, other: &Self) -> bool {
        let detail = VanaboutDetail {
            hold: self.detail.hold,
            ..other.detail.clone()
        };
        self.cursor == other.cursor && self.detail == detail
    }
}

pub struct VanaboutDetailPresentationPlugin;

impl Plugin for VanaboutDetailPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(VanaboutDetailPresentationAvailable)
            .init_resource::<VanaboutDetailView>()
            .init_resource::<QuestsDetailOverlay>()
            .add_systems(
                Update,
                update_surface
                    .before(chrome::apply_panel_chrome)
                    .before(menu_list::MenuListSet),
            );
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
    }
}

/// The top Quests page and its cursor.
fn open_level(mode: Option<&InputMode>) -> Option<(MenuPageId, usize)> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    let MenuKind::Provided { route, page } = level.kind else {
        return None;
    };
    (route == MenuRoute::Quests).then_some((page, level.cursor))
}

/// The answer cursor when `page` draws the detail: the prompt's cursor on
/// the prompt page, and none on the list page, where the detail stays drawn
/// after its prompt closes.
fn cursor_on(
    page: MenuPageId,
    cursor: usize,
    prompt: MenuPageId,
    list: MenuPageId,
) -> Option<usize> {
    match page {
        page if page == prompt => Some(cursor),
        page if page == list => Some(0),
        _ => None,
    }
}

fn update_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    view: Res<VanaboutDetailView>,
    overlay: Option<Res<QuestsDetailOverlay>>,
    surfaces: Query<(Entity, &Surface)>,
    mut fills: Query<&mut Node, With<GaugeFill>>,
    mut numbers: Query<&mut Text, With<GaugeNumber>>,
) {
    let open = open_level(mode.as_deref());
    let vanabout = open
        .and_then(|(page, cursor)| cursor_on(page, cursor, VANABOUT_DETAIL_PAGE, VANABOUT_PAGE))
        .zip(view.0.clone());
    let overlaid = || {
        let (page, cursor) = open?;
        let view = overlay.as_deref()?.0.clone()?;
        cursor_on(page, cursor, view.prompt_page, view.list_page).zip(Some(view.detail))
    };
    let want = vanabout
        .or_else(overlaid)
        .map(|(cursor, detail)| DrawKey { detail, cursor });
    let Some(key) = want else {
        // A claim's Yes cuts from the detail to the list beneath it; only the
        // question plays its close effect
        // (docs/stage45-reference-readings-implement-d433-w272-20261227.json).
        let claimed = open.is_some()
            && surfaces.iter().any(|(_, surface)| {
                surface.0.detail.prompt && surface.0.detail.question == DetailQuestion::Claim
            });
        if claimed {
            commands.spawn((
                kuluu_render_core::components::InGameEntity,
                WindowCut(detail_identity()),
            ));
        }
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    if surfaces
        .iter()
        .any(|(_, surface)| surface.0.same_windows(&key))
    {
        let width = gauge_width(key.detail.hold);
        for mut node in &mut fills {
            if node.width != width {
                node.width = width;
            }
        }
        for mut number in &mut numbers {
            number.set_if_neq(Text::new(gauge_number(key.detail.hold)));
        }
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    spawn_surface(&mut commands, key);
}

fn detail_identity() -> WindowIdentity {
    WindowIdentity::new("quests-detail")
}

fn line(text: impl Into<String>, colour: Color) -> impl Bundle {
    (
        Text::new(text),
        style::text_font(text_size::BODY),
        ProportionalFace,
        LetterSpacing::Px(text_size::LIST_ROW_TRACKING_PX),
        LineHeight::RelativeToFont(LINE_PITCH / text_size::BODY.pt()),
        style::text_outline(),
        TextColor(colour),
    )
}

fn spawn_surface(commands: &mut Commands, key: DrawKey) {
    let detail = key.detail.clone();
    let cursor = key.cursor;
    let at_bottom = asks_at_bottom(&detail);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Surface(key),
            CoversCompassClock,
            Node {
                position_type: PositionType::Absolute,
                left: space::MARGIN.val(),
                top: space::BELOW_TOP_ROW.val(),
                bottom: if at_bottom {
                    space::MARGIN.val()
                } else {
                    Val::Auto
                },
                width: PANE_WIDTH.val(),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                row_gap: space::GUTTER.val(),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|surface| {
            spawn_detail_window(surface, &detail);
            if !detail.prompt {
                return;
            }
            surface
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexStart,
                    margin: UiRect::top(if at_bottom { Val::Auto } else { Val::ZERO }),
                    ..default()
                })
                .with_children(|question| {
                    if gauge_open(&detail, cursor) {
                        spawn_gauge_window(question, detail.hold);
                    }
                    spawn_question(question, &detail, cursor);
                });
        });
}

/// Whether the question stands at the bottom of the screen. The reference puts
/// the second question of a removal there and every other one under the detail.
fn asks_at_bottom(detail: &VanaboutDetail) -> bool {
    detail.prompt
        && matches!(
            detail.question,
            DetailQuestion::Reset | DetailQuestion::Hold
        )
}

/// Whether the hold gauge has its window: only while the cursor is on Yes.
fn gauge_open(detail: &VanaboutDetail, cursor: usize) -> bool {
    detail.question == DetailQuestion::Hold && detail.hold_bar && cursor == YES_ROW
}

fn spawn_detail_window(surface: &mut ChildSpawnerCommands, detail: &VanaboutDetail) {
    let (mut node, background, border) = chrome::menu_frame();
    node.width = Val::Percent(100.0);
    node.height = space::LIST_PANE_HEIGHT.val();
    node.flex_direction = FlexDirection::Column;
    node.row_gap = LINE_GAP.val();
    node.padding = UiRect {
        left: FOOTER_INSET.val(),
        right: END_INSET.val(),
        top: TOP_INSET.val(),
        bottom: BOTTOM_INSET.val(),
    };
    surface
        .spawn((detail_identity(), node, background, border))
        .with_children(|pane| {
            spawn_title(pane, detail);
            pane.spawn((
                DescriptionViewport,
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    min_height: Val::ZERO,
                    padding: UiRect::left(DESCRIPTION_INDENT.val()),
                    overflow: Overflow::clip_y(),
                    ..default()
                },
            ))
            .with_children(|viewport| {
                if !detail.description.is_empty() {
                    spawn_description(viewport, detail);
                }
            });
            if detail.state == DetailState::Done {
                pane.spawn(line(format!("{REQUIRED_LABEL} :  "), theme::TEXT))
                    .with_child((
                        TextSpan::new(detail.count_text()),
                        style::text_font(text_size::BODY),
                        ProportionalFace,
                        TextColor(DONE_COUNT),
                    ));
            } else {
                pane.spawn(line(detail.required_line(), theme::TEXT));
            }
            pane.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                ..default()
            })
            .with_children(|heading| {
                heading.spawn(line(REWARDS_LABEL, theme::TEXT));
                if !detail.repeatable {
                    heading.spawn(line(NOT_REPEATABLE, NOT_REPEATABLE_COLOR));
                }
            });
            pane.spawn(line(detail.rewards.clone(), theme::TEXT));
        });
}

/// The description. With a second page, its last line shares a row with the
/// next-page triangle, so the triangle follows that line's text.
fn spawn_description(viewport: &mut ChildSpawnerCommands, detail: &VanaboutDetail) {
    viewport
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|block| {
            if !detail.has_next_page {
                block.spawn(line(detail.description.clone(), theme::TEXT));
                return;
            }
            let text = detail.description.trim_end();
            let (head, last) = match text.rsplit_once('\n') {
                Some((head, last)) => (Some(head), last),
                None => (None, text),
            };
            if let Some(head) = head {
                block.spawn(line(head.to_owned(), theme::TEXT));
            }
            block
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexEnd,
                    column_gap: NEXT_ARROW_GAP.val(),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn(line(last.to_owned(), theme::TEXT));
                    spawn_next_page_arrow(row);
                });
        });
}

fn spawn_next_page_arrow(row: &mut ChildSpawnerCommands) {
    row.spawn((
        NextPageArrow,
        Node {
            flex_shrink: 0.0,
            margin: UiRect::bottom(NEXT_ARROW_BOTTOM.val()),
            ..default()
        },
    ))
    .with_children(|slot| {
        spawn_shape(
            slot,
            NEXT_ARROW_WIDTH,
            f32::from(NEXT_ARROW_ROWS),
            &apex_triangle(NEXT_ARROW_WIDTH, NEXT_ARROW_ROWS, false),
            theme::TEXT,
        );
    });
}

/// The title line: the round objective mark, then the title.
fn spawn_title(pane: &mut ChildSpawnerCommands, detail: &VanaboutDetail) {
    let class = match detail.state {
        DetailState::Plain | DetailState::InLog => VanaboutRowClass::InLog,
        DetailState::Claimable => VanaboutRowClass::Completable,
        DetailState::Done => VanaboutRowClass::Done,
    };
    let look = class.look();
    // Claimable and Done are Records of Eminence states; a Vana'Bout detail is
    // Plain and never completed, so it keeps its class mark.
    let dot =
        detail.completed || matches!(detail.state, DetailState::Claimable | DetailState::Done);
    let (orb_size, orb) = if dot {
        ROE_DOT_MARK
    } else {
        (look.orb_size, look.orb)
    };
    let colour = match detail.state {
        DetailState::Plain => theme::DETAIL_TITLE,
        DetailState::InLog => theme::DETAIL_TITLE_IN_LOG,
        DetailState::Claimable | DetailState::Done => look.text,
    };
    pane.spawn(Node {
        flex_shrink: 0.0,
        margin: UiRect::bottom(TITLE_GAP.plus(LINE_GAP.times(-1.0)).val()),
        padding: UiRect::left(TITLE_INDENT.val()),
        ..default()
    })
    .with_children(|row| {
        row.spawn(row_mark(
            MARK_LEFT,
            Length::points(LINE_PITCH),
            orb_size,
            orb,
        ));
        row.spawn(line(detail.title.clone(), colour));
    });
}

/// The question box: the shared list window with its question over pill
/// answers.
fn spawn_question(surface: &mut ChildSpawnerCommands, detail: &VanaboutDetail, cursor: usize) {
    let (mut list, mut node, background, border) = menu_list::frame();
    menu_list::present_unspawned(
        &mut node,
        &mut list,
        Some(MenuList {
            question: Some(detail.question().to_owned()),
            rows: vec![MenuListRow::pill("Yes"), MenuListRow::pill("No")],
            cursor: Some(cursor),
            focused: true,
        }),
    );
    menu_list::shape_question_box(&mut node);
    surface
        .spawn((
            WindowIdentity::new("quests-detail-question"),
            list,
            node,
            background,
            border,
            WrappedQuestion,
        ))
        .with_children(|window| {
            menu_list::spawn_slots(window, 2, |row, slot| {
                if slot == YES_ROW {
                    row.insert(VanaboutYesAnswer);
                }
            });
        });
}

fn gauge_width(fraction: f32) -> Val {
    Val::Percent(fraction.clamp(0.0, 1.0) * 100.0)
}

fn gauge_number(fraction: f32) -> String {
    format!("{} %", (fraction.clamp(0.0, 1.0) * 100.0) as u8)
}

/// The window over the hold question: the gauge and its number.
fn spawn_gauge_window(question: &mut ChildSpawnerCommands, fraction: f32) {
    let (mut node, background, border) = chrome::menu_frame();
    node.flex_direction = FlexDirection::Row;
    node.align_items = AlignItems::Center;
    node.column_gap = space::MARGIN.val();
    node.padding = UiRect::axes(space::MARGIN.val(), space::GUTTER.val());
    question
        .spawn((node, background, border))
        .with_children(|window| {
            spawn_gauge(window, fraction);
            window.spawn((
                GaugeNumber,
                line(gauge_number(fraction), theme::TEXT),
                TextLayout::justify(Justify::Right),
                Node {
                    width: GAUGE_NUMBER_WIDTH.val(),
                    ..default()
                },
            ));
        });
}

fn spawn_gauge(pane: &mut ChildSpawnerCommands, fraction: f32) {
    pane.spawn((
        Node {
            width: GAUGE_WIDTH.val(),
            height: GAUGE_HEIGHT.val(),
            align_self: AlignSelf::Center,
            ..default()
        },
        BackgroundColor(GAUGE_TRACK),
    ))
    .with_children(|track| {
        track.spawn((
            GaugeFill,
            Node {
                width: gauge_width(fraction),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(GAUGE_FILL),
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;

    fn sample(hold: bool) -> VanaboutDetail {
        VanaboutDetail {
            title: "Here We Go Again (VB)".into(),
            description: "Special Reward: 30 plaudits.".into(),
            count: 2,
            required: 1,
            rewards: "1000 Spa. 5000 EXP".into(),
            state: DetailState::Plain,
            completed: false,
            repeatable: false,
            has_next_page: false,
            prompt: true,
            question: if hold {
                DetailQuestion::Hold
            } else {
                DetailQuestion::Remove
            },
            hold: 0.0,
            hold_bar: true,
        }
    }

    #[test]
    fn the_lines_follow_the_reference_wording() {
        let detail = sample(false);
        assert_eq!(detail.required_line(), "Number Required :  2/1");
        assert_eq!(detail.question(), "Remove objective?");
        assert!(sample(true).question().ends_with("hold Yes to proceed."));
    }

    fn answer_box(app: &mut App) -> Option<menu_list::MenuList> {
        app.world_mut()
            .query::<&menu_list::MenuList>()
            .iter(app.world())
            .next()
            .cloned()
    }

    #[test]
    fn the_question_stands_in_its_own_box_with_pill_answers() {
        let mut app = app(VANABOUT_DETAIL_PAGE, 1);
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(false));
        app.update();
        let list = answer_box(&mut app).expect("the question box");
        assert_eq!(list.question.as_deref(), Some(REMOVE_QUESTION));
        assert_eq!(list.cursor, Some(1));
        assert!(list.rows.iter().all(|row| row.pill));
        let labels: Vec<_> = list.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Yes", "No"]);
        let world = app.world_mut();
        let boxed = world
            .query_filtered::<Entity, With<menu_list::MenuList>>()
            .single(world)
            .unwrap();
        let surface = world
            .query_filtered::<Entity, With<Surface>>()
            .single(world)
            .unwrap();
        let children = world.get::<Children>(surface).unwrap();
        assert_eq!(
            children.len(),
            2,
            "the detail window, then the question box"
        );
        assert_eq!(world.get::<ChildOf>(boxed).unwrap().parent(), children[1]);
    }

    #[test]
    fn the_reward_lines_stay_below_the_scrolling_description() {
        let mut app = app(VANABOUT_DETAIL_PAGE, 0);
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(false));
        app.update();
        let world = app.world_mut();
        let surface = world
            .query_filtered::<Entity, With<Surface>>()
            .single(world)
            .unwrap();
        let pane = world.get::<Children>(surface).unwrap()[0];
        assert_eq!(
            world.get::<Node>(pane).unwrap().height,
            space::LIST_PANE_HEIGHT.val()
        );
        let viewport = world
            .query_filtered::<Entity, With<DescriptionViewport>>()
            .single(world)
            .unwrap();
        let node = world.get::<Node>(viewport).unwrap();
        assert_eq!((node.flex_grow, node.overflow.y), (1.0, OverflowAxis::Clip));
        let order: Vec<Entity> = world.get::<Children>(pane).unwrap().iter().collect();
        let at = order.iter().position(|e| *e == viewport).unwrap();
        assert_eq!(
            order.len() - at - 1,
            3,
            "required, rewards heading, rewards"
        );
        let texts: Vec<String> = world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect();
        for want in [REWARDS_LABEL, NOT_REPEATABLE, "1000 Spa. 5000 EXP"] {
            assert!(texts.iter().any(|text| text == want), "{want}");
        }
    }

    #[test]
    fn the_title_takes_a_round_mark_and_the_lines_their_indents() {
        let mut app = app(VANABOUT_DETAIL_PAGE, 0);
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(false));
        app.update();
        let world = app.world_mut();
        let surface = world
            .query_filtered::<Entity, With<Surface>>()
            .single(world)
            .unwrap();
        let pane = world.get::<Children>(surface).unwrap()[0];
        let node = world.get::<Node>(pane).unwrap();
        assert_eq!(
            node.padding,
            UiRect {
                left: FOOTER_INSET.val(),
                right: END_INSET.val(),
                top: TOP_INSET.val(),
                bottom: BOTTOM_INSET.val(),
            }
        );
        assert_eq!(node.row_gap, LINE_GAP.val());

        let title_row = world.get::<Children>(pane).unwrap()[0];
        assert_eq!(
            world.get::<Node>(title_row).unwrap().padding.left,
            TITLE_INDENT.val()
        );
        let parts = world.get::<Children>(title_row).unwrap();
        let (mark, title) = (parts[0], parts[1]);
        let mark = world.get::<Node>(mark).unwrap();
        assert_eq!(mark.position_type, PositionType::Absolute);
        assert_eq!(mark.left, MARK_LEFT.val());
        assert_eq!(mark.border_radius, BorderRadius::all(Val::Percent(50.0)));
        assert_eq!(world.get::<Text>(title).unwrap().0, sample(false).title);

        let viewport = world
            .query_filtered::<&Node, With<DescriptionViewport>>()
            .single(world)
            .unwrap();
        assert_eq!(viewport.padding.left, DESCRIPTION_INDENT.val());
        assert!(world
            .query::<&Text>()
            .iter(world)
            .any(|text| text.0 == "Number Required :  2/1"));
    }

    /// The reference detail title is white outside the log and mint green in
    /// it, where the list rows keep their own inks
    /// (docs/question-roe-stage4-kuluu-check-implement-084c-w448-20261225.json).
    /// Each channel of the title ink is within the 0.9 tolerance of it.
    #[test]
    fn the_detail_title_takes_the_reference_inks() {
        for (state, reference) in [
            (DetailState::Plain, [255.0, 255.0, 255.0]),
            (DetailState::InLog, [208.0, 255.0, 212.0]),
            (DetailState::Claimable, [255.0, 255.0, 184.0]),
        ] {
            let mut app = app(VANABOUT_DETAIL_PAGE, 0);
            let mut detail = sample(false);
            detail.state = state;
            app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(detail);
            app.update();
            let world = app.world_mut();
            let surface = world
                .query_filtered::<Entity, With<Surface>>()
                .single(world)
                .unwrap();
            let pane = world.get::<Children>(surface).unwrap()[0];
            let title_row = world.get::<Children>(pane).unwrap()[0];
            let title = world.get::<Children>(title_row).unwrap()[1];
            let ink = world.get::<TextColor>(title).unwrap().0.to_srgba();
            for (channel, want) in [ink.red, ink.green, ink.blue].into_iter().zip(reference) {
                let ratio = channel * 255.0 / want;
                assert!((0.9..=1.1).contains(&ratio), "{state:?} {ratio}");
            }
        }
    }

    /// The title colour follows the log state and the mark size follows
    /// completion: a large mark until the record has been completed once or can
    /// be claimed, the one small tan dot after
    /// (docs/ui-open-questions-reference-implement-084c-w443-20261225.json,
    /// docs/roe-raise-reset-stage6-kuluu-check-implement-084c-w472-20261225.json).
    #[test]
    fn the_title_colour_follows_the_log_and_the_mark_size_follows_completion() {
        let in_log = VanaboutRowClass::InLog.look();
        let claimable = VanaboutRowClass::Completable.look();
        let done = VanaboutRowClass::Done.look();
        let large = (in_log.orb_size, in_log.orb);
        let small = (done.orb_size, theme::ROE_DOT);
        for (state, completed, colour, mark_look) in [
            (DetailState::Plain, false, theme::DETAIL_TITLE, large),
            (DetailState::Plain, true, theme::DETAIL_TITLE, small),
            (DetailState::InLog, false, theme::DETAIL_TITLE_IN_LOG, large),
            (DetailState::InLog, true, theme::DETAIL_TITLE_IN_LOG, small),
            (DetailState::Claimable, false, claimable.text, small),
            (DetailState::Claimable, true, claimable.text, small),
            (DetailState::Done, true, done.text, small),
        ] {
            let mut app = app(VANABOUT_DETAIL_PAGE, 0);
            let mut detail = sample(false);
            detail.state = state;
            detail.completed = completed;
            app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(detail);
            app.update();
            let world = app.world_mut();
            let surface = world
                .query_filtered::<Entity, With<Surface>>()
                .single(world)
                .unwrap();
            let pane = world.get::<Children>(surface).unwrap()[0];
            let title_row = world.get::<Children>(pane).unwrap()[0];
            let parts = world.get::<Children>(title_row).unwrap();
            let (mark, title) = (parts[0], parts[1]);
            let case = (state, completed);
            assert_eq!(world.get::<TextColor>(title).unwrap().0, colour, "{case:?}");
            assert_eq!(
                (
                    world.get::<Node>(mark).unwrap().width,
                    world.get::<BackgroundColor>(mark).unwrap().0
                ),
                (mark_look.0.val(), mark_look.1),
                "{case:?}"
            );
        }
    }

    /// The reference draws a down triangle beside the last description line of
    /// an objective with a second page and none otherwise.
    #[test]
    fn only_a_detail_with_a_next_page_draws_the_down_arrow() {
        for has_next_page in [false, true] {
            let mut app = app(VANABOUT_DETAIL_PAGE, 0);
            let mut detail = sample(false);
            detail.has_next_page = has_next_page;
            app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(detail);
            app.update();
            let arrows = app
                .world_mut()
                .query::<&NextPageArrow>()
                .iter(app.world())
                .count();
            assert_eq!(arrows, usize::from(has_next_page));
        }
    }

    /// The reference draws the triangle just after the last line's text, on
    /// the short last line of a second page too
    /// (docs/roe-raise-reset-stage6-kuluu-check-implement-084c-w472-20261225.json).
    #[test]
    fn the_down_arrow_follows_the_last_description_line() {
        for (description, head, last) in [
            (
                "Locations:\nBastok Markets\nWindurst Woods",
                Some("Locations:\nBastok Markets"),
                "Windurst Woods",
            ),
            ("One line.\n", None, "One line."),
        ] {
            let mut app = app(VANABOUT_DETAIL_PAGE, 0);
            let mut detail = sample(false);
            detail.description = description.into();
            detail.has_next_page = true;
            app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(detail);
            app.update();
            let world = app.world_mut();
            let arrow = world
                .query_filtered::<Entity, With<NextPageArrow>>()
                .single(world)
                .unwrap();
            let node = world.get::<Node>(arrow).unwrap();
            assert_eq!(
                node.position_type,
                PositionType::Relative,
                "in the flex line"
            );
            assert_eq!(node.flex_shrink, 0.0);
            let line = world.get::<ChildOf>(arrow).unwrap().parent();
            let row = world.get::<Node>(line).unwrap();
            assert_eq!(row.flex_direction, FlexDirection::Row);
            assert_eq!(
                row.justify_content,
                JustifyContent::Default,
                "packed at the left"
            );
            assert_eq!(row.column_gap, NEXT_ARROW_GAP.val());
            let parts = world.get::<Children>(line).unwrap();
            assert_eq!((parts.len(), parts[1]), (2, arrow));
            assert_eq!(world.get::<Text>(parts[0]).unwrap().0, last);
            assert_eq!(world.get::<Node>(parts[0]).unwrap().flex_grow, 0.0);

            let block = world.get::<ChildOf>(line).unwrap().parent();
            let lines = world.get::<Children>(block).unwrap();
            assert_eq!(lines[lines.len() - 1], line);
            let above: Vec<&str> = lines[..lines.len() - 1]
                .iter()
                .map(|text| world.get::<Text>(*text).unwrap().0.as_str())
                .collect();
            assert_eq!(above, head.into_iter().collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_promptless_detail_draws_no_question_or_answers() {
        let mut app = app(VANABOUT_DETAIL_PAGE, 0);
        let mut detail = sample(false);
        detail.prompt = false;
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(detail);
        app.update();
        let texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect();
        assert!(texts.iter().any(|text| text.starts_with("Number Required")));
        assert!(answer_box(&mut app).is_none());
    }

    #[test]
    fn a_repeatable_objective_omits_the_flag() {
        let mut app = app(VANABOUT_DETAIL_PAGE, 0);
        let mut detail = sample(false);
        detail.repeatable = true;
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(detail);
        app.update();
        assert!(app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .all(|text| text.0 != NOT_REPEATABLE));
    }

    fn app(page: MenuPageId, cursor: usize) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page,
        });
        stack.current_mut().unwrap().cursor = cursor;
        app.insert_resource(InputMode::Menu(stack));
        app.init_resource::<VanaboutDetailView>();
        app.add_systems(Update, update_surface);
        app
    }

    fn surfaces(app: &mut App) -> usize {
        app.world_mut()
            .query::<&Surface>()
            .iter(app.world())
            .count()
    }

    #[test]
    fn the_pane_draws_only_on_its_page_with_a_detail() {
        let mut app = app(VANABOUT_DETAIL_PAGE, 0);
        app.update();
        assert_eq!(surfaces(&mut app), 0, "no detail, no pane");
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(false));
        app.update();
        assert_eq!(surfaces(&mut app), 1);
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(true));
        app.update();
        assert_eq!(surfaces(&mut app), 1, "a changed detail redraws one pane");
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = None;
        app.update();
        assert_eq!(surfaces(&mut app), 0);
    }

    #[test]
    fn a_growing_hold_resizes_the_gauge_and_keeps_the_pane() {
        let mut app = app(VANABOUT_DETAIL_PAGE, 0);
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(true));
        app.update();
        let pane = |app: &mut App| {
            let world = app.world_mut();
            world
                .query_filtered::<Entity, With<Surface>>()
                .single(world)
                .unwrap()
        };
        let before = pane(&mut app);
        let mut held = sample(true);
        held.hold = 0.5;
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(held);
        app.update();
        assert_eq!(pane(&mut app), before);
        let world = app.world_mut();
        let fill = world
            .query_filtered::<&Node, With<GaugeFill>>()
            .single(world)
            .unwrap();
        assert_eq!(fill.width, Val::Percent(50.0));
        let number = world
            .query_filtered::<&Text, With<GaugeNumber>>()
            .single(world)
            .unwrap();
        assert_eq!(number.0, "50 %");
    }

    #[test]
    fn the_gauge_window_shows_only_with_the_cursor_on_yes() {
        for (cursor, gauges) in [(0, 1), (1, 0)] {
            let mut app = app(VANABOUT_DETAIL_PAGE, cursor);
            app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(true));
            app.update();
            let world = app.world_mut();
            let shown = world
                .query_filtered::<(), With<GaugeNumber>>()
                .iter(world)
                .count();
            assert_eq!(shown, gauges, "cursor {cursor}");
        }
    }

    #[test]
    fn a_closed_hold_bar_keeps_the_question_without_a_gauge() {
        let mut app = app(VANABOUT_DETAIL_PAGE, 0);
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(true));
        app.update();
        let gauges = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&Node, With<GaugeFill>>()
                .iter(app.world())
                .count()
        };
        assert_eq!(gauges(&mut app), 1);
        let mut closed = sample(true);
        closed.hold_bar = false;
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(closed);
        app.update();
        assert_eq!(gauges(&mut app), 0);
        let list = answer_box(&mut app).expect("the question box");
        assert_eq!(list.question.as_deref(), Some(HOLD_QUESTION));
        assert_eq!(surfaces(&mut app), 1);
    }

    /// An overlay detail draws on its prompt page with the prompt cursor and
    /// stays on its list page after the prompt closes.
    /// The close ghosts after a prompt over an overlaid detail closes with the
    /// detail, as a Yes leaves it.
    fn closing_ghosts(question: DetailQuestion) -> usize {
        use crate::hud::window_effect::{
            EffectGhost, WindowEffectPlugin, EFFECT_FRAMES, FRAME_SECONDS,
        };
        let (prompt, list) = (MenuPageId(7), MenuPageId(6));
        let mut app = app(prompt, 0);
        app.init_resource::<QuestsDetailOverlay>()
            .add_plugins(WindowEffectPlugin)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(FRAME_SECONDS),
            ));
        let mut detail = sample(false);
        detail.question = question;
        app.world_mut().resource_mut::<QuestsDetailOverlay>().0 = Some(QuestsDetailOverlayView {
            detail,
            prompt_page: prompt,
            list_page: list,
        });
        for _ in 0..2 * EFFECT_FRAMES {
            app.update();
        }
        let windows: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<WindowIdentity>>()
            .iter(app.world())
            .collect();
        assert_eq!(windows.len(), 2);
        for window in windows {
            let mut node = app.world_mut().get_mut::<ComputedNode>(window).unwrap();
            node.size = Vec2::new(200.0, 100.0);
            node.inverse_scale_factor = 1.0;
        }
        app.update();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page: list,
        });
        app.insert_resource(InputMode::Menu(stack));
        app.world_mut().resource_mut::<QuestsDetailOverlay>().0 = None;
        app.update();
        assert_eq!(surfaces(&mut app), 0);
        app.world_mut()
            .query::<&EffectGhost>()
            .iter(app.world())
            .count()
    }

    #[test]
    fn a_claim_cuts_the_detail_and_closes_only_the_question() {
        assert_eq!(closing_ghosts(DetailQuestion::Claim), 1);
        assert_eq!(closing_ghosts(DetailQuestion::Remove), 2);
    }

    #[test]
    fn an_overlay_draws_on_its_prompt_and_list_pages() {
        let (prompt, list) = (MenuPageId(7), MenuPageId(6));
        let mut app = app(prompt, 1);
        app.init_resource::<QuestsDetailOverlay>();
        let mut detail = sample(false);
        detail.question = DetailQuestion::Set;
        app.world_mut().resource_mut::<QuestsDetailOverlay>().0 = Some(QuestsDetailOverlayView {
            detail,
            prompt_page: prompt,
            list_page: list,
        });
        app.update();
        assert_eq!(surfaces(&mut app), 1);
        let cursor = app
            .world_mut()
            .query::<&Surface>()
            .iter(app.world())
            .map(|surface| surface.0.cursor)
            .next();
        assert_eq!(cursor, Some(1));
        assert_eq!(
            answer_box(&mut app).and_then(|list| list.question),
            Some(SET_QUESTION.to_owned())
        );
        for (page, drawn) in [(list, 1), (MenuPageId(99), 0)] {
            let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
            stack.push(MenuKind::Provided {
                route: MenuRoute::Quests,
                page,
            });
            app.insert_resource(InputMode::Menu(stack));
            app.update();
            assert_eq!(surfaces(&mut app), drawn);
        }
    }

    #[test]
    fn the_second_question_of_a_removal_stands_at_the_bottom() {
        let mut detail = sample(false);
        assert!(!asks_at_bottom(&detail));
        for question in [DetailQuestion::Hold, DetailQuestion::Reset] {
            detail.question = question;
            assert!(asks_at_bottom(&detail));
        }
        detail.prompt = false;
        assert!(!asks_at_bottom(&detail));
    }

    #[test]
    fn each_question_has_its_wording() {
        let mut detail = sample(false);
        for (question, text) in [
            (DetailQuestion::Set, "Set objective?"),
            (DetailQuestion::Remove, "Remove objective?"),
            (DetailQuestion::Claim, "Receive rewards?"),
            (
                DetailQuestion::Reset,
                "Your progress will be reset if you cancel this objective. Are you sure?",
            ),
        ] {
            detail.question = question;
            assert_eq!(detail.question(), text);
        }
    }

    #[test]
    fn another_page_draws_no_pane() {
        let mut app = app(MenuPageId(99), 0);
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(sample(false));
        app.update();
        assert_eq!(surfaces(&mut app), 0);
    }

    #[test]
    fn the_list_page_draws_the_detail_left_open_after_its_prompt_closes() {
        let mut app = app(VANABOUT_PAGE, 0);
        let mut detail = sample(false);
        detail.prompt = false;
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(detail);
        app.update();
        assert_eq!(surfaces(&mut app), 1);
    }
}
