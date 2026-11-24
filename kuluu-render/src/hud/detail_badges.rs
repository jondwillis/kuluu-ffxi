//! Rare, Alt, Ex and Tmp badges at the top right of an item detail card
//! (kuluu-next-zdd.14.3). The reference draws them as `menu    windowps`
//! shape art instead of a text row: Hume M boots show Alt then Ex, the
//! Adventurer coupon shows Rare (artifacts/zdd15-detail-20261030 frames 16, 18),
//! and a temporary Dusty potion shows Rare, Ex, Tmp (docs/items-window-observations.md).

use bevy::prelude::*;

use crate::hud::item_detail::flag;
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
    Ex,
    /// From the item's bag, not its flags: temporary items.
    Tmp,
}

impl Badge {
    fn art(self) -> usize {
        match self {
            Badge::Rare => 294,
            Badge::Ex => 295,
            Badge::Tmp => 296,
            Badge::Alt => 842,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Badge::Rare => "Rare",
            Badge::Alt => "Alt",
            Badge::Ex => "Ex",
            Badge::Tmp => "Tmp",
        }
    }
}

/// Badges left to right. Alt before Ex is observed; Rare's place beside
/// Alt is not (no observed item carries both).
pub fn badges(flags: u16) -> Vec<Badge> {
    [
        (flag::RARE, Badge::Rare),
        (FLAG_ALT, Badge::Alt),
        (flag::EX, Badge::Ex),
    ]
    .into_iter()
    .filter(|&(bit, _)| flags & bit != 0)
    .map(|(_, badge)| badge)
    .collect()
}

/// [`badges`], then Tmp for an item in the temporary bag. Rare, Ex, Tmp is
/// observed; Tmp's place beside Alt is not.
pub fn item_badges(flags: u16, temporary: bool) -> Vec<Badge> {
    let mut out = badges(flags);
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
    drawn: Option<(u16, bool)>,
}

impl DetailBadges {
    /// Reserves title space for authored badges and wider text fallbacks.
    pub fn title_right_inset(&self, computed: &ComputedNode) -> f32 {
        let count = item_badges(self.flags, self.temporary).len();
        if count == 0 {
            return 0.0;
        }
        let width = computed.size().x * computed.inverse_scale_factor();
        RIGHT_PX + width.max(count as f32 * BADGE_PX) + 2.0
    }

    pub fn node() -> impl Bundle {
        (
            DetailBadges::default(),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(TOP_PX),
                right: Val::Px(RIGHT_PX),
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
                margin: UiRect::left(Val::Px(4.0)),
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

/// Rebuilds a row when its flags change. Without the menu DAT the badges
/// fall back to their names.
fn draw_detail_badges(
    mut commands: Commands,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    mut rows: Query<(Entity, &mut DetailBadges)>,
) {
    let mut atlas = atlas.filter(|_| dat_root.as_ref().is_some_and(|d| d.0.is_some()));
    for (row, mut state) in &mut rows {
        let key = (state.flags, state.temporary);
        if state.drawn == Some(key) {
            continue;
        }
        state.drawn = Some(key);
        commands.entity(row).despawn_children();
        for badge in item_badges(state.flags, state.temporary) {
            let art = match (atlas.as_mut(), dat_root.as_ref()) {
                (Some(atlas), Some(dat_root)) => {
                    atlas.ensure_element(BADGE_LIST, badge.art(), dat_root, &mut images)
                }
                _ => None,
            };
            let cell = Node {
                width: Val::Px(BADGE_PX),
                height: Val::Px(BADGE_PX),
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
                    ));
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observed_items_carry_their_badges() {
        // zdd15: Hume M boots 0x7850, Adventurer coupon 0x9004, Onion sword 0x1804.
        assert_eq!(badges(0x7850), [Badge::Alt, Badge::Ex]);
        assert_eq!(badges(0x9004), [Badge::Rare]);
        assert!(badges(0x1804).is_empty());
    }

    #[test]
    fn a_temporary_item_ends_its_row_with_tmp() {
        // Dusty potion (5431) carries flags 63040 (0xF640): Rare and Ex.
        assert_eq!(
            item_badges(63040, true),
            [Badge::Rare, Badge::Ex, Badge::Tmp]
        );
        assert_eq!(item_badges(63040, false), [Badge::Rare, Badge::Ex]);
        assert_eq!(item_badges(0, true), [Badge::Tmp]);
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
    fn a_row_redraws_only_when_its_flags_change() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_plugins(DetailBadgesPlugin);
        let row = app.world_mut().spawn(DetailBadges::node()).id();
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().flags = 0x7850;
        app.update();
        let count = |app: &App| app.world().get::<Children>(row).map_or(0, |c| c.len());
        assert_eq!(count(&app), 2, "Alt and Ex, as text without the DAT");
        app.world_mut().get_mut::<DetailBadges>(row).unwrap().flags = 0;
        app.update();
        assert_eq!(count(&app), 0);
    }
}
