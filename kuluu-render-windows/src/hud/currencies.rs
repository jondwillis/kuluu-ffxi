//! Status > Currencies and Currencies 2. Row order, label and help entries
//! follow the reference; the text itself comes from the install's menu
//! tables, and the totals from s2c 0x113 / 0x118.

use bevy::prelude::*;
use ffxi_dat::MenuTextTable;
use ffxi_proto::decode::CurrencyField;

use super::key_item_window::{KEY_ITEM_ROW_HEIGHT, LIST_INDENT};
use super::list_view;
use super::menu_list::{
    self, LeadingArt, MenuList, MenuListRow, MenuListSet, RowText, FRAME_PADDING, LABEL_INSET,
};
use crate::hud::style::{self, theme};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::list_cursor::ListViewport;

/// One list row: label entry, help entry, and the CURRENCIES field it shows.
/// `None` where the server packet carries no field (the reference shows 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrencyRow {
    pub label: u16,
    pub help: u16,
    pub value: Option<CurrencyField>,
}

const fn row(label: u16, help: u16, value: Option<CurrencyField>) -> CurrencyRow {
    CurrencyRow { label, help, value }
}

/// Help-table entry for the list title "Currencies" (both pages).
pub const CURRENCIES_TITLE_HELP: u16 = 721;

/// Rows the panel shows at once (reference frame c000).
pub const CURRENCY_VISIBLE_ROWS: usize = 8;

/// Menu labels and help text from the install (`ffxi_dat::menu_text`). Empty
/// on clients whose entry indices are unobserved.
#[derive(Resource, Default)]
pub struct CurrencyText {
    pub labels: MenuTextTable,
    pub help: MenuTextTable,
}

impl CurrencyText {
    pub fn is_available(&self) -> bool {
        !self.labels.is_empty() && !self.help.is_empty()
    }
}

/// Menu label table entry of the Profile page's Prestige line.
pub const PRESTIGE_LABEL: u16 = 176;

/// Currencies_1 field that carries Prestige.
pub const PRESTIGE_FIELD: CurrencyField = CurrencyField::u16(106);

/// The character's Prestige, or `None` before the server sends it.
pub fn prestige(snap: &kuluu_snapshot::SceneSnapshot) -> Option<u32> {
    PRESTIGE_FIELD
        .read(&snap.currencies_1)
        .map(|v| u32::try_from(v).unwrap_or(0))
}

pub fn currency_rows(page: u8) -> &'static [CurrencyRow] {
    if page == 2 {
        CURRENCIES_2_ROWS
    } else {
        CURRENCIES_1_ROWS
    }
}

/// The row's total, or 0 before the server answers or where no field exists.
pub fn currency_value(snap: &kuluu_snapshot::SceneSnapshot, page: u8, row: &CurrencyRow) -> i64 {
    let body = if page == 2 {
        &snap.currencies_2
    } else {
        &snap.currencies_1
    };
    row.value.and_then(|f| f.read(body)).unwrap_or(0)
}

/// Help text for the highlighted row.
pub fn currency_help(text: &CurrencyText, page: u8, cursor: usize) -> String {
    currency_rows(page)
        .get(cursor)
        .and_then(|r| text.help.get(r.help))
        .unwrap_or_default()
        .to_string()
}

#[derive(Component)]
pub struct CurrencyPanel;

#[derive(Component)]
struct CurrencyList;

/// The list's current page offset, shared by its rows and scrollbar.
#[derive(Resource, Default)]
pub struct CurrencyViewport {
    start: usize,
}

#[derive(Component)]
pub struct CurrencyScrollTrack;

#[derive(Component)]
pub struct CurrencyScrollThumb;

/// Draws the Currencies list and its scrollbar from [`CurrencyText`]. The
/// native currency owner keeps the text and the per-open requests, so
/// omitting this plugin sends the same requests and draws no list.
pub struct CurrencyPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl CurrencyPresentationPlugin {
    /// `schedule` spawns the panel; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for CurrencyPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        list_view::add_scroll_grip(app);
        app.init_resource::<CurrencyText>()
            .init_resource::<CurrencyViewport>()
            .add_systems(self.spawn_schedule, spawn_currency_panel)
            .add_systems(
                Update,
                (
                    drag_currency_grip,
                    update_currency_panel,
                    update_currency_scrollbar,
                )
                    .chain()
                    .before(MenuListSet),
            );
    }
}

