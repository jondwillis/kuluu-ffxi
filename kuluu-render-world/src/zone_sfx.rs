#![cfg(not(target_arch = "wasm32"))]

use ffxi_dat::ChunkKind;
use std::collections::HashMap;
use std::sync::Arc;
use std::task::Poll;

use bevy::prelude::*;
use ffxi_dat::chunk::ChunkNode;
use ffxi_dat::particle_gen::{
    attach_mode, clock_emission_rate, AttachType, EmissionTiming, KeyFrameTrack, SoundGeneratorDef,
};
use ffxi_dat::sep::Sep;
use ffxi_dat::sound_rail::SoundRail;
use ffxi_dat::weather::WeatherTypeId;
use kuluu_snapshot::Vec3 as WireVec3;

use crate::camera::OperatorCamera;
use crate::transport::VoyageState;
use ffxi_dat::weather::find_weat_type;
use kuluu_render_actors::scene::mzb_to_bevy;
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::{effective_zone_file_id, SceneState};
use kuluu_render_effects::audio::voice_pool::{SeVoice, SeVoicePool};
use kuluu_render_effects::audio::{
    se_mixer, sfx_attenuation_calc3d, AudioMuteState, BgmSlots, EventSoundGains, PcmAudio,
    SfxCache, SfxCameraEar, SoundGroup, ATTACHED_VERTICAL_WEIGHT, UNATTACHED_VERTICAL_WEIGHT,
};
use kuluu_render_effects::particle_sim::{ActorAutoRunEffects, ParticleSimulator};
use kuluu_render_effects::scheduler_runtime::body_stage::AutoRunStartsOff;
use kuluu_render_effects::scheduler_runtime::ActionAssets;
use kuluu_render_effects::scheduler_runtime::{RETAIL_FPS, ROUTINE_FPS};
use kuluu_render_effects::weather_particles::WEAT_DIR;
use kuluu_render_gfx::weather_transition::WeatherTransition;
use kuluu_render_gfx::zone_dat::{require_zone_dats, MainThreadWork, ZoneDatSet, ZoneDats};

/// A voice that an emitter started and that may still play.
#[derive(Debug, Clone, Copy)]
struct ZoneVoice {
    cue: Entity,
    /// The volume index last applied to the voice, before the user's setting.
    placed: u8,
}

/// What an emitter's origin is fixed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SoundAnchor {
    /// The zone: the origin is the world position.
    Zone,
    /// The scenery that passes a ship ([`attach_mode::VOYAGE_FRAME`]).
    Voyage,
    /// The actor whose child the emitter is; its own `GlobalTransform` places it.
    Actor,
}

/// A DAT-placed sound emitter.
///
/// research/XIClient/src/XIClient/source/World/Generator/Effects/CYySoundElem.cpp CYySoundElem::OnPlayUpdate
/// `OnPlayUpdate` re-runs Calc3D every frame; a looping cue is stopped rather than
/// destroyed when the listener leaves `far`, so it can start again on the way back. A clock
/// volume of 0 stops the cue in the same way, and the next one starts from its beginning
/// (docs/zone-sound-volume-track-reference-implement-084c-w511-20261225.json). Every live voice
/// takes the volume of each frame; a stopped timed one-shot does not start again.
#[derive(Component, Debug)]
pub struct ZonePlacedSfx {
    se_id: u32,
    loops: bool,
    /// CYyGenerator.cpp CYyGenerator::Idle — a "never" generator holds one live cue and re-emits only
    /// once it is gone. Every shipped one-shot emitter with a sub-10-frame period is one of
    /// these (58 corpus-wide, most authoring a 1-frame period), so without it they would
    /// re-fire 30 times a second.
    singleton: bool,
    near: f32,
    far: f32,
    origin: Vec3,
    anchor: SoundAnchor,
    /// The line that the origin moves along with the listener.
    rail: Option<Arc<SoundRail>>,
    /// The generator's own weight of the height difference, before the one of its anchor.
    height_weight: Option<f32>,
    frames_per_emission: f32,
    emission_variance: f32,
    countdown_frames: f32,
    /// The Setup 0x17 track that rates this emitter by the Vana'diel clock, and its keys.
    clock_rate_track: Option<[u8; 4]>,
    clock_rate: Option<KeyFrameTrack>,
    /// The sound's volume by the Vana'diel clock. Without one the sound is at full volume.
    volume_track: Option<KeyFrameTrack>,
    rng: u64,
    /// The live voices. A timed one-shot can overlap itself; a loop or a singleton holds one.
    voices: Vec<ZoneVoice>,
    /// The distance and the clock volume leave something to hear, muted or not.
    in_range: bool,
}

impl ZonePlacedSfx {
    /// Moves the origin to the point of the rail that sounds for a listener at `eye`. The
    /// reference does this at every update, and it does not use the generator's own position.
    fn follow_rail(&mut self, eye: Vec3) {
        let Some(rail) = &self.rail else { return };
        if let Some([x, y, z]) = rail.nearest(bevy_to_mzb(eye)) {
            self.origin = mzb_to_bevy(WireVec3 { x, y, z });
        }
    }

    /// Where the emitter sounds from now, and the weight of the vertical distance. Every attach
    /// mode except 0 takes the attached weight, unless the generator states its own.
    fn source(&self, own: Option<&GlobalTransform>, voyage: Mat4) -> (Vec3, f32) {
        let (origin, weight) = match self.anchor {
            SoundAnchor::Zone => (self.origin, UNATTACHED_VERTICAL_WEIGHT),
            SoundAnchor::Voyage => (
                voyage.transform_point3(self.origin),
                ATTACHED_VERTICAL_WEIGHT,
            ),
            SoundAnchor::Actor => (
                own.map_or(self.origin, |t| t.translation()),
                ATTACHED_VERTICAL_WEIGHT,
            ),
        };
        (origin, self.height_weight.unwrap_or(weight))
    }

    /// The volume before the distance and the user's setting, 1.0 for full, in whole steps of
    /// the mixer index.
    fn base_volume(&self, day_fraction: f32) -> f32 {
        let full = f32::from(se_mixer::FULL_INDEX);
        self.volume_track.as_ref().map_or(1.0, |track| {
            (track.sample(day_fraction) * full).round_ties_even() / full
        })
    }

    /// Steps the wait of a timed one-shot emitter. Returns whether a cue is due. A cue that
    /// already plays is a child entity and runs to its end whatever the rate becomes.
    fn cue_due(&mut self, seconds: f32, day_fraction: f32) -> bool {
        let rate = clock_emission_rate(
            self.clock_rate_track,
            self.singleton,
            self.clock_rate.as_ref(),
            day_fraction,
        );
        let mut frames = seconds * RETAIL_FPS;
        if let Some(rate) = rate {
            let mut timing = EmissionTiming {
                frames_per_emission: self.frames_per_emission,
                particles_per_emission: 0,
                wait_frames: self.countdown_frames,
            };
            let open = timing.set_rate(rate);
            self.frames_per_emission = timing.frames_per_emission;
            self.countdown_frames = timing.wait_frames;
            if !open {
                return false;
            }
            // A rate counts emissions per second of the 60 Hz generator clock.
            frames = seconds * ROUTINE_FPS;
        }
        self.countdown_frames -= frames;
        if self.countdown_frames > 0.0 {
            return false;
        }
        let jitter = next_unit(&mut self.rng) * self.emission_variance;
        self.countdown_frames = self.frames_per_emission + jitter;
        true
    }
}

/// research/XIClient/src/XIClient/source/World/Weather/WeatherTransition.cpp WeatherTransition::WeatherTransition activates the generators
/// under the live `weat/<tag>` container and the destructor (:122-145) deactivates them, so
/// those emitters exist only while that weather does. A weather that fades out keeps them until
/// the fade ends (docs/charts/world-render-weather-change.md#drawn-weather-from-s2c-0x057-and-0x00a).
/// The zone's own generators live as long as the zone.
#[derive(Resource, Default)]
pub struct ZoneSfx {
    zone_key: Option<Option<u32>>,
    zone_entities: Vec<Entity>,
    /// The emitters of each `weat/<type>` set that a weather in the sky reads.
    weather_sets: HashMap<WeatherTypeId, WeatherEmitters>,
}

