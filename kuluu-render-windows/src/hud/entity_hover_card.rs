use crate::hud::style::pt;
use bevy::prelude::*;
use kuluu_snapshot::EntityKind;

use super::chrome::{PanelChrome, PANEL_EDGE};
use super::typography::CatalogueItalic;
use crate::hud::style::{self, space, text_size, theme};
use kuluu_render_core::pointer_state::HoveredEntity;
use kuluu_render_core::pointer_state::MousePointer;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::Target;

/// Ordering label for the hover card update.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EntityHoverCardSet;

/// Draws a name and HP card beside the pointer over an actor.
///
/// The reference client draws no such card, so the baseline omits this
/// plugin. It reads [`HoveredEntity`] and owns no picking state: click
/// targeting is the same with or without it.
pub struct EntityHoverCardPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl EntityHoverCardPlugin {
    /// `schedule` spawns the card; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for EntityHoverCardPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HoveredEntity>()
            .init_resource::<Target>()
            .init_resource::<MousePointer>()
            .init_resource::<UiScale>()
            .add_systems(self.spawn_schedule, spawn_entity_hover_card)
            .add_systems(
                Update,
                update_entity_hover_card_system
                    .after(kuluu_render_core::schedule_sets::PointerSet::Hover)
                    .in_set(EntityHoverCardSet),
            );
    }
}

#[derive(Component)]
pub struct EntityHoverCard;

#[derive(Component)]
pub struct EntityHoverCardName;

#[derive(Component)]
pub struct EntityHoverCardHp;

const CARD_OFFSET_PX: Vec2 = Vec2::new(18.0, 18.0);
const CARD_MIN_WIDTH_PX: f32 = 140.0;

pub fn spawn_entity_hover_card(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EntityHoverCard,
            bevy::picking::Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: pt(-1000.0),
                top: pt(-1000.0),
                min_width: pt(CARD_MIN_WIDTH_PX),
                padding: UiRect::axes(
                    space::GUTTER.times(3.0).val(),
                    space::GUTTER.times(1.5).val(),
                ),
                border: UiRect::all(pt(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.val(),
                display: Display::None,
                ..default()
            },
            PanelChrome::PLAIN,
            BackgroundColor(Color::NONE),
            BorderColor::all(PANEL_EDGE),
            // Over the windows: a root without a `GlobalZIndex` draws under all of them.
            GlobalZIndex(style::WINDOW_Z + 1),
            ZIndex(i32::MAX - 1),
        ))
        .with_children(|p| {
            p.spawn((
                EntityHoverCardName,
                CatalogueItalic,
                bevy::picking::Pickable::IGNORE,
                Text::new(""),
                style::text_font(text_size::NAME),
                TextColor(theme::TEXT),
            ));
            p.spawn((
                EntityHoverCardHp,
                CatalogueItalic,
                bevy::picking::Pickable::IGNORE,
                Text::new(""),
                style::text_font(text_size::VALUE),
                TextColor(theme::MUTED),
            ));
        });
}

pub fn update_entity_hover_card_system(
    hovered: Res<HoveredEntity>,
    target: Res<Target>,
    state: Res<SceneState>,
    pointer: Res<MousePointer>,
    ui_scale: Res<UiScale>,
    mut card_q: Query<&mut Node, With<EntityHoverCard>>,
    mut name_q: Query<
        &mut Text,
        (
            With<EntityHoverCardName>,
            Without<EntityHoverCardHp>,
            Without<EntityHoverCard>,
        ),
    >,
    mut hp_q: Query<
        &mut Text,
        (
            With<EntityHoverCardHp>,
            Without<EntityHoverCardName>,
            Without<EntityHoverCard>,
        ),
    >,
) {
    let Ok(mut card) = card_q.single_mut() else {
        return;
    };

    let id = match hover_card_id(hovered.id, target.id, state.snapshot.self_char_id) {
        Some(id) => id,
        None => {
            if card.display != Display::None {
                card.display = Display::None;
            }
            return;
        }
    };

    let Some(ent) = state.snapshot.entities.iter().find(|e| e.id == id) else {
        if card.display != Display::None {
            card.display = Display::None;
        }
        return;
    };

    if card.display == Display::None {
        card.display = Display::Flex;
    }
    if let Some(pos) = pointer.cursor_pos {
        let ui_pos = (pos + CARD_OFFSET_PX) / ui_scale.0;
        let want_left = pt(ui_pos.x);
        let want_top = pt(ui_pos.y);
        if card.left != want_left {
            card.left = want_left;
        }
        if card.top != want_top {
            card.top = want_top;
        }
    }

    if let Ok(mut text) = name_q.single_mut() {
        let want = format_name(ent.name.as_deref(), ent.kind);
        if **text != want {
            **text = want;
        }
    }

    if let Ok(mut text) = hp_q.single_mut() {
        let want = match ent.hp_pct {
            Some(p) => format!("HP {p}%"),
            None => String::new(),
        };
        if **text != want {
            **text = want;
        }
    }
}

