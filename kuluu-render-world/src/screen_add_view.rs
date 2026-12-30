//! Draws the screen colours: one fullscreen pass that adds [`ScreenAdd`] to the finished
//! scene and then multiplies it by the [`ScreenFade`] tint, both in display encoding, as the
//! reference does (docs/event-screen-add-encoding-paired-implement-b978-w24-20261222.json).
//!
//! The pass runs in the processed-frame chain, over the scene and nameplates and under the
//! HUD. The session-scoped state is [`ScreenFade`] and [`ScreenAdd`], which the cutscene
//! control owner clears at every session exit.

use bevy::asset::embedded_asset;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::ecs::{schedule::ScheduleConfigs, system::BoxedSystem};
use bevy::prelude::*;
use bevy::render::{extract_component::ExtractComponent, render_resource::ShaderType, RenderApp};
use bevy::shader::ShaderRef;

use crate::camera::OperatorCamera;
use crate::cutscene::{CutsceneSet, FrameFade, ScreenAdd, ScreenFade, SCREEN_TINT_IDENTITY};
use kuluu_render_core::processed_frame_order::{
    configure_processed_frame_order, ProcessedFramePass,
};

/// The fullscreen pass on the scene camera. The sync system adds it only while a screen
/// colour is set.
#[derive(Component, ExtractComponent, Clone, Copy, Debug, ShaderType, PartialEq)]
#[extract_app(RenderApp)]
pub struct ScreenColourPass {
    add: Vec4,
    tint: Vec4,
}

impl Default for ScreenColourPass {
    fn default() -> Self {
        Self {
            add: Vec4::ZERO,
            tint: Vec4::ONE,
        }
    }
}

impl ScreenColourPass {
    /// The display-space colour added, red first.
    pub fn add(&self) -> [f32; 3] {
        [self.add.x, self.add.y, self.add.z]
    }

    /// The display-space multiplier applied after the add, red first.
    pub fn tint(&self) -> [f32; 3] {
        [self.tint.x, self.tint.y, self.tint.z]
    }

    /// The pass that draws `fade` and `add`, or `None` when it would change no pixel.
    /// The fade's alpha does not enter the multiply.
    fn of(fade: &ScreenFade, add: &ScreenAdd) -> Option<Self> {
        if fade.is_clear() && add.is_clear() {
            return None;
        }
        let [r, g, b] = add.color();
        let [tr, tg, tb, _] = if fade.is_clear() {
            SCREEN_TINT_IDENTITY
        } else {
            fade.tint()
        };
        Some(Self {
            add: Vec4::new(r, g, b, 0.0),
            tint: Vec4::new(tr, tg, tb, 1.0),
        })
    }
}

impl FullscreenMaterial for ScreenColourPass {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_world/screen_add.wesl".into()
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(ProcessedFramePass::ScreenAdd)
    }
}

fn sync_screen_colour(
    fade: Res<ScreenFade>,
    add: Option<Res<ScreenAdd>>,
    mut commands: Commands,
    cameras: Query<(Entity, Option<&ScreenColourPass>), With<OperatorCamera>>,
) {
    let no_add = ScreenAdd::default();
    let wanted = ScreenColourPass::of(&fade, add.as_deref().unwrap_or(&no_add));
    for (camera, current) in &cameras {
        match (wanted, current) {
            (Some(pass), Some(current)) if *current == pass => {}
            (Some(pass), _) => {
                commands.entity(camera).insert(pass);
            }
            (None, Some(_)) => {
                commands.entity(camera).remove::<ScreenColourPass>();
            }
            (None, None) => {}
        }
    }
}

/// The full-window node that draws [`FrameFade`] over the HUD and windows.
#[derive(Component)]
struct FrameColourOverlay;

/// The UI colour that multiplies the displayed frame by the grey level of `tint`, or `None`
/// when it would change no pixel. UI blends in linear light, so a darkening takes the linear
/// value of the level for its alpha. A level above 1 lays white over the frame.
fn frame_overlay_colour(tint: [f32; 4]) -> Option<Color> {
    let level = ((tint[0] + tint[1] + tint[2]) / 3.0).max(0.0);
    if level < 1.0 {
        let kept = LinearRgba::from(Srgba::new(level, level, level, 1.0)).red;
        Some(LinearRgba::BLACK.with_alpha(1.0 - kept).into())
    } else if level > 1.0 {
        Some(LinearRgba::WHITE.with_alpha((level - 1.0).min(1.0)).into())
    } else {
        None
    }
}

