use std::collections::HashMap;

use bevy::prelude::*;
use kuluu_snapshot::{EntityKind, EntityLook};

use crate::camera::{nameplate_anchor, OperatorCamera};
use crate::components::{Nameplate, WorldEntity};
use crate::scene::NameplateLocator;
use crate::snapshot::SceneState;

/// Some NPC model classes suppress overhead names and target gauges independently of server flags.
/// The entity can remain visible and targetable.
pub(crate) fn model_suppresses_name(look: Option<&EntityLook>) -> bool {
    let Some(
        EntityLook::Standard { modelid }
        | EntityLook::Appearance { modelid }
        | EntityLook::InitializedAppearance { modelid },
    ) = look
    else {
        return false;
    };
    matches!(modelid,
        0x32..=0x3b | 0x974..=0x978 | 0x737..=0x746 | 0x9ba..=0x9be |
        0x3c0..=0x3c9 | 0x32e..=0x331 | 0x979..=0x97d | 0x9bf..=0x9c3)
}

/// Identifies labels whose visibility belongs to the screen-space UI path.
#[derive(Component)]
pub struct ScreenSpaceNameplate;

/// Visibility targets for UI labels, excluding world-space billboard presentation.
pub type ScreenSpaceNameplateVisibility<'w, 's> =
    Query<'w, 's, (&'static Nameplate, &'static mut Visibility), With<ScreenSpaceNameplate>>;

#[derive(Component)]
pub struct NameplateLabel {
    pub entity_id: u32,

    pub base_name: String,
}

#[derive(Component)]
pub struct NameplateCoord;

pub fn spawn_nameplate(
    commands: &mut Commands,
    entity_id: u32,
    kind: EntityKind,
    name: &str,
    color: Color,
) -> Entity {
    let owned = name.to_string();
    commands
        .spawn((
            crate::components::InGameEntity,
            crate::hud_hide::HudHideExempt,
            Nameplate { entity_id, kind },
            ScreenSpaceNameplate,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(-1000.0),
                left: Val::Px(-1000.0),

                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                NameplateLabel {
                    entity_id,
                    base_name: owned.clone(),
                },
                Text::new(owned),
                TextFont {
                    font_size: 12.0.into(),
                    ..default()
                },
                TextColor(color),
            ));

            p.spawn((
                NameplateCoord,
                Text::new(""),
                TextFont {
                    font_size: 10.0.into(),
                    ..default()
                },
                TextColor(Color::srgba(0.78, 0.78, 0.82, 0.85)),
            ));
        })
        .id()
}

pub fn format_label(base_name: &str, hp_pct: Option<u8>, kind: EntityKind) -> String {
    let show_hp = matches!(kind, EntityKind::Mob | EntityKind::Pet);
    match (show_hp, hp_pct) {
        (true, Some(pct)) => format!("{base_name} {pct}%"),
        _ => base_name.to_string(),
    }
}

pub fn format_coord(pos: Vec3) -> String {
    format!("{:.1} / {:.1} / {:.1}", pos.x, pos.y, pos.z)
}

/// Doors and namevis-hidden helpers carry no plate at all: retail shows no
/// floating name over a door in any state (verified against retail
/// 2026-08-26), and the door's name still shows in the target panel when
/// targeted. Suppression culls EXISTING plates as well as skipping new ones.
pub fn update_nameplates_system(
    state: Res<SceneState>,
    settings: Res<crate::graphics::settings::GraphicsSettings>,
    cam_q: Query<(&Camera, &Transform), (With<OperatorCamera>, Without<WorldEntity>)>,
    world_q: Query<
        (
            &Transform,
            &WorldEntity,
            Option<&NameplateLocator>,
            Has<crate::components::MountedRider>,
        ),
        Without<Nameplate>,
    >,
    mut nameplate_q: Query<(Entity, &Nameplate, &mut Node, &Children)>,
    mut label_q: Query<(&NameplateLabel, &mut Text), Without<NameplateCoord>>,
    mut coord_q: Query<&mut Text, (With<NameplateCoord>, Without<NameplateLabel>)>,
    mut commands: Commands,
    mut hp_by_id: Local<HashMap<u32, Option<u8>>>,
) {
    let Ok((camera, cam_t)) = cam_q.single() else {
        return;
    };
    let cam_global = GlobalTransform::from(*cam_t);

    // world_to_viewport is in the camera's target space = the off-screen image at
    // render scale; rescale to the native-res HUD (1.0 → no-op).
    let viewport_to_window = 1.0 / settings.render_scale();

    let mut pos_by_id: HashMap<u32, (Vec3, Option<Vec3>)> = HashMap::new();
    for (t, w, locator, mounted) in &world_q {
        pos_by_id.insert(w.id, (t.translation, nameplate_anchor(t, locator, mounted)));
    }

    let suppressed: std::collections::HashSet<u32> = state
        .snapshot
        .entities
        .iter()
        .filter(|e| {
            e.is_door() || e.overhead_name_hidden() || model_suppresses_name(e.look.as_ref())
        })
        .map(|e| e.id)
        .collect();

    // HP only changes with a snapshot; screen-space repositioning below still
    // runs every frame.
    let dirty = state.dirty;
    if dirty {
        hp_by_id.clear();
        for ent in &state.snapshot.entities {
            if ent.overhead_name_hidden()
                || ent.is_door()
                || model_suppresses_name(ent.look.as_ref())
            {
                continue;
            }
            hp_by_id.insert(ent.id, ent.hp_pct);
        }
    }

    for (ui_entity, np, mut node, children) in &mut nameplate_q {
        if suppressed.contains(&np.entity_id) {
            commands.entity(ui_entity).try_despawn();
            continue;
        }
        match pos_by_id.get(&np.entity_id) {
            Some(&(world_pos, Some(head))) => {
                node.display = Display::Flex;
                let (want_left, want_top) = match camera.world_to_viewport(&cam_global, head) {
                    Ok(screen) => (
                        Val::Px(screen.x * viewport_to_window - 40.0),
                        Val::Px(screen.y * viewport_to_window - 16.0),
                    ),
                    Err(_) => (Val::Px(-9999.0), Val::Px(-9999.0)),
                };
                if node.left != want_left || node.top != want_top {
                    node.left = want_left;
                    node.top = want_top;
                }

                // Retail+ gate: the "{name} {pct}%" suffix shares the billboard
                // bar's toggle (off by default); enhanced-mob-hp-under is its
                // compile-time half, so a persisted on from an enhanced build
                // can't light it in a plain one (nameplate_billboard.rs).
                #[cfg(feature = "enhanced-mob-hp-under")]
                let hp_pct = if settings.mob_hp_under {
                    hp_by_id.get(&np.entity_id).copied().flatten()
                } else {
                    None
                };
                #[cfg(not(feature = "enhanced-mob-hp-under"))]
                let hp_pct: Option<u8> = None;
                let coord_str = format_coord(world_pos);
                for child in children.iter() {
                    if let Ok((label, mut text)) = label_q.get_mut(child) {
                        if dirty {
                            let want = format_label(&label.base_name, hp_pct, np.kind);
                            if **text != want {
                                **text = want;
                            }
                        }
                    } else if let Ok(mut text) = coord_q.get_mut(child) {
                        if **text != coord_str {
                            **text = coord_str.clone();
                        }
                    }
                }
            }
            Some(&(_, None)) => {
                node.display = Display::None;
            }
            None => {
                commands.entity(ui_entity).try_despawn();
            }
        }
    }
}

