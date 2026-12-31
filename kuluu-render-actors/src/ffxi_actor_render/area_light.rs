//! What an actor keeps between frames for its light: the eased directional light and the ground
//! record of its last ground query
//! (docs/charts/world-render-actor-light-and-shadow.md, "Rule: actor draw").

use bevy::prelude::*;
use kuluu_render_core::components::EventActorFields;
use kuluu_render_gfx::dat_mzb::GroundLighting;
use kuluu_render_gfx::skinned_ffxi_material::FfxiLightingUniform;

/// The share of the remaining change that one 60 Hz frame applies.
const EASE_PER_FRAME: f32 = 0.4;

/// One directional light: its direction of travel and its colour with the strength applied.
#[derive(Debug, Clone, Copy, PartialEq)]
struct AreaLight {
    direction: Vec3,
    colour: Vec3,
}

/// The directional light an actor draws with, on its way to the light of its area.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct EasedAreaLight(Option<AreaLight>);

impl EasedAreaLight {
    /// Moves the light toward the one in `lighting` and writes the result there. An actor that
    /// the last frame did not draw takes its area's light at once.
    pub(super) fn apply(
        &mut self,
        lighting: &mut FfxiLightingUniform,
        drawn: bool,
        elapsed_frames: f32,
    ) {
        let target = AreaLight {
            direction: lighting.dir0_dir.truncate(),
            colour: lighting.dir0_color.truncate() * lighting.dir0_color.w,
        };
        let share = (EASE_PER_FRAME * elapsed_frames).min(1.0);
        let light = match self.0.filter(|_| drawn) {
            Some(from) => AreaLight {
                direction: from.direction.lerp(target.direction, share),
                colour: from.colour.lerp(target.colour, share),
            },
            None => target,
        };
        self.0 = Some(light);
        // The eased direction shortens on its way between two unit directions.
        lighting.dir0_dir = light.direction.normalize_or_zero().extend(0.0);
        lighting.dir0_color = light.colour.extend(1.0);
    }
}

/// The ground record of an actor's last ground query that found one, and the zone file it is
/// from.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct LastGround {
    zone_file: Option<u32>,
    lighting: Option<GroundLighting>,
    light_area: Option<u32>,
}

impl LastGround {
    /// The ground record to use after a query in `zone_file` that gave `found`. A query that
    /// finds nothing keeps the earlier record; a new zone drops it.
    pub(super) fn resolve(
        &mut self,
        zone_file: Option<u32>,
        found: Option<GroundLighting>,
    ) -> Option<GroundLighting> {
        if self.zone_file != zone_file {
            *self = Self {
                zone_file,
                lighting: None,
                light_area: None,
            };
        }
        self.lighting = found.or(self.lighting);
        self.lighting
    }

