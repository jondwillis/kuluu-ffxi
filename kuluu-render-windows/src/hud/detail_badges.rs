//! Item flags and container state determine an ordered row of detail badges.
//! Aug, Rare and Ex support owned scalable marks and an explicit client-art selection.
//! Alt and Tmp retain DAT art with a text fallback.

use crate::hud::style::pt;
use bevy::color::palettes::css;
use bevy::prelude::*;

use crate::hud::item_detail::flag;
use crate::hud::item_screen::DETAIL_INSET_X;
use crate::hud::{style, HudCursorArt};
use ffxi_proto::decode::AugmentBadges;
use kuluu_render_ui::ui_element_atlas::{
    spawn_element_quads, UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot,
};

const BADGE_LIST: &str = "menu    windowps";
const BADGE_PX: f32 = 16.0;
/// The first run badge ends 36 px inside the card's right edge, 3 px below its top.
const RIGHT_PX: f32 = 36.0;
const TOP_PX: f32 = 3.0;
/// The room between the title and the badge row.
const TITLE_GAP_PX: f32 = 2.0;

/// The space between a card's inner edge and its title row, from which the badge row's place
/// is measured.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct TitleInset {
    right: f32,
    top: f32,
}

impl TitleInset {
    /// A card with the item card's padding.
    pub(crate) const CARD: Self = Self {
        right: DETAIL_INSET_X,
        top: 3.0,
    };
    /// A card that keeps the menu window frame's padding.
    pub(crate) const MENU: Self = Self {
        right: 10.0,
        top: 8.0,
    };
    /// A card column with no padding of its own. The badges stand level with the title, clear
    /// of the row under it.
    pub(crate) const BARE: Self = Self {
        right: 0.0,
        top: TOP_PX,
    };
}

/// Item flag 0x0010: an item the account may send to its other characters.
const FLAG_ALT: u16 = 0x0010;
/// Item flag 0x0800: with an augmented instance, hides Alt unless 0x0001 is set.
const FLAG_EQUIP: u16 = 0x0800;
/// Item flag 0x0001: keeps Alt on an augmented equipment item.
const FLAG_AUG_SENDABLE: u16 = 0x0001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    /// From the item instance's augments, not its flags.
    Aug,
    Rare,
    Ex,
    /// From the item's bag, not its flags: temporary items.
    Tmp,
    /// Drawn one badge width left of the run.
    Alt,
}

#[derive(Component)]
struct OwnedDetailBadge;

impl Badge {
    fn art(self) -> usize {
        match self {
            Badge::Aug => 293,
            Badge::Rare => 294,
            Badge::Ex => 295,
            Badge::Tmp => 296,
            Badge::Alt => 842,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Badge::Aug => "Aug",
            Badge::Rare => "Rare",
            Badge::Ex => "Ex",
            Badge::Tmp => "Tmp",
            Badge::Alt => "Alt",
        }
    }
}

/// Everything one detail card reads to build its badge row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BadgeInput {
    pub item_no: u16,
    /// The DAT item type word; only types 4 and 5 can be augmented.
    pub item_type: u8,
    pub flags: u16,
    /// Augment extdata bytes 0 and 1 (kind, sub-kind); zero when not augmented.
    pub augment: [u8; 2],
    /// The item is in the temporary bag.
    pub temporary: bool,
}

/// The drawn row: Alt sits left of the run; the run holds Aug, Rare, Ex and Tmp.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BadgeRow {
    pub alt: bool,
    /// Run cells left to right. `None` is the empty Ex slot a sub-kind reserves.
    pub run: Vec<Option<Badge>>,
}

impl BadgeRow {
    /// Visible badges in drawing order: Alt first, then the run.
    pub fn badges(&self) -> impl Iterator<Item = Badge> + '_ {
        self.alt
            .then_some(Badge::Alt)
            .into_iter()
            .chain(self.run.iter().flatten().copied())
    }

    /// The row draws nothing.
    pub fn is_empty(&self) -> bool {
        !self.alt && self.run.iter().all(|cell| cell.is_none())
    }

    /// Cells in the row, including a reserved empty Ex slot.
    #[cfg(test)]
    fn cell_count(&self) -> usize {
        self.run.len() + usize::from(self.alt)
    }
}

