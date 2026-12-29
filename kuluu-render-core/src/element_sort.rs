//! Retail's translucent-element draw order as a Bevy transparent-phase sort bias.
//! CMoElem.cpp CMoElem::OnDraw computes an ordering-table key per element and
//! RenderManager.cpp OtCallback walks the table from its far end, so the largest key draws
//! first. Bevy's transparent key is the view-space z (negative ahead of the camera) plus
//! `Material::depth_bias`, drawn smallest first — so every retail offset lands here negated.

use ffxi_dat::particle_gen::{DrawPriority, ParticleGeneratorDef};

// CMoElem.cpp CMoElem::OnDraw — a low-priority element's key is its depth key plus 400.
const LOW_PRIORITY_DISTANCE: f32 = 400.0;
// RenderManager.cpp RenderManager::RenderManager `OT->Init(512, 0.0, 512.0)` — keys clamp to
// 0..512, so a pinned element's constant key (`field_128`, normally 0) sits at the near end and
// draws after every depth-sorted element. Nothing ahead of the camera has a positive view z,
// so a band above zero reproduces that.
const PINNED_DISTANCE: f32 = 512.0;
// Equal `transparent_sort_bias` keys draw in DAT chunk order for zone generators. One f32 key
// has to carry that too: the chunk offset scaled so adjacent chunks
// (16 bytes apart at the least) still separate at f32 resolution near -512, while a 16 MiB DAT
// spreads under 256 units and stays inside the pinned band.
const DAT_ORDER_STEP: f32 = 1.0 / 65536.0;
// Above the f32 resolution at the largest constant key (about 6e-5 near 512), and small enough
// that a few hundred generators move a key by less than 0.1.
const CONSTANT_KEY_ORDER_STEP: f32 = 1.0e-4;
// The same `OT->Init(512, 0.0, 512.0)` ceiling applies to an offset: a pinned generator whose
// authored offset passes it (Selbina's `sea2` sheet authors 2800) keeps the top key. It does not
// sort thousands of units ahead of the depth-sorted elements, where it would draw before the
// sky's sun and moon sheets and its depth write would hide them (kuluu-next-fk50.159).
const PINNED_OFFSET_MAX: f32 = 512.0;
/// The key of an element that draws after the zone tiles, actors and ground shadows and before
/// every sky layer (`kuluu_render_gfx::skybox`, whose lowest layer reaches -8500).
pub const UNDER_SKY_KEY: f32 = 9000.0;
// Above the f32 resolution at `UNDER_SKY_KEY` (about 1e-3).
const UNDER_SKY_ORDER_STEP: f32 = 1.0e-2;

/// Sort bias of a blended zone tile. The reference draws all zone geometry, blended tiles
/// included, then the actors with their ground shadows (a fading actor first, see
/// [`ACTOR_COMPOSITE_SORT_BIAS`]), then the generator elements
/// (`docs/water-shadow-observations-implement-084c-w25-20261224.json`). A tile adds the view depth
/// of its mesh centre to this, so tiles keep their order among themselves. The gap to
/// [`GROUND_SHADOW_SORT_BIAS`] holds a tile whose centre is far behind the camera.
///
/// The band lies below every sky layer. The reference draws the stars, the celestial elements and
/// the cloud canopy after the tiles, and no tile writes depth
/// (`docs/yahse-crest-draw-order-and-hos2-first-position-implement-084c-w735-20261226.json`).
pub const ZONE_TILE_SORT_BIAS: f32 = -10_200.0;
/// Sort bias of a fading actor's depth and colour draws: after every blended zone tile and before
/// every ground shadow. Its depth write then hides the shadow behind the actor, as in the
/// reference. The actors add their anchor's view depth, so they keep their order among
/// themselves.
pub const ACTOR_COMPOSITE_SORT_BIAS: f32 = -9_900.0;
/// Sort bias of the composite draws of a translucent own body (GM hide or Invisible): after every
/// generator element, the depth-writing sea sheets included, and before the name plates. The
/// reference draws the sheets under such a body before it draws the body
/// (docs/paired-questions-implement-d433-w259-20261227.json). Drawn first, the body's depth
/// rejects the sheets behind it, and the clear colour shows through the body.
pub const HIDDEN_BODY_SORT_BIAS: f32 = 2_000.0;
/// Sort bias of that body's ground shadow: after the body, whose depth then hides the shadow
/// behind it. The reference asks for the shadow as the last step of the body draw
/// (docs/charts/config-hidden-body-shadow.md).
pub const HIDDEN_BODY_SHADOW_SORT_BIAS: f32 = HIDDEN_BODY_SORT_BIAS + 1.0;
/// Sort bias of a character ground shadow: after every blended zone tile and before every
/// constant-key element, the [`UNDER_SKY_KEY`] ones included. A water sheet writes
/// depth above the floor that carries the shadow, so a shadow drawn later fails its depth test.
pub const GROUND_SHADOW_SORT_BIAS: f32 = -9_600.0;

