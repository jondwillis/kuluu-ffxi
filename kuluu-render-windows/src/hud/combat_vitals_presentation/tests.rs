use super::*;
use crate::hud::combat_vitals::CombatResource;
use crate::hud::style::OutlineStroke;
use kuluu_render_ui::byte_space_ui::ByteSpaceUiQuad;

fn frame(hp: (u32, u8), mp: (u32, u8), tp: u32) -> CombatVitals {
    let resource = |(current, percentage)| CombatResource {
        current,
        percentage,
    };
    CombatVitals {
        self_id: 7,
        zone_generation: 3,
        target_id: 99,
        hp: resource(hp),
        mp: resource(mp),
        tp: CombatTp::new(tp),
    }
}

fn app(frame: CombatVitals) -> App {
    let mut app = App::new();
    app.insert_resource(CombatVitalsFrame(Some(frame)))
        .insert_resource(CombatVitalsPulseFrame {
            alpha: 128,
            ..default()
        })
        .add_systems(Update, (update_surface, passive_descendants).chain());
    app.update();
    app
}

fn show(app: &mut App, frame: CombatVitals) {
    app.world_mut().resource_mut::<CombatVitalsFrame>().0 = Some(frame);
    app.update();
}

fn root(app: &mut App) -> Entity {
    let mut query = app.world_mut().query_filtered::<Entity, With<Surface>>();
    query.single(app.world()).unwrap()
}

fn descendants(app: &mut App) -> Vec<Entity> {
    let root = root(app);
    let mut query = app.world_mut().query::<&Children>();
    let children = query.query(app.world());
    children.iter_descendants(root).collect()
}

/// Foreground text in tree order: label then value for each row.
fn texts(app: &mut App) -> Vec<String> {
    descendants(app)
        .into_iter()
        .filter(|entity| app.world().get::<OutlineStroke>(*entity).is_none())
        .filter_map(|entity| app.world().get::<Text>(entity).map(|text| text.0.clone()))
        .collect()
}

fn width(app: &App, entity: Entity) -> Val {
    app.world().get::<Node>(entity).unwrap().width
}

fn bands(app: &App, entity: Entity) -> BackgroundGradient {
    app.world()
        .get::<BackgroundGradient>(entity)
        .unwrap()
        .clone()
}

#[test]
fn rows_read_hp_mp_tp_with_plain_values() {
    let mut app = app(frame((1293, 100), (0, 0), 0));
    assert_eq!(texts(&mut app), ["HP", "1293", "MP", "0", "TP", "0"]);
    show(&mut app, frame((25, 73), (12, 46), 5000));
    assert_eq!(texts(&mut app), ["HP", "25", "MP", "12", "TP", "3000"]);
}

#[test]
fn fills_follow_the_supplied_percentages() {
    let mut app = app(frame((34, 100), (0, 0), 390));
    let root = root(&mut app);
    let surface = app.world().get::<Surface>(root).unwrap();
    let (hp, mp, tp, overlay) = (
        surface.hp_fill,
        surface.mp_fill,
        surface.tp_base[0],
        surface.tp_overlay[0],
    );
    assert_eq!(width(&app, hp), Val::Percent(100.0));
    assert_eq!(width(&app, mp), Val::Percent(0.0));
    assert_eq!(width(&app, tp), Val::Percent(39.0));
    assert_eq!(width(&app, overlay), Val::Percent(0.0));
    show(&mut app, frame((25, 73), (12, 46), 390));
    assert_eq!(width(&app, hp), Val::Percent(73.0));
    assert_eq!(width(&app, mp), Val::Percent(46.0));
}

#[test]
fn tp_layers_follow_the_tier_arithmetic() {
    for tp in [0, 999, 1000, 1500, 2000, 2999, 3000] {
        let value = CombatTp::new(tp);
        let layers = value.layers(64);
        let bar = TpBar::new(value, 64);
        assert_eq!(bar.base.tier, layers[0].tier, "{tp}");
        assert_eq!(bar.base.percent, layers[0].fraction() * 100.0, "{tp}");
        let steady = tp <= 1000 || tp == 2000;
        assert_eq!(bar.base.opacity, if steady { 1.0 } else { 0.5 }, "{tp}");
        assert_eq!(
            bar.overlay.map(|layer| (layer.tier, layer.percent)),
            layers
                .get(1)
                .map(|layer| (layer.tier, layer.fraction() * 100.0)),
            "{tp}"
        );
    }
    let bar = TpBar::new(CombatTp::new(1500), 128);
    assert_eq!((bar.base.tier, bar.base.percent), (TpTier::Low, 100.0));
    assert_eq!(bar.overlay.unwrap().tier, TpTier::Middle);
    assert_eq!(TpBar::new(CombatTp::new(3000), 255).base.opacity, 1.0);
}

