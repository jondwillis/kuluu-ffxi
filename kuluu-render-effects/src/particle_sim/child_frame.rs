//! The frame and parent state of a child generator
//! (docs/particle-child-parent-copy-track-seed-contracts-20261220.md, "Child generator lifecycle"
//! and "Parent-copy ops"; docs/point-list-spawn-observations-20261222.json, child_frames).

use super::*;
use std::collections::VecDeque;

/// The reference updates effects at 30 Hz, which is two clock frames.
pub(super) const REFERENCE_TICK_FRAMES: f32 = 2.0;

/// The oscillation words a sec2 0x98 child takes from its parent element's slot.
#[derive(Clone, Copy)]
pub(super) struct AnchorOscillation {
    pub(super) amplitude_x: f32,
    pub(super) heading: f32,
}

/// The attach record fields that pick the actor and the reference point a generator follows.
#[derive(Clone, Copy)]
pub(super) struct AttachSelector {
    attach_type: ffxi_dat::particle_gen::AttachType,
    mode: u8,
    eid: u8,
    target_reference: u8,
}

impl AttachSelector {
    fn of(def: &ParticleGeneratorDef) -> Self {
        AttachSelector {
            attach_type: def.attach_type,
            mode: def.attach_mode,
            eid: def.attach_eid,
            target_reference: def.attach_target_reference,
        }
    }

    /// Makes `def` follow what the replaced generator followed. The first element of a stage 0x3F
    /// replacement with sec2 0x45 does this after it took the replacement's own start frame
    /// (docs/hand-off-parent-static-read-implement-2d89-w38-20261228.json, place).
    pub(super) fn adopt(self, def: &mut ParticleGeneratorDef) {
        def.attach_type = self.attach_type;
        def.attach_mode = self.mode;
        def.attach_eid = self.eid;
        def.attach_target_reference = self.target_reference;
    }
}

/// The attach frame of a sec2 0x9B child: built from its own attach record with the actor links
/// of its parent generator, in place of the parent's frame.
#[derive(Clone, Copy)]
pub(super) struct OwnAttach {
    pub(super) owner: Entity,
    pub(super) target: AttachTarget,
    pub(super) frame: AttachFrame,
}

impl OwnAttach {
    /// None for a child without the block, without an actor, or with no attach mode: the
    /// reference builds no frame for attach mode 0.
    pub(super) fn build(
        def: &ParticleGeneratorDef,
        owner: Entity,
        target: AttachTarget,
        q: &AttachQueries<'_, '_>,
    ) -> Option<Self> {
        if !def.parent_attach_frame
            || def.attach_mode == ffxi_dat::particle_gen::attach_mode::UNATTACHED
        {
            return None;
        }
        let frame = attach_frame(def, owner, target, q)?;
        Some(OwnAttach {
            owner,
            target,
            frame,
        })
    }
}

/// The parent's world point as an element position of a sec2 0x9B child. The reference inverts
/// the child's attach matrix and then divides only X by the X position fit, so a Y or Z fit
/// applies a second time when the element draws
/// (docs/child-own-attach-frame-static-read-implement-2d89-w52-20261228.json, convert).
pub(super) fn point_in_own_frame(frame: &BirthFrame, point: Vec3) -> Vec3 {
    let mut local = frame.rotation.inverse() * (point - frame.origin);
    if frame.position_fit.x != 0.0 {
        local.x /= frame.position_fit.x;
    }
    local
}

/// Rebuilds the frame of each sec2 0x9B child that still has its parent element. The reference
/// builds it again for each new element.
pub(super) fn rebuild_own_frames(sim: &mut ParticleSimulator, q: &AttachQueries<'_, '_>) {
    for g in &mut sim.generators {
        if g.parent.is_none() {
            continue;
        }
        if let Some(own) = &mut g.own_attach {
            if let Some(frame) = attach_frame(&g.def, own.owner, own.target, q) {
                own.frame = frame;
            }
        }
    }
}

