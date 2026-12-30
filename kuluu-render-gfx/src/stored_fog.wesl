import bevy_pbr::render::mesh_view_types::Fog;

// Distance fog on stored bytes. The reference's fixed-function table fog mixes the
// fragment colour and FOGCOLOR as the 8-bit values it writes to a non-sRGB target
// (docs/port-water-draw-observations-20261129.json measured_composition). Bevy's
// fog functions mix whatever values they receive, so the fragment and fog colour go
// in encoded and the result comes back decoded for the linear view target. The fog
// factor is unchanged; its distance input is `fog_view_depth`.

fn linear_to_stored(l: vec3<f32>) -> vec3<f32> {
    let c = max(l, vec3<f32>(0.0));
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn stored_to_linear(g: vec3<f32>) -> vec3<f32> {
    let c = max(g, vec3<f32>(0.0));
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// The view's fog with its colours as stored bytes. `base_color` holds the weather
// record's fog colour after Bevy linearised it, so encoding restores the record bytes.
fn stored_fog_params(fog: Fog) -> Fog {
    var stored = fog;
    stored.base_color = vec4<f32>(linear_to_stored(fog.base_color.rgb), fog.base_color.a);
    stored.directional_light_color = vec4<f32>(
        linear_to_stored(fog.directional_light_color.rgb),
        fog.directional_light_color.a,
    );
    return stored;
}

fn stored_rgba(color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(linear_to_stored(color.rgb), color.a);
}

fn linear_rgba(stored: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(stored_to_linear(stored.rgb), stored.a);
}

// The distance a fog range is measured in: depth along the camera's forward axis, not distance
// from the eye. A surface at one distance from the eye is therefore less fogged at the screen edge.
// The reference sets linear table fog with range fog off on every fogged draw
// (docs/fog-view-depth-implement-084c-w735-20261226.json).
fn fog_view_depth(view_from_world: mat4x4<f32>, world_pos: vec3<f32>) -> f32 {
    return abs((view_from_world * vec4<f32>(world_pos, 1.0)).z);
}

// The view's fog colour replaced by the colour of a draw's own area (`FfxiLighting.fog_color`,
// stored bytes). The alpha of the view colour stays. A `w` of zero or less keeps the view colour.
fn fog_with_color(fog: Fog, color: vec4<f32>) -> Fog {
    var coloured = fog;
    if (color.w > 0.0) {
        coloured.base_color = vec4<f32>(color.rgb, fog.base_color.a);
    }
    return coloured;
}

// The view's linear fog range replaced by a draw's own class and area range
// (`FfxiLighting.fog_range`: x = start, y = end). An end of zero or less keeps the view range.
fn fog_with_range(fog: Fog, range: vec4<f32>) -> Fog {
    var ranged = fog;
    if (range.y > 0.0) {
        ranged.be = vec3<f32>(range.x, range.y, fog.be.z);
    }
    return ranged;
}