#[test]
fn a_pulse_change_rewrites_only_the_base_shading() {
    let mut app = app(frame((34, 100), (0, 0), 1500));
    let before = descendants(&mut app);
    let root = root(&mut app);
    let surface = app.world().get::<Surface>(root).unwrap();
    let (base, overlay) = (surface.tp_base, surface.tp_overlay);
    assert_eq!(width(&app, base[0]), Val::Percent(100.0));
    assert!(matches!(width(&app, overlay[0]), Val::Percent(p) if (p - 49.9).abs() < 0.1));
    let (base_bands, overlay_bands) = (bands(&app, base[1]), bands(&app, overlay[1]));
    app.world_mut()
        .resource_mut::<CombatVitalsPulseFrame>()
        .alpha = 31;
    app.update();
    assert_eq!(self::root(&mut app), root);
    assert_eq!(descendants(&mut app), before);
    assert_ne!(bands(&app, base[1]), base_bands);
    assert_eq!(bands(&app, overlay[1]), overlay_bands);
}

#[test]
fn a_target_switch_keeps_the_panel_and_a_new_zone_or_no_frame_replaces_it() {
    let mut app = app(frame((34, 100), (0, 0), 0));
    let first = root(&mut app);
    let mut next = frame((34, 100), (0, 0), 0);
    next.target_id = 101;
    show(&mut app, next);
    assert_eq!(root(&mut app), first);
    next.zone_generation += 1;
    show(&mut app, next);
    let second = root(&mut app);
    assert_ne!(second, first);
    assert!(app.world().get_entity(first).is_err());
    app.world_mut().resource_mut::<CombatVitalsFrame>().0 = None;
    app.update();
    assert!(app.world().get_entity(second).is_err());
    show(&mut app, next);
    app.world_mut().remove_resource::<CombatVitalsPulseFrame>();
    app.update();
    let mut surfaces = app.world_mut().query::<&Surface>();
    assert_eq!(surfaces.iter(app.world()).count(), 0);
}

#[test]
fn the_panel_is_laid_out_in_scalable_units_and_draws_no_client_art() {
    let mut app = app(frame((34, 100), (12, 46), 1500));
    app.update();
    let root = root(&mut app);
    let node = app.world().get::<Node>(root).unwrap();
    assert!(matches!(node.width, Val::Rem(_)));
    assert_eq!(node.position_type, PositionType::Relative);
    assert_eq!(
        app.world().get::<HudPlace>(root),
        Some(&HudPlace::at(HudRegion::StatusIcons).order(HudRegion::VITALS_ORDER))
    );
    let all = descendants(&mut app);
    assert!(!all.is_empty());
    for entity in all {
        let world = app.world();
        assert!(world.get::<ImageNode>(entity).is_none());
        assert!(world.get::<ByteSpaceUiQuad>(entity).is_none());
        assert_eq!(world.get::<Pickable>(entity), Some(&Pickable::IGNORE));
    }
}

#[test]
fn tp_gauge_is_one_steady_full_bar_at_exact_1000_and_2000() {
    for (tp, colour) in [(1000, vitals::TP_FULL_1000), (2000, vitals::TP_FULL_2000)] {
        let bar = TpBar::new(CombatTp::new(tp), 40);
        assert_eq!(bar.base.percent, 100.0);
        assert_eq!(bar.base.opacity, 1.0, "pulse alpha must not apply at {tp}");
        assert_eq!(bar.overlay().percent, 0.0);
        assert_eq!(tier_color(bar.base.tier), rgb(colour));
    }
    for tp in [1073, 2073] {
        let bar = TpBar::new(CombatTp::new(tp), 40);
        assert!(bar.base.opacity < 1.0);
        assert!(bar.overlay.is_some());
    }
}

#[test]
fn tp_high_tint_is_lavender_with_red_close_to_green_and_blue_highest() {
    let [r, g, b] = vitals::TP_HIGH;
    assert!(b > r && b > g);
    assert!(r.abs_diff(g) <= 10, "red close to green");
    assert!(r >= 170, "lighter than the former periwinkle (138,162,251)");
}

#[test]
fn the_surface_takes_the_plain_panel_chrome() {
    let mut app = app(frame((34, 100), (0, 0), 390));
    let root = root(&mut app);
    let chrome = app.world().get::<chrome::PanelChrome>(root).unwrap();
    assert!(!chrome.follows_help_bar);
}