/// The emitters that one weather started. `object` is its `SetShare::object`.
struct WeatherEmitters {
    object: u32,
    entities: Vec<Entity>,
}

/// The sets whose generators run now, each with the weather object that runs it.
fn running_weather_sets(
    transition: Option<&WeatherTransition>,
    zone_weather: &kuluu_render_gfx::weather::ZoneWeather,
) -> HashMap<WeatherTypeId, u32> {
    let shares = transition.map(|transition| {
        transition.set_shares(|weather| Some(zone_weather.resolved_weather_type(weather)))
    });
    match shares.filter(|shares| !shares.is_empty()) {
        Some(shares) => shares
            .into_iter()
            .map(|(set, share)| (set, share.object))
            .collect(),
        None => {
            let set = zone_weather
                .active_weather_type()
                .unwrap_or(ffxi_dat::weather::WEATHER_TYPE_FALLBACK);
            HashMap::from([(set, 0)])
        }
    }
}

impl ZoneSfx {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

// WeatherTransition.cpp ActivateWeatherGenerators gates activation on the generator's auto-run bit. The rest is
// ours: an emitter with no base position and no rail has no world placement to mix from (those are
// the scheduler-driven cues, e.g. `s_ju/weat/clod/tobi/naki`), and an actor-attached emitter
// rides a target this module does not own. The reference starts a voyage-frame generator with
// the unattached ones.
fn is_zone_placed(def: &SoundGeneratorDef) -> bool {
    let anchored = zone_anchor(def) == SoundAnchor::Voyage || def.attach_type == AttachType::None;
    def.auto_run && (def.is_placed() || def.path_ref.is_some()) && anchored
}

/// The inverse of [`mzb_to_bevy`].
fn bevy_to_mzb(point: Vec3) -> [f32; 3] {
    [point.x, -point.y, -point.z]
}

fn zone_anchor(def: &SoundGeneratorDef) -> SoundAnchor {
    if def.attach_mode == attach_mode::VOYAGE_FRAME {
        SoundAnchor::Voyage
    } else {
        SoundAnchor::Zone
    }
}

// A generator names its Sep by a DatId that is only unique within its own chunk directory:
// 308 Sep names in West Ronfaure alone bind to more than one se id. Measured over every
// shipped zone DAT, 5,832 of 5,895 generators resolve in their own directory and the
// remaining 63 only through a whole-file name lookup.
fn flat_sep_index(node: &ChunkNode<'_>, out: &mut HashMap<[u8; 4], Sep>) {
    for child in &node.children {
        if ffxi_dat::kind::ChunkKind::from_u8(child.chunk.kind)
            == Some(ffxi_dat::kind::ChunkKind::Sep)
        {
            if let Ok(sep) = Sep::parse(child.chunk.name, child.chunk.data) {
                out.insert(child.chunk.name, sep);
            }
        }
        flat_sep_index(child, out);
    }
}

/// A zone sound generator with the resources it names.
#[derive(Debug, Clone)]
struct PlacedSound {
    def: SoundGeneratorDef,
    sep: Sep,
    tracks: SoundTracks,
    rail: Option<Arc<SoundRail>>,
}

/// The rail that a sound names, from the directory of its generator, else from anywhere in the
/// file. 52 of the 217 rail sounds of the installed zones name one of another directory.
fn find_rail(node: &ChunkNode<'_>, name: [u8; 4], deep: bool) -> Option<Arc<SoundRail>> {
    let own = node
        .children
        .iter()
        .map(|child| &child.chunk)
        .find(|chunk| chunk.kind == ChunkKind::Path as u8 && chunk.name == name)
        .and_then(|chunk| SoundRail::parse(chunk.data).ok())
        .map(Arc::new);
    if own.is_some() || !deep {
        return own;
    }
    node.children
        .iter()
        .find_map(|child| find_rail(child, name, deep))
}

/// Finds the rails that no directory of a generator has. A sound that has neither a rail nor a
/// position of its own is dropped.
fn settle_rails(zone: &ChunkNode<'_>, sounds: &mut Vec<PlacedSound>) {
    for sound in sounds.iter_mut().filter(|sound| sound.rail.is_none()) {
        sound.rail = sound
            .def
            .path_ref
            .and_then(|name| find_rail(zone, name, true));
    }
    sounds.retain(|sound| sound.rail.is_some() || sound.def.is_placed());
}

/// The clock tracks that a sound generator names, with the curves its records select.
#[derive(Debug, Clone, Default)]
struct SoundTracks {
    clock_rate: Option<KeyFrameTrack>,
    volume: Option<KeyFrameTrack>,
}

impl SoundTracks {
    fn resolve(def: &SoundGeneratorDef, find: impl Fn([u8; 4]) -> Option<KeyFrameTrack>) -> Self {
        Self {
            clock_rate: def
                .clock_emission_rate_track
                .and_then(&find)
                .map(|track| KeyFrameTrack {
                    curve: def.clock_emission_rate_curve,
                    ..track
                }),
            // The reference samples a missing volume track as 0, and so does a track without keys.
            volume: def.tod_volume_track.map(|id| KeyFrameTrack {
                points: find(id).map_or_else(Vec::new, |track| track.points),
                curve: def.tod_volume_curve,
            }),
        }
    }
}

fn collect_placed_sounds(
    node: &ChunkNode<'_>,
    flat: &HashMap<[u8; 4], Sep>,
    skip_weat: bool,
    out: &mut Vec<PlacedSound>,
) {
    let siblings: HashMap<[u8; 4], Sep> = node
        .children
        .iter()
        .filter(|c| {
            ffxi_dat::kind::ChunkKind::from_u8(c.chunk.kind) == Some(ffxi_dat::kind::ChunkKind::Sep)
        })
        .filter_map(|c| {
            Sep::parse(c.chunk.name, c.chunk.data)
                .ok()
                .map(|s| (c.chunk.name, s))
        })
        .collect();

    for child in &node.children {
        let c = &child.chunk;
        if !child.children.is_empty() || c.kind == ChunkKind::Rmp as u8 {
            if !(skip_weat && c.name == WEAT_DIR) {
                collect_placed_sounds(child, flat, skip_weat, out);
            }
            continue;
        }
        if ffxi_dat::kind::ChunkKind::from_u8(c.kind) != Some(ffxi_dat::kind::ChunkKind::Generator)
        {
            continue;
        }
        let Ok(Some(def)) = SoundGeneratorDef::parse(c.data) else {
            continue;
        };
        if !is_zone_placed(&def) {
            continue;
        }
        let Some(sep) = siblings.get(&def.sep_id).or_else(|| flat.get(&def.sep_id)) else {
            continue;
        };
        // Every shipped record names a track of its own directory.
        let tracks = SoundTracks::resolve(&def, |id| {
            node.children
                .iter()
                .map(|c| &c.chunk)
                .find(|c| c.kind == ChunkKind::KeyFrame as u8 && c.name == id)
                .map(|c| KeyFrameTrack::parse(c.data))
        });
        out.push(PlacedSound {
            def,
            sep: *sep,
            tracks,
            rail: def.path_ref.and_then(|name| find_rail(node, name, false)),
        });
    }
}

/// Seeded per emitter so a row of identical bird calls does not fire in
/// lockstep. The countdown is drawn from the same window as the re-emission
/// period rather than started at zero, or every in-range emitter in the zone
/// fires together on the first tick after zone-in (West Ronfaure ships 30+
/// bird calls) and only de-syncs afterwards.
fn emitter(
    def: &SoundGeneratorDef,
    sep: &Sep,
    tracks: SoundTracks,
    origin: Vec3,
    anchor: SoundAnchor,
    index: usize,
) -> ZonePlacedSfx {
    let mut rng = SFX_RNG_SEED ^ (index as u64).wrapping_mul(SFX_RNG_STRIDE);
    let countdown_frames = next_unit(&mut rng) * (def.frames_per_emission + def.emission_variance);
    ZonePlacedSfx {
        se_id: sep.se_id,
        loops: sep.loops(),
        singleton: def.is_singleton(),
        near: def.near,
        far: def.far,
        origin,
        anchor,
        rail: None,
        height_weight: def.height_weight,
        frames_per_emission: def.frames_per_emission,
        emission_variance: def.emission_variance,
        countdown_frames,
        clock_rate_track: def.clock_emission_rate_track,
        clock_rate: tracks.clock_rate,
        volume_track: tracks.volume,
        rng,
        voices: Vec::new(),
        in_range: false,
    }
}

fn spawn_emitters(sounds: &[PlacedSound], commands: &mut Commands, out: &mut Vec<Entity>) {
    for (index, sound) in sounds.iter().enumerate() {
        let bp = sound.def.base_position;
        let origin = mzb_to_bevy(WireVec3 {
            x: bp[0],
            y: bp[1],
            z: bp[2],
        });
        out.push(
            commands
                .spawn((
                    InGameEntity,
                    ZonePlacedSfx {
                        rail: sound.rail.clone(),
                        ..emitter(
                            &sound.def,
                            &sound.sep,
                            sound.tracks.clone(),
                            origin,
                            zone_anchor(&sound.def),
                            index,
                        )
                    },
                ))
                .id(),
        );
    }
}

// research/xim Actor.kt startAutoRunParticles starts every auto-run generator of a model at
// model-ready, the Sep-linked ones included: the Home Point's `snd0` (Sep 9013, a loop) is
// what hums at the crystal. Actor-attached, so it rides the actor root rather than a zone
// placement; a placed or unattached one belongs to the zone pass instead.
pub fn actor_auto_run_sounds(assets: &ActionAssets) -> Vec<(SoundGeneratorDef, Sep)> {
    let mut out: Vec<(SoundGeneratorDef, Sep)> = assets
        .sound_defs
        .iter()
        .filter(|(_, def)| def.auto_run && def.attach_type == AttachType::SourceActor)
        .filter_map(|(name, def)| {
            assets
                .seps
                .get(&def.sep_id)
                .map(|sep| (*name, (*def, *sep)))
        })
        .map(|(_, pair)| pair)
        .collect();
    out.sort_by_key(|(def, sep)| (sep.se_id, def.sep_id));
    out
}

/// Whether an actor's auto-run sound emitters run: `false` while its visibility gate
/// suspends it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorAutoRunSounds {
    running: bool,
}

