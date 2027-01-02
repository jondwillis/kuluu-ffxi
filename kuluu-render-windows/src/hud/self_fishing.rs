use crate::hud::style::pt;
use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use kuluu_snapshot::{FishSize, FishingArrow, SelfFishing};

use kuluu_render_core::components::{IsSelf, MountedRider};
use kuluu_render_core::nameplate_locator::nameplate_anchor;
use kuluu_render_core::nameplate_locator::NameplateLocator;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;

#[derive(Component)]
pub struct FishingHudGauge;

#[derive(Component)]
pub struct FishingHudLabel;

#[derive(Component)]
pub struct FishingHudBarFill;

/// One direction cue. `true` is the left cue.
#[derive(Component)]
pub struct FishingHudCue(pub bool);

/// Gauge size as a share of the viewport height, so the layout scales with the window.
const GAUGE_WIDTH_VH: f32 = 18.9;
const GAUGE_HEIGHT_VH: f32 = 1.3;

/// Cue size and its horizontal and vertical centre, as viewport shares. The right cue mirrors
/// the left about the screen centre.
const CUE_SIZE_VH: f32 = 18.0;
const CUE_CENTRE_X_VW: f32 = 29.5;
const CUE_CENTRE_Y_VH: f32 = 41.0;

/// Height of the gauge above the actor's overhead anchor, in world units.
const GAUGE_RISE: f32 = 0.83;

/// Head height used when the self actor has no overhead anchor of its own (it carries no
/// nameplate).
const SELF_HEAD_HEIGHT: f32 = 1.9;

const CUE_TEXTURE_PX: u32 = 128;

const GAUGE_FILL: Color = Color::Srgba(Srgba::new(0.93, 0.5, 0.56, 1.0));
const GAUGE_TRACK: Color = Color::Srgba(Srgba::new(0.42, 0.52, 0.55, 0.9));
const GAUGE_EDGE: Color = Color::Srgba(Srgba::new(0.12, 0.14, 0.16, 0.9));
const GAUGE_LABEL: Color = Color::Srgba(Srgba::new(0.95, 0.95, 0.92, 1.0));
const CUE_SILVER: Color = Color::Srgba(Srgba::new(0.82, 0.93, 1.0, 0.8));
const CUE_GOLD: Color = Color::Srgba(Srgba::new(1.0, 0.82, 0.3, 0.85));

/// What the fishing presentation should show for a given snapshot state. Pure so the
/// snapshot to display mapping is unit-testable without a Bevy app.
#[derive(Debug, Clone, PartialEq)]
pub struct FishingHudModel {
    pub visible: bool,
    pub status: &'static str,
    /// Fish stamina fill fraction 0..=1, `None` until a fish is hooked
    /// (denominator is the s2c 0x115 `FishPacket::stamina` carried as
    /// `SelfFishing::fish_max`).
    pub bar: Option<f32>,
    pub arrow: Option<FishingArrow>,
}

impl FishingHudModel {
    pub const HIDDEN: Self = Self {
        visible: false,
        status: "",
        bar: None,
        arrow: None,
    };
}

pub fn compute_model(fishing: Option<&SelfFishing>) -> FishingHudModel {
    let Some(f) = fishing else {
        return FishingHudModel::HIDDEN;
    };
    // fish_max stays 0 through the cast/waiting phases (fsh0/fsh1, the looping
    // clips in `ffxi_actor::fishing_clip`) and turns nonzero once the 0x115
    // fish packet lands. The reference shows nothing while waiting for a bite.
    if f.fish_max == 0 {
        return FishingHudModel::HIDDEN;
    }
    FishingHudModel {
        visible: true,
        // The reference names the gauge from the hook-size message and reads "Fish"
        // when none arrives (observed with an item hook).
        status: f.size.map_or("Fish", FishSize::label),
        bar: Some((f.fish_hp as f32 / f.fish_max as f32).clamp(0.0, 1.0)),
        arrow: f.arrow,
    }
}

/// Silver for a regular cue and gold for a golden one.
pub fn cue_tint(arrow: FishingArrow) -> Color {
    if arrow.golden {
        CUE_GOLD
    } else {
        CUE_SILVER
    }
}

/// Coverage and brightness of one texel of the cue: two nested left-pointing chevron bands
/// that fade toward the open end. Drawn from this function so no reference bitmap is used.
fn cue_texel(u: f32, v: f32) -> [u8; 4] {
    let dv = (v - 0.5).abs();
    let mut alpha = 0.0f32;
    for apex in [0.08f32, 0.36] {
        // Distance along the band measured perpendicular to its 45 degree edges.
        let edge = ((u - apex) - dv) * std::f32::consts::FRAC_1_SQRT_2;
        let band = 0.1f32;
        let cover = (1.0 - ((edge - band * 0.5).abs() - band * 0.5) / 0.015).clamp(0.0, 1.0);
        let fade = (1.0 - dv * 1.6).clamp(0.0, 1.0);
        alpha = alpha.max(cover * fade);
    }
    [255, 255, 255, (alpha * 255.0) as u8]
}