/// Reference Currencies window: the menu window at the top left under the
/// help bar, sharing the Key Items list's row pitch and columns, with totals
/// at the right end of each row. The help bar names the list, so the window
/// has no title.
fn spawn_currency_panel(mut commands: Commands) {
    let (mut node, fill, border) = super::chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.top = style::space::BELOW_TOP_ROW.val();
    node.left = style::space::MARGIN.val();
    node.flex_direction = FlexDirection::Row;
    node.min_width = style::space::PANEL_WIDTH.times(3.25).val();
    node.padding = UiRect::vertical(FRAME_PADDING.val());
    node.min_height = KEY_ITEM_ROW_HEIGHT
        .times(CURRENCY_VISIBLE_ROWS as f32)
        .plus(FRAME_PADDING.times(2.0))
        .val();
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            CurrencyPanel,
            crate::hud::item_screen::CoversCompassClock,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            window
                .spawn((
                    CurrencyList,
                    menu_list::CursorRow::Tinted(theme::CURSOR_ROW_TEXT),
                    RowText::List,
                    MenuList::default(),
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        // The dot sits in the label cell, one inset further
                        // right than a text bullet.
                        padding: UiRect::left(LIST_INDENT.plus(-LABEL_INSET).val()),
                        ..default()
                    },
                ))
                .with_children(|list| {
                    menu_list::spawn_slots_in(
                        list,
                        RowText::List,
                        CURRENCY_VISIBLE_ROWS,
                        |row, _| {
                            row.entry::<Node>()
                                .and_modify(|mut node| node.height = KEY_ITEM_ROW_HEIGHT.val());
                        },
                    );
                });
            list_view::spawn_scrollbar(window, CurrencyScrollTrack, CurrencyScrollThumb);
        });
}

/// The open list, its cursor and the window top the input side holds.
fn open_page(mode: &InputMode) -> Option<(u8, usize, ListViewport)> {
    match mode {
        InputMode::Menu(stack) => stack.current().and_then(|l| match l.kind {
            MenuKind::Currencies { page } => Some((page, l.cursor, stack.currency_viewport)),
            _ => None,
        }),
        _ => None,
    }
}

/// Scrolls the open list by the pointer.
fn drag_currency_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<CurrencyScrollThumb>>,
) {
    let (Some((page, cursor, viewport)), Ok(thumb)) = (open_page(&mode), thumbs.single()) else {
        return;
    };
    let total = currency_rows(page).len();
    let Some((start, cursor)) =
        drag.page_for(thumb, viewport.start, cursor, total, CURRENCY_VISIBLE_ROWS)
    else {
        return;
    };
    if let InputMode::Menu(stack) = &mut *mode {
        stack.currency_viewport.start = start;
        if let Some(level) = stack.current_mut() {
            level.cursor = cursor;
        }
    }
}

fn update_currency_panel(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    text: Res<CurrencyText>,
    mut start: ResMut<CurrencyViewport>,
    mut panel_q: Query<&mut Node, With<CurrencyPanel>>,
    mut list_q: Query<&mut MenuList, With<CurrencyList>>,
) {
    let (Ok(mut panel), Ok(mut list)) = (panel_q.single_mut(), list_q.single_mut()) else {
        return;
    };
    let open = open_page(&mode);
    let want = if open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != want {
        panel.display = want;
    }
    let Some((page, cursor, mut viewport)) = open else {
        start.start = 0;
        // A hidden list must not keep the pointer.
        list.set_if_neq(MenuList::default());
        return;
    };
    let rows = currency_rows(page);
    viewport.follow_rows(cursor, rows.len(), CURRENCY_VISIBLE_ROWS);
    start.start = viewport.start;
    let shown = rows
        .iter()
        .enumerate()
        .skip(start.start)
        .take(CURRENCY_VISIBLE_ROWS)
        .map(|(index, row)| MenuListRow {
            leading_art: Some(LeadingArt::CloseBead),
            note: Some(currency_value(&state.snapshot, page, row).to_string()),
            // Unset on the cursor row, so the value takes the list's cursor colour.
            note_tint: (index != cursor).then_some(theme::LIST_TEXT),
            ..MenuListRow::new(text.labels.get(row.label).unwrap_or_default())
        })
        .collect();
    list.set_if_neq(MenuList {
        rows: shown,
        cursor: cursor.checked_sub(start.start),
        focused: true,
        ..default()
    });
}

/// Report the shared Currency page window without taking over list input.
pub fn update_currency_scrollbar(
    mode: Res<InputMode>,
    start: Res<CurrencyViewport>,
    mut track_q: Query<&mut Node, (With<CurrencyScrollTrack>, Without<CurrencyScrollThumb>)>,
    mut thumb_q: Query<&mut Node, (With<CurrencyScrollThumb>, Without<CurrencyScrollTrack>)>,
) {
    let (Ok(mut track), Ok(mut thumb)) = (track_q.single_mut(), thumb_q.single_mut()) else {
        return;
    };
    let Some((page, ..)) = open_page(&mode) else {
        if track.display != Display::None {
            track.display = Display::None;
        }
        return;
    };
    super::list_view::apply_scrollbar_page(
        &mut track,
        &mut thumb,
        start.start,
        currency_rows(page).len(),
        CURRENCY_VISIBLE_ROWS,
    );
}