/// Hovering your own body still click-targets it, but the reference draws (unverified lead) no
/// mouse-over card for yourself; the current target's card is likewise
/// suppressed in favor of the target frame.
fn hover_card_id(hovered: Option<u32>, target: Option<u32>, self_id: Option<u32>) -> Option<u32> {
    let id = hovered?;
    if target == Some(id) || self_id == Some(id) {
        return None;
    }
    Some(id)
}

fn format_name(name: Option<&str>, kind: EntityKind) -> String {
    let n = name.unwrap_or("?");
    format!("{n}  [{}]", kind.tag())
}

#[cfg(test)]
mod plugin_tests {
    use super::*;

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    fn lucretia() -> kuluu_snapshot::Entity {
        serde_json::from_value(serde_json::json!({
            "id": 77, "act_index": 100, "kind": "npc", "name": "Lucretia",
            "pos": {"x": 3.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": 100,
            "bt_target_id": 0
        }))
        .unwrap()
    }

    fn displays(app: &mut App) -> Vec<Display> {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Node, With<EntityHoverCard>>();
        q.iter(world).map(|node| node.display).collect()
    }

    /// With the plugin, the card shows over an actor and hides when a zone
    /// change takes that actor out of the snapshot.
    #[test]
    fn the_plugin_shows_the_card_until_the_actor_leaves_the_scene() {
        let mut app = App::new();
        app.init_resource::<SceneState>();
        app.init_schedule(EnterGame);
        app.add_plugins(EntityHoverCardPlugin::new(EnterGame));
        app.world_mut().run_schedule(EnterGame);
        app.update();
        assert_eq!(displays(&mut app), [Display::None]);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![lucretia()];
        app.world_mut().resource_mut::<HoveredEntity>().id = Some(77);
        app.update();
        assert_eq!(displays(&mut app), [Display::Flex]);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .clear();
        app.update();
        assert_eq!(displays(&mut app), [Display::None]);
    }

    /// Only the `enhanced-entity-hover-card` feature puts the card in the
    /// HUD presentation group.
    #[test]
    fn the_card_joins_the_presentation_group_only_when_enhanced() {
        use bevy::app::PluginGroup;
        let group = crate::hud::presentation::HudPresentationPlugins::new(EnterGame).build();
        assert_eq!(
            group.enabled::<EntityHoverCardPlugin>(),
            cfg!(feature = "enhanced-entity-hover-card")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_takes_the_shared_chrome() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.run_system_once(spawn_entity_hover_card).unwrap();
        assert_eq!(
            world
                .query_filtered::<(), (With<EntityHoverCard>, With<PanelChrome>)>()
                .iter(&world)
                .count(),
            1
        );
        assert!(world
            .query::<&BorderColor>()
            .iter(&world)
            .all(|edge| *edge != BorderColor::all(theme::FRAME_EDGE)));
        assert!(world
            .query::<&BackgroundColor>()
            .iter(&world)
            .all(|fill| fill.0 != theme::FRAME_BG));
    }

    #[test]
    fn self_hover_shows_no_card() {
        assert_eq!(hover_card_id(Some(7), None, Some(7)), None);
        assert_eq!(hover_card_id(Some(42), None, Some(7)), Some(42));
        assert_eq!(hover_card_id(Some(42), Some(42), Some(7)), None);
        assert_eq!(hover_card_id(None, None, Some(7)), None);
    }

    #[test]
    fn name_format_uses_kind_tag() {
        assert_eq!(format_name(Some("Mandy"), EntityKind::Mob), "Mandy  [mob]");
        assert_eq!(format_name(None, EntityKind::Pc), "?  [pc]");
    }
}
