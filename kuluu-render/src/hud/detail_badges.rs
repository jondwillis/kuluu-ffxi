//! Item flags and container state determine an ordered row of detail badges.
//! Rare and Ex support owned scalable marks and an explicit client-art selection.
//! Alt and Tmp retain DAT art with a text fallback.

use crate::hud::style::pt;
use bevy::color::palettes::css;
use bevy::prelude::*;

use crate::hud::item_detail::flag;
use crate::hud::{style, HudCursorArt};
use crate::ui_element_atlas::{
    spawn_element_quads, UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot,
};

const BADGE_LIST: &str = "menu    windowps";
const BADGE_PX: f32 = 16.0;
/// The last badge ends 36 px inside the card's right edge, 3 px below its top.
const RIGHT_PX: f32 = 36.0;
const TOP_PX: f32 = 3.0;

/// Item flag 0x0010: an Ex item that may still go to the account's other
/// characters (Hume M boots, flags 0x7850). The reference marks it "Alt".
const FLAG_ALT: u16 = 0x0010;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Rare,
    Alt,
    /// From the item instance's augments, not its flags.
    Aug,
    Ex,
    /// From the item's bag, not its flags: temporary items.
    Tmp,
}

#[derive(Component)]
struct OwnedDetailBadge;

impl Badge {
    fn art(self) -> usize {
        match self {
            Badge::Rare => 294,
            Badge::Ex => 295,
            Badge::Tmp => 296,
            Badge::Alt => 842,
            // No client art is known for Aug; it draws owned or as text.
            Badge::Aug => usize::MAX,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Badge::Rare => "Rare",
            Badge::Alt => "Alt",
            Badge::Aug => "Aug",
            Badge::Ex => "Ex",
            Badge::Tmp => "Tmp",
        }
    }
}

/// Badges left to right: Alt, Rare, Ex. The reference draws Alt one badge
/// width left of the Rare/Ex row (docs/item-badge-research-20261202.md), so
/// it reads first when an item carries all three flags.
pub fn badges(flags: u16) -> Vec<Badge> {
    [
        (FLAG_ALT, Badge::Alt),
        (flag::RARE, Badge::Rare),
        (flag::EX, Badge::Ex),
    ]
    .into_iter()
    .filter(|&(bit, _)| flags & bit != 0)
    .map(|(_, badge)| badge)
    .collect()
}

/// The instance adds Aug before the item flags and grants Ex. A temporary item adds Tmp last.
pub fn item_badges(flags: u16, temporary: bool, augmented: bool) -> Vec<Badge> {
    let mut out = badges(if augmented { flags | flag::EX } else { flags });
    if augmented {
        let at = usize::from(out.first() == Some(&Badge::Alt));
        out.insert(at, Badge::Aug);
    }
    if temporary {
        out.push(Badge::Tmp);
    }
    out
}

/// The badge row of one detail card; its owner writes the focused item's
/// flags, or 0 when nothing is focused, and whether it is a temporary item.
#[derive(Component, Default)]
pub struct DetailBadges {
    pub flags: u16,
    pub temporary: bool,
    /// The focused instance carries augment or Escutcheon detail.
    pub augmented: bool,
    drawn: Option<(u16, bool, bool, HudCursorArt, bool)>,
}

impl DetailBadges {
    /// Reserves title space for badge art and text fallbacks.
    pub fn title_right_inset(&self, computed: &ComputedNode) -> f32 {
        let count = item_badges(self.flags, self.temporary, self.augmented).len();
        if count == 0 {
            return 0.0;
        }
        let width = computed.size().x * computed.inverse_scale_factor();
        let row = count as f32 * BADGE_PX - (count - 1) as f32 * style::space::BADGE_OVERLAP.pt();
        RIGHT_PX + width.max(row) + 2.0
    }

    pub fn node() -> impl Bundle {
        (
            DetailBadges::default(),
            Node {
                position_type: PositionType::Absolute,
                top: pt(TOP_PX),
                right: pt(RIGHT_PX),
                flex_direction: FlexDirection::Row,
                ..default()
            },
        )
    }
}

impl DetailBadges {
    /// After the title in a card whose badge placement is unobserved
    /// (Auction, Check, Delivery, Shop, Equipment).
    pub fn inline() -> impl Bundle {
        (
            DetailBadges::default(),
            Node {
                flex_direction: FlexDirection::Row,
                margin: UiRect::left(pt(4.0)),
                ..default()
            },
        )
    }
}

pub struct DetailBadgesPlugin;

impl Plugin for DetailBadgesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, draw_detail_badges);
    }
}

