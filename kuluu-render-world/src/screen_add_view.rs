//! Draws [`ScreenAdd`]: a full-screen node whose material adds the colour to the frame.
//!
//! The node sits at the screen fade's depth, over the scene and under the HUD. It is spawned
//! for the process, like the fade overlay; the session-scoped state is [`ScreenAdd`], which
//! the cutscene control owner clears at every event exit.

use bevy::asset::embedded_asset;
use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
};
use bevy::render::RenderApp;
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{UiMaterial, UiMaterialKey, UiMaterialPlugin};

use crate::cutscene::{CutsceneSet, ScreenAdd, SCREEN_FADE_Z};
use kuluu_render_ui::hud_hide::HudHideExempt;

/// The colour added over the frame; see `screen_add.wesl`.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone, Default)]
pub struct ScreenAddMaterial {
    #[uniform(0)]
    pub color: Vec4,
}

impl UiMaterial for ScreenAddMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_world/screen_add.wesl".into()
    }

    fn specialize(descriptor: &mut RenderPipelineDescriptor, _key: UiMaterialKey<Self>) {
        let Some(fragment) = descriptor.fragment.as_mut() else {
            return;
        };
        for target in fragment.targets.iter_mut().flatten() {
            target.blend = Some(BlendState {
                color: BlendComponent {
                    src_factor: BlendFactor::One,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
                alpha: BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
            });
        }
    }
}

#[derive(Component)]
pub struct ScreenAddOverlay;

fn spawn_screen_add_overlay(
    mut commands: Commands,
    mut materials: ResMut<Assets<ScreenAddMaterial>>,
) {
    commands.spawn((
        ScreenAddOverlay,
        HudHideExempt,
        Node {
            position_type: PositionType::Absolute,
            top: Val::ZERO,
            left: Val::ZERO,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            display: Display::None,
            ..default()
        },
        MaterialNode(materials.add(ScreenAddMaterial::default())),
        GlobalZIndex(SCREEN_FADE_Z),
        Pickable::IGNORE,
    ));
}

fn apply_screen_add(
    add: Res<ScreenAdd>,
    mut materials: ResMut<Assets<ScreenAddMaterial>>,
    mut overlay: Query<(&MaterialNode<ScreenAddMaterial>, &mut Node), With<ScreenAddOverlay>>,
) {
    let [r, g, b] = add.color();
    let color = Vec4::new(r, g, b, 0.0);
    let want_display = if add.is_clear() {
        Display::None
    } else {
        Display::Flex
    };
    for (handle, mut node) in &mut overlay {
        if node.display != want_display {
            node.display = want_display;
        }
        if materials.get(&handle.0).is_some_and(|m| m.color != color) {
            if let Some(mut material) = materials.get_mut(&handle.0) {
                material.color = color;
            }
        }
    }
}

/// Presents [`ScreenAdd`]. Reads the colour; never drives it. Needs the render app, so a
/// headless app builds without it and the colour stays a control-side value.
pub struct ScreenAddPresentationPlugin;

impl Plugin for ScreenAddPresentationPlugin {
    fn build(&self, app: &mut App) {
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "screen_add.wesl");
        if !app.is_plugin_added::<UiMaterialPlugin<ScreenAddMaterial>>() {
            app.add_plugins(UiMaterialPlugin::<ScreenAddMaterial>::default());
        }
        app.add_systems(Startup, spawn_screen_add_overlay)
            .add_systems(Update, apply_screen_add.in_set(CutsceneSet::Presentation));
    }
}