/// Marks an emitter that `spawn_actor_auto_run_sounds` started for its parent actor.
#[derive(Component, Debug)]
pub struct ActorAutoRunSound;

/// Starts an actor's auto-run sound emitters, and despawns or restarts them as its visibility
/// gate closes or opens. A despawn takes the playing cue, which is the emitter's child.
///
/// The base position is in the actor's DAT-local frame; the root's transform
/// carries the FFXI->Bevy basis, as it does for the actor's particle meshes.
fn spawn_actor_auto_run_sounds(
    q_actors: Query<(
        Entity,
        &ActorAutoRunEffects,
        Option<&ActorAutoRunSounds>,
        Option<&Children>,
    )>,
    q_sounds: Query<(), With<ActorAutoRunSound>>,
    q_parent: Query<&ChildOf>,
    q_off: Query<(), With<AutoRunStartsOff>>,
    suspension: kuluu_render_effects::particle_sim::AutoRunSuspension,
    mut commands: Commands,
) {
    for (actor_root, fx, state, children) in &q_actors {
        let running = !suspension.suspended(actor_root);
        if state.is_some_and(|s| s.running == running) {
            continue;
        }
        commands
            .entity(actor_root)
            .insert(ActorAutoRunSounds { running });
        if !running {
            for child in children.into_iter().flatten() {
                if q_sounds.contains(*child) {
                    commands.entity(*child).try_despawn();
                }
            }
            continue;
        }
        let owner = q_parent.get(actor_root).map_or(actor_root, ChildOf::parent);
        if q_off.contains(owner) {
            continue;
        }
        for (index, (def, sep)) in actor_auto_run_sounds(&fx.assets).iter().enumerate() {
            let local = Vec3::from_array(def.base_position);
            let tracks = SoundTracks::resolve(def, |id| fx.assets.keyframes.get(&id).cloned());
            commands.spawn((
                InGameEntity,
                ActorAutoRunSound,
                ChildOf(actor_root),
                Transform::from_translation(local),
                emitter(def, sep, tracks, local, SoundAnchor::Actor, index),
            ));
        }
    }
}

const SFX_RNG_SEED: u64 = kuluu_render_effects::scheduler_runtime::SPLITMIX64_GOLDEN_RATIO;
const SFX_RNG_STRIDE: u64 = 0x0000_0100_0000_01B3;

// The draw is the high word, so it spans the whole unit interval rather than the lower half.
fn next_unit(state: &mut u64) -> f32 {
    *state = kuluu_render_effects::scheduler_runtime::lcg_next(*state);
    (*state >> u32::BITS) as u32 as f32 / u32::MAX as f32
}

fn sync_zone_sfx(
    scene_state: Res<SceneState>,
    zone_weather: Res<kuluu_render_gfx::weather::ZoneWeather>,
    transition: Option<Res<WeatherTransition>>,
    mut store: ResMut<ZoneSfx>,
    mut commands: Commands,
    dats: Res<ZoneDats>,
) {
    let file_id = effective_zone_file_id(&scene_state.snapshot);
    let wanted = running_weather_sets(transition.as_deref(), &zone_weather);
    let zone_stale = store.zone_key != Some(file_id);

    // OnExit(InGame) does not fire on a zone warp, so the previous set is despawned here.
    if zone_stale {
        for e in store.zone_entities.drain(..) {
            commands.entity(e).try_despawn();
        }
    }
    store.weather_sets.retain(|set, emitters| {
        let keep = !zone_stale && wanted.get(set) == Some(&emitters.object);
        if !keep {
            for &e in &emitters.entities {
                commands.entity(e).try_despawn();
            }
        }
        keep
    });
    let starting: Vec<(WeatherTypeId, u32)> = wanted
        .into_iter()
        .filter(|(set, _)| !store.weather_sets.contains_key(set))
        .collect();
    if !zone_stale && starting.is_empty() {
        return;
    }

    let Poll::Ready(dat) = dats.poll(file_id) else {
        return;
    };
    store.zone_key = Some(file_id);
    for &(set, object) in &starting {
        let entities = Vec::new();
        store
            .weather_sets
            .insert(set, WeatherEmitters { object, entities });
    }
    let Some(dat) = dat else {
        return;
    };
    let _work = MainThreadWork::start("zone_sfx", file_id);

    let tree = ffxi_dat::chunk::walk_tree(dat.bytes());
    let mut flat = HashMap::new();
    flat_sep_index(&tree, &mut flat);

    if zone_stale {
        let mut defs = Vec::new();
        collect_placed_sounds(&tree, &flat, true, &mut defs);
        settle_rails(&tree, &mut defs);
        spawn_emitters(&defs, &mut commands, &mut store.zone_entities);
        info!(
            "zone_sfx: DAT {file_id:?} → {} placed emitter(s)",
            store.zone_entities.len()
        );
    }
    for (set, object) in starting {
        let Some(weat) = find_weat_type(&tree, set) else {
            continue;
        };
        let mut defs = Vec::new();
        collect_placed_sounds(weat, &flat, false, &mut defs);
        settle_rails(&tree, &mut defs);
        let mut entities = Vec::new();
        spawn_emitters(&defs, &mut commands, &mut entities);
        if !entities.is_empty() {
            info!(
                "zone_sfx: DAT {file_id:?} weat/{} → {} placed emitter(s)",
                String::from_utf8_lossy(&set),
                entities.len()
            );
        }
        store
            .weather_sets
            .insert(set, WeatherEmitters { object, entities });
    }
}

