use super::*;

/// When the client reads an actor model DAT. It reads one on demand when an actor needs the
/// model, after the zone load has finished, so the model's D3m effect meshes keep their
/// authored vertex colour bytes.
///
/// The reference doubles D3m vertex colours only inside the zone DAT read. Readbacks confirm
/// this for zone, global and per-action effect meshes. No actor model mesh has been read back
/// yet; the load-pass gate predicts that the bytes stay raw.
const MODEL_DAT_LOAD: kuluu_render_gfx::action_assets::EffectFileLoad =
    kuluu_render_gfx::action_assets::EffectFileLoad::OutsideZoneLoad;

pub fn load_npc(root: &DatRoot, file_id: u32) -> Result<LoadedActor, String> {
    kuluu_render_core::perf_probe::note_model_load();
    let bytes = read_dat(root, file_id).ok_or_else(|| format!("read npc dat {file_id}"))?;

    load_npc_source(root, file_id, &ResourceDir::from_bytes(bytes))
}

/// A ridden chocobo that one model file holds. It counts as a chocobo of race config `race`, and
/// like [`load_mount_race`] it reads no Info record.
pub fn load_mount_file(root: &DatRoot, race: u8, file_id: u32) -> Result<LoadedActor, String> {
    Ok(LoadedActor {
        chocobo_race: Some(race),
        mount_seats: None,
        cib: None,
        ranged_info: None,
        ..load_npc(root, file_id)?
    })
}

fn load_npc_source(root: &DatRoot, file_id: u32, dir: &ResourceDir) -> Result<LoadedActor, String> {
    let bytes = dir.bytes();
    let skeleton =
        first_skeleton(bytes).ok_or_else(|| format!("no skeleton (0x29) in npc dat {file_id}"))?;
    let skel_meshes = dir.collect_skel_meshes();
    if skel_meshes.is_empty() {
        return Err(format!("no skeleton meshes (0x2A) in npc dat {file_id}"));
    }

    let tree = walk_tree(bytes);
    let mut textures = Vec::new();
    collect_textures(&tree, &mut textures);

    let (schedulers, mut action_assets, _cameras) =
        kuluu_render_gfx::action_assets::parse_action_bytes(bytes);
    action_assets.apply_d3m_load_context(MODEL_DAT_LOAD);

    let (mut animations, battle_clips, routines, rejected_clips, rejected_routines) =
        derive_animation_sets(std::slice::from_ref(dir), &[]);
    let clips: &mut Vec<_> = Arc::make_mut(&mut animations);
    ffxi_dat::motion_prepare::prepare_clips(file_id, bytes, clips);
    ffxi_dat::motion_prepare::prepare_clips(file_id, bytes, &mut action_assets.animations);
    let init = init_timeline(&schedulers, &[]);
    let plate_reference = init
        .and_then(|init| {
            ffxi_dat::scheduler::routine_plate_reference(init.stages.iter().map(|t| &t.stage))
        })
        .unwrap_or(ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE);
    let cib = dir.merged_cib();
    Ok(LoadedActor {
        skeleton: Arc::new(skeleton),
        skel_meshes,
        textures,
        animations,
        battle_clips,
        routines,
        action_assets: Arc::new(action_assets),
        rejected_clips,
        rejected_routines,
        model_dat: model_dat_label(root, file_id),
        chocobo_race: None,
        mount_seats: dir.mount_seats(),
        ranged_info: crate::ranged_motion::own_range_byte(cib.as_ref()),
        cib,
        body_waist: None,
        fixed_light: dir.first_fixed_light(),
        outline: dir.first_outline().map(Arc::new),
        blur_chunk: dir.has_blur_chunk(),
        weapon_handles: Vec::new(),
        engage_routines: EngageRoutines::default(),
        weapon_effects: Default::default(),
        swing_order: swing_dat_order([dir]),
        mount_dismount: None,
        server_search: ServerSearch::default(),
        weapon_mesh_slots: Default::default(),
        plate_reference,
        collision_spheres: dir.first_collision_spheres(),
    })
}

/// The PC look an NPC model with no skeleton of its own builds in its `init` routine
/// (docs/scheduler-look-opcodes-20261212.json). The stages write the actor's race and look words. A standard look
/// then draws only its face word as a new model ([`crate::look_resolver::standard_init_model`]). `None` when the
/// model has a skeleton or its `init` sets no race.
///
/// `init` is read statically, before the actor's first draw, with its sub-routine calls inlined. A call the model
/// DAT does not define resolves in `global`, the file-0 routines: every such model calls the file-0 `hwpc`, which
/// permanently hides model slot 2. That slot already starts hidden on every actor
/// ([`crate::routine_timeline::ActiveSchedulers::hidden_model_slots_now`]), so the look needs nothing more from it.
fn npc_init_look(
    dir: &ResourceDir,
    global: &[Scheduler],
) -> Option<ffxi_dat::scheduler::RoutineLook> {
    if !dir.collect_skeletons().is_empty() {
        return None;
    }
    let schedulers = dir.collect_schedulers();
    let init = init_timeline(&schedulers, global)?;
    ffxi_dat::scheduler::RoutineLook::from_stages(init.stages.iter().map(|t| &t.stage))
}

/// [`npc_init_look`] of the model DAT `file_id`. `None` also when the DAT cannot be read.
pub fn load_npc_init_look(
    root: &DatRoot,
    file_id: u32,
    global: &[Scheduler],
) -> Option<ffxi_dat::scheduler::RoutineLook> {
    npc_init_look(&ResourceDir::from_bytes(read_dat(root, file_id)?), global)
}

