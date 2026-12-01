use super::{BackdropCamera, BackdropFadeMaterial, LauncherBackdropZone, FADE_COLOR};
use crate::view_native::collision_bvh::ZoneCollisionBvh;
use crate::view_native::launcher_ui::{char_list::CharCursor, CharListData};
use bevy::prelude::*;
use ffxi_dat::zone_dat::{ROSTER_MAP, ROSTER_MAP_FILE};

const SLOT_COUNT: usize = 16;

#[derive(Component)]
pub(crate) struct RosterActor(pub usize);

pub(crate) fn slot_pose(slot: usize, collision: &ZoneCollisionBvh) -> Option<(Vec3, f32)> {
    let terrain = collision
        .0
        .as_ref()
        .filter(|bvh| bvh.source_file_id() == Some(ROSTER_MAP_FILE))?;
    let (lo, hi) = terrain.root_aabb()?;
    let angle = (slot % SLOT_COUNT + 1) as f32 * std::f32::consts::TAU / SLOT_COUNT as f32;
    let (sin, cos) = angle.sin_cos();
    let mut position = Vec3::new(4.0 * cos, hi.y + 1.0, 4.0 * sin);
    position.y -= terrain.ray_cast(position, Vec3::NEG_Y, hi.y - lo.y + 2.0)?;
    Some((position, (-sin).atan2(-cos)))
}

#[derive(Clone, Copy)]
struct View {
    eye: Vec3,
    target: Vec3,
}

impl View {
    fn for_actor(position: Vec3) -> Self {
        let target = position + Vec3::Y;
        Self {
            eye: Vec3::new(target.x * 0.3, target.y, target.z * 0.3),
            target,
        }
    }

    fn pan(self, control: Self, end: Self, progress: f32) -> Self {
        Self {
            eye: sample_pan(self.eye, control.eye, end.eye, progress),
            target: sample_pan(self.target, control.target, end.target, progress),
        }
    }
}

// Each update advances the same fraction of the two control-leg lengths.
fn sample_pan(start: Vec3, control: Vec3, end: Vec3, progress: f32) -> Vec3 {
    let first = start.distance(control);
    let last = control.distance(end);
    let distance = progress * (first + last);
    let divisor = first + (first * first + (last - first) * distance).max(0.0).sqrt();
    let t = if divisor > f32::EPSILON {
        (distance / divisor).clamp(0.0, 1.0)
    } else {
        progress
    };
    start.lerp(control, t).lerp(control.lerp(end, t), t)
}

#[derive(Default)]
pub(super) struct Focus {
    slot: Option<usize>,
    current: Option<View>,
    start: Option<View>,
    progress: f32,
    chest_offset: Option<Vec3>,
    control: Option<View>,
    wide_eye: Vec3,
    model_check: f32,
}

pub(super) fn drive_roster(
    cursor: Res<CharCursor>,
    chars: Res<CharListData>,
    time: Res<Time>,
    mut zone: ResMut<LauncherBackdropZone>,
    collision: Res<ZoneCollisionBvh>,
    mut focus: Local<Focus>,
    actors: Query<(
        &RosterActor,
        &GlobalTransform,
        &kuluu_render::ffxi_actor_render::FfxiRenderActor,
    )>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<BackdropCamera>>,
    overlay: Option<Res<BackdropFadeMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if zone.0 != ROSTER_MAP || cursor.is_added() {
        *focus = Focus::default();
        zone.0 = ROSTER_MAP;
    }
    let slot = chars
        .0
        .get(cursor.0)
        .map(|s| s.roster_index)
        .unwrap_or_else(|| {
            (0..SLOT_COUNT)
                .find(|i| chars.0.iter().all(|s| s.roster_index != *i))
                .unwrap_or(0)
        });
    let ready = slot_pose(slot, &collision);
    if let Some(mut material) = overlay.and_then(|h| materials.get_mut(&h.0)) {
        material.base_color = FADE_COLOR.with_alpha(if ready.is_some() { 0.0 } else { 1.0 });
    }
    let Some((position, _)) = ready else { return };
    let mut end = View::for_actor(position);
    let previous = focus.slot;
    focus.model_check += time.delta_secs();
    let refresh = focus.model_check >= 5.0;
    if refresh {
        focus.model_check = 0.0;
    }
    if previous != Some(slot) || (refresh && focus.chest_offset.is_none()) {
        let chest = focus.current.and_then(|_| {
            actors
                .iter()
                .find(|(actor, _, _)| actor.0 == slot)
                .and_then(|(_, transform, model)| {
                    let joint =
                        kuluu_render::cutscene_camera::eid_model_point(7, None, Some(model))?;
                    Some(transform.transform_point(joint) - end.target)
                })
        });
        if previous != Some(slot) || chest.is_some() {
            let old_wide = if previous == Some(slot) {
                end.eye + chest.unwrap_or_default()
            } else {
                focus.wide_eye
            };
            focus.wide_eye = end.eye + chest.unwrap_or_default();
            let target = end.target + chest.unwrap_or_default();
            focus.control = focus.current.map(|current| {
                let from = previous.unwrap_or(slot);
                let gap = from.abs_diff(slot);
                if gap > 1 && gap < SLOT_COUNT - 1 {
                    let forward = (slot + SLOT_COUNT - from) % SLOT_COUNT;
                    let halfway = if forward <= SLOT_COUNT / 2 {
                        (from + forward / 2) % SLOT_COUNT
                    } else {
                        (slot + (SLOT_COUNT - forward) / 2) % SLOT_COUNT
                    };
                    let middle = slot_pose(halfway, &collision)
                        .map(|(p, _)| p)
                        .unwrap_or(target);
                    View {
                        eye: Vec3::Y * 2.0,
                        target: middle * 0.8,
                    }
                } else {
                    View {
                        eye: (old_wide + focus.wide_eye) * 0.5,
                        target: (current.target + target) * 0.4,
                    }
                }
            });
            focus.start = focus.current;
            focus.chest_offset = chest;
            focus.progress = if focus.current.is_some() { 0.0 } else { 1.0 };
            focus.slot = Some(slot);
        }
    }
    if let Some(chest_offset) = focus.chest_offset {
        end.eye = end.eye.lerp(end.target, 0.5) + chest_offset;
        end.target += chest_offset;
    }
    focus.progress = (focus.progress + time.delta_secs() * 30.0 / 37.5).min(1.0);
    let view = match (focus.start, focus.control) {
        (Some(start), Some(control)) => start.pan(control, end, focus.progress),
        _ => end,
    };
    focus.current = Some(view);
    if let Ok((mut transform, mut projection)) = cameras.single_mut() {
        transform.translation = view.eye;
        transform.look_at(view.target, Vec3::Y);
        if let Projection::Perspective(p) = projection.as_mut() {
            p.fov = kuluu_render::graphics_settings::retail_default_fov_deg().to_radians();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roster_focus_samples_the_distance_adjusted_curve() {
        let start = Vec3::new(1.10866, 1.0, 0.45922);
        let control = Vec3::new(0.969524, 1.30468, 0.323438);
        let end = Vec3::new(2.26296, 1.30468, 0.859195);
        let observed = Vec3::new(1.59332, 1.2748, 0.589488);
        assert!(sample_pan(start, control, end, 21.0 / 37.5).distance(observed) < 0.0001);
    }
}