/// Gives a playing voice the volume of this frame. A volume of 0 before the user's setting
/// stops it; the setting alone only silences it
/// (docs/zone-sound-volume-track-reference-implement-084c-w511-20261225.json, rules 5 and 6).
/// Returns whether the voice still plays.
fn follow_gain(
    se_id: u32,
    voice: &mut ZoneVoice,
    placed: u8,
    gain: f32,
    sinks: &mut Query<&mut bevy::audio::AudioSink>,
    commands: &mut Commands,
) -> bool {
    if placed == 0 {
        commands.entity(voice.cue).try_despawn();
        return false;
    }
    if let Ok(mut sink) = sinks.get_mut(voice.cue) {
        sink.set_volume(bevy::audio::Volume::Linear(gain));
    }
    if voice.placed != placed {
        voice.placed = placed;
        debug!(target: "audio::sfx", se_id, placed, "zone voice volume");
    }
    true
}

fn update_zone_sfx(
    time: Res<Time>,
    slots: Res<BgmSlots>,
    mute: Res<AudioMuteState>,
    sim: Option<Res<ParticleSimulator>>,
    voyage: Option<Res<VoyageState>>,
    listener: Query<&GlobalTransform, With<OperatorCamera>>,
    mut cache: ResMut<SfxCache>,
    mut pcm_assets: ResMut<Assets<PcmAudio>>,
    mut emitters: Query<(Entity, &mut ZonePlacedSfx, Option<&GlobalTransform>)>,
    mut sinks: Query<&mut bevy::audio::AudioSink>,
    playing: Query<(), With<AudioPlayer<PcmAudio>>>,
    mut pool: ResMut<SeVoicePool>,
    mut commands: Commands,
    gains: Option<Res<EventSoundGains>>,
) {
    if emitters.is_empty() {
        return;
    }
    let Some(install) = slots.install_root.clone() else {
        return;
    };
    // Calc3D measures from `CameraManager::CachedEyePosition` (CYySepRes.cpp CYySepRes::Calc3D), not from
    // the player — unlike the entity-swing cues, whose cutoff is LSB's player-measured
    // streaming radius (see `sfx_attenuation`).
    let Some(camera) = listener.iter().next().map(|xf| SfxCameraEar::new(xf, None)) else {
        return;
    };
    let eye = camera.eye();
    let seconds = time.delta_secs();
    let voyage_frame = voyage.map_or(Mat4::IDENTITY, |voyage| voyage.frame);
    let day_fraction = sim.map_or(0.0, |sim| sim.clock().day_fraction);
    let event_gain = gains.map_or(1.0, |g| g.gain(SoundGroup::Zone));

    // A playing cue is a CHILD of its emitter: despawn is recursive, so a zone warp or an
    // OnExit(InGame) that reaps the emitter cannot leave a waterfall looping in the void.
    for (emitter, mut em, xf) in emitters.iter_mut() {
        em.follow_rail(eye);
        let (origin, vertical_weight) = em.source(xf, voyage_frame);
        // The SE mixer indexes the falloff through the reference curve. Zone sounds stay
        // centred: their pan is unobserved.
        let (behind, _) = camera.place(origin);
        let falloff = sfx_attenuation_calc3d(eye, origin, em.near, em.far, vertical_weight);
        let base = em.base_volume(day_fraction);
        let effects = mute.effects_level() * event_gain;
        let placed = se_mixer::volume_index(base, falloff, behind, 1.0);
        let index = se_mixer::volume_index(base, falloff, behind, effects);
        let gain = if mute.sfx {
            0.0
        } else {
            se_mixer::index_amplitude(index, se_mixer::CENTRE_PAN) * mute.master
        };
        let se_id = em.se_id;
        em.voices.retain_mut(|voice| {
            playing.contains(voice.cue)
                && follow_gain(se_id, voice, placed, gain, &mut sinks, &mut commands)
        });

        if em.loops {
            // A muted run still records each loop, so a silent verification run keeps its log.
            if em.in_range != (index > 0) {
                em.in_range = index > 0;
                info!(target: "audio::sfx", se_id = em.se_id, in_range = em.in_range, index, base, rail = em.rail.is_some(), "zone loop");
            }
            if em.voices.is_empty() && gain > 0.0 {
                if let Some(handle) = cache
                    .handle(&install, &mut pcm_assets, se_id, true)
                    .filter(|_| pool.claim())
                {
                    let cue = commands
                        .spawn((
                            ChildOf(emitter),
                            SeVoice,
                            AudioPlayer(handle),
                            PlaybackSettings::ONCE.with_volume(bevy::audio::Volume::Linear(gain)),
                        ))
                        .id();
                    em.voices.push(ZoneVoice { cue, placed });
                }
            }
            continue;
        }

        if em.singleton {
            if !em.voices.is_empty() {
                continue;
            }
        } else if !em.cue_due(seconds, day_fraction) {
            continue;
        } else if em.clock_rate_track.is_some() && index > 0 {
            // As for a loop, a muted run still records the call.
            info!(target: "audio::sfx", se_id, day_fraction, index, "zone clock call");
        }
        if gain <= 0.0 {
            continue;
        }
        if let Some(handle) = cache
            .handle(&install, &mut pcm_assets, se_id, false)
            .filter(|_| pool.claim())
        {
            let cue = commands
                .spawn((
                    ChildOf(emitter),
                    SeVoice,
                    AudioPlayer(handle),
                    PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(gain)),
                ))
                .id();
            if em.volume_track.is_some() {
                info!(target: "audio::sfx", se_id, day_fraction, index, base, "zone clock volume");
            }
            em.voices.push(ZoneVoice { cue, placed });
        }
    }
}

pub struct ZoneSfxPlugin;

impl Plugin for ZoneSfxPlugin {
    fn build(&self, app: &mut App) {
        require_zone_dats(app);
        app.init_resource::<ZoneSfx>().add_systems(
            Update,
            (sync_zone_sfx, spawn_actor_auto_run_sounds, update_zone_sfx)
                .chain()
                .after(ZoneDatSet)
                // The weather key comes from the set sample_zone_weather selects; unordered,
                // zone-in builds the set once against the `suny` fallback and again the
                // next frame. The in-game gate keeps the launcher backdrop's mirrored zone id
                // from spawning a zone's emitters behind the character-select screen.
                .after(kuluu_render_gfx::weather::WeatherSampleSet)
                .run_if(crate::camera::in_game),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Phanauet Channel: its weat/thdr ships the only placed, auto-run thunderclap emitters
    // (`set1`/`set2`, far 200 / near 150) — permanent scenery if the weather gate is lost.
    const PHANAUET_CHANNEL_ZONE_DAT: u32 = 101;

    fn zone_dat(file_id: u32) -> Option<Vec<u8>> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = root.resolve(file_id).ok()?;
        std::fs::read(loc.path_under(&root)).ok()
    }

    fn placed_sounds(bytes: &[u8], skip_weat: bool) -> Vec<PlacedSound> {
        let tree = ffxi_dat::chunk::walk_tree(bytes);
        let mut flat = HashMap::new();
        flat_sep_index(&tree, &mut flat);
        let mut out = Vec::new();
        collect_placed_sounds(&tree, &flat, skip_weat, &mut out);
        settle_rails(&tree, &mut out);
        out
    }

    fn placed(bytes: &[u8], skip_weat: bool) -> Vec<(SoundGeneratorDef, Sep)> {
        placed_sounds(bytes, skip_weat)
            .into_iter()
            .map(|s| (s.def, s.sep))
            .collect()
    }

    const HOME_POINT_MODEL_DAT: u32 = 1351;
    const HOME_POINT_AMBIENT_SE: u32 = 9013;

    fn sep_body(se_id: u32, flags: u32) -> Vec<u8> {
        let mut body = vec![0u8; 16];
        body[8..12].copy_from_slice(&se_id.to_le_bytes());
        body[12..16].copy_from_slice(&flags.to_le_bytes());
        body
    }

    fn actor_assets(
        defs: &[([u8; 4], SoundGeneratorDef)],
        seps: &[([u8; 4], u32)],
    ) -> ActionAssets {
        let mut assets = ActionAssets::default();
        for (name, def) in defs {
            assets.sound_defs.insert(*name, *def);
        }
        for (name, se_id) in seps {
            assets
                .seps
                .insert(*name, Sep::parse(*name, &sep_body(*se_id, 0)).unwrap());
        }
        assets
    }

    /// Only an auto-run, source-attached Sep generator rides the actor; a zone
    /// placement or a routine-driven cue is someone else's.
    #[test]
    fn actor_auto_run_sounds_take_the_attached_auto_run_generators() {
        let attached = SoundGeneratorDef {
            sep_id: *b"9013",
            auto_run: true,
            attach_type: AttachType::SourceActor,
            far: 20.0,
            ..Default::default()
        };
        let routine_driven = SoundGeneratorDef {
            auto_run: false,
            ..attached
        };
        let placed = SoundGeneratorDef {
            attach_type: AttachType::None,
            base_position: [1.0, 2.0, 3.0],
            ..attached
        };
        let unresolved = SoundGeneratorDef {
            sep_id: *b"none",
            ..attached
        };
        let assets = actor_assets(
            &[
                (*b"snd0", attached),
                (*b"snd1", routine_driven),
                (*b"snd2", placed),
                (*b"snd3", unresolved),
            ],
            &[(*b"9013", HOME_POINT_AMBIENT_SE)],
        );
        let out = actor_auto_run_sounds(&assets);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, attached);
        assert_eq!(out[0].1.se_id, HOME_POINT_AMBIENT_SE);
    }