/// What the `init` of a model file sets on its actor and the actor keeps when the same routine
/// gives it another body (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct KeptInitValues {
    /// The size in percent. It replaces the size class.
    pub size_percent: Option<u16>,
    pub auto_run_starts_off: bool,
}

/// The [`KeptInitValues`] of the model DAT `file_id`.
pub fn load_npc_kept_values(root: &DatRoot, file_id: u32, global: &[Scheduler]) -> KeptInitValues {
    use ffxi_dat::scheduler::{BodyStage, StageKind};
    let Some(init) = read_dat(root, file_id).and_then(|bytes| {
        init_timeline(&ResourceDir::from_bytes(bytes).collect_schedulers(), global)
    }) else {
        return KeptInitValues::default();
    };
    let stages = || init.stages.iter().map(|timed| &timed.stage);
    KeptInitValues {
        size_percent: ffxi_dat::scheduler::routine_body_size(stages())
            .map(|size| (size * 100.0).round() as u16),
        auto_run_starts_off: stages()
            .filter_map(|stage| match stage.kind {
                StageKind::Body(BodyStage::AutoRunStarts { off }) => Some(off),
                _ => None,
            })
            .next_back()
            .unwrap_or(false),
    }
}

/// The model id the monster model `file_id` redirects to, from the stages of its `init` and `spop` routines that set
/// the model id (see [`ffxi_dat::scheduler::routine_model_redirect`]; a slot-0 stage next to a race stage is a PC face, not a redirect). The reference rebuilds the
/// actor as that model. The last stage wins. `None` when no such stage sets a model id or the DAT cannot be read.
pub fn load_npc_model_redirect(root: &DatRoot, file_id: u32, global: &[Scheduler]) -> Option<u16> {
    let schedulers = ResourceDir::from_bytes(read_dat(root, file_id)?).collect_schedulers();
    let lookup = crate::routine_timeline::RoutineLookup::new()
        .with_dat(&schedulers)
        .with_dat(global);
    [b"init", b"spop"]
        .into_iter()
        .filter(|name| schedulers.iter().any(|s| s.name == **name))
        .filter_map(|name| crate::routine_timeline::ActiveScheduler::from_routine(&lookup, name))
        .filter_map(|routine| {
            ffxi_dat::scheduler::routine_model_redirect(routine.stages.iter().map(|t| &t.stage))
        })
        .next_back()
}

/// `init` of `model` flattened, with calls the model does not define resolved in `global`.
fn init_timeline(
    model: &[Scheduler],
    global: &[Scheduler],
) -> Option<crate::routine_timeline::ActiveScheduler> {
    let lookup = crate::routine_timeline::RoutineLookup::new()
        .with_dat(model)
        .with_dat(global);
    crate::routine_timeline::ActiveScheduler::from_routine(&lookup, b"init")
}

/// Unsupported initialization stays unresolved instead of guessing another resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NpcInitError {
    MissingRoutine,
    RejectedRoutine(String),
    AmbiguousRoutine,
    MissingSelection,
    AmbiguousSelection,
    UnsupportedStage(u8),
    UnsupportedTiming,
    UnsupportedShape,
}

impl std::fmt::Display for NpcInitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unsupported NPC initialization: {self:?}")
    }
}

fn initialized_base(dir: &ResourceDir) -> Result<u16, NpcInitError> {
    let (routines, rejected) = dir.collect_schedulers_with_rejections();
    if let Some(rejected) = rejected.iter().find(|r| r.name == *b"init") {
        return Err(NpcInitError::RejectedRoutine(rejected.reason.clone()));
    }
    let mut init = routines.iter().filter(|r| r.name == *b"init");
    let routine = init.next().ok_or(NpcInitError::MissingRoutine)?;
    if init.next().is_some() {
        return Err(NpcInitError::AmbiguousRoutine);
    }
    select_base(routine)
}

// The qualified initializer has one immediate selector with a one-tick following delay, without branches or nested calls.
// See docs/automaton-resource-composition-observations.json and its received-appearance addendum.
fn select_base(routine: &Scheduler) -> Result<u16, NpcInitError> {
    let mut selection = None;
    for timed in &routine.stages {
        let stage = &timed.stage;
        match stage.raw_type {
            0 | 1
                if stage.stage_words == 2
                    && stage.delay_frames == 0
                    && stage.duration_frames == 0
                    && timed.frame <= 1 => {}
            0x98 if stage.stage_words == 3 => {
                if selection.is_some() {
                    return Err(NpcInitError::AmbiguousSelection);
                }
                if timed.frame != 0 || stage.delay_frames != 1 || stage.duration_frames != 0 {
                    return Err(NpcInitError::UnsupportedTiming);
                }
                // The parser carries a 0x98 value as a look payload, not as a DatId.
                let model = match stage.look {
                    Some(ffxi_dat::scheduler::LookStage::Slot { model_id, .. }) => model_id,
                    _ => 0,
                };
                selection = Some(model);
            }
            opcode => return Err(NpcInitError::UnsupportedStage(opcode)),
        }
    }
    let selection = selection.ok_or(NpcInitError::MissingSelection)?;
    if routine.stages.len() != 3
        || routine.stages[0].stage.raw_type != 1
        || routine.stages[1].stage.raw_type != 0x98
        || routine.stages[2].stage.raw_type != 0
    {
        return Err(NpcInitError::UnsupportedShape);
    }
    Ok(selection)
}

/// Resolves the authored base before requiring a skeleton from either source.
/// This loads the qualified dependency shape; it does not execute a general initialization scheduler.
pub fn load_initialized_npc(
    root: &DatRoot,
    appearance_file_id: u32,
) -> Result<LoadedActor, String> {
    kuluu_render_core::perf_probe::note_model_load();
    let appearance = ResourceDir::from_bytes(
        read_dat(root, appearance_file_id)
            .ok_or_else(|| format!("read NPC appearance dat {appearance_file_id}"))?,
    );
    load_initialized_source(root, appearance_file_id, &appearance)
}

