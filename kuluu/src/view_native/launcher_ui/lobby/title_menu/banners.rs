//! Title expansion banners and version text: eleven Kuluu-drawn panels in
//! the reference order, each lit or dim from the account expansion mask.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use kuluu_render::hud::style::{space, text_size, theme, Length};

use crate::view_native::launcher_ui::OpenedLobby;

/// One title banner: its text and the expansion mask bit it represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Banner {
    pub name: &'static str,
    pub bit: u32,
}

/// The eleven banners in the reference order. Banner k stands for
/// expansion bit k+1.
pub(super) const BANNERS: [Banner; 11] = [
    Banner {
        name: "Rise of the Zilart",
        bit: 1 << 1,
    },
    Banner {
        name: "Chains of Promathia",
        bit: 1 << 2,
    },
    Banner {
        name: "Treasures of Aht Urhgan",
        bit: 1 << 3,
    },
    Banner {
        name: "Wings of the Goddess",
        bit: 1 << 4,
    },
    Banner {
        name: "A Crystalline Prophecy",
        bit: 1 << 5,
    },
    Banner {
        name: "A Moogle Kupo d'Etat",
        bit: 1 << 6,
    },
    Banner {
        name: "A Shantotto Ascension",
        bit: 1 << 7,
    },
    Banner {
        name: "Vision of Abyssea",
        bit: 1 << 8,
    },
    Banner {
        name: "Scars of Abyssea",
        bit: 1 << 9,
    },
    Banner {
        name: "Heroes of Abyssea",
        bit: 1 << 10,
    },
    Banner {
        name: "Seekers of Adoulin",
        bit: 1 << 11,
    },
];

/// The Rise of the Zilart bit, which the banners k=4..6 also need.
const ZILART_BIT: u32 = 1 << 1;

/// Whether banner `k` is lit: the registered mask `registered` and the
/// installed mask `installed` both have its bit. Banners k=4..6 also need
/// the Rise of the Zilart bit in both. A banner that is not lit is drawn dim.
pub(super) fn banner_lit(k: usize, registered: u32, installed: u32) -> bool {
    let needs = if (4..=6).contains(&k) {
        BANNERS[k].bit | ZILART_BIT
    } else {
        BANNERS[k].bit
    };
    registered & needs == needs && installed & needs == needs
}

/// The version line from an install patch stamp; `None` for an empty stamp.
pub(super) fn version_text(stamp: &str) -> Option<String> {
    (!stamp.is_empty()).then(|| format!("ver.{stamp}"))
}

/// A banner panel.
#[derive(Component)]
pub(super) struct TitleBanner;

/// The reference banner width, which holds the longest name on one line.
const BANNER_WIDTH: Length = Length::points(240.0);
/// The column's proportion of the screen, from the reference frame
/// (artifacts/implement-084c-w414/02-title.png): its top, its height and the
/// room to its right.
const COLUMN_TOP_PERCENT: f32 = 10.4;
const COLUMN_HEIGHT_PERCENT: f32 = 65.0;
const COLUMN_RIGHT_PERCENT: f32 = 6.25;
const DIM_TEXT_ALPHA: f32 = 0.45;
const DIM_EDGE_ALPHA: f32 = 0.25;