fn sync_frame_colour(
    frame: Option<Res<FrameFade>>,
    mut commands: Commands,
    mut overlays: Query<(Entity, &mut BackgroundColor), With<FrameColourOverlay>>,
) {
    let wanted = frame.and_then(|frame| frame_overlay_colour(frame.tint()));
    match (wanted, overlays.single_mut()) {
        (Some(colour), Ok((_, mut current))) => {
            current.set_if_neq(BackgroundColor(colour));
        }
        (Some(colour), Err(_)) => {
            commands.spawn((
                FrameColourOverlay,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(colour),
                GlobalZIndex(i32::MAX),
                // The frame colour covers the whole frame, also while the HUD is hidden, and
                // takes no pointer input from what it covers.
                kuluu_render_ui::hud_hide::HudHideExempt,
                Pickable::IGNORE,
            ));
        }
        (None, Ok((entity, _))) => commands.entity(entity).despawn(),
        (None, Err(_)) => {}
    }
}

/// Presents [`ScreenFade`], [`ScreenAdd`] and [`FrameFade`]. Reads the colours; never drives
/// them.
pub struct ScreenFadePresentationPlugin;

impl Plugin for ScreenFadePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (sync_screen_colour, sync_frame_colour).in_set(CutsceneSet::Presentation),
        );
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "screen_add.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<ScreenColourPass>::default());
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            configure_processed_frame_order(render_app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutscene::{FadeProgram, FadeStep};
    use ffxi_dat::scheduler::ScreenColor;

    // Event DAT 30904 `fdos` lands on black and `fdis` on identity.
    #[test]
    fn the_frame_overlay_covers_at_black_and_leaves_at_identity() {
        let black = frame_overlay_colour([0.0, 0.0, 0.0, 1.0]).expect("black overlay");
        assert_eq!(black.to_srgba().alpha, 1.0);
        assert_eq!(frame_overlay_colour(SCREEN_TINT_IDENTITY), None);
        let half = frame_overlay_colour([0.5, 0.5, 0.5, 1.0]).expect("half overlay");
        assert!((0.7..0.85).contains(&half.to_srgba().alpha), "{half:?}");
    }

    /// The arithmetic of `screen_add.wesl` on one display-encoded pixel.
    fn drawn(pass: Option<ScreenColourPass>, scene: [f32; 3]) -> [f32; 3] {
        let pass = pass.unwrap_or_default();
        let (add, tint) = (pass.add(), pass.tint());
        std::array::from_fn(|i| ((scene[i] + add[i]).clamp(0.0, 1.0) * tint[i]).clamp(0.0, 1.0))
    }

    fn fade_at(rgba: [u8; 4]) -> ScreenFade {
        let mut fade = ScreenFade::default();
        fade.start(&FadeProgram {
            steps: vec![FadeStep {
                start_secs: 0.0,
                duration_secs: 0.0,
                dest: ScreenColor { rgba }.tint(),
            }],
        });
        fade.tick(1.0);
        fade
    }

    fn assert_near(got: [f32; 3], want: [f32; 3]) {
        for i in 0..3 {
            assert!((got[i] - want[i]).abs() < 1e-3, "{got:?} != {want:?}");
        }
    }

    /// Zone 48 event 5 `lam0`, then stages that brighten a channel.
    #[test]
    fn each_channel_of_the_scene_takes_its_own_multiplier() {
        for (rgba, scene, want) in [
            ([143, 91, 97, 128], [0.5; 3], [0.559, 0.355, 0.379]),
            ([160, 120, 90, 128], [0.4; 3], [0.5, 0.375, 0.281]),
            ([170, 170, 170, 128], [0.6; 3], [0.797; 3]),
            ([170, 128, 128, 128], [0.9, 0.5, 0.5], [1.0, 0.5, 0.5]),
        ] {
            let pass = ScreenColourPass::of(&fade_at(rgba), &ScreenAdd::default());
            assert!(pass.is_some(), "{rgba:?} keeps the pass");
            assert_near(drawn(pass, scene), want);
        }
    }

    /// A grey stage multiplies the displayed values by its grey level, as the black overlay
    /// of [`ScreenFade::opacity`] did.
    #[test]
    fn a_neutral_grey_stage_darkens_by_its_opacity() {
        for level in [0, 32, 64, 96] {
            let fade = fade_at([level, level, level, 128]);
            let scene = [0.8, 0.5, 0.1];
            let pass = ScreenColourPass::of(&fade, &ScreenAdd::default());
            assert_near(
                drawn(pass, scene),
                scene.map(|c| c * (1.0 - fade.opacity())),
            );
        }
        let identity = fade_at([128, 128, 128, 0]);
        assert_eq!(ScreenColourPass::of(&identity, &ScreenAdd::default()), None);
    }

    #[test]
    fn a_black_fade_covers_a_white_add() {
        let mut add = ScreenAdd::default();
        add.drive([1.0; 3], 1.0, 0.0);
        add.tick(1.0);
        let pass = ScreenColourPass::of(&fade_at([0, 0, 0, 128]), &add);
        assert_eq!(drawn(pass, [0.3, 0.6, 0.9]), [0.0; 3]);
        let alone = ScreenColourPass::of(&ScreenFade::default(), &add);
        assert_eq!(drawn(alone, [0.3, 0.6, 0.9]), [1.0; 3]);
    }
}