fn has_self_contained_model(appearance: &ResourceDir) -> bool {
    appearance
        .collect_skeletons()
        .first()
        .is_some_and(|s| !s.joints.is_empty())
        && appearance
            .collect_skel_meshes()
            .iter()
            .any(|mesh| mesh.meshes.iter().any(|part| !part.vertices.is_empty()))
}

fn load_initialized_source(
    root: &DatRoot,
    appearance_file_id: u32,
    appearance: &ResourceDir,
) -> Result<LoadedActor, String> {
    load_appearance_selection(
        root,
        appearance_file_id,
        appearance,
        initialized_base(appearance),
        |base| load_selected_source(root, appearance_file_id, appearance, base),
    )
}

fn load_appearance_selection(
    root: &DatRoot,
    appearance_file_id: u32,
    appearance: &ResourceDir,
    selection: Result<u16, NpcInitError>,
    load_selection: impl FnOnce(u16) -> Result<LoadedActor, String>,
) -> Result<LoadedActor, String> {
    match selection {
        // Accepted selectors retain their dependency requirements, including failed base loads.
        Ok(base) => load_selection(base),
        Err(reason) if has_self_contained_model(appearance) => {
            // Preserve the former same-file loader without executing unqualified initialization semantics.
            warn!("NPC appearance dat {appearance_file_id} retains legacy self-contained loading: {reason}");
            load_npc_source(root, appearance_file_id, appearance)
        }
        Err(reason) => Err(reason.to_string()),
    }
}

fn load_selected_source(
    root: &DatRoot,
    appearance_file_id: u32,
    appearance: &ResourceDir,
    base_model: u16,
) -> Result<LoadedActor, String> {
    if base_model == 0 {
        // Zero selects the appearance alone; it must never enter the ordinary model-ID mapping.
        if !has_self_contained_model(appearance) {
            return Err("zero NPC base requires a self-contained appearance source".into());
        }
        return load_npc_source(root, appearance_file_id, appearance);
    }
    let base_file_id = crate::look_resolver::npc_dat_id(base_model);
    if base_file_id == appearance_file_id {
        return Err("NPC initialization selects its own appearance as base".into());
    }
    let base = ResourceDir::from_bytes(
        read_dat(root, base_file_id)
            .ok_or_else(|| format!("read initialized NPC base dat {base_file_id}"))?,
    );
    compose_npc(root, base_file_id, appearance_file_id, &base, appearance)
}

fn compose_npc(
    root: &DatRoot,
    base_file_id: u32,
    appearance_file_id: u32,
    base: &ResourceDir,
    appearance: &ResourceDir,
) -> Result<LoadedActor, String> {
    // Only these disjoint roles are qualified. Other shapes need their own composition contract.
    if !appearance.collect_skeletons().is_empty()
        || !appearance.collect_animations().is_empty()
        || appearance.merged_cib().is_some()
        || !base.collect_skel_meshes().is_empty()
    {
        return Err("unsupported overlap between NPC base and appearance roles".into());
    }
    let mut skeletons = base.collect_skeletons();
    if skeletons.len() != 1 {
        return Err(format!(
            "NPC base dat {base_file_id} must contain one skeleton"
        ));
    }
    let skel_meshes = appearance.collect_skel_meshes();
    if skel_meshes.is_empty() {
        return Err(format!(
            "no skeleton meshes in NPC appearance dat {appearance_file_id}"
        ));
    }
    let (animations, battle_clips, base_routines, rejected_clips, mut rejected_routines) =
        derive_animation_sets(std::slice::from_ref(base), &[]);
    let mut routines = (*base_routines).clone();
    let (appearance_routines, rejected) = appearance.collect_schedulers_with_rejections();
    rejected_routines.extend(rejected);
    for routine in appearance_routines {
        // Initialization has already supplied the dependency; it must not run again on the composed actor.
        if routine.name == *b"init" {
            continue;
        }
        if routines.insert(DatId(routine.name), routine).is_some() {
            return Err("unsupported NPC routine collision between base and appearance".into());
        }
    }
    let mut textures = Vec::new();
    collect_textures(&walk_tree(base.bytes()), &mut textures);
    let mut appearance_textures = Vec::new();
    collect_textures(&walk_tree(appearance.bytes()), &mut appearance_textures);
    if appearance_textures
        .iter()
        .any(|a| textures.iter().any(|b| a.name == b.name))
    {
        return Err("unsupported NPC texture collision between base and appearance".into());
    }
    textures.extend(appearance_textures);
    let (_, mut action_assets, _) =
        kuluu_render_gfx::action_assets::parse_action_bytes(base.bytes());
    action_assets.apply_d3m_load_context(MODEL_DAT_LOAD);
    let (_, mut appearance_assets, _) =
        kuluu_render_gfx::action_assets::parse_action_bytes(appearance.bytes());
    appearance_assets.apply_d3m_load_context(MODEL_DAT_LOAD);
    merge_disjoint_actions(&mut action_assets, &appearance_assets)?;
    Ok(LoadedActor {
        skeleton: Arc::new(skeletons.remove(0)),
        skel_meshes,
        textures,
        animations,
        battle_clips,
        routines: Arc::new(routines),
        action_assets: Arc::new(action_assets),
        rejected_clips,
        rejected_routines,
        model_dat: format!(
            "base={} appearance={}",
            model_dat_label(root, base_file_id),
            model_dat_label(root, appearance_file_id)
        ),
        chocobo_race: None,
        mount_seats: None,
        cib: base.merged_cib(),
        body_waist: None,
        fixed_light: base
            .first_fixed_light()
            .or_else(|| appearance.first_fixed_light()),
        outline: base
            .first_outline()
            .or_else(|| appearance.first_outline())
            .map(Arc::new),
        blur_chunk: base.has_blur_chunk() || appearance.has_blur_chunk(),
        weapon_handles: Vec::new(),
        engage_routines: EngageRoutines::default(),
        weapon_effects: Default::default(),
        ranged_info: None,
        swing_order: swing_dat_order([base, appearance]),
        mount_dismount: None,
        server_search: ServerSearch::default(),
        weapon_mesh_slots: Default::default(),
        plate_reference: ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE,
        collision_spheres: Vec::new(),
    })
}

