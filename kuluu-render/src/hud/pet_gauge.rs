//! The own pet gauge: the pet's name over a short HP bar, sitting on the chat
//! log window's top edge at its right end while the pet is out. It rises with
//! the log height (docs/ranged-ammo-pet-commands-register-f6s0-22-implement-d933-w13-20261213.json). The reference removes it when
//! the pet is released (docs/smn-pet-commands-paired-observations-implement-c262-w49-20261212.json).

use bevy::prelude::*;

use crate::hud::chat_panel::ChatPanelGroup;
use crate::hud::gauge::{Gauge, GaugeKind};
use crate::hud::style::{self, space, theme};
use crate::snapshot::SceneState;

/// Shows the own pet's name and HP bar above the chat log window.
pub struct PetGaugePlugin;

impl Plugin for PetGaugePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (attach_pet_gauge, update_pet_gauge).chain());
    }
}

#[derive(Component)]
struct PetGaugeRoot;
#[derive(Component)]
struct PetGaugeName;
#[derive(Component)]
struct PetGaugeFillNode;

/// Hangs the gauge off the chat log group's top-right corner once it exists.
fn attach_pet_gauge(
    mut commands: Commands,
    groups: Query<Entity, With<ChatPanelGroup>>,
    existing: Query<(), With<PetGaugeRoot>>,
) {
    if !existing.is_empty() {
        return;
    }
    let Some(group) = groups.iter().next() else {
        return;
    };
    commands.entity(group).with_children(|group| {
        group
            .spawn((
                PetGaugeRoot,
                bevy::picking::Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    bottom: Val::Percent(100.0),
                    right: Val::Px(0.0),
                    margin: UiRect::bottom(space::GUTTER.val()),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    display: Display::None,
                    ..default()
                },
            ))
            .with_children(|root| {
                style::spawn_outlined(
                    root,
                    Node::default(),
                    PetGaugeName,
                    "",
                    style::text_size::VALUE,
                    theme::TITLE,
                );
                let parts = Gauge::new(GaugeKind::Hp, 1.0, 100.0).spawn(root);
                root.commands().entity(parts.fill).insert(PetGaugeFillNode);
            });
    });
}

/// The own pet's name and HP percent, while the session reports it up.
pub(crate) fn own_pet(snap: &kuluu_snapshot::SceneSnapshot) -> Option<(&str, u8)> {
    let targid = snap.self_pet_targid?;
    let pet = snap.entities.iter().find(|e| e.act_index == targid)?;
    Some((pet.name.as_deref()?, pet.hp_pct.unwrap_or(100)))
}

fn update_pet_gauge(
    state: Res<SceneState>,
    mut root: Query<&mut Node, (With<PetGaugeRoot>, Without<PetGaugeFillNode>)>,
    mut name: Query<&mut Text, With<PetGaugeName>>,
    mut fill: Query<&mut Node, (With<PetGaugeFillNode>, Without<PetGaugeRoot>)>,
) {
    let pet = own_pet(&state.snapshot);
    if let Ok(mut node) = root.single_mut() {
        let display = if pet.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let Some((pet_name, pct)) = pet else {
        return;
    };
    if let Ok(mut text) = name.single_mut() {
        if text.0 != pet_name {
            text.0 = pet_name.to_string();
        }
    }
    if let Ok(mut node) = fill.single_mut() {
        let width = Val::Percent(f32::from(pct).clamp(0.0, 100.0));
        if node.width != width {
            node.width = width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(act_index: u16, name: &str, hp_pct: Option<u8>) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: 1,
            act_index,
            kind: kuluu_snapshot::EntityKind::Pet,
            name: Some(name.into()),
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
        }
    }

    #[test]
    fn the_gauge_follows_the_own_pet_receipt() {
        let mut snap = kuluu_snapshot::SceneSnapshot {
            entities: vec![
                entity(0x10, "Moogle", Some(20)),
                entity(0x11, "Carbuncle", Some(64)),
            ],
            ..Default::default()
        };
        assert_eq!(own_pet(&snap), None);
        snap.self_pet_targid = Some(0x11);
        assert_eq!(own_pet(&snap), Some(("Carbuncle", 64)));
        snap.self_pet_targid = None;
        assert_eq!(own_pet(&snap), None);
    }
}