    /// ROM/3/25.DAT: `snd0` links Sep `9013` (loop flag set), auto-run, attached to the actor.
    #[test]
    fn home_point_model_carries_its_ambient_loop() {
        let Some(bytes) = zone_dat(HOME_POINT_MODEL_DAT) else {
            return;
        };
        let (_, assets, _) = kuluu_render_effects::scheduler_runtime::parse_action_bytes(&bytes);
        let out = actor_auto_run_sounds(&assets);
        assert_eq!(out.len(), 1, "{:?}", out);
        let (def, sep) = out[0];
        assert_eq!(sep.se_id, HOME_POINT_AMBIENT_SE);
        assert!(sep.loops());
        assert!(def.is_singleton());
        assert_eq!(def.far, 20.0);
    }

    // The campfire crackle is a looping cue and the bird calls are one-shots; the Sep loop
    // bit is what separates them without opening 2,947 sound files at zone load.
    #[test]
    fn real_dat_west_ronfaure_placed_emitters_split_by_the_sep_loop_bit() {
        const CAMPFIRE_SE: u32 = 2024;
        const BIRD_SE: [u32; 2] = [2081, 2084];

        let Some(bytes) = zone_dat(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let found = placed(&bytes, true);
        let campfires: Vec<_> = found
            .iter()
            .filter(|(_, s)| s.se_id == CAMPFIRE_SE)
            .collect();
        assert_eq!(campfires.len(), 8, "f_ro/mode/ligh/taki/sef1..sef8");
        for (def, sep) in &campfires {
            assert!(sep.loops(), "the campfire crackle is a looping cue");
            assert_eq!((def.far, def.near), (30.0, 3.0));
        }

        let birds = found
            .iter()
            .filter(|(_, s)| BIRD_SE.contains(&s.se_id))
            .count();
        assert!(birds >= 30, "f_ro/effe/aose/ma*,mb* — got {birds}");
        for (_, sep) in found.iter().filter(|(_, s)| BIRD_SE.contains(&s.se_id)) {
            assert!(!sep.loops(), "the bird calls are one-shots");
        }
    }

    // Weather-scoped emitters must never enter the always-on set, or San d'Oria's rooftops
    // get permanent thunderclaps.
    #[test]
    fn real_dat_weather_emitters_are_excluded_from_the_zone_set() {
        const THUNDERCLAP_SE: u32 = 2020;

        let Some(bytes) = zone_dat(PHANAUET_CHANNEL_ZONE_DAT) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        assert!(
            !placed(&bytes, true)
                .iter()
                .any(|(_, s)| s.se_id == THUNDERCLAP_SE),
            "weat/thdr emitters leaked into the zone-static set"
        );

        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let mut flat = HashMap::new();
        flat_sep_index(&tree, &mut flat);
        let weat = find_weat_type(&tree, *b"thdr").expect("s_ju ships weat/thdr");
        let mut thunder = Vec::new();
        collect_placed_sounds(weat, &flat, false, &mut thunder);
        assert_eq!(thunder.len(), 2, "weat/thdr/set1 and set2");
        for PlacedSound { def, sep, .. } in &thunder {
            assert_eq!(sep.se_id, THUNDERCLAP_SE);
            assert!(!sep.loops());
            assert_eq!((def.far, def.near), (200.0, 150.0));
        }
    }

    // `s_ju/weat/clod/tobi/naki` and its siblings are scheduler-driven: no base position and
    // no auto-run bit. Spawning them as world emitters would put a bird call at the origin.
    #[test]
    fn real_dat_unplaced_and_manual_emitters_are_rejected() {
        let Some(bytes) = zone_dat(PHANAUET_CHANNEL_ZONE_DAT) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        for sound in placed_sounds(&bytes, true) {
            let def = sound.def;
            let sited = def.is_placed() || sound.rail.is_some();
            assert!(sited && def.auto_run, "{def:?}");
        }
    }

    #[test]
    fn sep_resolution_prefers_the_generators_own_directory() {
        let mut flat = HashMap::new();
        flat.insert(
            *b"0111",
            Sep {
                name: *b"0111",
                se_id: 100_011,
                flags: 0,
            },
        );
        let local = Sep {
            name: *b"0111",
            se_id: 100_001,
            flags: 0,
        };
        let mut siblings = HashMap::new();
        siblings.insert(*b"0111", local);
        assert_eq!(
            siblings
                .get(b"0111")
                .or_else(|| flat.get(b"0111"))
                .unwrap()
                .se_id,
            100_001
        );
        assert_eq!(flat.get(b"0111").unwrap().se_id, 100_011);
    }

    // The re-emission period is `frames_per_emission + uirand(emission_variance)`
    // (CYyGenerator.cpp CYyGenerator::Idle), so the jitter draw must stay in the unit interval or a bird
    // call lands outside the authored window.
    #[test]
    fn emission_jitter_draw_stays_in_the_unit_interval() {
        let mut state = SFX_RNG_SEED;
        let mut min = f32::MAX;
        let mut max = f32::MIN;
        for _ in 0..1024 {
            let u = next_unit(&mut state);
            assert!((0.0..=1.0).contains(&u), "{u}");
            min = min.min(u);
            max = max.max(u);
        }
        assert!(min < 0.05 && max > 0.95, "draw range [{min}, {max}]");
    }

    const NIGHT: f32 = 0.0;
    const NOON: f32 = 0.5;
    /// The generator clock at 60 updates per second.
    const TICK_SECONDS: f32 = 1.0 / ROUTINE_FPS;
    const RUN_TICKS: u32 = 1200;

    /// The ticks of a run at which a cue is due.
    fn due_ticks(em: &mut ZonePlacedSfx, day_fraction: f32) -> Vec<u32> {
        (1..=RUN_TICKS)
            .filter(|_| em.cue_due(TICK_SECONDS, day_fraction))
            .collect()
    }

    fn test_sep() -> Sep {
        Sep {
            name: *b"2125",
            se_id: 2125,
            flags: 0,
        }
    }

    fn untracked(def: &SoundGeneratorDef, sep: &Sep) -> ZonePlacedSfx {
        emitter(
            def,
            sep,
            SoundTracks::default(),
            Vec3::ZERO,
            SoundAnchor::Zone,
            0,
        )
    }

    /// A caller that is rated at 0.5 per second by night and at 0 by day.
    fn night_caller() -> ZonePlacedSfx {
        let def = SoundGeneratorDef {
            frames_per_emission: 600.0,
            emission_variance: 430.0,
            max_life_frames: 800.0,
            clock_emission_rate_track: Some(*b"tmse"),
            ..Default::default()
        };
        let track = KeyFrameTrack {
            points: vec![(0.0, 0.5), (0.2, 0.5), (0.3, 0.0), (0.7, 0.0), (1.0, 0.5)],
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        };
        emitter(
            &def,
            &test_sep(),
            SoundTracks {
                clock_rate: Some(track),
                volume: None,
            },
            Vec3::ZERO,
            SoundAnchor::Zone,
            0,
        )
    }

    #[test]
    fn a_zero_clock_rate_starts_no_sound() {
        let mut em = night_caller();
        em.countdown_frames = 0.0;
        assert_eq!(due_ticks(&mut em, NOON), Vec::<u32>::new());

        let mut unresolved = night_caller();
        unresolved.clock_rate = None;
        assert_eq!(due_ticks(&mut unresolved, NIGHT), Vec::<u32>::new());
    }

    #[test]
    fn a_positive_clock_rate_starts_one_sound_each_period() {
        // trunc(60 / 0.5) + 1; the random part of the wait never lasts.
        const PERIOD_TICKS: u32 = 121;
        let mut em = night_caller();
        due_ticks(&mut em, NOON);
        let due = due_ticks(&mut em, NIGHT);
        assert_eq!(due.len() as u32, RUN_TICKS / PERIOD_TICKS);
        for (n, tick) in (1u32..).zip(&due) {
            // One tick of slack for the float sum of the frame steps.
            assert!(tick.abs_diff(n * PERIOD_TICKS) <= n, "{due:?}");
        }
    }

    #[test]
    fn a_sound_generator_without_a_clock_rate_ignores_the_clock() {
        let def = SoundGeneratorDef {
            frames_per_emission: 60.0,
            max_life_frames: 800.0,
            ..Default::default()
        };
        let run = |day_fraction| {
            let mut em = untracked(&def, &test_sep());
            let due = due_ticks(&mut em, day_fraction);
            (due, em.frames_per_emission)
        };
        let (due, period) = run(NOON);
        assert!(!due.is_empty());
        assert_eq!(period, def.frames_per_emission);
        assert_eq!(run(NIGHT), (due, period));
    }

    /// A rail along the x axis of the zone file, 100 yalms long and with a radius of 5.
    fn rail_body() -> Vec<u8> {
        const POINTS: u32 = 0x20;
        const SEGMENTS: u32 = POINTS + 0x10 + 2 * 0x20;
        let mut body = vec![0u8; 0x10];
        body.extend([POINTS, SEGMENTS, 0, 0].map(u32::to_le_bytes).concat());
        body.extend([2u32, 0, 0, 0].map(u32::to_le_bytes).concat());
        for x in [0.0f32, 100.0] {
            body.extend([x, 0.0, 0.0, 5.0].map(f32::to_le_bytes).concat());
            body.extend([0; 16]);
        }
        body.extend([1u32, 0, 0, 0, 0, 1].map(u32::to_le_bytes).concat());
        body
    }

    #[test]
    fn a_rail_sound_follows_the_listener_and_keeps_its_place_without_a_rail() {
        let def = SoundGeneratorDef::default();
        let mut em = untracked(&def, &test_sep());
        em.follow_rail(Vec3::new(40.0, 0.0, 30.0));
        assert_eq!(em.origin, Vec3::ZERO);

        em.rail = Some(Arc::new(SoundRail::parse(&rail_body()).unwrap()));
        for (eye, sounds_at) in [
            (Vec3::new(40.0, 0.0, 30.0), Vec3::new(40.0, 0.0, 5.0)),
            (Vec3::new(60.0, 15.0, 0.0), Vec3::new(60.0, 5.0, 0.0)),
            (Vec3::new(70.0, 0.0, -3.0), Vec3::new(70.0, 0.0, -3.0)),
        ] {
            em.follow_rail(eye);
            assert!(em.origin.distance(sounds_at) < 1e-3, "{:?}", em.origin);
        }
    }

    #[test]
    fn a_sound_without_a_position_needs_the_rail_it_names() {
        let def = SoundGeneratorDef {
            auto_run: true,
            path_ref: Some(*b"gake"),
            ..Default::default()
        };
        assert!(is_zone_placed(&def));
        assert!(!is_zone_placed(&SoundGeneratorDef {
            path_ref: None,
            ..def
        }));

        let body = rail_body();
        let chunk = |name, kind, data| ffxi_dat::chunk::Chunk {
            name,
            kind,
            data,
            offset: 0,
            packed_header: 0,
        };
        let node = |chunk, children| ChunkNode { chunk, children };
        let directory = ChunkKind::Rmp as u8;
        let rail = node(
            chunk(*b"gake", ChunkKind::Path as u8, &body[..]),
            Vec::new(),
        );
        let zone = node(
            chunk(*b"zone", directory, &[]),
            vec![node(chunk(*b"path", directory, &[]), vec![rail])],
        );
        let sound = |path_ref| PlacedSound {
            def: SoundGeneratorDef { path_ref, ..def },
            sep: test_sep(),
            tracks: SoundTracks::default(),
            rail: None,
        };
        assert!(find_rail(&zone, *b"gake", false).is_none());
        let mut sounds = vec![sound(Some(*b"gake")), sound(Some(*b"none"))];
        settle_rails(&zone, &mut sounds);
        assert_eq!(sounds.len(), 1);
        assert!(sounds[0].rail.is_some());
    }

    #[test]
    fn a_height_rule_replaces_the_weight_of_the_anchor() {
        for weight in [0.0, 1.0] {
            let def = SoundGeneratorDef {
                height_weight: Some(weight),
                ..Default::default()
            };
            for anchor in [SoundAnchor::Zone, SoundAnchor::Voyage, SoundAnchor::Actor] {
                let em = emitter(
                    &def,
                    &test_sep(),
                    SoundTracks::default(),
                    Vec3::ONE,
                    anchor,
                    0,
                );
                assert_eq!(em.source(None, Mat4::IDENTITY), (Vec3::ONE, weight));
            }
        }
    }

    fn voyage_sound() -> SoundGeneratorDef {
        SoundGeneratorDef {
            auto_run: true,
            attach_type: AttachType::TargetActorSourceFacing,
            attach_mode: attach_mode::VOYAGE_FRAME,
            base_position: [100.0, 0.0, 200.0],
            max_life_frames: 800.0,
            ..Default::default()
        }
    }

    #[test]
    fn a_voyage_frame_sound_starts_with_the_zone_and_passes_the_ship() {
        let def = voyage_sound();
        assert!(is_zone_placed(&def));
        assert!(!is_zone_placed(&SoundGeneratorDef {
            attach_mode: attach_mode::TARGET_WITH_SOURCE_YAW,
            ..def
        }));

        let origin = Vec3::new(100.0, 0.0, -200.0);
        let em = |anchor| emitter(&def, &test_sep(), SoundTracks::default(), origin, anchor, 0);
        let frame = Mat4::from_translation(Vec3::new(-90.0, 0.0, 0.0));
        assert_eq!(
            em(zone_anchor(&def)).source(None, frame),
            (Vec3::new(10.0, 0.0, -200.0), ATTACHED_VERTICAL_WEIGHT)
        );
        assert_eq!(
            em(SoundAnchor::Zone).source(None, frame),
            (origin, UNATTACHED_VERTICAL_WEIGHT)
        );
    }

    fn zone_sfx_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<AudioMuteState>()
            .init_resource::<SfxCache>()
            .init_resource::<Assets<PcmAudio>>()
            .init_resource::<SeVoicePool>()
            .insert_resource(BgmSlots {
                install_root: Some(std::path::PathBuf::new()),
                ..Default::default()
            })
            .add_systems(Update, update_zone_sfx);
        app
    }