fn merge_disjoint_actions(
    base: &mut kuluu_render_gfx::action_assets::ActionAssets,
    appearance: &kuluu_render_gfx::action_assets::ActionAssets,
) -> Result<(), String> {
    macro_rules! reject_overlap {
        ($($field:ident),+ $(,)?) => {$(
            if appearance.$field.keys().any(|key| base.$field.contains_key(key)) {
                return Err(concat!("unsupported NPC action resource collision: ", stringify!($field)).into());
            }
        )+};
    }
    reject_overlap!(
        generators,
        d3ms,
        d3ms_by_dir,
        mmbs,
        sprite_sheets,
        sprite_sheets_by_dir,
        seps,
        images,
        images_by_name,
        images_by_qualified_name,
        emitters,
        particle_defs,
        sound_defs,
        distortion_defs,
        particle_defs_by_dir,
        particle_def_dirs,
        keyframes,
        keyframes_by_dir
    );
    base.extend_missing_from(appearance);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn initializer(payload: u32) -> Scheduler {
        let mut bytes = vec![0; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
        bytes.extend_from_slice(&[1, 2, 0, 0, 0, 0, 0, 0]);
        bytes.extend_from_slice(&[0x98, 3, 0, 0, 1, 0, 0, 0]);
        bytes.extend_from_slice(&payload.to_le_bytes());
        bytes.extend_from_slice(&[0, 2, 0, 0, 0, 0, 0, 0]);
        Scheduler::parse(*b"init", &bytes).unwrap()
    }

    /// The Dynamis orc statue (model 1056) and Morimar (model 2671) each hold one D3m that no
    /// generator in the DAT links. The reference draws neither; a static part drew each as a flat quad.
    /// Darkness (model 2941) holds the unlinked white D3m `tm00`. Its generator `tm00` links `tm20`.
    /// As a static part, `tm00` drew a light grey dome that outlasted the mob.
    #[test]
    fn generator_unowned_d3m_draws_no_static_actor_part() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (model, name) in [(1056u16, *b"gr  "), (2671, *b"gp  "), (2941, *b"tm00")] {
            let loaded =
                load_npc(&root, crate::look_resolver::npc_dat_id(model)).expect("installed model");
            let d3m = loaded
                .action_assets
                .d3ms
                .get(&name)
                .unwrap_or_else(|| panic!("model {model} holds D3m {name:?}"));
            assert!(
                loaded
                    .action_assets
                    .particle_defs
                    .values()
                    .all(|def| def.mesh_id != name),
                "model {model}: no generator links {name:?}"
            );
            let parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
            let skeletal_buffers = loaded
                .skel_meshes
                .iter()
                .flat_map(|mesh| &mesh.meshes)
                .filter(|buffer| !buffer.vertices.is_empty())
                .count();
            let mut meshes = Assets::<Mesh>::default();
            let handles = add_part_meshes(&parts, &mut meshes);
            assert!(handles.len() <= skeletal_buffers, "model {model}");
            assert_eq!(handles.len(), parts.skel_built.len(), "model {model}");
            let d3m_texture = d3m.texture_name_str();
            assert!(
                parts
                    .skel_built
                    .iter()
                    .all(|part| part.texture_name != d3m_texture),
                "model {model}: {d3m_texture:?} is drawn as a static part"
            );
        }
    }

    /// The glass sphere of clea (model 298) is effect-only: the DAT holds no skeletal mesh, and
    /// its D3m meshes (`tm`, `uh`, `gp`) draw through generators that the routines start. The
    /// reference ends them with the entity; Kuluu draws no body part for it.
    #[test]
    fn installed_clea_298_has_no_body_and_draws_through_generators() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(298)).expect("model 298");
        assert!(prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0)
            .skel_built
            .is_empty());
        for name in [*b"tm  ", *b"uh  ", *b"gp  "] {
            assert!(loaded.action_assets.d3ms.contains_key(&name), "{name:?}");
            assert!(
                loaded
                    .action_assets
                    .particle_defs
                    .values()
                    .any(|def| def.mesh_id == name),
                "a generator links {name:?}"
            );
        }
    }

    /// Crystal Fetter (model 2139) draws its additive `aur1`/`aur2` discs and its sigils from
    /// D3m meshes in the model DAT. The client reads that DAT after the zone load, so the meshes
    /// keep the authored bytes (byte/255) and do not take the doubled zone-load form (byte/128).
    #[test]
    fn installed_model_dat_meshes_keep_raw_vertex_colors() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let file_id = crate::look_resolver::npc_dat_id(2139);
        let bytes = read_dat(&root, file_id).expect("installed model");
        let (_, doubled, _) = kuluu_render_gfx::action_assets::parse_action_bytes(&bytes);
        let loaded = load_npc(&root, file_id).expect("installed model");
        let raw = ffxi_dat::d3m::VERTEX_COLOR_DIVISOR / ffxi_dat::d3m::RAW_VERTEX_COLOR_DIVISOR;
        let mut lit = 0;
        for (name, mesh) in &doubled.d3ms {
            let kept = &loaded.action_assets.d3ms[name];
            for (d, k) in mesh.vertices.iter().zip(&kept.vertices) {
                for (dc, kc) in d.color.iter().zip(k.color) {
                    assert!((dc * raw - kc).abs() < 1e-6, "{name:?}: {kc} vs {dc}");
                    lit += usize::from(kc > 0.0);
                }
            }
        }
        assert!(
            doubled.d3ms.contains_key(b"aur1") && lit > 0,
            "model 2139 holds lit D3m meshes"
        );
    }

    /// The model 2367 death cast `cst0` attaches the texture `un` to the body with stage 0x40. The
    /// overlay resolves it by DatId from the model DAT.
    #[test]
    fn installed_shinryu_death_overlay_texture_is_in_the_model_dat() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded =
            load_npc(&root, crate::look_resolver::npc_dat_id(2367)).expect("installed model");
        assert!(loaded.action_assets.images.contains_key(b"un  "));
    }

    /// Seed Mandragora (model 2352), the lamia (model 1640) and the plated troll (model 1680) hold
    /// D3m meshes beside their skeletal body. As static parts, those meshes drew a gradient
    /// rectangle, a white half-disc and a flat quad. The reference draws D3m meshes only through
    /// generators. The mandragora and lamia sections carry no specular flag, so every section keeps
    /// its alpha test and the lamia tail blade stays cut to its texture.
    #[test]
    fn monster_d3m_meshes_stay_out_of_alpha_tested_skeletal_parts() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (model, d3m_names, all_alpha_tested) in [
            (2352u16, &[*b"pp  ", *b"gp  ", *b"un  "][..], true),
            (1640, &[*b"bp  ", *b"pp  ", *b"gp  "][..], true),
            (1680, &[*b"bp  ", *b"pp  ", *b"gp  "][..], false),
        ] {
            let loaded =
                load_npc(&root, crate::look_resolver::npc_dat_id(model)).expect("installed model");
            let parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
            assert!(!parts.skel_built.is_empty(), "model {model} draws its body");
            for name in d3m_names {
                let d3m = loaded
                    .action_assets
                    .d3ms
                    .get(name)
                    .unwrap_or_else(|| panic!("model {model} holds D3m {name:?}"));
                let d3m_texture = d3m.texture_name_str();
                assert!(
                    parts
                        .skel_built
                        .iter()
                        .all(|part| part.texture_name != d3m_texture),
                    "model {model}: {d3m_texture:?} is drawn as a static part"
                );
            }
            if all_alpha_tested {
                assert!(
                    parts.skel_built.iter().all(|part| part.texture_alpha_test),
                    "model {model}: every section keeps its alpha test"
                );
            }
        }
    }

    /// The elementals (models 8 to 15 but 11) hold only untextured triangles, which the client does
    /// not draw. Their particles are the body.
    #[test]
    fn installed_elementals_draw_no_skeletal_part() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for model in [8, 9, 10, 12, 13, 14, 15] {
            let loaded =
                load_npc(&root, crate::look_resolver::npc_dat_id(model)).expect("installed model");
            let parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
            assert!(parts.skel_built.is_empty(), "model {model}");
        }
    }

    /// The Voidwatch Riftworn Pyxis (model 969) holds the flare D3ms `hika` and `pika` beside its
    /// chest. Drawn as static alpha-tested parts they put an opaque black quad behind it.
    #[test]
    fn installed_riftworn_pyxis_969_draws_no_static_flare_quad() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded =
            load_npc(&root, crate::look_resolver::npc_dat_id(969)).expect("installed model");
        let parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
        assert!(!parts.skel_built.is_empty(), "the chest is drawn");
        let mut meshes = Assets::<Mesh>::default();
        assert_eq!(
            add_part_meshes(&parts, &mut meshes).len(),
            parts.skel_built.len(),
            "every static part is a skeletal one"
        );
        for name in [*b"hika", *b"pika"] {
            let d3m = loaded
                .action_assets
                .d3ms
                .get(&name)
                .unwrap_or_else(|| panic!("model 969 holds D3m {name:?}"));
            let d3m_texture = d3m.texture_name_str();
            assert!(
                parts
                    .skel_built
                    .iter()
                    .all(|part| part.texture_name != d3m_texture),
                "{d3m_texture:?} is drawn as a static part"
            );
        }
    }

    /// Kupipi's first Info chunk sets no scale, movement or footstep byte; later ones do. The
    /// Rarab model holds one Info chunk and keeps its scale.
    #[test]
    fn installed_model_scale_and_footstep_read_every_info_chunk() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (file_id, scales, movement, footstep) in [
            (99_909, [0.82, 0.87, 0.92], MovementType::Walking, (1, 0)),
            (1569, [0.85, 1.0, 1.15], MovementType::Walking, (4, 0)),
        ] {
            let loaded = load_npc(&root, file_id).expect("NPC model loads");
            for (graph_size, want) in (0u8..).zip(scales) {
                let subject = ActorSubject::Npc {
                    file_id,
                    graph_size,
                    scale_percent: None,
                };
                let scale: f32 = actor_model_scale(&subject, loaded.cib);
                assert!(
                    (scale - want).abs() < 1e-6,
                    "file {file_id} size class {graph_size}: scale {scale}, want {want}"
                );
            }
            let actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            assert_eq!(actor.movement_type(), movement, "file {file_id}");
            assert_eq!(actor.primary_footstep(), Some(footstep), "file {file_id}");
        }
    }

    #[test]
    fn selector_reads_authored_payload_instead_of_file_adjacency() {
        assert_eq!(select_base(&initializer(1976)), Ok(1976));
        assert_eq!(select_base(&initializer(0x1234_0042)), Ok(66));
        assert_eq!(select_base(&initializer(0)), Ok(0));
    }

    #[test]
    fn selector_refuses_missing_ambiguous_timed_and_conditional_forms() {
        assert_eq!(
            initialized_base(&ResourceDir::from_bytes(Vec::new())),
            Err(NpcInitError::MissingRoutine)
        );
        assert_eq!(
            select_base(&Scheduler::default()),
            Err(NpcInitError::MissingSelection)
        );
        let mut routine = initializer(1976);
        routine.stages.insert(2, routine.stages[1]);
        assert_eq!(select_base(&routine), Err(NpcInitError::AmbiguousSelection));
        for (words, delay, duration, frame) in
            [(2, 1, 0, 0), (3, 2, 0, 0), (3, 1, 1, 0), (3, 1, 0, 1)]
        {
            let mut routine = initializer(1976);
            let stage = &mut routine.stages[1];
            stage.stage.stage_words = words;
            stage.stage.delay_frames = delay;
            stage.stage.duration_frames = duration;
            stage.frame = frame;
            assert!(select_base(&routine).is_err());
        }
        let mut truncated = initializer(1976);
        truncated.stages.pop();
        assert_eq!(select_base(&truncated), Err(NpcInitError::UnsupportedShape));
        let mut routine = initializer(1976);
        routine.stages[0].stage.raw_type = ffxi_dat::scheduler::CONTROL_FLOW_BRANCH_TRUE;
        assert!(matches!(
            select_base(&routine),
            Err(NpcInitError::UnsupportedStage(_))
        ));
    }

    #[test]
    fn installed_automaton_composes_authored_base_and_appearance() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let appearance = ResourceDir::from_bytes(read_dat(&root, 52272).expect("appearance DAT"));
        assert_eq!(initialized_base(&appearance), Ok(1976));
        assert!(appearance.collect_skeletons().is_empty());
        assert!(load_npc(&root, 52272).is_err());
        let loaded = load_initialized_npc(&root, 52272).expect("qualified split-source actor");
        assert_eq!(loaded.skeleton.joints.len(), 67);
        let base = ResourceDir::from_bytes(read_dat(&root, 52271).expect("authored base DAT"));
        let motions = base.collect_animations();
        assert_eq!(motions.len(), 26);
        let source_ids: std::collections::HashSet<_> =
            motions.iter().map(|motion| motion.id).collect();
        assert_eq!(source_ids.len(), 25);
        // Both source directories contain the same rx10 bytes; name deduplication loses no distinct motion.
        let duplicates: Vec<_> = ffxi_dat::chunk::walk(base.bytes())
            .flatten()
            .filter(|chunk| chunk.kind == ChunkKind::AnimMo2 as u8 && chunk.name == *b"rx10")
            .collect();
        assert_eq!(duplicates.len(), 2);
        assert_eq!(duplicates[0].data, duplicates[1].data);
        let loaded_ids: std::collections::HashSet<_> =
            loaded.animations.iter().map(|motion| motion.id).collect();
        assert_eq!(loaded_ids, source_ids);
        assert_eq!(loaded.animations.len(), source_ids.len());
        let names: Vec<_> = loaded
            .skel_meshes
            .iter()
            .map(|mesh| mesh.id.as_str())
            .collect();
        assert_eq!(names, ["hh_b", "hh_h", "hh_1"]);
        assert!(!loaded.routines.contains_key(&DatId(*b"init")));
        assert!(loaded.routines.contains_key(&DatId(*b"spop")));
        let prepared = prepare_actor_parts(
            &loaded,
            loaded.textures.iter().map(|t| t.name.clone()).collect(),
            0.0,
            1.0,
        );
        assert!(!prepared.skel_built.is_empty());
        assert!(loaded.cib.is_some());
    }

    #[test]
    fn existing_self_contained_fixture_survives_absent_selection_and_zero_base() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        // The existing rabbit_tester fixture names the self-contained Rarab resource.
        const RARAB_FILE: u32 = 1569;
        let appearance = ResourceDir::from_bytes(read_dat(&root, RARAB_FILE).expect("Rarab DAT"));
        assert_eq!(
            initialized_base(&appearance),
            Err(NpcInitError::MissingSelection)
        );
        let ordinary = load_npc(&root, RARAB_FILE).expect("existing self-contained loader");
        let preserved = load_initialized_npc(&root, RARAB_FILE).expect("same-file preservation");
        let zero = load_selected_source(&root, RARAB_FILE, &appearance, 0)
            .expect("zero selects appearance alone");
        let missing = load_appearance_selection(
            &root,
            RARAB_FILE,
            &appearance,
            Err(NpcInitError::MissingRoutine),
            |_| panic!("missing initialization must not request a base"),
        )
        .expect("missing initializer preserves the same source");
        for actor in [preserved, zero, missing] {
            assert_eq!(actor.model_dat, ordinary.model_dat);
            assert_eq!(actor.skeleton.joints.len(), ordinary.skeleton.joints.len());
            assert_eq!(actor.animations.len(), ordinary.animations.len());
            let ids = |actor: &LoadedActor| {
                actor
                    .skel_meshes
                    .iter()
                    .map(|mesh| mesh.id)
                    .collect::<Vec<_>>()
            };
            assert_eq!(ids(&actor), ids(&ordinary));
        }
    }

    #[test]
    fn accepted_base_selection_cannot_fall_back_after_dependency_failure() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let appearance = ResourceDir::from_bytes(read_dat(&root, 1569).expect("Rarab DAT"));
        assert!(has_self_contained_model(&appearance));
        let result = load_appearance_selection(&root, 1569, &appearance, Ok(1976), |base| {
            assert_eq!(base, 1976);
            Err("required authored base is unavailable".into())
        });
        assert!(
            matches!(result, Err(ref reason) if reason == "required authored base is unavailable")
        );
        assert!(
            load_selected_source(&root, 1569, &appearance, 1976).is_err(),
            "unsupported role overlap also stays unresolved after an accepted selector"
        );
    }

    #[test]
    fn mesh_only_appearance_never_uses_an_adjacent_base_without_authored_selection() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut bytes = read_dat(&root, 52272).expect("appearance DAT");
        let init_offset = ffxi_dat::chunk::walk(&bytes)
            .flatten()
            .find(|chunk| chunk.kind == ChunkKind::Scheduler as u8 && chunk.name == *b"init")
            .expect("authored init resource")
            .offset;
        bytes[init_offset..init_offset + 4].copy_from_slice(b"skip");
        let missing_init = ResourceDir::from_bytes(bytes);
        assert!(!has_self_contained_model(&missing_init));
        assert!(
            read_dat(&root, 52271).is_some(),
            "adjacent base exists but is not a fallback"
        );
        let missing = load_initialized_source(&root, 52272, &missing_init);
        assert!(matches!(missing, Err(ref error) if error.contains("MissingRoutine")));
        let zero = load_selected_source(&root, 52272, &missing_init, 0);
        assert!(matches!(zero, Err(ref error) if error.contains("zero NPC base")));
    }

    #[test]
    fn initialized_and_self_contained_models_do_not_alias_in_cache() {
        let quality = kuluu_render_gfx::zone_texture::TextureQuality {
            mipmaps: false,
            anisotropy: 1,
        };
        let ordinary = ActorSubject::Npc {
            file_id: 52272,
            graph_size: 0,
            scale_percent: None,
        };
        let initialized = ActorSubject::InitializedNpc {
            appearance_file_id: 52272,
            graph_size: 0,
            scale_percent: None,
        };
        assert!(prep_key(&ordinary, quality) != prep_key(&initialized, quality));
        let replacement = ActorSubject::InitializedNpc {
            appearance_file_id: 52273,
            graph_size: 0,
            scale_percent: None,
        };
        assert!(prep_key(&initialized, quality) != prep_key(&replacement, quality));
    }

    /// Model 2358 (a festival pavilion) has only `idl `: two root samples, Y 1.3 then 0, at unit key rate.
    /// Its one-frame cycle holds the first sample under any host frame steps, so the preserved root Y
    /// reaches the posed root and differs from the vertical-lock policy by the full sample.
    #[test]
    fn single_interval_idle_publishes_its_entry_root_sample() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(2358)).expect("model 2358");
        let idle = &loaded.animations[..];
        assert!(
            idle.len() == 1 && idle[0].num_frames == 2 && idle[0].key_frame_duration == 1.0,
            "model 2358 no longer ships one two-sample idle"
        );
        let samples = &idle[0].key_frame_sets[&0];
        assert_eq!(
            (samples[0].translation[1], samples[1].translation[1]),
            (1.3, 0.0)
        );
        let root_y = |policy: PosePolicy| {
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            actor.set_pose_policy(policy);
            (0..40)
                .map(|step| {
                    advance_actor_pose_standalone(
                        &mut actor,
                        0.37 + (step % 5) as f32 * 0.29,
                        None,
                    );
                    actor.world_pose()[0].w_axis.y
                })
                .collect::<Vec<_>>()
        };
        let preserved = root_y(PosePolicy::ACTOR_BASELINE);
        let locked = root_y(PosePolicy {
            vertical_root: ffxi_actor::skeleton_instance::VerticalRootMotion::Lock,
            ..PosePolicy::ACTOR_BASELINE
        });
        assert!(
            preserved.iter().all(|y| (y - 1.3).abs() < 1e-5),
            "{preserved:?}"
        );
        assert!(locked.iter().all(|y| y.abs() < 1e-5), "{locked:?}");
    }

    const MODEL_1012: u16 = 1012;

    /// The file-0 routines and the model 1012 DAT, or `None` without an install.
    fn model_1012_sources() -> Option<(DatRoot, Vec<Scheduler>, ResourceDir)> {
        let root = ffxi_dat::archive::open_test_install()?;
        let global =
            ResourceDir::from_bytes(read_dat(&root, 0).expect("file 0")).collect_schedulers();
        let model = ResourceDir::from_bytes(
            read_dat(&root, crate::look_resolver::npc_dat_id(MODEL_1012)).expect("model 1012 DAT"),
        );
        Some((root, global, model))
    }

    /// Model 1012's `init` calls `hwpc`, which only file 0 defines: the call resolves there and inlines its
    /// permanent slot-2 hide; without file 0 it is dropped. The look comes from the model's own stages either way.
    #[test]
    fn init_look_resolves_a_missing_sub_routine_in_file_zero() {
        let Some((_root, global, model)) = model_1012_sources() else {
            return;
        };
        let routines = model.collect_schedulers();
        let hides = |global: &[Scheduler]| -> Vec<(u16, bool)> {
            init_timeline(&routines, global)
                .expect("model 1012 init")
                .stages
                .iter()
                .filter_map(|t| t.stage.model_visibility)
                .map(|mv| (mv.slot, mv.hidden))
                .collect()
        };
        assert_eq!(hides(&global), [(2, true)]);
        assert!(hides(&[]).is_empty());

        let look = npc_init_look(&model, &global).expect("model 1012 builds a look");
        assert_eq!(look.race, 1);
        assert_eq!(look.slots, [29, 1, 0x11, 0x32, 0x17, 0x11, 0x9B, 0, 0]);
        assert_eq!(npc_init_look(&model, &[]), Some(look));
    }

    /// Model 1012 has no skeleton, so its own DAT cannot load. Its `init` look resolves through the PC path, which
    /// the dispatch uses only for the appearance look kinds: the race-1 skeleton and motions with the equipment-table
    /// parts of the look's slots (docs/scheduler-look-opcodes-20261212.json `model_1012.resolved_file_ids`).
    #[test]
    fn model_1012_loads_as_its_race_1_init_look() {
        const RESOLVED_FILE_IDS: [u32; 9] = [7109, 7113, 7385, 7674, 7903, 8153, 8547, 41199, 9416];
        let Some((root, global, _)) = model_1012_sources() else {
            return;
        };
        assert!(load_npc(&root, crate::look_resolver::npc_dat_id(MODEL_1012)).is_err());
        let look =
            crate::look_resolver::npc_built_look(&root, MODEL_1012, &global).expect("built look");
        let dll = ffxi_dat::main_dll::MainDll::load(root.root()).expect("main dll");
        let subject = crate::look_resolver::equipped_subject(&dll, 0, look, false, 0, false, None)
            .expect("equipped subject");
        let ActorSubject::Pc {
            race,
            equipment,
            body,
            main_weapon,
            sub_weapon,
            sub_model,
            ..
        } = subject
        else {
            panic!("model 1012 must load through the PC path");
        };
        assert_eq!(race, 1);
        assert_eq!(equipment, RESOLVED_FILE_IDS);
        assert_eq!((body, main_weapon), (Some(7385), Some(8547)));

        let loaded = load_pc_with_motion_family(
            &root,
            race,
            false,
            &equipment,
            body,
            main_weapon,
            sub_weapon,
            sub_model,
            None,
            false,
        )
        .expect("race-1 look loads");
        let hume_male = load_pc(&root, race, false, &[], None, None, None).expect("bare race 1");
        assert_eq!(
            loaded.skeleton.joints.len(),
            hume_male.skeleton.joints.len()
        );
        let parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
        assert!(!parts.skel_built.is_empty(), "the look draws skinned parts");
        assert!(loaded.animations.iter().any(|a| a.id == DatId(*b"idl0")));
        assert!(loaded
            .all_battle_clips()
            .iter()
            .any(|a| a.id == DatId(*b"btl0")));
    }

    fn has_prefix(clips: &[ffxi_dat::skel_anim::SkeletonAnimation], prefix: &str) -> bool {
        clips.iter().any(|a| a.id.starts_with(prefix))
    }

    /// A kind-1 NPC with a player-race look holds the NPC default motion files, which carry no guard clip.
    /// A PC holds the battle set, which does.
    #[test]
    fn galka_npc_motion_set_has_no_guard_clip_but_a_pc_has() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let galka =
            load_pc_with_motion_family(&root, 8, false, &[], None, None, None, None, None, true)
                .expect("galka npc");
        assert!(has_prefix(&galka.animations, "idl0"));
        assert!(!has_prefix(&galka.animations, "gdi"));
        assert!(galka.server_search.npc_default_motion);
        let hume = load_pc(&root, 1, false, &[], None, None, None).expect("hume pc");
        assert!(has_prefix(&hume.all_animations(), "gdi6"));
        assert!(!hume.server_search.npc_default_motion);
    }

    /// The 0x038 search of an idle Tarutaru NPC reaches no battle-only routine; engaged it does.
    #[test]
    fn idle_taru_npc_server_search_omits_the_battle_routines() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let taru =
            load_pc_with_motion_family(&root, 5, false, &[], None, None, None, None, None, true)
                .expect("taru npc");
        let idle = taru.server_search.idle.as_ref().expect("idle set");
        let engaged = taru.server_search.engaged.as_ref().expect("engaged set");
        for key in [b"atb0", b"ati0", b"out0"] {
            let id = DatId::from_name(key);
            assert!(
                !idle.contains_key(&id),
                "{key:?} must not be idle-searchable"
            );
        }
        assert!(
            [b"atb0", b"ati0", b"out0"]
                .iter()
                .any(|key| engaged.contains_key(&DatId::from_name(key))),
            "the battle set joins while engaged"
        );
    }
}

#[cfg(test)]
mod plate_reference_tests {
    use super::*;

    /// Each file that sets a size has no body of its own: model 471 names a body by its look
    /// stages and model 760 by its model id.
    #[test]
    fn installed_files_without_a_body_keep_what_their_init_sets() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (model, size_percent, auto_run_starts_off) in [
            (471, Some(125), false),
            (760, Some(150), true),
            (2179, Some(125), false),
            (1012, None, false),
        ] {
            let file_id = crate::look_resolver::npc_dat_id(model);
            assert!(
                load_npc(&root, file_id).is_err(),
                "model {model} has a body"
            );
            assert_eq!(
                load_npc_kept_values(&root, file_id, &[]),
                KeptInitValues {
                    size_percent,
                    auto_run_starts_off,
                },
                "model {model}"
            );
        }
    }

    #[test]
    fn init_stage_sets_the_plate_reference_of_model_1154_and_not_funguar() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let ei = load_npc(&root, crate::look_resolver::npc_dat_id(1154)).unwrap();
        assert_eq!(ei.plate_reference, 47);
        let funguar = load_npc(&root, crate::look_resolver::npc_dat_id(2775)).unwrap();
        assert_eq!(
            funguar.plate_reference,
            ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE
        );
    }
}