pub const CURRENCIES_1_ROWS: &[CurrencyRow] = &[
    row(136, 722, Some(CurrencyField::i32(0))), // Conquest Points (San d'Oria)
    row(137, 723, Some(CurrencyField::i32(4))), // Conquest Points (Bastok)
    row(138, 724, Some(CurrencyField::i32(8))), // Conquest Points (Windurst)
    row(139, 725, Some(CurrencyField::u16(12))), // Beastmen's Seals Stored
    row(140, 726, Some(CurrencyField::u16(14))), // Kindred's Seals Stored
    row(141, 727, Some(CurrencyField::u16(16))), // Kindred's Crests Stored
    row(142, 728, Some(CurrencyField::u16(18))), // High Kindred's Crests Stored
    row(143, 729, Some(CurrencyField::u16(20))), // Sacred Kindred's Crests Stored
    row(144, 730, Some(CurrencyField::u16(22))), // Ancient Beastcoins Stored
    row(145, 731, Some(CurrencyField::u16(24))), // Valor Points
    row(146, 732, Some(CurrencyField::u16(26))), // Scylds
    row(473, 1001, Some(CurrencyField::u16(220))), // Fire Crystals Stored
    row(474, 1002, Some(CurrencyField::u16(222))), // Ice Crystals Stored
    row(475, 1003, Some(CurrencyField::u16(224))), // Wind Crystals Stored
    row(476, 1004, Some(CurrencyField::u16(226))), // Earth Crystals Stored
    row(477, 1005, Some(CurrencyField::u16(228))), // Lightning Crystals Stored
    row(478, 1006, Some(CurrencyField::u16(230))), // Water Crystals Stored
    row(479, 1007, Some(CurrencyField::u16(232))), // Light Crystals Stored
    row(480, 1008, Some(CurrencyField::u16(234))), // Dark Crystals Stored
    row(147, 733, Some(CurrencyField::i32(28))), // Guild Points (Fishing)
    row(148, 734, Some(CurrencyField::i32(32))), // Guild Points (Woodworking)
    row(149, 735, Some(CurrencyField::i32(36))), // Guild Points (Smithing)
    row(150, 736, Some(CurrencyField::i32(40))), // Guild Points (Goldsmithing)
    row(151, 737, Some(CurrencyField::i32(44))), // Guild Points (Weaving)
    row(152, 738, Some(CurrencyField::i32(48))), // Guild Points (Leathercraft)
    row(153, 739, Some(CurrencyField::i32(52))), // Guild Points (Bonecraft)
    row(154, 740, Some(CurrencyField::i32(56))), // Guild Points (Alchemy)
    row(155, 741, Some(CurrencyField::i32(60))), // Guild Points (Cooking)
    row(156, 742, Some(CurrencyField::i32(64))), // Cinders
    row(157, 743, Some(CurrencyField::u8(68))), // Synergy Fewell (Fire)
    row(158, 744, Some(CurrencyField::u8(69))), // Synergy Fewell (Ice)
    row(159, 745, Some(CurrencyField::u8(70))), // Synergy Fewell (Wind)
    row(160, 746, Some(CurrencyField::u8(71))), // Synergy Fewell (Earth)
    row(161, 747, Some(CurrencyField::u8(72))), // Synergy Fewell (Lightning)
    row(162, 748, Some(CurrencyField::u8(73))), // Synergy Fewell (Water)
    row(163, 749, Some(CurrencyField::u8(74))), // Synergy Fewell (Light)
    row(164, 750, Some(CurrencyField::u8(75))), // Synergy Fewell (Dark)
    row(213, 809, Some(CurrencyField::u16(90))), // Daily Tally
    row(165, 751, Some(CurrencyField::i32(76))), // Ballista Points
    row(166, 752, Some(CurrencyField::i32(80))), // Fellow Points
    row(167, 753, Some(CurrencyField::u16(84))), // Chocobucks (San d'Oria Team)
    row(168, 754, Some(CurrencyField::u16(86))), // Chocobucks (Bastok Team)
    row(169, 755, Some(CurrencyField::u16(88))), // Chocobucks (Windurst Team)
    row(170, 756, Some(CurrencyField::i32(92))), // Research Marks
    row(171, 757, Some(CurrencyField::u8(96))), // Wizened Tunnel Worms
    row(172, 758, Some(CurrencyField::u8(97))), // Wizened Morion Worms
    row(173, 759, Some(CurrencyField::u8(98))), // Wizened Phantom Worms
    row(206, 792, Some(CurrencyField::u8(200))), // Moblin Pheromone Sacks
    row(174, 760, Some(CurrencyField::i32(100))), // Moblin Marbles
    row(205, 791, Some(CurrencyField::u8(185))), // Cave Conservation Points
    row(175, 761, Some(CurrencyField::u16(104))), // Infamy
    row(176, 762, Some(CurrencyField::u16(106))), // Prestige
    row(177, 763, Some(CurrencyField::i32(108))), // Legion Points
    row(178, 764, Some(CurrencyField::i32(112))), // Sparks of Eminence
    row(484, 1012, Some(CurrencyField::u16(236))), // Deeds
    row(214, 810, Some(CurrencyField::u16(164))), // Copper A.M.A.N. Vouchers Stored
    row(467, 980, Some(CurrencyField::u16(212))), // Reclamation Marks
    row(179, 765, Some(CurrencyField::i32(116))), // Shining Stars
    row(180, 766, Some(CurrencyField::i32(120))), // Imperial Standing
    row(181, 767, Some(CurrencyField::i32(124))), // Assault Points (L. Sanctum)
    row(182, 768, Some(CurrencyField::i32(128))), // Assault Points (M.J.T.G.)
    row(183, 769, Some(CurrencyField::i32(132))), // Assault Points (L. Cavern)
    row(184, 770, Some(CurrencyField::i32(136))), // Assault Points (Periqia)
    row(185, 771, Some(CurrencyField::i32(140))), // Assault Points (Ilrusi Atoll)
    row(186, 772, Some(CurrencyField::i32(144))), // Tokens
    row(207, 793, Some(CurrencyField::u8(186))), // Imperial Army I.D. Tags
    row(187, 773, Some(CurrencyField::i32(148))), // Zeni
    row(188, 774, Some(CurrencyField::i32(152))), // Jettons
    row(189, 775, Some(CurrencyField::i32(156))), // Therion Ichor
    row(215, 811, None),                        // Bloodshed Plans Stored
    row(216, 812, None),                        // Umbrage Plans Stored
    row(217, 813, None),                        // Ritualistic Plans Stored
    row(218, 814, None),                        // Tutelary Plans Stored
    row(219, 815, None),                        // Primacy Plans Stored
    row(190, 776, Some(CurrencyField::i32(160))), // Allied Notes
    row(208, 794, Some(CurrencyField::u8(187))), // Op Credits
    row(197, 783, Some(CurrencyField::i32(168))), // Cruor
    row(198, 784, Some(CurrencyField::i32(172))), // Resistance Credits
    row(199, 785, Some(CurrencyField::i32(176))), // Dominion Notes
    row(200, 786, Some(CurrencyField::u8(180))), // 5th Echelon Battle Trophies
    row(201, 787, Some(CurrencyField::u8(181))), // 4th Echelon Battle Trophies
    row(202, 788, Some(CurrencyField::u8(182))), // 3rd Echelon Battle Trophies
    row(203, 789, Some(CurrencyField::u8(183))), // 2nd Echelon Battle Trophies
    row(204, 790, Some(CurrencyField::u8(184))), // 1st Echelon Battle Trophies
    row(210, 796, Some(CurrencyField::i32(188))), // Traverser Stones
    row(211, 797, Some(CurrencyField::i32(192))), // Voidstones
    row(212, 798, Some(CurrencyField::i32(196))), // Kupofried's Corundums
    row(443, 893, Some(CurrencyField::i32(216))), // Unity Accolades
    row(457, 970, Some(CurrencyField::u8(202))), // Rem's Tale Chapters 1 Stored
    row(458, 971, Some(CurrencyField::u8(203))), // Rem's Tale Chapters 2 Stored
    row(459, 972, Some(CurrencyField::u8(204))), // Rem's Tale Chapters 3 Stored
    row(460, 973, Some(CurrencyField::u8(205))), // Rem's Tale Chapters 4 Stored
    row(461, 974, Some(CurrencyField::u8(206))), // Rem's Tale Chapters 5 Stored
    row(462, 975, Some(CurrencyField::u8(207))), // Rem's Tale Chapters 6 Stored
    row(463, 976, Some(CurrencyField::u8(208))), // Rem's Tale Chapters 7 Stored
    row(464, 977, Some(CurrencyField::u8(209))), // Rem's Tale Chapters 8 Stored
    row(465, 978, Some(CurrencyField::u8(210))), // Rem's Tale Chapters 9 Stored
    row(466, 979, Some(CurrencyField::u8(211))), // Rem's Tale Chapters 10 Stored
    row(472, 1000, Some(CurrencyField::u16(166))), // Login Points
];