/// The parent element's state that the sec2 parent-copy blocks of a child read.
#[derive(Clone, Copy)]
pub(super) struct AnchorState {
    /// Where the parent element draws, in world space.
    pub(super) pos: Vec3,
    /// The parent element's world point without its generator's position fit, which sec2 0x9B
    /// reads.
    pub(super) point: Vec3,
    /// The parent element's position inside `frame`, in the child's velocity basis.
    pub(super) local: Vec3,
    /// The frame that places the parent element.
    pub(super) frame: BirthFrame,
    /// Set when `frame` belongs to the element alone, so the live generator frame cannot stand in.
    pub(super) element_frame: bool,
    /// The parent element's stored 0x02 velocity slot, unrotated, in the child's velocity basis.
    pub(super) vel: Vec3,
    pub(super) rotation: Vec3,
    /// The parent element's colour and alpha after its life-progress tracks.
    pub(super) rgb: Vec3,
    pub(super) alpha: f32,
    /// The parent element's scale after its life-progress tracks.
    pub(super) scale: Vec2,
    pub(super) scale_z: f32,
    /// The parent element's texture offset.
    pub(super) uv: Vec2,
    /// The parent element's age in frames and its life.
    pub(super) age_frames: f32,
    pub(super) life_frames: f32,
    pub(super) oscillation: Option<AnchorOscillation>,
    pub(super) attach: AttachSelector,
}

impl AnchorState {
    pub(super) fn from_particle(g: &LiveGenerator, p: &Particle, child_basis: Vec3) -> Self {
        let to_child = g.vel_basis * child_basis;
        let (rgb, alpha) = life_colour(g, p, particle_progress(p));
        let (scale, track_scale_z) = life_scale(g, p, particle_progress(p));
        let frame = BirthFrame {
            origin: particle_origin(g, p),
            ..particle_frame(g, p)
        };
        AnchorState {
            pos: particle_world(g, p),
            point: g.entity_world.transform_point(
                particle_origin(g, p)
                    + particle_frame(g, p).rotation * track_local(g, p, particle_progress(p)),
            ),
            local: track_local(g, p, particle_progress(p)) * to_child,
            frame: world_frame(g, frame, child_basis),
            element_frame: g.def.camera_attached_base,
            vel: p.vel * to_child,
            rotation: p.rotation,
            rgb,
            alpha,
            scale,
            scale_z: track_scale_z.unwrap_or(p.scale_z),
            uv: p.uv,
            age_frames: p.age_frames,
            life_frames: p.life_frames,
            oscillation: p.osc.as_ref().map(|osc| AnchorOscillation {
                amplitude_x: osc.amplitude[0],
                heading: osc.heading,
            }),
            attach: AttachSelector::of(&g.def),
        }
    }

    /// The state of the new element `p` for the generators that `g` links with sec2 0x3C. They run
    /// inside its creation, before any update, and share the frame and velocity basis of `g`.
    pub(super) fn at_birth(g: &LiveGenerator, p: &Particle) -> Self {
        AnchorState {
            local: p.pos,
            frame: BirthFrame::of(g),
            element_frame: false,
            ..Self::from_particle(g, p, g.vel_basis)
        }
    }

    /// The state of an element that a stage 0x3F replaces. The replacement keeps its own frame, so
    /// `local` also holds the setup position that a zone or auto-run start folds into the
    /// generator origin.
    pub(super) fn handed_off(g: &LiveGenerator, p: &Particle) -> Self {
        let mut anchor = Self::from_particle(g, p, WORLD_PARTICLE_VEL_BASIS);
        let folded = Vec3::from_array(g.def.base_position) - g.setup_position;
        let folded = folded * WORLD_PARTICLE_VEL_BASIS;
        anchor.local += folded;
        anchor.frame.origin -= anchor.frame.rotation * (folded * anchor.frame.position_fit);
        anchor
    }

    /// Applies the child's sec2 parent-copy blocks to a new element
    /// (docs/particle-child-parent-copy-track-seed-contracts-20261220.md, "Parent-copy ops"). The
    /// position copy adds to the element's own base and spread. The 0x46 velocity and the 0x48
    /// red, green and blue are not here: `emit` takes them before the blocks that add to them.
    pub(super) fn copy_into(
        &self,
        def: &ParticleGeneratorDef,
        own: Option<&BirthFrame>,
        p: &mut Particle,
    ) {
        if let Some(frame) = own {
            let local = point_in_own_frame(frame, self.point);
            p.pos += local;
            p.spawn_pos += local;
        }
        if def.parent_position_copy {
            p.pos += self.local;
            p.spawn_pos += self.local;
        }
        if def.parent_rotate {
            p.rotation = self.rotation;
        }
        if def.parent_rotate_add {
            p.rotation += self.rotation;
        }
        if def.parent_color {
            p.copied_alpha = Some(self.alpha);
        }
        if def.parent_tex_coord {
            p.uv = self.uv;
            p.uv_seed = self.uv;
        }
        if def.parent_scale {
            p.scale = self.scale;
            p.scale_z = self.scale_z;
        }
        if def.parent_scale_add {
            p.scale += self.scale;
            p.scale_z += self.scale_z;
        }
        p.rotation_seed = p.rotation;
        p.scale_seed = p.scale;
        p.scale_z_seed = p.scale_z;
        // An endless parent holds no remaining life to copy.
        if def.parent_life && self.life_frames.is_finite() && self.age_frames < self.life_frames {
            p.age_frames = self.age_frames;
            p.life_frames = self.life_frames;
            if let Some(from) = self.oscillation {
                let own = p.osc.get_or_insert(Oscillation {
                    amplitude: [0.0; 3],
                    heading: 0.0,
                });
                own.amplitude[0] = from.amplitude_x;
                own.heading = from.heading;
            }
        }
    }
}