#[cfg(test)]
mod visibility_tests {
    use super::model_suppresses_name;
    use kuluu_snapshot::EntityLook;

    fn npc_appearances(modelid: u16) -> [EntityLook; 3] {
        [
            EntityLook::Standard { modelid },
            EntityLook::Appearance { modelid },
            EntityLook::InitializedAppearance { modelid },
        ]
    }

    #[test]
    fn object_model_classes_suppress_names_without_a_server_flag() {
        for (first, last) in [
            (0x32, 0x3b),
            (0x974, 0x978),
            (0x737, 0x746),
            (0x9ba, 0x9be),
            (0x3c0, 0x3c9),
            (0x32e, 0x331),
            (0x979, 0x97d),
            (0x9bf, 0x9c3),
        ] {
            for modelid in first..=last {
                for look in npc_appearances(modelid) {
                    assert!(model_suppresses_name(Some(&look)), "look {look:?}");
                }
            }
        }
        for modelid in [
            0, 14, 49, 60, 813, 818, 959, 970, 1846, 1863, 1977, 2419, 2430, 2489, 2500,
        ] {
            for look in npc_appearances(modelid) {
                assert!(!model_suppresses_name(Some(&look)), "look {look:?}");
            }
        }
        assert!(!model_suppresses_name(None));
        assert!(!model_suppresses_name(Some(&EntityLook::Transport {
            size: 0,
            model_id: Some(51),
            animation_start: None,
            travel_secs: None
        })));
    }
}

#[cfg(test)]
mod ownership_tests {
    use super::*;
    use crate::nameplate_billboard::NameplateBillboard;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn screen_space_visibility_does_not_hide_or_reveal_billboards() {
        let mut world = World::new();
        let ui = world
            .run_system_once(|mut commands: Commands| {
                spawn_nameplate(
                    &mut commands,
                    1,
                    kuluu_snapshot::EntityKind::Pc,
                    "UI",
                    Color::WHITE,
                )
            })
            .unwrap();
        let mut boards = Vec::new();
        for (id, visibility) in [(1, Visibility::Visible), (2, Visibility::Hidden)] {
            boards.push(
                world
                    .spawn((
                        Nameplate {
                            entity_id: id,
                            kind: kuluu_snapshot::EntityKind::Pc,
                        },
                        NameplateBillboard {
                            entity_id: id,
                            kind: kuluu_snapshot::EntityKind::Pc,
                            base_name: "World".into(),
                            rastered: None,
                            last_alpha: 1.0,
                            next_key_check_frame: 0,
                        },
                        visibility,
                    ))
                    .id(),
            );
        }
        for desired in [Visibility::Hidden, Visibility::Inherited] {
            world
                .run_system_once(move |mut targets: ScreenSpaceNameplateVisibility| {
                    for (_, mut visibility) in &mut targets {
                        *visibility = desired;
                    }
                })
                .unwrap();
            assert_eq!(*world.get::<Visibility>(ui).unwrap(), desired);
            assert_eq!(
                *world.get::<Visibility>(boards[0]).unwrap(),
                Visibility::Visible
            );
            assert_eq!(
                *world.get::<Visibility>(boards[1]).unwrap(),
                Visibility::Hidden
            );
        }
        world.despawn(ui);
        world
            .run_system_once(|mut targets: ScreenSpaceNameplateVisibility| {
                assert!(targets.iter_mut().next().is_none());
            })
            .unwrap();
        assert_eq!(
            *world.get::<Visibility>(boards[0]).unwrap(),
            Visibility::Visible
        );
        assert_eq!(
            *world.get::<Visibility>(boards[1]).unwrap(),
            Visibility::Hidden
        );
    }
}