fn cue_image() -> Image {
    let n = CUE_TEXTURE_PX;
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let u = (x as f32 + 0.5) / n as f32;
            let v = (y as f32 + 0.5) / n as f32;
            data.extend_from_slice(&cue_texel(u, v));
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = bevy::image::ImageSampler::linear();
    image
}

/// Ordering label for the fishing presentation update.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FishingPresentationSet;

/// Draws the stamina gauge over the actor and the direction cues beside it, from the
/// published fishing snapshot.
///
/// It only reads state. The input owner and the session keep the fishing
/// protocol, so omitting this plugin leaves casts and reel input working
/// without the overlay.
pub struct FishingPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl FishingPresentationPlugin {
    /// `schedule` spawns the overlay; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for FishingPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(self.spawn_schedule, spawn_fishing_hud)
            .add_systems(Update, update_fishing_hud.in_set(FishingPresentationSet));
    }
}

pub fn spawn_fishing_hud(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let cue_texture = images.add(cue_image());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            FishingHudGauge,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Vh(GAUGE_WIDTH_VH),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Vh(0.1),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                FishingHudLabel,
                Text::new(""),
                crate::hud::style::text_font(11.0),
                TextColor(GAUGE_LABEL),
                crate::hud::style::text_outline(),
            ));
            p.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Vh(GAUGE_HEIGHT_VH),
                    border: UiRect::all(pt(1.0)),
                    ..default()
                },
                BackgroundColor(GAUGE_TRACK),
                BorderColor::all(GAUGE_EDGE),
            ))
            .with_children(|bar| {
                bar.spawn((
                    FishingHudBarFill,
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(GAUGE_FILL),
                ));
            });
        });
    for left in [true, false] {
        let centre_x = if left {
            CUE_CENTRE_X_VW
        } else {
            100.0 - CUE_CENTRE_X_VW
        };
        commands.spawn((
            kuluu_render_core::components::InGameEntity,
            FishingHudCue(left),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Vh(CUE_SIZE_VH),
                height: Val::Vh(CUE_SIZE_VH),
                left: Val::Vw(centre_x),
                top: Val::Vh(CUE_CENTRE_Y_VH),
                margin: UiRect {
                    left: Val::Vh(-CUE_SIZE_VH / 2.0),
                    top: Val::Vh(-CUE_SIZE_VH / 2.0),
                    ..default()
                },
                display: Display::None,
                ..default()
            },
            ImageNode {
                image: cue_texture.clone(),
                color: CUE_SILVER,
                flip_x: !left,
                ..default()
            },
        ));
    }
}

/// Where the self actor stands on screen, in UI units.
#[derive(SystemParam)]
pub struct SelfScreenPlace<'w, 's> {
    settings: Option<Res<'w, kuluu_render_core::graphics_settings::GraphicsSettings>>,
    ui_scale: Option<Res<'w, UiScale>>,
    cameras: Query<'w, 's, (&'static Camera, &'static Transform), With<OperatorCamera>>,
    actor: Query<
        'w,
        's,
        (
            &'static Transform,
            Option<&'static NameplateLocator>,
            Has<MountedRider>,
        ),
        (With<IsSelf>, Without<OperatorCamera>),
    >,
}

impl SelfScreenPlace<'_, '_> {
    fn render_to_ui(&self) -> f32 {
        let scale = self.ui_scale.as_ref().map_or(1.0, |s| s.0);
        self.settings
            .as_ref()
            .map_or(1.0, |s| 1.0 / s.render_scale())
            / scale
    }

    /// Top centre of the gauge, above the actor's overhead anchor.
    fn gauge_top_centre(&self) -> Option<Vec2> {
        let (camera, cam_t) = self.cameras.single().ok()?;
        let (t, locator, mounted) = self.actor.single().ok()?;
        let anchor = nameplate_anchor(t, locator, mounted)
            .unwrap_or(t.translation + Vec3::Y * SELF_HEAD_HEIGHT);
        let screen = camera
            .world_to_viewport(
                &GlobalTransform::from(*cam_t),
                anchor + Vec3::Y * GAUGE_RISE,
            )
            .ok()?;
        Some(screen * self.render_to_ui())
    }

    /// Window height in UI units.
    fn viewport_height(&self) -> f32 {
        self.cameras
            .single()
            .ok()
            .and_then(|(c, _)| c.logical_viewport_size())
            .map_or(720.0, |s| s.y * self.render_to_ui())
    }
}

