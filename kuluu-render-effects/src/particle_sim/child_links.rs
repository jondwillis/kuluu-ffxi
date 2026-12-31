//! The sec2 0x3C links of a child generator. As for a routine or zone generator
//! (docs/zone-immediate-generator-observations-20261222.json), each linked generator stays stopped
//! and emits once for every element its parent births. Wild Oats (ROM/13/74.DAT) draws its impact
//! glow this way: the expiry child `hit1` links `pou0`
//! (docs/paired-effect-readings-implement-d433-w295-20261227.json, wild_oats).

use super::*;

/// The binding of the particle generator `label` with its own children and links, or `None` when
/// it has no drawable mesh. `target_size` is that of its own target. `visited` holds the
/// generators of the chain that leads to it.
pub(super) fn drawable_child(
    def: &ParticleGeneratorDef,
    tier: &ActionAssets,
    global: Option<&ActionAssets>,
    label: ChunkLabel,
    target_size: Option<f32>,
    images: &mut Assets<Image>,
    mats: &mut Assets<FfxiParticleMaterial>,
    visited: &mut std::collections::HashSet<([u8; 4], [u8; 4])>,
) -> Option<ChildFactory> {
    let directory = label.directory;
    let def = &order_scale::scaled(def, target_size);
    let (template, sprite_frames, tex, draw_path) =
        resolve_routine_mesh(tier, global, directory, def, images)?;
    let specular = specular_layer(def, draw_path, tier, global, images);
    let mat = mats.add(
        FfxiParticleMaterial::for_def(def, tex, NO_DAT_ORDER, draw_path).with_specular(specular),
    );
    let children = resolve_child_bindings(
        def,
        tier,
        global,
        directory,
        target_size,
        images,
        mats,
        visited,
    );
    let links = resolve_links(
        def,
        tier,
        global,
        directory,
        target_size,
        images,
        mats,
        visited,
    );
    Some(ChildFactory {
        name: label.name,
        on_expiry: false,
        placement: ChildPlacement::Generator,
        payload: ChildPayload::Draw(Box::new(ChildDraw {
            label,
            def: *def,
            template,
            sprite_frames,
            mat,
            draw_path,
            tracks: GeneratorTracks::resolve(def, directory, tier, None)
                .with_point_spawn(def, directory, tier, global),
            links,
            haze_offset: None,
        })),
        children,
    })
}

fn resolve_links(
    def: &ParticleGeneratorDef,
    tier: &ActionAssets,
    global: Option<&ActionAssets>,
    directory: [u8; 4],
    target_size: Option<f32>,
    images: &mut Assets<Image>,
    mats: &mut Assets<FfxiParticleMaterial>,
    visited: &mut std::collections::HashSet<([u8; 4], [u8; 4])>,
) -> Vec<ChildFactory> {
    let mut links = Vec::new();
    for name in def.immediate_generators.into_iter().flatten() {
        let Some((link_dir, link_def)) = tier.particle_def_scoped(directory, &name) else {
            continue;
        };
        if !visited.insert((link_dir, name)) {
            continue;
        }
        let label = ChunkLabel {
            directory: link_dir,
            name,
        };
        let size = order_scale::copied_size(link_def, target_size);
        links.extend(drawable_child(
            link_def, tier, global, label, size, images, mats, visited,
        ));
        visited.remove(&(link_dir, name));
    }
    links
}

pub(super) fn spawn_mesh_entity(
    commands: &mut Commands,
    mesh: &Handle<Mesh>,
    material: &Handle<FfxiParticleMaterial>,
) -> Entity {
    commands
        .spawn((
            InGameEntity,
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::IDENTITY,
            Visibility::default(),
            bevy::camera::visibility::NoFrustumCulling,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ))
        .id()
}

/// Starts the generators that `links` bind to the child generator at `parent`, and theirs. Each
/// sits in its parent's live frame and ends with it.
pub(super) fn spawn_links(
    sim: &mut ParticleSimulator,
    parent: usize,
    links: Vec<ChildFactory>,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
) {
    let owner = lineage_origin(&sim.generators, parent);
    let light = sim.clock.environment_light;
    for link in links {
        let ChildPayload::Draw(draw) = link.payload else {
            continue;
        };
        let draw = *draw;
        let mesh = meshes.add(empty_mesh());
        let entity = spawn_mesh_entity(commands, &mesh, &draw.mat);
        let source = &sim.generators[parent];
        let mut linked = LiveGenerator {
            immediate_parent: Some(source.entity),
            frame_owner: Some(source.entity),
            expiry_origin: owner,
            stage_target: source.stage_target,
            child_label: Some(draw.label),
            child_factories: link.children,
            setup_position: Vec3::from_array(draw.def.base_position),
            orientation: particle_orientation(&draw.def),
            cam_view: source.cam_view,
            view_depth_axis: source.view_depth_axis,
            stopped: true,
            ..LiveGenerator::new(
                draw.def,
                draw.tracks,
                draw.template,
                draw.sprite_frames,
                draw.draw_path,
                mesh,
                entity,
                source.origin,
            )
        };
        linked.place_in(&BirthFrame::of(source).into());
        linked.take_zone_light(light);
        linked.actor_light = source.actor_light;
        linked.take_ground(sim.ground.as_ref());
        let index = sim.generators.len();
        sim.generators.push(linked);
        spawn_links(sim, index, draw.links, commands, meshes);
    }
}

/// Emits from the linked generator `g` for each new parent element in `births`, and returns its
/// own new elements. The parent element is the anchor of the emission, so the link's parent-copy
/// blocks read it (FFXiMain.dll 30261102_0 creation handler VA 0x1004EE0E;
/// docs/linked-generator-anchor-static-read-implement-2d89-w37-20261228.json).
pub(super) fn emit_at_births(g: &mut LiveGenerator, births: &[AnchorState]) -> Vec<AnchorState> {
    let mut emitted = Vec::new();
    for birth in births {
        // The link already sits in its parent's frame.
        g.anchor = Some(AnchorState {
            frame: BirthFrame::of(g),
            ..*birth
        });
        for _ in 0..emission_count(g) {
            let life = varied_life(g);
            emit(g, life);
            emitted.extend(g.particles.last().map(|p| AnchorState::at_birth(g, p)));
        }
    }
    g.anchor = None;
    emitted
}

/// Emits from the linked generators of the one at `parent`, whose update outside
/// [`advance_simulator`] has just borne its newborn elements.
pub(super) fn emit_linked_births(sim: &mut ParticleSimulator, parent: usize) {
    let source = &sim.generators[parent];
    if source.def.immediate_generators[0].is_none() {
        return;
    }
    let births: Vec<AnchorState> = source
        .particles
        .iter()
        .filter(|p| p.id >= source.first_newborn_id)
        .map(|p| AnchorState::at_birth(source, p))
        .collect();
    emit_from_links(sim, parent, &births);
}

/// The parent's own update can have moved it since its links took their place, so each takes the
/// parent's frame again before it emits.
fn emit_from_links(sim: &mut ParticleSimulator, parent: usize, births: &[AnchorState]) {
    if births.is_empty() {
        return;
    }
    let source = &sim.generators[parent];
    let entity = source.entity;
    let frame: AttachFrame = BirthFrame::of(source).into();
    for index in 0..sim.generators.len() {
        let g = &mut sim.generators[index];
        if g.immediate_parent != Some(entity) {
            continue;
        }
        g.place_in(&frame);
        let emitted = emit_at_births(g, births);
        emit_from_links(sim, index, &emitted);
    }
}