/// `dat_offset` is the generator chunk's byte offset in its DAT; pass 0 when there is no
/// chunk order to keep (effect DATs resolve their elements one routine at a time).
pub fn transparent_sort_bias(def: &ParticleGeneratorDef, dat_offset: usize) -> f32 {
    match def.draw_priority {
        DrawPriority::Depth => -def.sort_offset,
        DrawPriority::Low => -(def.sort_offset + LOW_PRIORITY_DISTANCE),
        DrawPriority::Pinned => {
            PINNED_DISTANCE - def.sort_offset.min(PINNED_OFFSET_MAX)
                + dat_offset as f32 * DAT_ORDER_STEP
        }
    }
}

/// The key of an element that sorts at a constant distance from the camera: its authored offset.
///
/// The reference draws the largest key first, and a pinned element's key is its offset alone, so
/// a depth-sorted element nearer than that offset draws over it. Port Jeuno's water sheet `col1`
/// (offset 10) then lies under the neck-depth ripple ring. An offset past the table ceiling
/// clamps to it, so those sheets draw first: Valkurm's wide surf sheets
/// (offsets 4000 to 10000) then lie under the `ums2` foam line (offset 300). `None` for an offset of 0,
/// which keeps [`transparent_sort_bias`]. A material depth bias cannot express this key, because
/// Bevy adds the mesh centre's view z; the owner of the material overrides the phase item
/// instead ([`constant_key_distance`]).
/// Reference observations: `docs/water-ring-draw-order-implement-1462-w49-20261222.json`,
/// `docs/valkurm-surf-draw-order-implement-3417-w26-20261223.json`,
/// `docs/selbina-water-draw-order-implement-c399-w47-20261224.json` and
/// `docs/particle-equal-key-draw-order-static-read-implement-d433-w171-20261226.json`.
pub fn constant_order_key(def: &ParticleGeneratorDef) -> Option<f32> {
    let offset = def.sort_offset;
    (def.draw_priority == DrawPriority::Pinned && offset > 0.0)
        .then_some(offset.min(PINNED_OFFSET_MAX))
}

/// The [`constant_order_key`] of a zone generator chunk's element, or [`UNDER_SKY_KEY`] for a wave
/// crest that the cloud canopy covers.
///
/// The canopy sheets share the table's top key. The reference drew Yahse's `1enq` crest (offset
/// 8210, life 1200) before the canopy, and the permanent and continuous sheets of the same sea
/// after it. Inference: equal keys draw the newest element first, so a sheet with a finite life
/// normally draws before the permanent canopy. A crest that is older than a weather change draws
/// over the new canopy in the reference; this key does not follow that case.
/// `dat_offset` is 0 for an effect DAT element, which keeps its plain key. An element that a zone
/// routine starts takes the zone key too
/// (`docs/valkurm-routine-sheet-order-implement-084c-w735-20261226.json`).
/// Reference observation:
/// `docs/yahse-crest-draw-order-and-hos2-first-position-implement-084c-w735-20261226.json`.
pub fn chunk_order_key(def: &ParticleGeneratorDef, dat_offset: usize) -> Option<f32> {
    let key = constant_order_key(def)?;
    let finite_life = def.max_life_frames > 0.0 && !def.continuous;
    let under_sky = dat_offset != 0 && finite_life && key >= PINNED_OFFSET_MAX;
    Some(if under_sky { UNDER_SKY_KEY } else { key })
}