/// A frame of `g` as a world-space child reads it: the mesh entity's transform and the change of
/// velocity basis fold into the frame, so a child-basis position maps straight to world space.
fn world_frame(g: &LiveGenerator, frame: BirthFrame, child_basis: Vec3) -> BirthFrame {
    let (entity_scale, entity_rotation, _) = g.entity_world.to_scale_rotation_translation();
    let basis = Quat::from_mat3(&Mat3::from_diagonal(g.vel_basis * child_basis));
    BirthFrame {
        origin: g.entity_world.transform_point(frame.origin),
        rotation: entity_rotation * frame.rotation * basis,
        position_fit: frame.position_fit * entity_scale,
        model_fit: frame.model_fit,
    }
}

/// The drawn frames of a 0x53 or 0x6A child, one per update. The reference draws such an element
/// with the frame of the previous 30 Hz tick
/// (docs/point-list-spawn-observations-20261222.json, child_frame_lag).
#[derive(Clone, Default)]
pub(super) struct FrameTrail {
    clock: f32,
    samples: VecDeque<(f32, BirthFrame)>,
}

impl FrameTrail {
    fn advance(&mut self, frames: f32) {
        self.clock += frames;
        let due = self.clock - REFERENCE_TICK_FRAMES;
        while self.samples.len() > 1 && self.samples[1].0 <= due {
            self.samples.pop_front();
        }
    }

    fn push(&mut self, frame: BirthFrame) {
        if self.samples.back().is_some_and(|(at, _)| *at == self.clock) {
            self.samples.pop_back();
        }
        self.samples.push_back((self.clock, frame));
    }

    /// The frame one reference tick ago; the first frame until a whole tick has passed.
    pub(super) fn delayed(&self) -> Option<BirthFrame> {
        let &(from, a) = self.samples.front()?;
        let Some(&(to, b)) = self.samples.get(1) else {
            return Some(a);
        };
        let due = self.clock - REFERENCE_TICK_FRAMES;
        let t = ((due - from) / (to - from)).clamp(0.0, 1.0);
        Some(BirthFrame {
            origin: a.origin.lerp(b.origin, t),
            rotation: a.rotation.slerp(b.rotation, t),
            position_fit: a.position_fit.lerp(b.position_fit, t),
            model_fit: a.model_fit.lerp(b.model_fit, t),
        })
    }
}

impl From<AttachFrame> for BirthFrame {
    fn from(frame: AttachFrame) -> Self {
        BirthFrame {
            origin: frame.translation,
            rotation: frame.rotation,
            position_fit: frame.position_fit,
            model_fit: frame.model_fit,
        }
    }
}

impl From<BirthFrame> for AttachFrame {
    fn from(frame: BirthFrame) -> Self {
        AttachFrame {
            translation: frame.origin,
            rotation: frame.rotation,
            position_fit: frame.position_fit,
            model_fit: frame.model_fit,
        }
    }
}

/// The frame a 0x53 or 0x6A child takes from its parent element: the element's world point, its
/// rotation, and its scale as the position fit. The child's own attach record is not read.
fn parent_element_frame(
    parent: &LiveGenerator,
    p: &Particle,
    placement: ChildPlacement,
    child_basis: Vec3,
    clock: &CelestialClock,
) -> AttachFrame {
    let draw = particle_draw(parent, p, clock);
    let scale_z = depth_scale(parent, is_axial_camera_billboard(parent), &draw);
    let frame = particle_frame(parent, p);
    let spin = Mat3::from_quat(particle_rotation(p, &parent.def));
    // The camera's axes are the view's own, so only the parent's frame needs its basis undone.
    let outer = if placement == ChildPlacement::ElementInView {
        Mat3::from_quat(parent.cam_view)
    } else {
        Mat3::from_quat(parent.actor_rot * frame.rotation) * Mat3::from_diagonal(parent.vel_basis)
    };
    AttachFrame {
        translation: particle_world(parent, p),
        rotation: Quat::from_mat3(&(outer * spin * Mat3::from_diagonal(child_basis))),
        position_fit: parent.position_fit * draw.scale.extend(scale_z),
        model_fit: frame.model_fit,
    }
}