/// The badge rule (docs/item-badge-research-20261202.md and
/// docs/augment-text-client-data-20261202.md section 8).
///
/// The run reads Aug, Rare, Ex, Tmp. Tmp ends the row and suppresses Alt. Alt
/// draws one badge width left of the run and is skipped when flags have 0x0800,
/// the instance is augmented and flags lack 0x0001. A sub-kind bit 0x02 adds
/// Ex; bit 0x01 reserves an empty Ex slot.
///
/// Examples from the 30261102_0 DATs:
/// - 17008 Reg. MMM Ball (0x7850): Alt, Ex.
/// - 16509 Aspir Knife (0x7854): Alt, Ex; augmented: Aug, Ex, no Alt.
/// - 20505 Condemners (0x7851): Alt, Ex; augmented: Alt, Aug, Ex.
/// - 18924 Agni's Staff (0x7840): Ex.
/// - 138 Jeunoan Tree (0xf050): Alt, Rare, Ex.
/// - 1404 Seal of Genbu (0xb054): Alt, Rare.
/// - 1488 A" Egg (0x3050): Alt.
/// - 86 San d'Orian Tree (0x8000): Rare.
/// - 5431 Dusty Potion (0xf640): Rare, Ex; temporary: Rare, Ex, Tmp.
/// - 16535 Bronze Sword (0x0824): none.
pub fn badge_row(input: &BadgeInput) -> BadgeRow {
    let augment = AugmentBadges::decode(
        input.item_no,
        input.item_type,
        input.augment[0],
        input.augment[1],
    );
    let mut run = Vec::new();
    if augment.augmented {
        run.push(Some(Badge::Aug));
    }
    if input.flags & flag::RARE != 0 {
        run.push(Some(Badge::Rare));
    }
    if input.flags & flag::EX != 0 || augment.added_ex {
        run.push(Some(Badge::Ex));
    } else if augment.reserves_ex_slot {
        run.push(None);
    }
    if input.temporary {
        run.push(Some(Badge::Tmp));
    }
    let alt = !input.temporary
        && input.flags & FLAG_ALT != 0
        && !(input.flags & FLAG_EQUIP != 0
            && augment.augmented
            && input.flags & FLAG_AUG_SENDABLE == 0);
    BadgeRow { alt, run }
}

/// Badge row distance from the card's right edge. The run starts at a fixed point and grows
/// rightward, up to that edge; Alt adds one cell to the left.
fn right_edge(row: &BadgeRow) -> Option<f32> {
    if row.is_empty() {
        return None;
    }
    let step = BADGE_PX - style::space::BADGE_OVERLAP.pt();
    let right = if row.run.is_empty() {
        RIGHT_PX + step
    } else {
        RIGHT_PX - (row.run.len() - 1) as f32 * step
    };
    Some(right.max(0.0))
}

/// The badge row of one detail card; its owner writes the focused item's inputs.
#[derive(Component, Default)]
pub struct DetailBadges {
    pub input: BadgeInput,
    inset: TitleInset,
    drawn: Option<(BadgeInput, HudCursorArt, bool)>,
}

impl DetailBadges {
    fn node(inset: TitleInset) -> impl Bundle {
        // The negative bottom margin keeps a row that sits below the title's top from
        // making the title line taller.
        let top = TOP_PX - inset.top;
        (
            DetailBadges { inset, ..default() },
            Node {
                flex_direction: FlexDirection::Row,
                flex_shrink: 0.0,
                margin: UiRect {
                    top: pt(top),
                    bottom: pt(-top),
                    ..default()
                },
                display: Display::None,
                ..default()
            },
        )
    }
}

/// The title line of an item card: `title` takes the room the badge row leaves, and the badge
/// row follows it. Returns the badge row, which carries `badges`.
pub(crate) fn spawn_title_row(
    parent: &mut ChildSpawnerCommands,
    inset: TitleInset,
    badges: impl Bundle,
    title: impl FnOnce(&mut ChildSpawnerCommands),
) -> Entity {
    let mut row_badges = Entity::PLACEHOLDER;
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            column_gap: pt(TITLE_GAP_PX),
            min_width: pt(0.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: pt(0.0),
                min_width: pt(0.0),
                overflow: Overflow::clip_x(),
                ..default()
            })
            .with_children(title);
            row_badges = row.spawn((badges, DetailBadges::node(inset))).id();
        });
    row_badges
}