    /// Spawns an emitter that already plays `count` voices at full volume.
    fn playing_emitter(app: &mut App, mut em: ZonePlacedSfx, count: usize) -> Entity {
        let world = app.world_mut();
        em.voices = (0..count)
            .map(|_| ZoneVoice {
                cue: world.spawn(AudioPlayer(Handle::<PcmAudio>::default())).id(),
                placed: se_mixer::FULL_INDEX,
            })
            .collect();
        world.spawn(em).id()
    }

    /// The volume index of each voice that the emitter still holds.
    fn voice_volumes(app: &App, emitter: Entity) -> Vec<u8> {
        let em = app.world().get::<ZonePlacedSfx>(emitter).expect("emitter");
        em.voices.iter().map(|voice| voice.placed).collect()
    }

    #[test]
    fn a_running_one_shot_follows_the_listener_and_stops_out_of_range() {
        let timed = SoundGeneratorDef {
            near: 5.0,
            far: 25.0,
            max_life_frames: 800.0,
            ..Default::default()
        };
        let singleton = SoundGeneratorDef {
            max_life_frames: 0.0,
            ..timed
        };
        let mut app = zone_sfx_app();
        let camera = app
            .world_mut()
            .spawn((OperatorCamera, GlobalTransform::IDENTITY))
            .id();
        let mut overlapping = untracked(&timed, &test_sep());
        assert!(!overlapping.singleton);
        overlapping.countdown_frames = f32::MAX;
        let held = untracked(&singleton, &test_sep());
        assert!(held.singleton && held.volume_track.is_none());
        let overlapping = playing_emitter(&mut app, overlapping, 2);
        let held = playing_emitter(&mut app, held, 1);
        let cues: Vec<Entity> = [overlapping, held]
            .iter()
            .flat_map(|e| &app.world().get::<ZonePlacedSfx>(*e).unwrap().voices)
            .map(|voice| voice.cue)
            .collect();

        // The camera looks down -Z, so at a negative z the emitter is behind it.
        for (z, volume) in [(0.0, 127), (15.0, 63), (-15.0, 41), (20.0, 31)] {
            *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
                GlobalTransform::from_xyz(0.0, 0.0, z);
            app.update();
            assert_eq!(voice_volumes(&app, overlapping), [volume; 2], "z {z}");
            assert_eq!(voice_volumes(&app, held), [volume], "z {z}");
        }

        // The user's setting silences a voice and keeps it.
        app.world_mut().resource_mut::<AudioMuteState>().effects = 0.0;
        app.update();
        assert_eq!(voice_volumes(&app, overlapping), [31; 2]);
        assert!(cues.iter().all(|cue| app.world().get_entity(*cue).is_ok()));

        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
            GlobalTransform::from_xyz(0.0, 0.0, 30.0);
        app.update();
        assert!(voice_volumes(&app, overlapping).is_empty());
        assert!(voice_volumes(&app, held).is_empty());
        assert!(cues.iter().all(|cue| app.world().get_entity(*cue).is_err()));
    }