    /// The area whose light the actor takes on `ground`. A running event can name another area,
    /// or keep the area that the actor has while it moves over other floors
    /// (docs/charts/npc-event-opcodes-stepped-over.md, "The light area of an actor").
    pub(super) fn light_area(
        &mut self,
        ground: Option<GroundLighting>,
        event: Option<&EventActorFields>,
    ) -> Option<u32> {
        let held = event.is_some_and(|fields| fields.light_area_held);
        if !held || self.light_area.is_none() {
            let named = event
                .map(|fields| fields.word_20c)
                .filter(|&area| area != 0);
            self.light_area = ground.map(|ground| named.unwrap_or(ground.area));
        }
        self.light_area
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(direction: Vec3, colour: Vec3) -> FfxiLightingUniform {
        FfxiLightingUniform {
            dir0_dir: direction.extend(0.0),
            dir0_color: colour.extend(1.0),
            ..Default::default()
        }
    }

    fn step(
        light: &mut EasedAreaLight,
        target: &FfxiLightingUniform,
        drawn: bool,
        elapsed_frames: f32,
    ) -> FfxiLightingUniform {
        let mut lighting = target.clone();
        light.apply(&mut lighting, drawn, elapsed_frames);
        lighting
    }

    fn assert_near(actual: Vec4, expected: Vec4) {
        assert!(
            actual.abs_diff_eq(expected, 1e-5),
            "{actual} is not {expected}"
        );
    }

    #[test]
    fn the_directional_light_covers_two_fifths_of_the_change_per_frame() {
        let outside = lit(Vec3::NEG_Y, Vec3::ONE);
        let inside = lit(Vec3::NEG_X, Vec3::new(0.0, 0.5, 1.0));
        let mut light = EasedAreaLight::default();
        step(&mut light, &outside, false, 1.0);

        let first = step(&mut light, &inside, true, 1.0);
        assert_near(first.dir0_color, Vec4::new(0.6, 0.8, 1.0, 1.0));
        assert_near(
            first.dir0_dir,
            Vec3::new(-0.4, -0.6, 0.0).normalize().extend(0.0),
        );

        let second = step(&mut light, &inside, true, 1.0);
        assert_near(second.dir0_color, Vec4::new(0.36, 0.68, 1.0, 1.0));
        assert_near(
            second.dir0_dir,
            Vec3::new(-0.64, -0.36, 0.0).normalize().extend(0.0),
        );
    }

    #[test]
    fn a_long_frame_does_not_overshoot_the_area_light() {
        let mut light = EasedAreaLight::default();
        step(&mut light, &lit(Vec3::NEG_Y, Vec3::ONE), false, 1.0);
        let inside = lit(Vec3::NEG_X, Vec3::ZERO);
        let eased = step(&mut light, &inside, true, 4.0);
        assert_near(eased.dir0_color, inside.dir0_color);
        assert_near(eased.dir0_dir, inside.dir0_dir);
    }

    #[test]
    fn an_actor_that_was_not_drawn_takes_the_area_light_at_once() {
        let mut light = EasedAreaLight::default();
        let first = lit(Vec3::NEG_Y, Vec3::ONE);
        assert_near(
            step(&mut light, &first, true, 1.0).dir0_color,
            first.dir0_color,
        );
        let inside = lit(Vec3::NEG_X, Vec3::splat(0.25));
        let seen_again = step(&mut light, &inside, false, 1.0);
        assert_near(seen_again.dir0_color, inside.dir0_color);
        assert_near(seen_again.dir0_dir, inside.dir0_dir);
    }

    #[test]
    fn a_light_without_strength_fades_out_as_black() {
        let mut light = EasedAreaLight::default();
        step(&mut light, &lit(Vec3::NEG_Y, Vec3::ONE), false, 1.0);
        let mut dark = lit(Vec3::ZERO, Vec3::ONE);
        dark.dir0_color.w = 0.0;
        let eased = step(&mut light, &dark, true, 1.0);
        assert_near(eased.dir0_color, Vec4::new(0.6, 0.6, 0.6, 1.0));
        assert_near(eased.dir0_dir, Vec4::NEG_Y);
    }

    #[test]
    fn only_the_directional_light_eases() {
        let mut light = EasedAreaLight::default();
        step(&mut light, &lit(Vec3::NEG_Y, Vec3::ONE), false, 1.0);
        let mut target = lit(Vec3::NEG_X, Vec3::ZERO);
        target.ambient = Vec4::new(0.3, 0.2, 0.4, 1.0);
        target.fog_range = Vec4::splat(7.0);
        let eased = step(&mut light, &target, true, 1.0);
        assert_eq!(eased.ambient, target.ambient);
        assert_eq!(eased.fog_range, target.fog_range);
    }

    fn ground(area: u32, lamp: &[u8; 4]) -> GroundLighting {
        let mut ground = GroundLighting {
            area,
            ..Default::default()
        };
        ground.lights[0] = Some(u32::from_le_bytes(*lamp));
        ground
    }

    #[test]
    fn a_failed_ground_query_keeps_the_last_lamp_list() {
        const ZONE: Option<u32> = Some(331);
        let (street, porch) = (ground(1, b"lt01"), ground(2, b"lt02"));
        let mut last = LastGround::default();
        assert_eq!(last.resolve(ZONE, None), None, "no query succeeded yet");
        assert_eq!(last.resolve(ZONE, Some(street)), Some(street));
        assert_eq!(last.resolve(ZONE, None), Some(street));
        assert_eq!(last.resolve(ZONE, Some(porch)), Some(porch));
        assert_eq!(last.resolve(ZONE, None), Some(porch));
    }

    #[test]
    fn an_event_holds_or_names_the_light_area_of_an_actor() {
        let (street, porch) = (ground(1, b"lt01"), ground(2, b"lt02"));
        let held = EventActorFields {
            light_area_held: true,
            ..Default::default()
        };
        let named = EventActorFields {
            word_20c: 7,
            ..Default::default()
        };
        let mut last = LastGround::default();
        last.resolve(Some(331), Some(street));
        assert_eq!(last.light_area(Some(street), None), Some(1));
        assert_eq!(last.light_area(Some(porch), Some(&held)), Some(1), "held");
        assert_eq!(last.light_area(Some(porch), None), Some(2), "freed");
        assert_eq!(last.light_area(Some(porch), Some(&named)), Some(7));
        assert_eq!(last.light_area(None, None), None, "no floor yet");
        assert_eq!(
            last.light_area(Some(street), Some(&held)),
            Some(1),
            "a hold with no area to keep takes the floor area"
        );
        last.resolve(Some(332), Some(porch));
        assert_eq!(
            last.light_area(Some(porch), Some(&held)),
            Some(2),
            "new zone"
        );
    }

    #[test]
    fn a_new_zone_drops_the_last_lamp_list() {
        let street = ground(1, b"lt01");
        let mut last = LastGround::default();
        last.resolve(Some(331), Some(street));
        assert_eq!(last.resolve(None, None), None);
        assert_eq!(last.resolve(Some(332), None), None);
    }
}