pub struct DetailBadgesPlugin;

impl Plugin for DetailBadgesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, draw_detail_badges);
    }
}

/// Rebuilds rows when the inputs, the selected provider, or DAT source availability change.
/// Unavailable client art uses a text fallback.
fn draw_detail_badges(
    mut commands: Commands,
    selection: Option<Res<HudCursorArt>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    mut rows: Query<(Entity, &mut DetailBadges, &mut Node)>,
) {
    let selection = selection.as_deref().copied().unwrap_or_default();
    let dat_ready = atlas.is_some() && dat_root.as_ref().is_some_and(|d| d.0.is_some());
    let mut atlas = atlas.filter(|_| dat_root.as_ref().is_some_and(|d| d.0.is_some()));
    for (row, mut state, mut node) in &mut rows {
        let key = (state.input, selection, dat_ready);
        if state.drawn == Some(key) {
            continue;
        }
        state.drawn = Some(key);
        commands.entity(row).despawn_children();
        let badge_row = badge_row(&state.input);
        let right = right_edge(&badge_row);
        let display = if right.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let Some(right) = right else {
            continue;
        };
        let margin = pt(right - state.inset.right);
        if node.margin.right != margin {
            node.margin.right = margin;
        }
        let mut cells = Vec::new();
        if badge_row.alt {
            cells.push((Some(Badge::Alt), overlap_margin(cells.len())));
        }
        for slot in &badge_row.run {
            cells.push((*slot, overlap_margin(cells.len())));
        }
        for (slot, margin) in cells {
            let Some(badge) = slot else {
                commands.entity(row).with_children(|r| {
                    r.spawn(Node {
                        width: pt(BADGE_PX),
                        height: pt(BADGE_PX),
                        margin,
                        ..default()
                    });
                });
                continue;
            };
            let owned = selection == HudCursorArt::Owned
                && matches!(badge, Badge::Aug | Badge::Rare | Badge::Ex);
            if owned {
                commands
                    .entity(row)
                    .with_children(|r| spawn_owned_badge(r, badge, margin));
                continue;
            }
            let art = match (atlas.as_mut(), dat_root.as_ref()) {
                (Some(atlas), Some(dat_root)) => {
                    atlas.ensure_element(BADGE_LIST, badge.art(), dat_root, &mut images)
                }
                _ => None,
            };
            let cell = Node {
                width: pt(BADGE_PX),
                height: pt(BADGE_PX),
                margin,
                ..default()
            };
            commands.entity(row).with_children(|r| match art {
                Some(quads) => {
                    r.spawn(cell)
                        .with_children(|c| spawn_element_quads(c, quads, additive.as_deref_mut()));
                }
                None => {
                    r.spawn((
                        Text::new(badge.label()),
                        crate::hud::style::text_font(10.0),
                        TextColor(crate::hud::style::theme::TEXT),
                        Node {
                            margin,
                            ..default()
                        },
                    ));
                }
            });
        }
    }
}

/// Each badge after the first pulls left into the badge before it.
fn overlap_margin(index: usize) -> UiRect {
    if index == 0 {
        UiRect::default()
    } else {
        UiRect::left(style::space::BADGE_OVERLAP.times(-1.0).val())
    }
}