/// The sort distance of a [`chunk_order_key`] element. `birth_rank` is the age rank of its
/// generator's newest element among the live constant-key draws. Equal keys draw the newest
/// element first, as the reference does: the higher rank draws first.
pub fn constant_key_distance(key: f32, birth_rank: usize) -> f32 {
    let step = if key > PINNED_OFFSET_MAX {
        UNDER_SKY_ORDER_STEP
    } else {
        CONSTANT_KEY_ORDER_STEP
    };
    -key - birth_rank as f32 * step
}

// The view depth from which an element's offset no longer moves its near plane.
const NEAR_PLANE_FADE_DEPTH: f32 = 32.0;
// The near-plane move per yalm of offset at the eye, as a fraction of the camera's near plane.
const NEAR_PLANE_SHIFT_GAIN: f32 = 0.3;
// The reference adds 0.0003 to the near and far planes of every alpha-blended draw, over an opaque
// near of 0.1. An element then passes the depth test against geometry 0.3 percent of its view depth
// nearer than itself.
const BLENDED_NEAR_SCALE: f32 = 1.003;

/// The factor that an element's near plane, and so its reverse-Z clip depth, takes for
/// `near_shift` (minus the element's offset) at view depth `view_depth`. A positive shift passes
/// the depth test against geometry a little nearer than the element, and the screen position does
/// not move. The particle vertex shader `ffxi_particle.wesl` applies the same rule.
/// Reference observation: `docs/particle-depth-offset-observations-20261221.json`.
pub fn near_plane_scale(near_shift: f32, view_depth: f32) -> f32 {
    let fade = (1.0 - view_depth / NEAR_PLANE_FADE_DEPTH).max(0.0);
    BLENDED_NEAR_SCALE + NEAR_PLANE_SHIFT_GAIN * near_shift * fade.powi(3)
}