/// A text run in `color` at `size`; only a lit run casts a shadow.
fn banner_text(text: impl Into<String>, size: Length, color: Color, shadow: bool) -> impl Bundle {
    (
        Text::new(text.into()),
        TextFont {
            font_size: size.into(),
            ..default()
        },
        TextColor(color),
        TextShadow {
            color: if shadow {
                TextShadow::default().color
            } else {
                Color::NONE
            },
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// Spawns the banner column near the right edge of the title screen.
pub(super) fn spawn_banners(root: &mut ChildSpawnerCommands, opened: &OpenedLobby) {
    let registered = opened
        .0
        .lock()
        .ok()
        .and_then(|slot| slot.handle.as_ref().map(|h| h.key().excode_server))
        .unwrap_or(0);
    let installed = u32::from(kuluu_session::lobby_client::client_excode_client());
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            right: Val::Percent(COLUMN_RIGHT_PERCENT),
            top: Val::Percent(COLUMN_TOP_PERCENT),
            height: Val::Percent(COLUMN_HEIGHT_PERCENT),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            row_gap: space::GUTTER.times(3.5).val(),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|column| {
        for (k, banner) in BANNERS.iter().enumerate() {
            let lit = banner_lit(k, registered, installed);
            column
                .spawn((
                    TitleBanner,
                    // The reference rings over the expansion buttons.
                    Hovered::default(),
                    Node {
                        width: BANNER_WIDTH.val(),
                        // The banners share the column's height.
                        flex_grow: 1.0,
                        flex_basis: Val::ZERO,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        padding: UiRect::horizontal(space::GUTTER.times(2.0).val()),
                        border: UiRect::all(space::PANEL_COLUMN_GAP.val()),
                        border_radius: BorderRadius::all(space::MARGIN.val()),
                        ..default()
                    },
                    BackgroundColor(if lit {
                        theme::FRAME_BG
                    } else {
                        theme::FRAME_BG.with_alpha(0.35)
                    }),
                    BorderColor::all(if lit {
                        theme::FRAME_EDGE
                    } else {
                        theme::FRAME_EDGE.with_alpha(DIM_EDGE_ALPHA)
                    }),
                ))
                .with_children(|panel| {
                    let color = if lit {
                        theme::TEXT
                    } else {
                        theme::MUTED.with_alpha(DIM_TEXT_ALPHA)
                    };
                    panel.spawn((
                        banner_text(banner.name, text_size::BODY, color, lit),
                        TextLayout::no_wrap(),
                    ));
                });
        }
    });
}

/// Spawns the version line at the lower right of `area`, above the help bar.
pub(super) fn spawn_version(area: &mut ChildSpawnerCommands, stamp: Option<&str>) {
    let Some(text) = stamp.and_then(version_text) else {
        return;
    };
    area.spawn((
        Node {
            position_type: PositionType::Absolute,
            right: space::MARGIN.val(),
            bottom: space::MARGIN.val(),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|holder| {
        holder.spawn(banner_text(text, text_size::SMALL, theme::MUTED, true));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::text::LineBreak;

    /// The reference banners are 240 wide at 1280x720 and each name stands on
    /// one line (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
    #[test]
    fn each_banner_is_reference_wide_and_stays_on_one_line() {
        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|root| {
                    spawn_banners(root, &OpenedLobby::default());
                });
            })
            .unwrap();
        world.flush();
        let widths: Vec<Val> = world
            .query_filtered::<&Node, With<TitleBanner>>()
            .iter(&world)
            .map(|node| node.width)
            .collect();
        assert_eq!(widths, [Length::points(240.0).val(); 11]);
        let breaks: Vec<LineBreak> = world
            .query::<&TextLayout>()
            .iter(&world)
            .map(|layout| layout.linebreak)
            .collect();
        assert_eq!(breaks, [LineBreak::NoWrap; 11]);
    }

    /// The reference column spans rows 75 to 542 of 720, centred on column
    /// 1080 of 1280 (artifacts/implement-084c-w414/02-title.png).
    #[test]
    fn the_banner_column_takes_the_reference_place_and_height() {
        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|root| {
                    spawn_banners(root, &OpenedLobby::default());
                });
            })
            .unwrap();
        world.flush();
        let banners: Vec<(f32, Entity)> = world
            .query_filtered::<(&Node, &ChildOf), With<TitleBanner>>()
            .iter(&world)
            .map(|(node, parent)| (node.flex_grow, parent.parent()))
            .collect();
        assert!(banners.iter().all(|(grow, _)| *grow == 1.0), "{banners:?}");
        let column = world.get::<Node>(banners[0].1).unwrap();
        let (Val::Percent(top), Val::Percent(height), Val::Percent(right)) =
            (column.top, column.height, column.right)
        else {
            panic!("a proportional column, got {column:?}");
        };
        let ratios = [
            top * 7.2 / 75.0,
            height * 7.2 / 467.0,
            (1280.0 - right * 12.8 - 120.0) / 1080.0,
        ];
        for ratio in ratios {
            assert!((0.9..=1.1).contains(&ratio), "{ratios:?}");
        }
    }
}