/// The parent state and the frame of one child for this update.
pub(super) struct ChildPlace {
    pub(super) anchor: AnchorState,
    pub(super) frame: AttachFrame,
}

impl ChildPlace {
    /// `own` is the frame of a sec2 0x9B child, which replaces every parent-derived frame.
    /// `copies_position` is the child's sec2 0x45: such a 0x44 child sits in the parent
    /// generator's live frame and adds the parent's position there. A 0x44 child without it sits
    /// at the parent element.
    pub(super) fn of(
        parent: &LiveGenerator,
        p: &Particle,
        placement: ChildPlacement,
        copies_position: bool,
        own: Option<AttachFrame>,
        child_basis: Vec3,
        clock: &CelestialClock,
    ) -> Self {
        let anchor = AnchorState::from_particle(parent, p, child_basis);
        let parent_derived = || -> AttachFrame {
            match placement {
                ChildPlacement::Generator if copies_position => {
                    world_frame(parent, BirthFrame::of(parent), child_basis).into()
                }
                ChildPlacement::Generator => AttachFrame {
                    translation: anchor.pos,
                    ..world_frame(parent, BirthFrame::of(parent), child_basis).into()
                },
                _ => parent_element_frame(parent, p, placement, child_basis, clock),
            }
        };
        let frame = own.unwrap_or_else(parent_derived);
        ChildPlace { anchor, frame }
    }
}

/// Refreshes one child generator from its parent, which this update already advanced. A child
/// whose parent element is gone keeps its last anchor-free state, emits no more and drains; if it
/// sits in the parent generator's frame, it keeps following that generator. A 0x44 child of an
/// element that lingers at the end of its life (op 0x01 bit 29) also emits no more.
///
/// A child on the ordinary clock whose parent element expired in this same update still takes the
/// update, at its last place. A long frame can step over both a burst that was due before the
/// parent's end and that end. The child's window, which is the parent's life, holds back later
/// bursts, and `detach_expired_parent_children` detaches the child after the update.
pub(super) fn refresh_child(sim: &mut ParticleSimulator, index: usize, frames: f32) {
    let child = &sim.generators[index];
    let basis = child.vel_basis;
    let Some((parent, id)) = child.parent else {
        let frame = child.frame_owner.and_then(|owner| {
            let parent = sim.generators[..index].iter().find(|g| g.entity == owner)?;
            Some(world_frame(parent, BirthFrame::of(parent), basis))
        });
        let child = &mut sim.generators[index];
        child.frame_trail.advance(frames);
        if let Some(frame) = frame {
            child.place_in(&frame.into());
        }
        return;
    };
    let place = sim.generators.get(parent).and_then(|parent| {
        let p = parent.particles.iter().find(|p| p.id == id)?;
        let place = ChildPlace::of(
            parent,
            p,
            child.child_placement,
            child.def.parent_position_copy,
            child.own_attach.map(|own| own.frame),
            basis,
            &sim.clock,
        );
        Some((place, p.lingering))
    });
    let takes_last_update = frames > 0.0
        && matches!(child.emission, EmissionClock::Ordinary(_))
        && sim
            .generators
            .get(parent)
            .is_some_and(|parent| parent.detached_child_gens.contains(&index));
    let child = &mut sim.generators[index];
    child.frame_trail.advance(frames);
    match place {
        Some((place, lingering)) => {
            child.stopped |= lingering && child.child_placement == ChildPlacement::Generator;
            child.take_place(&place);
        }
        None if takes_last_update => {}
        None => detach_child(Some(child)),
    }
}

impl LiveGenerator {
    /// Places a sec4 0x01 burst that copies the parent position (sec2 0x45) in the parent
    /// generator's frame, where it adds the dying element's local position, as a 0x44 child does.
    pub(super) fn sit_in_parent_frame(&mut self, parent: &LiveGenerator) {
        let frame = world_frame(parent, BirthFrame::of(parent), self.vel_basis);
        self.place_in(&frame.into());
        self.frame_owner = (!parent.def.camera_attached_base).then_some(parent.entity);
    }

    pub(super) fn take_place(&mut self, place: &ChildPlace) {
        self.place_in(&place.frame);
        self.anchor = Some(place.anchor);
        // A frame of its own is not the parent element's, so it has no tick of lag.
        if self.child_placement != ChildPlacement::Generator && self.own_attach.is_none() {
            self.frame_trail.push(BirthFrame::of(self));
        }
    }
}