fn spawn_owned_badge(parent: &mut ChildSpawnerCommands, badge: Badge, margin: UiRect) {
    let size = style::Length::points(BADGE_PX);
    let color = match badge {
        Badge::Rare => Color::Srgba(css::LIGHT_YELLOW),
        Badge::Ex => Color::Srgba(css::PALE_GREEN),
        Badge::Aug => Color::Srgba(css::PINK),
        _ => unreachable!(),
    };
    parent
        .spawn((
            OwnedDetailBadge,
            Node {
                width: size.val(),
                height: size.val(),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::MAX,
                margin,
                ..default()
            },
            BackgroundColor(color),
            Pickable::IGNORE,
        ))
        .with_children(|circle| {
            circle.spawn((
                Text::new(badge.label()),
                style::text_font(style::Length::points(6.5)),
                TextColor(Color::BLACK),
                TextLayout::no_wrap(),
                Pickable::IGNORE,
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ui::UiGlobalTransform;

    fn item(item_no: u16, item_type: u8, flags: u16) -> BadgeInput {
        BadgeInput {
            item_no,
            item_type,
            flags,
            ..Default::default()
        }
    }

    fn labels(input: &BadgeInput) -> Vec<Badge> {
        badge_row(input).badges().collect()
    }

    #[test]
    fn observed_items_carry_their_badges() {
        assert_eq!(labels(&item(17008, 0, 0x7850)), [Badge::Alt, Badge::Ex]);
        assert_eq!(labels(&item(18924, 4, 0x7840)), [Badge::Ex]);
        assert_eq!(
            labels(&item(138, 5, 0xF050)),
            [Badge::Alt, Badge::Rare, Badge::Ex]
        );
        assert_eq!(labels(&item(1404, 5, 0xB054)), [Badge::Alt, Badge::Rare]);
        assert_eq!(labels(&item(1488, 0, 0x3050)), [Badge::Alt]);
        assert_eq!(labels(&item(86, 0, 0x8000)), [Badge::Rare]);
        assert_eq!(labels(&item(16535, 4, 0x0824)), []);
        assert!(badge_row(&item(16535, 4, 0x0824)).is_empty());
    }

    #[test]
    fn an_augmented_instance_reads_aug_and_the_sub_kind_ex() {
        let mut knife = item(16509, 4, 0x7854);
        assert_eq!(labels(&knife), [Badge::Alt, Badge::Ex]);
        // Sub-kind 0x03 adds Aug and Ex; 0x0800 without 0x0001 hides Alt.
        knife.augment = [0x02, 0x03];
        assert_eq!(labels(&knife), [Badge::Aug, Badge::Ex]);

        // Condemners carries 0x0001, so Alt stays left of the run.
        let mut condemners = item(20505, 5, 0x7851);
        condemners.augment = [0x02, 0x03];
        assert_eq!(labels(&condemners), [Badge::Alt, Badge::Aug, Badge::Ex]);
    }

    #[test]
    fn sub_kind_bits_control_ex_and_the_reserved_slot() {
        // Bit 0x02 adds Ex; Ex is not drawn twice when flags already carry it.
        let mut input = item(12448, 5, 0x0800);
        input.augment = [0x02, 0x03];
        assert_eq!(labels(&input), [Badge::Aug, Badge::Ex]);
        input.flags = flag::EX;
        assert_eq!(labels(&input), [Badge::Aug, Badge::Ex]);

        // Bit 0x01 alone shows Aug and reserves an empty Ex cell.
        input.flags = 0x0800;
        input.augment = [0x02, 0x01];
        let row = badge_row(&input);
        assert_eq!(labels(&input), [Badge::Aug]);
        assert_eq!(row.run, [Some(Badge::Aug), None]);
        assert_eq!(row.cell_count(), 2);

        // Bit 0x10 hides Aug for kind 2.
        input.augment = [0x02, 0x10];
        assert_eq!(labels(&input), []);

        // An excluded id never shows Aug for kind 2.
        let mut excluded = item(16607, 5, 0);
        excluded.augment = [0x02, 0x03];
        assert_eq!(labels(&excluded), []);

        // Kind 3 shows Aug and reads sub-kind bits for Ex.
        let mut kind3 = item(12448, 4, 0);
        kind3.augment = [0x03, 0x02];
        assert_eq!(labels(&kind3), [Badge::Aug, Badge::Ex]);

        // A DAT type word other than 4 or 5 never shows Aug.
        for item_type in [0, 3, 6] {
            let mut other = item(12448, item_type, 0);
            other.augment = [0x02, 0x03];
            assert_eq!(labels(&other), [], "type {item_type}");
        }
    }

    #[test]
    fn a_temporary_item_ends_its_row_with_tmp_and_hides_alt() {
        // Dusty potion (5431) carries flags 63040 (0xF640): Rare and Ex.
        let mut potion = item(5431, 0, 63040);
        assert_eq!(labels(&potion), [Badge::Rare, Badge::Ex]);
        potion.temporary = true;
        assert_eq!(labels(&potion), [Badge::Rare, Badge::Ex, Badge::Tmp]);

        let mut alt = item(17008, 0, 0x7850);
        alt.temporary = true;
        assert_eq!(labels(&alt), [Badge::Ex, Badge::Tmp]);
        assert!(!badge_row(&alt).alt);

        let empty = BadgeInput {
            temporary: true,
            ..Default::default()
        };
        assert_eq!(labels(&empty), [Badge::Tmp]);
    }

    #[test]
    fn alt_draws_one_cell_left_of_the_run() {
        let step = BADGE_PX - style::space::BADGE_OVERLAP.pt();
        let mut input = item(138, 5, 0xF050);
        let row = badge_row(&input);
        assert_eq!(row.run, [Some(Badge::Rare), Some(Badge::Ex)]);
        assert_eq!(
            row.badges().collect::<Vec<_>>(),
            [Badge::Alt, Badge::Rare, Badge::Ex]
        );
        // Alt-only and Alt-plus-run rows start one badge width left of the nominal start.
        let width =
            |row: &BadgeRow| row.cell_count() as f32 * step + style::space::BADGE_OVERLAP.pt();
        let alt_only = badge_row(&item(1488, 0, 0x3050));
        let alt_left = right_edge(&alt_only).unwrap() + width(&alt_only);
        assert_eq!(alt_left, RIGHT_PX + BADGE_PX + step);
        assert_eq!(right_edge(&row).unwrap() + width(&row), alt_left);
        // A run without Alt starts at the nominal start.
        input.flags = flag::RARE | flag::EX;
        let plain = badge_row(&input);
        assert_eq!(
            right_edge(&plain).unwrap() + width(&plain),
            RIGHT_PX + BADGE_PX
        );
    }

    #[test]
    fn real_dat_badge_art_resolves() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dat_root = UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        for badge in [Badge::Aug, Badge::Rare, Badge::Ex, Badge::Tmp, Badge::Alt] {
            let Some(quads) = atlas.ensure_element(BADGE_LIST, badge.art(), &dat_root, &mut images)
            else {
                // Older installs lack the `menu    itm2genr` art; Alt falls back to text.
                assert_eq!(badge, Badge::Alt, "{badge:?} art");
                continue;
            };
            assert_eq!(quads.len(), 1);
            assert_eq!(quads[0].rect, Rect::new(0.0, 0.0, BADGE_PX, BADGE_PX));
            assert!(quads[0].additive());
        }
    }

    #[test]
    fn a_row_redraws_only_when_its_inputs_change() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_plugins(DetailBadgesPlugin);
        let row = app
            .world_mut()
            .spawn(DetailBadges::node(TitleInset::CARD))
            .id();
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().input = item(17008, 0, 0x7850);
        app.update();
        let count = |app: &App| app.world().get::<Children>(row).map_or(0, |c| c.len());
        assert_eq!(count(&app), 2, "Alt fallback and owned Ex without the DAT");
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().input = BadgeInput::default();
        app.update();
        assert_eq!(count(&app), 0);
    }

    #[test]
    fn owned_badges_need_no_dat_and_preserve_unrelated_roles_and_row_lifetime() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_plugins(DetailBadgesPlugin);
        let row = app
            .world_mut()
            .spawn(DetailBadges::node(TitleInset::CARD))
            .id();
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().input =
            item(86, 0, flag::RARE | flag::EX);
        app.update();
        let children = app
            .world()
            .get::<Children>(row)
            .unwrap()
            .iter()
            .collect::<Vec<_>>();
        assert_eq!(children.len(), 2);
        assert!(children
            .iter()
            .all(|id| app.world().get::<OwnedDetailBadge>(*id).is_some()));
        let labels = |app: &mut App| {
            app.world_mut()
                .query::<&Text>()
                .iter(app.world())
                .map(|text| text.as_str().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&mut app), ["Rare", "Ex"]);
        app.update();
        assert_eq!(
            app.world()
                .get::<Children>(row)
                .unwrap()
                .iter()
                .collect::<Vec<_>>(),
            children
        );
        app.insert_resource(HudCursorArt::ClientDat);
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&OwnedDetailBadge>()
                .iter(app.world())
                .count(),
            0
        );
        assert_eq!(labels(&mut app), ["Rare", "Ex"]);
        app.world_mut().remove_resource::<HudCursorArt>();
        {
            let mut badges = app.world_mut().get_mut::<DetailBadges>(row).unwrap();
            badges.input = item(17008, 0, FLAG_ALT | flag::EX);
            badges.input.temporary = true;
        }
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&OwnedDetailBadge>()
                .iter(app.world())
                .count(),
            1
        );
        let mut current = labels(&mut app);
        current.sort();
        assert_eq!(current, ["Ex", "Tmp"]);
        let mut augmented = item(12448, 5, 0x0800);
        augmented.augment = [0x02, 0x03];
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().input = augmented;
        app.update();
        let mut current = labels(&mut app);
        current.sort();
        assert_eq!(current, ["Aug", "Ex"]);
        assert_eq!(
            app.world_mut()
                .query::<&OwnedDetailBadge>()
                .iter(app.world())
                .count(),
            2
        );
        app.world_mut().despawn(row);
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&OwnedDetailBadge>()
                .iter(app.world())
                .count(),
            0
        );
        assert!(labels(&mut app).is_empty());
    }

    #[test]
    fn rare_and_ex_switch_providers_and_recover_when_dat_arrives() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<UiElementAtlas>()
            .init_resource::<HudCursorArt>()
            .add_plugins(DetailBadgesPlugin);
        let row = app
            .world_mut()
            .spawn(DetailBadges::node(TitleInset::CARD))
            .id();
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().input = item(5431, 0, 63040);
        app.update();
        let owned = |app: &App| {
            app.world()
                .get::<Children>(row)
                .unwrap()
                .iter()
                .filter(|id| app.world().get::<OwnedDetailBadge>(*id).is_some())
                .filter_map(|id| app.world().get::<Children>(id))
                .flat_map(|children| children.iter())
                .filter_map(|id| {
                    app.world()
                        .get::<Text>(id)
                        .map(|text| text.as_str().to_owned())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(owned(&app), ["Rare", "Ex"]);
        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
        app.update();
        assert!(owned(&app).is_empty());
        app.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
        app.update();
        let children = app.world().get::<Children>(row).unwrap();
        assert_eq!(children.len(), 2);
        assert!(children
            .iter()
            .all(|id| app.world().get::<Children>(id).is_some()));
        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::Owned;
        app.update();
        assert_eq!(owned(&app), ["Rare", "Ex"]);
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().input = BadgeInput::default();
        app.update();
        assert!(app
            .world()
            .get::<Children>(row)
            .is_none_or(|c| c.is_empty()));
    }

    /// The laid-out rectangle in target pixels.
    fn rect(world: &World, entity: Entity) -> Rect {
        let computed = world.get::<ComputedNode>(entity).expect("laid out");
        let transform = world.get::<UiGlobalTransform>(entity).expect("laid out");
        Rect::from_center_size(transform.translation, computed.size())
    }

    struct Card {
        card: Rect,
        slot: Rect,
        badges: Rect,
        cells: Vec<Rect>,
        below: Rect,
    }

    const CARD_WIDTH: f32 = 366.0;
    const BORDER: f32 = 1.0;

    fn title_card(scale: f32, inset: TitleInset, title: &str, input: BadgeInput) -> Card {
        let mut app = crate::hud::icon_cell::tests::open_layout_app(UVec2::new(1280, 720));
        app.insert_resource(UiScale(scale))
            .add_plugins(DetailBadgesPlugin);
        crate::hud::icon_cell::tests::finish_plugins(&mut app);
        let world = app.world_mut();
        let card = world
            .spawn(Node {
                width: pt(CARD_WIDTH),
                flex_direction: FlexDirection::Column,
                border: UiRect::all(pt(BORDER)),
                padding: UiRect::axes(pt(inset.right), pt(inset.top)),
                ..default()
            })
            .id();
        let (mut badges, mut slot, mut below) = (
            Entity::PLACEHOLDER,
            Entity::PLACEHOLDER,
            Entity::PLACEHOLDER,
        );
        let title = title.to_string();
        let mut commands = world.commands();
        commands.entity(card).with_children(|card| {
            badges = spawn_title_row(card, inset, (), |t| {
                slot = t.target_entity();
                t.spawn((Text::new(title), style::text_font(13.0)));
            });
            below = card
                .spawn((Text::new("Below"), style::text_font(12.0)))
                .id();
        });
        world.flush();
        world.get_mut::<DetailBadges>(badges).unwrap().input = input;
        for _ in 0..4 {
            app.update();
        }
        let world = app.world();
        let cells = world
            .get::<Children>(badges)
            .map(|cells| cells.iter().map(|cell| rect(world, cell)).collect())
            .unwrap_or_default();
        Card {
            card: rect(world, card),
            slot: rect(world, slot),
            badges: rect(world, badges),
            cells,
            below: rect(world, below),
        }
    }

    const LONG_TITLE: &str = "An item whose name runs on well past the end of one line of its card";

    /// The most badges one row holds: with Alt, and with Tmp.
    fn full_rows() -> [BadgeInput; 2] {
        let mut alt = item(20505, 5, 0x7851 | flag::RARE);
        alt.augment = [0x02, 0x03];
        let mut temporary = alt;
        temporary.temporary = true;
        [alt, temporary]
    }

    #[test]
    fn the_title_and_badges_hold_their_order_at_each_ui_scale() {
        let [alt, temporary] = full_rows();
        let inputs = [
            BadgeInput::default(),
            item(86, 0, flag::RARE),
            alt,
            temporary,
        ];
        for scale in [1.0, 1.5, 2.0] {
            for inset in [TitleInset::CARD, TitleInset::MENU, TitleInset::BARE] {
                for title in ["Ring", LONG_TITLE] {
                    for input in inputs {
                        let drawn = title_card(scale, inset, title, input);
                        let case = format!("scale {scale} {inset:?} {title} {input:?}");
                        let slack = 0.5 * scale;
                        let inside = |part: Rect| {
                            part.min.x >= drawn.card.min.x - slack
                                && part.min.y >= drawn.card.min.y - slack
                                && part.max.x <= drawn.card.max.x + slack
                                && part.max.y <= drawn.card.max.y + slack
                        };
                        assert!(inside(drawn.slot), "{case}: title {:?}", drawn.slot);
                        assert!(inside(drawn.below), "{case}: below {:?}", drawn.below);
                        assert!(drawn.below.min.y >= drawn.slot.max.y - slack, "{case}");
                        for (index, &cell) in drawn.cells.iter().enumerate() {
                            assert!(inside(cell), "{case}: badge {cell:?}");
                            assert!(cell.min.x >= drawn.slot.max.x - slack, "{case}");
                            assert!(cell.max.y <= drawn.below.min.y + slack, "{case}");
                            if let Some(next) = drawn.cells.get(index + 1) {
                                assert!(next.min.x > cell.min.x, "{case}: order");
                            }
                        }
                        assert_eq!(drawn.cells.is_empty(), badge_row(&input).is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn a_long_title_wraps_in_the_room_the_badges_leave() {
        let input = item(86, 0, flag::RARE);
        let short = title_card(1.0, TitleInset::CARD, "Ring", input);
        let long = title_card(1.0, TitleInset::CARD, LONG_TITLE, input);
        assert!(long.slot.height() > short.slot.height() * 1.5);
        assert_eq!(long.badges, short.badges);
    }

    /// The badge row stands where it stood over the title: its right edge `right_edge` in from
    /// the card's inner edge and its top 3 below it, with the title ending 2 short of it.
    #[test]
    fn the_badge_row_keeps_its_place_at_scale_one() {
        let mut augmented = item(12448, 5, flag::RARE);
        augmented.augment = [0x02, 0x03];
        for inset in [TitleInset::CARD, TitleInset::MENU, TitleInset::BARE] {
            // Rare and Ex, then Aug before them: the run grows rightward.
            for (input, right, width) in [
                (item(86, 0, flag::RARE | flag::EX), 21.0, 31.0),
                (augmented, 6.0, 46.0),
            ] {
                let drawn = title_card(1.0, inset, "Ring", input);
                let inner_right = drawn.card.max.x - BORDER;
                let inner_top = drawn.card.min.y + BORDER;
                let case = format!("{inset:?} {input:?} {:?}", drawn.badges);
                assert!(
                    (drawn.badges.max.x - (inner_right - right)).abs() <= 1.0,
                    "{case}"
                );
                assert!(
                    (drawn.badges.min.y - (inner_top + TOP_PX)).abs() <= 1.0,
                    "{case}"
                );
                assert!((drawn.badges.width() - width).abs() <= 1.0, "{case}");
                assert!(
                    (drawn.slot.max.x - (drawn.badges.min.x - TITLE_GAP_PX)).abs() <= 1.0,
                    "{case}"
                );
            }
        }
    }
}