    /// Runs one update of an emitter that already plays a cue, with the camera on the emitter
    /// and the clock at midnight. Returns whether the cue still plays.
    fn cue_plays_on(mut em: ZonePlacedSfx) -> bool {
        let mut app = zone_sfx_app();
        let world = app.world_mut();
        world.spawn((OperatorCamera, GlobalTransform::IDENTITY));
        let cue = world.spawn(AudioPlayer(Handle::<PcmAudio>::default())).id();
        em.voices = vec![ZoneVoice {
            cue,
            placed: se_mixer::FULL_INDEX,
        }];
        let emitter = world.spawn(em).id();
        world.entity_mut(cue).insert(ChildOf(emitter));
        app.update();
        let held = !voice_volumes(&app, emitter).is_empty();
        assert_eq!(held, app.world().get_entity(cue).is_ok());
        held
    }

    #[test]
    fn a_zero_clock_volume_ends_the_cue_that_plays() {
        const LOOP_FLAG: u32 = 1 << 31;
        let def = SoundGeneratorDef::default();
        for flags in [0, LOOP_FLAG] {
            let sep = Sep {
                flags,
                ..test_sep()
            };
            assert_eq!(sep.loops(), flags == LOOP_FLAG);
            let at_midnight = |volume| {
                let mut em = untracked(&def, &sep);
                em.volume_track = Some(KeyFrameTrack {
                    points: vec![(0.0, volume), (1.0, volume)],
                    curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                });
                cue_plays_on(em)
            };
            assert!(!at_midnight(0.0), "flags {flags:#x}");
            assert!(at_midnight(0.5), "flags {flags:#x}");
            assert!(cue_plays_on(untracked(&def, &sep)), "flags {flags:#x}");
        }
    }

    /// Volume steps at 00:00, 06:00, 12:00 and 18:00.
    fn day_levels(sound: &PlacedSound) -> [u8; 4] {
        let em = emitter(
            &sound.def,
            &sound.sep,
            sound.tracks.clone(),
            Vec3::ZERO,
            SoundAnchor::Zone,
            0,
        );
        [0.0, 0.25, 0.5, 0.75]
            .map(|day| se_mixer::volume_index(em.base_volume(day), 1.0, false, 1.0))
    }

    // Phanauet Channel's night calls, La Theine Plateau's day birds and night owls, and La
    // Theine's three `z_wa` loops, which have no track.
    #[test]
    fn real_dat_zone_sounds_follow_their_volume_tracks_by_the_hour() {
        const LA_THEINE_PLATEAU: u32 = 202;
        const Z_WA_SE: u32 = 2063;
        for (file_id, track, count, levels) in [
            (PHANAUET_CHANNEL_ZONE_DAT, *b"setm", 26, [127, 0, 0, 9]),
            (LA_THEINE_PLATEAU, *b"k001", 66, [0, 0, 127, 110]),
            (LA_THEINE_PLATEAU, *b"k002", 47, [127, 0, 0, 0]),
        ] {
            let Some(bytes) = zone_dat(file_id) else {
                eprintln!("skipping: no FFXI install");
                return;
            };
            let sounds = placed_sounds(&bytes, true);
            let tracked: Vec<_> = sounds
                .iter()
                .filter(|s| s.def.tod_volume_track == Some(track))
                .collect();
            assert_eq!(tracked.len(), count, "DAT {file_id}");
            for sound in tracked {
                assert_eq!(day_levels(sound), levels, "DAT {file_id} {:?}", sound.def);
            }
            for sound in sounds.iter().filter(|s| s.sep.se_id == Z_WA_SE) {
                assert!(sound.sep.loops() && sound.tracks.volume.is_none());
                assert_eq!(day_levels(sound), [se_mixer::FULL_INDEX; 4]);
            }
        }
    }

    // The timed ones start a cue each period; the others have element life 0 and hold one cue.
    #[test]
    fn real_dat_count_of_zone_sounds_with_a_volume_track() {
        const SOUNDS: usize = 1677;
        const ZONE_FILES: usize = 64;
        const TIMED: usize = 927;
        if ffxi_dat::archive::open_test_install().is_none() {
            eprintln!("skipping: no FFXI install");
            return;
        }
        let mut seen = std::collections::HashSet::new();
        let mut counts = Vec::new();
        let mut timed = 0;
        for &(_zone, file_id) in ffxi_dat::zone_dat::ZONE_DAT_TABLE {
            if !seen.insert(file_id) {
                continue;
            }
            let Some(bytes) = zone_dat(file_id) else {
                continue;
            };
            let mut count = 0usize;
            for sound in placed_sounds(&bytes, false) {
                let Some(track) = &sound.tracks.volume else {
                    continue;
                };
                assert!(!track.points.is_empty(), "DAT {file_id} {:?}", sound.def);
                if !sound.def.is_singleton() {
                    timed += 1;
                }
                count += 1;
            }
            if count > 0 {
                counts.push(count);
            }
        }
        assert_eq!(counts.iter().sum::<usize>(), SOUNDS);
        assert_eq!(counts.len(), ZONE_FILES);
        assert_eq!(timed, TIMED);
    }