/// Stable pinned-priority order for the lamp glow sheets: depth-sorted halos re-sort against
/// each other frame to frame as the camera moves (the under/over "dancing"), so they pin in
/// chunk order like retail's fixed-lane glows.
pub fn pinned_order_bias(dat_offset: usize) -> f32 {
    PINNED_DISTANCE + dat_offset as f32 * DAT_ORDER_STEP
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(priority: DrawPriority, sort_offset: f32) -> ParticleGeneratorDef {
        ParticleGeneratorDef {
            draw_priority: priority,
            sort_offset,
            ..Default::default()
        }
    }

    /// The distance Bevy sorts an element by, smallest first, with its mesh centre
    /// `view_depth` yalms ahead.
    fn distance(def: &ParticleGeneratorDef, rank: usize, view_depth: f32) -> f32 {
        match constant_order_key(def) {
            Some(key) => constant_key_distance(key, rank),
            None => transparent_sort_bias(def, rank * 16) - view_depth,
        }
    }

    fn draw_order(mut elements: Vec<(&'static str, f32)>) -> Vec<&'static str> {
        elements.sort_by(|a, b| a.1.total_cmp(&b.1));
        elements.into_iter().map(|(name, _)| name).collect()
    }

    /// The Jeuno sea group with the ripple ring `ring_depth` yalms ahead: `down` (low priority),
    /// then `col1`, `sea2` and `sea1` (all pinned), born in that order.
    fn sea_group(ring_depth: f32) -> Vec<&'static str> {
        draw_order(vec![
            ("sea1", distance(&def(DrawPriority::Pinned, 1.0), 3, 20.0)),
            (
                "ring",
                distance(&def(DrawPriority::Depth, 0.0), 4, ring_depth),
            ),
            ("col1", distance(&def(DrawPriority::Pinned, 10.0), 1, 20.0)),
            ("down", distance(&def(DrawPriority::Low, 10.0), 0, 20.0)),
            ("sea2", distance(&def(DrawPriority::Pinned, 1.0), 2, 20.0)),
        ])
    }

    #[test]
    fn lower_jeuno_sea_group_draws_bottom_up() {
        assert_eq!(sea_group(5.31), ["down", "col1", "ring", "sea1", "sea2"]);
        assert_eq!(sea_group(12.0), ["down", "ring", "col1", "sea1", "sea2"]);
    }

    #[test]
    fn a_constant_key_ignores_the_view_depth_of_its_mesh() {
        let col1 = def(DrawPriority::Pinned, 10.0);
        assert_eq!(distance(&col1, 0, 2.0), -10.0);
        assert_eq!(distance(&col1, 0, 200.0), -10.0);
    }

    #[test]
    fn equal_constant_keys_draw_the_higher_rank_first_up_to_the_table_ceiling() {
        for key in [1.0, 511.0, PINNED_OFFSET_MAX, UNDER_SKY_KEY] {
            for rank in [0, 2, 400] {
                assert!(constant_key_distance(key, rank + 1) < constant_key_distance(key, rank));
            }
        }
    }

    #[test]
    fn only_a_finite_life_zone_sheet_at_the_table_ceiling_takes_the_under_sky_key() {
        let sheet = |sort_offset, max_life_frames, continuous| ParticleGeneratorDef {
            max_life_frames,
            continuous,
            ..def(DrawPriority::Pinned, sort_offset)
        };
        let crest = sheet(8210.0, 1200.0, false);
        assert_eq!(chunk_order_key(&crest, 16), Some(UNDER_SKY_KEY));
        assert_eq!(chunk_order_key(&crest, 0), Some(PINNED_OFFSET_MAX));
        for (other, key) in [
            (sheet(8400.0, 0.0, false), Some(PINNED_OFFSET_MAX)),
            (sheet(8400.0, 260.0, true), Some(PINNED_OFFSET_MAX)),
            (sheet(300.0, 1200.0, false), Some(300.0)),
            (sheet(0.0, 1200.0, false), None),
        ] {
            assert_eq!(chunk_order_key(&other, 16), key);
        }
    }

    #[test]
    fn an_under_sky_sheet_draws_after_the_zone_tiles_and_the_ground_shadows() {
        let crest = constant_key_distance(UNDER_SKY_KEY, 400);
        for view_depth in [-400.0, 4.0, 700.0] {
            assert!(ZONE_TILE_SORT_BIAS - view_depth < crest);
        }
        for view_depth in [-300.0, 4.0, 50.0] {
            assert!(GROUND_SHADOW_SORT_BIAS - view_depth < crest);
        }
    }

    #[test]
    fn a_pinned_offset_of_zero_still_draws_after_a_near_depth_element() {
        let pinned = def(DrawPriority::Pinned, 0.0);
        let near = def(DrawPriority::Depth, 0.0);
        assert!(distance(&near, 0, 0.2) < distance(&pinned, 1, 20.0));
    }

    #[test]
    fn surf_sheets_past_the_table_ceiling_draw_first_newest_first() {
        let pinned = |offset| def(DrawPriority::Pinned, offset);
        let order = draw_order(vec![
            ("ums2", distance(&pinned(300.0), 0, 20.0)),
            ("umk2", distance(&pinned(4000.0), 2, 5.0)),
            ("ums3", distance(&pinned(400.0), 1, 20.0)),
            ("uma1", distance(&pinned(9000.0), 3, 90.0)),
        ]);
        assert_eq!(order, ["uma1", "umk2", "ums3", "ums2"]);
    }

    /// Selbina's shallows: `scol`, `sea1` and `sea2` over the shadow, on a blended tile.
    #[test]
    fn zone_tiles_then_shadows_then_water_sheets() {
        // View depths of a tile centre from behind the camera to far ahead of it.
        for tile_depth in [-400.0, -5.0, 4.0, 700.0] {
            for shadow_depth in [-3.0, 4.0, 50.0] {
                let sheet = |offset, rank| distance(&def(DrawPriority::Pinned, offset), rank, 4.0);
                let order = draw_order(vec![
                    ("sea1", sheet(2900.0, 0)),
                    ("sea2", sheet(2800.0, 1)),
                    ("scol", sheet(3000.0, 2)),
                    ("shadow", GROUND_SHADOW_SORT_BIAS - shadow_depth),
                    ("tile", ZONE_TILE_SORT_BIAS - tile_depth),
                ]);
                assert_eq!(
                    order,
                    ["tile", "shadow", "scol", "sea2", "sea1"],
                    "tile {tile_depth}, shadow {shadow_depth}"
                );
            }
        }
    }

    /// A fading actor's draws come after the blended tiles and before the ground shadows, so its
    /// depth hides the shadow behind it.
    #[test]
    fn a_fading_actor_draws_between_the_zone_tiles_and_the_ground_shadows() {
        for tile_depth in [-5.0, 4.0, 700.0] {
            for actor_depth in [3.0, 12.0, 50.0] {
                for shadow_depth in [3.0, 12.0, 50.0] {
                    let order = draw_order(vec![
                        ("shadow", GROUND_SHADOW_SORT_BIAS - shadow_depth),
                        ("actor", ACTOR_COMPOSITE_SORT_BIAS - actor_depth),
                        ("tile", ZONE_TILE_SORT_BIAS - tile_depth),
                    ]);
                    assert_eq!(
                        order,
                        ["tile", "actor", "shadow"],
                        "tile {tile_depth}, actor {actor_depth}, shadow {shadow_depth}"
                    );
                }
            }
        }
    }

    #[test]
    fn depth_and_low_priority_elements_near_the_camera_draw_after_the_shadow() {
        for priority in [DrawPriority::Depth, DrawPriority::Low] {
            let element = distance(&def(priority, 10.0), 0, 100.0);
            assert!(GROUND_SHADOW_SORT_BIAS < element, "{priority:?} {element}");
        }
    }

    #[test]
    fn offsets_past_the_ceiling_share_the_top_key() {
        for offset in [512.0, 2800.0, 20000.0] {
            assert_eq!(
                constant_order_key(&def(DrawPriority::Pinned, offset)),
                Some(PINNED_OFFSET_MAX)
            );
        }
    }

    #[test]
    fn zero_and_negative_offsets_and_other_priorities_have_no_constant_key() {
        for offset in [0.0, -1.0] {
            assert_eq!(constant_order_key(&def(DrawPriority::Pinned, offset)), None);
        }
        for p in [DrawPriority::Depth, DrawPriority::Low] {
            assert_eq!(constant_order_key(&def(p, 10.0)), None);
        }
    }

    #[test]
    fn sort_offset_moves_every_priority_earlier() {
        for p in [DrawPriority::Depth, DrawPriority::Low, DrawPriority::Pinned] {
            let base = transparent_sort_bias(&def(p, 0.0), 64);
            let shifted = transparent_sort_bias(&def(p, 10.0), 64);
            assert_eq!(base - shifted, 10.0);
        }
    }

    #[test]
    fn a_pinned_offset_past_the_ordering_table_range_keeps_the_top_key() {
        let capped = transparent_sort_bias(&def(DrawPriority::Pinned, 512.0), 64);
        let selbina_sea2 = transparent_sort_bias(&def(DrawPriority::Pinned, 2800.0), 64);
        assert_eq!(selbina_sea2, capped);
        assert!(
            selbina_sea2 >= 0.0,
            "{selbina_sea2} sorts behind the sky layers"
        );
    }

    #[test]
    fn adjacent_pinned_chunks_at_the_end_of_a_large_dat_still_order() {
        let far = 16 * 1024 * 1024;
        let a = transparent_sort_bias(&def(DrawPriority::Pinned, 0.0), far);
        let b = transparent_sort_bias(&def(DrawPriority::Pinned, 0.0), far + 16);
        assert!(a < b, "{a} {b}");
        assert!(a > 0.0 && b < 1024.0, "{b} stays in the pinned band");
    }
}