pub const CURRENCIES_2_ROWS: &[CurrencyRow] = &[
    row(191, 777, Some(CurrencyField::i32(0))),    // Bayld
    row(209, 795, Some(CurrencyField::u8(6))),     // Coalition Imprimaturs
    row(192, 778, Some(CurrencyField::u16(4))),    // Kinetic Units
    row(193, 779, Some(CurrencyField::i32(8))),    // Obsidian Fragments
    row(194, 780, Some(CurrencyField::u16(12))),   // Lebondopt Wings Stored
    row(195, 781, Some(CurrencyField::u16(14))),   // Pulchridopt Wings Stored
    row(445, 923, Some(CurrencyField::u16(68))),   // Mellidopt Wings Stored
    row(350, 839, Some(CurrencyField::u8(20))),    // Ghastly Stones Stored
    row(351, 840, Some(CurrencyField::u8(21))),    // Ghastly Stones +1 Stored
    row(352, 841, Some(CurrencyField::u8(22))),    // Ghastly Stones +2 Stored
    row(353, 842, Some(CurrencyField::u8(23))),    // Verdigris Stones Stored
    row(354, 843, Some(CurrencyField::u8(24))),    // Verdigris Stones +1 Stored
    row(355, 844, Some(CurrencyField::u8(25))),    // Verdigris Stones +2 Stored
    row(356, 845, Some(CurrencyField::u8(26))),    // Wailing Stones Stored
    row(357, 846, Some(CurrencyField::u8(27))),    // Wailing Stones +1 Stored
    row(358, 847, Some(CurrencyField::u8(28))),    // Wailing Stones +2 Stored
    row(359, 848, Some(CurrencyField::u8(29))),    // Snowslit Stones Stored
    row(360, 849, Some(CurrencyField::u8(30))),    // Snowslit Stones +1 Stored
    row(361, 850, Some(CurrencyField::u8(31))),    // Snowslit Stones +2 Stored
    row(362, 851, Some(CurrencyField::u8(32))),    // Snowtip Stones Stored
    row(363, 852, Some(CurrencyField::u8(33))),    // Snowtip Stones +1 Stored
    row(364, 853, Some(CurrencyField::u8(34))),    // Snowtip Stones +2 Stored
    row(365, 854, Some(CurrencyField::u8(35))),    // Snowdim Stones Stored
    row(366, 855, Some(CurrencyField::u8(36))),    // Snowdim Stones +1 Stored
    row(367, 856, Some(CurrencyField::u8(37))),    // Snowdim Stones +2 Stored
    row(368, 857, Some(CurrencyField::u8(38))),    // Snoworb Stones Stored
    row(369, 858, Some(CurrencyField::u8(39))),    // Snoworb Stones +1 Stored
    row(370, 859, Some(CurrencyField::u8(40))),    // Snoworb Stones +2 Stored
    row(371, 860, Some(CurrencyField::u8(41))),    // Leafslit Stones Stored
    row(372, 861, Some(CurrencyField::u8(42))),    // Leafslit Stones +1 Stored
    row(373, 862, Some(CurrencyField::u8(43))),    // Leafslit Stones +2 Stored
    row(374, 863, Some(CurrencyField::u8(44))),    // Leaftip Stones Stored
    row(375, 864, Some(CurrencyField::u8(45))),    // Leaftip Stones +1 Stored
    row(376, 865, Some(CurrencyField::u8(46))),    // Leaftip Stones +2 Stored
    row(377, 866, Some(CurrencyField::u8(47))),    // Leafdim Stones Stored
    row(378, 867, Some(CurrencyField::u8(48))),    // Leafdim Stones +1 Stored
    row(379, 868, Some(CurrencyField::u8(49))),    // Leafdim Stones +2 Stored
    row(380, 869, Some(CurrencyField::u8(50))),    // Leaforb Stones Stored
    row(381, 870, Some(CurrencyField::u8(51))),    // Leaforb Stones +1 Stored
    row(382, 871, Some(CurrencyField::u8(52))),    // Leaforb Stones +2 Stored
    row(383, 872, Some(CurrencyField::u8(53))),    // Duskslit Stones Stored
    row(384, 873, Some(CurrencyField::u8(54))),    // Duskslit Stones +1 Stored
    row(385, 874, Some(CurrencyField::u8(55))),    // Duskslit Stones +2 Stored
    row(386, 875, Some(CurrencyField::u8(56))),    // Dusktip Stones Stored
    row(387, 876, Some(CurrencyField::u8(57))),    // Dusktip Stones +1 Stored
    row(388, 877, Some(CurrencyField::u8(58))),    // Dusktip Stones +2 Stored
    row(389, 878, Some(CurrencyField::u8(59))),    // Duskdim Stones Stored
    row(390, 879, Some(CurrencyField::u8(60))),    // Duskdim Stones +1 Stored
    row(391, 880, Some(CurrencyField::u8(61))),    // Duskdim Stones +2 Stored
    row(392, 881, Some(CurrencyField::u8(62))),    // Duskorb Stones Stored
    row(393, 882, Some(CurrencyField::u8(63))),    // Duskorb Stones +1 Stored
    row(394, 883, Some(CurrencyField::u8(64))),    // Duskorb Stones +2 Stored
    row(196, 782, Some(CurrencyField::i32(16))),   // Mweya Plasm Corpuscles
    row(454, 940, Some(CurrencyField::i32(72))),   // Escha Silt
    row(455, 941, Some(CurrencyField::u16(70))),   // Escha Beads
    row(468, 981, Some(CurrencyField::u8(65))),    // Pellucid Stones Stored
    row(469, 982, Some(CurrencyField::u8(66))),    // Fern Stones Stored
    row(470, 983, Some(CurrencyField::u8(67))),    // Taupe Stones Stored
    row(471, 984, Some(CurrencyField::i32(76))),   // Potpourri
    row(485, 1013, Some(CurrencyField::i32(92))),  // Crafter Points
    row(486, 1014, Some(CurrencyField::u8(96))),   // Fire Crystals Set
    row(487, 1015, Some(CurrencyField::u8(97))),   // Ice Crystals Set
    row(488, 1016, Some(CurrencyField::u8(98))),   // Wind Crystals Set
    row(489, 1017, Some(CurrencyField::u8(99))),   // Earth Crystals Set
    row(490, 1018, Some(CurrencyField::u8(100))),  // Lightning Crystals Set
    row(491, 1019, Some(CurrencyField::u8(101))),  // Water Crystals Set
    row(492, 1020, Some(CurrencyField::u8(102))),  // Light Crystals Set
    row(493, 1021, Some(CurrencyField::u8(103))),  // Dark Crystals Set
    row(494, 1022, Some(CurrencyField::u8(104))),  // MC-I-SR01s Set
    row(495, 1023, Some(CurrencyField::u8(105))),  // MC-I-SR02s Set
    row(496, 1024, Some(CurrencyField::u8(106))),  // MC-I-SR03s Set
    row(497, 1025, Some(CurrencyField::u8(107))),  // Liquefactions Spheres Set
    row(498, 1026, Some(CurrencyField::u8(108))),  // Induration Spheres Set
    row(499, 1027, Some(CurrencyField::u8(109))),  // Detonation Spheres Set
    row(500, 1028, Some(CurrencyField::u8(110))),  // Scission Spheres Set
    row(501, 1029, Some(CurrencyField::u8(111))),  // Impaction Spheres Set
    row(502, 1030, Some(CurrencyField::u8(112))),  // Reverberation Spheres Set
    row(503, 1031, Some(CurrencyField::u8(113))),  // Transfixion Spheres Set
    row(504, 1032, Some(CurrencyField::u8(114))),  // Compression Spheres Set
    row(505, 1033, Some(CurrencyField::u8(115))),  // Fusion Spheres Set
    row(506, 1034, Some(CurrencyField::u8(116))),  // Distortion Spheres Set
    row(507, 1035, Some(CurrencyField::u8(117))),  // Fragmentation Spheres Set
    row(508, 1036, Some(CurrencyField::u8(118))),  // Gravitation Spheres Set
    row(509, 1037, Some(CurrencyField::u8(119))),  // Light Spheres Set
    row(510, 1038, Some(CurrencyField::u8(120))),  // Darkness Spheres Set
    row(481, 1009, Some(CurrencyField::i32(80))),  // Hallmarks
    row(482, 1010, Some(CurrencyField::i32(84))),  // Total Hallmarks
    row(483, 1011, Some(CurrencyField::i32(88))),  // Badges of Gallantry
    row(511, 1039, Some(CurrencyField::i32(124))), // Silver A.M.A.N. Vouchers Stored
    row(512, 1040, Some(CurrencyField::u8(7))),    // Mystical Canteens
    row(513, 1041, Some(CurrencyField::i32(128))), // Domain Points
    row(514, 1042, Some(CurrencyField::i32(132))), // Domain Points Earned Today
    row(519, 1087, Some(CurrencyField::i32(136))), // Moogle Segments
    row(518, 1086, Some(CurrencyField::i32(140))), // Gallimaufry
    row(522, 1093, Some(CurrencyField::u16(144))), // Imperial Standing Accolades
    row(523, 1094, Some(CurrencyField::i32(148))), // Temenos Units
    row(524, 1095, Some(CurrencyField::i32(152))), // Apollyon Units
];
#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::CurrencyPanel, _>(
            super::spawn_currency_panel,
        );
    }

    #[test]
    fn the_wheel_scrolls_the_list_and_keeps_the_drawn_row() {
        let mut stack = MenuStack::direct(MenuKind::Currencies { page: 1 });
        stack.step_currency_list(CURRENCIES_1_ROWS.len(), CURRENCY_VISIBLE_ROWS, true);
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(list_view::ScrollGripDrag::wheel_turned(2))
            .add_systems(Update, drag_currency_grip);
        app.world_mut().spawn(CurrencyScrollThumb);
        app.update();
        let (_, cursor, viewport) = open_page(app.world().resource::<InputMode>()).unwrap();
        assert_eq!((viewport.start, cursor), (2, 3));
    }

    /// Reference frames c000-c105, d000-d100: 99 and 97 rows.
    #[test]
    fn row_counts_match_the_reference_lists() {
        assert_eq!(CURRENCIES_1_ROWS.len(), 99);
        assert_eq!(CURRENCIES_2_ROWS.len(), 97);
    }

    /// Fields stay inside the LSB packet bodies (240 and 156 bytes).
    #[test]
    fn fields_fit_their_packet_bodies() {
        for (rows, len) in [(CURRENCIES_1_ROWS, 240), (CURRENCIES_2_ROWS, 156)] {
            for r in rows.iter().filter_map(|r| r.value) {
                assert!(usize::from(r.offset) + usize::from(r.width) <= len, "{r:?}");
            }
        }
    }

    /// The window follows the cursor only past its edges, and a wrap resets
    /// it (reference frames c000-c105).
    #[test]
    fn window_scrolls_at_the_edges_and_resets_on_wrap() {
        let shown = |start, cursor| {
            let mut viewport = ListViewport { start };
            viewport.follow_rows(cursor, 99, CURRENCY_VISIBLE_ROWS);
            viewport.start
        };
        assert_eq!(shown(0, 7), 0);
        assert_eq!(shown(0, 8), 1);
        assert_eq!(shown(91, 98), 91);
        assert_eq!(shown(91, 0), 0, "Down on the last row wraps to the top");
        assert_eq!(shown(0, 98), 91, "Up on the first row shows the end");
    }

    /// The reference Left/Right readings on Currencies 2 (97 rows) and
    /// Currencies (99 rows), as cursor and window top.
    #[test]
    fn paging_matches_the_reference_readings() {
        let page = |start, cursor, total, forward| {
            let mut viewport = ListViewport { start };
            let next = viewport.page_currencies(cursor, total, CURRENCY_VISIBLE_ROWS, forward);
            (next, viewport.start)
        };
        assert_eq!(page(48, 52, 97, false), (44, 40));
        assert_eq!(page(80, 84, 97, true), (92, 88));
        assert_eq!(page(88, 92, 97, true), (96, 89));
        assert_eq!(page(88, 88, 97, true), (96, 89));
        assert_eq!(page(80, 84, 99, true), (92, 88));
        assert_eq!(page(91, 98, 99, false), (90, 83));
        assert_eq!(page(1, 8, 97, false), (7, 0));
        assert_eq!(page(0, 7, 97, false), (0, 0));
        assert_eq!(page(3, 5, 97, false), (2, 0));
    }

    #[test]
    fn rows_and_scrollbar_share_the_currency_window() {
        let mut app = App::new();
        app.init_resource::<CurrencyViewport>()
            .init_resource::<SceneState>()
            .init_resource::<CurrencyText>()
            .insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Currencies {
                page: 1,
            })))
            .add_systems(Startup, spawn_currency_panel)
            .add_systems(
                Update,
                (update_currency_panel, update_currency_scrollbar)
                    .chain()
                    .before(MenuListSet),
            );
        menu_list::probe::add_draw(&mut app);
        app.update();
        let mut mode = app.world_mut().resource_mut::<InputMode>();
        let InputMode::Menu(stack) = &mut *mode else {
            unreachable!()
        };
        stack.current_mut().unwrap().cursor = CURRENCY_VISIBLE_ROWS;
        app.update();
        assert_eq!(app.world().resource::<CurrencyViewport>().start, 1);
        let mut track_q = app
            .world_mut()
            .query_filtered::<&Node, With<CurrencyScrollTrack>>();
        assert_eq!(track_q.single(app.world()).unwrap().display, Display::Flex);
        let mut thumb_q = app
            .world_mut()
            .query_filtered::<&Node, With<CurrencyScrollThumb>>();
        let thumb = thumb_q.single(app.world()).unwrap();
        assert_eq!(thumb.top, Val::Percent(100.0 / 99.0));
        assert_eq!(thumb.height, Val::Percent(800.0 / 99.0));
        let list = app
            .world_mut()
            .query_filtered::<Entity, With<CurrencyList>>()
            .single(app.world())
            .unwrap();
        let shown = menu_list::probe::shown(app.world(), list);
        assert_eq!(shown.len(), CURRENCY_VISIBLE_ROWS);
        assert_eq!(
            shown.iter().map(|r| r.pointer).collect::<Vec<_>>(),
            (0..CURRENCY_VISIBLE_ROWS)
                .map(|slot| slot == CURRENCY_VISIBLE_ROWS - 1)
                .collect::<Vec<_>>(),
            "the shared pointer marks the cursor row"
        );
        assert!(shown.iter().all(|r| r.note.as_deref() == Some("0")));
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(track_q.single(app.world()).unwrap().display, Display::None);
        assert_eq!(app.world().resource::<CurrencyViewport>().start, 0);
    }

    #[test]
    fn panel_spawns_with_the_shared_chrome_and_rows() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_currency_panel);
        app.update();
        let chrome = app
            .world_mut()
            .query_filtered::<&crate::hud::chrome::PanelChrome, With<CurrencyPanel>>()
            .single(app.world())
            .copied()
            .unwrap();
        assert!(chrome.is_menu_window());
        let list = app
            .world_mut()
            .query_filtered::<&Children, With<CurrencyList>>()
            .single(app.world())
            .unwrap()
            .len();
        assert_eq!(
            list,
            CURRENCY_VISIBLE_ROWS + 1,
            "rows and the question line"
        );
    }

    /// The reference draws the row names upright and proportional.
    #[test]
    fn rows_draw_in_the_upright_list_text_role() {
        let mut app = App::new();
        app.init_resource::<CurrencyViewport>()
            .init_resource::<SceneState>()
            .init_resource::<CurrencyText>()
            .insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Currencies {
                page: 1,
            })))
            .add_systems(Startup, spawn_currency_panel)
            .add_systems(Update, update_currency_panel.before(MenuListSet));
        menu_list::probe::add_draw(&mut app);
        app.update();
        let list = app
            .world_mut()
            .query_filtered::<Entity, With<CurrencyList>>()
            .single(app.world())
            .unwrap();
        let styles = menu_list::probe::label_styles(app.world(), list);
        assert!(!styles.is_empty());
        let size = style::text_font(style::text_size::LIST).font_size;
        for (font_size, spacing, menu_face, proportional) in styles {
            assert_eq!(font_size, size);
            assert_eq!(spacing, style::text_size::LIST_ROW_TRACKING_PX);
            assert!(!menu_face);
            assert!(proportional);
        }
    }

    /// The reference draws the value column slanted and smaller than the names.
    #[test]
    fn values_draw_slanted_at_the_value_size() {
        let mut app = App::new();
        app.init_resource::<CurrencyViewport>()
            .init_resource::<SceneState>()
            .init_resource::<CurrencyText>()
            .insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Currencies {
                page: 1,
            })))
            .add_systems(Startup, spawn_currency_panel)
            .add_systems(Update, update_currency_panel.before(MenuListSet));
        menu_list::probe::add_draw(&mut app);
        app.update();
        let mut values = app.world_mut().query::<(
            &Text,
            &TextFont,
            Has<crate::hud::typography::CatalogueItalic>,
            Has<crate::hud::typography::ProportionalFace>,
        )>();
        let values: Vec<_> = values
            .iter(app.world())
            .filter(|(text, ..)| text.0 == "0")
            .collect();
        assert!(!values.is_empty());
        let size = style::text_font(style::text_size::VALUE).font_size;
        for (_, font, slanted, proportional) in values {
            assert_eq!(font.font_size, size);
            assert!(slanted);
            assert!(!proportional);
        }
    }

    #[test]
    fn value_reads_the_page_body_and_defaults_to_zero() {
        let mut snap = kuluu_snapshot::SceneSnapshot::default();
        let bayld = CURRENCIES_2_ROWS[0];
        assert_eq!(currency_value(&snap, 2, &bayld), 0, "before the answer");
        snap.currencies_2 = vec![0; 156];
        snap.currencies_2[0..4].copy_from_slice(&1234i32.to_le_bytes());
        assert_eq!(currency_value(&snap, 2, &bayld), 1234);
        let plans = CURRENCIES_1_ROWS
            .iter()
            .find(|r| r.value.is_none())
            .unwrap();
        assert_eq!(currency_value(&snap, 1, plans), 0);
    }

    /// Fixture `currency-mog-segments-0x118` stages 6789 at packet offset 0x8C,
    /// which is body offset 136. Gallimaufry follows at 140 and stays zero.
    #[test]
    fn mog_segment_row_decodes_the_staged_balance() {
        let mut snap = kuluu_snapshot::SceneSnapshot {
            currencies_2: vec![0; 156],
            ..Default::default()
        };
        snap.currencies_2[136..140].copy_from_slice(&6789i32.to_le_bytes());
        let row = |label| {
            *CURRENCIES_2_ROWS
                .iter()
                .find(|r| r.label == label)
                .expect("row present")
        };
        assert_eq!(currency_value(&snap, 2, &row(519)), 6789);
        assert_eq!(currency_value(&snap, 2, &row(518)), 0);
    }
}