    // The two shipped ship zones with voyage-frame sounds. Zone 1 has 8 owls, 3 loops and 26
    // calls that follow a volume track as well as a clock rate. Zone 3 has 13 loops.
    #[test]
    fn real_dat_only_the_barge_and_the_manaclipper_place_voyage_sounds() {
        const MANACLIPPER: u32 = 103;
        let mut seen = std::collections::HashSet::new();
        for &(_zone, file_id) in ffxi_dat::zone_dat::ZONE_DAT_TABLE {
            if !seen.insert(file_id) {
                continue;
            }
            let Some(bytes) = zone_dat(file_id) else {
                continue;
            };
            let voyage: Vec<_> = placed(&bytes, false)
                .into_iter()
                .filter(|(def, _)| zone_anchor(def) == SoundAnchor::Voyage)
                .collect();
            let owls = voyage
                .iter()
                .filter(|(def, _)| {
                    def.clock_emission_rate_track.is_some() && def.tod_volume_track.is_none()
                })
                .count();
            let calls = voyage
                .iter()
                .filter(|(def, _)| def.tod_volume_track.is_some())
                .count();
            let expected = match file_id {
                PHANAUET_CHANNEL_ZONE_DAT => (37, 8, 26),
                MANACLIPPER => (13, 0, 0),
                _ => (0, 0, 0),
            };
            assert_eq!((voyage.len(), owls, calls), expected, "DAT {file_id}");
        }
    }

    // Carpenters' Landing `f_ju/effe/owlb`: nine one-shot owls on the eased track `tmse`, which
    // is 0 from 05:31 to 17:48 and 0.1 per second at midnight.
    #[test]
    fn real_dat_carpenters_landing_owls_call_only_at_night() {
        const CARPENTERS_LANDING_ZONE_DAT: u32 = 102;
        const OWL_SE: [u32; 4] = [2123, 2124, 2125, 2126];
        const OWLS: usize = 9;
        let Some(bytes) = zone_dat(CARPENTERS_LANDING_ZONE_DAT) else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let tree = ffxi_dat::chunk::walk_tree(&bytes);
        let mut flat = HashMap::new();
        flat_sep_index(&tree, &mut flat);
        let mut found = Vec::new();
        collect_placed_sounds(&tree, &flat, true, &mut found);
        let owls: Vec<_> = found
            .iter()
            .filter(|s| s.def.clock_emission_rate_track == Some(*b"tmse"))
            .collect();
        assert_eq!(owls.len(), OWLS);
        for owl in owls {
            assert!(OWL_SE.contains(&owl.sep.se_id), "{:?}", owl.sep);
            assert!(!owl.sep.loops() && !owl.def.is_singleton());
            let mut em = emitter(
                &owl.def,
                &owl.sep,
                owl.tracks.clone(),
                Vec3::ZERO,
                SoundAnchor::Zone,
                0,
            );
            assert!(due_ticks(&mut em, NOON).is_empty(), "silent at noon");
            let calls = due_ticks(&mut em, NIGHT).len();
            assert!((1..=2).contains(&calls), "a call each 10 s: {calls}");
        }
    }

    // The whole reason the singleton rule has to exist: 58 shipped one-shot emitters author a
    // 1-frame emission period, and every last one of them is a "never" generator that holds a
    // single live cue. Running them on the timed cadence instead would re-fire each 30 times a
    // second. Conversely no timed one-shot authors a period under 10 frames.
    #[test]
    fn real_dat_every_sub_ten_frame_one_shot_is_a_singleton() {
        const MIN_TIMED_PERIOD_FRAMES: f32 = 10.0;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut seen = std::collections::HashSet::new();
        let mut singletons = 0usize;
        let mut timed = 0usize;
        for &(_zone, file_id) in ffxi_dat::zone_dat::ZONE_DAT_TABLE {
            if !seen.insert(file_id) {
                continue;
            }
            let Ok(loc) = root.resolve(file_id) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
                continue;
            };
            for (def, sep) in placed(&bytes, true) {
                if sep.loops() {
                    continue;
                }
                if def.is_singleton() {
                    singletons += 1;
                    continue;
                }
                timed += 1;
                assert!(
                    def.frames_per_emission + def.emission_variance >= MIN_TIMED_PERIOD_FRAMES,
                    "DAT {file_id} se{:06} re-fires every {} frames",
                    sep.se_id,
                    def.frames_per_emission
                );
            }
        }
        assert!(singletons > 0 && timed > 0, "{singletons} / {timed}");
    }

    #[test]
    fn the_emitters_load_when_the_zone_dat_lands_late() {
        use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};
        let mut app = app_awaiting_a_dat();
        app.init_resource::<kuluu_render_gfx::weather::ZoneWeather>()
            .init_resource::<ZoneSfx>()
            .add_systems(Update, sync_zone_sfx.after(ZoneDatSet));
        app.update();
        assert_eq!(app.world().resource::<ZoneSfx>().zone_key, None);
        let file_id = land_empty_dat(&mut app);
        let store = app.world().resource::<ZoneSfx>();
        assert_eq!(store.zone_key, Some(Some(file_id)));
        assert!(!store.weather_sets.is_empty());
    }

    #[test]
    fn a_fading_weather_keeps_its_emitters_until_the_new_one_settles() {
        use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};
        const RAIN: WeatherTypeId = *b"rain";
        const FADE_SECS: f32 = 60.0;
        let mut app = app_awaiting_a_dat();
        let mut transition = WeatherTransition::default();
        transition.snap(RAIN);
        app.init_resource::<kuluu_render_gfx::weather::ZoneWeather>()
            .init_resource::<ZoneSfx>()
            .insert_resource(transition)
            .add_systems(Update, sync_zone_sfx.after(ZoneDatSet));
        land_empty_dat(&mut app);
        let rain = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<ZoneSfx>()
            .weather_sets
            .get_mut(&RAIN)
            .expect("the rain set")
            .entities
            .push(rain);

        app.world_mut().resource_mut::<WeatherTransition>().begin(
            ffxi_dat::weather::WEATHER_TYPE_FALLBACK,
            0.0,
            FADE_SECS,
        );
        app.update();
        assert!(app.world().get_entity(rain).is_ok());
        assert_eq!(app.world().resource::<ZoneSfx>().weather_sets.len(), 2);

        app.world_mut()
            .resource_mut::<WeatherTransition>()
            .advance(FADE_SECS);
        app.update();
        assert!(app.world().get_entity(rain).is_err());
        assert_eq!(app.world().resource::<ZoneSfx>().weather_sets.len(), 1);
    }

    // Zone-scoped lifecycle: a zone warp keeps AppPhase::InGame, so the previous zone's
    // emitters — and the looping cues hanging off them — have to be despawned here or a
    // waterfall keeps running in the new zone.
    #[test]
    fn real_dat_zone_change_despawns_the_previous_zones_emitters() {
        const WEST_RONFAURE: u16 = 100;
        const LA_THEINE: u16 = 102;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<kuluu_render_gfx::weather::ZoneWeather>()
            .init_resource::<ZoneSfx>()
            .insert_resource(kuluu_render_core::dat_root::SharedDatRoot(Some(
                std::sync::Arc::new(root),
            )))
            .add_systems(Update, sync_zone_sfx.after(ZoneDatSet));
        require_zone_dats(&mut app);

        let mut enter = |zone: u16| {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .zone_id = Some(zone);
            kuluu_render_gfx::zone_dat::update_until_settled(&mut app);
            app.world_mut()
                .query::<&ZonePlacedSfx>()
                .iter(app.world())
                .count()
        };

        let first = enter(WEST_RONFAURE);
        assert!(first > 0, "West Ronfaure ships placed sound generators");

        let second = enter(LA_THEINE);
        assert!(second > 0, "La Theine ships placed sound generators");
        assert_eq!(
            app.world().resource::<ZoneSfx>().zone_entities.len(),
            second,
            "the store must hold exactly the new zone's emitters"
        );

        let mut store = app.world_mut().resource_mut::<ZoneSfx>();
        store.clear();
        assert!(store.zone_entities.is_empty() && store.weather_sets.is_empty());
    }
}
