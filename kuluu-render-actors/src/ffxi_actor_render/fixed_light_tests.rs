use super::*;

fn area_lighting() -> FfxiLightingUniform {
    FfxiLightingUniform {
        ambient: Vec4::new(0.307, 0.267, 0.472, 1.0),
        dir0_dir: Vec4::new(0.381, 0.489, 0.785, 0.0),
        dir0_color: Vec4::new(1.349, 1.059, 1.428, 1.0),
        ..Default::default()
    }
}

#[test]
fn fixed_light_replaces_only_the_ambient_when_it_keeps_the_lights() {
    let mut lighting = area_lighting();
    apply_fixed_light(&mut lighting, FixedLight { keeps_lights: true });
    let grey = ffxi_dat::fixed_light::FIXED_AMBIENT;
    assert_eq!(lighting.ambient, Vec4::new(grey, grey, grey, 1.0));
    assert_eq!(lighting.dir0_color, area_lighting().dir0_color);
    assert_eq!(lighting.fog_range, area_lighting().fog_range);
}

#[test]
fn fixed_light_without_the_keep_bit_switches_the_directional_light_off() {
    let mut lighting = area_lighting();
    apply_fixed_light(
        &mut lighting,
        FixedLight {
            keeps_lights: false,
        },
    );
    assert_eq!(lighting.dir0_color, Vec4::ZERO);
    assert_eq!(lighting.dir1_color, Vec4::ZERO);
}

#[test]
fn installed_monoceros_2227_keeps_its_lights_under_the_fixed_ambient() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(2227)).expect("model 2227");
    assert_eq!(loaded.fixed_light, Some(FixedLight { keeps_lights: true }));
    let actor = make_render_actor(&loaded, 0, Vec::new(), 0, 0.0, 1.0);
    assert_eq!(actor.fixed_light, loaded.fixed_light);
}

#[test]
fn installed_atomos_2325_carries_its_outline_list_to_the_actor() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(2325)).expect("model 2325");
    let actor = make_render_actor(&loaded, 0, Vec::new(), 0, 0.0, 1.0);
    let outline = actor.outline().expect("model 2325 has an outline list");
    assert_eq!(outline.entry_count(), 8);
    assert_eq!(outline.ring()[0].radius, 98.0);
    assert_eq!(outline.ring()[0].rgba, [0x81, 0x1a, 0xff, 0x0d]);
}