pub fn update_fishing_hud(
    state: Res<SceneState>,
    place: SelfScreenPlace,
    mut gauge_q: Query<&mut Node, (With<FishingHudGauge>, Without<FishingHudCue>)>,
    mut label_q: Query<&mut Text, With<FishingHudLabel>>,
    mut fill_q: Query<
        &mut Node,
        (
            With<FishingHudBarFill>,
            Without<FishingHudGauge>,
            Without<FishingHudCue>,
        ),
    >,
    mut cue_q: Query<(&FishingHudCue, &mut Node, &mut ImageNode), Without<FishingHudGauge>>,
) {
    let model = compute_model(state.snapshot.self_fishing.as_ref());

    for (cue, mut node, mut image) in &mut cue_q {
        let shown = model.arrow.filter(|a| a.left == cue.0);
        node.display = if shown.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if let Some(arrow) = shown {
            image.color = cue_tint(arrow);
        }
    }

    let Ok(mut gauge) = gauge_q.single_mut() else {
        return;
    };
    let top_centre = place.gauge_top_centre().filter(|_| model.visible);
    let (Some(top_centre), Some(fill)) = (top_centre, model.bar) else {
        gauge.display = Display::None;
        return;
    };
    gauge.display = Display::Flex;
    let half_width = place.viewport_height() * GAUGE_WIDTH_VH / 200.0;
    gauge.left = pt(top_centre.x - half_width);
    gauge.top = pt(top_centre.y);
    if let Ok(mut text) = label_q.single_mut() {
        if **text != model.status {
            **text = model.status.to_string();
        }
    }
    if let Ok(mut node) = fill_q.single_mut() {
        node.width = Val::Percent(fill * 100.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fishing(phase: u8, fish_max: u16, fish_hp: u16, arrow: Option<FishingArrow>) -> SelfFishing {
        SelfFishing {
            phase,
            fish_max,
            fish_hp,
            arrow,
            size: None,
            fight_flags: None,
        }
    }

    #[test]
    fn hidden_when_not_fishing() {
        assert_eq!(compute_model(None), FishingHudModel::HIDDEN);
        assert!(!compute_model(None).visible);
    }

    #[test]
    fn no_panel_while_waiting_for_a_bite() {
        let m = compute_model(Some(&fishing(1, 0, 0, None)));
        assert_eq!(m, FishingHudModel::HIDDEN);
    }

    #[test]
    fn bar_tracks_fish_stamina() {
        let m = compute_model(Some(&fishing(1, 200, 50, None)));
        assert_eq!(m.bar, Some(0.25));
    }

    #[test]
    fn the_hook_message_names_the_bar() {
        let mut f = fishing(1, 200, 50, None);
        f.size = Some(FishSize::Large);
        assert_eq!(compute_model(Some(&f)).status, "Large Fish");
        f.size = Some(FishSize::Small);
        assert_eq!(compute_model(Some(&f)).status, "Small Fish");
        f.size = None;
        assert_eq!(
            compute_model(Some(&f)).status,
            "Fish",
            "a missing hook message reads Fish, as the reference does"
        );
    }

    #[test]
    fn bar_clamps_regen_overshoot() {
        // arrow_regen can push stamina past the starting max; the bar pins at
        // full instead of overflowing the frame.
        let m = compute_model(Some(&fishing(1, 100, 150, None)));
        assert_eq!(m.bar, Some(1.0));
    }

    #[test]
    fn drained_fish_reads_empty() {
        let m = compute_model(Some(&fishing(1, 100, 0, None)));
        assert_eq!(m.bar, Some(0.0));
    }

    #[test]
    fn arrow_passthrough_and_styling() {
        let left = FishingArrow {
            left: true,
            golden: false,
        };
        let golden_right = FishingArrow {
            left: false,
            golden: true,
        };
        let m = compute_model(Some(&fishing(1, 100, 100, Some(left))));
        assert_eq!(m.arrow, Some(left));
        assert_eq!(cue_tint(golden_right), CUE_GOLD);
        assert_eq!(cue_tint(left), CUE_SILVER);
    }

    #[test]
    fn cue_art_is_a_left_pointing_chevron() {
        let alpha = |u: f32, v: f32| cue_texel(u, v)[3];
        // The apex sits on the vertical centre toward the left, the open end is empty.
        assert!(alpha(0.1, 0.5) > 200);
        assert!(alpha(0.1, 0.1) < 10);
        assert_eq!(alpha(0.99, 0.5), 0);
        // The arms rise away from the apex at 45 degrees.
        assert!(alpha(0.08 + 0.2, 0.5 - 0.2) > 100);
        assert!(alpha(0.08 + 0.2, 0.5 + 0.2) > 100);
    }
}