/// Rebuilds rows when flags, the selected provider, or DAT source availability changes.
/// Unavailable client art uses a text fallback.
fn draw_detail_badges(
    mut commands: Commands,
    selection: Option<Res<HudCursorArt>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    mut rows: Query<(Entity, &mut DetailBadges)>,
) {
    let selection = selection.as_deref().copied().unwrap_or_default();
    let dat_ready = atlas.is_some() && dat_root.as_ref().is_some_and(|d| d.0.is_some());
    let mut atlas = atlas.filter(|_| dat_root.as_ref().is_some_and(|d| d.0.is_some()));
    for (row, mut state) in &mut rows {
        let key = (
            state.flags,
            state.temporary,
            state.augmented,
            selection,
            dat_ready,
        );
        if state.drawn == Some(key) {
            continue;
        }
        state.drawn = Some(key);
        commands.entity(row).despawn_children();
        for (index, badge) in item_badges(state.flags, state.temporary, state.augmented)
            .into_iter()
            .enumerate()
        {
            let margin = overlap_margin(index);
            let owned =
                selection == HudCursorArt::Owned && matches!(badge, Badge::Rare | Badge::Ex);
            if owned || (badge == Badge::Aug && selection == HudCursorArt::Owned) {
                commands
                    .entity(row)
                    .with_children(|r| spawn_owned_badge(r, badge, margin));
                continue;
            }
            let art = match (atlas.as_mut(), dat_root.as_ref()) {
                _ if badge == Badge::Aug => None,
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

/// Each badge after the first pulls left into the circle before it.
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

    #[test]
    fn observed_items_carry_their_badges() {
        // Hume M boots 0x7850, Adventurer coupon 0x9004, Onion sword 0x1804.
        assert_eq!(badges(0x7850), [Badge::Alt, Badge::Ex]);
        assert_eq!(badges(0x9004), [Badge::Rare]);
        assert!(badges(0x1804).is_empty());
    }

    #[test]
    fn all_three_flags_read_alt_rare_ex() {
        // Jeunoan Tree 138 carries flags 0xf050: Rare, Ex and Alt.
        assert_eq!(badges(0xF050), [Badge::Alt, Badge::Rare, Badge::Ex]);
        assert_eq!(badges(0xB054), [Badge::Alt, Badge::Rare]);
        assert_eq!(
            item_badges(0xF050, false, true),
            [Badge::Alt, Badge::Aug, Badge::Rare, Badge::Ex]
        );
    }

    #[test]
    fn a_temporary_item_ends_its_row_with_tmp() {
        // Dusty potion (5431) carries flags 63040 (0xF640): Rare and Ex.
        assert_eq!(
            item_badges(63040, true, false),
            [Badge::Rare, Badge::Ex, Badge::Tmp]
        );
        assert_eq!(item_badges(63040, false, false), [Badge::Rare, Badge::Ex]);
        assert_eq!(item_badges(0, true, false), [Badge::Tmp]);
    }

    #[test]
    fn real_dat_badge_art_resolves() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dat_root = UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        for badge in [Badge::Rare, Badge::Alt, Badge::Ex, Badge::Tmp] {
            let Some(quads) = atlas.ensure_element(BADGE_LIST, badge.art(), &dat_root, &mut images)
            else {
                // Older installs lack the `menu    itm2genr` art; Alt falls back to text.
                assert_eq!(badge, Badge::Alt, "{badge:?} art");
                continue;
            };
            assert_eq!(quads.len(), 1);
            assert_eq!(quads[0].rect, Rect::new(0.0, 0.0, BADGE_PX, BADGE_PX));
            assert!(quads[0].additive);
        }
    }

    #[test]
    fn an_augmented_instance_reads_aug_then_ex() {
        assert_eq!(item_badges(0x1804, false, true), [Badge::Aug, Badge::Ex]);
        assert_eq!(item_badges(0x1804, false, false), []);
        // Ex is not drawn twice when the item's own flags carry it.
        assert_eq!(item_badges(flag::EX, false, true), [Badge::Aug, Badge::Ex]);
        assert_eq!(
            item_badges(flag::RARE | flag::EX, false, true),
            [Badge::Aug, Badge::Rare, Badge::Ex]
        );
    }

    #[test]
    fn a_row_redraws_only_when_its_flags_change() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_plugins(DetailBadgesPlugin);
        let row = app.world_mut().spawn(DetailBadges::node()).id();
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().flags = 0x7850;
        app.update();
        let count = |app: &App| app.world().get::<Children>(row).map_or(0, |c| c.len());
        assert_eq!(count(&app), 2, "Alt fallback and owned Ex without the DAT");
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().flags = 0;
        app.update();
        assert_eq!(count(&app), 0);
    }

    #[test]
    fn owned_badges_need_no_dat_and_preserve_unrelated_roles_and_row_lifetime() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_plugins(DetailBadgesPlugin);
        let row = app.world_mut().spawn(DetailBadges::node()).id();
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().flags = flag::RARE | flag::EX;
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
            badges.flags = FLAG_ALT | flag::EX;
            badges.temporary = true;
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
        assert_eq!(current, ["Alt", "Ex", "Tmp"]);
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
        let row = app.world_mut().spawn(DetailBadges::node()).id();
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().flags = 63040;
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
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().flags = 0;
        app.update();
        assert!(app
            .world()
            .get::<Children>(row)
            .is_none_or(|c| c.is_empty()));
    }
}
