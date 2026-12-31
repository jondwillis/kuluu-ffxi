use crate::mzb::AreaResourceId;
use crate::{DatError, Result};

// research/xim ParticleGeneratorParser.kt + ParticleInitializers.kt + ParticleKeyFrameSection.kt
//
// A 0x05 Generator chunk whose StandardParticleSetup (sec2 op 0x01) links data-type 0x0B is a
// particle emitter. The generator header and four section-offset words sit in the chunk body
// (which already excludes the 16-byte chunk header, so a ByteReader `sectionStart + X` maps to
// body index `X - 0x10`):
//   body[0x00] u16  attachFlags           (XIM reads these two via offsetFromDataStart, i.e. body
//   body[0x02] u16  additionalAttachFlags  index 0 — ParticleGeneratorParser.kt read)
//   body[0x64] u16  emissionVariance
//   body[0x66] u16  framesPerEmission - 1
//   body[0x68] u32  flags (particle count in the low 9 bits, XIM's genFlags in byte 0x69)
//   body[0x70..0x80] four u32 section offsets (section data at value - 0x10)
// Each section is a stream of opcodeConfig u32s: opcode = cfg & 0xFF, size_words = (cfg>>8)&0x1F,
// allocationOffset = cfg>>0xD; the block is size_words*4 bytes; a 0 opcode/size terminates.
// Only section 2 (particle initializers) is needed for the visible stream.
/// The generator opcode streams a caller can be told about when a block is decoded by no arm.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum GeneratorSection {
    /// Section 1 — generator-level per-frame updaters.
    Setup,
    /// Section 2 — particle initializers.
    Initializers,
    /// Section 3 — per-frame particle updaters.
    Updaters,
    /// Section 4 — the element-die script.
    ElementDie,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum GeneratorOpcodeOutcome {
    /// A section arm read the block's payload.
    Decoded,
    /// No arm matched, or the arm's length guard failed: the block's payload is discarded.
    Dropped,
}

/// Notified once per generator block, so a caller can measure what the parser understands and
/// what it discards instead of inferring either from a missing visual.
pub type GeneratorOpcodeSink<'a> = &'a mut dyn FnMut(GeneratorSection, u8, GeneratorOpcodeOutcome);

/// The block-level view: the same notification plus the block's size in 4-byte words (header
/// word included) and its raw payload after that header — what an unknown opcode actually
/// carried, for a diagnostics table instead of a guess.
pub type GeneratorBlockSink<'a> =
    &'a mut dyn FnMut(GeneratorSection, u8, usize, &[u8], GeneratorOpcodeOutcome);

/// One decoded opcode block buffered until the claiming parser flushes it: section, opcode,
/// size in 4-byte words (header included), raw payload after that header, and whether an arm
/// decoded it.
pub(crate) type DecodedBlock<'a> = (GeneratorSection, u8, usize, &'a [u8], bool);

/// A generator chunk is offered to every def parser in turn and only one claims it, so a block
/// is only honestly this parse's business once the parse that saw it returns a def. Blocks are
/// buffered until then; a sound generator must not report its whole stream as particle
/// initializers.
pub(crate) fn flush_blocks(sink: GeneratorBlockSink<'_>, blocks: &[DecodedBlock<'_>]) {
    for &(section, opcode, size_words, payload, decoded) in blocks {
        sink(
            section,
            opcode,
            size_words,
            payload,
            if decoded {
                GeneratorOpcodeOutcome::Decoded
            } else {
                GeneratorOpcodeOutcome::Dropped
            },
        );
    }
}

/// The fixed header of a generator chunk body; its section offsets follow.
pub(crate) const GENERATOR_HEADER_LEN: usize = 0x80;
const CHUNK_HEADER_LEN: usize = 0x10;
const OPCODE_MASK: u32 = 0xFF;
// research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp Get11FC.
const ALLOCATION_SHIFT: u32 = 13;
const ALLOCATION_MASK: u32 = 0x3F;
pub(crate) const OPCODE_END: u8 = 0x00;
pub(crate) const OPCODE_STANDARD_SETUP: u8 = 0x01;
pub(crate) const SIZE_WORDS_MASK: u8 = 0x1F;
// research/xim ParticleGeneratorSettings.kt LinkedDataType — the StandardParticleSetup
// linked_data_type (setup byte payload+29) is EXPLICIT in the data and selects what the generator
// links. It must be read, not inferred from which resource names happen to exist: names collide
// across chunk types (hit3 exists as dir, routine 0x07, mesh 0x1F, texture 0x20 and sheet 0x21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkedDataKind {
    /// 0x01 — links an actor; no resource lookup.
    Actor,
    /// 0x0B — a type-0x1F quad/mesh named linkedDataId (per-vertex colour + uv); its texture is
    /// the type-0x20 chunk of the same name.
    StaticMesh,
    /// 0x0E — a type-0x21 flipbook named linkedDataId; texture type 0x20 same name.
    SpriteSheet,
    /// 0x1D — weighted mesh: resolved exactly like StaticMesh (multiple weights).
    WeightedMesh,
    /// 0x22 — screen-space distortion. linkedDataId is the placeholder string `dist`; no chunk
    /// exists and none must be looked up.
    Distortion,
    /// 0x24 — generated ring mesh; nothing to resolve.
    RingMesh,
    /// 0x39 — lens flare; nothing to resolve.
    LensFlare,
    /// 0x3D — a type-0x3D sound pointer named linkedDataId (e.g. `5008` -> se/005/005008.spw).
    Audio,
    /// 0x47 — point light; nothing to resolve.
    PointLight,
    /// 0x57 — null particle; nothing to resolve.
    Null,
    /// 0x23, 0x2C, 0x5A and 0x5C. [`ElementGeneratorDef`] carries them and
    /// [`ElementClass::outcome`] states what an emission does.
    Element(ElementClass),
}

/// The four generator kinds that [`ElementGeneratorDef`] parses. The shipped generators and the
/// reference outcome per kind are in
/// docs/particle-element-kinds-23-2c-5a-5c-static-research-20261205.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ElementClass {
    /// 0x23 — 1 shipped generator (ROM/16/86.DAT `uran/g012`, link `vlin`).
    #[default]
    Kind23,
    /// 0x2C — 8 shipped generators: the Dangruf Wadi geyser `wave` (ROM/0/52.DAT ekn1..ekn3),
    /// two `d_gh` `wave` and three `wat1` that link `wate`.
    Kind2C,
    /// 0x5A — 7 shipped generators, all linking `disg`.
    Kind5A,
    /// 0x5C — combat text: ROM/0/27.DAT dam0/dam1/cur0/cur1/mis0/mis1 and ROM/171/90.DAT
    /// `evte/fire`.
    Kind5C,
}

/// What one emission of an [`ElementClass`] generator does in the reference. In every case the
/// generator itself starts, runs its timers and stops like any other generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementOutcome {
    /// The element needs a resource whose chunk kind is `resource_kind` and whose name is the
    /// linked name. Without one, the emission creates no element. No shipped DAT holds a chunk
    /// of kind 0x23, 0x2C or 0x5A, so these generators never draw.
    NeedsLinkedResource { resource_kind: u8 },
    /// One text element that shows the starting routine's damage or cure value, or the Miss
    /// glyph. It needs no resource. It carries the same information as the 0x028 result's combat
    /// popup.
    CombatText,
}

impl ElementClass {
    pub const fn kind_byte(self) -> u8 {
        match self {
            Self::Kind23 => 0x23,
            Self::Kind2C => 0x2C,
            Self::Kind5A => 0x5A,
            Self::Kind5C => 0x5C,
        }
    }

    /// The loader looks 0x23, 0x2C and 0x5A up under their own kind byte (it remaps only
    /// 0x0B/0x0C/0x0E/0x1D/0x39). It skips the lookup for 0x5C.
    pub const fn outcome(self) -> ElementOutcome {
        match self {
            Self::Kind23 | Self::Kind2C | Self::Kind5A => ElementOutcome::NeedsLinkedResource {
                resource_kind: self.kind_byte(),
            },
            Self::Kind5C => ElementOutcome::CombatText,
        }
    }
}

impl LinkedDataKind {
    pub const ACTOR: u8 = 0x01;
    pub const STATIC_MESH: u8 = 0x0B;
    pub const SPRITE_SHEET: u8 = 0x0E;
    pub const WEIGHTED_MESH: u8 = 0x1D;
    // research/xim ParticleGeneratorSettings.kt LinkedDataType: a screen-space distortion
    // (haze/smear) element, not a mesh particle.
    pub const DISTORTION: u8 = 0x22;
    pub const RING_MESH: u8 = 0x24;
    pub const LENS_FLARE: u8 = 0x39;
    // research/XIClient/src/XIClient/include/Resource/ResourceType.h `Sep = 61`, dispatched at
    // CYyGenerator.cpp HandleOne (`case Sep: elem = new CYySoundElem()`).
    pub const AUDIO: u8 = 0x3D;
    pub const POINT_LIGHT: u8 = 0x47;
    pub const NULL_PARTICLE: u8 = 0x57;

    /// `None` for a byte no shipped kind uses — the caller must hard-error, not guess.
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            Self::ACTOR => Some(Self::Actor),
            Self::STATIC_MESH => Some(Self::StaticMesh),
            Self::SPRITE_SHEET => Some(Self::SpriteSheet),
            Self::WEIGHTED_MESH => Some(Self::WeightedMesh),
            Self::DISTORTION => Some(Self::Distortion),
            Self::RING_MESH => Some(Self::RingMesh),
            Self::LENS_FLARE => Some(Self::LensFlare),
            Self::AUDIO => Some(Self::Audio),
            Self::POINT_LIGHT => Some(Self::PointLight),
            Self::NULL_PARTICLE => Some(Self::Null),
            0x23 => Some(Self::Element(ElementClass::Kind23)),
            0x2C => Some(Self::Element(ElementClass::Kind2C)),
            0x5A => Some(Self::Element(ElementClass::Kind5A)),
            0x5C => Some(Self::Element(ElementClass::Kind5C)),
            _ => None,
        }
    }
}

// research/xim ParticleGeneratorSettings.kt LinkedDataType (mesh source) + Particle.kt Particle spriteSheetIndex (the per-particle
// spriteSheetIndex cursor) + ParticleUpdaters.kt (SpriteSheetFrameUpdater advances it over
// life). StaticMesh/WeightedMesh bind a type-0x1F mesh; SpriteSheet binds a 0x21 sprite-sheet
// whose frames flipbook across the particle's lifetime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticleMeshKind {
    #[default]
    StaticMesh,
    SpriteSheet,
    /// LinkedDataKind::WeightedMesh — resolved through the same type-0x1F path as StaticMesh.
    WeightedMesh,
    /// LinkedDataKind::RingMesh (0x24): a procedural ring that needs no resource lookup. Breakga's
    /// `ge34` links it with the distortion-model render state, so it never takes the plain mesh draw.
    RingMesh,
    /// LinkedDataKind::Null (0x57): an element that draws nothing and needs no resource lookup.
    /// Breakga's `vib0` links it and carries the rumble blocks.
    Null,
}
impl ParticleMeshKind {
    /// True for the ring and null kinds, which link no resource.
    pub const fn is_resource_less(self) -> bool {
        matches!(self, Self::RingMesh | Self::Null)
    }
}
// research/xim ParticleGeneratorSettings.kt `enum class AttachType(val flag: Int)` — which
// actor (and whose facing) a generator's emission origin is bound to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttachType {
    #[default]
    None,
    SourceActor,
    TargetActor,
    SourceToTargetBasis,
    TargetActorSourceFacing,
    SourceActorTargetFacing,
    TargetToSourceBasis,
    SourceReferenceMatrix,
    TargetReferenceMatrix,
    ZoneActorB,
    ZoneActorC,
    Sun,
    Moon,
}

impl AttachType {
    pub fn from_flag(flag: u16) -> Option<Self> {
        Some(match flag {
            0x0 => Self::None,
            0x1 => Self::SourceActor,
            0x2 => Self::TargetActor,
            0x3 => Self::SourceToTargetBasis,
            0x4 => Self::TargetActorSourceFacing,
            0x5 => Self::SourceActorTargetFacing,
            0x6 => Self::TargetToSourceBasis,
            0x9 => Self::SourceReferenceMatrix,
            0xA => Self::TargetReferenceMatrix,
            0xB => Self::ZoneActorB,
            0xC => Self::ZoneActorC,
            0xE => Self::Sun,
            0xF => Self::Moon,
            _ => return None,
        })
    }
}

// Attach inputs: the u16 attachFlags (low half) and additionalAttachFlags (high half) form one
// attach word: the mode in bits 0-3 plus bit 16, the source reference in bits 4-9 plus bit 18, the
// target reference in bits 10-15, the position-fit nibble in bits 20-23 and the model-fit nibble in
// bits 24-27. The references index the actor's locator table, with the selector semantics at
// 48..=60 resolved by the placement code.
const ATTACH_MODE_LOW_MASK: u16 = 0x000F;
pub const ATTACH_EID_LOW_MASK: u16 = 0x03F0;
pub const ATTACH_EID_LOW_SHIFT: u32 = 4;
pub const ATTACH_TARGET_REFERENCE_MASK: u16 = 0xFC00;
pub const ATTACH_TARGET_REFERENCE_SHIFT: u32 = 10;
const ADDITIONAL_ATTACH_MODE_HIGH_BIT: u16 = 0x0001;
const ATTACH_MODE_HIGH_SHIFT: u32 = 4;
const ADDITIONAL_ATTACH_EID_TOP_BIT: u16 = 0x0004;
const ATTACH_EID_TOP_SHIFT: u32 = 6;
const ADDITIONAL_ATTACH_POSITION_FIT_MASK: u16 = 0x00F0;
const ADDITIONAL_ATTACH_POSITION_FIT_SHIFT: u32 = 4;
const ADDITIONAL_ATTACH_MODEL_FIT_MASK: u16 = 0x0F00;
const ADDITIONAL_ATTACH_MODEL_FIT_SHIFT: u32 = 8;

// FFXiMain.dll (reference-november) copies body[0x10..] onto the generator after the attach
// word. The fit code at 0x10053e60 reads these two floats as the share of the actor size that
// each fit applies, and takes 1 for a stored 0 (kuluu-next-ptu4.10).
const POSITION_FIT_FACTOR_OFFSET: usize = 0x10;
const MODEL_FIT_FACTOR_OFFSET: usize = 0x14;

fn fit_factor(stored: f32) -> f32 {
    if stored == 0.0 {
        1.0
    } else {
        stored
    }
}

/// The attach modes with a known frame: the mode selects which actor's reference point the frame
/// translates to and whose yaw it turns by. Unverified: read an attached element's frame in the
/// reference for each mode. `AttachType::from_flag` names the low nibble of the same number.
pub mod attach_mode {
    pub const UNATTACHED: u8 = 0;
    /// Source reference on the caster, caster yaw.
    pub const SOURCE: u8 = 1;
    /// Target reference on the target, target yaw.
    pub const TARGET: u8 = 2;
    /// Two-point basis from the caster point to the target point.
    pub const SOURCE_TO_TARGET: u8 = 3;
    /// Target reference on the target, caster yaw.
    pub const TARGET_WITH_SOURCE_YAW: u8 = 4;
    /// Source reference on the caster, target yaw.
    pub const SOURCE_WITH_TARGET_YAW: u8 = 5;
    /// Two-point basis from the target point to the caster point.
    pub const TARGET_TO_SOURCE: u8 = 6;
    /// The full world matrix of the caster's source reference: the posed joint matrix times
    /// the reference record's rotation and offset, so the frame turns with the joint. It is
    /// not a weapon point
    /// (docs/waypoint-activation-scheduler-observations-20261129.json rule 2).
    pub const SOURCE_REFERENCE_MATRIX: u8 = 9;
    /// [`SOURCE_REFERENCE_MATRIX`] on the other side: the full world matrix of the target's
    /// target reference
    /// (docs/attach-mode-10-target-matrix-static-read-implement-d433-w308-20261227.json).
    pub const TARGET_REFERENCE_MATRIX: u8 = 10;
    /// The voyage frame of a ship zone: the scenery's matrix, which passes a ship that stays
    /// at the origin (docs/zone-sound-voyage-attach-reference-implement-084c-w511-20261225.json).
    pub const VOYAGE_FRAME: u8 = 20;
}

// research/xim ParticleInitializers.kt — the StandardParticleSetup renderStateFlags u16
// sits directly after the billboard flags. Bit 0x1000 (`ignoreTextureAlpha`) is the same bit
// retail tests as `field_10C & 0x10000000` to pick the D3m element's texture-stage table.
// research/XIClient/src/XIClient/source/Resource/Derived/CMoD3m.cpp CMoD3m::Draw
const RENDER_STATE_IGNORE_TEXTURE_ALPHA: u16 = 0x1000;
// research/XIClient/src/XIClient/source/World/Generator/Effects/CMoElem.cpp CMoElem::PrepDX —
// `field_10C & 0x2000000` turns D3DRS_FOGENABLE off for the element; every other element takes
// the area's fog colour and range. research/xim ParticleInitializers.kt read `fogEnabled`.
const RENDER_STATE_FOG_DISABLED: u16 = 0x0200;
// CMoElem.cpp CMoElem::PrepDX — `field_10C & 0x10000` turns D3DRS_LIGHTING on with the area's
// weather diffuse lights; every other element draws unlit.
const RENDER_STATE_LIGHTING: u16 = 0x0001;
// CMoElem.cpp CMoElem::OnDraw — the ordering-table key is `field_128 - depth` by default, the
// constant `field_128` alone under 0x0040 (research/xim ParticleInitializers.kt read
// `drawPriorityOffset`), and the depth key plus 400 under 0x0800 (`lowPriorityDraw`), which is
// tested last and so wins over the constant key.
const RENDER_STATE_PINNED_DRAW: u16 = 0x0040;
// The key a low-priority element adds to its depth key.
const LOW_PRIORITY_KEY_STEP: f32 = 400.0;
// The billboard-word bits that together select the flipped ordering key, and the smallest
// sort offset magnitude that takes it.
const BILLBOARD_FLIPPED_ORDER_KEY: u16 = 0x000C;
const FLIPPED_ORDER_KEY_MIN_OFFSET: f32 = 0.03;
const RENDER_STATE_LOW_PRIORITY_DRAW: u16 = 0x0800;
// CMoElem.cpp CMoElem::PrepDX — `field_10C & 0x1000`, a billboard-word bit, turns
// D3DRS_ZWRITEENABLE on for the element.
const BILLBOARD_DEPTH_WRITE: u16 = 0x1000;

/// Where an element ranks among translucent draws (CMoElem.cpp CMoElem::OnDraw).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawPriority {
    /// Key = `sort_offset - view depth`: back to front with everything else.
    #[default]
    Depth,
    /// Key = `sort_offset` alone: pinned at the table's near end, after the depth-sorted set.
    Pinned,
    /// Key = depth key + 400: drawn as if far behind everything else.
    Low,
}
// research/xim ParticleInitializers.kt read `cameraAttachedBasePosition`.
const RENDER_STATE_CAMERA_ATTACHED_BASE: u16 = 0x0400;
// The setup dword's 0x01000000, the high u16's 0x0100 here. See
// [`selects_specular_element_class`].
const RENDER_STATE_SPECULAR_ELEMENT: u16 = 0x0100;
// The linked types whose element factory case tests the specular selector
// (docs/zone-render-lod-stage-static-research-20261202.md AC3).
const SPECULAR_CLASS_LINK_TYPES: [u8; 3] = [LinkedDataKind::STATIC_MESH, 0x0C, 0x1F];
// The setup dword's 0x00100000, the high u16's 0x0010 here. In the pinned reference's element
// factory (FFXiMain.dll 4cb22de, switch at 0x10050D92) the D3m, ring and 0x25 mesh branches
// test it first and build a separate element class. That class's draw method projects the mesh
// into screen space and never takes the plain mesh draw path.
const RENDER_STATE_DISTORTION_MODEL: u16 = 0x0010;
// The setup dword's 0x00200000, the high u16's 0x0020 here. The same factory tests it before
// 0x00100000 when the linked resource is a D3m mesh, and builds the projected element class
// (docs/waypoint-projected-glow-observations-20261201.json).
const RENDER_STATE_ZONE_PROJECTED: u16 = 0x0020;
// The setup dword's 0x00800000, the high u16's 0x0080 here. The pinned reference's cast-bubble
// generator (Cure's kr10) sets it; each element then keeps the generator frame it had at emission
// (docs/parity-scorecard bead kuluu-next-dwfc.4.22 observation).
const RENDER_STATE_BIRTH_FRAME: u16 = 0x0080;
// The setup dword's 0x20000000, the high u16's 0x2000 here (op 0x01 bit 29). An expiring element of
// such a generator stays while its child generators still hold live elements
// (docs/particle-child-parent-copy-track-seed-contracts-20261220.md, "Parent death").
const RENDER_STATE_LINGER_FOR_CHILDREN: u16 = 0x2000;

/// Whether a setup record builds the specular element class. `linked_type` is the record's
/// linked-data byte and `render_state` the high u16 of its setup dword.
///
/// That class turns fog and lighting off before each of its draws, whatever its own
/// render-state bits say (docs/particle-specular-element-observations-20261214.json). The
/// zone-projected and distortion-model selectors are tested first and take precedence.
pub(crate) fn selects_specular_element_class(linked_type: u8, render_state: u16) -> bool {
    SPECULAR_CLASS_LINK_TYPES.contains(&linked_type)
        && render_state & RENDER_STATE_SPECULAR_ELEMENT != 0
        && render_state & (RENDER_STATE_ZONE_PROJECTED | RENDER_STATE_DISTORTION_MODEL) == 0
}

// research/xim ParticleInitializers.kt read `followCamera` — orthogonal to the billboard-type bits
// in the same word. The weat/ precipitation curtains ride it (La Theine's `~1ra` is cfg 0x0004:
// camera-following and NOT billboarded).
const BILLBOARD_FOLLOW_CAMERA: u16 = 0x0004;
// An element whose billboard word holds all of these bits and none of the excluded ones draws in
// camera space with its own projection (docs/camera-space-distortion-observations-20261220.json).
const BILLBOARD_ELEMENT_PROJECTION: u16 = 0x000D;
const BILLBOARD_ELEMENT_PROJECTION_EXCLUDED: u16 = 0x01C0;
// The element's Euler angles apply X first, then Y, then Z; without the bit, Z first
// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Setup dword").
const BILLBOARD_EULER_ZYX: u16 = 0x0200;
// The element scales along its parent's axes after it rotates; without the bit it scales its own
// axes first (same source, "Element matrices per update").
const BILLBOARD_SCALE_AFTER_ROTATION: u16 = 0x0002;
// BillBoardType is bits 6..8; types 1 and 2 are the movement types, and bit 0x01 turns either
// into a streak (same source, "Element matrices per update").
const BILLBOARD_TYPE_SHIFT: u16 = 6;
const BILLBOARD_TYPE_MASK: u16 = 0x0007;
const BILLBOARD_STREAK: u16 = 0x0001;
// Draw-basis bits of the same word and one of the high u16: which view basis the element draws
// through, and whether the generator frame still turns it
// (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Setup dword"
// and "Element matrices per update").
const BILLBOARD_IDENTITY_BASIS: u16 = 0x0008;
const BILLBOARD_HEADING_BASIS: u16 = 0x2000;
// The setup dword's 0x00020000, the high u16's 0x0002 here.
const RENDER_STATE_VIEW_POSITION_ONLY: u16 = 0x0002;

/// The view basis an element's local matrix multiplies before the camera, for an element that is
/// neither a screen billboard nor a camera-space element. A BillBoardType builder basis applies
/// before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DrawBasis {
    /// The generator frame, then the view rotation: a world-fixed orientation.
    #[default]
    World,
    /// The generator frame, then no view rotation: the element's axes are the screen's.
    Identity,
    /// The element's axes are the screen's and the generator frame does not turn it.
    Unframed,
    /// The view rotation reduced to the camera heading: element Y stays screen-vertical.
    Heading,
    /// Local X along camera right, local Z back at the viewer, local Y the world vertical.
    Vertical,
    /// The heading reduction for X and Z with the world vertical for Y.
    HeadingVertical,
}

impl DrawBasis {
    fn from_setup(
        bb: u16,
        render_state: u16,
        billboard: ParticleBillboard,
        element_projection: bool,
    ) -> Self {
        let camera_space = bb & BILLBOARD_FLIPPED_ORDER_KEY == BILLBOARD_FLIPPED_ORDER_KEY;
        if billboard == ParticleBillboard::Xyz || element_projection || camera_space {
            return Self::World;
        }
        let relative = bb & BILLBOARD_FOLLOW_CAMERA != 0;
        if !relative && render_state & RENDER_STATE_VIEW_POSITION_ONLY != 0 {
            return Self::Unframed;
        }
        let heading = bb & BILLBOARD_HEADING_BASIS != 0;
        let vertical = bb & BILLBOARD_XZ != 0;
        if bb & BILLBOARD_IDENTITY_BASIS != 0 {
            return if heading || vertical {
                Self::Unframed
            } else {
                Self::Identity
            };
        }
        match (heading, vertical) {
            (true, true) => Self::HeadingVertical,
            (true, false) => Self::Heading,
            (false, true) => Self::Vertical,
            (false, false) => Self::World,
        }
    }

    /// Whether the generator frame is left out of the draw matrix.
    pub fn skips_frame(self) -> bool {
        matches!(
            self,
            Self::Unframed | Self::Heading | Self::Vertical | Self::HeadingVertical
        )
    }
}

// research/xim ParticleInitializers.kt read — the billboard-type ladder over the same word,
// tested in this order. Retail keeps the modes distinct: a `Camera` particle keeps a world
// orientation that aims its mesh-local +X at the eye, while `Xyz` replaces the modelview's
// upper 3x3 with the view basis (research/xim GLDrawer.kt drawXimParticle). Collapsing the two draws an
// axial 3-D mesh (the sun/moon glow domes) as a flat screen sprite.
const BILLBOARD_CAMERA_MASK: u16 = 0x00C0;
const BILLBOARD_MOVEMENT_MASK: u16 = 0x0081;
const BILLBOARD_MOVEMENT_HORIZONTAL: u16 = 0x0080;
const BILLBOARD_MOVEMENT: u16 = 0x0040;
const BILLBOARD_XZ: u16 = 0x4000;
const BILLBOARD_XYZ: u16 = 0x0001;

/// Retail's `BillBoardType` (research/xim ParticleInitializers.kt read).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticleBillboard {
    #[default]
    None,
    Camera,
    Movement,
    MovementHorizontal,
    Xz,
    Xyz,
}

impl ParticleBillboard {
    // Without movement or aim bits, 0x0001 selects the screen basis whether or not 0x4000 is set.
    // A batched element draws its quads through the same matrix, so batching does not change the
    // mode (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md,
    // "Orientation by setup word").
    fn from_flags(bb: u16) -> Self {
        if bb & BILLBOARD_CAMERA_MASK == BILLBOARD_CAMERA_MASK {
            Self::Camera
        } else if bb & BILLBOARD_MOVEMENT_MASK == BILLBOARD_MOVEMENT_MASK {
            Self::Movement
        } else if bb & BILLBOARD_MOVEMENT_HORIZONTAL != 0 {
            Self::MovementHorizontal
        } else if bb & BILLBOARD_MOVEMENT != 0 {
            Self::Movement
        } else if bb & BILLBOARD_XYZ != 0 {
            Self::Xyz
        } else if bb & BILLBOARD_XZ != 0 {
            Self::Xz
        } else {
            Self::None
        }
    }
}

// sec2 0x06/0x07 offset each new element by a random direction at a random radius, FFXiMain.dll
// 30261102_0 handlers 0x10051EA4 and 0x10051F53 (docs/reference-citation-formats-particle-gen-contracts.json,
// docs/particle-weather-sheet-population-observations-20261129.json spread_op_0x07). 0x07 also scales
// the offset per axis, which is how the ground-splash rings (`~1h*`, scale [1.3, 0.0, 1.2]) spread as
// flat ellipses instead of balls, and then turns it by its authored angles. On a batched generator
// only 0x07 still offsets the single element: 0x06 is skipped there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionVariance {
    pub radius_variance: f32,
    pub base_radius: f32,
    pub axis_scale: [f32; 3],
    /// 0x07's authored angles, applied after the axis scales; zero for 0x06.
    pub rotation_z: f32,
    pub rotation_y: f32,
    /// Whether this spread came from 0x07 and so also offsets a batched generator's element.
    pub offsets_batched_element: bool,
}

impl PositionVariance {
    pub fn max_radius(&self) -> f32 {
        self.radius_variance + self.base_radius
    }

    /// `unit_radius` in 0..1 and `yaw`/`pitch` in -PI..PI are the three draws. The radius is
    /// `base_radius + radius_variance * unit_radius`, so a block with no variance is a shell.
    /// `(r, 0, 0)` is turned by `pitch` and `yaw`, which makes X the polar axis. Generator
    /// word +0x90, which the handlers divide one matrix term by when nonzero, is not applied.
    pub fn offset(&self, unit_radius: f32, yaw: f32, pitch: f32) -> [f32; 3] {
        let r = self.base_radius + self.radius_variance * unit_radius;
        let (sb, cb) = pitch.sin_cos();
        let (sa, ca) = yaw.sin_cos();
        let scaled = [
            r * cb * self.axis_scale[0],
            r * sb * sa * self.axis_scale[1],
            -r * sb * ca * self.axis_scale[2],
        ];
        rotate_z_then_y(scaled, self.rotation_z, self.rotation_y)
    }
}

/// How sec2 0x4E / 0x4F choose a point of their list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointPick {
    /// 0x4E: a random point for each element.
    Random,
    /// 0x4F: the generator's emission counter modulo the point count.
    Counted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointSpawn {
    pub list: [u8; 4],
    pub pick: PointPick,
    pub camera_frame: bool,
}

/// sec2 0x1F SphericalPositionVarianceFull: a spherical spawn spread whose ring azimuth is
/// either a random draw or one of a fixed number of evenly spaced steps; the ring can be
/// tilted, turned as a whole, and, with the camera flag, authored in the camera's frame
/// (docs/spherical-variance-full-observations-20261212.json).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SphericalPositionVarianceFull {
    pub radius_variance: f32,
    pub base_radius: f32,
    pub axis_scale: [f32; 3],
    pub rotation_z: f32,
    pub rotation_y: f32,
    pub tilt: f32,
    pub tilt_variance: f32,
    pub camera_oriented: bool,
    // 0 = random azimuth draw; k = k evenly spaced azimuth steps (CYyGenerator.cpp
    // CYyGenerator::ElemGenerate case 0x1F).
    pub azimuth_steps: u32,
}

impl SphericalPositionVarianceFull {
    /// The farthest an element can spawn from the ring centre, before the axis scales.
    pub fn max_radius(&self) -> f32 {
        self.radius_variance + self.base_radius
    }

    /// The spawn offset for one element (docs/spherical-variance-full-observations-20261212.json).
    ///
    /// `unit_radius` in 0..1 is the uniform draw on the radius variance: the radius is
    /// `base_radius + radius_variance * unit_radius`, so a block with no variance puts every
    /// element on a ring of exactly `base_radius`. `azimuth` and `tilt` are the resolved angles;
    /// the caller does the step-or-random azimuth draw and the `tilt_variance` draw.
    ///
    /// In the D3D row-vector convention the offset is `(r, 0, 0) * Rz(tilt) * Ry(azimuth) * S *
    /// Rz(rotation_z) * Ry(rotation_y)`, with `S` the axis scales. The outer rotation turns
    /// the whole ring, so four steps with `rotation_y` of PI/4 sit on the diagonals.
    pub fn offset(&self, unit_radius: f32, azimuth: f32, tilt: f32) -> [f32; 3] {
        let r = self.base_radius + self.radius_variance * unit_radius;
        let ring = rotate_z_then_y([r, 0.0, 0.0], tilt, azimuth);
        let scaled = [
            ring[0] * self.axis_scale[0],
            ring[1] * self.axis_scale[1],
            ring[2] * self.axis_scale[2],
        ];
        rotate_z_then_y(scaled, self.rotation_z, self.rotation_y)
    }
}

/// `v * Rz(z) * Ry(y)` for a row vector, with the D3D left-handed rotation matrices.
fn rotate_z_then_y(v: [f32; 3], z: f32, y: f32) -> [f32; 3] {
    let (sz, cz) = z.sin_cos();
    let (sy, cy) = y.sin_cos();
    let turned = [v[0] * cz - v[1] * sz, v[0] * sz + v[1] * cz, v[2]];
    [
        turned[0] * cy + turned[2] * sy,
        turned[1],
        -turned[0] * sy + turned[2] * cy,
    ]
}

// research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::ConstructFromData size — the resource
// body from byte 0x60 is memcpy'd onto the object at `field_C0`, so object offset X reads back at
// body index X - 0x70 (our `body` already drops the 16-byte chunk header). `flags` (CYyGenerator.h
// object 0xD8) is therefore the u32 at body[0x68], and Script1..4 (0xE0..0xEC) land on the four
// section-offset words at body[0x70..0x80], which is what pins the mapping.
//
// XIM reads byte 0x68 as an 8-bit particle count and byte 0x69 as `genFlags`
// (ParticleGeneratorParser.kt read); both are views onto this one word, so the flag bits sit
// eight higher than XIM's. Continuous-singleton + auto-run semantics: xim Actor.kt startAutoRunParticles.
pub(crate) const GEN_FLAGS_OFFSET: usize = 0x68;
/// The FourCC of the generator's area. The reference reads the fog colour, start and end of an
/// element from it, and the place of the player takes no part
/// (docs/charts/world-render-element-area-fog.md).
const AREA_OFFSET: usize = 0x54;
// docs/item-use-rate-track-observations.json generator: the source age, emission countdown and
// emission window fields precede the flags word.
const SOURCE_AGE_OFFSET: usize = 0x58;
const SOURCE_COUNTDOWN_OFFSET: usize = 0x5C;
const SOURCE_WINDOW_OFFSET: usize = 0x60;
// CYyGenerator.cpp CYyGenerator::Idle v161 `(double)(this->flags & 0x1FF)` — the count is 9 bits, not 8.
const PARTICLE_COUNT_MASK: u32 = 0x1FF;
pub(crate) const GEN_FLAG_CONTINUOUS: u32 = 0x0400;
// The bit retail's WeatherTransition.cpp ActivateWeatherGenerators tests to decide whether a weat/<tag> generator
// activates, and the same bit XIM calls genFlags 0x10.
pub(crate) const GEN_FLAG_AUTO_RUN: u32 = 0x1000;
// CYyGenerator.cpp CYyGenerator::CheckFlag29 CheckFlag29 — a batched generator emits one elem per emission (:2814)
// and that elem is itself a multi-particle batch.
const GEN_FLAG_BATCHED: u32 = 0x2000_0000;
const BLEND_FUNC_OPAQUE_BIT: u8 = 0x01;
const BLEND_FUNC_MODE_MASK: u8 = 0x0F;
// Two 0x1E low bytes whose blend state the low nibble alone does not give: 0x43 reverse-subtracts,
// as 0x41 and 0x42 do, and 0x47 darkens, as 0x46 does.
const BLEND_BYTE_SUBTRACT_43: u8 = 0x43;
const BLEND_BYTE_DARKEN_47: u8 = 0x47;
// The blend of the zone pass of a projected element. The word has the layout of the 0x1E word.
const SEC2_OPCODE_GROUND_BLEND: u8 = 0x43;
const SEC2_OPCODE_GROUND_SNAP: u8 = 0x42;

// Vana'diel's elemental week (research/xim EnvironmentManager.kt DayOfWeek) and the
// 12 moon-phase buckets the 0x45/0x4F celestial opcodes index.
pub const DAYS_OF_WEEK: usize = 8;
pub const MOON_PHASES: usize = 12;
// RGBA — one time-of-day keyframe track per channel (0x60 r .. 0x63 a).
pub const TOD_COLOR_CHANNELS: usize = 4;
// XYZ — one time-of-day keyframe track per scale axis (0x64 x .. 0x66 z).
pub const TOD_SCALE_AXES: usize = 3;

/// The blend weights a weighted mesh carries (research/xim ParticleGeneratorParser.kt
/// sec2Handler — Weight Mesh[0..4]).
pub const WEIGHTED_MESH_WEIGHTS: usize = 5;

fn rgba_u8(b: &[u8], o: usize) -> [f32; 4] {
    std::array::from_fn(|i| b[o + i] as f32 / 255.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DatId(pub [u8; 4]);

impl DatId {
    fn from(b: &[u8], off: usize) -> Self {
        Self([b[off], b[off + 1], b[off + 2], b[off + 3]])
    }
    fn is_zero(&self) -> bool {
        self.0 == [0, 0, 0, 0]
    }
}

/// The element transform whose velocity a slot-addressed initializer writes. The block's
/// allocation slot names it: the slot that 0x02 (position), 0x0B (rotation) or 0x12 (scale)
/// allocated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransformSlot {
    #[default]
    Position,
    Rotation,
    Scale,
}

/// sec2 0x31 RandomVelocitySetup: a symmetric random velocity on one transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RandomVelocity {
    /// The draw lies in `[-bound, bound)`; one draw is shared by all three axes.
    pub bound: f32,
    pub target: TransformSlot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticleBlend {
    #[default]
    Additive,
    Blend,
    Subtract,
    /// ZERO / INVSRCALPHA: the element scales the destination by one minus its alpha and adds no
    /// colour (docs/effects-darkening-blend-observations-20261222.json).
    Darken,
}

/// Whether a generator's resource ancestry sets the internal density bits
/// (docs/item-use-particle-lifetime-observations.json density_ancestry_contract).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParticleResourceScope {
    /// No complete ancestry with header words was available.
    #[default]
    Unknown,
    /// The generator and every ancestor directory have header bit 31 clear and none is `weat`.
    Ordinary,
    /// A `weat` ancestor or a header with bit 31 set selects the density clock and count.
    Environment,
}

/// The emission clock state a generator resource carries before it is cloned for a stage.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ParticleSourceClock {
    pub age: f32,
    pub countdown: f32,
    pub window: i16,
}

/// The element alpha that a 0x1E blend word fixes, in place of the alpha of the element colour.
/// With the low byte 0x64 or 0x68 it is twice the high byte, up to 0xFF. With 0x62 it is the high
/// byte (docs/particle-mesh-blend-word-observations-implement-084c-w583-20261225.json).
fn fixed_blend_alpha(word: u16) -> Option<u8> {
    let [low, high] = word.to_le_bytes();
    match low {
        0x64 | 0x68 => Some(high.saturating_mul(2)),
        0x62 => Some(high),
        _ => None,
    }
}

impl ParticleSourceClock {
    pub fn is_zero(&self) -> bool {
        self.age == 0.0 && self.countdown == 0.0 && self.window == 0
    }
}

/// A section-one opcode 4 record: a keyframe track whose sampled value sets the emission
/// interval and count (docs/item-use-rate-track-observations.json).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticleRateTrack {
    pub track: [u8; 4],
    pub selector: u8,
    pub authored_initial_value: f32,
    /// True for exactly one complete 20-byte record with an empty track slot in an
    /// END-terminated section. Other shapes are outside the recorded contract.
    pub qualified: bool,
}

/// The sec3 0x59 updater payload: the roll per ordering-key unit and the angle at key 0, in
/// radians (docs/charts/effects-order-key-roll.md).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderKeyRoll {
    pub per_key: f32,
    pub phase: f32,
}

impl OrderKeyRoll {
    /// The element's Z rotation for ordering key `key`: the sum wrapped to one turn with the
    /// dividend's sign, then half a turn back.
    pub fn angle(&self, key: f32) -> f32 {
        (key * self.per_key + self.phase) % std::f32::consts::TAU - std::f32::consts::PI
    }
}

/// The sec3 0x5A updater payload: a base scale, a key threshold and a slope (five f32).
/// FFXiMain.dll 30261102_0 element update, opcode 0x5A case (VA 0x1004AF16): read from
/// generators grw1 (ROM9/2/98.DAT) and ggg1 (ROM9/2/95.DAT) and checked live against
/// `reference_particle_census` (kuluu-next-w7r7.96).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderKeyScale {
    pub base: [f32; 3],
    pub threshold: f32,
    pub slope: f32,
}

impl OrderKeyScale {
    /// The element scale for ordering key `key`: the base while the key is at or below the
    /// threshold, then the base plus `slope` for each unit above it, on every axis.
    pub fn scale(&self, key: f32) -> [f32; 3] {
        let over = key - self.threshold;
        if over <= 0.0 {
            self.base
        } else {
            self.base.map(|b| b + over * self.slope)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ParticleGeneratorDef {
    pub frames_per_emission: f32,
    pub particles_per_emission: u32,
    pub emission_variance: f32,
    pub source_clock: ParticleSourceClock,
    pub rate_track: Option<ParticleRateTrack>,

    pub mesh_id: [u8; 4],
    pub mesh_kind: ParticleMeshKind,
    pub base_position: [f32; 3],
    pub max_life_frames: f32,
    /// The exclusive bound of the random frames added to each particle's life. Read as a signed
    /// value whenever the bound word is nonzero, whatever the base life sign.
    pub life_variance_frames: i16,
    /// Set by the action-DAT loader from the selected resource ancestry.
    pub resource_scope: ParticleResourceScope,
    pub camera_billboard: bool,
    pub billboard: ParticleBillboard,
    // `base_position` is an offset from the camera rather than a world placement. Two independent
    // flags express it: the billboard word's followCamera bit and the render-state's
    // cameraAttachedBasePosition bit (La Theine's rain uses the first for the `~1ra` curtain and
    // the second for the `rai2` mist puff). They place differently — followCamera pins the
    // generator to the camera position outright, cameraAttachedBasePosition rotates the offset
    // by the view matrix (research/xim Particle.kt updateAssociatedPosition) — so both are kept alongside the
    // union.
    pub camera_relative: bool,
    pub follow_camera: bool,
    pub camera_attached_base: bool,
    /// The element lives in camera space and draws with its own fixed projection, not the scene
    /// camera's: the billboard word has 0x1, 0x4 and 0x8 set and none of 0x1C0. Reference
    /// observation on gef2 `gds0`: `docs/camera-space-distortion-observations-20261220.json`.
    pub element_projection: bool,
    /// Billboard word bit 0x200: the element orientation is glam `EulerRot::ZYX` of its angles,
    /// not `EulerRot::XYZ`. The sec3 0x2F velocity direction keeps `XYZ`.
    pub euler_zyx: bool,
    /// Billboard word bit 0x02: the element rotates and then scales (column form `S * R`), not
    /// the reverse. It holds for every draw class.
    pub scale_after_rotation: bool,
    /// A movement billboard with billboard word bit 0x01: the element's x runs along its motion
    /// and its y is square to the motion and the view axis.
    pub movement_streak: bool,
    /// The view basis the setup word selects (see [`DrawBasis`]).
    pub draw_basis: DrawBasis,
    // The spawn spread applied to every emitted particle; None puts them all on one point.
    pub position_variance: Option<PositionVariance>,

    // sec2 0x1F SphericalPositionVarianceFull: the spherical spawn spread whose azimuth is a
    // random draw or one of the generator's evenly spaced steps (CYyGenerator.cpp
    // CYyGenerator::ElemGenerate case 0x1F — the stepped azimuth indexes the generator's
    // element counter; the camera flag maps the ring into the camera's frame).
    pub spherical_full: Option<SphericalPositionVarianceFull>,

    pub continuous: bool,
    pub auto_run: bool,
    pub batched: bool,

    /// The low nibble of `attach_mode`, which is all the placement code reads for the modes
    /// whose frame it does not build.
    pub attach_type: AttachType,
    /// Bits 0-3 plus bit 16 of the attach word (`attach_mode::*`).
    pub attach_mode: u8,
    /// The source reference: bits 4-9 plus bit 18 of the attach word.
    pub attach_eid: u8,
    /// The target reference: bits 10-15 of the attach word.
    pub attach_target_reference: u8,
    /// The position-fit nibble (bits 20-23): which actor's size scales element positions.
    pub attach_position_fit: u8,
    /// The model-fit nibble (bits 24-27): which actor's size scales element sprites.
    pub attach_model_fit: u8,
    /// How much of the actor size the position fit applies (body[0x10]).
    /// A fit axis is `1 + (size - 1) * factor`. A stored 0 means 1.
    pub position_fit_factor: f32,
    /// The model-fit counterpart of `position_fit_factor` (body[0x14]).
    pub model_fit_factor: f32,

    pub init_scale: [f32; 3],

    // sec2 0x11 SingleScaleVarianceInitializer: one ufrand(payload) draw shared by every scale
    // axis, per particle (research/xim ParticleInitializers.kt — scale += posRand(v);
    // CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x11 — a single ufrand added to x, y, z).
    pub single_scale_variance: Option<f32>,
    // sec2 0x10 ScaleVarianceInitializer: three floats, the per-axis ufrand bound added to the
    // 0x0F base scale per particle (CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x10 —
    // field_EC.x/y/z += ufrand(payload); research/xim ParticleInitializers.kt
    // ScaleVarianceInitializer — scale += variance * posRand(1f) per axis).
    pub scale_variance: Option<[f32; 3]>,
    pub init_color: [f32; 4],
    // sec2 0x17 ColorVarianceSetup: four bytes (R,G,B,A) / 255 — the per-channel bound of the
    // upward color draw added to the 0x16 base per particle (research/xim
    // ParticleInitializers.kt ColorVarianceSetup — color.rgba[i] += (byte/255) * posRand(1f),
    // one [0, 1) draw per channel; the retail decompile's ElemGenerate has no 0x17 case, so
    // xim's mapping is the available evidence).
    pub color_variance: Option<[f32; 4]>,
    /// Section-2 0x18: the bound of one brightness draw per particle. The pinned reference
    /// (FFXiMain.dll reference-november initializer handler 0x10051dfc) takes
    /// `rand() % bound` (0 for a zero bound) and adds that one value to the red, green and
    /// blue colour bytes, each wrapping at 256. Alpha is unchanged.
    pub brightness_variance: Option<u8>,
    // sec2 0x19 ColorTransformSetup: four i16s (r,g,b,a) written to the element's allocation
    // slot at emit (research/xim ParticleInitializers.kt ColorTransformSetup). The retail
    // decompile's ElemGenerate has no 0x19 case, so xim's mapping is the available evidence;
    // every shipped alpha channel is 0.
    pub color_transform: Option<[i16; 4]>,
    // sec2 0x1A ColorTransformVariance: four i16s — each emitted element's transform gains
    // round(posRand(1) × variance) per channel on top of the 0x19 base (research/xim
    // ParticleInitializers.kt ColorTransformVariance).
    pub color_transform_variance: Option<[i16; 4]>,
    // sec3 0x0B ColorTransformApplier: no payload — arms the per-frame application of the
    // transform to the element's colour (research/xim ParticleUpdaters.kt
    // ColorTransformApplier).
    pub color_transform_applier: bool,
    // sec3 0x0C ColorTransformModifier: four i16s [r, g, b, a] — the per-frame rate on the
    // sec2 0x19 color transform over the particle's life (research/xim
    // ParticleUpdaters.kt ColorTransformModifier — colorTransform += floor(modifier ×
    // frames/30) per frame).
    pub color_transform_modifier: Option<[i16; 4]>,
    pub init_velocity: [f32; 3],
    // sec2 0x03 VelocityVarianceSetup (position): the per-axis bound of the uniform random
    // velocity added to the 0x02 base per particle (research/xim ParticleInitializers.kt
    // VelocityVarianceSetup — the allocationOffset binds it to the position transform).
    pub velocity_variance: Option<[f32; 3]>,
    // sec2 0x08 RelativeVelocitySetup: the magnitude of the per-particle velocity added along
    // the spawn offset's direction (research/xim ParticleInitializers.kt RelativeVelocitySetup —
    // direction = normalize of the initial position relative to the spawn point; research/XIClient
    // CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x08 normalizes field_54 minus the
    // position captured at element spawn, i.e. the offsets the earlier blocks added).
    pub relative_velocity: Option<f32>,
    // sec2 0x41 RelativeVelocityVarianceSetup: the bound of the uniform random magnitude added
    // to the 0x08 relative velocity along the spawn offset's direction per particle
    // (research/xim ParticleInitializers.kt RelativeVelocityVarianceSetup; the retail
    // decompile's CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x41 scales the normalized
    // spawn offset by frand of this value and adds it to the same allocation vector as 0x08).
    pub relative_velocity_variance: Option<f32>,
    // sec2 0x67 ReverseDisplacementSetup: the block's presence arms the spawn-at-endpoint
    // behavior; its single float payload is never read by the effect
    // (research/xim ParticleInitializers.kt ReverseDisplacementSetup — the read float is
    // stored but unused in apply; the retail decompile's ElemGenerate has no 0x67 case,
    // so xim's mapping is the available evidence).
    pub reverse_displacement: Option<f32>,
    // sec3 0x02 PositionUpdater: a no-payload marker — retail's ElemIdle case 0x02 adds the
    // element's total velocity × dt to its position, and only while the block is present
    // (research/xim ParticleUpdaters.kt PositionUpdater; CYyGenerator.cpp
    // CYyGenerator::ElemIdle case 0x02). A generator that carries a base velocity without
    // the block is not position-stepped by retail, so the flag gates the engine's velocity
    // integration.
    pub position_updater: bool,
    // sec2 0x0A RotationVarianceInitializer: the per-axis bound of the uniform random rotation
    // added to the 0x09 base per particle (research/xim ParticleInitializers.kt
    // RotationVarianceInitializer — the retail decompile's ElemGenerate default is
    // XICLIENT_CODE_MISSING, so xim's mapping is the available evidence).
    pub rotation_variance: Option<[f32; 3]>,
    pub init_rotation: [f32; 3],
    // sec2 0x3B IncrementalRotationApplier: the per-axis increment added to the 0x09 base
    // rotation, scaled by one plus the particles emitted before this one (research/xim
    // ParticleInitializers.kt IncrementalRotationApplier — rotation += incr × (1 +
    // totalParticlesEmitted); its apply also arms the render-time rotation-y negation, even
    // for an all-zero payload. The retail decompile's ElemGenerate has no 0x3B case, so xim
    // is the available evidence.
    pub incremental_rotation: Option<[f32; 3]>,
    pub blend: ParticleBlend,
    // The raw BlendFuncInitializer p0 (retail `field_16C & 0xFF`), kept alongside the collapsed
    // `blend` because the TEXTUREFACTOR-alpha promotion is keyed on byte 0x44 exactly.
    // research/XIClient/src/XIClient/source/Resource/Derived/CMoD3m.cpp CMoD3m::Draw
    pub blend_byte: u8,

    // Selects the D3m texture-stage table: set = NonZeroOneTSS (texture alpha ignored,
    // alpha = 4*D.a*F.a), clear = NonZeroTwoTSS (alpha = 8*D.a*T.a*F.a).
    // research/XIClient/src/XIClient/source/Resource/Derived/CMoD3m.cpp ZeroOneTSS
    pub ignore_texture_alpha: bool,

    // Set = the element fogs toward the area's fog colour like terrain (CMoElem.cpp
    // CMoElem::PrepDX); the weat/ sky layers past the fog range turn it off. False for every
    // specular element.
    pub fog_enabled: bool,
    /// The area whose fog the elements take, 0 for the zone-wide environment.
    pub area: AreaResourceId,

    /// Set = the element draws with D3D lighting, so its vertex colour is scaled by the
    /// area's ambient and diffuse lights (CMoElem.cpp CMoElem::PrepDX). False for every
    /// specular element. The [`Self::environment_lit`] colour term is separate from this.
    pub lit: bool,

    pub draw_priority: DrawPriority,
    // CYyGenerator.cpp CYyGenerator::ElemGenerate opcode 0x30 — the element's `field_128`
    // sort-key offset (research/xim Particle.kt `projectionBias`).
    pub sort_offset: f32,
    // sec2 0x72 ProjectionBiasInitializer: two floats. param0 is the same `field_128` 0x30
    // writes (the ordering-table key via CMoElem.cpp CMoElem::CheckSomethingWasTrue ->
    // OT->Insert), so it lands in `sort_offset`; param1 is the attached SkeletalMeshActor
    // depth-scale factor (CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x72 —
    // field_128 *= (GetDepthScale() - 1) * (param1 != 0 ? param1 : 1) + 1), which the engine
    // does not reproduce (no actor depth scale) and xim ignores (research/xim
    // ParticleInitializers.kt ProjectionBiasInitializer — only param0 reaches the draw bias).
    pub projection_bias: Option<[f32; 2]>,
    // CMoElem.cpp CMoElem::PrepDX — D3DRS_ZWRITEENABLE for the element.
    pub depth_write: bool,
    /// Set = the ordering key takes its flipped form (see [`Self::order_key`]): the billboard
    /// word holds both 0x0004 and 0x0008.
    pub flipped_order_key: bool,
    /// sec3 0x59: each update the element's Z rotation follows the element's ordering key.
    pub order_key_roll: Option<OrderKeyRoll>,
    /// sec3 0x5A: each frame the element scale follows the element's ordering key.
    pub order_key_scale: Option<OrderKeyScale>,

    // Per-particle keyframe tracks referenced by DAT-id (resolved against the action's 0x19 chunks).
    // sec2 0x21/0x22/0x23 KeyFrameValueSetup: a keyframe track on the element's position
    // x/y/z. Each frame the section-3 updater 0x0F/0x10/0x11 sets the channel to the
    // spawn-time value plus the track sample, with key 0 read as 0
    // (docs/particle-position-track-spec-20261206.md).
    pub position_x_track: Option<[u8; 4]>,
    pub position_y_track: Option<[u8; 4]>,
    pub position_z_track: Option<[u8; 4]>,
    /// The x/y/z position tracks' interpolation, from each setup record's flags word.
    pub position_track_curves: [KeyFrameCurve; 3],
    /// Per x/y/z: the position track came from sec2 0x95..0x97 and is sampled at the Vana'diel
    /// day fraction, not at the element's life progress.
    pub position_track_day: [bool; 3],
    // sec2 0x33..0x37 KeyFrameValueSetup (Weight Mesh[0..4]): the weighted-mesh blend-weight
    // tracks sampled by section-three opcodes 0x1E through 0x22.
    pub weight_flags: [u32; WEIGHTED_MESH_WEIGHTS],
    pub weight_updaters: [bool; WEIGHTED_MESH_WEIGHTS],
    pub weighted_mesh_weight_tracks: [Option<[u8; 4]>; WEIGHTED_MESH_WEIGHTS],
    // sec2 0x24/0x25/0x26 KeyFrameValueSetup (rotation x/y/z), kept only for the axes whose
    // section-3 0x12/0x13/0x14 updater is present. FFXiMain.dll reference-november: the
    // initializers (handlers 0x100504f9/0x10050534/0x10050570) bind the track to the element
    // rotation vector; the updaters (0x1004ba98/0x1004bac0/0x1004bae8) overwrite that
    // rotation axis each frame with the plain track sample at life progress, with no seed.
    pub rotation_tracks: [Option<[u8; 4]>; 3],
    /// Interpolation for each rotation track, from its setup record's flags word.
    pub rotation_track_curves: [KeyFrameCurve; 3],
    pub scale_x_track: Option<[u8; 4]>,
    pub scale_y_track: Option<[u8; 4]>,
    // sec2 0x29 KeyFrameValueSetup (scale.z): retail captures field_EC.z, the element's
    // scale z, as the track's initial value (CYyGenerator.cpp CYyGenerator::ElemGenerate
    // case 0x29 — same shape as 0x27/0x28). The render path applies it to the depth axis of
    // 3-D meshes and YZ-plane sprites; flat camera sprites have no z axis to scale.
    pub scale_z_track: Option<[u8; 4]>,
    /// Interpolation for the x, y and z scale tracks.
    pub scale_track_curves: [KeyFrameCurve; 3],
    pub alpha_track: Option<[u8; 4]>,
    /// Interpolation for the alpha track.
    pub alpha_track_curve: KeyFrameCurve,
    // sec2 0x2A KeyFrameValueSetup (color.r): a keyframe track on the element's red channel
    // (research/xim ParticleGeneratorParser.kt — 0x2A/0x2B/0x2C are the Color.r/g/b
    // KeyFrameValueSetup; retail's keyframe pre-load pass references the same blocks as
    // Keyframe resources). The render path samples it at life progress into the red
    // channel; FFXiMain.dll's sec3 0x18 updater writes that sample into the colour byte.
    pub color_r_track: Option<[u8; 4]>,
    // sec2 0x2B KeyFrameValueSetup (color.g): the green-channel twin of 0x2A, driven by
    // the sec3 0x19 updater.
    pub color_g_track: Option<[u8; 4]>,
    // sec2 0x2C KeyFrameValueSetup (color.b): the blue-channel twin of 0x2A, driven by
    // the sec3 0x1A updater.
    pub color_b_track: Option<[u8; 4]>,
    /// Interpolation for the red, green and blue tracks.
    pub color_track_curves: [KeyFrameCurve; 3],

    // research/xim ParticleUpdaters.kt DayOfWeekColorUpdater (0x4E, 8xRGBA) and
    // MoonPhaseColorUpdater (0x4F, 12xRGBA): indexed by day-of-week / moon-phase frame and
    // applied as a 2x modulate (Particle.kt getColor). RGBA in 0..=1.
    pub day_of_week_color: Option<[[f32; 4]; DAYS_OF_WEEK]>,
    pub moon_phase_color: Option<[[f32; 4]; MOON_PHASES]>,

    // The time-of-day color curves: initializer 0x60..0x63 name a keyframe track per RGBA
    // channel, and section-3 ClockValueUpdater 0x3C..0x3F sample it at the Vana'diel day
    // fraction rather than the particle's life progress. This is how retail authors the
    // sun's dawn/noon/dusk ramp and the moon's daytime fade — 0x3F multiplies alpha, the
    // other three assign their channel.
    // research/xim ParticleGeneratorParser.kt sec2Handler
    pub tod_color_tracks: [Option<[u8; 4]>; TOD_COLOR_CHANNELS],
    pub tod_color_driven: [bool; TOD_COLOR_CHANNELS],
    /// Interpolation for each time-of-day colour channel track.
    pub tod_color_track_curves: [KeyFrameCurve; TOD_COLOR_CHANNELS],
    /// Repeats per Vana'diel day of each colour channel track (see [`tod_repeat_count`]).
    pub tod_color_track_repeats: [u16; TOD_COLOR_CHANNELS],

    // The time-of-day scale curves: initializer 0x64..0x66 name a keyframe track per scale
    // axis (the 0x60..0x63 payload shape), and section-3 0x40..0x42 arm it. Each frame the
    // armed track, sampled at the Vana'diel day fraction, replaces that axis of the
    // particle's scale. The reference client draws Bibiki Bay's fine `sun3` with y and z
    // following its 0x65/0x66 tracks through sunset. The x axis (0x64/0x40) is inferred by
    // analogy; no shipped generator has been observed using it.
    pub tod_scale_tracks: [Option<[u8; 4]>; TOD_SCALE_AXES],
    pub tod_scale_driven: [bool; TOD_SCALE_AXES],
    /// Interpolation for each time-of-day scale axis track.
    pub tod_scale_track_curves: [KeyFrameCurve; TOD_SCALE_AXES],
    /// Repeats per Vana'diel day of each scale axis track (see [`tod_repeat_count`]).
    pub tod_scale_track_repeats: [u16; TOD_SCALE_AXES],

    // sec2 0x68 KeyFrameValueSetup ("ToD Volume") + section-3 ClockValueUpdater 0x43: a
    // keyframe track sampled at the full-day interpolation that multiplies the element's
    // volume — on sound generators this is the ambient gain (research/xim
    // ParticleGeneratorParser.kt sec2Handler/sec3Handler — audioConfiguration.volumeMultiplier).
    pub tod_volume_track: Option<[u8; 4]>,

    // research/xim ParticleGeneratorParser.kt sec3Handler MoonPhaseSpriteSheetUpdater (0x45): the
    // sprite-sheet frame is the current moon phase, not the particle's life progress.
    pub moon_phase_sprite: bool,

    // research/xim ParticleUpdaters.kt section-3 updaters (offset at body[0x78], same
    // sectionHeader+offset-0x10 convention as the setup section). TextureCoordinateUpdater
    // 0x27/0x28 carry the per-frame UV-translate velocity that scrolls the sprite/sheet
    // texture (cascade/moat water). VelocityAccelerator 0x03/0x06/0x09 read a Vector3f at
    // payload+0 and target their own transform allocation. [0,0]/None = static.
    pub uv_scroll: [f32; 2],
    /// sec2 0x2E/0x2F keyframe tracks for the texture U and V offset, kept only for the
    /// channels whose sec3 0x1C/0x1D updater is present. Each frame the updater replaces the
    /// channel with the life-progress sample (key 0 seeded with 0) taken modulo 2.0.
    /// The offset is the same element field that the 0x27/0x28 scroll adds to.
    /// Spec: docs/particle-uv-offset-track-20261214.json.
    pub uv_tracks: [Option<[u8; 4]>; 2],
    pub uv_track_curves: [KeyFrameCurve; 2],
    pub accel: Option<[f32; 3]>,
    pub rotation_accel: Option<[f32; 3]>,
    pub scale_accel: Option<[f32; 3]>,

    // Section 1 (body[0x70]) generator-level updater 0x0A, research/xim
    // ParticleGeneratorParser.kt sec1Handler GeneratorCullUpdater.
    pub emit_cull: Option<EmitCull>,

    /// Section 1 updater 0x15.
    pub emit_view_box: Option<EmitViewBox>,

    // Section 1 generator-level updater 0x11, research/xim ParticleGeneratorParser.kt
    // sec1Handler AssociationUpdater.
    pub association: Option<AssociationFollow>,

    /// Section 1 generator-level updater 0x04: the keyframe track that sets the emission rate,
    /// in particles per second, from the generator's life progress (see
    /// [`emission_from_rate`]). `None` keeps the header's fixed period and count.
    pub emission_rate_track: Option<[u8; 4]>,

    /// Section 1 generator-level updater 0x17: the keyframe track that sets the emission rate,
    /// in particles per second, from the Vana'diel day fraction (see [`emission_from_rate`]).
    /// `None` keeps the header's fixed period and count.
    pub clock_emission_rate_track: Option<[u8; 4]>,
    pub clock_emission_rate_curve: KeyFrameCurve,

    /// Section 1 generator-level updaters 0x12..0x14: per axis, the keyframe track that replaces
    /// that component of `init_velocity`, sampled at the generator's life progress. Only elements
    /// born after the update take the new velocity
    /// (docs/generator-velocity-tracks-static-read-implement-d433-w308-20261227.json).
    pub velocity_tracks: [Option<[u8; 4]>; 3],
    pub velocity_track_curves: [KeyFrameCurve; 3],

    // sec2 0x8E FootMarkEffectSetup (research/xim ParticleInitializers.kt): a no-payload marker.
    // The particle snaps to the actor's position + joint and facing on the spawn frame, then
    // stops following the generator (research/xim Particle.kt updateAssociatedPosition /
    // updateAssociatedFacing footMarkEffect branches).
    pub foot_mark: bool,

    // sec2 0x3D OscillationSetup: a no-payload marker allocating the particle's oscillation
    // state (research/xim ParticleInitializers.kt OscillationSetup — NoDataParticleInitializer,
    // apply is particle.allocate(allocationOffset, OscillationParams())); the 0x3E/0x3F/0x40
    // acceleration setups write it and the section-3 0x29/0x2A/0x2B appliers integrate it.
    pub oscillation: bool,

    // sec2 0x45 ParentPositionCopyConfig: a no-payload marker — the particle's associated
    // position copies its parent's (research/xim ParticleInitializers.kt
    // ParentPositionCopyConfig; apply is a no-op without a parent).
    pub parent_position_copy: bool,

    /// sec2 0x9B, a no-payload marker. The child builds its own attach frame and adds the parent
    /// element's world point, converted into that frame, to its position
    /// (docs/child-own-attach-frame-static-read-implement-2d89-w52-20261228.json).
    pub parent_attach_frame: bool,

    // sec2 0x46 ParentVelocityConfig: one float, the multiplier on the parent's total
    // velocity copied into the child's velocity transform (research/xim
    // ParticleInitializers.kt ParentVelocityConfig; apply is a no-op without a parent).
    pub parent_velocity: Option<f32>,

    // sec2 0x44 ChildGeneratorSetup: [expectZero32, child generator DAT id] — the sibling
    // generator chunk emitted as a child of each particle of this one (research/xim
    // ParticleInitializers.kt ChildGeneratorSetup; the sec2 0x53 block is the same shape).
    pub child_generator: Option<[u8; 4]>,
    pub immediate_generators: [Option<[u8; 4]>; MAX_IMMEDIATE_GENERATORS],

    // sec2 0x6A — the third block of the child-generator family (see SEC2_OPCODE_CHILD_GENERATOR_3):
    // a per-particle child like `child_generator`.
    pub child_generator_3: Option<[u8; 4]>,

    // sec4 0x01 EmitChildHandler: [expectZero32, child generator DAT id], one block per child.
    // Each particle's expiry emits every listed sibling once, in authored order
    // (docs/effects-expiry-child-list-observations-20261222.json).
    pub emit_child_ids: [Option<[u8; 4]>; MAX_EXPIRY_CHILDREN],

    // sec3 0x25 ChildGeneratorBasicUpdater: per frame the sec2 child generator emits with the
    // parent particle's position only (research/xim ParticleUpdaters.kt
    // ChildGeneratorBasicUpdater).
    pub child_emit_basic: bool,
    // sec3 0x33 ChildGeneratorUpdater at BillBoardType.None: per-frame emission with the parent
    // particle's full transform.
    pub child_emit_full: bool,
    // sec3 0x46 — the same updater at BillBoardType.XYZ (research/xim ParticleUpdaters.kt
    // ChildGeneratorUpdater).
    pub child_emit_billboard: bool,

    // sec2 0x40 OscillationAccelerationSetup (Z): [acceleration, accelerationVariance]; the
    // particle's Z oscillation acceleration is acceleration + variance × one [−1, 1) draw
    // (research/xim ParticleInitializers.kt OscillationAccelerationSetup — RandHelper rand()
    // in [−1, 1)).
    pub oscillation_accel_z: Option<[f32; 2]>,
    // sec2 0x3E OscillationAccelerationSetup (X): the X-axis twin of 0x40
    // (research/xim ParticleInitializers.kt OscillationAccelerationSetup).
    pub oscillation_accel_x: Option<[f32; 2]>,
    // sec2 0x3F OscillationAccelerationSetup (Y): the Y-axis twin of 0x40 (research/xim
    // ParticleInitializers.kt OscillationAccelerationSetup). Present in 30 shipped generators.
    pub oscillation_accel_y: Option<[f32; 2]>,

    // sec3 0x29 oscillation applier (X): [frequency, phase, unread]. Each update adds
    // sin(age × frequency / 60 + phase) × the 0x3E amplitude × frames
    // (docs/reference-citation-effects-particle-contracts.json native_contracts.per_frame_ops).
    // The 0x3E amplitude never moves a particle without it.
    pub oscillation_applier_x: Option<[f32; 3]>,
    // sec3 0x2B oscillation applier (Z): the Z-axis twin of 0x29, for the 0x40 amplitude.
    pub oscillation_applier_z: Option<[f32; 3]>,
    // sec3 0x2A oscillation applier (Y): the Y-axis twin of 0x29, for the 0x3F amplitude.
    pub oscillation_applier_y: Option<[f32; 3]>,

    // sec2 0x0B RotationVelocitySetup: radians per 60 Hz frame, stored on the element
    // (CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x0B). It only turns the particle when the
    // sec3 0x05 RotationUpdater integrates it (CYyGenerator.cpp CYyGenerator::ElemIdle case 0x05;
    // research/xim ParticleGeneratorParser.kt sec3Handler RotationUpdater), so read [`Self::spin`].
    pub rotation_velocity: Option<[f32; 3]>,

    // sec2 0x0C VelocityVarianceSetup (rotation): per-particle uniform [-v, v] draw added to each
    // axis of the 0x0B spin rate (research/xim ParticleInitializers.kt — the allocationOffset
    // binds it to the rotation transform; CYyGenerator.cpp CYyGenerator::ElemGenerate shares one
    // frand-add body across 0x03/0x0C/0x13).
    pub rotation_velocity_variance: Option<[f32; 3]>,
    pub rotation_updater: bool,

    // sec2 0x12 ScaleVelocitySetup: scale units per 60 Hz frame on each axis. Retail's
    // ElemGenerate shares the 0x0B/0x12 case (a 12-byte memcpy into the scale transform's
    // velocity at the allocation offset); only the sec3 0x08 ScaleUpdater integrates it
    // (research/xim ParticleUpdaters.kt — scale += velocity × elapsedFrames), so read
    // [`Self::scale_rate`].
    pub scale_velocity: Option<[f32; 3]>,
    pub scale_updater: bool,

    // sec2 0x13 VelocityVarianceSetup (scale): a per-particle uniform [-v, v] draw added to
    // each axis of the 0x12 scale velocity (research/xim ParticleInitializers.kt
    // VelocityVarianceSetup — the allocationOffset binds it to the scale transform; retail's
    // shared 0x03/0x0C/0x13 case adds frand(bounds) to the transform's velocity).
    pub scale_velocity_variance: Option<[f32; 3]>,

    // Section 4 (body[0x7C]) opcode 0x05, CYyGenerator.cpp CYyGenerator::ElemDie case 5 — an expiring
    // element gets its life reset instead of dying, keeping its position, rotation and UV state.
    // Every idle Home Point layer authors it; without it the crystal would snap back to its
    // spawn rotation every 120 frames.
    pub relife_on_expiry: bool,

    /// The element draws through the specular class (`selects_specular_element_class`),
    /// which reads the sec2 0x55 record in [`Self::specular`].
    pub specular_element: bool,
    /// The setup dword's 0x00800000: every element captures the generator frame at emission and
    /// draws with it for its whole life.
    pub birth_frame: bool,
    pub specular: Option<SpecularParams>,
    /// A mesh, weighted-mesh or ring element whose setup selects the distortion-model element
    /// class ([`RENDER_STATE_DISTORTION_MODEL`]). Its linked mesh is a refraction footprint
    /// rather than a visible surface: drawn as an ordinary translucent mesh it becomes a flat
    /// grey polygon (Heat Wave's `ka01` over the untextured `dryw` mesh).
    pub distortion_model: bool,
    /// A static-mesh element whose setup selects the projected element class
    /// ([`RENDER_STATE_ZONE_PROJECTED`]). The element is not drawn in place: the reference
    /// renders it into an offscreen target and adds that target to the zone geometry under it.
    pub zone_projected: bool,
    /// The sec2 0x42 marker, which has no payload: each element is born on the zone surface under
    /// its birth position
    /// (docs/final-exam-attach-height-static-read-implement-d433-w334-20261228.json).
    pub ground_snap: bool,
    /// The sec2 0x43 word of a projected element. Read it through [`Self::ground_blend`].
    pub ground_blend_word: Option<u16>,
    /// The element alpha that the 0x1E word fixes.
    pub fixed_blend_alpha: Option<u8>,
    /// The position of the chunk among the generators of its file. The asset loader sets it.
    pub chunk_rank: u32,
    // sec2 0x5A KeyFrameValueSetup (specular rotation.y): a keyframe track on the specular
    // element's rotation y (research/xim ParticleGeneratorParser.kt — 0x59/0x5A/0x5B are the
    // Specular Rotation x/y/z KeyFrameValueSetup; retail's keyframe pre-load pass references
    // the same blocks as Keyframe resources). Parsed but not applied: the engine does not
    // model the specular element's rotation (the 0x55 record is kept for reconstruction
    // inputs only).
    pub specular_rot_y_track: Option<[u8; 4]>,
    // sec2 0x82 CameraShakeSetup: [track slot, keyframe track id, sampler mode u32, other
    // scale f32, relation flags u32] — the keyframe DAT id the section-3 0x5F updater samples
    // at the particle's progress (research/xim ParticleInitializers.kt CameraShakeSetup). The
    // 0x5F element feeds both gamepad vibration and camera shake from it
    // (kuluu-render-world/src/rumble.rs update_rumble_system).
    pub rumble_track: Option<[u8; 4]>,
    // The last two sec2 0x82 words: the rule that picks the sampled track's base value.
    pub rumble_scale: Option<RumbleScale>,
    // sec3 0x5F CameraShakeUpdater: near, far, and — only in the 4-word form — shakeFactor
    // (research/xim ParticleUpdaters.kt CameraShakeUpdater — the opCodeSize == 4 branch).
    // Rumble intensity falloff by camera-to-particle distance: full inside `near`, zero
    // beyond `far` (kuluu-render-world/src/rumble.rs update_rumble_system).
    pub rumble_falloff: Option<[f32; 3]>,
    /// sec3 0x60: each frame the element adds its colour to the additive screen colour.
    pub screen_flash: Option<ScreenFlash>,

    // sec3 0x2E DrawDistanceUpdater: [near, far, kill-flag u32] — per frame the element's alpha
    // multiplier fades linearly from full at `near` to zero at `far` by camera-to-particle
    // distance (docs/port-water-draw-observations-20261129.json, observations.distance_fade).
    pub draw_distance_near: Option<f32>,
    pub draw_distance_far: Option<f32>,
    /// Bit 0 of the 0x2E flag word: an element with a finite life ends once it is beyond `far`
    /// (docs/distance-fade-kill-flag-static-research-20261203.md, finding 3).
    pub draw_distance_kill: bool,

    /// sec3 0x48: a second distance fade, over the same distance as 0x2E.
    pub draw_distance_band: Option<DrawDistanceBand>,

    /// sec3 0x6E: a weighted mesh moves from pose 1 to pose 0 as the band over the 0x2E distance
    /// rises, and back as it falls (docs/riverne-warp-morph-sky-implement-1462-w86-20261223.json).
    pub weight_distance_band: Option<DrawDistanceBand>,

    // sec2 0x32 HazeOffsetInitializer: two floats, of which xim applies only the second,
    // as particle.hazeOffset.x — a draw-time x translate the haze/distortion shader pass
    // offsets the previous-frame transform by (research/xim ParticleInitializers.kt
    // HazeOffsetInitializer; GLDrawer.kt previousFrameTransform). Unused on the mesh-particle
    // path; a 0x22 Distortion generator carries it as DistortionGeneratorDef::haze_offset,
    // which kuluu-render-gfx/src/distortion_pass.rs applies. The sec3 0x24 ProgressValueUpdater
    // that animates the same value over life is not applied.
    pub haze_offset: Option<f32>,

    /// sec2 0x3A: the radii, colours and segment count of a ring mesh (link kind 0x24).
    pub ring: Option<RingSetup>,

    /// sec2 0x90, no payload: when the element is created its colour is multiplied by the zone
    /// weather's entity light (`ffxi_dat::weather::EnvironmentLight::term`)
    /// (docs/particle-environment-light-op90-observations-20261129.json).
    pub environment_lit: bool,

    /// sec3 0x69 on the slot where sec2 0x91 saved the element's colour: each update sets the
    /// element's red, green and blue to the saved colour times the entity light of that moment,
    /// and leaves alpha alone. All 8421 shipped generators with either block have both
    /// (docs/particle-relight-op69-static-read-implement-084c-w678-20261226.json).
    pub environment_relit: bool,

    // sec2 0x47 ParentRotateConfig: a no-payload marker — the child particle copies its
    // parent's rotation (research/xim ParticleInitializers.kt ParentRotateConfig; apply is
    // a no-op without a parent).
    pub parent_rotate: bool,

    // sec2 0x48 ParentColorConfig: a no-payload marker — the child particle copies its
    // parent's color (research/xim ParticleInitializers.kt ParentColorConfig; apply is a
    // no-op without a parent).
    pub parent_color: bool,

    // sec2 0x49 ParentScaleConfig: a no-payload marker — the child particle copies its
    // parent's scale (research/xim ParticleInitializers.kt ParentScaleConfig; apply is a
    // no-op without a parent).
    pub parent_scale: bool,

    // sec2 0x69 KeyFrameValueSetup (velocity dampener): the 0x27/0x28/0x29 track shape
    // bound to the element's velocity dampener, sampled per frame by the sec3 0x44
    // applier and overriding the 0x2C base factor (research/xim
    // ParticleGeneratorParser.kt sec2Handler 0x69; retail's keyframe pre-load pass
    // references the same blocks as Keyframe resources).
    pub velocity_dampener_track: Option<[u8; 4]>,
    /// Interpolation for the velocity dampener track.
    pub velocity_dampener_curve: KeyFrameCurve,
    // sec3 0x44 ProgressValueUpdater (dampening factor): no payload — arms the per-frame
    // sampling of the sec2 0x69 track into VelocityDampener's factor (research/xim
    // ParticleGeneratorParser.kt sec3Handler).
    pub dampening_factor_applier: bool,
    // sec3 0x2C VelocityDampener: [dampen, unk] — velocity ×= dampeningFactor^dt, the
    // factor coming from the sec2 0x69 track when present, else dampen (research/xim
    // ParticleUpdaters.kt VelocityDampener).
    pub velocity_dampener: Option<[f32; 2]>,
    // sec3 0x26 VelocityRotator: three floats, the rotateAmount added to the velocity
    // rotation × (0.5 × dt) per frame (research/xim ParticleUpdaters.kt VelocityRotator —
    // the actor-space axis swap and the 0.5 factor are kept as named consts in
    // particle_sim.rs, flagged for retail verification).
    pub velocity_rotator: Option<[f32; 3]>,
    // sec3 0x2F VelocityRotationUpdater: no payload — collapses all velocity into +x and
    // copies the particle rotation into the velocity rotation (research/xim
    // ParticleUpdaters.kt VelocityRotationUpdater).
    pub velocity_rotation_updater: bool,
    /// sec3 0x50, no payload: each frame, when the generator's owner is a weather, the
    /// element alpha is multiplied by that weather's transition weight. Otherwise it does
    /// nothing (docs/weather-generator-transition-observations-20261129.json).
    pub weather_weighted: bool,
    // sec2 0x31 RandomVelocitySetup: one float bound. FFXiMain.dll reference-november handler
    // 0x100517f4 draws one value in [-bound, bound) and writes it to all three components of
    // the velocity at the block's allocation slot. The slot selects which transform's
    // velocity: position, rotation or scale, as for 0x02/0x0B/0x12. A position target replaces
    // the base-plus-variance velocity; the relative-velocity portion is a separate transform
    // and survives.
    pub random_velocity: Option<RandomVelocity>,

    /// sec2 0x4E / 0x4F: each new element is offset by one point of a point list
    /// (docs/point-list-spawn-observations-20261222.json).
    pub point_spawn: Option<PointSpawn>,

    // sec2 0x53 ChildGeneratorSetup: [expectZero32, child generator DAT id] — xim maps
    // both 0x44 and 0x53 to the same class (research/xim ParticleGeneratorParser.kt
    // sec2Handler); a second slot so a generator carrying both keeps both ids.
    pub child_generator_2: Option<[u8; 4]>,

    // sec2 0x5B KeyFrameValueSetup (specular rotation.z): the 0x27/0x28/0x29 track shape
    // bound to the specular element's rotation z (research/xim ParticleGeneratorParser.kt
    // — 0x59/0x5A/0x5B are the Specular Rotation x/y/z KeyFrameValueSetup). Parsed but
    // not applied: the engine does not model the specular element's rotation.
    pub specular_rot_z_track: Option<[u8; 4]>,

    // sec2 0x5F KeyFrameValueSetup (specular color.a): the 0x27/0x28/0x29 track shape
    // bound to the specular element's color alpha (research/xim
    // ParticleGeneratorParser.kt — 0x5C..0x5F are the Specular Color r/g/b/a
    // KeyFrameValueSetup). Parsed but not applied: the engine does not model the
    // specular element's color.
    pub specular_color_a_track: Option<[u8; 4]>,

    // sec2 0x79: a no-payload marker — the child element adds its parent's rotation to its own
    // (docs/particle-child-parent-copy-track-seed-contracts-20261220.md, "Parent-copy ops").
    pub parent_rotate_add: bool,

    // sec2 0x7A: a no-payload marker — the child element adds its parent's scale to its own
    // (same source).
    pub parent_scale_add: bool,

    // sec2 0x98: a no-payload marker — the child element takes its parent's remaining and full
    // life, so it dies with the parent, and its parent's x oscillation amplitude and heading
    // (same source). No shipped 0x99 or 0x9A exists.
    pub parent_life: bool,

    // Op 0x01 bit 29: an expiring element stays while its child elements live (same source,
    // "Parent death").
    pub linger_for_children: bool,

    // sec2 0x56 BatchingSetup: one expectZero32 word — xim's apply sets the particle's
    // batched flag, which skips movement-orientation (research/xim ParticleInitializers.kt
    // BatchingSetup; Particle.kt applyMovementOrientation). Kept separate from `batched`:
    // retail's generator walk has no 0x56 case (research/XIClient CYyGenerator.cpp), so the
    // block does not arm the GEN_FLAG_BATCHED flag's CheckFlag29 behavior — parsed only.
    pub batching_setup: bool,

    // sec2 0x4A ParentTexCoordConfig: a no-payload marker — a child particle copies the
    // parent's tex-coord translate (research/xim ParticleInitializers.kt
    // ParentTexCoordConfig). Parsed but not applied: the child path does not copy the
    // parent's tex-coord translate.
    pub parent_tex_coord: bool,

    // The optional progress track and point list bound by section two, opcode 0x54.
    pub point_list_updater: bool,
    pub point_list_position: Option<([u8; 4], [u8; 4])>,

    // sec2 0x51 KeyFrameValueSetup (velocity.y): the 0x27/0x28/0x29 track shape bound to
    // the element's velocity y (research/xim ParticleGeneratorParser.kt sec2Handler —
    // 0x50/0x51/0x52 are the Velocity x/y/z KeyFrameValueSetup). Parsed but not applied:
    // the engine does not model a per-frame velocity track.
    pub velocity_y_track: Option<[u8; 4]>,

    // sec2 0x59 KeyFrameValueSetup (specular rot.x): the 0x27/0x28/0x29 track shape bound
    // to the specular element's rotation x (research/xim ParticleGeneratorParser.kt —
    // 0x59/0x5A/0x5B are the Specular Rotation x/y/z KeyFrameValueSetup). Parsed but not
    // applied: the engine does not model the specular element's rotation.
    pub specular_rot_x_track: Option<[u8; 4]>,

    // sec2 0x5D KeyFrameValueSetup (specular color.g): the 0x27/0x28/0x29 track shape
    // bound to the specular element's color green (research/xim
    // ParticleGeneratorParser.kt — 0x5C..0x5F are the Specular Color r/g/b/a
    // KeyFrameValueSetup). Parsed but not applied: the engine does not model the
    // specular element's color.
    pub specular_color_g_track: Option<[u8; 4]>,
}

// sec2 0x55 SpecularParams (research/xim ParticleInitializers.kt SpecularParamsInitializer): a
// non-unit vector, the DatId of a 0x20 the element does not otherwise draw with (the Home Point
// crystal names `nami`), a zeroed in-memory pointer, two floats xim found no visible effect for
// (10.0 and 30.0 corpus-wide), an RGBA colour and a flags word. Only the texture link is understood.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpecularParams {
    pub vector: [f32; 3],
    pub texture: Option<[u8; 4]>,
    pub unknown_a: f32,
    pub unknown_b: f32,
    /// Red, green, blue and alpha, in the byte order of the 0x16 colour.
    pub color_rgba: [u8; 4],
    pub flags: u32,
}

/// The ring mesh that a sec2 0x3A block sets up for a generator linked to kind 0x24.
///
/// The ring is concentric strips in the element's xy plane. Strip `r` joins `radii[r]` and
/// `radii[r + 1]`, and each radius carries one RGBA colour (byte 0 is red).
/// Observed in the reference draw log of the Blizzaga ring eis3/ge34
/// (docs/distortion-ring-ge34-contract-implement-6f5f-w49-20261214.json).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingSetup {
    pub radii: [f32; 4],
    pub colors: [[u8; 4]; 4],
    pub segments: i8,
    /// The number of radii in use, 2 to 4.
    pub radius_count: u8,
}

impl RingSetup {
    const PAYLOAD_LEN: usize = 34;
    const MAX_RADII: u8 = 4;

    fn parse(p: &[u8]) -> Self {
        let mut radii = [0.0; 4];
        let mut colors = [[0; 4]; 4];
        for i in 0..4 {
            radii[i] = f32_le(p, i * 4);
            colors[i].copy_from_slice(&p[16 + i * 4..20 + i * 4]);
        }
        Self {
            radii,
            colors,
            segments: p[32] as i8,
            radius_count: p[33].saturating_add(2).min(Self::MAX_RADII),
        }
    }
}

// research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::Idle case 0x0A —
/// The emission period and per-emission count that a section-1 0x04 rate sample sets.
///
/// `rate` is the keyframe value in particles per second at 60 frames per second. A positive
/// rate gives `(frames_per_emission, particles_per_emission)`: the header's period field
/// becomes `trunc(60 / rate)`, capped at 0x7FFF, so the period is that plus one frame, and the
/// header's 9-bit count becomes `trunc(rate / 60)`. A rate of zero or less (or NaN) gives
/// `None`: the generator's emission countdown is parked at 32767 frames, so it emits nothing
/// until a later sample is positive. Observed in the FFXiMain.dll reference-november Setup
/// handler 0x10049a10, which also clamps the running countdown down to the new period field.
pub fn emission_from_rate(rate: f32) -> Option<(f32, u32)> {
    const FRAMES_PER_SECOND: f32 = 60.0;
    const MAX_PERIOD_FIELD: f32 = 0x7FFF as f32;
    if rate.is_nan() || rate <= 0.0 {
        return None;
    }
    let period_field = (FRAMES_PER_SECOND / rate).trunc().min(MAX_PERIOD_FIELD);
    let count = ((rate / FRAMES_PER_SECOND).trunc() as u32) & PARTICLE_COUNT_MASK;
    Some((period_field + 1.0, count))
}

/// The emission rate that the Setup opcode 0x17 track gives at `day_fraction`, for particle and
/// sound generators alike. `named` is the track the record names and `track` is that track after
/// lookup; a missing track is a rate of zero. `None` when there is no record, or for an
/// `untimed` generator (life 0 or continuous), which never reads its wait
/// (docs/generator-setup-0x17-clock-rate-reference-implement-084c-w511-20261225.json).
pub fn clock_emission_rate(
    named: Option<[u8; 4]>,
    untimed: bool,
    track: Option<&KeyFrameTrack>,
    day_fraction: f32,
) -> Option<f32> {
    if named.is_none() || untimed {
        return None;
    }
    Some(track.map_or(0.0, |track| track.sample(day_fraction)))
}

/// The emission timing that a rate track drives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmissionTiming {
    pub frames_per_emission: f32,
    pub particles_per_emission: u32,
    /// The frames until the next emission, with its random part.
    pub wait_frames: f32,
}

impl EmissionTiming {
    /// Applies one update's rate, in emissions per second (see [`emission_from_rate`]). A
    /// positive rate pulls a longer wait down to the period. Any other rate parks the wait.
    /// Returns whether the rate lets the generator emit.
    pub fn set_rate(&mut self, rate: f32) -> bool {
        const PARKED_WAIT_FRAMES: f32 = 32767.0;
        let Some((frames_per_emission, particles_per_emission)) = emission_from_rate(rate) else {
            self.wait_frames = PARKED_WAIT_FRAMES;
            return false;
        };
        self.frames_per_emission = frames_per_emission;
        self.particles_per_emission = particles_per_emission;
        self.wait_frames = self.wait_frames.min(frames_per_emission);
        true
    }
}

// each frame the camera-eye distance to the generator is tested against `fpos[1]` (0 defers to
// XiZone::GetDrawDistance) and `fpos[2]`; out of range, the rest of the generator's update
// script (its emission among it) is skipped for the frame, and with `pos[3] & 1` the generator
// unlinks for good.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmitCull {
    pub max_distance: f32,
    pub min_distance: f32,
    pub unlink_out_of_range: bool,
}

// Per-update follow: the section-1 0x11 payload word. Bit 0 blends the frame's translation toward
// the freshly built attach matrix on every generator update, bit 1 its rotation, at
// `factor / 255` per update (255 snaps).
const ASSOCIATION_FOLLOW_POSITION_BIT: u32 = 0x1;
const ASSOCIATION_FOLLOW_FACING_BIT: u32 = 0x2;
const ASSOCIATION_FOLLOW_RATE_SHIFT: u32 = 2;
pub const ASSOCIATION_FOLLOW_RATE_SNAP: u32 = 0xFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AssociationFollow {
    pub follow_position: bool,
    pub follow_facing: bool,
    pub factor: u32,
}

impl AssociationFollow {
    /// The fraction of the way the frame moves toward the rebuilt attach matrix per update.
    pub fn rate(&self) -> f32 {
        self.factor as f32 / ASSOCIATION_FOLLOW_RATE_SNAP as f32
    }
}

/// The sec3 0x48 updater: the element is invisible below `start`, fades in up to `full`, stays
/// until `full_end`, and fades out up to `end`
/// (docs/actor-prop-lantern-paired-observations-implement-1462-w27-20261222.json).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawDistanceBand {
    pub start: f32,
    pub full: f32,
    pub full_end: f32,
    pub end: f32,
}

impl DrawDistanceBand {
    /// The four leading floats of a sec3 0x48 or 0x6E payload.
    pub(crate) fn read(body: &[u8], payload: usize) -> Self {
        Self {
            start: f32_le(body, payload),
            full: f32_le(body, payload + 4),
            full_end: f32_le(body, payload + 8),
            end: f32_le(body, payload + 12),
        }
    }

    pub fn alpha(&self, distance: f32) -> f32 {
        if distance < self.start || distance >= self.end {
            0.0
        } else if distance < self.full {
            (distance - self.start) / (self.full - self.start)
        } else if distance <= self.full_end {
            1.0
        } else {
            1.0 - (distance - self.full_end) / (self.end - self.full_end)
        }
    }
}

impl EmitCull {
    pub fn out_of_range(&self, distance: f32, zone_draw_distance: f32) -> bool {
        let max = if self.max_distance == 0.0 {
            zone_draw_distance
        } else {
            self.max_distance
        };
        distance > max || distance < self.min_distance
    }
}

/// The sec1 0x15 updater: a box around the generator. The generator emits only while a corner of
/// the box is on the screen
/// (docs/particle-emission-view-box-static-read-implement-084c-w661-20261226.json).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmitViewBox {
    pub half_extent: [f32; 3],
    /// Every corner must also lie between the near and the far plane.
    pub whole_depth: bool,
}

const SEC1_OPCODE_EMIT_CULL: u8 = 0x0A;
const SEC1_OPCODE_EMIT_VIEW_BOX: u8 = 0x15;
/// The opcode word, two link words that no shipped record sets, the three half extents and the
/// flags.
const EMIT_VIEW_BOX_WORDS: usize = 7;
const SEC1_OPCODE_ASSOCIATION: u8 = 0x11;
const SEC1_OPCODE_EMISSION_RATE: u8 = 0x04;
/// The opcode word, the leading zero and the keyframe id; shorter 0x04 blocks name no track.
const EMISSION_RATE_MIN_WORDS: usize = 3;
const SEC1_OPCODE_CLOCK_EMISSION_RATE: u8 = 0x17;
/// The opcode word, the leading zero, the keyframe id and the curve selector.
const CLOCK_EMISSION_RATE_MIN_WORDS: usize = 4;
const SEC1_OPCODE_VELOCITY_X_TRACK: u8 = 0x12;
const SEC1_OPCODE_VELOCITY_Z_TRACK: u8 = 0x14;
/// The opcode word, the track slot, the keyframe id and the curve selector.
const VELOCITY_TRACK_MIN_WORDS: usize = 4;
// docs/item-use-rate-track-observations.json rate_record: the full 0x04 record is 20 bytes, with
// a track-slot word, the track name, a selector byte and an authored initial value.
const SEC1_RATE_TRACK_RECORD_LEN: usize = 20;
const SEC2_OPCODE_VELOCITY_VARIANCE: u8 = 0x03;
const SEC2_OPCODE_ROTATION_VARIANCE: u8 = 0x0A;
const SEC2_OPCODE_ROTATION_VEL_VARIANCE: u8 = 0x0C;
const SEC2_OPCODE_SCALE_VARIANCE: u8 = 0x10;
const SEC2_OPCODE_SINGLE_SCALE_VARIANCE: u8 = 0x11;
const SEC2_OPCODE_SCALE_VELOCITY: u8 = 0x12;
const SEC2_OPCODE_SCALE_VEL_VARIANCE: u8 = 0x13;
const SEC2_OPCODE_COLOR_VARIANCE: u8 = 0x17;
const SEC2_OPCODE_BRIGHTNESS_VARIANCE: u8 = 0x18;
const SEC2_OPCODE_COLOR_TRANSFORM_SETUP: u8 = 0x19;
// research/xim ParticleGeneratorParser.kt sec2Handler — ColorTransformVariance.
const SEC2_OPCODE_COLOR_TRANSFORM_VARIANCE: u8 = 0x1A;
const SEC2_OPCODE_SPRITE_SHEET_INIT: u8 = 0x1D;
const SEC2_OPCODE_SPHERICAL_VARIANCE_FULL: u8 = 0x1F;
// research/xim ParticleGeneratorParser.kt sec2Handler — KeyFrameValueSetup bound to the
// element's position channels, read back by the section-3 ProgressValueUpdater 0x0F..0x11.
pub(crate) const SEC2_OPCODE_POSITION_X_TRACK: u8 = 0x21;
pub(crate) const SEC2_OPCODE_POSITION_Z_TRACK: u8 = 0x23;
// The same setup for a track on the Vana'diel day fraction, read back by section-3 0x6B..0x6D
// (docs/particle-child-parent-copy-track-seed-contracts-20261220.md, "Creation-time track
// seeding").
const SEC2_OPCODE_POSITION_X_DAY_TRACK: u8 = 0x95;
const SEC2_OPCODE_POSITION_Z_DAY_TRACK: u8 = 0x97;
const SEC2_OPCODE_ROTATION_X_TRACK: u8 = 0x24;
const SEC2_OPCODE_ROTATION_Z_TRACK: u8 = 0x26;
const SEC2_OPCODE_SCALE_Z_TRACK: u8 = 0x29;
const SEC2_OPCODE_COLOR_R_TRACK: u8 = 0x2A;
const SEC2_OPCODE_COLOR_G_TRACK: u8 = 0x2B;
const SEC2_OPCODE_COLOR_B_TRACK: u8 = 0x2C;
const SEC2_OPCODE_HAZE_OFFSET: u8 = 0x32;
const SEC2_OPCODE_RING_SETUP: u8 = 0x3A;
const SEC2_OPCODE_ENVIRONMENT_LIGHT: u8 = 0x90;
// sec2 0x91 saves the element's colour as it stands for sec3 0x69 and does not light it. Every
// shipped record carries one word, 0, which the reference does not read. The Attohwa Chasm dark
// smoke `effe/dark/bm*` authors colour 0x46464600 with this pair, and the reference drew it with
// TEXTUREFACTOR 0x615f57 at Vana 11:53: 0x46 times the zone's fine term (1.393, 1.369, 1.248),
// truncated per channel
// (docs/world-render-attohwa-pit-revsubtract-layer-implement-e757-w14-20261219.json,
// darkening_layer).
const SEC2_OPCODE_SAVE_COLOR: u8 = 0x91;
// research/xim ParticleGeneratorParser.kt sec2Handler — Weight Mesh[0..4] KeyFrameValueSetup,
// read back by the section-3 ProgressValueUpdater 0x1E..0x22.
const SEC2_OPCODE_WEIGHTED_MESH_WEIGHT_FIRST: u8 = 0x33;
const SEC2_OPCODE_WEIGHTED_MESH_WEIGHT_LAST: u8 = 0x37;
// research/xim ParticleGeneratorParser.kt sec2Handler — RandomVelocitySetup.
const SEC2_OPCODE_RANDOM_VELOCITY: u8 = 0x31;
const SEC2_OPCODE_INCREMENTAL_ROTATION: u8 = 0x3B;
const SEC2_OPCODE_OSCILLATION_SETUP: u8 = 0x3D;
const SEC2_OPCODE_OSCILLATION_ACCEL_X: u8 = 0x3E;
const SEC2_OPCODE_OSCILLATION_ACCEL_Y: u8 = 0x3F;
const SEC2_OPCODE_OSCILLATION_ACCEL_Z: u8 = 0x40;
const SEC2_OPCODE_RELATIVE_VEL_VARIANCE: u8 = 0x41;
// Emits its named generator at once. Unverified: count the elements of a linked sparkle in the
// reference on the frame its parent emits.
const SEC2_OPCODE_IMMEDIATE_GENERATOR: u8 = 0x3C;
const SEC2_OPCODE_CHILD_GENERATOR: u8 = 0x44;
const SEC2_OPCODE_PARENT_POSITION_COPY: u8 = 0x45;
const SEC2_OPCODE_PARENT_VELOCITY: u8 = 0x46;
const SEC2_OPCODE_PARENT_ROTATE: u8 = 0x47;
const SEC2_OPCODE_PARENT_COLOR: u8 = 0x48;
const SEC2_OPCODE_PARENT_SCALE: u8 = 0x49;
const SEC2_OPCODE_PARENT_TEX_COORD: u8 = 0x4A;
const SEC2_OPCODE_POINT_SPAWN_RANDOM: u8 = 0x4E;
const SEC2_OPCODE_POINT_SPAWN_COUNTED: u8 = 0x4F;
const SEC2_OPCODE_VELOCITY_Y_TRACK: u8 = 0x51;
const SEC2_OPCODE_CHILD_GENERATOR_2: u8 = 0x53;
const SEC2_OPCODE_POINT_LIST_POSITION: u8 = 0x54;
const SEC2_OPCODE_BATCHING_SETUP: u8 = 0x56;
const SEC2_OPCODE_SPECULAR_ROT_X_TRACK: u8 = 0x59;
const SEC2_OPCODE_SPECULAR_ROT_Y_TRACK: u8 = 0x5A;
const SEC2_OPCODE_SPECULAR_ROT_Z_TRACK: u8 = 0x5B;
const SEC2_OPCODE_SPECULAR_COLOR_G_TRACK: u8 = 0x5D;
const SEC2_OPCODE_SPECULAR_COLOR_A_TRACK: u8 = 0x5F;
const SEC2_OPCODE_REVERSE_DISPLACEMENT: u8 = 0x67;
const SEC2_OPCODE_VELOCITY_DAMPENER_TRACK: u8 = 0x69;
const SEC2_OPCODE_CHILD_GENERATOR_3: u8 = 0x6A;
const SEC2_OPCODE_PROJECTION_BIAS: u8 = 0x72;
const SEC2_OPCODE_PARENT_ROTATE_ADD: u8 = 0x79;
const SEC2_OPCODE_PARENT_SCALE_ADD: u8 = 0x7A;
const SEC2_OPCODE_PARENT_LIFE: u8 = 0x98;
const SEC2_OPCODE_PARENT_ATTACH_FRAME: u8 = 0x9B;
const SEC2_OPCODE_CAMERA_SHAKE_SETUP: u8 = 0x82;
const SEC2_OPCODE_FOOT_MARK: u8 = 0x8E;
const SEC3_OPCODE_POSITION: u8 = 0x02;
const SEC3_OPCODE_ROTATION_UPDATER: u8 = 0x05;
const SEC3_OPCODE_SCALE_UPDATER: u8 = 0x08;
const SEC3_OPCODE_COLOR_TRANSFORM_APPLIER: u8 = 0x0B;
const SEC3_OPCODE_COLOR_TRANSFORM_MODIFIER: u8 = 0x0C;
const SEC3_OPCODE_RELIGHT_COLOR: u8 = 0x69;
const SEC3_OPCODE_SPRITE_SHEET_FRAME: u8 = 0x0D;
const SEC3_OPCODE_NO_OP: u8 = 0x0E;
const SEC3_OPCODE_VELOCITY_ACCELERATOR_UNGATED_FIRST: u8 = 0x06;
const SEC3_OPCODE_VELOCITY_ACCELERATOR_UNGATED_LAST: u8 = 0x09;
const SEC3_OPCODE_ROTATION_PROGRESS_FIRST: u8 = 0x12;
const SEC3_OPCODE_ROTATION_PROGRESS_LAST: u8 = 0x14;
const SEC3_OPCODE_SCALE_PROGRESS_FIRST: u8 = 0x15;
const SEC3_OPCODE_SCALE_PROGRESS_LAST: u8 = 0x17;
const SEC3_OPCODE_COLOR_RGB_PROGRESS_FIRST: u8 = 0x18;
const SEC3_OPCODE_COLOR_RGB_PROGRESS_LAST: u8 = 0x1A;
const SEC3_OPCODE_ALPHA_UPDATER: u8 = 0x1B;
// Texture-offset updaters: they arm the sec2 0x2E/0x2F tracks (see `uv_tracks`).
const SEC3_OPCODE_UV_U_PROGRESS: u8 = 0x1C;
const SEC3_OPCODE_UV_V_PROGRESS: u8 = 0x1D;
const SEC2_OPCODE_UV_U_TRACK: u8 = 0x2E;
const SEC2_OPCODE_UV_V_TRACK: u8 = 0x2F;
// research/xim ParticleGeneratorParser.kt sec3Handler — ProgressValueUpdater position.x/y/z.
pub(crate) const SEC3_OPCODE_POSITION_X_APPLIER: u8 = 0x0F;
const SEC3_OPCODE_POSITION_Y_APPLIER: u8 = 0x10;
pub(crate) const SEC3_OPCODE_POSITION_Z_APPLIER: u8 = 0x11;
const SEC3_OPCODE_POSITION_X_DAY_APPLIER: u8 = 0x6B;
const SEC3_OPCODE_POSITION_Y_DAY_APPLIER: u8 = 0x6C;
const SEC3_OPCODE_POSITION_Z_DAY_APPLIER: u8 = 0x6D;
// research/xim ParticleGeneratorParser.kt sec3Handler — weighted-mesh weight appliers.
const SEC3_OPCODE_WEIGHTED_MESH_WEIGHT_FIRST: u8 = 0x1E;
const SEC3_OPCODE_WEIGHTED_MESH_WEIGHT_LAST: u8 = 0x22;
const SEC3_OPCODE_CHILD_GENERATOR_BASIC: u8 = 0x25;
const SEC3_OPCODE_VELOCITY_ROTATOR: u8 = 0x26;
const SEC3_OPCODE_OSCILLATION_APPLIER_X: u8 = 0x29;
const SEC3_OPCODE_OSCILLATION_APPLIER_Y: u8 = 0x2A;
const SEC3_OPCODE_OSCILLATION_APPLIER_Z: u8 = 0x2B;
const SEC3_OPCODE_VELOCITY_DAMPENER: u8 = 0x2C;
// research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::ElemIdle
// case 0x2E; research/xim ParticleUpdaters.kt DrawDistanceUpdater.
pub const SEC3_OPCODE_DRAW_DISTANCE: u8 = 0x2E;
const DRAW_DISTANCE_KILL_BIT: u32 = 1;
pub const SEC3_OPCODE_DRAW_DISTANCE_BAND: u8 = 0x48;
/// The four distances of 0x48, driving the first two weighted-mesh pose weights instead of alpha.
pub const SEC3_OPCODE_WEIGHT_DISTANCE_BAND: u8 = 0x6E;
const SEC3_OPCODE_VELOCITY_ROTATION_UPDATER: u8 = 0x2F;
pub(crate) const SEC3_OPCODE_WEATHER_WEIGHT: u8 = 0x50;
const SEC3_OPCODE_CHILD_GENERATOR: u8 = 0x33;
const SEC3_OPCODE_POINT_LIST_POSITION: u8 = 0x34;
const SEC3_OPCODE_SPECULAR_ROT_Y_PROGRESS: u8 = 0x36;
const SEC3_OPCODE_SPECULAR_ROT_Z_PROGRESS: u8 = 0x37;
// research/xim ParticleGeneratorParser.kt sec2Handler ("ToD Volume") + sec3Handler
// ClockValueUpdater — the time-of-day volume track on sound generators.
pub const SEC2_OPCODE_TOD_VOLUME_TRACK: u8 = 0x68;
pub const SEC3_OPCODE_TOD_VOLUME_APPLIER: u8 = 0x43;
// The time-of-day scale tracks (see `ParticleGeneratorDef::tod_scale_tracks`).
const SEC2_OPCODE_TOD_SCALE_X_TRACK: u8 = 0x64;
const SEC2_OPCODE_TOD_SCALE_Z_TRACK: u8 = 0x66;
const SEC3_OPCODE_TOD_SCALE_X_APPLIER: u8 = 0x40;
const SEC3_OPCODE_TOD_SCALE_Z_APPLIER: u8 = 0x42;
const SEC3_OPCODE_SPECULAR_COLOR_A_PROGRESS: u8 = 0x3B;
const SEC3_OPCODE_DAMPENING_FACTOR: u8 = 0x44;
// research/xim ParticleUpdaters.kt ChildGeneratorUpdater — the sec3 child-emission updater with
// BillBoardType.XYZ (SEC3_OPCODE_CHILD_GENERATOR is the same updater at BillBoardType.None).
const SEC3_OPCODE_CHILD_GENERATOR_BILLBOARD: u8 = 0x46;
const SEC3_OPCODE_CAMERA_SHAKE_UPDATER: u8 = 0x5F;
const SEC3_OPCODE_SCREEN_FLASH: u8 = 0x60;
const SEC3_OPCODE_ORDER_KEY_ROLL: u8 = 0x59;
const SEC3_OPCODE_ORDER_KEY_SCALE: u8 = 0x5A;
const SEC4_OFFSET: usize = 0x7C;
const SEC4_OPCODE_RELIFE: u8 = 0x05;
const SEC4_OPCODE_EMIT_CHILD: u8 = 0x01;
/// Expiry children one generator can list. The November install lists at most nine.
pub const MAX_EXPIRY_CHILDREN: usize = 10;
/// The most sec2 0x3C blocks one generator of game build 30261102_0 carries.
pub const MAX_IMMEDIATE_GENERATORS: usize = 12;

/// Everything one section walk decodes from a generator chunk body: the field set of
/// [`ParticleGeneratorDef`], which documents each shared field, plus the claim byte and the
/// sound-only values. Each def parser maps its view out of one walk (research/xim
/// ParticleGeneratorParser.kt — one parser per chunk, kind selects consumers).
#[derive(Debug)]
pub(crate) struct GeneratorSections {
    pub(crate) frames_per_emission: f32,
    pub(crate) particles_per_emission: u32,
    pub(crate) emission_variance: f32,
    pub(crate) source_clock: ParticleSourceClock,
    pub(crate) rate_track: Option<ParticleRateTrack>,
    pub(crate) mesh_id: [u8; 4],
    pub(crate) mesh_kind: ParticleMeshKind,
    pub(crate) base_position: [f32; 3],
    pub(crate) max_life_frames: f32,
    pub(crate) life_variance_frames: i16,
    pub(crate) camera_billboard: bool,
    pub(crate) billboard: ParticleBillboard,
    pub(crate) camera_relative: bool,
    pub(crate) follow_camera: bool,
    pub(crate) camera_attached_base: bool,
    pub(crate) element_projection: bool,
    pub(crate) euler_zyx: bool,
    pub(crate) scale_after_rotation: bool,
    pub(crate) movement_streak: bool,
    pub(crate) draw_basis: DrawBasis,
    pub(crate) position_variance: Option<PositionVariance>,
    pub(crate) spherical_full: Option<SphericalPositionVarianceFull>,
    pub(crate) continuous: bool,
    pub(crate) auto_run: bool,
    pub(crate) batched: bool,
    pub(crate) attach_type: AttachType,
    pub(crate) attach_mode: u8,
    pub(crate) attach_eid: u8,
    pub(crate) attach_target_reference: u8,
    pub(crate) attach_position_fit: u8,
    pub(crate) attach_model_fit: u8,
    pub(crate) position_fit_factor: f32,
    pub(crate) model_fit_factor: f32,
    pub(crate) init_scale: [f32; 3],
    pub(crate) single_scale_variance: Option<f32>,
    pub(crate) scale_variance: Option<[f32; 3]>,
    pub(crate) init_color: [f32; 4],
    pub(crate) color_variance: Option<[f32; 4]>,
    pub(crate) brightness_variance: Option<u8>,
    pub(crate) color_transform: Option<[i16; 4]>,
    pub(crate) color_transform_variance: Option<[i16; 4]>,
    pub(crate) color_transform_applier: bool,
    pub(crate) color_transform_modifier: Option<[i16; 4]>,
    pub(crate) init_velocity: [f32; 3],
    pub(crate) velocity_variance: Option<[f32; 3]>,
    pub(crate) relative_velocity: Option<f32>,
    pub(crate) relative_velocity_variance: Option<f32>,
    pub(crate) reverse_displacement: Option<f32>,
    pub(crate) position_updater: bool,
    pub(crate) rotation_variance: Option<[f32; 3]>,
    pub(crate) init_rotation: [f32; 3],
    pub(crate) incremental_rotation: Option<[f32; 3]>,
    pub(crate) blend: ParticleBlend,
    pub(crate) blend_byte: u8,
    pub(crate) ignore_texture_alpha: bool,
    pub(crate) fog_enabled: bool,
    pub(crate) area: AreaResourceId,
    pub(crate) lit: bool,
    pub(crate) draw_priority: DrawPriority,
    pub(crate) sort_offset: f32,
    pub(crate) projection_bias: Option<[f32; 2]>,
    pub(crate) depth_write: bool,
    pub(crate) position_x_track: Option<[u8; 4]>,
    pub(crate) position_y_track: Option<[u8; 4]>,
    pub(crate) position_z_track: Option<[u8; 4]>,
    pub(crate) position_track_curves: [KeyFrameCurve; 3],
    pub(crate) position_track_day: [bool; 3],
    pub(crate) weight_flags: [u32; WEIGHTED_MESH_WEIGHTS],
    pub(crate) weight_updaters: [bool; WEIGHTED_MESH_WEIGHTS],
    pub(crate) weighted_mesh_weight_tracks: [Option<[u8; 4]>; WEIGHTED_MESH_WEIGHTS],
    pub(crate) rotation_tracks: [Option<[u8; 4]>; 3],
    pub(crate) rotation_track_curves: [KeyFrameCurve; 3],
    pub(crate) scale_x_track: Option<[u8; 4]>,
    pub(crate) scale_y_track: Option<[u8; 4]>,
    pub(crate) scale_z_track: Option<[u8; 4]>,
    pub(crate) scale_track_curves: [KeyFrameCurve; 3],
    pub(crate) alpha_track: Option<[u8; 4]>,
    pub(crate) alpha_track_curve: KeyFrameCurve,
    pub(crate) color_r_track: Option<[u8; 4]>,
    pub(crate) color_g_track: Option<[u8; 4]>,
    pub(crate) color_b_track: Option<[u8; 4]>,
    pub(crate) color_track_curves: [KeyFrameCurve; 3],
    pub(crate) day_of_week_color: Option<[[f32; 4]; DAYS_OF_WEEK]>,
    pub(crate) moon_phase_color: Option<[[f32; 4]; MOON_PHASES]>,
    pub(crate) tod_color_tracks: [Option<[u8; 4]>; TOD_COLOR_CHANNELS],
    pub(crate) tod_color_driven: [bool; TOD_COLOR_CHANNELS],
    pub(crate) tod_color_track_curves: [KeyFrameCurve; TOD_COLOR_CHANNELS],
    pub(crate) tod_color_track_repeats: [u16; TOD_COLOR_CHANNELS],
    pub(crate) tod_scale_tracks: [Option<[u8; 4]>; TOD_SCALE_AXES],
    pub(crate) tod_scale_driven: [bool; TOD_SCALE_AXES],
    pub(crate) tod_scale_track_curves: [KeyFrameCurve; TOD_SCALE_AXES],
    pub(crate) tod_scale_track_repeats: [u16; TOD_SCALE_AXES],
    pub(crate) tod_volume_track: Option<[u8; 4]>,
    pub(crate) tod_volume_curve: KeyFrameCurve,
    pub(crate) moon_phase_sprite: bool,
    pub(crate) uv_scroll: [f32; 2],
    pub(crate) uv_tracks: [Option<[u8; 4]>; 2],
    pub(crate) uv_track_curves: [KeyFrameCurve; 2],
    pub(crate) accel: Option<[f32; 3]>,
    pub(crate) rotation_accel: Option<[f32; 3]>,
    pub(crate) scale_accel: Option<[f32; 3]>,
    pub(crate) emit_cull: Option<EmitCull>,
    pub(crate) emit_view_box: Option<EmitViewBox>,
    pub(crate) association: Option<AssociationFollow>,
    pub(crate) emission_rate_track: Option<[u8; 4]>,
    pub(crate) clock_emission_rate_track: Option<[u8; 4]>,
    pub(crate) clock_emission_rate_curve: KeyFrameCurve,
    pub(crate) velocity_tracks: [Option<[u8; 4]>; 3],
    pub(crate) velocity_track_curves: [KeyFrameCurve; 3],
    pub(crate) foot_mark: bool,
    pub(crate) oscillation: bool,
    pub(crate) parent_position_copy: bool,
    pub(crate) parent_attach_frame: bool,
    pub(crate) parent_velocity: Option<f32>,
    pub(crate) child_generator: Option<[u8; 4]>,
    pub(crate) immediate_generators: [Option<[u8; 4]>; MAX_IMMEDIATE_GENERATORS],
    pub(crate) child_generator_3: Option<[u8; 4]>,
    pub(crate) child_emit_basic: bool,
    pub(crate) child_emit_full: bool,
    pub(crate) child_emit_billboard: bool,
    pub(crate) oscillation_accel_z: Option<[f32; 2]>,
    pub(crate) oscillation_accel_x: Option<[f32; 2]>,
    pub(crate) oscillation_accel_y: Option<[f32; 2]>,
    pub(crate) oscillation_applier_x: Option<[f32; 3]>,
    pub(crate) oscillation_applier_z: Option<[f32; 3]>,
    pub(crate) oscillation_applier_y: Option<[f32; 3]>,
    pub(crate) rotation_velocity: Option<[f32; 3]>,
    pub(crate) rotation_velocity_variance: Option<[f32; 3]>,
    pub(crate) rotation_updater: bool,
    pub(crate) scale_velocity: Option<[f32; 3]>,
    pub(crate) scale_updater: bool,
    pub(crate) scale_velocity_variance: Option<[f32; 3]>,
    pub(crate) relife_on_expiry: bool,
    pub(crate) specular_element: bool,
    pub(crate) birth_frame: bool,
    pub(crate) specular: Option<SpecularParams>,
    pub(crate) distortion_model: bool,
    pub(crate) zone_projected: bool,
    pub(crate) ground_snap: bool,
    pub(crate) ground_blend_word: Option<u16>,
    pub(crate) fixed_blend_alpha: Option<u8>,
    pub(crate) specular_rot_y_track: Option<[u8; 4]>,
    pub(crate) rumble_track: Option<[u8; 4]>,
    pub(crate) rumble_scale: Option<RumbleScale>,
    pub(crate) rumble_falloff: Option<[f32; 3]>,
    pub(crate) screen_flash: Option<ScreenFlash>,
    pub(crate) draw_distance_near: Option<f32>,
    pub(crate) draw_distance_far: Option<f32>,
    pub(crate) draw_distance_kill: bool,
    pub(crate) draw_distance_band: Option<DrawDistanceBand>,
    pub(crate) weight_distance_band: Option<DrawDistanceBand>,
    pub(crate) haze_offset: Option<f32>,
    pub(crate) ring: Option<RingSetup>,
    pub(crate) environment_lit: bool,
    pub(crate) environment_relit: bool,
    pub(crate) parent_rotate: bool,
    pub(crate) parent_color: bool,
    pub(crate) parent_scale: bool,
    pub(crate) velocity_dampener_track: Option<[u8; 4]>,
    pub(crate) velocity_dampener_curve: KeyFrameCurve,
    pub(crate) dampening_factor_applier: bool,
    pub(crate) velocity_dampener: Option<[f32; 2]>,
    pub(crate) flipped_order_key: bool,
    pub(crate) order_key_roll: Option<OrderKeyRoll>,
    pub(crate) order_key_scale: Option<OrderKeyScale>,
    pub(crate) velocity_rotator: Option<[f32; 3]>,
    pub(crate) velocity_rotation_updater: bool,
    pub(crate) weather_weighted: bool,
    pub(crate) random_velocity: Option<RandomVelocity>,
    pub(crate) point_spawn: Option<PointSpawn>,
    pub(crate) child_generator_2: Option<[u8; 4]>,
    pub(crate) specular_rot_z_track: Option<[u8; 4]>,
    pub(crate) specular_color_a_track: Option<[u8; 4]>,
    pub(crate) parent_rotate_add: bool,
    pub(crate) parent_scale_add: bool,
    pub(crate) parent_life: bool,
    pub(crate) linger_for_children: bool,
    pub(crate) batching_setup: bool,
    pub(crate) parent_tex_coord: bool,
    pub(crate) point_list_updater: bool,
    pub(crate) point_list_position: Option<([u8; 4], [u8; 4])>,
    pub(crate) velocity_y_track: Option<[u8; 4]>,
    pub(crate) specular_rot_x_track: Option<[u8; 4]>,
    pub(crate) specular_color_g_track: Option<[u8; 4]>,
    /// The raw StandardParticleSetup kind byte — which def parser claims this chunk.
    pub(crate) kind_byte: u8,
    #[allow(dead_code)]
    pub(crate) emit_child_ids: [Option<[u8; 4]>; MAX_EXPIRY_CHILDREN],
    /// sec2 0x4C audio range — the sound consumer's near/far.
    pub(crate) sound_far: f32,
    pub(crate) sound_near: f32,
    /// sec2 0x6B — the Sph rail resource (chunk kind 0x4A) whose nearest point to the camera eye
    /// is a sound generator's attenuation origin (CYyGenerator.cpp ElemGenerate case 0x6B).
    pub(crate) sound_path_ref: Option<[u8; 4]>,
    /// [`SoundGeneratorDef::height_weight`].
    pub(crate) sound_height_weight: Option<f32>,
    /// [`SoundGeneratorDef::keep_audible`].
    pub(crate) sound_keep_audible: bool,
}

/// The blend byte at which a D3m draw promotes its TEXTUREFACTOR alpha and halves the alpha gain
/// of an untextured mesh (docs/particle-mesh-stage-tables-observations-20261129.json, `d3m_path`).
pub const D3M_BLEND_BYTE_44: u8 = 0x44;
/// What a promoted TEXTUREFACTOR alpha becomes: the stored byte 0xFF.
pub const D3M_TFACTOR_PROMOTED: f32 = 1.0;
const D3M_TFACTOR_PROMOTE_MIN: f32 = 0x7F as f32 / u8::MAX as f32;

/// The TEXTUREFACTOR alpha a D3m draw uploads: at blend byte 0x44 a stored byte of 0x7F or more
/// becomes 0xFF.
pub fn d3m_tfactor_alpha(blend_byte: u8, alpha: f32) -> f32 {
    if blend_byte == D3M_BLEND_BYTE_44 && alpha >= D3M_TFACTOR_PROMOTE_MIN {
        D3M_TFACTOR_PROMOTED
    } else {
        alpha
    }
}

/// Whether a D3m with no material draws its alpha as 2 x D x F instead of 4 x D x F.
pub fn d3m_halves_untextured_alpha(blend_byte: u8) -> bool {
    blend_byte == D3M_BLEND_BYTE_44
}

impl ParticleGeneratorDef {
    /// The blend that lays a projected element on the ground. Its low byte selects the state by
    /// the reference table for blend words; 0x41 to 0x43 and 0x62 subtract. A generator without
    /// the word keeps the blend of its mesh; no shipped projected generator lacks it.
    pub fn ground_blend(&self) -> ParticleBlend {
        let Some(word) = self.ground_blend_word else {
            return self.blend;
        };
        match word.to_le_bytes()[0] {
            0x41..=0x43 | 0x62 => ParticleBlend::Subtract,
            0x46 | 0x47 => ParticleBlend::Darken,
            0x48 | 0x49 | 0x68 => ParticleBlend::Additive,
            _ => ParticleBlend::Blend,
        }
    }

    /// The element's ordering-table key with the element `view_depth` yalms in front of the
    /// camera. The key starts from `sort_offset` and grows with depth. A pinned element keeps
    /// the offset alone, and a low-priority element adds 400 even when pinned. FFXiMain.dll
    /// 30261102_0 element draw, VA 0x100450CF..0x10045170 (kuluu-next-fk50.152 notes).
    pub fn order_key(&self, view_depth: f32) -> f32 {
        let offset = self.sort_offset;
        match self.draw_priority {
            DrawPriority::Low => offset + view_depth + LOW_PRIORITY_KEY_STEP,
            DrawPriority::Pinned => offset,
            DrawPriority::Depth
                if self.flipped_order_key && offset.abs() > FLIPPED_ORDER_KEY_MIN_OFFSET =>
            {
                1.0 - offset + view_depth
            }
            DrawPriority::Depth => offset + view_depth,
        }
    }

    /// Parses a generator that links a mesh. Weather, cloud and celestial consumers use this
    /// form: it declines the resource-less ring (0x24) and null (0x57) kinds, which routine
    /// stages and auto-run zone null generators start ([`Self::parse_detailed`] claims them).
    pub fn parse(body: &[u8]) -> Result<Option<Self>> {
        Ok(Self::parse_reporting(body, &mut |_, _, _| {})?
            .filter(|def| !def.mesh_kind.is_resource_less()))
    }

    pub fn parse_reporting(body: &[u8], sink: GeneratorOpcodeSink<'_>) -> Result<Option<Self>> {
        Self::parse_detailed(body, &mut |section, opcode, _size_words, _args, outcome| {
            sink(section, opcode, outcome)
        })
    }

    pub fn parse_detailed(body: &[u8], sink: GeneratorBlockSink<'_>) -> Result<Option<Self>> {
        let Some((sections, blocks)) = parse_sections(body)? else {
            return Ok(None);
        };
        match LinkedDataKind::from_byte(sections.kind_byte) {
            // Mesh kinds claim the particle path.
            Some(
                LinkedDataKind::StaticMesh
                | LinkedDataKind::WeightedMesh
                | LinkedDataKind::SpriteSheet
                | LinkedDataKind::RingMesh
                | LinkedDataKind::Null,
            ) => {
                flush_blocks(sink, &blocks);
                Ok(Some(Self::from_sections(&sections)))
            }
            // Non-visual kinds decline cleanly (no lookup, no warning).
            Some(_) => Ok(None),
            // A byte no shipped kind uses is a hard error: refuse the chunk and name it.
            None => Err(DatError::UnknownLinkedDataType {
                name: sections.mesh_id,
                kind: sections.kind_byte,
                linked_id: sections.mesh_id,
            }),
        }
    }

    fn from_sections(s: &GeneratorSections) -> Self {
        Self {
            frames_per_emission: s.frames_per_emission,
            particles_per_emission: s.particles_per_emission,
            emission_variance: s.emission_variance,
            source_clock: s.source_clock,
            rate_track: s.rate_track,
            mesh_id: s.mesh_id,
            mesh_kind: s.mesh_kind,
            base_position: s.base_position,
            max_life_frames: s.max_life_frames,
            life_variance_frames: s.life_variance_frames,
            resource_scope: ParticleResourceScope::Unknown,
            camera_billboard: s.camera_billboard,
            billboard: s.billboard,
            camera_relative: s.camera_relative,
            follow_camera: s.follow_camera,
            camera_attached_base: s.camera_attached_base,
            element_projection: s.element_projection,
            euler_zyx: s.euler_zyx,
            scale_after_rotation: s.scale_after_rotation,
            movement_streak: s.movement_streak,
            draw_basis: s.draw_basis,
            position_variance: s.position_variance,
            spherical_full: s.spherical_full,
            continuous: s.continuous,
            auto_run: s.auto_run,
            batched: s.batched,
            attach_type: s.attach_type,
            attach_mode: s.attach_mode,
            attach_eid: s.attach_eid,
            attach_target_reference: s.attach_target_reference,
            attach_position_fit: s.attach_position_fit,
            attach_model_fit: s.attach_model_fit,
            position_fit_factor: s.position_fit_factor,
            model_fit_factor: s.model_fit_factor,
            init_scale: s.init_scale,
            single_scale_variance: s.single_scale_variance,
            scale_variance: s.scale_variance,
            init_color: s.init_color,
            color_variance: s.color_variance,
            brightness_variance: s.brightness_variance,
            color_transform: s.color_transform,
            color_transform_variance: s.color_transform_variance,
            color_transform_applier: s.color_transform_applier,
            color_transform_modifier: s.color_transform_modifier,
            init_velocity: s.init_velocity,
            velocity_variance: s.velocity_variance,
            relative_velocity: s.relative_velocity,
            relative_velocity_variance: s.relative_velocity_variance,
            reverse_displacement: s.reverse_displacement,
            position_updater: s.position_updater,
            rotation_variance: s.rotation_variance,
            init_rotation: s.init_rotation,
            incremental_rotation: s.incremental_rotation,
            blend: s.blend,
            blend_byte: s.blend_byte,
            ignore_texture_alpha: s.ignore_texture_alpha,
            fog_enabled: s.fog_enabled,
            area: s.area,
            lit: s.lit,
            draw_priority: s.draw_priority,
            sort_offset: s.sort_offset,
            projection_bias: s.projection_bias,
            depth_write: s.depth_write,
            position_x_track: s.position_x_track,
            position_y_track: s.position_y_track,
            position_z_track: s.position_z_track,
            position_track_curves: s.position_track_curves,
            position_track_day: s.position_track_day,
            weight_flags: s.weight_flags,
            weight_updaters: s.weight_updaters,
            weighted_mesh_weight_tracks: s.weighted_mesh_weight_tracks,
            rotation_tracks: s.rotation_tracks,
            rotation_track_curves: s.rotation_track_curves,
            scale_x_track: s.scale_x_track,
            scale_y_track: s.scale_y_track,
            scale_z_track: s.scale_z_track,
            scale_track_curves: s.scale_track_curves,
            alpha_track: s.alpha_track,
            alpha_track_curve: s.alpha_track_curve,
            color_r_track: s.color_r_track,
            color_g_track: s.color_g_track,
            color_b_track: s.color_b_track,
            color_track_curves: s.color_track_curves,
            day_of_week_color: s.day_of_week_color,
            moon_phase_color: s.moon_phase_color,
            tod_color_tracks: s.tod_color_tracks,
            tod_color_driven: s.tod_color_driven,
            tod_color_track_curves: s.tod_color_track_curves,
            tod_color_track_repeats: s.tod_color_track_repeats,
            tod_scale_tracks: s.tod_scale_tracks,
            tod_scale_driven: s.tod_scale_driven,
            tod_scale_track_curves: s.tod_scale_track_curves,
            tod_scale_track_repeats: s.tod_scale_track_repeats,
            tod_volume_track: s.tod_volume_track,
            moon_phase_sprite: s.moon_phase_sprite,
            uv_scroll: s.uv_scroll,
            uv_tracks: s.uv_tracks,
            uv_track_curves: s.uv_track_curves,
            accel: s.accel,
            rotation_accel: s.rotation_accel,
            scale_accel: s.scale_accel,
            emit_cull: s.emit_cull,
            emit_view_box: s.emit_view_box,
            association: s.association,
            emission_rate_track: s.emission_rate_track,
            clock_emission_rate_track: s.clock_emission_rate_track,
            clock_emission_rate_curve: s.clock_emission_rate_curve,
            velocity_tracks: s.velocity_tracks,
            velocity_track_curves: s.velocity_track_curves,
            foot_mark: s.foot_mark,
            oscillation: s.oscillation,
            parent_position_copy: s.parent_position_copy,
            parent_attach_frame: s.parent_attach_frame,
            parent_velocity: s.parent_velocity,
            child_generator: s.child_generator,
            immediate_generators: s.immediate_generators,
            child_generator_3: s.child_generator_3,
            emit_child_ids: s.emit_child_ids,
            child_emit_basic: s.child_emit_basic,
            child_emit_full: s.child_emit_full,
            child_emit_billboard: s.child_emit_billboard,
            oscillation_accel_z: s.oscillation_accel_z,
            oscillation_accel_x: s.oscillation_accel_x,
            oscillation_accel_y: s.oscillation_accel_y,
            oscillation_applier_x: s.oscillation_applier_x,
            oscillation_applier_z: s.oscillation_applier_z,
            oscillation_applier_y: s.oscillation_applier_y,
            rotation_velocity: s.rotation_velocity,
            rotation_velocity_variance: s.rotation_velocity_variance,
            rotation_updater: s.rotation_updater,
            scale_velocity: s.scale_velocity,
            scale_updater: s.scale_updater,
            scale_velocity_variance: s.scale_velocity_variance,
            relife_on_expiry: s.relife_on_expiry,
            specular_element: s.specular_element,
            birth_frame: s.birth_frame,
            specular: s.specular,
            distortion_model: s.distortion_model,
            zone_projected: s.zone_projected,
            ground_snap: s.ground_snap,
            ground_blend_word: s.ground_blend_word,
            fixed_blend_alpha: s.fixed_blend_alpha,
            chunk_rank: 0,
            specular_rot_y_track: s.specular_rot_y_track,
            rumble_track: s.rumble_track,
            rumble_scale: s.rumble_scale,
            rumble_falloff: s.rumble_falloff,
            screen_flash: s.screen_flash,
            draw_distance_near: s.draw_distance_near,
            draw_distance_far: s.draw_distance_far,
            draw_distance_kill: s.draw_distance_kill,
            draw_distance_band: s.draw_distance_band,
            weight_distance_band: s.weight_distance_band,
            haze_offset: s.haze_offset,
            ring: s.ring,
            environment_lit: s.environment_lit,
            environment_relit: s.environment_relit,
            parent_rotate: s.parent_rotate,
            parent_color: s.parent_color,
            parent_scale: s.parent_scale,
            velocity_dampener_track: s.velocity_dampener_track,
            velocity_dampener_curve: s.velocity_dampener_curve,
            dampening_factor_applier: s.dampening_factor_applier,
            velocity_dampener: s.velocity_dampener,
            flipped_order_key: s.flipped_order_key,
            order_key_roll: s.order_key_roll,
            order_key_scale: s.order_key_scale,
            velocity_rotator: s.velocity_rotator,
            velocity_rotation_updater: s.velocity_rotation_updater,
            weather_weighted: s.weather_weighted,
            random_velocity: s.random_velocity,
            point_spawn: s.point_spawn,
            child_generator_2: s.child_generator_2,
            specular_rot_z_track: s.specular_rot_z_track,
            specular_color_a_track: s.specular_color_a_track,
            parent_rotate_add: s.parent_rotate_add,
            parent_scale_add: s.parent_scale_add,
            parent_life: s.parent_life,
            linger_for_children: s.linger_for_children,
            batching_setup: s.batching_setup,
            parent_tex_coord: s.parent_tex_coord,
            point_list_updater: s.point_list_updater,
            point_list_position: s.point_list_position,
            velocity_y_track: s.velocity_y_track,
            specular_rot_x_track: s.specular_rot_x_track,
            specular_color_g_track: s.specular_color_g_track,
        }
    }

    // The per-frame rotation the element actually turns by: a 0x0B rate with no sec3 0x05
    // updater never turns (research/xi-tools/docs/fx/effects.md "What MOVES an effect").
    pub fn spin(&self) -> Option<[f32; 3]> {
        self.rotation_velocity.filter(|_| self.rotation_updater)
    }

    // The per-frame scale rate the element actually changes: a 0x12 rate with no sec3 0x08
    // updater is never integrated (research/xim ParticleUpdaters.kt ScaleUpdater is the only
    // consumer of the scale transform's velocity).
    pub fn scale_rate(&self) -> Option<[f32; 3]> {
        self.scale_velocity.filter(|_| self.scale_updater)
    }

    pub fn is_singleton(&self) -> bool {
        self.max_life_frames == 0.0
    }
}
/// One section walk for every generator kind (research/xim ParticleGeneratorParser.kt shape):
/// the kind byte only selects which def parser claims the result, never how the sections are
/// read. Blocks come back unflushed so the claiming parser reports them — a sound chunk must
/// not surface its stream as particle initializers of a parse that declined it.
fn parse_sections(body: &[u8]) -> Result<Option<(GeneratorSections, Vec<DecodedBlock<'_>>)>> {
    let mut blocks: Vec<DecodedBlock<'_>> = Vec::new();
    if body.len() < GENERATOR_HEADER_LEN {
        return Err(DatError::TruncatedChunk {
            offset: 0,
            needed: GENERATOR_HEADER_LEN,
            available: body.len(),
        });
    }

    let attach_flags = u16_le(body, 0x00);
    let additional_attach = u16_le(body, 0x02);
    let attach_type =
        AttachType::from_flag(attach_flags & ATTACH_MODE_LOW_MASK).unwrap_or_default();
    let attach_mode = ((attach_flags & ATTACH_MODE_LOW_MASK)
        | ((additional_attach & ADDITIONAL_ATTACH_MODE_HIGH_BIT) << ATTACH_MODE_HIGH_SHIFT))
        as u8;
    let attach_eid = (((attach_flags & ATTACH_EID_LOW_MASK) >> ATTACH_EID_LOW_SHIFT)
        | ((additional_attach & ADDITIONAL_ATTACH_EID_TOP_BIT)
            >> ADDITIONAL_ATTACH_EID_TOP_BIT.trailing_zeros())
            << ATTACH_EID_TOP_SHIFT) as u8;
    let attach_target_reference =
        ((attach_flags & ATTACH_TARGET_REFERENCE_MASK) >> ATTACH_TARGET_REFERENCE_SHIFT) as u8;
    let attach_position_fit = ((additional_attach & ADDITIONAL_ATTACH_POSITION_FIT_MASK)
        >> ADDITIONAL_ATTACH_POSITION_FIT_SHIFT) as u8;
    let attach_model_fit = ((additional_attach & ADDITIONAL_ATTACH_MODEL_FIT_MASK)
        >> ADDITIONAL_ATTACH_MODEL_FIT_SHIFT) as u8;
    let position_fit_factor = fit_factor(f32_le(body, POSITION_FIT_FACTOR_OFFSET));
    let model_fit_factor = fit_factor(f32_le(body, MODEL_FIT_FACTOR_OFFSET));

    let frames_per_emission = u16_le(body, 0x66) as f32 + 1.0;
    let emission_variance = u16_le(body, 0x64) as f32;
    let area = u32_le(body, AREA_OFFSET);
    let flags = u32_le(body, GEN_FLAGS_OFFSET);
    let particles_per_emission = flags & PARTICLE_COUNT_MASK;
    let continuous = flags & GEN_FLAG_CONTINUOUS != 0;
    let auto_run = flags & GEN_FLAG_AUTO_RUN != 0;
    let batched = flags & GEN_FLAG_BATCHED != 0;

    // Section 2 = particle initializers.
    let sec2_raw = u32_le(body, 0x74) as usize;
    if sec2_raw < CHUNK_HEADER_LEN || sec2_raw - CHUNK_HEADER_LEN >= body.len() {
        return Ok(None);
    }
    let mut cursor = sec2_raw - CHUNK_HEADER_LEN;

    let mut mesh_id = [0u8; 4];
    let mut mesh_kind = ParticleMeshKind::StaticMesh;
    let mut base_position = [0.0f32; 3];
    let mut max_life_frames = 0.0f32;
    let mut life_variance_frames = 0i16;
    let mut camera_billboard = false;
    let mut billboard = ParticleBillboard::None;
    let mut follow_camera = false;
    let mut camera_attached_base = false;
    let mut element_projection = false;
    let mut euler_zyx = false;
    let mut scale_after_rotation = false;
    let mut movement_streak = false;
    let mut draw_basis = DrawBasis::World;
    let mut position_variance = None;
    let mut spherical_full = None;
    let mut kind_byte = 0u8;
    let mut sound_far = 0.0f32;
    let mut sound_near = 0.0f32;
    let mut sound_path_ref: Option<[u8; 4]> = None;
    let mut sound_height_weight: Option<f32> = None;
    let mut sound_keep_audible = false;
    let mut emit_child_ids = [None; MAX_EXPIRY_CHILDREN];
    let mut emit_child_count = 0usize;
    let mut init_scale = [1.0f32; 3];
    let mut single_scale_variance = None;
    let mut scale_variance = None;
    let mut init_color = [1.0f32; 4];
    let mut color_variance = None;
    let mut brightness_variance = None;
    let mut color_transform = None;
    let mut color_transform_variance = None;
    let mut init_velocity = [0.0f32; 3];
    let mut position_allocation = None;
    let mut rotation_allocation = None;
    let mut scale_allocation = None;
    let mut velocity_variance = None;
    let mut relative_velocity = None;
    let mut relative_velocity_variance = None;
    let mut reverse_displacement = None;
    let mut rotation_variance = None;
    let mut init_rotation = [0.0f32; 3];
    let mut incremental_rotation = None;
    let mut position_x_track = None;
    let mut position_y_track = None;
    let mut position_z_track = None;
    let mut position_track_curves = [KeyFrameCurve::Linear; 3];
    let mut position_track_day = [false; 3];
    let mut uv_track_ids: [Option<[u8; 4]>; 2] = [None; 2];
    let mut uv_track_curves = [KeyFrameCurve::Linear; 2];
    let mut weight_flags = [0; WEIGHTED_MESH_WEIGHTS];
    let mut weight_updaters = [false; WEIGHTED_MESH_WEIGHTS];
    let mut weighted_mesh_weight_tracks: [Option<[u8; 4]>; WEIGHTED_MESH_WEIGHTS] =
        [None; WEIGHTED_MESH_WEIGHTS];
    let mut tod_volume_track = None;
    let mut tod_volume_curve = KeyFrameCurve::Linear;
    let mut rotation_track_ids: [Option<[u8; 4]>; 3] = [None; 3];
    let mut rotation_track_curves = [KeyFrameCurve::Linear; 3];
    let mut scale_x_track = None;
    let mut scale_y_track = None;
    let mut scale_z_track = None;
    let mut scale_track_curves = [KeyFrameCurve::Linear; 3];
    let mut alpha_track = None;
    let mut alpha_track_curve = KeyFrameCurve::Linear;
    let mut color_r_track = None;
    let mut color_g_track = None;
    let mut color_b_track = None;
    let mut color_track_curves = [KeyFrameCurve::Linear; 3];
    let mut blend = ParticleBlend::Additive;
    let mut blend_byte = 0u8;
    let mut ignore_texture_alpha = false;
    let mut fog_enabled = true;
    let mut lit = false;
    let mut draw_priority = DrawPriority::Depth;
    let mut flipped_order_key = false;
    let mut sort_offset = 0.0;
    let mut projection_bias = None;
    let mut depth_write = false;
    let mut tod_color_tracks: [Option<[u8; 4]>; TOD_COLOR_CHANNELS] = [None; TOD_COLOR_CHANNELS];
    let mut tod_color_track_curves = [KeyFrameCurve::Linear; TOD_COLOR_CHANNELS];
    let mut tod_color_track_repeats = [0u16; TOD_COLOR_CHANNELS];
    let mut tod_scale_tracks: [Option<[u8; 4]>; TOD_SCALE_AXES] = [None; TOD_SCALE_AXES];
    let mut tod_scale_track_curves = [KeyFrameCurve::Linear; TOD_SCALE_AXES];
    let mut tod_scale_track_repeats = [0u16; TOD_SCALE_AXES];
    let mut rotation_velocity = None;
    let mut rotation_velocity_variance = None;
    let mut scale_velocity = None;
    let mut scale_updater = false;
    let mut scale_velocity_variance = None;
    let mut specular = None;
    let mut specular_element = false;
    let mut birth_frame = false;
    let mut distortion_model_flag = false;
    let mut zone_projected_flag = false;
    let mut ground_snap = false;
    let mut ground_blend_word = None;
    let mut fixed_alpha = None;
    let mut specular_rot_y_track = None;
    let mut specular_rot_z_track = None;
    let mut specular_color_a_track = None;
    let mut rumble_track = None;
    let mut rumble_scale = None;
    let mut haze_offset = None;
    let mut ring = None;
    let mut environment_lit = false;
    let mut saved_color_slot = None;
    let mut parent_rotate = false;
    let mut parent_rotate_add = false;
    let mut parent_scale_add = false;
    let mut parent_life = false;
    let mut linger_for_children = false;
    let mut batching_setup = false;
    let mut parent_tex_coord = false;
    let mut point_list_position = None;
    let mut velocity_y_track = None;
    let mut specular_rot_x_track = None;
    let mut specular_color_g_track = None;
    let mut parent_color = false;
    let mut parent_scale = false;
    let mut velocity_dampener_track = None;
    let mut velocity_dampener_curve = KeyFrameCurve::Linear;
    let mut random_velocity_block = None;
    let mut point_spawn = None;
    let mut foot_mark = false;
    let mut oscillation = false;
    let mut parent_position_copy = false;
    let mut parent_attach_frame = false;
    let mut parent_velocity = None;
    let mut child_generator = None;
    let mut immediate_generators = [None; MAX_IMMEDIATE_GENERATORS];
    let mut child_generator_2 = None;
    let mut child_generator_3 = None;
    let mut oscillation_accel_z = None;
    let mut oscillation_accel_x = None;
    let mut oscillation_accel_y = None;

    while cursor + 4 <= body.len() {
        let cfg = u32_le(body, cursor);
        let opcode = (cfg & OPCODE_MASK) as u8;
        let size_words = ((cfg >> 8) & u32::from(SIZE_WORDS_MASK)) as usize;
        if opcode == OPCODE_END || size_words == 0 {
            break;
        }
        let block_len = size_words * 4;
        let payload = cursor + 4;
        if cursor + block_len > body.len() {
            break;
        }
        let mut decoded = true;
        match opcode {
            0x01 if payload + 32 <= body.len() => {
                let bb = u16_le(body, payload);
                billboard = ParticleBillboard::from_flags(bb);
                camera_billboard =
                    bb & BILLBOARD_XYZ != 0 || bb & BILLBOARD_CAMERA_MASK == BILLBOARD_CAMERA_MASK;
                let render_state = u16_le(body, payload + 2);
                ignore_texture_alpha = render_state & RENDER_STATE_IGNORE_TEXTURE_ALPHA != 0;
                specular_element = selects_specular_element_class(body[payload + 29], render_state);
                fog_enabled = !specular_element && render_state & RENDER_STATE_FOG_DISABLED == 0;
                lit = !specular_element && render_state & RENDER_STATE_LIGHTING != 0;
                draw_priority = if render_state & RENDER_STATE_LOW_PRIORITY_DRAW != 0 {
                    DrawPriority::Low
                } else if render_state & RENDER_STATE_PINNED_DRAW != 0 {
                    DrawPriority::Pinned
                } else {
                    DrawPriority::Depth
                };
                depth_write = bb & BILLBOARD_DEPTH_WRITE != 0;
                flipped_order_key = bb & BILLBOARD_FLIPPED_ORDER_KEY == BILLBOARD_FLIPPED_ORDER_KEY;
                follow_camera = bb & BILLBOARD_FOLLOW_CAMERA != 0;
                element_projection = bb & BILLBOARD_ELEMENT_PROJECTION
                    == BILLBOARD_ELEMENT_PROJECTION
                    && bb & BILLBOARD_ELEMENT_PROJECTION_EXCLUDED == 0;
                euler_zyx = bb & BILLBOARD_EULER_ZYX != 0;
                scale_after_rotation = bb & BILLBOARD_SCALE_AFTER_ROTATION != 0;
                movement_streak = bb & BILLBOARD_STREAK != 0
                    && matches!((bb >> BILLBOARD_TYPE_SHIFT) & BILLBOARD_TYPE_MASK, 1 | 2);
                draw_basis = DrawBasis::from_setup(bb, render_state, billboard, element_projection);
                camera_attached_base = render_state & RENDER_STATE_CAMERA_ATTACHED_BASE != 0;
                birth_frame = render_state & RENDER_STATE_BIRTH_FRAME != 0;
                linger_for_children = render_state & RENDER_STATE_LINGER_FOR_CHILDREN != 0;
                distortion_model_flag = render_state & RENDER_STATE_DISTORTION_MODEL != 0;
                zone_projected_flag = render_state & RENDER_STATE_ZONE_PROJECTED != 0;
                mesh_id = [
                    body[payload + 8],
                    body[payload + 9],
                    body[payload + 10],
                    body[payload + 11],
                ];
                base_position = [
                    f32_le(body, payload + 16),
                    f32_le(body, payload + 20),
                    f32_le(body, payload + 24),
                ];
                // The kind byte is explicit data (research/xim ParticleGeneratorSettings.kt
                // LinkedDataType): it selects which def parser claims this chunk. Mesh kinds
                // map to a mesh kind here; sound/distortion/other kinds keep their own
                // consumers — the claim decision and its hard error live in the parsers.
                kind_byte = body[payload + 29];
                mesh_kind = match LinkedDataKind::from_byte(kind_byte) {
                    Some(LinkedDataKind::WeightedMesh) => ParticleMeshKind::WeightedMesh,
                    Some(LinkedDataKind::SpriteSheet) => ParticleMeshKind::SpriteSheet,
                    Some(LinkedDataKind::RingMesh) => ParticleMeshKind::RingMesh,
                    Some(LinkedDataKind::Null) => ParticleMeshKind::Null,
                    _ => ParticleMeshKind::StaticMesh,
                };
                // record+0x22 is a signed base life; record+0x24 is a signed variance bound that
                // adds unsigned rand % bound to the base whenever the bound is nonzero.
                max_life_frames =
                    i16::from_le_bytes([body[payload + 30], body[payload + 31]]) as f32;
                if payload + 34 <= cursor + block_len {
                    life_variance_frames =
                        i16::from_le_bytes([body[payload + 32], body[payload + 33]]);
                }
            }
            0x02 if payload + 12 <= body.len() => {
                position_allocation = Some((cfg >> ALLOCATION_SHIFT) & ALLOCATION_MASK);
                init_velocity = [
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ];
            }
            SEC2_OPCODE_VELOCITY_VARIANCE if payload + 12 <= body.len() => {
                velocity_variance = Some([
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ]);
            }
            0x06 if payload + 8 <= body.len() => {
                position_variance = Some(PositionVariance {
                    radius_variance: f32_le(body, payload),
                    base_radius: f32_le(body, payload + 4),
                    axis_scale: [1.0; 3],
                    rotation_z: 0.0,
                    rotation_y: 0.0,
                    offsets_batched_element: false,
                });
            }
            0x07 if payload + 28 <= body.len() => {
                position_variance = Some(PositionVariance {
                    radius_variance: f32_le(body, payload),
                    base_radius: f32_le(body, payload + 4),
                    axis_scale: [
                        f32_le(body, payload + 8),
                        f32_le(body, payload + 12),
                        f32_le(body, payload + 16),
                    ],
                    rotation_z: f32_le(body, payload + 20),
                    rotation_y: f32_le(body, payload + 24),
                    offsets_batched_element: true,
                });
            }
            0x08 if payload + 4 <= body.len() => {
                relative_velocity = Some(f32_le(body, payload));
            }
            // CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x1F: a raw 0 azimuth
            // step means random azimuth.
            SEC2_OPCODE_SPHERICAL_VARIANCE_FULL if payload + 42 <= body.len() => {
                spherical_full = Some(SphericalPositionVarianceFull {
                    radius_variance: f32_le(body, payload),
                    base_radius: f32_le(body, payload + 4),
                    axis_scale: [
                        f32_le(body, payload + 8),
                        f32_le(body, payload + 12),
                        f32_le(body, payload + 16),
                    ],
                    rotation_z: f32_le(body, payload + 20),
                    rotation_y: f32_le(body, payload + 24),
                    tilt: f32_le(body, payload + 28),
                    tilt_variance: f32_le(body, payload + 32),
                    camera_oriented: u32_le(body, payload + 36) & 1 != 0,
                    azimuth_steps: {
                        let raw = u16_le(body, payload + 40);
                        if raw == 0 {
                            0
                        } else {
                            raw as u32 + 1
                        }
                    },
                });
            }
            0x09 if payload + 12 <= body.len() => {
                init_rotation = [
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ];
            }
            SEC2_OPCODE_ROTATION_VARIANCE if payload + 12 <= body.len() => {
                rotation_variance = Some([
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ]);
            }
            0x0B if payload + 12 <= body.len() => {
                rotation_allocation = Some((cfg >> ALLOCATION_SHIFT) & ALLOCATION_MASK);
                rotation_velocity = Some([
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ]);
            }
            SEC2_OPCODE_ROTATION_VEL_VARIANCE if payload + 12 <= body.len() => {
                rotation_velocity_variance = Some([
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ]);
            }
            // research/xim ParticleInitializers.kt VelocityVarianceSetup: the
            // allocationOffset binds the variance to the scale velocity.
            SEC2_OPCODE_SCALE_VEL_VARIANCE if payload + 12 <= body.len() => {
                scale_velocity_variance = Some([
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ]);
            }
            // research/xim ParticleInitializers.kt IncrementalRotationApplier.
            SEC2_OPCODE_INCREMENTAL_ROTATION if payload + 12 <= body.len() => {
                incremental_rotation = Some([
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ]);
            }
            0x0F if payload + 12 <= body.len() => {
                init_scale = [
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ];
            }
            // CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x10.
            SEC2_OPCODE_SCALE_VARIANCE if payload + 12 <= body.len() => {
                scale_variance = Some([
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ]);
            }
            SEC2_OPCODE_SINGLE_SCALE_VARIANCE if payload + 4 <= body.len() => {
                single_scale_variance = Some(f32_le(body, payload));
            }
            SEC2_OPCODE_SCALE_VELOCITY if payload + 12 <= body.len() => {
                scale_allocation = Some((cfg >> ALLOCATION_SHIFT) & ALLOCATION_MASK);
                scale_velocity = Some([
                    f32_le(body, payload),
                    f32_le(body, payload + 4),
                    f32_le(body, payload + 8),
                ]);
            }
            0x55 if payload + 36 <= body.len() => {
                specular = Some(SpecularParams {
                    vector: [
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ],
                    texture: track_id(body, payload + 12),
                    unknown_a: f32_le(body, payload + 20),
                    unknown_b: f32_le(body, payload + 24),
                    color_rgba: [
                        body[payload + 28],
                        body[payload + 29],
                        body[payload + 30],
                        body[payload + 31],
                    ],
                    flags: u32_le(body, payload + 32),
                });
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe
            // track bound to the specular element's rotation y.
            SEC2_OPCODE_SPECULAR_ROT_Y_TRACK if payload + 8 <= body.len() => {
                specular_rot_y_track = track_id(body, payload + 4);
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe
            // track bound to the specular element's rotation z.
            SEC2_OPCODE_SPECULAR_ROT_Z_TRACK if payload + 8 <= body.len() => {
                specular_rot_z_track = track_id(body, payload + 4);
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe
            // track bound to the specular element's color alpha.
            SEC2_OPCODE_SPECULAR_COLOR_A_TRACK if payload + 8 <= body.len() => {
                specular_color_a_track = track_id(body, payload + 4);
            }
            // research/xim ParticleInitializers.kt CameraShakeSetup: the DAT id of
            // the keyframe track SEC3_OPCODE_CAMERA_SHAKE_UPDATER samples at the
            // particle's progress; the block's other words are consumed, not kept.
            SEC2_OPCODE_CAMERA_SHAKE_SETUP if payload + 8 <= body.len() => {
                rumble_track = track_id(body, payload + 4);
                if payload + 20 <= body.len() {
                    rumble_scale = Some(RumbleScale {
                        other_scale: f32_le(body, payload + 12),
                        flags: u32_le(body, payload + 16),
                    });
                }
            }
            // research/xim ParticleInitializers.kt HazeOffsetInitializer: xim applies
            // only the second float, as particle.hazeOffset.x.
            SEC2_OPCODE_HAZE_OFFSET if payload + 8 <= body.len() => {
                haze_offset = Some(f32_le(body, payload + 4));
            }
            SEC2_OPCODE_RING_SETUP if payload + RingSetup::PAYLOAD_LEN <= body.len() => {
                ring = Some(RingSetup::parse(
                    &body[payload..payload + RingSetup::PAYLOAD_LEN],
                ));
            }
            SEC2_OPCODE_ENVIRONMENT_LIGHT => environment_lit = true,
            SEC2_OPCODE_SAVE_COLOR => {
                saved_color_slot = Some((cfg >> ALLOCATION_SHIFT) & ALLOCATION_MASK);
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler — Weight Mesh[0..4].
            SEC2_OPCODE_WEIGHTED_MESH_WEIGHT_FIRST..=SEC2_OPCODE_WEIGHTED_MESH_WEIGHT_LAST
                if payload + 8 <= body.len() =>
            {
                let slot = (opcode - SEC2_OPCODE_WEIGHTED_MESH_WEIGHT_FIRST) as usize;
                weighted_mesh_weight_tracks[slot] = track_id(body, payload + 4);
                if size_words >= 4 {
                    weight_flags[slot] = u32_le(body, payload + 8);
                }
            }
            0x30 if payload + 4 <= body.len() => sort_offset = f32_le(body, payload),
            // research/xim ParticleInitializers.kt RelativeVelocityVarianceSetup: the
            // bound of the random magnitude added to the relative velocity.
            SEC2_OPCODE_RELATIVE_VEL_VARIANCE if payload + 4 <= body.len() => {
                relative_velocity_variance = Some(f32_le(body, payload));
            }
            // research/xim ParticleInitializers.kt ProjectionBiasInitializer: param0
            // sets the same field as the sort offset (last write in stream order wins,
            // as in retail's sequential walk; the shipped data never carries both),
            // param1 is the actor depth-scale factor.
            SEC2_OPCODE_PROJECTION_BIAS if payload + 8 <= body.len() => {
                let p0 = f32_le(body, payload);
                let p1 = f32_le(body, payload + 4);
                sort_offset = p0;
                projection_bias = Some([p0, p1]);
            }
            0x16 if payload + 4 <= body.len() => {
                init_color = [
                    body[payload] as f32 / 255.0,
                    body[payload + 1] as f32 / 255.0,
                    body[payload + 2] as f32 / 255.0,
                    body[payload + 3] as f32 / 255.0,
                ];
            }
            // research/xim ParticleInitializers.kt ColorVarianceSetup.
            SEC2_OPCODE_COLOR_VARIANCE if payload + 4 <= body.len() => {
                color_variance = Some([
                    body[payload] as f32 / 255.0,
                    body[payload + 1] as f32 / 255.0,
                    body[payload + 2] as f32 / 255.0,
                    body[payload + 3] as f32 / 255.0,
                ]);
            }
            // The bound is the payload's first byte; the other three are unread.
            SEC2_OPCODE_BRIGHTNESS_VARIANCE if payload < body.len() => {
                brightness_variance = Some(body[payload]);
            }
            // research/xim ParticleInitializers.kt ColorTransformSetup: four signed i16s
            // (r,g,b,a) written to the element's allocation slot at emit. CYyGenerator.cpp
            // ElemGenerate has no 0x19 case, so xim's mapping is the available evidence.
            SEC2_OPCODE_COLOR_TRANSFORM_SETUP if payload + 8 <= body.len() => {
                color_transform = Some([
                    i16::from_le_bytes([body[payload], body[payload + 1]]),
                    i16::from_le_bytes([body[payload + 2], body[payload + 3]]),
                    i16::from_le_bytes([body[payload + 4], body[payload + 5]]),
                    i16::from_le_bytes([body[payload + 6], body[payload + 7]]),
                ]);
            }
            // research/xim ParticleInitializers.kt ColorTransformVariance: four signed i16s;
            // each emitted element's transform gains round(posRand(1) × variance) per channel.
            SEC2_OPCODE_COLOR_TRANSFORM_VARIANCE if payload + 8 <= body.len() => {
                color_transform_variance = Some([
                    i16::from_le_bytes([body[payload], body[payload + 1]]),
                    i16::from_le_bytes([body[payload + 2], body[payload + 3]]),
                    i16::from_le_bytes([body[payload + 4], body[payload + 5]]),
                    i16::from_le_bytes([body[payload + 6], body[payload + 7]]),
                ]);
            }
            // KeyFrameValueSetup: opcode selects the target channel; the track id is at
            // payload+4 and the flags word at payload+8.
            SEC2_OPCODE_POSITION_X_TRACK..=SEC2_OPCODE_POSITION_Z_TRACK
            | SEC2_OPCODE_POSITION_X_DAY_TRACK..=SEC2_OPCODE_POSITION_Z_DAY_TRACK
                if payload + 8 <= body.len() =>
            {
                let day = opcode >= SEC2_OPCODE_POSITION_X_DAY_TRACK;
                let first = if day {
                    SEC2_OPCODE_POSITION_X_DAY_TRACK
                } else {
                    SEC2_OPCODE_POSITION_X_TRACK
                };
                let axis = usize::from(opcode - first);
                position_track_day[axis] = day;
                let id = track_id(body, payload + 4);
                match axis {
                    0 => position_x_track = id,
                    1 => position_y_track = id,
                    _ => position_z_track = id,
                }
                if payload + 12 <= body.len() {
                    position_track_curves[axis] =
                        KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            SEC2_OPCODE_ROTATION_X_TRACK..=SEC2_OPCODE_ROTATION_Z_TRACK
                if payload + 8 <= body.len() =>
            {
                let axis = usize::from(opcode - SEC2_OPCODE_ROTATION_X_TRACK);
                rotation_track_ids[axis] = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    rotation_track_curves[axis] =
                        KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            0x27 if payload + 8 <= body.len() => {
                scale_x_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    scale_track_curves[0] = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            0x28 if payload + 8 <= body.len() => {
                scale_y_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    scale_track_curves[1] = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            SEC2_OPCODE_SCALE_Z_TRACK if payload + 8 <= body.len() => {
                scale_z_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    scale_track_curves[2] = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            0x2D if payload + 8 <= body.len() => {
                alpha_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    alpha_track_curve = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            // The same KeyFrameValueSetup shape bound to the texture U/V offset; the curve flags
            // word is at payload+8 as for the position tracks.
            SEC2_OPCODE_UV_U_TRACK | SEC2_OPCODE_UV_V_TRACK if payload + 8 <= body.len() => {
                let channel = usize::from(opcode - SEC2_OPCODE_UV_U_TRACK);
                uv_track_ids[channel] = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    uv_track_curves[channel] = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe track
            // bound to the element's red channel.
            SEC2_OPCODE_COLOR_R_TRACK if payload + 8 <= body.len() => {
                color_r_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    color_track_curves[0] = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe track
            // bound to the element's green channel.
            SEC2_OPCODE_COLOR_G_TRACK if payload + 8 <= body.len() => {
                color_g_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    color_track_curves[1] = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe track
            // bound to the element's blue channel.
            SEC2_OPCODE_COLOR_B_TRACK if payload + 8 <= body.len() => {
                color_b_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    color_track_curves[2] = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler — 0x60..0x63 are the same
            // KeyFrameValueSetup shape bound to the time-of-day color channels, read back by
            // the section-3 ClockValueUpdater 0x3C..0x3F.
            0x60..=0x63 if payload + 8 <= body.len() => {
                let channel = (opcode - 0x60) as usize;
                tod_color_tracks[channel] = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    let flags = u32_le(body, payload + 8);
                    tod_color_track_curves[channel] = KeyFrameCurve::from_flags(flags);
                    tod_color_track_repeats[channel] = tod_repeat_count(flags);
                }
            }
            // The same KeyFrameValueSetup shape bound to the time-of-day scale axes, armed
            // by section-3 0x40..0x42 (see `tod_scale_tracks`).
            SEC2_OPCODE_TOD_SCALE_X_TRACK..=SEC2_OPCODE_TOD_SCALE_Z_TRACK
                if payload + 8 <= body.len() =>
            {
                let axis = (opcode - SEC2_OPCODE_TOD_SCALE_X_TRACK) as usize;
                tod_scale_tracks[axis] = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    let flags = u32_le(body, payload + 8);
                    tod_scale_track_curves[axis] = KeyFrameCurve::from_flags(flags);
                    tod_scale_track_repeats[axis] = tod_repeat_count(flags);
                }
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler — "ToD Volume".
            SEC2_OPCODE_TOD_VOLUME_TRACK if payload + 8 <= body.len() => {
                tod_volume_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    tod_volume_curve = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            // research/xim ParticleInitializers.kt ReverseDisplacementSetup: parsed,
            // never read by the effect.
            SEC2_OPCODE_REVERSE_DISPLACEMENT if payload + 4 <= body.len() => {
                reverse_displacement = Some(f32_le(body, payload));
            }
            // research/XIClient CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x1D
            // retail derives the flipbook's per-frame interval from the CMoD3a resource's
            // frame count, not the DAT, so the payload word is never read.
            SEC2_OPCODE_SPRITE_SHEET_INIT if payload + 4 <= body.len() => {}
            // research/xim Particle.kt updateAssociatedPosition / updateAssociatedFacing
            // footMarkEffect branches: the particle snaps to the actor's position + joint
            // and facing on the spawn frame, then stops following the generator.
            SEC2_OPCODE_FOOT_MARK => foot_mark = true,
            // research/xim ParticleInitializers.kt OscillationSetup: the marker that
            // allocates the particle's oscillation state.
            SEC2_OPCODE_OSCILLATION_SETUP => oscillation = true,
            // research/xim ParticleInitializers.kt ParentPositionCopyConfig: the marker
            // that makes a child particle copy its parent's position.
            SEC2_OPCODE_PARENT_POSITION_COPY => parent_position_copy = true,
            // research/xim ParticleInitializers.kt ParentVelocityConfig: the multiplier
            // on the parent's total velocity copied into the child's velocity.
            SEC2_OPCODE_PARENT_VELOCITY if payload + 4 <= body.len() => {
                parent_velocity = Some(f32_le(body, payload));
            }
            // Immediate emission of a linked generator.
            SEC2_OPCODE_IMMEDIATE_GENERATOR if payload + 8 <= body.len() => {
                if let Some(slot) = immediate_generators.iter_mut().find(|s| s.is_none()) {
                    *slot = track_id(body, payload + 4);
                }
            }
            SEC2_OPCODE_CHILD_GENERATOR if payload + 8 <= body.len() => {
                child_generator = track_id(body, payload + 4);
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: xim maps this opcode
            // to the same ChildGeneratorSetup as SEC2_OPCODE_CHILD_GENERATOR.
            SEC2_OPCODE_CHILD_GENERATOR_2 if payload + 8 <= body.len() => {
                child_generator_2 = track_id(body, payload + 4);
            }
            // research/XIClient CYyGenerator.cpp ElemGenerate case 0x6A — the third block of
            // the shared child-generator family; xim maps it to ChildGeneratorSetup.
            SEC2_OPCODE_CHILD_GENERATOR_3 if payload + 8 <= body.len() => {
                child_generator_3 = track_id(body, payload + 4);
            }
            // research/xim ParticleInitializers.kt ParentRotateConfig: the marker that
            // makes a child particle copy its parent's rotation.
            SEC2_OPCODE_PARENT_ROTATE => parent_rotate = true,
            SEC2_OPCODE_PARENT_ROTATE_ADD => parent_rotate_add = true,
            SEC2_OPCODE_PARENT_SCALE_ADD => parent_scale_add = true,
            SEC2_OPCODE_PARENT_LIFE => parent_life = true,
            SEC2_OPCODE_PARENT_ATTACH_FRAME => parent_attach_frame = true,
            // research/xim ParticleInitializers.kt BatchingSetup: the word is an
            // expectZero32; only the marker is kept.
            SEC2_OPCODE_BATCHING_SETUP if payload + 4 <= body.len() => batching_setup = true,
            // research/xim ParticleInitializers.kt ParentColorConfig: the marker that
            // makes a child particle copy its parent's color.
            SEC2_OPCODE_PARENT_COLOR => parent_color = true,
            // research/xim ParticleInitializers.kt ParentScaleConfig: the marker that
            // makes a child particle copy its parent's scale.
            SEC2_OPCODE_PARENT_SCALE => parent_scale = true,
            // research/xim ParticleInitializers.kt ParentTexCoordConfig: the marker that
            // makes a child particle copy its parent's tex-coord translate.
            SEC2_OPCODE_PARENT_TEX_COORD => parent_tex_coord = true,
            // research/xim ParticleInitializers.kt PointListPositionSetup: the keyframe
            // and point-list DAT ids; the in-mem pointer words are consumed, not kept.
            SEC2_OPCODE_POINT_LIST_POSITION if payload + 20 <= body.len() => {
                point_list_position = Some((
                    DatId::from(body, payload + 4).0,
                    DatId::from(body, payload + 16).0,
                ));
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe track
            // bound to the element's velocity y.
            SEC2_OPCODE_VELOCITY_Y_TRACK if payload + 8 <= body.len() => {
                velocity_y_track = track_id(body, payload + 4);
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe track
            // bound to the specular element's rotation x.
            SEC2_OPCODE_SPECULAR_ROT_X_TRACK if payload + 8 <= body.len() => {
                specular_rot_x_track = track_id(body, payload + 4);
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe track
            // bound to the specular element's color green.
            SEC2_OPCODE_SPECULAR_COLOR_G_TRACK if payload + 8 <= body.len() => {
                specular_color_g_track = track_id(body, payload + 4);
            }
            // research/xim ParticleGeneratorParser.kt sec2Handler: the keyframe track
            // bound to the element's velocity dampener.
            SEC2_OPCODE_VELOCITY_DAMPENER_TRACK if payload + 8 <= body.len() => {
                velocity_dampener_track = track_id(body, payload + 4);
                if payload + 12 <= body.len() {
                    velocity_dampener_curve = KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
            }
            // The target transform is resolved after the walk, once every allocating block
            // has been seen.
            SEC2_OPCODE_RANDOM_VELOCITY if payload + 4 <= body.len() => {
                random_velocity_block = Some((
                    f32_le(body, payload),
                    (cfg >> ALLOCATION_SHIFT) & ALLOCATION_MASK,
                ));
            }
            // [zero, point list DAT id, flags]; flags bit 0 lays the point out in the camera's
            // frame.
            SEC2_OPCODE_POINT_SPAWN_RANDOM | SEC2_OPCODE_POINT_SPAWN_COUNTED
                if payload + 12 <= body.len() =>
            {
                point_spawn = track_id(body, payload + 4).map(|list| PointSpawn {
                    list,
                    pick: if opcode == SEC2_OPCODE_POINT_SPAWN_RANDOM {
                        PointPick::Random
                    } else {
                        PointPick::Counted
                    },
                    camera_frame: body[payload + 8] & 1 != 0,
                });
            }
            // research/xim ParticleInitializers.kt OscillationAccelerationSetup (Z)
            // [acceleration, variance].
            SEC2_OPCODE_OSCILLATION_ACCEL_Z if payload + 8 <= body.len() => {
                oscillation_accel_z = Some([f32_le(body, payload), f32_le(body, payload + 4)]);
            }
            // research/xim ParticleInitializers.kt OscillationAccelerationSetup (X).
            SEC2_OPCODE_OSCILLATION_ACCEL_X if payload + 8 <= body.len() => {
                oscillation_accel_x = Some([f32_le(body, payload), f32_le(body, payload + 4)]);
            }
            // research/xim ParticleInitializers.kt OscillationAccelerationSetup (Y).
            SEC2_OPCODE_OSCILLATION_ACCEL_Y if payload + 8 <= body.len() => {
                oscillation_accel_y = Some([f32_le(body, payload), f32_le(body, payload + 4)]);
            }
            // BlendFuncInitializer: p0 @payload+0 — high nibble bit 0x01 = opaque, else 0x43
            // and 0x47 by the whole byte, else the low nibble selects (0x8 additive, 0x4 alpha
            // blend, 0x6 darken, 0x1/0x2 reverse-subtract).
            0x1E if payload < body.len() => {
                let p0 = body[payload];
                blend_byte = p0;
                fixed_alpha = (payload + 2 <= body.len())
                    .then(|| u16_le(body, payload))
                    .and_then(fixed_blend_alpha);
                blend = if (p0 >> 4) & BLEND_FUNC_OPAQUE_BIT != 0 {
                    ParticleBlend::Blend
                } else if p0 == BLEND_BYTE_SUBTRACT_43 {
                    ParticleBlend::Subtract
                } else if p0 == BLEND_BYTE_DARKEN_47 {
                    ParticleBlend::Darken
                } else {
                    match p0 & BLEND_FUNC_MODE_MASK {
                        0x8 => ParticleBlend::Additive,
                        0x1 | 0x2 => ParticleBlend::Subtract,
                        0x6 => ParticleBlend::Darken,
                        _ => ParticleBlend::Blend,
                    }
                };
            }
            SEC2_OPCODE_GROUND_SNAP => ground_snap = true,
            SEC2_OPCODE_GROUND_BLEND if payload + 2 <= body.len() => {
                ground_blend_word = Some(u16_le(body, payload));
            }
            // research/XIClient CYyGenerator.cpp CYyGenerator::ElemGenerate 0x4Cu — the audio
            // range of a sound generator (kind 0x3D); one table for every kind, so mesh
            // chunks that carry it parse identically.
            SOUND_SETUP_OPCODE if payload + 8 <= body.len() => {
                sound_far = f32_le(body, payload);
                sound_near = f32_le(body, payload + 4);
            }
            // research/XIClient CYyGenerator.cpp ElemGenerate case 0x6B — path_id char[4] plus
            // two zero words; only a sound elem consumes the resolved rail.
            SOUND_PATH_REF_OPCODE if payload + 12 <= body.len() => {
                sound_path_ref = Some([
                    body[payload],
                    body[payload + 1],
                    body[payload + 2],
                    body[payload + 3],
                ]);
            }
            SOUND_HEIGHT_ONCE_OPCODE => sound_height_weight = Some(1.0),
            SOUND_HEIGHT_IGNORED_OPCODE => sound_height_weight = Some(0.0),
            SOUND_KEEP_AUDIBLE_OPCODE => sound_keep_audible = true,
            _ => decoded = false,
        }
        blocks.push((
            GeneratorSection::Initializers,
            opcode,
            size_words,
            &body[payload..payload + block_len - 4],
            decoded,
        ));
        cursor += block_len;
    }

    // A slot that no transform allocated keeps the position target.
    let random_velocity = random_velocity_block.map(|(bound, slot)| RandomVelocity {
        bound,
        target: if Some(slot) == scale_allocation {
            TransformSlot::Scale
        } else if Some(slot) == rotation_allocation {
            TransformSlot::Rotation
        } else {
            TransformSlot::Position
        },
    });

    // Section 3 (body[0x78]) — per-frame updaters (same walk as
    // generator.rs::parse_cloud_generator). 0x27/0x28 TextureCoordinateUpdater UV
    // scroll; 0x03 VelocityAccelerator gravity (Vector3f at payload+0).
    let mut uv_scroll = [0.0f32; 2];
    let mut accel = None;
    let mut rotation_accel = None;
    let mut scale_accel = None;
    let mut oscillation_applier_x = None;
    let mut oscillation_applier_z = None;
    let mut oscillation_applier_y = None;
    let mut day_of_week_color = None;
    let mut moon_phase_color = None;
    let mut moon_phase_sprite = false;
    let mut rotation_updater = false;
    let mut rotation_track_applied = [false; 3];
    let mut uv_track_applied = [false; 2];
    let mut position_updater = false;
    let mut point_list_updater = false;
    let mut rumble_falloff = None;
    let mut screen_flash = None;
    let mut order_key_roll = None;
    let mut order_key_scale = None;
    let mut draw_distance_near = None;
    let mut draw_distance_far = None;
    let mut draw_distance_kill = false;
    let mut draw_distance_band = None;
    let mut weight_distance_band = None;
    let mut velocity_dampener = None;
    let mut velocity_rotator = None;
    let mut dampening_factor_applier = false;
    let mut velocity_rotation_updater = false;
    let mut weather_weighted = false;
    let mut color_transform_applier = false;
    let mut relight_slot = None;
    let mut child_emit_basic = false;
    let mut child_emit_full = false;
    let mut child_emit_billboard = false;
    let mut color_transform_modifier = None;
    let mut tod_color_driven = [false; TOD_COLOR_CHANNELS];
    let mut tod_scale_driven = [false; TOD_SCALE_AXES];
    let sec3_raw = u32_le(body, 0x78) as usize;
    if sec3_raw >= CHUNK_HEADER_LEN && sec3_raw - CHUNK_HEADER_LEN < body.len() {
        let mut cursor = sec3_raw - CHUNK_HEADER_LEN;
        while cursor + 4 <= body.len() {
            let cfg = u32_le(body, cursor);
            let opcode = (cfg & OPCODE_MASK) as u8;
            let size_words = ((cfg >> 8) & u32::from(SIZE_WORDS_MASK)) as usize;
            if opcode == OPCODE_END || size_words == 0 {
                break;
            }
            let block_len = size_words * 4;
            let payload = cursor + 4;
            if cursor + block_len > body.len() {
                break;
            }
            let mut decoded = true;
            match opcode {
                SEC3_OPCODE_POSITION => position_updater = true,
                SEC3_OPCODE_ROTATION_UPDATER => rotation_updater = true,
                SEC3_OPCODE_SCALE_UPDATER => scale_updater = true,
                0x27 if payload + 4 <= body.len() => uv_scroll[0] = f32_le(body, payload),
                0x28 if payload + 4 <= body.len() => uv_scroll[1] = f32_le(body, payload),
                // Payload: frequency, phase, and a third float the applier does not read.
                SEC3_OPCODE_OSCILLATION_APPLIER_X if payload + 12 <= body.len() => {
                    oscillation_applier_x = Some([
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ]);
                }
                SEC3_OPCODE_OSCILLATION_APPLIER_Z if payload + 12 <= body.len() => {
                    oscillation_applier_z = Some([
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ]);
                }
                SEC3_OPCODE_OSCILLATION_APPLIER_Y if payload + 12 <= body.len() => {
                    oscillation_applier_y = Some([
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ]);
                }
                0x03 if payload + 12 <= body.len() => {
                    accel = Some([
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ]);
                }
                // research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp
                // CYyGenerator::ElemIdle uses Get11FC to address separate transform allocations.
                SEC3_OPCODE_VELOCITY_ACCELERATOR_UNGATED_FIRST
                | SEC3_OPCODE_VELOCITY_ACCELERATOR_UNGATED_LAST
                    if payload + 12 <= body.len() =>
                {
                    let allocation = Some((cfg >> ALLOCATION_SHIFT) & ALLOCATION_MASK);
                    let target = if allocation == rotation_allocation {
                        Some(&mut rotation_accel)
                    } else if allocation == scale_allocation {
                        Some(&mut scale_accel)
                    } else if allocation == position_allocation {
                        Some(&mut accel)
                    } else {
                        None
                    };
                    if let Some(target) = target {
                        let value = target.get_or_insert([0.0; 3]);
                        for (axis, value) in value.iter_mut().enumerate() {
                            *value += f32_le(body, payload + axis * size_of::<f32>());
                        }
                    } else {
                        decoded = false;
                    }
                }
                // research/xim ParticleUpdaters.kt VelocityDampener: velocity is scaled
                // by dampeningFactor^dt, the factor from
                // SEC2_OPCODE_VELOCITY_DAMPENER_TRACK when present (particle_sim.rs).
                SEC3_OPCODE_VELOCITY_DAMPENER if payload + 8 <= body.len() => {
                    velocity_dampener = Some([f32_le(body, payload), f32_le(body, payload + 4)]);
                }
                // research/xim ParticleGeneratorParser.kt sec3Handler: the dampening-factor
                // ProgressValueUpdater: no payload, it samples
                // SEC2_OPCODE_VELOCITY_DAMPENER_TRACK per frame (particle_sim.rs).
                SEC3_OPCODE_DAMPENING_FACTOR => {
                    dampening_factor_applier = true;
                }
                // research/xim ParticleGeneratorParser.kt sec3Handler — ClockValueUpdater ToD
                // volume: no payload; the ambient mixer samples the sec2 0x68 track at the
                // full-day interpolation (zone_sfx.rs).
                SEC3_OPCODE_TOD_VOLUME_APPLIER => {}
                // [near, far, flags]. Only bit 0 of the flag word is read: some shipped
                // records hold 0x80000000 there.
                SEC3_OPCODE_DRAW_DISTANCE if payload + 8 <= body.len() => {
                    draw_distance_near = Some(f32_le(body, payload));
                    draw_distance_far = Some(f32_le(body, payload + 4));
                    draw_distance_kill = payload + 12 <= body.len()
                        && u32_le(body, payload + 8) & DRAW_DISTANCE_KILL_BIT != 0;
                }
                // Four distances and a flag word. No shipped record sets the flag, so it is
                // not read.
                SEC3_OPCODE_DRAW_DISTANCE_BAND if payload + 16 <= body.len() => {
                    draw_distance_band = Some(DrawDistanceBand::read(body, payload));
                }
                SEC3_OPCODE_WEIGHT_DISTANCE_BAND if payload + 16 <= body.len() => {
                    weight_distance_band = Some(DrawDistanceBand::read(body, payload));
                }
                // research/xim ParticleUpdaters.kt ColorTransformModifier: the per-frame
                // rate on the SEC2_OPCODE_COLOR_TRANSFORM_SETUP transform (particle_sim.rs).
                SEC3_OPCODE_COLOR_TRANSFORM_MODIFIER if payload + 8 <= body.len() => {
                    color_transform_modifier = Some([
                        i16::from_le_bytes([body[payload], body[payload + 1]]),
                        i16::from_le_bytes([body[payload + 2], body[payload + 3]]),
                        i16::from_le_bytes([body[payload + 4], body[payload + 5]]),
                        i16::from_le_bytes([body[payload + 6], body[payload + 7]]),
                    ]);
                }
                // research/xim ParticleGeneratorParser.kt sec3Handler: the scale.x/y/z
                // ProgressValueUpdaters: no payload, they sample the sec2 scale tracks at
                // life progress, which the render path already does from
                // def.scale_x_track/scale_y_track/scale_z_track, so the blocks arm nothing
                // and only consume.
                // research/xim ParticleGeneratorParser.kt sec3Handler — ProgressValueUpdater
                // position.x/y/z: no payload; each frame the bound sec2 0x21..0x23 track replaces
                // the channel (particle_draw applies it, key 0 seeded from the spawn value).
                SEC3_OPCODE_POSITION_X_APPLIER
                | SEC3_OPCODE_POSITION_Y_APPLIER
                | SEC3_OPCODE_POSITION_Z_APPLIER
                | SEC3_OPCODE_POSITION_X_DAY_APPLIER
                | SEC3_OPCODE_POSITION_Y_DAY_APPLIER
                | SEC3_OPCODE_POSITION_Z_DAY_APPLIER => {}
                SEC3_OPCODE_SCALE_PROGRESS_FIRST..=SEC3_OPCODE_SCALE_PROGRESS_LAST => {}
                // The rotation x/y/z track updaters: no payload; they arm the matching
                // sec2 0x24..0x26 track (see `rotation_tracks`).
                SEC3_OPCODE_ROTATION_PROGRESS_FIRST..=SEC3_OPCODE_ROTATION_PROGRESS_LAST => {
                    rotation_track_applied
                        [usize::from(opcode - SEC3_OPCODE_ROTATION_PROGRESS_FIRST)] = true;
                }
                // research/xim ParticleGeneratorParser.kt sec3Handler: the color.r/g/b
                // ProgressValueUpdaters: no payload, they sample the sec2 color tracks at
                // life progress, which the render path does from def.color_r/g/b_track, so
                // the blocks arm nothing and only consume.
                SEC3_OPCODE_COLOR_RGB_PROGRESS_FIRST..=SEC3_OPCODE_COLOR_RGB_PROGRESS_LAST => {}
                // research/xim ParticleGeneratorParser.kt sec3Handler: the specular
                // rotation.y/z and color.a ProgressValueUpdaters: no payload, they sample
                // the sec2 specular tracks. The engine does not model the specular
                // element, so the blocks arm nothing and only consume.
                SEC3_OPCODE_SPECULAR_ROT_Y_PROGRESS
                | SEC3_OPCODE_SPECULAR_ROT_Z_PROGRESS
                | SEC3_OPCODE_SPECULAR_COLOR_A_PROGRESS => {}
                // research/xim ParticleUpdaters.kt ColorTransformApplier: no payload —
                // color += (transform shr 7) * (0.5 * dt) per frame (particle_sim.rs).
                SEC3_OPCODE_COLOR_TRANSFORM_APPLIER => {
                    color_transform_applier = true;
                }
                SEC3_OPCODE_RELIGHT_COLOR => {
                    relight_slot = Some((cfg >> ALLOCATION_SHIFT) & ALLOCATION_MASK);
                }
                // research/xim ParticleUpdaters.kt ChildGeneratorBasicUpdater: no payload —
                // per frame the sec2 child generator emits with the parent particle's
                // position only (particle_sim.rs).
                SEC3_OPCODE_CHILD_GENERATOR_BASIC => {
                    child_emit_basic = true;
                }
                // research/xim ParticleUpdaters.kt ChildGeneratorUpdater at BillBoardType.None:
                // per-frame emission with the parent particle's full transform.
                SEC3_OPCODE_CHILD_GENERATOR => {
                    child_emit_full = true;
                }
                // research/xim ParticleUpdaters.kt ChildGeneratorUpdater at BillBoardType.XYZ.
                SEC3_OPCODE_CHILD_GENERATOR_BILLBOARD => {
                    child_emit_billboard = true;
                }
                // research/xim ParticleUpdaters.kt VelocityRotationUpdater: no payload —
                // collapses all velocity into +x and copies the particle's rotation into
                // the velocity rotation (particle_sim.rs).
                SEC3_OPCODE_VELOCITY_ROTATION_UPDATER => {
                    velocity_rotation_updater = true;
                }
                SEC3_OPCODE_WEATHER_WEIGHT => weather_weighted = true,
                SEC3_OPCODE_POINT_LIST_POSITION => point_list_updater = true,
                // research/xim ParticleUpdaters.kt VelocityRotator: the rotateAmount
                // added to the velocity rotation * (0.5 * dt) per frame (particle_sim.rs).
                SEC3_OPCODE_VELOCITY_ROTATOR if payload + 12 <= body.len() => {
                    velocity_rotator = Some([
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        f32_le(body, payload + 8),
                    ]);
                }
                // research/xim ParticleGeneratorParser.kt sec3Handler ClockValueUpdater
                // no payload; marks which 0x60..0x63 track drives its channel.
                0x3C..=0x3F => tod_color_driven[(opcode - 0x3C) as usize] = true,
                // No payload; arms the 0x64..0x66 time-of-day scale track for its axis. These
                // section-3 opcodes are unrelated to the section-2 0x40/0x41 initializers.
                SEC3_OPCODE_TOD_SCALE_X_APPLIER..=SEC3_OPCODE_TOD_SCALE_Z_APPLIER => {
                    tod_scale_driven[(opcode - SEC3_OPCODE_TOD_SCALE_X_APPLIER) as usize] = true;
                }
                // research/xim ParticleGeneratorParser.kt sec3Handler MoonPhaseSpriteSheetUpdater.
                0x45 => moon_phase_sprite = true,
                // research/xim ParticleUpdaters.kt SpriteSheetFrameUpdater: no payload
                // the flipbook frame advances across the particle's life, which the
                // engine's flipbook_index already does for every SpriteSheet (retail's
                // ElemIdle case 0x0D accumulator is the same sequence).
                SEC3_OPCODE_SPRITE_SHEET_FRAME => {}
                // research/xim ParticleUpdaters.kt NoOpParticleUpdater: no payload
                // retail's ElemIdle case 0x0E computes the keyframe progress as
                // 1.0 - (Life / field_114), the elapsed-life fraction the engine's
                // `progress` (age/life, particle_sim.rs) already is, so the block arms
                // nothing and only consumes.
                SEC3_OPCODE_NO_OP => {}
                // research/xim ParticleGeneratorParser.kt sec3Handler: the color.a
                // ProgressValueUpdater: no payload. It samples the sec2 alpha track at
                // life progress, which particle_draw already does from def.alpha_track, so
                // the block arms nothing and only consumes.
                SEC3_OPCODE_ALPHA_UPDATER => {}
                SEC3_OPCODE_UV_U_PROGRESS | SEC3_OPCODE_UV_V_PROGRESS => {
                    uv_track_applied[usize::from(opcode - SEC3_OPCODE_UV_U_PROGRESS)] = true;
                }
                SEC3_OPCODE_WEIGHTED_MESH_WEIGHT_FIRST..=SEC3_OPCODE_WEIGHTED_MESH_WEIGHT_LAST => {
                    weight_updaters[(opcode - SEC3_OPCODE_WEIGHTED_MESH_WEIGHT_FIRST) as usize] =
                        true;
                }
                // research/xim ParticleUpdaters.kt DayOfWeekColorUpdater: the zero u32
                // is at payload+0, then 8 RGBA quads (u8x4, 0..=255).
                0x4E if payload + 4 + 4 * DAYS_OF_WEEK <= body.len() => {
                    day_of_week_color =
                        Some(std::array::from_fn(|i| rgba_u8(body, payload + 4 + i * 4)));
                }
                // research/xim ParticleUpdaters.kt MoonPhaseColorUpdater: same shape,
                // 12 quads.
                0x4F if payload + 4 + 4 * MOON_PHASES <= body.len() => {
                    moon_phase_color =
                        Some(std::array::from_fn(|i| rgba_u8(body, payload + 4 + i * 4)));
                }
                // research/xim ParticleUpdaters.kt CameraShakeUpdater: near and far
                // always; shakeFactor only in the 4-word form (the opCodeSize == 4
                // branch).
                SEC3_OPCODE_CAMERA_SHAKE_UPDATER if payload + 8 <= body.len() => {
                    let shake_factor = if size_words == 4 && payload + 12 <= body.len() {
                        f32_le(body, payload + 8)
                    } else {
                        0.0
                    };
                    rumble_falloff = Some([
                        f32_le(body, payload),
                        f32_le(body, payload + 4),
                        shake_factor,
                    ]);
                }
                SEC3_OPCODE_SCREEN_FLASH if payload + SCREEN_FLASH_PAYLOAD_LEN <= body.len() => {
                    screen_flash = Some(ScreenFlash::read(&body[payload..]));
                }
                SEC3_OPCODE_ORDER_KEY_ROLL if payload + 8 <= body.len() => {
                    order_key_roll = Some(OrderKeyRoll {
                        per_key: f32_le(body, payload),
                        phase: f32_le(body, payload + 4),
                    });
                }
                SEC3_OPCODE_ORDER_KEY_SCALE if payload + 20 <= body.len() => {
                    order_key_scale = Some(OrderKeyScale {
                        base: [
                            f32_le(body, payload),
                            f32_le(body, payload + 4),
                            f32_le(body, payload + 8),
                        ],
                        threshold: f32_le(body, payload + 12),
                        slope: f32_le(body, payload + 16),
                    });
                }
                _ => decoded = false,
            }
            blocks.push((
                GeneratorSection::Updaters,
                opcode,
                size_words,
                &body[payload..payload + block_len - 4],
                decoded,
            ));
            cursor += block_len;
        }
    }

    let mut emit_cull = None;
    let mut emit_view_box = None;
    let mut association = None;
    let mut emission_rate_track = None;
    let mut clock_emission_rate_track = None;
    let mut clock_emission_rate_curve = KeyFrameCurve::Linear;
    let mut velocity_tracks = [None; 3];
    let mut velocity_track_curves = [KeyFrameCurve::Linear; 3];
    let mut rate_track: Option<ParticleRateTrack> = None;
    let mut rate_records = 0usize;
    let mut sec1_terminated = false;
    let sec1_raw = u32_le(body, 0x70) as usize;
    if sec1_raw >= CHUNK_HEADER_LEN && sec1_raw - CHUNK_HEADER_LEN < body.len() {
        let mut cursor = sec1_raw - CHUNK_HEADER_LEN;
        while cursor + 4 <= body.len() {
            let cfg = u32_le(body, cursor);
            let opcode = (cfg & OPCODE_MASK) as u8;
            let size_words = ((cfg >> 8) & u32::from(SIZE_WORDS_MASK)) as usize;
            if opcode == OPCODE_END {
                sec1_terminated = true;
                break;
            }
            if opcode == SEC1_OPCODE_EMISSION_RATE {
                rate_records += 1;
            }
            if size_words == 0 {
                break;
            }
            let block_len = size_words * 4;
            let payload = cursor + 4;
            if cursor + block_len > body.len() {
                break;
            }
            let mut decoded = true;
            match opcode {
                SEC1_OPCODE_EMIT_CULL if payload + 12 <= body.len() => {
                    emit_cull = Some(EmitCull {
                        max_distance: f32_le(body, payload),
                        min_distance: f32_le(body, payload + 4),
                        unlink_out_of_range: u32_le(body, payload + 8) & 1 != 0,
                    });
                }
                SEC1_OPCODE_EMIT_VIEW_BOX if size_words >= EMIT_VIEW_BOX_WORDS => {
                    let half = |axis: usize| f32_le(body, payload + 8 + 4 * axis);
                    emit_view_box = Some(EmitViewBox {
                        half_extent: [half(0), half(1), half(2)],
                        whole_depth: u32_le(body, payload + 20) & 2 != 0,
                    });
                }
                // FFXiMain.dll reference-november Setup handler 0x10049a10: zero, the keyframe
                // id, zero, then an unread float.
                SEC1_OPCODE_EMISSION_RATE if size_words >= EMISSION_RATE_MIN_WORDS => {
                    emission_rate_track = track_id(body, payload + 4);
                    if block_len == SEC1_RATE_TRACK_RECORD_LEN {
                        rate_track = Some(ParticleRateTrack {
                            track: DatId::from(body, payload + 4).0,
                            selector: body[payload + 8],
                            authored_initial_value: f32_le(body, payload + 12),
                            qualified: u32_le(body, payload) == 0,
                        });
                    }
                }
                // docs/generator-setup-0x17-clock-rate-reference-implement-084c-w511-20261225.json
                SEC1_OPCODE_CLOCK_EMISSION_RATE if size_words >= CLOCK_EMISSION_RATE_MIN_WORDS => {
                    clock_emission_rate_track = track_id(body, payload + 4);
                    clock_emission_rate_curve =
                        KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
                SEC1_OPCODE_VELOCITY_X_TRACK..=SEC1_OPCODE_VELOCITY_Z_TRACK
                    if size_words >= VELOCITY_TRACK_MIN_WORDS =>
                {
                    let axis = usize::from(opcode - SEC1_OPCODE_VELOCITY_X_TRACK);
                    velocity_tracks[axis] = track_id(body, payload + 4);
                    velocity_track_curves[axis] =
                        KeyFrameCurve::from_flags(u32_le(body, payload + 8));
                }
                SEC1_OPCODE_ASSOCIATION if payload + 4 <= body.len() => {
                    let cfg = u32_le(body, payload);
                    association = Some(AssociationFollow {
                        follow_position: cfg & ASSOCIATION_FOLLOW_POSITION_BIT != 0,
                        follow_facing: cfg & ASSOCIATION_FOLLOW_FACING_BIT != 0,
                        factor: (cfg >> ASSOCIATION_FOLLOW_RATE_SHIFT)
                            & ASSOCIATION_FOLLOW_RATE_SNAP,
                    });
                }
                _ => decoded = false,
            }
            blocks.push((
                GeneratorSection::Setup,
                opcode,
                size_words,
                &body[payload..payload + block_len - 4],
                decoded,
            ));
            cursor += block_len;
        }
    }

    if rate_records > 0 {
        let rate = rate_track.get_or_insert(ParticleRateTrack {
            track: [0; 4],
            selector: 0,
            authored_initial_value: 0.0,
            qualified: false,
        });
        rate.qualified &= rate_records == 1 && sec1_terminated;
    }

    let mut relife_on_expiry = false;
    let sec4_raw = u32_le(body, SEC4_OFFSET) as usize;
    if sec4_raw >= CHUNK_HEADER_LEN && sec4_raw - CHUNK_HEADER_LEN < body.len() {
        let mut cursor = sec4_raw - CHUNK_HEADER_LEN;
        while cursor + 4 <= body.len() {
            let cfg = u32_le(body, cursor);
            let opcode = (cfg & OPCODE_MASK) as u8;
            let size_words = ((cfg >> 8) & u32::from(SIZE_WORDS_MASK)) as usize;
            if opcode == OPCODE_END || size_words == 0 {
                break;
            }
            let payload = cursor + 4;
            let block_len = size_words * 4;
            if cursor + block_len > body.len() {
                break;
            }
            if opcode == SEC4_OPCODE_EMIT_CHILD && payload + 8 <= body.len() {
                if let Some(slot) = emit_child_ids.get_mut(emit_child_count) {
                    *slot = Some([
                        body[payload + 4],
                        body[payload + 5],
                        body[payload + 6],
                        body[payload + 7],
                    ]);
                    emit_child_count += 1;
                }
            }
            let decoded = opcode == SEC4_OPCODE_RELIFE || opcode == SEC4_OPCODE_EMIT_CHILD;
            relife_on_expiry |= opcode == SEC4_OPCODE_RELIFE;
            blocks.push((
                GeneratorSection::ElementDie,
                opcode,
                size_words,
                &body[payload..payload + block_len - 4],
                decoded,
            ));
            cursor += block_len;
        }
    }

    let mut rotation_tracks = rotation_track_ids;
    for (track, applied) in rotation_tracks.iter_mut().zip(rotation_track_applied) {
        if !applied {
            *track = None;
        }
    }
    let mut uv_tracks = uv_track_ids;
    for (track, applied) in uv_tracks.iter_mut().zip(uv_track_applied) {
        if !applied {
            *track = None;
        }
    }

    Ok(Some((
        GeneratorSections {
            frames_per_emission,
            particles_per_emission,
            emission_variance,
            source_clock: ParticleSourceClock {
                age: f32_le(body, SOURCE_AGE_OFFSET),
                countdown: f32_le(body, SOURCE_COUNTDOWN_OFFSET),
                window: u16_le(body, SOURCE_WINDOW_OFFSET) as i16,
            },
            rate_track,
            mesh_id,
            mesh_kind,
            base_position,
            max_life_frames,
            life_variance_frames,
            camera_billboard,
            billboard,
            camera_relative: follow_camera || camera_attached_base,
            follow_camera,
            camera_attached_base,
            element_projection,
            euler_zyx,
            scale_after_rotation,
            movement_streak,
            draw_basis,
            position_variance,
            spherical_full,
            continuous,
            auto_run,
            batched,
            attach_type,
            attach_mode,
            attach_eid,
            attach_target_reference,
            attach_position_fit,
            attach_model_fit,
            position_fit_factor,
            model_fit_factor,
            init_scale,
            single_scale_variance,
            scale_variance,
            init_color,
            color_variance,
            brightness_variance,
            color_transform,
            color_transform_variance,
            color_transform_applier,
            color_transform_modifier,
            init_velocity,
            velocity_variance,
            relative_velocity,
            relative_velocity_variance,
            reverse_displacement,
            rotation_variance,
            init_rotation,
            incremental_rotation,
            blend,
            blend_byte,
            ignore_texture_alpha,
            fog_enabled,
            area,
            lit,
            draw_priority,
            sort_offset,
            projection_bias,
            depth_write,
            position_x_track,
            position_y_track,
            position_z_track,
            position_track_curves,
            position_track_day,
            weight_flags,
            weight_updaters,
            weighted_mesh_weight_tracks,
            tod_volume_track,
            tod_volume_curve,
            rotation_tracks,
            rotation_track_curves,
            scale_x_track,
            scale_y_track,
            scale_z_track,
            scale_track_curves,
            alpha_track,
            alpha_track_curve,
            color_r_track,
            color_g_track,
            color_b_track,
            color_track_curves,
            day_of_week_color,
            moon_phase_color,
            tod_color_tracks,
            tod_color_driven,
            tod_color_track_curves,
            tod_color_track_repeats,
            tod_scale_tracks,
            tod_scale_driven,
            tod_scale_track_curves,
            tod_scale_track_repeats,
            moon_phase_sprite,
            uv_scroll,
            uv_tracks,
            uv_track_curves,
            accel,
            rotation_accel,
            scale_accel,
            emit_cull,
            emit_view_box,
            association,
            emission_rate_track,
            clock_emission_rate_track,
            clock_emission_rate_curve,
            velocity_tracks,
            velocity_track_curves,
            foot_mark,
            oscillation,
            parent_position_copy,
            parent_attach_frame,
            parent_velocity,
            child_generator,
            immediate_generators,
            child_generator_3,
            child_emit_basic,
            child_emit_full,
            child_emit_billboard,
            oscillation_accel_z,
            oscillation_accel_x,
            oscillation_accel_y,
            oscillation_applier_x,
            oscillation_applier_z,
            oscillation_applier_y,
            rotation_velocity,
            rotation_velocity_variance,
            rotation_updater,
            position_updater,
            scale_velocity,
            scale_updater,
            scale_velocity_variance,
            relife_on_expiry,
            specular_element,
            birth_frame,
            specular,
            // The projected class takes the static-mesh case before the distortion class does.
            distortion_model: distortion_model_flag
                && !(zone_projected_flag && kind_byte == LinkedDataKind::STATIC_MESH)
                && matches!(
                    kind_byte,
                    LinkedDataKind::STATIC_MESH
                        | LinkedDataKind::WEIGHTED_MESH
                        | LinkedDataKind::RING_MESH
                ),
            zone_projected: zone_projected_flag && kind_byte == LinkedDataKind::STATIC_MESH,
            ground_snap,
            ground_blend_word,
            fixed_blend_alpha: fixed_alpha,
            specular_rot_y_track,
            rumble_track,
            rumble_scale,
            rumble_falloff,
            screen_flash,
            draw_distance_near,
            draw_distance_far,
            draw_distance_kill,
            draw_distance_band,
            weight_distance_band,
            haze_offset,
            ring,
            environment_lit,
            environment_relit: saved_color_slot.is_some() && relight_slot == saved_color_slot,
            parent_rotate,
            parent_color,
            parent_scale,
            velocity_dampener_track,
            velocity_dampener_curve,
            dampening_factor_applier,
            velocity_dampener,
            flipped_order_key,
            order_key_roll,
            order_key_scale,
            velocity_rotator,
            velocity_rotation_updater,
            weather_weighted,
            random_velocity,
            point_spawn,
            child_generator_2,
            specular_rot_z_track,
            specular_color_a_track,
            parent_rotate_add,
            parent_scale_add,
            parent_life,
            linger_for_children,
            batching_setup,
            parent_tex_coord,
            point_list_updater,
            point_list_position,
            velocity_y_track,
            specular_rot_x_track,
            specular_color_g_track,
            kind_byte,
            emit_child_ids,
            sound_far,
            sound_near,
            sound_path_ref,
            sound_height_weight,
            sound_keep_audible,
        },
        blocks,
    )))
}

pub(crate) const LINKED_DATA_SOUND: u8 = LinkedDataKind::AUDIO;

// research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::ElemGenerate 0x4Cu —
// initializer 0x4C is the sound elem's setup: `s_far = fpos[1]`, `s_near = fpos[2]`, and
// `s_width = 0.0` unconditionally, so the third shipped word (non-zero in 22 of the 5,895
// generators) is discarded rather than read.
const SOUND_SETUP_OPCODE: u8 = 0x4C;

// research/XIClient CYyGenerator.cpp ElemGenerate case 0x6B — a sound elem binds its attenuation
// origin to an Sph rail resource (ResourceType.h `Sph = 74`): at every update the resolved
// CMoSphRes's nearest point to the camera eye replaces the generator position. The two trailing
// words are zero in every shipped use.
const SOUND_PATH_REF_OPCODE: u8 = 0x6B;

// The flags of a sound, without operands (docs/charts/effects-sound-rail-and-height.md).
const SOUND_KEEP_AUDIBLE_OPCODE: u8 = 0x8A;
const SOUND_HEIGHT_ONCE_OPCODE: u8 = 0x92;
const SOUND_HEIGHT_IGNORED_OPCODE: u8 = 0x9E;

/// A 0x05 Generator whose setup links a 0x3D `Sep` — a placed sound emitter rather than a
/// particle. [`ParticleGeneratorDef::parse`] rejects the same chunks, so the two views
/// never overlap.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SoundGeneratorDef {
    pub sep_id: [u8; 4],
    pub base_position: [f32; 3],

    /// Retail's `CYySoundElem::s_far` / `s_near`. A shipped 0.0 is not "silent" — Calc3D
    /// substitutes the class defaults (CYySepRes.cpp CYySepRes::Calc3D), which 591 generators rely on.
    pub far: f32,
    pub near: f32,

    /// CYyGenerator.cpp CYyGenerator::Idle — the re-emission period is
    /// `frames_per_emission + uirand(emission_variance)`.
    pub frames_per_emission: f32,
    pub emission_variance: f32,

    pub auto_run: bool,

    /// CYyGenerator.cpp CYyGenerator::IsNever `IsNever()` — `flags & 0x400` (continuous) or a zero
    /// life. Such a generator never runs the timed emission loop at all: :2789-2794 emits a
    /// single elem and only re-emits once that one is gone.
    pub continuous: bool,
    pub max_life_frames: f32,

    pub attach_type: AttachType,
    // The rest of the attach word and the fit factors, read as for `ParticleGeneratorDef`. An
    // attached sound sounds from the attach frame a particle with the same values uses.
    pub attach_mode: u8,
    pub attach_eid: u8,
    pub attach_target_reference: u8,
    pub attach_position_fit: u8,
    pub attach_model_fit: u8,
    pub position_fit_factor: f32,
    pub model_fit_factor: f32,
    /// Section 1 updater 0x11, as [`ParticleGeneratorDef::association`]. A sound without it
    /// keeps the attach frame it started in.
    pub association: Option<AssociationFollow>,

    /// sec2 0x68 with section-3 0x43: the keyframe track that gives the sound's volume, 0 to 1,
    /// at the Vana'diel day fraction. Every shipped record has both opcodes
    /// (docs/zone-sound-volume-track-reference-implement-084c-w511-20261225.json).
    pub tod_volume_track: Option<[u8; 4]>,
    pub tod_volume_curve: KeyFrameCurve,

    /// Section 1 updater 0x17, as [`ParticleGeneratorDef::clock_emission_rate_track`].
    pub clock_emission_rate_track: Option<[u8; 4]>,
    pub clock_emission_rate_curve: KeyFrameCurve,

    /// sec2 0x6B — the Sph rail resource (chunk kind 0x4A) whose nearest point to the camera eye
    /// is this emitter's attenuation origin ([`crate::sound_rail::SoundRail`]). Without the
    /// resource the sound stays at the generator origin.
    pub path_ref: Option<[u8; 4]>,

    /// The factor that sec2 0x92 (1) or 0x9E (0) puts on the height difference of the distance.
    /// `None` leaves the choice to the attachment: 3 for an attached sound, 1 for any other.
    pub height_weight: Option<f32>,

    /// sec2 0x8A: past `far` the sound stays at the lowest volume index instead of ending.
    pub keep_audible: bool,
}

impl SoundGeneratorDef {
    pub fn parse(body: &[u8]) -> Result<Option<Self>> {
        Self::parse_reporting(body, &mut |_, _, _| {})
    }

    pub fn parse_reporting(body: &[u8], sink: GeneratorOpcodeSink<'_>) -> Result<Option<Self>> {
        Self::parse_detailed(body, &mut |section, opcode, _size_words, _args, outcome| {
            sink(section, opcode, outcome)
        })
    }

    pub fn parse_detailed(body: &[u8], sink: GeneratorBlockSink<'_>) -> Result<Option<Self>> {
        let Some((sections, blocks)) = parse_sections(body)? else {
            return Ok(None);
        };
        if sections.kind_byte != LinkedDataKind::AUDIO {
            return Ok(None);
        }
        flush_blocks(sink, &blocks);
        Ok(Some(Self::from_sections(&sections)))
    }

    fn from_sections(s: &GeneratorSections) -> Self {
        Self {
            sep_id: s.mesh_id,
            base_position: s.base_position,
            far: s.sound_far,
            near: s.sound_near,
            frames_per_emission: s.frames_per_emission,
            emission_variance: s.emission_variance,
            auto_run: s.auto_run,
            continuous: s.continuous,
            max_life_frames: s.max_life_frames,
            attach_type: s.attach_type,
            attach_mode: s.attach_mode,
            attach_eid: s.attach_eid,
            attach_target_reference: s.attach_target_reference,
            attach_position_fit: s.attach_position_fit,
            attach_model_fit: s.attach_model_fit,
            position_fit_factor: s.position_fit_factor,
            model_fit_factor: s.model_fit_factor,
            association: s.association,
            tod_volume_track: s.tod_volume_track,
            tod_volume_curve: s.tod_volume_curve,
            clock_emission_rate_track: s.clock_emission_rate_track,
            clock_emission_rate_curve: s.clock_emission_rate_curve,
            path_ref: s.sound_path_ref,
            height_weight: s.sound_height_weight,
            keep_audible: s.sound_keep_audible,
        }
    }

    pub fn is_placed(&self) -> bool {
        self.base_position != [0.0, 0.0, 0.0]
    }

    /// CYyGenerator.cpp CYyGenerator::IsNever + :2789-2794 — a "never" generator holds exactly one live
    /// elem and re-emits only once it is gone, instead of running the timed emission loop.
    pub fn is_singleton(&self) -> bool {
        self.continuous || self.max_life_frames == 0.0
    }
}

/// A 0x05 Generator whose setup kind is 0x23, 0x2C, 0x5A or 0x5C. The setup, timing and attach
/// words parse as for any generator; [`ElementClass::outcome`] says what an emission does.
/// [`ParticleGeneratorDef::parse`] declines the same chunks (mirrors [`SoundGeneratorDef`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ElementGeneratorDef {
    pub class: ElementClass,
    /// The four-character name in the setup record. 0x23, 0x2C and 0x5A look it up as a resource
    /// of their own kind. 0x5C names `damv` but looks nothing up.
    pub linked_id: [u8; 4],
    pub base_position: [f32; 3],
    pub frames_per_emission: f32,
    pub emission_variance: f32,
    pub auto_run: bool,
    pub continuous: bool,
    pub max_life_frames: f32,
    pub attach_type: AttachType,
    pub attach_mode: u8,
    pub attach_eid: u8,
    pub attach_target_reference: u8,
    pub attach_position_fit: u8,
    pub attach_model_fit: u8,
    pub position_fit_factor: f32,
    pub model_fit_factor: f32,
}

impl ElementGeneratorDef {
    pub fn parse(body: &[u8]) -> Result<Option<Self>> {
        Self::parse_detailed(body, &mut |_, _, _, _, _| {})
    }

    pub fn parse_detailed(body: &[u8], sink: GeneratorBlockSink<'_>) -> Result<Option<Self>> {
        let Some((sections, blocks)) = parse_sections(body)? else {
            return Ok(None);
        };
        let Some(LinkedDataKind::Element(class)) = LinkedDataKind::from_byte(sections.kind_byte)
        else {
            return Ok(None);
        };
        flush_blocks(sink, &blocks);
        Ok(Some(Self {
            class,
            linked_id: sections.mesh_id,
            base_position: sections.base_position,
            frames_per_emission: sections.frames_per_emission,
            emission_variance: sections.emission_variance,
            auto_run: sections.auto_run,
            continuous: sections.continuous,
            max_life_frames: sections.max_life_frames,
            attach_type: sections.attach_type,
            attach_mode: sections.attach_mode,
            attach_eid: sections.attach_eid,
            attach_target_reference: sections.attach_target_reference,
            attach_position_fit: sections.attach_position_fit,
            attach_model_fit: sections.attach_model_fit,
            position_fit_factor: sections.position_fit_factor,
            model_fit_factor: sections.model_fit_factor,
        }))
    }
}

/// A 0x05 Generator whose setup links a 0x22 `Distortion` — a screen-space haze/smear element
/// rather than a particle. [`ParticleGeneratorDef::parse`] rejects the same chunks, so the two
/// views never overlap (mirrors [`SoundGeneratorDef`]).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DistortionGeneratorDef {
    pub base_position: [f32; 3],

    /// CYyGenerator.cpp Idle — re-emission period `frames_per_emission + uirand(emission_variance)`.
    pub frames_per_emission: f32,
    pub emission_variance: f32,

    pub auto_run: bool,
    pub continuous: bool,
    pub max_life_frames: f32,

    /// sec2 0x32 HazeOffsetInitializer's authored offset (g142: 0.02). One scalar covering both draw
    /// axes: retail translates this element's final draw along its first and second axis together and
    /// leaves the sampling coordinates alone, so it is neither a horizontal-only bias nor a pixel amount
    /// (docs/screen-distortion-research-20261202.md).
    pub haze_offset: f32,

    /// sec2 0x2D KeyFrameValueSetup — the alpha track over life (g142 binds k143: 0 -> 0.48 hold ->
    /// 0.01), sampled linearly and kept in 8 bits. It fades how much displaced scene shows; in that
    /// authored path it never scales the haze translation. The stored byte/255 value reaches the fan
    /// undoubled; the fan stage's 4x makes 0.502 full strength.
    pub envelope_track: Option<[u8; 4]>,

    pub attach_type: AttachType,

    /// The same sections read as a mesh generator, for the placement, attachment and authored scale a
    /// haze field shares with every other element. NOT its geometry: type 0x22 draws the built-in
    /// footprint in `kuluu-render-gfx/src/distortion_pass.rs FOOTPRINT_LOCAL` and never resolves the linked
    /// name as a mesh or image (same record — "the retail resolver deliberately bypasses named-resource
    /// lookup for this element type").
    pub generator_view: ParticleGeneratorDef,
}

impl DistortionGeneratorDef {
    pub fn parse(body: &[u8]) -> Result<Option<Self>> {
        Self::parse_reporting(body, &mut |_, _, _| {})
    }

    pub fn parse_reporting(body: &[u8], sink: GeneratorOpcodeSink<'_>) -> Result<Option<Self>> {
        Self::parse_detailed(body, &mut |section, opcode, _size_words, _args, outcome| {
            sink(section, opcode, outcome)
        })
    }

    pub fn parse_detailed(body: &[u8], sink: GeneratorBlockSink<'_>) -> Result<Option<Self>> {
        let Some((sections, blocks)) = parse_sections(body)? else {
            return Ok(None);
        };
        if sections.kind_byte != LinkedDataKind::DISTORTION {
            return Ok(None);
        }
        flush_blocks(sink, &blocks);
        Ok(Some(Self::from_sections(&sections)))
    }

    fn from_sections(s: &GeneratorSections) -> Self {
        Self {
            base_position: s.base_position,
            frames_per_emission: s.frames_per_emission,
            emission_variance: s.emission_variance,
            auto_run: s.auto_run,
            continuous: s.continuous,
            max_life_frames: s.max_life_frames,
            haze_offset: s.haze_offset.unwrap_or(0.0),
            envelope_track: s.alpha_track,
            attach_type: s.attach_type,
            generator_view: ParticleGeneratorDef::from_sections(s),
        }
    }

    pub fn is_placed(&self) -> bool {
        self.base_position != [0.0, 0.0, 0.0]
    }
}

/// A 0x05 Generator whose setup links a 0x39 `LensFlare` chain. [`ParticleGeneratorDef::parse`]
/// declines the same chunks, so the two views never overlap (mirrors [`DistortionGeneratorDef`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensFlareGeneratorDef {
    /// The linked 0x21 sprite sheet (Selbina weat/fine: `lf02`). Each of its meshes anchors one
    /// or more flare quads along the sun axis.
    pub sheet_id: [u8; 4],

    /// sec2 0x16 colour, byte/255. Selbina fine/lf02 authors `80808080`, the same value the
    /// reference's flare draw carries as its stage-1 TEXTUREFACTOR.
    pub texture_factor: [f32; 4],

    /// `Sun` for the sun's chain. A weather can also ship a `Moon` chain: Selbina's moon halo
    /// `molf` links a 0x39 sheet in the same weat/<weather> directory.
    pub attach_type: AttachType,

    /// sec3 0x4E and 0x4F tables, each a 2x modulate of the generator colour. Selbina's `kas1`
    /// authors a zero alpha for every moon phase but the three around full, so its halo shows
    /// only then.
    pub day_of_week_color: Option<[[f32; 4]; DAYS_OF_WEEK]>,
    pub moon_phase_color: Option<[[f32; 4]; MOON_PHASES]>,

    /// The sec2 0x63 keyframe track that sec3 0x3F arms: it multiplies the colour's alpha, sampled
    /// at the Vana'diel day fraction.
    pub tod_alpha_track: Option<[u8; 4]>,
}

impl LensFlareGeneratorDef {
    pub fn parse(body: &[u8]) -> Result<Option<Self>> {
        let Some((sections, blocks)) = parse_sections(body)? else {
            return Ok(None);
        };
        if sections.kind_byte != LinkedDataKind::LENS_FLARE {
            return Ok(None);
        }
        let args = |section, opcode| {
            blocks
                .iter()
                .find(|(s, o, ..)| *s == section && *o == opcode)
                .map(|&(_, _, _, args, _)| args)
        };
        let table = |opcode| args(GeneratorSection::Updaters, opcode);
        let tod_alpha_armed = args(GeneratorSection::Updaters, 0x3F).is_some();
        Ok(Some(Self {
            sheet_id: sections.mesh_id,
            texture_factor: sections.init_color,
            attach_type: sections.attach_type,
            day_of_week_color: table(0x4E)
                .filter(|a| a.len() >= 4 + 4 * DAYS_OF_WEEK)
                .map(|a| std::array::from_fn(|i| rgba_u8(a, 4 + i * 4))),
            moon_phase_color: table(0x4F)
                .filter(|a| a.len() >= 4 + 4 * MOON_PHASES)
                .map(|a| std::array::from_fn(|i| rgba_u8(a, 4 + i * 4))),
            tod_alpha_track: args(GeneratorSection::Initializers, 0x63)
                .filter(|a| tod_alpha_armed && a.len() >= 8)
                .and_then(|a| track_id(a, 4)),
        }))
    }
}

/// The base value of the keyframe track a sec2 0x82 block binds. The sec3 0x5F element
/// multiplies each track sample by it, so it scales both vibration and camera shake. The sec3
/// 0x60 screen flash weights its colour by the same rule (FFXiMain.dll 30261102_0 0x1003C7D0).
///
/// The value depends on whether the effect involves the local player. It is fixed when the
/// generator spawns. Comet (flags 0, other scale 0) cast by the player samples at full
/// value. Quake (flags 2, other scale 0.1) on a monster samples at a tenth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RumbleScale {
    /// The base value on the branch that does not give 1.0. Zero there means 0.5 when bit 0
    /// is clear and 1.0 when it is set.
    pub other_scale: f32,
    /// Bit 0 swaps the two branches. Bit 1 ignores the caster; bit 2 ignores the target.
    pub flags: u32,
}

impl RumbleScale {
    /// The base value of a block whose last two words are absent: full strength.
    pub const FULL: Self = Self {
        other_scale: 0.0,
        flags: 0,
    };

    /// The base value for an effect whose caster or target is (or is not) the local player.
    pub fn base_value(self, caster_is_local: bool, target_is_local: bool) -> f32 {
        let involved =
            (self.flags & 2 == 0 && caster_is_local) || (self.flags & 4 == 0 && target_is_local);
        let other = |unset: f32| {
            if self.other_scale == 0.0 {
                unset
            } else {
                self.other_scale
            }
        };
        match (self.flags & 1 != 0, involved) {
            (true, true) => other(1.0),
            (true, false) | (false, true) => 1.0,
            (false, false) => other(0.5),
        }
    }
}

/// The sec3 0x60 updater: each frame the element adds its colour to the frame's additive screen
/// colour, weighted by where it sits on screen and by its camera distance.
///
/// Static read of FFXiMain.dll 30261102_0 (element update 0x1004A980, op 0x60 block 0x1004ABD3);
/// docs/screen-flash-sec3-0x60-observations-20261220.json.
/// The payload is six words. The weight rule is the one [`RumbleScale`] describes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenFlash {
    /// Full weight inside this camera-to-element distance.
    pub near: f32,
    /// Zero weight beyond this camera-to-element distance or view depth.
    pub far: f32,
    /// Full weight inside this squared distance from the screen centre, in virtual pixels.
    pub inner_r2: f32,
    /// Zero weight beyond this squared distance from the screen centre.
    pub outer_r2: f32,
    /// The words 5 and 6 multiplier: full for flags bit 0 with a zero value.
    pub weight: RumbleScale,
}

const SCREEN_FLASH_PAYLOAD_LEN: usize = 24;

impl ScreenFlash {
    fn read(payload: &[u8]) -> Self {
        Self {
            near: f32_le(payload, 0),
            far: f32_le(payload, 4),
            inner_r2: f32_le(payload, 8),
            outer_r2: f32_le(payload, 12),
            weight: RumbleScale {
                other_scale: f32_le(payload, 16),
                flags: u32_le(payload, 20),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyFrameTrack {
    pub points: Vec<(f32, f32)>,
    /// How the binding samples the keys; from the sec2 setup record's flags word.
    pub curve: KeyFrameCurve,
}

impl KeyFrameTrack {
    // research/xim ParticleKeyFrameValueSection.read: (time, value) f32 pairs from the chunk body,
    // terminated by an entry whose time == 1.0.
    pub fn parse(body: &[u8]) -> Self {
        let mut points = Vec::new();
        let mut o = 0;
        while o + 8 <= body.len() {
            let t = f32_le(body, o);
            let v = f32_le(body, o + 4);
            points.push((t, v));
            o += 8;
            if t >= 1.0 {
                break;
            }
        }
        Self {
            points,
            curve: KeyFrameCurve::Linear,
        }
    }

    pub fn sample(&self, progress: f32) -> f32 {
        self.sample_from(progress, None)
    }

    // research/xim ParticleKeyFrameData.getCurrentValue. `initial` overrides the value of the very
    // first keyframe when interpolating the opening segment (a ProgressValueUpdater seeds the curve
    // with the particle's initial channel value, e.g. its starting scale).
    pub fn sample_from(&self, progress: f32, initial: Option<f32>) -> f32 {
        self.sample_curve(self.curve, progress, initial)
    }

    /// Samples the track at `progress` with the interpolation `curve` selects between the
    /// two keys that bracket it. `initial` replaces the value of key 0 in the opening segment.
    ///
    /// The eased curve is FFXiMain.dll's (reference-november samplers 0x100546f0 and
    /// 0x100547a0, spec `docs/particle-position-track-spec-20261206.md`). With
    /// `f = (progress - t0) / (t1 - t0)`, the key-1 weight is `2f^2` while `f < 0.5` and
    /// `1 - 2(1 - f)^2` after: a quadratic ease-in-out inside each segment.
    pub fn sample_curve(&self, curve: KeyFrameCurve, progress: f32, initial: Option<f32>) -> f32 {
        // FM-C3 samplers: the reference clamps progress to [0, 1] before sampling.
        let progress = progress.clamp(0.0, 1.0);
        match self.points.as_slice() {
            [] => 0.0,
            [single] => single.1,
            pts => {
                if progress >= 1.0 {
                    return pts.last().unwrap().1;
                }
                let next = pts
                    .iter()
                    .position(|&(t, _)| t > progress)
                    .unwrap_or(pts.len() - 1);
                let next = next.max(1);
                let (pt, pv) = pts[next - 1];
                let (nt, nv) = pts[next];
                let pv = match initial {
                    Some(i) if next - 1 == 0 => i,
                    _ => pv,
                };
                let span = nt - pt;
                if span.abs() < 1e-9 {
                    // FM-C3 samplers.linear: a zero-length segment returns the next key's value.
                    return match curve {
                        KeyFrameCurve::Linear => nv,
                        KeyFrameCurve::Eased => pv,
                    };
                }
                let f = (progress - pt) / span;
                let w = match curve {
                    KeyFrameCurve::Linear => f,
                    KeyFrameCurve::Eased if f < 0.5 => 2.0 * f * f,
                    KeyFrameCurve::Eased => 1.0 - 2.0 * (1.0 - f) * (1.0 - f),
                };
                // This form keeps a flat segment exact, and an emission rate depends on that:
                // `trunc(60 / rate)` drops by one for a rate a rounding step above 30.
                pv + w * (nv - pv)
            }
        }
    }
}

/// How a sec2 KeyFrameValueSetup track interpolates between keys.
///
/// The setup record's flags word (payload + 8) selects it: FFXiMain.dll (reference-november)
/// track appliers test `flags & 0xF` and call the eased sampler when the nibble is nonzero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyFrameCurve {
    #[default]
    Linear,
    Eased,
}

impl KeyFrameCurve {
    pub fn from_flags(flags: u32) -> Self {
        if flags & 0xF == 0 {
            Self::Linear
        } else {
            Self::Eased
        }
    }
}

const TOD_REPEAT_SHIFT: u32 = 5;
const TOD_REPEAT_MASK: u32 = 0x1FF;

/// The number of times a time-of-day track repeats in one Vana'diel day, from bits 5..13 of its
/// setup record's flags word; 0 plays it once over the day. The reference samples such a track
/// at `fmod(day_fraction * count, 1.0)`
/// (docs/environment-audit-day-fraction-units-implement-5f9d-w60-20261228.json).
pub fn tod_repeat_count(flags: u32) -> u16 {
    ((flags >> TOD_REPEAT_SHIFT) & TOD_REPEAT_MASK) as u16
}

fn track_id(b: &[u8], off: usize) -> Option<[u8; 4]> {
    let id = DatId::from(b, off);
    (!id.is_zero()).then_some(id.0)
}

#[inline]
fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

#[inline]
fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
fn f32_le(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    // Build a generator body matching the real layout: header at 0x64, section-2 offset word at
    // body[0x74] (value = body_index + 0x10), then the initializer opcode stream. `flags` is the
    // whole u32 at body[0x68] — particle count in the low 9 bits, gen flags above it.
    pub(crate) fn build(sec2: &[u8], frames_per_em: u16, flags: u32) -> Vec<u8> {
        build_attached(sec2, frames_per_em, flags, 0, 0)
    }

    pub(crate) fn build_attached(
        sec2: &[u8],
        frames_per_em: u16,
        flags: u32,
        attach_flags: u16,
        additional_attach: u16,
    ) -> Vec<u8> {
        let mut body = vec![0u8; GENERATOR_HEADER_LEN];
        body[0x00..0x02].copy_from_slice(&attach_flags.to_le_bytes());
        body[0x02..0x04].copy_from_slice(&additional_attach.to_le_bytes());
        body[0x66..0x68].copy_from_slice(&(frames_per_em - 1).to_le_bytes());
        body[GEN_FLAGS_OFFSET..GEN_FLAGS_OFFSET + 4].copy_from_slice(&flags.to_le_bytes());
        let sec2_body_index = GENERATOR_HEADER_LEN;
        body[0x74..0x78].copy_from_slice(&((sec2_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(sec2);
        body
    }

    /// The four zero bytes that terminate section 2's opcode walk.
    pub(crate) const SEC2_TERMINATOR: [u8; 4] = [0u8; 4];

    pub(crate) fn op(opcode: u8, size_words: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![opcode, size_words, 0, 0];
        v.extend_from_slice(payload);
        v.resize(size_words as usize * 4, 0);
        v
    }

    /// The block-relative offset of the StandardParticleSetup linked-data-kind byte:
    /// the 4-word chunk header plus the 29th payload byte (research/xim
    /// ParticleGeneratorSettings.kt LinkedDataType).
    pub(crate) const LINKED_DATA_KIND_OFFSET: usize = 4 + 29;

    /// A StandardParticleSetup block whose linked-data-kind byte selects `kind`;
    /// every other byte is zero.
    pub(crate) fn setup_with_link(kind: u8) -> Vec<u8> {
        let mut setup = op(OPCODE_STANDARD_SETUP, 12, &[]);
        setup[LINKED_DATA_KIND_OFFSET] = kind;
        setup
    }

    /// A generator whose section-3 stream carries the celestial updaters: the moon-phase
    /// sprite-sheet marker when `moon_phase_sprite`, then the day-of-week and moon-phase color
    /// tables (each an expectZero32 followed by RGBA u8 quads).
    pub(crate) fn celestial_generator_body(
        moon_phase_sprite: bool,
        day_of_week: &[[u8; 4]; DAYS_OF_WEEK],
        moon_phase: &[[u8; 4]; MOON_PHASES],
    ) -> Vec<u8> {
        let sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_at = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_at + 0x10) as u32).to_le_bytes());

        let table = |opcode: u8, quads: &[[u8; 4]]| {
            let mut p = vec![0u8; 4];
            p.extend(quads.iter().flatten());
            let size_words = (4 + p.len()).div_ceil(4) as u8;
            op(opcode, size_words, &p)
        };
        let mut sec3 = Vec::new();
        if moon_phase_sprite {
            sec3.extend(op(0x45, 1, &[]));
        }
        sec3.extend(table(0x4E, day_of_week));
        sec3.extend(table(0x4F, moon_phase));
        body.extend_from_slice(&sec3);
        body
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::*;
    use super::*;

    #[test]
    fn parses_particle_generator_header_and_setup() {
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        // billboard XYZ
        setup[4] = 0x01;
        // mesh id at payload+8 (payload = cursor+4 = setup index 4)
        setup[4 + 8..4 + 12].copy_from_slice(b"kir1");
        // base position y at payload+20
        setup[4 + 20..4 + 24].copy_from_slice(&0.2f32.to_le_bytes());
        // max life u16 at payload+30
        setup[4 + 30..4 + 32].copy_from_slice(&36u16.to_le_bytes());

        let mut sec2 = setup;
        sec2.extend(op(0x0F, 4, &{
            let mut p = Vec::new();
            p.extend_from_slice(&0.05f32.to_le_bytes());
            p.extend_from_slice(&0.05f32.to_le_bytes());
            p.extend_from_slice(&1.0f32.to_le_bytes());
            p
        }));
        sec2.extend(op(0x16, 2, &[46, 46, 158, 255]));
        sec2.extend(op(0x02, 4, &{
            let mut p = Vec::new();
            p.extend_from_slice(&0.0f32.to_le_bytes());
            p.extend_from_slice(&(-0.005f32).to_le_bytes());
            p.extend_from_slice(&0.0f32.to_le_bytes());
            p
        }));
        sec2.extend(op(0x2D, 4, &{
            let mut p = Vec::new();
            p.extend_from_slice(&0u32.to_le_bytes());
            p.extend_from_slice(b"k1a0");
            p
        }));

        let body = build(&sec2, 5, 0);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.mesh_id, *b"kir1");
        assert!(def.camera_billboard);
        assert_eq!(def.frames_per_emission, 5.0);
        assert_eq!(def.particles_per_emission, 0);
        assert!((def.base_position[1] - 0.2).abs() < 1e-6);
        assert_eq!(def.max_life_frames, 36.0);
        assert!(!def.is_singleton());
        assert!((def.init_scale[0] - 0.05).abs() < 1e-6);
        assert!((def.init_color[2] - 158.0 / 255.0).abs() < 1e-6);
        assert!((def.init_velocity[1] + 0.005).abs() < 1e-6);
        assert_eq!(def.alpha_track, Some(*b"k1a0"));
        assert_eq!(def.scale_x_track, None);
    }

    #[test]
    fn parses_section3_uv_scroll_and_accel() {
        // Minimal particle setup in section 2, terminated, then a section-3 stream at
        // body[0x78] with TextureCoordinateUpdater 0x27/0x28 and VelocityAccelerator 0x03.
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let mut sec3 = op(0x27, 2, &(-0.015f32).to_le_bytes());
        sec3.extend(op(0x28, 2, &0.001f32.to_le_bytes()));
        sec3.extend(op(0x03, 4, &{
            let mut p = Vec::new();
            p.extend_from_slice(&0.0f32.to_le_bytes());
            p.extend_from_slice(&(-0.02f32).to_le_bytes());
            p.extend_from_slice(&0.0f32.to_le_bytes());
            p
        }));
        body.extend_from_slice(&sec3);

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(
            (def.uv_scroll[0] + 0.015).abs() < 1e-9,
            "0x27 -> uv_scroll[0]"
        );
        assert!(
            (def.uv_scroll[1] - 0.001).abs() < 1e-9,
            "0x28 -> uv_scroll[1]"
        );
        assert_eq!(def.accel, Some([0.0, -0.02, 0.0]), "0x03 -> accel");
    }

    #[test]
    fn velocity_accelerators_keep_their_transform_channels() {
        let allocated = |opcode, slot: u32, payload: &[u8]| {
            let mut block = op(opcode, 4, payload);
            let cfg = u32_le(&block, 0) | (slot << ALLOCATION_SHIFT);
            block[..4].copy_from_slice(&cfg.to_le_bytes());
            block
        };
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        setup.extend(allocated(0x02, 1, &[0; 12]));
        setup.extend(allocated(0x0B, 2, &[0; 12]));
        setup.extend(allocated(SEC2_OPCODE_SCALE_VELOCITY, 3, &[0; 12]));
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let vec3 = |x: f32, y: f32, z: f32| -> [u8; 12] {
            let mut p = [0u8; 12];
            p[0..4].copy_from_slice(&x.to_le_bytes());
            p[4..8].copy_from_slice(&y.to_le_bytes());
            p[8..12].copy_from_slice(&z.to_le_bytes());
            p
        };
        let mut sec3 = op(0x03, 4, &vec3(0.0, -0.03125, 0.0));
        sec3.extend(allocated(0x06, 2, &vec3(0.0, 0.015625, 0.0)));
        sec3.extend(allocated(0x09, 3, &vec3(0.0078125, 0.0, 0.0)));
        body.extend_from_slice(&sec3);

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.accel, Some([0.0, -0.03125, 0.0]));
        assert_eq!(def.rotation_accel, Some([0.0, 0.015625, 0.0]));
        assert_eq!(def.scale_accel, Some([0.0078125, 0.0, 0.0]));

        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let mut sec3 = allocated(0x06, 2, &vec3(0.0, 0.015625, 0.0));
        sec3.extend(allocated(0x09, 3, &vec3(0.0078125, 0.0, 0.0)));
        body.extend_from_slice(&sec3);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.accel, None);
        assert_eq!(def.rotation_accel, Some([0.0, 0.015625, 0.0]));
        assert_eq!(def.scale_accel, Some([0.0078125, 0.0, 0.0]));
        body.extend(allocated(0x06, 3, &vec3(0.0078125, 0.0, 0.0)));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.scale_accel, Some([0.015625, 0.0, 0.0]));
    }

    // The celestial opcodes live in the section-3 updater stream (body[0x78]), NOT the
    // section-2 initializer stream, where 0x4E/0x4F mean FixedPointPositionVarianceSetup and
    // 0x45 means ParentPositionCopyConfig (research/xim ParticleGeneratorParser.kt sec2Handler,
    // 239 vs 444, 454-455). Reading them from the wrong stream silently yields None on every
    // real DAT, which is what left the moon on hand-tuned fallback tints.
    #[test]
    fn celestial_updaters_come_from_section3_only() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);

        let dow = |base: u8| {
            let mut p = vec![0u8; 4];
            p.extend((0..DAYS_OF_WEEK as u8).flat_map(|i| [base + i, 0, 0, 255]));
            op(0x4E, 10, &p)
        };
        let phase = || {
            let mut p = vec![0u8; 4];
            p.extend((0..MOON_PHASES as u8).flat_map(|i| [0, 0, i, 255]));
            op(0x4F, 14, &p)
        };

        // In section 2 they must be ignored outright.
        let mut sec2 = setup.clone();
        sec2.extend(dow(0));
        sec2.extend(phase());
        sec2.extend(op(0x45, 1, &[]));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(def.day_of_week_color, None);
        assert_eq!(def.moon_phase_color, None);
        assert!(!def.moon_phase_sprite);

        // In section 3 they decode.
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_at = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_at + 0x10) as u32).to_le_bytes());
        let mut sec3 = op(0x45, 1, &[]);
        sec3.extend(dow(16));
        sec3.extend(phase());
        body.extend_from_slice(&sec3);

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.moon_phase_sprite, "0x45 -> moon-phase sprite frame");
        let dow = def.day_of_week_color.expect("0x4E decodes");
        assert!((dow[0][0] - 16.0 / 255.0).abs() < 1e-6);
        assert!((dow[7][0] - 23.0 / 255.0).abs() < 1e-6);
        let mp = def.moon_phase_color.expect("0x4F decodes");
        assert!((mp[11][2] - 11.0 / 255.0).abs() < 1e-6);
    }

    // research/xim ParticleGeneratorParser.kt sec2Handler — 0x60..0x63 are KeyFrameValueSetup
    // (track id at payload+4, same shape as the 0x27/0x28/0x2D life tracks) naming the
    // time-of-day RGBA curves; the section-3 ClockValueUpdater 0x3C..0x3F arms each channel.
    #[test]
    fn tod_color_tracks_pair_setup_with_updater() {
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        for (opcode, id) in [(0x60u8, b"ksr1"), (0x61, b"ksg1"), (0x62, b"ksb1")] {
            let mut p = vec![0u8; 4];
            p.extend_from_slice(id);
            sec2.extend(op(opcode, 4, &p));
        }
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_at = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_at + 0x10) as u32).to_le_bytes());
        // Arm red and blue only: an unarmed channel keeps its track but must not be applied.
        let mut sec3 = op(0x3C, 1, &[]);
        sec3.extend(op(0x3E, 1, &[]));
        body.extend_from_slice(&sec3);

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.tod_color_tracks,
            [Some(*b"ksr1"), Some(*b"ksg1"), Some(*b"ksb1"), None]
        );
        assert_eq!(def.tod_color_driven, [true, false, true, false]);
    }

    #[test]
    fn tod_track_flags_word_gives_the_repeat_count_and_the_curve() {
        for (flags, repeats, curve) in [
            (0x300u32, 24u16, KeyFrameCurve::Linear),
            (0, 0, KeyFrameCurve::Linear),
            (1, 0, KeyFrameCurve::Eased),
        ] {
            let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
            let mut p = vec![0u8; 4];
            p.extend_from_slice(b"s1ta");
            p.extend_from_slice(&flags.to_le_bytes());
            sec2.extend(op(0x63, 4, &p));
            let body = build(&sec2, 1, 1);

            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(def.tod_color_tracks[3], Some(*b"s1ta"));
            assert_eq!(def.tod_color_track_repeats, [0, 0, 0, repeats]);
            assert_eq!(def.tod_color_track_curves[3], curve, "flags {flags:#x}");
        }
    }

    // Section-2 0x64..0x66 name a time-of-day scale track per axis and section-3 0x40..0x42
    // arm it. Section-3 0x40/0x41 share their opcode values with the section-2 oscillation
    // and relative-velocity initializers, so the sections must not cross-decode.
    #[test]
    fn tod_scale_tracks_pair_setup_with_updater() {
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        for (opcode, id) in [(0x65u8, b"k003"), (0x66, b"k004")] {
            let mut p = vec![0u8; 4];
            p.extend_from_slice(id);
            sec2.extend(op(opcode, 4, &p));
        }
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_at = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_at + 0x10) as u32).to_le_bytes());
        let mut sec3 = op(0x41, 1, &[]);
        sec3.extend(op(0x42, 1, &[]));
        body.extend_from_slice(&sec3);

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.tod_scale_tracks, [None, Some(*b"k003"), Some(*b"k004")]);
        assert_eq!(def.tod_scale_driven, [false, true, true]);
        assert_eq!(def.oscillation_accel_z, None, "sec3 0x40 is not sec2 0x40");
        assert_eq!(
            def.relative_velocity_variance, None,
            "sec3 0x41 is not sec2 0x41"
        );

        // The x axis decodes by the same rule.
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut p = vec![0u8; 4];
        p.extend_from_slice(b"k002");
        sec2.extend(op(0x64, 4, &p));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_at = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_at + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x40, 1, &[]));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.tod_scale_tracks, [Some(*b"k002"), None, None]);
        assert_eq!(def.tod_scale_driven, [true, false, false]);
    }

    // Kinds 0x23, 0x2C, 0x5A and 0x5C parse into `ElementGeneratorDef`, and the mesh particle
    // parser declines them.
    #[test]
    fn element_kinds_parse_into_typed_records() {
        for class in [
            ElementClass::Kind23,
            ElementClass::Kind2C,
            ElementClass::Kind5A,
            ElementClass::Kind5C,
        ] {
            let mut setup = setup_with_link(class.kind_byte());
            setup[4 + 8..4 + 12].copy_from_slice(b"wave");
            setup[4 + 20..4 + 24].copy_from_slice(&5.5f32.to_le_bytes());
            let body = build(&setup, 1, 1);
            let def = ElementGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(def.class, class);
            assert_eq!(&def.linked_id, b"wave");
            assert_eq!(def.base_position[1], 5.5);
            assert!(ParticleGeneratorDef::parse(&body).unwrap().is_none());
        }
        let mesh = build(&setup_with_link(LinkedDataKind::STATIC_MESH), 1, 1);
        assert!(ElementGeneratorDef::parse(&mesh).unwrap().is_none());
    }

    #[test]
    fn element_outcomes_follow_the_loader_lookup() {
        for class in [
            ElementClass::Kind23,
            ElementClass::Kind2C,
            ElementClass::Kind5A,
        ] {
            assert_eq!(
                class.outcome(),
                ElementOutcome::NeedsLinkedResource {
                    resource_kind: class.kind_byte()
                }
            );
        }
        assert_eq!(ElementClass::Kind5C.outcome(), ElementOutcome::CombatText);
    }

    type ShippedGenerator = (&'static str, usize, &'static [u8; 4], u8, &'static [u8; 4]);

    /// Every shipped generator of kinds 0x23, 0x2C, 0x5A and 0x5C in game 30261102_0, as
    /// (DAT path, chunk offset, generator id, kind byte, linked name).
    const SHIPPED_ELEMENT_GENERATORS: [ShippedGenerator; 23] = [
        ("ROM/16/86.DAT", 0xde0, b"g012", 0x23, b"vlin"),
        ("ROM/0/28.DAT", 0x20, b"wat1", 0x2C, b"wate"),
        ("ROM/0/32.DAT", 0x720, b"wat1", 0x2C, b"wate"),
        ("ROM/0/33.DAT", 0x15f0, b"wat1", 0x2C, b"wate"),
        ("ROM/0/52.DAT", 0x8bd270, b"wave", 0x2C, b"wave"),
        ("ROM/0/52.DAT", 0x8c0f70, b"wave", 0x2C, b"wave"),
        ("ROM/0/52.DAT", 0x8c4d80, b"wave", 0x2C, b"wave"),
        ("ROM/1/6.DAT", 0xe77e0, b"wave", 0x2C, b"wave"),
        ("ROM/1/8.DAT", 0x51650, b"wave", 0x2C, b"wave"),
        ("ROM/128/76.DAT", 0x8d0, b"g001", 0x5A, b"disg"),
        ("ROM/155/39.DAT", 0x7f0, b"g001", 0x5A, b"disg"),
        ("ROM/16/98.DAT", 0x870, b"mt00", 0x5A, b"disg"),
        ("ROM2/23/93.DAT", 0x1d0, b"g001", 0x5A, b"disg"),
        ("ROM2/23/94.DAT", 0x1b0, b"g001", 0x5A, b"disg"),
        ("ROM2/23/95.DAT", 0x1b0, b"g001", 0x5A, b"disg"),
        ("ROM2/23/95.DAT", 0xae0, b"gp01", 0x5A, b"disg"),
        ("ROM/0/27.DAT", 0x4c0, b"dam1", 0x5C, b"damv"),
        ("ROM/0/27.DAT", 0x640, b"dam0", 0x5C, b"damv"),
        ("ROM/0/27.DAT", 0x7c0, b"cur0", 0x5C, b"damv"),
        ("ROM/0/27.DAT", 0x940, b"cur1", 0x5C, b"damv"),
        ("ROM/0/27.DAT", 0xac0, b"mis0", 0x5C, b"damv"),
        ("ROM/0/27.DAT", 0xc60, b"mis1", 0x5C, b"damv"),
        ("ROM/171/90.DAT", 0x20, b"fire", 0x5C, b"damv"),
    ];

    // All 23 shipped generators parse into typed records. For the three resource-linked kinds,
    // the generator's own DAT holds no chunk of the linked kind, which is why the reference
    // creates no element for them (a full-install scan found none in any DAT either).
    #[test]
    fn real_dat_all_shipped_element_generators_parse() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let mut parsed = 0;
        for (rel, offset, id, kind, link) in SHIPPED_ELEMENT_GENERATORS {
            let path = root.root().join(rel);
            let Ok(bytes) = std::fs::read(&path) else {
                eprintln!("skipping: {} unreadable", path.display());
                return;
            };
            let chunks: Vec<_> = crate::chunk::ChunkWalker::new(&bytes)
                .map(|c| c.unwrap())
                .collect();
            let chunk = chunks
                .iter()
                .find(|c| c.offset == offset)
                .unwrap_or_else(|| panic!("{rel}: no chunk at {offset:#x}"));
            assert_eq!(&chunk.name, id, "{rel} {offset:#x}");
            assert_eq!(chunk.kind, crate::kind::ChunkKind::Generator as u8);
            let def = ElementGeneratorDef::parse(chunk.data)
                .unwrap()
                .unwrap_or_else(|| panic!("{rel} {}: not an element generator", chunk.name_str()));
            assert_eq!(def.class.kind_byte(), kind);
            assert_eq!(&def.linked_id, link);
            assert!(ParticleGeneratorDef::parse(chunk.data).unwrap().is_none());
            if let ElementOutcome::NeedsLinkedResource { resource_kind } = def.class.outcome() {
                assert!(
                    !chunks.iter().any(|c| c.kind == resource_kind),
                    "{rel}: holds a kind {resource_kind:#04x} chunk; the element could resolve"
                );
            }
            parsed += 1;
        }
        assert_eq!(parsed, SHIPPED_ELEMENT_GENERATORS.len());
    }

    // ROM/0/27.DAT pairs each combat-text generator with a 0x0B `hit8` mesh generator; the
    // mesh parser keeps those and the element parser declines them.
    #[test]
    fn real_dat_combat_text_partners_stay_mesh_particles() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(bytes) = std::fs::read(root.root().join("ROM/0/27.DAT")) else {
            eprintln!("skipping: ROM/0/27.DAT unreadable");
            return;
        };
        let mut partners = 0;
        for c in crate::chunk::ChunkWalker::new(&bytes).map(|c| c.unwrap()) {
            if [b"dam2", b"cur2", b"mis2"].contains(&&c.name) {
                assert!(ElementGeneratorDef::parse(c.data).unwrap().is_none());
                let def = ParticleGeneratorDef::parse(c.data).unwrap().unwrap();
                assert_eq!(&def.mesh_id, b"hit8");
                partners += 1;
            }
        }
        assert_eq!(partners, 3);
    }

    // Dangruf Wadi (zone 191) carries the 0x2C `wave` geyser generators under ekn1..ekn3.
    #[test]
    fn real_dat_dangruf_wadi_geyser_generators_parse() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(file_id) = crate::zone_dat::zone_id_to_mzb_file_id(191) else {
            return;
        };
        let Ok(loc) = root.resolve(file_id) else {
            eprintln!("skipping: zone 191 DAT unresolvable");
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            eprintln!("skipping: zone 191 DAT unreadable");
            return;
        };
        let tree = crate::chunk::walk_tree(&bytes);
        let mut stack = vec![&tree];
        let mut found = 0;
        while let Some(node) = stack.pop() {
            for child in &node.children {
                stack.push(child);
                let c = &child.chunk;
                if crate::kind::ChunkKind::from_u8(c.kind)
                    != Some(crate::kind::ChunkKind::Generator)
                {
                    continue;
                }
                if let Some(def) = ElementGeneratorDef::parse(c.data).unwrap() {
                    if def.class == ElementClass::Kind2C && &def.linked_id == b"wave" {
                        found += 1;
                    }
                }
            }
        }
        assert!(
            found >= 3,
            "expected ekn1..ekn3 wave generators, found {found}"
        );
    }

    // Real-DAT guard for both of the above: West Ronfaure's fine-weather celestial set is the
    // canonical shape — the sun carries three time-of-day colour curves, the moon carries a
    // phase-indexed sprite plus both tint tables. If the section split regresses these all
    // go quietly empty again.
    #[test]
    fn real_dat_west_ronfaure_celestial_generators() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(201) else {
            eprintln!("skipping: file 201 unresolvable");
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            eprintln!("skipping: file 201 unreadable");
            return;
        };

        let mut saw_sun = false;
        let mut saw_moon = false;
        for c in crate::chunk::walk(&bytes).flatten() {
            if crate::kind::ChunkKind::from_u8(c.kind) != Some(crate::kind::ChunkKind::Generator) {
                continue;
            }
            let Ok(Some(def)) = ParticleGeneratorDef::parse(c.data) else {
                continue;
            };
            match (&c.name, def.attach_type) {
                (b"sun1", AttachType::Sun) => {
                    saw_sun = true;
                    assert_eq!(
                        def.tod_color_driven[..3],
                        [true, true, true],
                        "sun1 drives r/g/b from time-of-day curves"
                    );
                    assert!(def.tod_color_tracks[..3].iter().all(Option::is_some));
                }
                (b"moon", AttachType::Moon) => {
                    saw_moon = true;
                    assert!(def.moon_phase_sprite, "moon picks its frame by phase");
                    assert!(def.day_of_week_color.is_some(), "moon has a 0x4E table");
                    assert!(def.moon_phase_color.is_some(), "moon has a 0x4F table");
                }
                _ => {}
            }
        }
        assert!(saw_sun, "file 201 defines a Sun-attached `sun1`");
        assert!(saw_moon, "file 201 defines a Moon-attached `moon`");
    }

    #[test]
    fn no_section3_leaves_defaults() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.uv_scroll, [0.0, 0.0]);
        assert_eq!(def.accel, None);
    }

    #[test]
    fn gen_flags_decode_auto_run_and_continuous() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let body = build(&setup, 1, GEN_FLAG_AUTO_RUN | GEN_FLAG_CONTINUOUS | 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.auto_run);
        assert!(def.continuous);
        assert!(!def.batched);
        assert_eq!(
            def.particles_per_emission, 1,
            "flag bits stay out of the count"
        );

        let def = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!def.auto_run);
        assert!(!def.continuous);
    }

    // The count is 9 bits wide (CYyGenerator.cpp CYyGenerator::Idle v161 `flags & 0x1FF`), so its top bit is bit 0
    // of the byte XIM calls genFlags. Reading either as a byte truncates the primary weather
    // curtains: La Theine's `~1ra` authors 299 and an 8-bit read yields 43.
    #[test]
    fn particle_count_is_nine_bits_wide() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let def = ParticleGeneratorDef::parse(&build(&setup, 30, 0x2000_112B))
            .unwrap()
            .unwrap();
        assert_eq!(def.particles_per_emission, 299);
        assert!(def.auto_run);
        assert!(def.batched, "0x2000_0000 is CheckFlag29");
        assert!(!def.continuous);
    }

    #[test]
    fn non_particle_setup_is_none() {
        let setup = setup_with_link(LinkedDataKind::POINT_LIGHT);
        let body = build(&setup, 1, 1);
        assert!(ParticleGeneratorDef::parse(&body).unwrap().is_none());

        let setup = setup_with_link(LinkedDataKind::NULL_PARTICLE);
        let body = build(&setup, 1, 1);
        assert!(ParticleGeneratorDef::parse(&body).unwrap().is_none());
    }

    /// Poison's venom cloud pin: a `LinkedDataKind::SPRITE_SHEET` generator parses to Some with
    /// `mesh_kind == SpriteSheet`, not just the `LinkedDataKind::STATIC_MESH` kind.
    #[test]
    fn sprite_sheet_setup_parses_with_mesh_kind() {
        let mut setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        setup[4 + 8..4 + 12].copy_from_slice(b"fir ");
        setup[4 + 30..4 + 32].copy_from_slice(&24u16.to_le_bytes());
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.mesh_kind, ParticleMeshKind::SpriteSheet);
        assert_eq!(def.mesh_id, *b"fir ");
        assert_eq!(def.max_life_frames, 24.0);
    }

    // 0x1D SpriteSheetInitializer: retail sets the flipbook interval from the CMoD3a resource's
    // frame count, not the DAT (research/XIClient CYyGenerator.cpp CYyGenerator::ElemGenerate
    // case 0x1D), so the block carries no state — the parse must keep the stream aligned for
    // the blocks after it.
    #[test]
    fn sprite_sheet_initializer_consumes_the_block_without_state() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let mut sec2 = setup;
        sec2.extend(op(SEC2_OPCODE_SPRITE_SHEET_INIT, 2, &0u32.to_le_bytes()));
        let vel: [f32; 3] = [1.0, 2.0, 3.0];
        let mut vel_bytes = Vec::new();
        for f in vel {
            vel_bytes.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x02, 4, &vel_bytes));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert_eq!(
            def.init_velocity, vel,
            "the 0x1D block must not desync the stream"
        );
        assert!(
            outcomes.iter().any(|(s, op, o)| {
                *s == GeneratorSection::Initializers
                    && *op == SEC2_OPCODE_SPRITE_SHEET_INIT
                    && *o == GeneratorOpcodeOutcome::Decoded
            }),
            "0x1D must report decoded: {outcomes:?}"
        );
    }

    // sec3 0x0D SpriteSheetFrameUpdater: a no-payload marker (research/xim
    // ParticleUpdaters.kt SpriteSheetFrameUpdater) — the engine's flipbook_index already
    // advances the frame, so the arm only consumes the block.
    #[test]
    fn sprite_sheet_frame_updater_consumes_the_block_without_state() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_SPRITE_SHEET_FRAME, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.mesh_kind == ParticleMeshKind::SpriteSheet);
        assert!(
            outcomes.iter().any(|(s, op, o)| {
                *s == GeneratorSection::Updaters
                    && *op == SEC3_OPCODE_SPRITE_SHEET_FRAME
                    && *o == GeneratorOpcodeOutcome::Decoded
            }),
            "sec3 0x0D must report decoded: {outcomes:?}"
        );
    }

    // 0x0E NoOpParticleUpdater is a no-payload marker (research/xim ParticleUpdaters.kt
    // NoOpParticleUpdater). retail's ElemIdle case 0x0E computes the keyframe progress as
    // 1.0 - (Life / field_114) — the elapsed-life fraction the engine's `progress`
    // (age/life, particle_sim.rs) already is — so the block arms nothing and only consumes,
    // as for 0x0D.
    #[test]
    fn no_op_particle_updater_consumes_the_block_without_state() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_NO_OP, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.mesh_kind == ParticleMeshKind::SpriteSheet);
        assert!(
            outcomes.iter().any(|(s, op, o)| {
                *s == GeneratorSection::Updaters
                    && *op == SEC3_OPCODE_NO_OP
                    && *o == GeneratorOpcodeOutcome::Decoded
            }),
            "sec3 0x0E must report decoded: {outcomes:?}"
        );
    }

    // sec3 0x02 PositionUpdater: a no-payload marker that arms the position gate (research/xim
    // ParticleUpdaters.kt PositionUpdater; CYyGenerator.cpp CYyGenerator::ElemIdle case 0x02).
    // The flag is set only while the block is present, so a generator without it stays off.
    #[test]
    fn position_updater_flag_arms_only_with_the_block() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_POSITION, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.position_updater);
        assert!(
            outcomes.iter().any(|(s, op, o)| {
                *s == GeneratorSection::Updaters
                    && *op == SEC3_OPCODE_POSITION
                    && *o == GeneratorOpcodeOutcome::Decoded
            }),
            "sec3 0x02 must report decoded: {outcomes:?}"
        );

        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(!def.position_updater);
    }

    // 0x1B color.a ProgressValueUpdater is a no-payload marker (research/xim
    // ParticleGeneratorParser.kt sec3Handler 0x1B). It samples the sec2 0x2D alpha track at
    // life progress, which particle_draw already does from def.alpha_track, so the block arms
    // nothing and only consumes.
    #[test]
    fn alpha_updater_consumes_the_block_without_state() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_ALPHA_UPDATER, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.mesh_kind == ParticleMeshKind::SpriteSheet);
        assert!(
            outcomes.iter().any(|(s, op, o)| {
                *s == GeneratorSection::Updaters
                    && *op == SEC3_OPCODE_ALPHA_UPDATER
                    && *o == GeneratorOpcodeOutcome::Decoded
            }),
            "sec3 0x1B must report decoded: {outcomes:?}"
        );
    }

    // 0x8E FootMarkEffectSetup is a no-payload marker block (research/xim
    // ParticleInitializers.kt FootMarkEffectSetup): a one-dword block between the
    // sprite-sheet initializer and the end of section 2.
    #[test]
    fn foot_mark_setup_sets_the_flag_without_payload() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let mut sec2 = setup;
        sec2.extend(op(SEC2_OPCODE_FOOT_MARK, 1, &[]));
        let vel: [f32; 3] = [1.0, 2.0, 3.0];
        let mut vel_bytes = Vec::new();
        for f in vel {
            vel_bytes.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x02, 4, &vel_bytes));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.foot_mark, "0x8E must set the foot-mark flag");
        assert_eq!(
            def.init_velocity, vel,
            "the no-payload block must not desync the stream"
        );
        assert!(
            outcomes.iter().any(|(s, op, o)| {
                *s == GeneratorSection::Initializers
                    && *op == SEC2_OPCODE_FOOT_MARK
                    && *o == GeneratorOpcodeOutcome::Decoded
            }),
            "0x8E must report decoded: {outcomes:?}"
        );
    }

    // 0x3D OscillationSetup is a no-payload marker (research/xim ParticleInitializers.kt
    // OscillationSetup), ahead of its 0x3E/0x40 acceleration setup in the section-2 stream.
    #[test]
    fn oscillation_setup_sets_the_flag_without_payload() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let mut sec2 = setup.clone();
        sec2.extend(op(SEC2_OPCODE_OSCILLATION_SETUP, 1, &[]));
        let vel: [f32; 3] = [1.0, 2.0, 3.0];
        let mut vel_bytes = Vec::new();
        for f in vel {
            vel_bytes.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x02, 4, &vel_bytes));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.oscillation, "0x3D must set the oscillation flag");
        assert_eq!(
            def.init_velocity, vel,
            "the no-payload block must not desync the stream"
        );
        assert!(
            outcomes.iter().any(|(s, op, o)| {
                *s == GeneratorSection::Initializers
                    && *op == SEC2_OPCODE_OSCILLATION_SETUP
                    && *o == GeneratorOpcodeOutcome::Decoded
            }),
            "0x3D must report decoded: {outcomes:?}"
        );
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.oscillation);
    }

    // 0x40 OscillationAccelerationSetup (Z): two floats, [acceleration, accelerationVariance]
    // (research/xim ParticleInitializers.kt OscillationAccelerationSetup), behind a 0x3D marker.
    #[test]
    fn oscillation_accel_z_reads_the_two_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(SEC2_OPCODE_OSCILLATION_SETUP, 1, &[]));
        let mut p = Vec::new();
        p.extend_from_slice(&2.0f32.to_le_bytes());
        p.extend_from_slice(&0.5f32.to_le_bytes());
        sec2.extend(op(0x40, 3, &p));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.oscillation);
        assert_eq!(def.oscillation_accel_z, Some([2.0, 0.5]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.oscillation_accel_z, None);
    }

    // 0x3E OscillationAccelerationSetup (X): the X-axis twin of 0x40 (research/xim
    // ParticleInitializers.kt OscillationAccelerationSetup), behind a 0x3D marker.
    #[test]
    fn oscillation_accel_x_reads_the_two_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(SEC2_OPCODE_OSCILLATION_SETUP, 1, &[]));
        let mut p = Vec::new();
        p.extend_from_slice(&(-1.5f32).to_le_bytes());
        p.extend_from_slice(&0.25f32.to_le_bytes());
        sec2.extend(op(0x3E, 3, &p));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.oscillation);
        assert_eq!(def.oscillation_accel_x, Some([-1.5, 0.25]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.oscillation_accel_x, None);
    }

    // 0x3F OscillationAccelerationSetup (Y): the Y-axis twin of 0x40 (research/xim
    // ParticleInitializers.kt OscillationAccelerationSetup), behind a 0x3D marker.
    #[test]
    fn oscillation_accel_y_reads_the_two_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(SEC2_OPCODE_OSCILLATION_SETUP, 1, &[]));
        let mut p = Vec::new();
        p.extend_from_slice(&0.44f32.to_le_bytes());
        p.extend_from_slice(&0.6f32.to_le_bytes());
        sec2.extend(op(0x3F, 3, &p));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.oscillation);
        assert_eq!(def.oscillation_accel_y, Some([0.44, 0.6]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.oscillation_accel_y, None);
    }

    // 0x29 OscillationApplier (X): [rate-divisor, base-offset, unused-in-xim] on the section-3
    // stream (research/xim ParticleUpdaters.kt OscillationApplier — oscillationRate = 180f /
    // payload0, baseOffset = payload1, payload2 "no effect?"); the integrator for the sec2
    // 0x3E acceleration, behind the 0x3D marker.
    #[test]
    fn oscillation_applier_x_reads_the_three_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut p = Vec::new();
        p.extend_from_slice(&0.44f32.to_le_bytes());
        p.extend_from_slice(&0.6f32.to_le_bytes());
        let mut sec2 = setup.clone();
        sec2.extend(op(SEC2_OPCODE_OSCILLATION_SETUP, 1, &[]));
        sec2.extend(op(0x3E, 3, &p));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let mut ap = Vec::new();
        ap.extend_from_slice(&2.0f32.to_le_bytes());
        ap.extend_from_slice(&1.5f32.to_le_bytes());
        ap.extend_from_slice(&0.25f32.to_le_bytes());
        body.extend_from_slice(&op(0x29, 4, &ap));

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.oscillation);
        assert_eq!(def.oscillation_applier_x, Some([2.0, 1.5, 0.25]));

        let mut wrong = setup.clone();
        wrong.extend(op(0x29, 4, &ap));
        let plain = ParticleGeneratorDef::parse(&build(&wrong, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.oscillation_applier_x, None);
    }

    // 0x2B OscillationApplier (Z): the Z-axis twin of 0x29 on the section-3 stream (research/xim
    // ParticleUpdaters.kt OscillationApplier), the integrator for the sec2 0x40 acceleration,
    // behind the 0x3D marker.
    #[test]
    fn oscillation_applier_z_reads_the_three_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut p = Vec::new();
        p.extend_from_slice(&0.9f32.to_le_bytes());
        p.extend_from_slice(&0.5f32.to_le_bytes());
        let mut sec2 = setup.clone();
        sec2.extend(op(SEC2_OPCODE_OSCILLATION_SETUP, 1, &[]));
        sec2.extend(op(0x40, 3, &p));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let mut ap = Vec::new();
        ap.extend_from_slice(&3.0f32.to_le_bytes());
        ap.extend_from_slice(&1.0f32.to_le_bytes());
        ap.extend_from_slice(&0.0f32.to_le_bytes());
        body.extend_from_slice(&op(0x2B, 4, &ap));

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.oscillation);
        assert_eq!(def.oscillation_applier_z, Some([3.0, 1.0, 0.0]));

        let mut wrong = setup.clone();
        wrong.extend(op(0x2B, 4, &ap));
        let plain = ParticleGeneratorDef::parse(&build(&wrong, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.oscillation_applier_z, None);
    }

    // 0x2A OscillationApplier (Y): the Y-axis twin of 0x29 on the section-3 stream (research/xim
    // ParticleUpdaters.kt OscillationApplier), the integrator for the sec2 0x3F acceleration,
    // behind the 0x3D marker.
    #[test]
    fn oscillation_applier_y_reads_the_three_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut p = Vec::new();
        p.extend_from_slice(&0.44f32.to_le_bytes());
        p.extend_from_slice(&0.6f32.to_le_bytes());
        let mut sec2 = setup.clone();
        sec2.extend(op(SEC2_OPCODE_OSCILLATION_SETUP, 1, &[]));
        sec2.extend(op(0x3F, 3, &p));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let mut ap = Vec::new();
        ap.extend_from_slice(&4.0f32.to_le_bytes());
        ap.extend_from_slice(&0.5f32.to_le_bytes());
        ap.extend_from_slice(&0.0f32.to_le_bytes());
        body.extend_from_slice(&op(0x2A, 4, &ap));

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.oscillation);
        assert_eq!(def.oscillation_applier_y, Some([4.0, 0.5, 0.0]));

        let mut wrong = setup.clone();
        wrong.extend(op(0x2A, 4, &ap));
        let plain = ParticleGeneratorDef::parse(&build(&wrong, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.oscillation_applier_y, None);
    }

    // 0x03 VelocityVarianceSetup: the three floats are the per-axis bounds of the random
    // velocity added to the 0x02 base per particle (research/xim ParticleInitializers.kt
    // VelocityVarianceSetup), after its generator's 0x02.
    #[test]
    fn velocity_variance_reads_the_three_axis_bounds() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let axis = |values: [f32; 3], block: &mut Vec<u8>, opcode: u8| {
            let mut bytes = Vec::new();
            for f in values {
                bytes.extend_from_slice(&f.to_le_bytes());
            }
            block.extend(op(opcode, 4, &bytes));
        };
        let vel: [f32; 3] = [0.5, -0.25, 0.0];
        axis(vel, &mut sec2, 0x02);
        let var: [f32; 3] = [0.1, 0.2, 0.3];
        axis(var, &mut sec2, 0x03);
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.init_velocity, vel);
        assert_eq!(def.velocity_variance, Some(var));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.velocity_variance, None);
    }

    // 0x08 RelativeVelocitySetup: a single float — the magnitude of the per-particle velocity
    // along the spawn offset's direction (research/xim ParticleInitializers.kt
    // RelativeVelocitySetup), after its generator's 0x02 base-velocity block.
    #[test]
    fn relative_velocity_reads_the_single_float() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let mut base: Vec<u8> = Vec::new();
        for f in [0.5f32, -0.25, 0.0] {
            base.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x02, 4, &base));
        sec2.extend(op(0x08, 2, &0.25f32.to_le_bytes()));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.relative_velocity, Some(0.25));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.relative_velocity, None);
    }

    // 0x41 RelativeVelocityVarianceSetup: a single float — the bound of the uniform random
    // magnitude added to the 0x08 relative velocity along the spawn offset's direction
    // (research/xim ParticleInitializers.kt RelativeVelocityVarianceSetup).
    #[test]
    fn relative_velocity_variance_reads_the_single_float() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x41, 2, &0.2f32.to_le_bytes()));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.relative_velocity_variance, Some(0.2));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.relative_velocity_variance, None);
    }

    // 0x67 ReverseDisplacementSetup: a single float, never read by the effect — the block's
    // presence arms the spawn-at-endpoint behavior
    // (research/xim ParticleInitializers.kt ReverseDisplacementSetup).
    #[test]
    fn reverse_displacement_reads_the_single_float() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x67, 2, &0.0f32.to_le_bytes()));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.reverse_displacement, Some(0.0));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.reverse_displacement, None);
    }

    // 0x29 KeyFrameValueSetup (scale.z): the same block shape as 0x27/0x28 — in-memory
    // pointer, keyframe DAT id, cycle/interpolation config
    // (CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x29).
    #[test]
    fn scale_z_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x29, 4, &[0, 0, 0, 0, b'k', b'1', b'z', b'0']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.scale_z_track, Some(*b"k1z0"));
        assert_eq!(def.scale_x_track, None);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.scale_z_track, None);
    }

    // 0x5A KeyFrameValueSetup (specular rotation.y): the 0x27/0x28/0x29 track shape bound to
    // the specular element's rotation y (research/xim ParticleGeneratorParser.kt), behind
    // a 0x55 SpecularParams record in the same generator.
    #[test]
    fn specular_rot_y_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x5A, 4, &[0, 0, 0, 0, b'n', b'0', b'r', b'y']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.specular_rot_y_track, Some(*b"n0ry"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.specular_rot_y_track, None);
    }

    // 0x82 CameraShakeSetup: [expectZero32, keyframe track id, unk0 u32, unk1 f32, unk2
    // u32] (research/xim ParticleInitializers.kt CameraShakeSetup); the generator also
    // carries the section-3 0x5F CameraShakeUpdater.
    #[test]
    fn rumble_setup_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let mut payload = [0u8; 20];
        payload[4..8].copy_from_slice(b"shak");
        sec2.extend(op(0x82, 6, &payload));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.rumble_track, Some(*b"shak"));
        assert_eq!(def.rumble_scale, Some(RumbleScale::FULL));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.rumble_track, None);
        assert_eq!(plain.rumble_scale, None);
    }

    // pkue g008 (Quake) ends its 0x82 block with other scale 0.1 and flags 2.
    #[test]
    fn rumble_setup_reads_the_scale_words() {
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut payload = [0u8; 20];
        payload[4..8].copy_from_slice(b"k008");
        payload[12..16].copy_from_slice(&0.1f32.to_le_bytes());
        payload[16..20].copy_from_slice(&2u32.to_le_bytes());
        sec2.extend(op(0x82, 6, &payload));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(
            def.rumble_scale,
            Some(RumbleScale {
                other_scale: 0.1,
                flags: 2
            })
        );
    }

    #[test]
    fn rumble_scale_is_full_when_the_effect_involves_the_local_player() {
        let comet = RumbleScale::FULL;
        assert_eq!(comet.base_value(true, false), 1.0);
        assert_eq!(comet.base_value(false, true), 1.0);
        assert_eq!(comet.base_value(false, false), 0.5);
        let quake = RumbleScale {
            other_scale: 0.1,
            flags: 2,
        };
        // Bit 1 ignores the caster, so a player's Quake on a monster is at a tenth.
        assert_eq!(quake.base_value(true, false), 0.1);
        assert_eq!(quake.base_value(false, true), 1.0);
        let swapped = RumbleScale {
            other_scale: 0.25,
            flags: 1,
        };
        assert_eq!(swapped.base_value(true, false), 0.25);
        assert_eq!(swapped.base_value(false, false), 1.0);
        let no_target = RumbleScale {
            other_scale: 0.0,
            flags: 4,
        };
        assert_eq!(no_target.base_value(false, true), 0.5);
    }

    // sec3 0x5F CameraShakeUpdater: near, far, and shakeFactor only in the 4-word form
    // (research/xim ParticleUpdaters.kt CameraShakeUpdater — the opCodeSize == 4 branch,
    // behind a sec2 0x82).
    #[test]
    fn rumble_updater_reads_the_payload_shape() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let vec3 = |x: f32, y: f32, z: f32| -> [u8; 12] {
            let mut p = [0u8; 12];
            p[0..4].copy_from_slice(&x.to_le_bytes());
            p[4..8].copy_from_slice(&y.to_le_bytes());
            p[8..12].copy_from_slice(&z.to_le_bytes());
            p
        };

        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x5F, 4, &vec3(2.0, 8.0, 0.001)));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.rumble_falloff, Some([2.0, 8.0, 0.001]));

        let mut payload = [0u8; 8];
        payload[0..4].copy_from_slice(&2.0f32.to_le_bytes());
        payload[4..8].copy_from_slice(&8.0f32.to_le_bytes());
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x5F, 3, &payload));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.rumble_falloff, Some([2.0, 8.0, 0.0]));

        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.rumble_falloff, None);
    }

    // sec3 0x60 screen flash: six words, near, far, inner r^2, outer r^2, value, flags.
    #[test]
    fn screen_flash_updater_reads_six_words() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut payload = Vec::new();
        for word in [700.0f32, 1000.0, 4096.0, 65536.0, 0.0] {
            payload.extend_from_slice(&word.to_le_bytes());
        }
        payload.extend_from_slice(&1u32.to_le_bytes());
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x60, 7, &payload));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.screen_flash,
            Some(ScreenFlash {
                near: 700.0,
                far: 1000.0,
                inner_r2: 4096.0,
                outer_r2: 65536.0,
                weight: RumbleScale {
                    other_scale: 0.0,
                    flags: 1,
                },
            })
        );
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.screen_flash, None);
    }

    /// The sec3 0x60 generators named `name` in the install file at `relative`.
    fn real_dat_screen_flash(relative: &str, name: &[u8; 4]) -> Option<ScreenFlash> {
        let root = crate::archive::open_test_install()?;
        let Ok(bytes) = std::fs::read(root.root().join(relative)) else {
            eprintln!("skipping: {relative} unreadable");
            return None;
        };
        let def = crate::chunk::walk(&bytes)
            .flatten()
            .filter(|c| {
                crate::kind::ChunkKind::from_u8(c.kind) == Some(crate::kind::ChunkKind::Generator)
                    && &c.name == name
            })
            .find_map(|c| {
                ParticleGeneratorDef::parse_detailed(c.data, &mut |_, _, _, _, _| {})
                    .ok()
                    .flatten()
            });
        Some(
            def.and_then(|d| d.screen_flash)
                .expect("generator carries sec3 0x60"),
        )
    }

    // Bahamut's camera-attached fls2 (ROM3/9/4, directory bahm): the scene 134 white-out.
    #[test]
    fn real_dat_bahamut_fls2_screen_flash() {
        let Some(flash) = real_dat_screen_flash("ROM3/9/4.DAT", b"fls2") else {
            return;
        };
        assert_eq!(
            (flash.near, flash.far, flash.inner_r2, flash.outer_r2),
            (700.0, 1000.0, 4096.0, 65536.0)
        );
        assert_eq!(flash.weight.flags, 1);
        assert_eq!(flash.weight.other_scale, 0.0);
        assert_eq!(flash.weight.base_value(false, false), 1.0);
    }

    // An ordinary flags-0 use (ROM/273/69 mjn_ flas): full weight when the local player is
    // involved, half otherwise.
    #[test]
    fn real_dat_flags_zero_screen_flash_halves_for_others() {
        let Some(flash) = real_dat_screen_flash("ROM/273/69.DAT", b"flas") else {
            return;
        };
        assert_eq!((flash.near, flash.far), (1.0, 10.0));
        assert_eq!(flash.weight.flags, 0);
        assert_eq!(flash.weight.base_value(true, false), 1.0);
        assert_eq!(flash.weight.base_value(false, false), 0.5);
    }

    // sec3 0x2E DrawDistanceUpdater: [near, far, kill-flag u32] — the shipped weather value
    // set is near 10 / far 20 (research/xim ParticleUpdaters.kt DrawDistanceUpdater;
    // research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::ElemIdle
    // case 0x2E).
    #[test]
    fn draw_distance_updater_reads_near_and_far() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let mut payload = [0u8; 12];
        payload[0..4].copy_from_slice(&10.0f32.to_le_bytes());
        payload[4..8].copy_from_slice(&20.0f32.to_le_bytes());
        body.extend_from_slice(&op(0x2E, 4, &payload));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.draw_distance_near, Some(10.0));
        assert_eq!(def.draw_distance_far, Some(20.0));
        assert!(!def.draw_distance_kill);

        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.draw_distance_near, None);
        assert_eq!(plain.draw_distance_far, None);
    }

    #[test]
    fn draw_distance_kill_flag_is_bit_zero_of_the_third_word() {
        let kill = |flags: u32| {
            let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            let mut body = build(&setup, 1, 1);
            body.extend_from_slice(&SEC2_TERMINATOR);
            let sec3_body_index = body.len();
            body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
            let mut payload = [0u8; 12];
            payload[0..4].copy_from_slice(&10.0f32.to_le_bytes());
            payload[4..8].copy_from_slice(&20.0f32.to_le_bytes());
            payload[8..12].copy_from_slice(&flags.to_le_bytes());
            body.extend_from_slice(&op(0x2E, 4, &payload));
            ParticleGeneratorDef::parse(&body)
                .unwrap()
                .unwrap()
                .draw_distance_kill
        };
        assert!(kill(1));
        assert!(!kill(0));
        assert!(!kill(0x8000_0000));
    }

    #[test]
    fn real_dat_map_593_lamp_glow_sets_the_distance_kill_flag() {
        let Some(def) = find_particle_generator("ROM9/6/116.DAT", b"sb01") else {
            return;
        };
        assert!(def.draw_distance_kill);
        assert_eq!(def.draw_distance_near, Some(10.0));
        assert_eq!(def.draw_distance_far, Some(40.0));
        assert!(!def.is_singleton());
    }

    #[test]
    fn draw_distance_band_reads_four_distances() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let mut payload = [0u8; 20];
        let distances = [50.0f32, 70.0, 90.0, 110.0];
        payload[..16].copy_from_slice(distances.map(f32::to_le_bytes).as_flattened());
        body.extend_from_slice(&op(SEC3_OPCODE_DRAW_DISTANCE_BAND, 6, &payload));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.draw_distance_band,
            Some(DrawDistanceBand {
                start: 50.0,
                full: 70.0,
                full_end: 90.0,
                end: 110.0,
            })
        );
        assert_eq!(def.draw_distance_near, None);

        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.draw_distance_band, None);
        assert_eq!(plain.weight_distance_band, None);
    }

    #[test]
    fn billboard_bit_0x200_selects_the_zyx_euler_order() {
        for (word, expected) in [(BILLBOARD_EULER_ZYX, true), (0x0001, false)] {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            // The word opens the payload, after the four opcode bytes.
            setup[4..6].copy_from_slice(&word.to_le_bytes());
            let mut body = build(&setup, 1, 1);
            body.extend_from_slice(&SEC2_TERMINATOR);
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(def.euler_zyx, expected);
        }
    }

    #[test]
    fn billboard_bits_select_the_euler_and_scale_orders() {
        for (word, zyx, scale_after) in [
            (0x1200u16, true, false),
            (0x0003, false, true),
            (0x0001, false, false),
        ] {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            // The word opens the payload, after the four opcode bytes.
            setup[4..6].copy_from_slice(&word.to_le_bytes());
            let mut body = build(&setup, 1, 1);
            body.extend_from_slice(&SEC2_TERMINATOR);
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(def.euler_zyx, zyx, "{word:04x}");
            assert_eq!(def.scale_after_rotation, scale_after, "{word:04x}");
        }
    }

    // Words 0x41 (the crit flash, hit1 g140) and 0x81 are streaks; 0xC1 is the aim type.
    #[test]
    fn billboard_bit_0x01_makes_a_movement_type_a_streak() {
        for (word, streak) in [
            (0x0041u16, true),
            (0x0241, true),
            (0x0081, true),
            (0x0040, false),
            (0x0001, false),
            (0x00C1, false),
        ] {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            // The word opens the payload, after the four opcode bytes.
            setup[4..6].copy_from_slice(&word.to_le_bytes());
            let mut body = build(&setup, 1, 1);
            body.extend_from_slice(&SEC2_TERMINATOR);
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(def.movement_streak, streak, "{word:04x}");
        }
    }

    // The draw-basis bits of the setup dword
    // (docs/particle-camera-ring-velocity-rotation-billboard-contracts-20261220.md, "Setup
    // dword"). Word, then high u16.
    #[test]
    fn setup_dword_selects_the_draw_basis() {
        use DrawBasis::*;
        for (word, render_state, billboard, basis) in [
            (0x2000u16, 0x0000u16, ParticleBillboard::None, Heading),
            (0x2200, 0x0000, ParticleBillboard::None, Heading),
            (0x4000, 0x0000, ParticleBillboard::Xz, Vertical),
            (0x6000, 0x0000, ParticleBillboard::Xz, HeadingVertical),
            (0x0008, 0x0000, ParticleBillboard::None, Identity),
            (0x2008, 0x0000, ParticleBillboard::None, Unframed),
            (0x0000, 0x0002, ParticleBillboard::None, Unframed),
            (0x4000, 0x0002, ParticleBillboard::Xz, Unframed),
            (0x4040, 0x0000, ParticleBillboard::Movement, Vertical),
            (
                0x4080,
                0x0000,
                ParticleBillboard::MovementHorizontal,
                Vertical,
            ),
            (0x40C0, 0x0000, ParticleBillboard::Camera, Vertical),
            (0x0001, 0x0002, ParticleBillboard::Xyz, World),
            (0x000C, 0x0000, ParticleBillboard::None, World),
            (0x0000, 0x0000, ParticleBillboard::None, World),
        ] {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            setup[4..6].copy_from_slice(&word.to_le_bytes());
            setup[6..8].copy_from_slice(&render_state.to_le_bytes());
            let mut body = build(&setup, 1, 1);
            body.extend_from_slice(&SEC2_TERMINATOR);
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(def.billboard, billboard, "{word:04x} {render_state:04x}");
            assert_eq!(def.draw_basis, basis, "{word:04x} {render_state:04x}");
        }
    }

    #[test]
    fn weight_distance_band_reads_four_distances_and_leaves_alpha_alone() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        let mut payload = [0u8; 20];
        let distances = [11.0f32, 13.0, 60.0, 70.0];
        payload[..16].copy_from_slice(distances.map(f32::to_le_bytes).as_flattened());
        body.extend_from_slice(&op(SEC3_OPCODE_WEIGHT_DISTANCE_BAND, 6, &payload));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.weight_distance_band,
            Some(DrawDistanceBand {
                start: 11.0,
                full: 13.0,
                full_end: 60.0,
                end: 70.0,
            })
        );
        assert_eq!(def.draw_distance_band, None);
    }

    #[test]
    fn draw_distance_band_ramps_in_holds_and_ramps_out() {
        let band = DrawDistanceBand {
            start: 10.0,
            full: 40.0,
            full_end: 50.0,
            end: 70.0,
        };
        for (distance, alpha) in [
            (0.0, 0.0),
            (10.0, 0.0),
            (25.0, 0.5),
            (40.0, 1.0),
            (50.0, 1.0),
            (60.0, 0.5),
            (70.0, 0.0),
            (200.0, 0.0),
        ] {
            assert_eq!(band.alpha(distance), alpha, "distance {distance}");
        }
    }

    // sec2 0x21/0x22/0x23 KeyFrameValueSetup (position.x/y/z) + the section-3 ProgressValueUpdater
    // 0x0F..0x11 — the shipped sakura sway track is 'gjpx' on position.x. Only the low nibble
    // of the payload+8 flags word selects the eased curve.
    #[test]
    fn position_tracks_read_the_keyframe_ids() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        for (opcode, id, flags) in [
            (0x21u8, b"gjpx", 0x10u32),
            (0x22, b"gjpy", 0x1),
            (0x23, b"gjpz", 0xF),
        ] {
            let mut payload = [0u8; 12];
            payload[4..8].copy_from_slice(id);
            payload[8..12].copy_from_slice(&flags.to_le_bytes());
            sec2.extend(op(opcode, 4, &payload));
        }
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        for opcode in [0x0Fu8, 0x10, 0x11] {
            body.extend_from_slice(&op(opcode, 1, &[]));
        }
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.position_x_track, Some(*b"gjpx"));
        assert_eq!(def.position_y_track, Some(*b"gjpy"));
        assert_eq!(def.position_z_track, Some(*b"gjpz"));
        assert_eq!(
            def.position_track_curves,
            [
                KeyFrameCurve::Linear,
                KeyFrameCurve::Eased,
                KeyFrameCurve::Eased
            ]
        );

        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.position_x_track, None);
        assert_eq!(plain.position_y_track, None);
        assert_eq!(plain.position_z_track, None);
    }

    #[test]
    fn day_position_tracks_read_the_keyframe_ids() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        for (opcode, id) in [(0x96u8, b"gjpy"), (0x97, b"gjpz")] {
            let mut payload = [0u8; 12];
            payload[4..8].copy_from_slice(id);
            sec2.extend(op(opcode, 4, &payload));
        }
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        for opcode in [0x6Cu8, 0x6D] {
            body.extend_from_slice(&op(opcode, 1, &[]));
        }
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.position_x_track, None);
        assert_eq!(def.position_y_track, Some(*b"gjpy"));
        assert_eq!(def.position_z_track, Some(*b"gjpz"));
        assert_eq!(def.position_track_day, [false, true, true]);
    }

    // The Dho Gates snow generator aw22 moves its y and z channels over the Vana'diel day.
    #[test]
    fn real_dat_dho_gates_aw22_has_day_position_tracks() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(bytes) = std::fs::read(root.root().join("ROM9/0/19.DAT")) else {
            eprintln!("SKIP (real-DAT guard): no ROM9/0/19.DAT");
            return;
        };
        let def = crate::chunk::walk(&bytes)
            .flatten()
            .filter(|c| {
                crate::kind::ChunkKind::from_u8(c.kind) == Some(crate::kind::ChunkKind::Generator)
                    && &c.name == b"aw22"
            })
            .find_map(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
            .expect("aw22 parses");
        assert!(def.position_y_track.is_some() && def.position_z_track.is_some());
        assert_eq!(def.position_track_day, [false, true, true]);
    }

    // The ship zones' particle generators on attach mode 20, the voyage matrix
    // (docs/particle-voyage-attach-reference-implement-084c-w533-20261226.json).
    #[test]
    fn real_dat_ship_zones_carry_voyage_frame_particles() {
        for (file_id, particles, followed) in [(101, 241, 195), (103, 216, 216)] {
            let Some(bytes) = real_zone_dat(file_id) else {
                return;
            };
            let voyage: Vec<ParticleGeneratorDef> = crate::chunk::walk(&bytes)
                .flatten()
                .filter(|c| {
                    crate::kind::ChunkKind::from_u8(c.kind)
                        == Some(crate::kind::ChunkKind::Generator)
                })
                .filter_map(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
                .filter(|d| d.attach_mode == attach_mode::VOYAGE_FRAME)
                .collect();
            assert_eq!(voyage.len(), particles, "file {file_id}");
            let follow = voyage
                .iter()
                .filter(|d| {
                    d.association
                        .is_some_and(|a| a.follow_position && a.follow_facing)
                })
                .count();
            assert_eq!(follow, followed, "file {file_id}");
            assert!(voyage.iter().all(|d| !d.birth_frame), "file {file_id}");
        }
    }

    // sec2 0x68 KeyFrameValueSetup ("ToD Volume") + the section-3 ClockValueUpdater 0x43 —
    // the shipped river sound authors 'kota'.
    #[test]
    fn tod_volume_track_reads_the_keyframe_id_and_the_curve() {
        for (selector, curve) in [(0u8, KeyFrameCurve::Linear), (1, KeyFrameCurve::Eased)] {
            let mut setup = setup_with_link(LinkedDataKind::AUDIO);
            setup[4 + 8..4 + 12].copy_from_slice(b"5008");
            let mut payload = [0u8; 12];
            payload[4..8].copy_from_slice(b"kota");
            payload[8] = selector;
            setup.extend(op(SEC2_OPCODE_TOD_VOLUME_TRACK, 4, &payload));

            let body = build(&setup, 30, GEN_FLAG_AUTO_RUN);
            let def = SoundGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(def.tod_volume_track, Some(*b"kota"));
            assert_eq!(def.tod_volume_curve, curve);
            assert!(
                ParticleGeneratorDef::parse(&body).unwrap().is_none(),
                "a sound generator must never reach the particle sim"
            );
        }

        let plain = SoundGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::AUDIO),
            30,
            GEN_FLAG_AUTO_RUN,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(plain.tod_volume_track, None);
    }

    // 0x32 HazeOffsetInitializer: [unused f32, horizontal offset] — xim applies only the
    // second float, as particle.hazeOffset.x (research/xim ParticleInitializers.kt
    // HazeOffsetInitializer).
    #[test]
    fn op_0x90_marks_the_generator_environment_lit() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x16, 2, &[0x80, 0x80, 0x80, 0x80]));
        sec2.extend(op(0x90, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
            .unwrap()
            .unwrap();
        assert!(def.environment_lit);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.environment_lit);
    }

    // sec2 0x91 saves the element colour in the slot of its op word, and sec3 0x69 lights the
    // colour of its own slot each update. Neither lights the element at birth.
    #[test]
    fn op_0x69_relights_only_the_colour_op_0x91_saved_in_its_slot() {
        let on_slot = |opcode: u8, slot: u32| {
            let mut block = op(opcode, 2, &0u32.to_le_bytes());
            let cfg = u32_le(&block, 0) | (slot << ALLOCATION_SHIFT);
            block[..4].copy_from_slice(&cfg.to_le_bytes());
            block
        };
        let parse = |saved: Option<u32>, relit: Option<u32>| {
            let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
            sec2.extend(op(0x16, 2, &[0x46, 0x46, 0x46, 0x00]));
            sec2.extend(saved.map(|slot| on_slot(0x91, slot)).unwrap_or_default());
            sec2.extend(op(OPCODE_END, 0, &[]));
            let mut body = build(&sec2, 1, 1);
            let sec3_header_index = (body.len() + CHUNK_HEADER_LEN) as u32;
            body[0x78..0x7C].copy_from_slice(&sec3_header_index.to_le_bytes());
            body.extend(relit.map(|slot| on_slot(0x69, slot)).unwrap_or_default());
            body.extend(op(OPCODE_END, 0, &[]));
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            assert!(!def.environment_lit);
            def.environment_relit
        };
        assert!(parse(Some(3), Some(3)));
        assert!(parse(Some(0), Some(0)));
        assert!(!parse(Some(3), Some(4)));
        assert!(!parse(Some(3), None));
        assert!(!parse(None, Some(3)));
        assert!(!parse(None, None));
    }

    #[test]
    fn haze_offset_reads_the_second_float() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let mut payload = [0u8; 8];
        payload[0..4].copy_from_slice(&0.5f32.to_le_bytes());
        payload[4..8].copy_from_slice(&1.25f32.to_le_bytes());
        sec2.extend(op(0x32, 3, &payload));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.haze_offset, Some(1.25));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.haze_offset, None);
    }

    // 0x3A ring setup: four radii, four RGBA colours, the segment count and the extra-radius
    // count (docs/distortion-ring-ge34-contract-implement-6f5f-w49-20261214.json). A ring links
    // no resource, so `parse` drops it and the effect loader's `parse_detailed` keeps it.
    #[test]
    fn op_0x3a_reads_the_ring_setup() {
        let setup = setup_with_link(LinkedDataKind::RING_MESH);
        let mut payload = [0u8; 36];
        for (i, r) in [0.5f32, 1.0, 2.0, 0.0].iter().enumerate() {
            payload[i * 4..i * 4 + 4].copy_from_slice(&r.to_le_bytes());
        }
        payload[16..32].copy_from_slice(&[
            0x00, 0x00, 0x80, 0x00, 0x80, 0x4a, 0x7b, 0x80, 0x00, 0x00, 0x80, 0x00, 0, 0, 0, 0,
        ]);
        payload[32] = 12;
        payload[33] = 1;
        let mut sec2 = setup.clone();
        sec2.extend(op(0x3A, 10, &payload));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let def =
            ParticleGeneratorDef::parse_detailed(&build(&sec2, 1, 1), &mut |_, _, _, _, _| {})
                .unwrap()
                .unwrap();
        let ring = def.ring.expect("op 0x3A sets the ring");
        assert_eq!(ring.radii, [0.5, 1.0, 2.0, 0.0]);
        assert_eq!(ring.colors[1], [0x80, 0x4a, 0x7b, 0x80]);
        assert_eq!(ring.segments, 12);
        assert_eq!(ring.radius_count, 3);

        // The extra-radius count is clamped so at most four radii are read.
        payload[33] = 9;
        let mut sec2 = setup.clone();
        sec2.extend(op(0x3A, 10, &payload));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let def =
            ParticleGeneratorDef::parse_detailed(&build(&sec2, 1, 1), &mut |_, _, _, _, _| {})
                .unwrap()
                .unwrap();
        assert_eq!(def.ring.unwrap().radius_count, 4);
        let plain =
            ParticleGeneratorDef::parse_detailed(&build(&setup, 1, 1), &mut |_, _, _, _, _| {})
                .unwrap()
                .unwrap();
        assert_eq!(plain.ring, None);
    }

    // 0x47 ParentRotateConfig: a no-payload marker (research/xim
    // ParticleInitializers.kt ParentRotateConfig).
    #[test]
    fn parent_rotate_is_a_no_payload_marker() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x47, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.parent_rotate);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.parent_rotate);
    }

    // 0x79 adds the parent's rotation; it is not the 0x47 copy.
    #[test]
    fn parent_rotate_add_is_kept_apart_from_the_copy() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x79, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.parent_rotate_add);
        assert!(!def.parent_rotate);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.parent_rotate_add);
    }

    // 0x7A adds the parent's scale and 0x98 takes its life; both are no-payload markers.
    #[test]
    fn parent_scale_add_and_parent_life_are_no_payload_markers() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x7A, 1, &[]));
        sec2.extend(op(0x98, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
            .unwrap()
            .unwrap();
        assert!(def.parent_scale_add);
        assert!(def.parent_life);
        assert!(!def.parent_scale);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.parent_scale_add);
        assert!(!plain.parent_life);
    }

    // Op 0x01 bit 29 is bit 13 of the setup's second u16, the fourth byte of its payload.
    #[test]
    fn linger_for_children_is_read_from_setup_bit_29() {
        const PAYLOAD_FOURTH_BYTE: usize = 4 + 3;
        const BIT_29_IN_FOURTH_BYTE: u8 = 0x20;
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.linger_for_children);
        let mut lingering = setup.clone();
        lingering[PAYLOAD_FOURTH_BYTE] |= BIT_29_IN_FOURTH_BYTE;
        let def = ParticleGeneratorDef::parse(&build(&lingering, 1, 1))
            .unwrap()
            .unwrap();
        assert!(def.linger_for_children);
    }

    // 0x56 BatchingSetup: one expectZero32 word (research/xim ParticleInitializers.kt
    // BatchingSetup).
    #[test]
    fn batching_setup_is_a_single_word_marker() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x56, 2, &[0, 0, 0, 0]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.batching_setup);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.batching_setup);
    }

    // 0x4A ParentTexCoordConfig: a no-payload marker (research/xim
    // ParticleInitializers.kt ParentTexCoordConfig).
    #[test]
    fn parent_tex_coord_is_a_no_payload_marker() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x4A, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.parent_tex_coord);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.parent_tex_coord);
    }

    // 0x54 PointListPositionSetup: [in-mem ptr, keyframe DAT id, expect zero, in-mem ptr,
    // point list DAT id] (research/xim ParticleInitializers.kt PointListPositionSetup).
    #[test]
    fn point_list_position_reads_the_two_dat_ids() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let mut payload = Vec::new();
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(&0x1122_3344u32.to_le_bytes());
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(&0x5566_7788u32.to_le_bytes());
        sec2.extend(op(0x54, 6, &payload));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.point_list_position,
            Some(([0x44, 0x33, 0x22, 0x11], [0x88, 0x77, 0x66, 0x55]))
        );
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.point_list_position, None);
    }

    // 0x51 KeyFrameValueSetup (velocity.y): the 0x27/0x28/0x29 track shape (research/xim
    // ParticleGeneratorParser.kt sec2Handler).
    #[test]
    fn velocity_y_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(
            0x51,
            4,
            &[0, 0, 0, 0, b'v', b'y', b't', b'k', 0, 0, 0, 0],
        ));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.velocity_y_track, Some(*b"vytk"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.velocity_y_track, None);
    }

    // 0x59 KeyFrameValueSetup (specular rot.x): the 0x27/0x28/0x29 track shape (research/xim
    // ParticleGeneratorParser.kt sec2Handler).
    #[test]
    fn specular_rot_x_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(
            0x59,
            4,
            &[0, 0, 0, 0, b's', b'r', b'x', b'0', 0, 0, 0, 0],
        ));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.specular_rot_x_track, Some(*b"srx0"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.specular_rot_x_track, None);
    }

    // 0x5D KeyFrameValueSetup (specular color.g): the 0x27/0x28/0x29 track shape
    // (research/xim ParticleGeneratorParser.kt sec2Handler).
    #[test]
    fn specular_color_g_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(
            0x5D,
            4,
            &[0, 0, 0, 0, b's', b'c', b'g', b'0', 0, 0, 0, 0],
        ));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.specular_color_g_track, Some(*b"scg0"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.specular_color_g_track, None);
    }

    // 0x48 ParentColorConfig: a no-payload marker (research/xim
    // ParticleInitializers.kt ParentColorConfig).
    #[test]
    fn parent_color_is_a_no_payload_marker() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x48, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.parent_color);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.parent_color);
    }

    // 0x49 ParentScaleConfig: a no-payload marker (research/xim
    // ParticleInitializers.kt ParentScaleConfig).
    #[test]
    fn parent_scale_is_a_no_payload_marker() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x49, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.parent_scale);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.parent_scale);
    }

    // 0x69 KeyFrameValueSetup (velocity dampener): the 0x27/0x28/0x29 track shape bound to
    // the element's velocity dampener (research/xim ParticleGeneratorParser.kt sec2Handler).
    #[test]
    fn velocity_dampener_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x69, 4, &[0, 0, 0, 0, b'v', b'd', b'm', b'0']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.velocity_dampener_track, Some(*b"vdm0"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.velocity_dampener_track, None);
    }

    // sec3 0x2C VelocityDampener: two floats [dampen, unk] (research/xim
    // ParticleUpdaters.kt VelocityDampener).
    #[test]
    fn velocity_dampener_reads_the_two_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut payload = [0u8; 8];
        payload[0..4].copy_from_slice(&0.9f32.to_le_bytes());
        payload[4..8].copy_from_slice(&0.25f32.to_le_bytes());
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x2C, 3, &payload));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.velocity_dampener, Some([0.9, 0.25]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.velocity_dampener, None);
    }

    // sec3 0x26 VelocityRotator: three floats, the rotateAmount (research/xim
    // ParticleUpdaters.kt VelocityRotator).
    #[test]
    fn velocity_rotator_reads_the_three_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut payload = [0u8; 12];
        payload[0..4].copy_from_slice(&0.1f32.to_le_bytes());
        payload[4..8].copy_from_slice(&(-0.2f32).to_le_bytes());
        payload[8..12].copy_from_slice(&0.3f32.to_le_bytes());
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x26, 4, &payload));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.velocity_rotator, Some([0.1, -0.2, 0.3]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.velocity_rotator, None);
    }

    // sec3 0x44 dampening-factor ProgressValueUpdater: no payload — arms the per-frame
    // sampling of the sec2 0x69 track (research/xim ParticleGeneratorParser.kt
    // sec3Handler 0x44), behind a sec2 0x69.
    #[test]
    fn dampening_factor_updater_arms_the_track_sampling() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_DAMPENING_FACTOR, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert_eq!(def.velocity_dampener, None);
        assert!(def.dampening_factor_applier, "sec3 0x44 arms the applier");
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.dampening_factor_applier);
        assert!(
            outcomes.iter().any(|(s, op, o)| {
                *s == GeneratorSection::Updaters
                    && *op == SEC3_OPCODE_DAMPENING_FACTOR
                    && *o == GeneratorOpcodeOutcome::Decoded
            }),
            "sec3 0x44 must report decoded: {outcomes:?}"
        );
    }

    fn with_slot(mut block: Vec<u8>, slot: u32) -> Vec<u8> {
        let cfg = u32_le(&block, 0) | (slot << ALLOCATION_SHIFT);
        block[..4].copy_from_slice(&cfg.to_le_bytes());
        block
    }

    // The def with `sec2` initializers and `sec3` updaters.
    fn parse_with_updaters(sec2: &[u8], sec3: &[u8]) -> ParticleGeneratorDef {
        let mut body = build(sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(sec3);
        ParticleGeneratorDef::parse(&body).unwrap().unwrap()
    }

    // sec2 0x31 RandomVelocitySetup: one float bound; with no allocating block on its slot the
    // draw lands on the position velocity.
    #[test]
    fn random_velocity_reads_the_bound() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let payload = 1.5f32.to_le_bytes();
        sec2.extend(op(SEC2_OPCODE_RANDOM_VELOCITY, 2, &payload));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(
            def.random_velocity,
            Some(RandomVelocity {
                bound: 1.5,
                target: TransformSlot::Position
            })
        );
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.random_velocity, None);
    }

    // FFXiMain.dll reference-november handler 0x100517f4 writes the draw at the block's
    // allocation slot. Wasp Sting's bubbles (ROM/76/46.DAT g004/g005) put 0x31 on the 0x12
    // scale slot, so the bubbles grow from their zero init scale.
    #[test]
    fn random_velocity_targets_the_transform_its_slot_allocated() {
        let bound = 0.003f32.to_le_bytes();
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(with_slot(op(0x02, 4, &[0; 12]), 1));
        sec2.extend(with_slot(op(0x0B, 4, &[0; 12]), 2));
        sec2.extend(with_slot(op(SEC2_OPCODE_SCALE_VELOCITY, 4, &[0; 12]), 3));
        let target = |slot: u32| {
            let mut sec2 = sec2.clone();
            sec2.extend(with_slot(op(SEC2_OPCODE_RANDOM_VELOCITY, 2, &bound), slot));
            sec2.extend(op(OPCODE_END, 0, &[]));
            ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
                .unwrap()
                .unwrap()
                .random_velocity
                .map(|r| r.target)
        };
        assert_eq!(target(1), Some(TransformSlot::Position));
        assert_eq!(target(2), Some(TransformSlot::Rotation));
        assert_eq!(target(3), Some(TransformSlot::Scale));
        assert_eq!(target(9), Some(TransformSlot::Position));
    }

    // sec2 0x24..0x26 bind rotation tracks; only the axes whose sec3 0x12..0x14 updater is
    // present take effect (FFXiMain.dll reference-november updater 0x1004bae8 writes rotation
    // z; nothing else reads the binding).
    #[test]
    fn rotation_tracks_need_their_updater() {
        let track = |id: &[u8; 4]| {
            let mut p = [0u8; 12];
            p[4..8].copy_from_slice(id);
            p
        };
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(op(0x24, 4, &track(b"kx00")));
        sec2.extend(op(0x26, 4, &track(b"kz00")));
        let def = parse_with_updaters(&sec2, &op(0x14, 1, &[]));
        assert_eq!(def.rotation_tracks, [None, None, Some(*b"kz00")]);
        let def = parse_with_updaters(&sec2, &[op(0x12, 1, &[]), op(0x14, 1, &[])].concat());
        assert_eq!(def.rotation_tracks, [Some(*b"kx00"), None, Some(*b"kz00")]);
        let def = parse_with_updaters(&sec2, &op(0x13, 1, &[]));
        assert_eq!(def.rotation_tracks, [None; 3]);
    }

    // sec2 0x2E/0x2F bind the texture U/V offset tracks; only a channel whose sec3 0x1C/0x1D
    // updater is present keeps its track, and neither block is reported as dropped.
    #[test]
    fn uv_offset_tracks_need_their_updater() {
        let track = |id: &[u8; 4], flags: u32| {
            let mut p = [0u8; 12];
            p[4..8].copy_from_slice(id);
            p[8..12].copy_from_slice(&flags.to_le_bytes());
            p
        };
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(op(SEC2_OPCODE_UV_U_TRACK, 4, &track(b"hou0", 0)));
        sec2.extend(op(SEC2_OPCODE_UV_V_TRACK, 4, &track(b"hov0", 0)));
        let def = parse_with_updaters(&sec2, &op(SEC3_OPCODE_UV_V_PROGRESS, 1, &[]));
        assert_eq!(def.uv_tracks, [None, Some(*b"hov0")]);
        assert_eq!(def.uv_track_curves, [KeyFrameCurve::Linear; 2]);
        let both = [
            op(SEC3_OPCODE_UV_U_PROGRESS, 1, &[]),
            op(SEC3_OPCODE_UV_V_PROGRESS, 1, &[]),
        ]
        .concat();
        let def = parse_with_updaters(&sec2, &both);
        assert_eq!(def.uv_tracks, [Some(*b"hou0"), Some(*b"hov0")]);
        let def = parse_with_updaters(&sec2, &op(0x13, 1, &[]));
        assert_eq!(def.uv_tracks, [None; 2]);
    }

    // sec3 0x15/0x16/0x17 scale.x/y/z ProgressValueUpdaters: no payload — they sample the
    // sec2 0x27/0x28/0x29 scale tracks at life progress, which the render path already does
    // from def.scale_x_track/scale_y_track (research/xim ParticleGeneratorParser.kt
    // sec3Handler), behind their sec2 scale track.
    #[test]
    fn scale_progress_updaters_consume_the_blocks_without_state() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x15, 1, &[]));
        body.extend_from_slice(&op(0x16, 1, &[]));
        body.extend_from_slice(&op(0x17, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        for op in [0x15, 0x16, 0x17] {
            assert!(
                outcomes.iter().any(|(s, o, outcome)| {
                    *s == GeneratorSection::Updaters
                        && *o == op
                        && *outcome == GeneratorOpcodeOutcome::Decoded
                }),
                "sec3 {op:02X} must report decoded: {outcomes:?}"
            );
        }
    }

    // sec3 0x18/0x19/0x1A color.r/g/b ProgressValueUpdaters: no payload — they sample the
    // sec2 0x2A/0x2B/0x2C color tracks at life progress; the engine's rgb is spawn-time
    // only (research/xim ParticleGeneratorParser.kt sec3Handler), behind their sec2 color
    // track.
    #[test]
    fn color_rgb_progress_updaters_consume_the_blocks_without_state() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x18, 1, &[]));
        body.extend_from_slice(&op(0x19, 1, &[]));
        body.extend_from_slice(&op(0x1A, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        for op in [0x18, 0x19, 0x1A] {
            assert!(
                outcomes.iter().any(|(s, o, outcome)| {
                    *s == GeneratorSection::Updaters
                        && *o == op
                        && *outcome == GeneratorOpcodeOutcome::Decoded
                }),
                "sec3 {op:02X} must report decoded: {outcomes:?}"
            );
        }
    }

    // sec3 0x36/0x37/0x3B specular rotation.y/z and color.a ProgressValueUpdaters: no
    // payload — they sample the sec2 0x5A/0x5B/0x5F specular tracks; the engine does not
    // model the specular element (research/xim ParticleGeneratorParser.kt sec3Handler),
    // behind their sec2 specular track.
    #[test]
    fn specular_progress_updaters_consume_the_blocks_without_state() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x36, 1, &[]));
        body.extend_from_slice(&op(0x37, 1, &[]));
        body.extend_from_slice(&op(0x3B, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        for op in [0x36, 0x37, 0x3B] {
            assert!(
                outcomes.iter().any(|(s, o, outcome)| {
                    *s == GeneratorSection::Updaters
                        && *o == op
                        && *outcome == GeneratorOpcodeOutcome::Decoded
                }),
                "sec3 {op:02X} must report decoded: {outcomes:?}"
            );
        }
    }

    // sec3 0x0B ColorTransformApplier: no payload — arms the per-frame application of the
    // transform to the element's colour (particle_sim.rs; research/xim ParticleUpdaters.kt
    // ColorTransformApplier).
    #[test]
    fn color_transform_applier_arms_the_application() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_COLOR_TRANSFORM_APPLIER, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.color_transform_applier, "sec3 0x0B arms the applier");
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.color_transform_applier);
        assert!(
            outcomes.iter().any(|(s, o, outcome)| {
                *s == GeneratorSection::Updaters
                    && *o == SEC3_OPCODE_COLOR_TRANSFORM_APPLIER
                    && *outcome == GeneratorOpcodeOutcome::Decoded
            }),
            "sec3 0x0B must report decoded: {outcomes:?}"
        );
    }

    // sec2 0x1A ColorTransformVariance: four signed i16s (research/xim ParticleInitializers.kt
    // ColorTransformVariance).
    #[test]
    fn color_transform_variance_reads_the_four_i16s() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let mut payload = [0u8; 8];
        payload[0..2].copy_from_slice(&(-48i16).to_le_bytes());
        payload[2..4].copy_from_slice(&(-48i16).to_le_bytes());
        payload[4..6].copy_from_slice(&(32i16).to_le_bytes());
        sec2.extend(op(SEC2_OPCODE_COLOR_TRANSFORM_VARIANCE, 3, &payload));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(def.color_transform_variance, Some([-48, -48, 32, 0]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.color_transform_variance, None);
    }

    // sec3 0x25/0x33 ChildGeneratorBasicUpdater / ChildGeneratorUpdater: no payload — they
    // emit/update the sec2 0x44/0x53 child generator per particle; the engine has no
    // child-particle path (research/xim ParticleGeneratorParser.kt sec3Handler), behind
    // their sec2 child link.
    #[test]
    fn child_generator_updaters_consume_the_blocks_without_state() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x25, 1, &[]));
        body.extend_from_slice(&op(0x33, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        for op in [0x25, 0x33] {
            assert!(
                outcomes.iter().any(|(s, o, outcome)| {
                    *s == GeneratorSection::Updaters
                        && *o == op
                        && *outcome == GeneratorOpcodeOutcome::Decoded
                }),
                "sec3 {op:02X} must report decoded: {outcomes:?}"
            );
        }
    }

    // sec3 0x2F VelocityRotationUpdater: no payload — arms the per-frame collapse of all
    // velocity into +x and the copy of the particle's rotation into the velocity rotation
    // (particle_sim.rs; research/xim ParticleUpdaters.kt VelocityRotationUpdater).
    #[test]
    fn op_0x50_marks_the_generator_weather_weighted() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_WEATHER_WEIGHT, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.weather_weighted);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.weather_weighted);
    }

    #[test]
    fn velocity_rotation_updater_arms_the_collapse() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_VELOCITY_ROTATION_UPDATER, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.velocity_rotation_updater, "sec3 0x2F arms the updater");
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.velocity_rotation_updater);
        assert!(
            outcomes.iter().any(|(s, o, outcome)| {
                *s == GeneratorSection::Updaters
                    && *o == SEC3_OPCODE_VELOCITY_ROTATION_UPDATER
                    && *outcome == GeneratorOpcodeOutcome::Decoded
            }),
            "sec3 0x2F must report decoded: {outcomes:?}"
        );
    }

    #[test]
    fn point_list_position_updater_arms_the_path() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(SEC3_OPCODE_POINT_LIST_POSITION, 1, &[]));
        body.extend_from_slice(&op(OPCODE_END, 0, &[]));

        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(def.point_list_updater);
        assert!(
            outcomes.iter().any(|(s, o, outcome)| {
                *s == GeneratorSection::Updaters
                    && *o == SEC3_OPCODE_POINT_LIST_POSITION
                    && *outcome == GeneratorOpcodeOutcome::Decoded
            }),
            "sec3 0x34 must report decoded: {outcomes:?}"
        );
    }

    #[test]
    fn point_spawn_reads_the_list_the_pick_rule_and_the_camera_flag() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        for (opcode, flags, pick, camera_frame) in [
            (0x4E, 1u32, PointPick::Random, true),
            (0x4F, 0u32, PointPick::Counted, false),
        ] {
            let mut sec2 = setup.clone();
            let mut payload = [0u8; 12];
            payload[4..8].copy_from_slice(b"pts0");
            payload[8..12].copy_from_slice(&flags.to_le_bytes());
            sec2.extend(op(opcode, 4, &payload));
            sec2.extend(op(OPCODE_END, 0, &[]));
            let body = build(&sec2, 1, 1);
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(
                def.point_spawn,
                Some(PointSpawn {
                    list: *b"pts0",
                    pick,
                    camera_frame
                })
            );
        }
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.point_spawn, None);
    }

    // 0x53 ChildGeneratorSetup: the 0x44 shape — xim maps both opcodes to the same class
    // (research/xim ParticleGeneratorParser.kt sec2Handler).
    #[test]
    fn child_generator_twin_reads_the_child_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x53, 3, &[0, 0, 0, 0, b'k', b'i', b'd', b'2']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.child_generator_2, Some(*b"kid2"));
        assert_eq!(def.child_generator, None);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.child_generator_2, None);
    }

    // 0x5B KeyFrameValueSetup (specular rotation.z): the 0x5A shape bound to the specular
    // element's rotation z (research/xim ParticleGeneratorParser.kt).
    #[test]
    fn specular_rot_z_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x5B, 4, &[0, 0, 0, 0, b'n', b'0', b'r', b'z']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.specular_rot_z_track, Some(*b"n0rz"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.specular_rot_z_track, None);
    }

    // 0x5F KeyFrameValueSetup (specular color.a): the 0x5A shape bound to the specular
    // element's color alpha (research/xim ParticleGeneratorParser.kt).
    #[test]
    fn specular_color_a_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x5F, 4, &[0, 0, 0, 0, b's', b'p', b'a', b'0']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.specular_color_a_track, Some(*b"spa0"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.specular_color_a_track, None);
    }

    #[test]
    fn parent_attach_frame_is_a_no_payload_marker() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x9B, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.parent_attach_frame);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.parent_attach_frame);
    }

    // 0x45 ParentPositionCopyConfig: a no-payload marker (research/xim
    // ParticleInitializers.kt ParentPositionCopyConfig); some generators are referenced as
    // a child by a sec2 0x44 link.
    #[test]
    fn parent_position_copy_is_a_no_payload_marker() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x45, 1, &[]));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.parent_position_copy);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.parent_position_copy);
    }

    // 0x46 ParentVelocityConfig: one float, the multiplier on the parent's total velocity
    // (research/xim ParticleInitializers.kt ParentVelocityConfig).
    #[test]
    fn parent_velocity_reads_the_single_float() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x46, 2, &2.5f32.to_le_bytes()));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.parent_velocity, Some(2.5));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.parent_velocity, None);
    }

    // 0x44 ChildGeneratorSetup: [expectZero32, child generator DAT id] (research/xim
    // ParticleInitializers.kt ChildGeneratorSetup).
    #[test]
    fn child_generator_setup_reads_the_child_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x44, 3, &[0, 0, 0, 0, b'k', b'i', b'd', b'0']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.child_generator, Some(*b"kid0"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.child_generator, None);
    }

    // 0x6A — the third block of the child-generator family (research/XIClient CYyGenerator.cpp
    // ElemGenerate case 0x6A; research/xim ParticleInitializers.kt ChildGeneratorSetup).
    #[test]
    fn child_generator_third_block_reads_the_child_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x6A, 3, &[0, 0, 0, 0, b'k', b'i', b'd', b'3']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.child_generator_3, Some(*b"kid3"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.child_generator_3, None);
    }

    #[test]
    fn immediate_generator_reads_the_linked_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(
            SEC2_OPCODE_IMMEDIATE_GENERATOR,
            3,
            &[0, 0, 0, 0, b'a', b'8', b'0', b'2'],
        ));
        sec2.extend(op(
            SEC2_OPCODE_IMMEDIATE_GENERATOR,
            3,
            &[0, 0, 0, 0, b'a', b'8', b'0', b'3'],
        ));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.immediate_generators[..3],
            [Some(*b"a802"), Some(*b"a803"), None]
        );
        assert_eq!(def.child_generator, None);
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.immediate_generators, [None; MAX_IMMEDIATE_GENERATORS]);
    }

    // sec3 0x25/0x33/0x46 child-emission updaters: no-payload markers (research/xim
    // ParticleUpdaters.kt ChildGeneratorBasicUpdater / ChildGeneratorUpdater).
    #[test]
    fn child_emit_updaters_arm_their_flags() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        for opcode in [0x25u8, 0x33, 0x46] {
            let mut body = build(&setup, 1, 1);
            body.extend_from_slice(&SEC2_TERMINATOR);
            let sec3_body_index = body.len();
            body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
            body.extend_from_slice(&op(opcode, 1, &[]));
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            match opcode {
                0x25 => assert!(def.child_emit_basic),
                0x33 => assert!(def.child_emit_full),
                _ => assert!(def.child_emit_billboard),
            }
        }
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert!(!plain.child_emit_basic && !plain.child_emit_full && !plain.child_emit_billboard);
    }

    // 0x2A KeyFrameValueSetup (color.r): the 0x27/0x28/0x29 track shape bound to the
    // element's red channel (research/xim ParticleGeneratorParser.kt).
    #[test]
    fn color_r_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x2A, 4, &[0, 0, 0, 0, b'c', b'r', b'0', b'1']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.color_r_track, Some(*b"cr01"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.color_r_track, None);
    }

    // 0x2B KeyFrameValueSetup (color.g): the 0x27/0x28/0x29 track shape bound to the
    // element's green channel (research/xim ParticleGeneratorParser.kt).
    #[test]
    fn color_g_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x2B, 4, &[0, 0, 0, 0, b'c', b'g', b'0', b'1']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.color_g_track, Some(*b"cg01"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.color_g_track, None);
    }

    // 0x2C KeyFrameValueSetup (color.b): the 0x27/0x28/0x29 track shape bound to the
    // element's blue channel (research/xim ParticleGeneratorParser.kt).
    #[test]
    fn color_b_track_reads_the_keyframe_id() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x2C, 4, &[0, 0, 0, 0, b'c', b'b', b'0', b'1']));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.color_b_track, Some(*b"cb01"));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.color_b_track, None);
    }

    // 0x3B IncrementalRotationApplier: three floats, the per-axis rotation increment
    // (research/xim ParticleInitializers.kt IncrementalRotationApplier); the payloads are
    // radian angles.
    #[test]
    fn incremental_rotation_reads_the_three_floats() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        sec2.extend(op(0x3B, 4, &{
            let mut p = Vec::new();
            p.extend_from_slice(&0.1f32.to_le_bytes());
            p.extend_from_slice(&(-0.2f32).to_le_bytes());
            p.extend_from_slice(&0.3f32.to_le_bytes());
            p
        }));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.incremental_rotation, Some([0.1, -0.2, 0.3]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.incremental_rotation, None);
    }

    // 0x0A RotationVarianceInitializer: three floats, the per-axis bounds of the random
    // rotation added to the 0x09 base per particle (research/xim ParticleInitializers.kt
    // RotationVarianceInitializer); the payloads are radian angles.
    #[test]
    fn rotation_variance_reads_the_three_axis_bounds() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let mut base: Vec<u8> = Vec::new();
        for f in [0.1f32, 0.2, 0.3] {
            base.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x09, 4, &base));
        let mut var: Vec<u8> = Vec::new();
        for f in [0.05f32, 0.1, 0.15] {
            var.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x0A, 4, &var));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.init_rotation, [0.1, 0.2, 0.3]);
        assert_eq!(def.rotation_variance, Some([0.05, 0.1, 0.15]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.rotation_variance, None);
    }

    // 0x0C VelocityVarianceSetup (rotation): three floats, the per-axis bounds of the random
    // spin added to the 0x0B rate per particle (research/xim ParticleInitializers.kt — the
    // allocationOffset binds it to the rotation transform).
    #[test]
    fn rotation_velocity_variance_reads_the_three_axis_bounds() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let mut rate: Vec<u8> = Vec::new();
        for f in [0.0f32, 0.01, 0.0] {
            rate.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x0B, 4, &rate));
        let mut var: Vec<u8> = Vec::new();
        for f in [0.0f32, 0.005, 0.0] {
            var.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x0C, 4, &var));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.rotation_velocity, Some([0.0, 0.01, 0.0]));
        assert_eq!(def.rotation_velocity_variance, Some([0.0, 0.005, 0.0]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.rotation_velocity_variance, None);
    }

    // 0x11 SingleScaleVarianceInitializer: one float, the ufrand bound shared by every scale
    // axis per particle (research/xim ParticleInitializers.kt — scale += posRand(v)).
    #[test]
    fn single_scale_variance_reads_the_single_float() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        let mut base: Vec<u8> = Vec::new();
        for f in [0.1f32, 0.2, 0.3] {
            base.extend_from_slice(&f.to_le_bytes());
        }
        sec2.extend(op(0x0F, 4, &base));
        sec2.extend(op(0x11, 2, &0.05f32.to_le_bytes()));
        sec2.extend(op(OPCODE_END, 0, &[]));
        let body = build(&sec2, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.init_scale, [0.1, 0.2, 0.3]);
        assert_eq!(def.single_scale_variance, Some(0.05));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.single_scale_variance, None);
    }

    // 0x10 ScaleVarianceInitializer: three floats, the per-axis ufrand bound added to the 0x0F
    // base scale per particle (CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x10 —
    // field_EC.x/y/z += ufrand(payload)), behind a 0x0F base scale.
    #[test]
    fn scale_variance_reads_the_three_floats() {
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut payload = Vec::new();
        for f in [0.5f32, 0.25, 0.125] {
            payload.extend_from_slice(&f.to_le_bytes());
        }
        setup.extend(op(0x10, 4, &payload));
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.scale_variance, Some([0.5, 0.25, 0.125]));
        let plain = ParticleGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            1,
            1,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(plain.scale_variance, None);
    }

    // 0x1F SphericalPositionVarianceFull: nine floats, the camera flag u32, and the
    // azimuth-step u16, which CYyGenerator.cpp CYyGenerator::ElemGenerate case 0x1F reads as
    // 0 in the random-azimuth case and one higher than the step count otherwise.
    #[test]
    fn spherical_full_offset_draws_only_the_variance_and_turns_the_ring() {
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4);
        let mut sp = SphericalPositionVarianceFull {
            radius_variance: 0.5,
            base_radius: 2.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            tilt: 0.0,
            tilt_variance: 0.0,
            camera_oriented: false,
            azimuth_steps: 4,
        };
        assert!(
            close(sp.offset(0.0, 0.0, 0.0), [2.0, 0.0, 0.0]),
            "draw 0 is the base"
        );
        assert!(close(sp.offset(1.0, 0.0, 0.0), [2.5, 0.0, 0.0]));
        let half_pi = std::f32::consts::FRAC_PI_2;
        assert!(close(sp.offset(0.0, half_pi, 0.0), [0.0, 0.0, -2.0]));
        assert!(close(sp.offset(0.0, 0.0, half_pi), [0.0, 2.0, 0.0]));

        sp.rotation_y = half_pi;
        assert!(
            close(sp.offset(0.0, 0.0, 0.0), [0.0, 0.0, -2.0]),
            "rotation_y turns the ring like a further azimuth"
        );
        sp.rotation_y = 0.0;
        sp.rotation_z = half_pi;
        assert!(close(sp.offset(0.0, 0.0, 0.0), [0.0, 2.0, 0.0]));

        sp.rotation_z = 0.0;
        sp.axis_scale = [1.0, 3.0, 1.0];
        assert!(
            close(sp.offset(0.0, 0.0, half_pi), [0.0, 6.0, 0.0]),
            "the axis scales act after the ring rotation"
        );
    }

    #[test]
    fn spherical_full_reads_the_payload_fields() {
        let payload = |camera: u32, raw_steps: u16| {
            let mut p: Vec<u8> = Vec::new();
            for f in [0.25f32, 0.5, 1.0, 1.5, 2.0, 0.1, 0.2, 0.3, 0.4] {
                p.extend_from_slice(&f.to_le_bytes());
            }
            p.extend_from_slice(&camera.to_le_bytes());
            p.extend_from_slice(&raw_steps.to_le_bytes());
            p
        };
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(op(0x1F, 12, &payload(1, 4)));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
            .unwrap()
            .unwrap();
        let sp = def.spherical_full.expect("sec2 0x1F block");
        assert_eq!(sp.radius_variance, 0.25);
        assert_eq!(sp.base_radius, 0.5);
        assert_eq!(sp.axis_scale, [1.0, 1.5, 2.0]);
        assert_eq!(sp.rotation_z, 0.1);
        assert_eq!(sp.rotation_y, 0.2);
        assert_eq!(sp.tilt, 0.3);
        assert_eq!(sp.tilt_variance, 0.4);
        assert!(sp.camera_oriented);
        assert_eq!(sp.azimuth_steps, 5);

        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(op(0x1F, 12, &payload(0, 0)));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 1, 1))
            .unwrap()
            .unwrap();
        let sp = def.spherical_full.expect("sec2 0x1F block");
        assert!(!sp.camera_oriented);
        assert_eq!(sp.azimuth_steps, 0, "raw 0 is the random-azimuth case");

        let plain = ParticleGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            1,
            1,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(plain.spherical_full, None);
    }

    // 0x12 ScaleVelocitySetup: three floats, the per-frame scale rate per axis; only the sec3
    // 0x08 ScaleUpdater integrates it (research/xim ParticleUpdaters.kt — scale += velocity ×
    // elapsedFrames; retail's ElemGenerate shares the 0x0B/0x12 memcpy case).
    #[test]
    fn scale_velocity_reads_the_three_axis_rate() {
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(op(0x12, 4, &vec3_payload([0.0, 0.01, 0.0])));
        let rate_only = ParticleGeneratorDef::parse(&build(&sec2, 120, 0x1400))
            .unwrap()
            .unwrap();
        assert_eq!(rate_only.scale_velocity, Some([0.0, 0.01, 0.0]));
        assert!(!rate_only.scale_updater);
        assert_eq!(rate_only.scale_rate(), None);

        let body = with_section(build(&sec2, 120, 0x1400), 0x78, &op(0x08, 1, &[]));
        let growing = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(growing.scale_updater);
        assert_eq!(growing.scale_rate(), Some([0.0, 0.01, 0.0]));
    }

    // 0x13 VelocityVarianceSetup (scale): three floats, the per-axis variance bound on the
    // 0x12 scale velocity (research/xim ParticleInitializers.kt VelocityVarianceSetup — the
    // allocationOffset binds it to the scale transform; retail's shared 0x03/0x0C/0x13 case
    // adds frand(bounds) to the transform's velocity).
    #[test]
    fn scale_velocity_variance_reads_the_three_floats() {
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(op(0x13, 4, &vec3_payload([0.0, 0.005, 0.0])));
        let def = ParticleGeneratorDef::parse(&build(&sec2, 120, 0x1400))
            .unwrap()
            .unwrap();
        assert_eq!(def.scale_velocity_variance, Some([0.0, 0.005, 0.0]));
        let plain = ParticleGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            120,
            0x1400,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(plain.scale_velocity_variance, None);
    }

    // research/xim ParticleInitializers.kt — renderStateFlags is the u16 after the
    // billboard flags; 0x1000 picks retail's NonZeroOneTSS element (CMoD3m.cpp CMoD3m::Draw).
    #[test]
    fn render_state_flag_selects_ignore_texture_alpha_element() {
        let element = |render_state: u16| {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            setup[4 + 2..4 + 4].copy_from_slice(&render_state.to_le_bytes());
            let body = build(&setup, 1, 1);
            ParticleGeneratorDef::parse(&body)
                .unwrap()
                .unwrap()
                .ignore_texture_alpha
        };
        assert!(!element(0x0000));
        assert!(!element(0x0FFF), "only bit 0x1000 selects the element");
        assert!(element(0x1000));
        assert!(element(0x1200), "other render-state bits do not mask it");
    }

    #[test]
    fn the_header_names_the_fog_area() {
        let mut body = build(&setup_with_link(LinkedDataKind::STATIC_MESH), 1, 1);
        let area = |body: &[u8]| ParticleGeneratorDef::parse(body).unwrap().unwrap().area;
        assert_eq!(area(&body), 0);
        body[AREA_OFFSET..AREA_OFFSET + 4].copy_from_slice(b"ev01");
        assert_eq!(
            area(&body),
            crate::mzb::area_resource_id_from_dir_name(b"ev01")
        );
    }

    // CMoElem.cpp CMoElem::PrepDX — fog is on unless the element sets 0x0200.
    #[test]
    fn render_state_flag_0x0200_disables_fog() {
        let fogged = |render_state: u16| {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            setup[4 + 2..4 + 4].copy_from_slice(&render_state.to_le_bytes());
            let body = build(&setup, 1, 1);
            ParticleGeneratorDef::parse(&body)
                .unwrap()
                .unwrap()
                .fog_enabled
        };
        assert!(fogged(0x0000));
        assert!(fogged(0x1000));
        assert!(!fogged(0x0200));
        assert!(!fogged(0x1200));
    }

    // CMoElem.cpp CMoElem::OnDraw / CMoElem::PrepDX — Lower Jeuno's sea group as shipped in
    // DAT 345: `down` is billboard 0x1000 / render-state 0x0800, `col1` and both sheets are
    // render-state 0x0040.
    #[test]
    fn render_state_and_billboard_words_select_draw_priority_and_depth_write() {
        let parsed = |billboard: u16, render_state: u16| {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            setup[4..4 + 2].copy_from_slice(&billboard.to_le_bytes());
            setup[4 + 2..4 + 4].copy_from_slice(&render_state.to_le_bytes());
            let body = build(&setup, 1, 1);
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            (def.draw_priority, def.depth_write)
        };
        assert_eq!(parsed(0x0000, 0x0000), (DrawPriority::Depth, false));
        assert_eq!(parsed(0x1000, 0x0800), (DrawPriority::Low, true));
        assert_eq!(parsed(0x0000, 0x0040), (DrawPriority::Pinned, false));
        assert_eq!(
            parsed(0x0000, 0x0840),
            (DrawPriority::Low, false),
            "low priority is tested after the pinned key and overrides it"
        );
    }

    // CYyGenerator.cpp CYyGenerator::ElemGenerate opcode 0x30 — one float, the sort offset.
    #[test]
    fn opcode_0x30_sets_the_sort_offset() {
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        setup.extend(op(0x30, 2, &7.5f32.to_le_bytes()));
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.sort_offset, 7.5);
        let plain = setup_with_link(LinkedDataKind::STATIC_MESH);
        let body = build(&plain, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.sort_offset, 0.0);
    }

    // 0x72 ProjectionBiasInitializer: two floats — param0 lands in sort_offset (the same
    // field_128 0x30 writes), param1 is kept as the actor depth-scale factor
    // (research/xim ParticleInitializers.kt ProjectionBiasInitializer); no 0x30 co-occurrence.
    #[test]
    fn projection_bias_reads_the_two_floats() {
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut payload = Vec::new();
        for f in [-0.5f32, 2.0] {
            payload.extend_from_slice(&f.to_le_bytes());
        }
        setup.extend(op(0x72, 3, &payload));
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.sort_offset, -0.5);
        assert_eq!(def.projection_bias, Some([-0.5, 2.0]));
        let plain = ParticleGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            1,
            1,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(plain.sort_offset, 0.0);
        assert_eq!(plain.projection_bias, None);
    }

    // 0x17 ColorVarianceSetup: four bytes / 255, the per-channel upward variance bound
    // (research/xim ParticleInitializers.kt ColorVarianceSetup); the alpha byte is 0,
    // behind a 0x16 base color.
    #[test]
    fn color_variance_reads_the_four_bytes() {
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        setup.extend(op(0x17, 2, &[20u8, 10, 5, 0]));
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.color_variance,
            Some([20.0 / 255.0, 10.0 / 255.0, 5.0 / 255.0, 0.0])
        );
        let plain = ParticleGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            1,
            1,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(plain.color_variance, None);
    }

    // 0x19 ColorTransformSetup: four i16s, parsed only — the retail decompile's ElemGenerate
    // has no 0x19 case and xim's drawers never read the allocated transform
    // (research/xim ParticleInitializers.kt ColorTransformSetup); the alpha is 0, behind a
    // 0x16 base color.
    #[test]
    fn color_transform_reads_the_four_i16s() {
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut payload = Vec::new();
        for v in [-160i16, -160, 0, 0] {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        setup.extend(op(0x19, 3, &payload));
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.color_transform, Some([-160, -160, 0, 0]));
        let plain = ParticleGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            1,
            1,
        ))
        .unwrap()
        .unwrap();
        assert_eq!(plain.color_transform, None);
    }

    // sec3 0x0C ColorTransformModifier: four i16s, the per-frame rate on the sec2 0x19
    // color transform (research/xim ParticleUpdaters.kt ColorTransformModifier).
    #[test]
    fn color_transform_modifier_reads_the_four_i16s() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut payload = Vec::new();
        for v in [1i16, -2, 3, 0] {
            payload.extend_from_slice(&v.to_le_bytes());
        }
        let mut body = build(&setup, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(&op(0x0C, 3, &payload));
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.color_transform_modifier, Some([1, -2, 3, 0]));
        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.color_transform_modifier, None);
    }

    fn vec3_payload(v: [f32; 3]) -> Vec<u8> {
        v.iter().flat_map(|f| f.to_le_bytes()).collect()
    }

    /// Appends a section stream after the body and points the section word at it.
    fn with_section(mut body: Vec<u8>, offset_word: usize, stream: &[u8]) -> Vec<u8> {
        body.extend_from_slice(&SEC2_TERMINATOR);
        let at = body.len();
        body[offset_word..offset_word + 4].copy_from_slice(&((at + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(stream);
        body
    }

    // The Home Point crystal `bnd0`: sec2 0x0B (0, -0.0157, 0) with a sec3 0x05 updater turns;
    // the same rate with no updater does not (effects.md "What MOVES an effect").
    #[test]
    fn rotation_velocity_spins_only_with_the_sec3_updater() {
        const BND0_YAW_PER_FRAME: f32 = -0.015_707_5;
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(op(0x0B, 4, &vec3_payload([0.0, BND0_YAW_PER_FRAME, 0.0])));
        let rate_only = ParticleGeneratorDef::parse(&build(&sec2, 120, 0x1400))
            .unwrap()
            .unwrap();
        assert_eq!(
            rate_only.rotation_velocity,
            Some([0.0, BND0_YAW_PER_FRAME, 0.0])
        );
        assert!(!rate_only.rotation_updater);
        assert_eq!(rate_only.spin(), None);

        let body = with_section(build(&sec2, 120, 0x1400), 0x78, &op(0x05, 1, &[]));
        let spinning = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(spinning.rotation_updater);
        assert_eq!(spinning.spin(), Some([0.0, BND0_YAW_PER_FRAME, 0.0]));

        let updater_only = ParticleGeneratorDef::parse(&with_section(
            build(&setup_with_link(LinkedDataKind::STATIC_MESH), 120, 0x1400),
            0x78,
            &op(0x05, 1, &[]),
        ))
        .unwrap()
        .unwrap();
        assert_eq!(
            updater_only.spin(),
            None,
            "an updater with no rate has nothing to add"
        );
    }

    // CYyGenerator.cpp CYyGenerator::ElemDie case 5 — the section-4 relife opcode every idle Home
    // Point layer carries.
    #[test]
    fn section_4_relife_opcode_is_read() {
        let plain = ParticleGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            120,
            0x1400,
        ))
        .unwrap()
        .unwrap();
        assert!(!plain.relife_on_expiry);

        let body = with_section(
            build(&setup_with_link(LinkedDataKind::STATIC_MESH), 120, 0x1400),
            0x7C,
            &op(0x05, 1, &[]),
        );
        let relife = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(relife.relife_on_expiry);

        let other = with_section(
            build(&setup_with_link(LinkedDataKind::STATIC_MESH), 120, 0x1400),
            0x7C,
            &op(0x04, 1, &[]),
        );
        assert!(
            !ParticleGeneratorDef::parse(&other)
                .unwrap()
                .unwrap()
                .relife_on_expiry
        );
    }

    #[test]
    fn section_4_emit_child_blocks_keep_every_child_in_order() {
        let mut blocks = Vec::new();
        for id in [b"chi1", b"chi2", b"chi3"] {
            let mut payload = [0u8; 8];
            payload[4..].copy_from_slice(id);
            blocks.extend(op(SEC4_OPCODE_EMIT_CHILD, 3, &payload));
        }
        let body = with_section(
            build(&setup_with_link(LinkedDataKind::STATIC_MESH), 120, 0x1400),
            0x7C,
            &blocks,
        );
        let mut outcomes: Vec<(GeneratorSection, u8, GeneratorOpcodeOutcome)> = Vec::new();
        let def = ParticleGeneratorDef::parse_reporting(&body, &mut |s, op, o| {
            outcomes.push((s, op, o));
        })
        .unwrap()
        .unwrap();
        assert!(!def.relife_on_expiry);
        assert_eq!(
            def.emit_child_ids.iter().flatten().collect::<Vec<_>>(),
            [b"chi1", b"chi2", b"chi3"]
        );
        assert!(outcomes.iter().any(|(s, o, r)| {
            *s == GeneratorSection::ElementDie
                && *o == SEC4_OPCODE_EMIT_CHILD
                && *r == GeneratorOpcodeOutcome::Decoded
        }));
    }

    /// `bnd0`'s StandardSetup carries the specular selector in the high u16 of its setup dword.
    #[test]
    fn specular_selector_and_params_are_read() {
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        setup[4 + 2..4 + 4].copy_from_slice(&0x0101u16.to_le_bytes());
        let mut payload = vec3_payload([0.0349, -0.5410, 0.6108]);
        payload.extend_from_slice(b"nami");
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(&10.0f32.to_le_bytes());
        payload.extend_from_slice(&30.0f32.to_le_bytes());
        payload.extend_from_slice(&[0xAA, 0xAA, 0x8C, 0x80]);
        payload.extend_from_slice(&3u32.to_le_bytes());
        setup.extend(op(0x55, 10, &payload));
        let def = ParticleGeneratorDef::parse(&build(&setup, 120, 0x1400))
            .unwrap()
            .unwrap();
        assert!(def.specular_element);
        let spec = def.specular.expect("0x55 record");
        assert_eq!(spec.texture, Some(*b"nami"));
        assert_eq!(spec.vector, [0.0349, -0.5410, 0.6108]);
        assert_eq!((spec.unknown_a, spec.unknown_b), (10.0, 30.0));
        assert_eq!(spec.color_rgba, [0xAA, 0xAA, 0x8C, 0x80]);
        assert_eq!(spec.flags, 3);

        let common = ParticleGeneratorDef::parse(&build(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            120,
            0x1400,
        ))
        .unwrap()
        .unwrap();
        assert!(!common.specular_element);
        assert_eq!(common.specular, None);
    }

    #[test]
    fn specular_class_elements_parse_unfogged_and_unlit() {
        let parsed = |link: u8, render_state: u16| {
            let mut setup = setup_with_link(link);
            setup[4 + 2..4 + 4].copy_from_slice(&render_state.to_le_bytes());
            let def = ParticleGeneratorDef::parse(&build(&setup, 100, 0x1000))
                .unwrap()
                .unwrap();
            (def.specular_element, def.fog_enabled, def.lit)
        };
        // Payload fog on and lighting on, both overridden by the class.
        assert_eq!(
            parsed(LinkedDataKind::STATIC_MESH, 0x0101),
            (true, false, false)
        );
        // Without the selector the payload bits apply.
        assert_eq!(
            parsed(LinkedDataKind::STATIC_MESH, 0x0001),
            (false, true, true)
        );
        // The zone-projected and distortion-model selectors take precedence.
        assert_eq!(
            parsed(LinkedDataKind::STATIC_MESH, 0x0121),
            (false, true, true)
        );
        assert_eq!(
            parsed(LinkedDataKind::STATIC_MESH, 0x0111),
            (false, true, true)
        );
        // A sprite sheet (ROM/216/127.DAT `hh01`) does not build the class.
        assert_eq!(
            parsed(LinkedDataKind::SPRITE_SHEET, 0x0101),
            (false, true, true)
        );
    }

    #[test]
    fn specular_class_takes_all_three_factory_link_types() {
        for link in [0x0B, 0x0C, 0x1F] {
            assert!(selects_specular_element_class(link, 0x0100), "{link:#x}");
        }
        for link in [LinkedDataKind::SPRITE_SHEET, LinkedDataKind::WEIGHTED_MESH] {
            assert!(!selects_specular_element_class(link, 0x0100), "{link:#x}");
        }
    }

    /// Heat Wave's `ka01` (Eastern Altepa Desert, `weat/heat`) sets 0x0010 in the high u16 of its
    /// setup dword over a static-mesh link; the same bit on a sprite sheet selects no other class.
    #[test]
    fn distortion_model_selector_is_read_for_mesh_links_only() {
        let with_flag = |link: u8, render_state: u16| {
            let mut setup = setup_with_link(link);
            setup[4 + 2..4 + 4].copy_from_slice(&render_state.to_le_bytes());
            ParticleGeneratorDef::parse(&build(&setup, 100, 0x1000))
                .unwrap()
                .unwrap()
        };
        assert!(with_flag(LinkedDataKind::STATIC_MESH, 0x0010).distortion_model);
        assert!(with_flag(LinkedDataKind::WEIGHTED_MESH, 0x0010).distortion_model);
        assert!(!with_flag(LinkedDataKind::STATIC_MESH, 0x0244).distortion_model);
        assert!(!with_flag(LinkedDataKind::SPRITE_SHEET, 0x0010).distortion_model);
    }

    /// The Waypoint floor glow `grz1` (DAT 52715) sets 0x0020 in the high u16 over a static-mesh
    /// link. The factory tests that bit before the distortion bit for a D3m resource.
    #[test]
    fn zone_projected_selector_is_read_for_static_mesh_links_only() {
        let with_flag = |link: u8, render_state: u16| {
            let mut setup = setup_with_link(link);
            setup[4 + 2..4 + 4].copy_from_slice(&render_state.to_le_bytes());
            ParticleGeneratorDef::parse(&build(&setup, 100, 0x1000))
                .unwrap()
                .unwrap()
        };
        assert!(with_flag(LinkedDataKind::STATIC_MESH, 0x0020).zone_projected);
        assert!(!with_flag(LinkedDataKind::STATIC_MESH, 0x0010).zone_projected);
        assert!(!with_flag(LinkedDataKind::SPRITE_SHEET, 0x0020).zone_projected);
        assert!(!with_flag(LinkedDataKind::WEIGHTED_MESH, 0x0020).zone_projected);
        let both = with_flag(LinkedDataKind::STATIC_MESH, 0x0030);
        assert!(both.zone_projected && !both.distortion_model);
        assert!(with_flag(LinkedDataKind::WEIGHTED_MESH, 0x0030).distortion_model);
    }

    #[test]
    fn op_0x42_marks_an_element_that_is_born_on_the_ground() {
        let plain = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut marked = plain.clone();
        marked.extend(op(0x42, 1, &[]));
        let parsed = |setup: &[u8]| {
            ParticleGeneratorDef::parse(&build(setup, 1, 1))
                .unwrap()
                .unwrap()
        };
        assert!(parsed(&marked).ground_snap);
        assert!(!parsed(&plain).ground_snap);
    }

    /// The words of the shipped projected generators. The Planar Rift `pou0` and `pou4`
    /// (ROM/263/55.DAT) hold 0x44 and 0x48.
    #[test]
    fn op_0x43_selects_the_ground_blend_of_a_projected_element() {
        let parsed = |word: u16| {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            setup[4 + 2..4 + 4].copy_from_slice(&0x0020u16.to_le_bytes());
            let [low, high] = word.to_le_bytes();
            setup.extend(op(0x43, 2, &[low, high, 0, 0]));
            ParticleGeneratorDef::parse(&build(&setup, 1, 1))
                .unwrap()
                .unwrap()
        };
        for (word, blend) in [
            (0x48, ParticleBlend::Additive),
            (0x8068, ParticleBlend::Additive),
            (0x44, ParticleBlend::Blend),
            (0x46, ParticleBlend::Darken),
            (0x42, ParticleBlend::Subtract),
            (0x43, ParticleBlend::Subtract),
        ] {
            let def = parsed(word);
            assert_eq!(def.ground_blend_word, Some(word));
            assert_eq!(def.ground_blend(), blend, "{word:#x}");
            assert_eq!(def.blend, ParticleBlend::Additive, "the mesh blend stays");
        }
        let unset = ParticleGeneratorDef {
            blend: ParticleBlend::Blend,
            ..Default::default()
        };
        assert_eq!(unset.ground_blend(), ParticleBlend::Blend);
    }

    #[test]
    fn a_blend_word_with_a_high_byte_fixes_the_element_alpha() {
        assert_eq!(fixed_blend_alpha(0x8068), Some(0xFF));
        assert_eq!(fixed_blend_alpha(0x7F64), Some(0xFE));
        assert_eq!(fixed_blend_alpha(0x5068), Some(0xA0));
        assert_eq!(fixed_blend_alpha(0x2862), Some(0x28));
        assert_eq!(fixed_blend_alpha(0x0044), None);
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        setup.extend(op(0x1E, 2, &[0x64, 0x49, 0, 0]));
        let def = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(def.fixed_blend_alpha, Some(0x92));
    }

    #[test]
    fn blend_bytes_0x43_and_0x47_are_read_whole() {
        for (p0, blend) in [
            (0x03, ParticleBlend::Blend),
            (0x43, ParticleBlend::Subtract),
            (0x47, ParticleBlend::Darken),
        ] {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            setup.extend(op(0x1E, 2, &[p0, 0, 0, 0]));
            let def = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
                .unwrap()
                .unwrap();
            assert_eq!(def.blend, blend, "{p0:#x}");
        }
    }

    // CMoD3m.cpp CMoD3m::Draw keys the TEXTUREFACTOR-alpha promotion on the exact blend byte, which
    // the ParticleBlend collapse (0x03/0x44/0x64 all -> Blend) cannot express.
    #[test]
    fn blend_byte_survives_the_blend_func_collapse() {
        let parsed = |p0: u8| {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            setup.extend(op(0x1E, 2, &[p0, 0, 0, 0]));
            let body = build(&setup, 1, 1);
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            (def.blend, def.blend_byte)
        };
        assert_eq!(parsed(0x44), (ParticleBlend::Blend, 0x44));
        assert_eq!(parsed(0x64), (ParticleBlend::Blend, 0x64));
        assert_eq!(parsed(0x48), (ParticleBlend::Additive, 0x48));
    }

    #[test]
    fn static_mesh_setup_reports_static_mesh_kind() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.mesh_kind, ParticleMeshKind::StaticMesh);
    }

    // Breakga's ge34 links a ring (0x24) and vib0 a null element (0x57). Neither names a resource,
    // so the routine-start parse claims them while the zone-facing parse still declines them.
    #[test]
    fn resource_less_links_parse_for_routine_starts_only() {
        for (kind, expected) in [
            (LinkedDataKind::RING_MESH, ParticleMeshKind::RingMesh),
            (LinkedDataKind::NULL_PARTICLE, ParticleMeshKind::Null),
        ] {
            let body = build(&setup_with_link(kind), 1, 1);
            let def = ParticleGeneratorDef::parse_detailed(&body, &mut |_, _, _, _, _| {})
                .unwrap()
                .unwrap();
            assert_eq!(def.mesh_kind, expected);
            assert!(ParticleGeneratorDef::parse(&body).unwrap().is_none());
        }
    }

    #[test]
    fn singleton_when_max_life_zero() {
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        setup[4 + 8..4 + 12].copy_from_slice(b"sea0");
        // max life left at 0
        let body = build(&setup, 1, 1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.is_singleton());
    }

    // The attach word is two indices plus a mode and two fit nibbles, pinned on words read out
    // of the installed DATs.
    #[test]
    fn attach_word_carries_mode_two_references_and_fit_nibbles() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let parse = |attach_flags: u16, additional: u16| {
            ParticleGeneratorDef::parse(&build_attached(&setup, 1, 1, attach_flags, additional))
                .unwrap()
                .unwrap()
        };

        let level_up = parse(0x0011, 0x0000);
        assert_eq!(level_up.attach_mode, attach_mode::SOURCE);
        assert_eq!(level_up.attach_type, AttachType::SourceActor);
        assert_eq!(level_up.attach_eid, 1);
        assert_eq!(level_up.attach_target_reference, 0);
        assert_eq!(
            (level_up.attach_position_fit, level_up.attach_model_fit),
            (0, 0)
        );

        let poison = parse(0x5402, 0x0880);
        assert_eq!(poison.attach_mode, attach_mode::TARGET);
        assert_eq!(poison.attach_type, AttachType::TargetActor);
        assert_eq!(poison.attach_eid, 0);
        assert_eq!(poison.attach_target_reference, 21);
        assert_eq!(
            (poison.attach_position_fit, poison.attach_model_fit),
            (8, 8)
        );

        let fits = parse(
            0x0000,
            (3 << ADDITIONAL_ATTACH_POSITION_FIT_SHIFT) | (5 << ADDITIONAL_ATTACH_MODEL_FIT_SHIFT),
        );
        assert_eq!((fits.attach_position_fit, fits.attach_model_fit), (3, 5));

        let contact = parse(
            u16::from(attach_mode::TARGET_WITH_SOURCE_YAW) | (49 << ATTACH_TARGET_REFERENCE_SHIFT),
            0,
        );
        assert_eq!(contact.attach_mode, attach_mode::TARGET_WITH_SOURCE_YAW);
        assert_eq!(contact.attach_target_reference, 49);
        assert_eq!(contact.attach_eid, 0);

        let weapon = parse(0x0409 | (7 << ATTACH_EID_LOW_SHIFT), 0);
        assert_eq!(weapon.attach_type, AttachType::SourceReferenceMatrix);
        assert_eq!(weapon.attach_mode, 9);
        assert_eq!(weapon.attach_eid, 7);
        let high = parse(
            0x0409 | (5 << ATTACH_EID_LOW_SHIFT),
            ADDITIONAL_ATTACH_EID_TOP_BIT,
        );
        assert_eq!(high.attach_eid, 69);

        let two_point = parse(
            u16::from(attach_mode::TARGET),
            ADDITIONAL_ATTACH_MODE_HIGH_BIT,
        );
        assert_eq!(two_point.attach_mode, 18);
        assert_eq!(two_point.attach_type, AttachType::TargetActor);

        for unknown in [0x7u16, 0x8, 0xD] {
            assert_eq!(AttachType::from_flag(unknown), None);
            let def = parse(unknown, 0);
            assert_eq!(def.attach_type, AttachType::None);
            assert_eq!(u16::from(def.attach_mode), unknown);
        }
    }

    // body[0x10] and body[0x14] hold the position and model fit factors; a stored 0 reads as 1.
    // ROM/0/0.DAT neri/gn10..gn12 store 0.5 in both (kuluu-next-ptu4.10).
    #[test]
    fn fit_factors_follow_the_attach_word_and_default_to_one() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut body = build_attached(&setup, 1, 1, 0x0001, 0x0140);
        let unset = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            (unset.position_fit_factor, unset.model_fit_factor),
            (1.0, 1.0)
        );

        body[POSITION_FIT_FACTOR_OFFSET..POSITION_FIT_FACTOR_OFFSET + 4]
            .copy_from_slice(&0.25f32.to_le_bytes());
        body[MODEL_FIT_FACTOR_OFFSET..MODEL_FIT_FACTOR_OFFSET + 4]
            .copy_from_slice(&0.5f32.to_le_bytes());
        let set = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!((set.position_fit_factor, set.model_fit_factor), (0.25, 0.5));
        assert_eq!((set.attach_position_fit, set.attach_model_fit), (4, 1));
    }

    // A sound generator keeps the whole attach word, so it can sound from the attach frame a
    // particle generator with the same word uses. ROM/13/35.DAT g0s0 is mode 1, reference 1.
    #[test]
    fn sound_generators_keep_the_attach_word_a_particle_generator_reads() {
        let attach_word = u16::from(attach_mode::SOURCE) | (1 << ATTACH_EID_LOW_SHIFT) | 0x0800;
        let body_linking = |kind| {
            let mut body = build_attached(&setup_with_link(kind), 1, 0, attach_word, 0x0140);
            body[POSITION_FIT_FACTOR_OFFSET..POSITION_FIT_FACTOR_OFFSET + 4]
                .copy_from_slice(&0.25f32.to_le_bytes());
            body
        };
        let sound = SoundGeneratorDef::parse(&body_linking(LinkedDataKind::AUDIO))
            .unwrap()
            .unwrap();
        let mesh = ParticleGeneratorDef::parse(&body_linking(LinkedDataKind::STATIC_MESH))
            .unwrap()
            .unwrap();

        assert_eq!(sound.attach_type, AttachType::SourceActor);
        assert_eq!(
            (sound.attach_mode, sound.attach_eid),
            (attach_mode::SOURCE, 1)
        );
        assert_eq!(
            (
                sound.attach_type,
                sound.attach_mode,
                sound.attach_eid,
                sound.attach_target_reference,
                sound.attach_position_fit,
                sound.attach_model_fit,
                sound.position_fit_factor,
                sound.model_fit_factor,
            ),
            (
                mesh.attach_type,
                mesh.attach_mode,
                mesh.attach_eid,
                mesh.attach_target_reference,
                mesh.attach_position_fit,
                mesh.attach_model_fit,
                mesh.position_fit_factor,
                mesh.model_fit_factor,
            )
        );
        assert_eq!(sound.attach_target_reference, 2);
        assert_eq!(sound.position_fit_factor, 0.25);
    }

    fn real_file(file_id: u32) -> Option<Vec<u8>> {
        let root = crate::archive::open_test_install()?;
        let Ok(loc) = root.resolve(file_id) else {
            eprintln!("SKIP: file {file_id} is unresolvable in this install");
            return None;
        };
        std::fs::read(loc.path_under(&root)).ok()
    }

    type ScopedDef = ([u8; 4], [u8; 4], ParticleGeneratorDef);

    fn real_particle_defs(file_id: u32) -> Option<Vec<ScopedDef>> {
        let bytes = real_file(file_id)?;
        let tree = crate::chunk::walk_tree(&bytes);
        let mut defs = Vec::new();
        crate::resource_dir::collect_in_dir(
            &tree,
            [0; 4],
            crate::kind::ChunkKind::Generator as u8,
            &mut |dir, node| {
                if let Ok(Some(def)) = ParticleGeneratorDef::parse(node.chunk.data) {
                    defs.push((dir, node.chunk.name, def));
                }
            },
        );
        Some(defs)
    }

    // Real-DAT guard: Poison's completion-effect generators (file 3020) all carry mode 2 with
    // target reference 21 — the venom cloud sits on the victim's reference 21, scaled by the
    // victim's size wherever the fit nibbles are set.
    #[test]
    fn real_dat_poison_generators_attach_to_the_targets_reference_21() {
        const POISON_EFFECT_FILE_ID: u32 = 3020;
        let Some(defs) = real_particle_defs(POISON_EFFECT_FILE_ID) else {
            return;
        };
        assert!(
            !defs.is_empty(),
            "no particle generators parsed from file 3020"
        );
        for (_, name, def) in &defs {
            let name = String::from_utf8_lossy(name);
            assert_eq!(def.attach_type, AttachType::TargetActor, "{name}");
            assert_eq!(def.attach_mode, attach_mode::TARGET, "{name}");
            assert_eq!(def.attach_eid, 0, "{name}");
            assert_eq!(def.attach_target_reference, 21, "{name}");
            assert_eq!(def.attach_position_fit, def.attach_model_fit, "{name}");
            assert!(
                matches!(def.attach_position_fit, 0 | 8),
                "{name} fit nibble {}",
                def.attach_position_fit
            );
        }
    }

    // ROM/0/0.DAT `hit1`: the melee hit sparks are target-side modes 2/2/4/2 carrying target
    // reference 49, the ring selector nearest the attacker.
    #[test]
    fn real_dat_hit_sparks_carry_target_reference_49() {
        const GLOBAL_EFFECT_FILE_ID: u32 = 0;
        const HIT_SPARK_DIR: [u8; 4] = *b"hit1";
        const NEAREST_RING_TO_OTHER_ACTOR: u8 = 49;
        let Some(defs) = real_particle_defs(GLOBAL_EFFECT_FILE_ID) else {
            return;
        };
        let expected = [
            (*b"g010", attach_mode::TARGET),
            (*b"g011", attach_mode::TARGET),
            (*b"g012", attach_mode::TARGET_WITH_SOURCE_YAW),
            (*b"g013", attach_mode::TARGET),
        ];
        for (name, mode) in expected {
            let (_, _, def) = defs
                .iter()
                .find(|(dir, n, _)| *dir == HIT_SPARK_DIR && *n == name)
                .unwrap_or_else(|| panic!("hit1 defines {}", String::from_utf8_lossy(&name)));
            let name = String::from_utf8_lossy(&name);
            assert_eq!(def.attach_mode, mode, "{name}");
            assert_eq!(def.attach_eid, 0, "{name}");
            assert_eq!(
                def.attach_target_reference, NEAREST_RING_TO_OTHER_ACTOR,
                "{name}"
            );
            assert_eq!(
                (def.attach_position_fit, def.attach_model_fit),
                (0, 0),
                "{name}"
            );
        }
    }

    // ROM/13/35.DAT, the level-up effect: the attached generators carry mode 1, source
    // reference 1 and no fit; the lettering ghost `g004` is unattached.
    #[test]
    fn real_dat_level_up_generators_attach_to_the_casters_reference_1() {
        const LEVEL_UP_EFFECT_PINNED_FILE_ID: u32 = 3310;
        let Some(defs) = real_particle_defs(LEVEL_UP_EFFECT_PINNED_FILE_ID) else {
            return;
        };
        let by_name = |name: &[u8; 4]| {
            defs.iter()
                .find(|(_, n, _)| n == name)
                .map(|(_, _, def)| def)
                .unwrap_or_else(|| panic!("3310 defines {}", String::from_utf8_lossy(name)))
        };
        for name in [b"g000", b"g001", b"g002"] {
            let def = by_name(name);
            let name = String::from_utf8_lossy(name);
            assert_eq!(def.attach_mode, attach_mode::SOURCE, "{name}");
            assert_eq!(def.attach_eid, 1, "{name}");
            assert_eq!(def.attach_target_reference, 0, "{name}");
            assert_eq!(
                (def.attach_position_fit, def.attach_model_fit),
                (0, 0),
                "{name}"
            );
        }
        assert_eq!(by_name(b"g004").attach_mode, attach_mode::UNATTACHED);
    }

    // kuluu-ln1q was filed on the premise that retail gates weat/<tag> activation on a predicate
    // other than the auto-run bit we test. It does not: WeatherTransition.cpp ActivateWeatherGenerators reads
    // `gen->flags & 0x1000`, and the ConstructFromData offset mapping puts that bit on the byte
    // XIM calls genFlags. Pin the two views onto one field so nobody re-derives it.
    #[test]
    fn real_dat_auto_run_is_the_retail_weather_activation_bit() {
        const XIM_GEN_FLAGS_BYTE: usize = GEN_FLAGS_OFFSET + 1;
        const XIM_GEN_FLAG_AUTO_RUN: u8 = 0x10;
        let Some(bytes) = real_zone_dat(LA_THEINE_ZONE_DAT) else {
            return;
        };
        let mut seen = 0;
        for c in crate::chunk::walk(&bytes).flatten() {
            if crate::kind::ChunkKind::from_u8(c.kind) != Some(crate::kind::ChunkKind::Generator) {
                continue;
            }
            let Ok(Some(def)) = ParticleGeneratorDef::parse(c.data) else {
                continue;
            };
            seen += 1;
            assert_eq!(
                def.auto_run,
                c.data[XIM_GEN_FLAGS_BYTE] & XIM_GEN_FLAG_AUTO_RUN != 0,
                "generator {}",
                String::from_utf8_lossy(&c.name)
            );
        }
        assert!(
            seen > 0,
            "no particle generators in DAT {LA_THEINE_ZONE_DAT}"
        );
    }

    const LA_THEINE_ZONE_DAT: u32 = 202;

    fn real_zone_dat(file_id: u32) -> Option<Vec<u8>> {
        let root = crate::archive::open_test_install()?;
        let loc = root.resolve(file_id).ok()?;
        std::fs::read(loc.path_under(&root)).ok()
    }

    // ROM9/0/13 authors a nonzero rotation on 0x07 (generator gw33), so its spread is tilted.
    #[test]
    fn real_dat_0x07_spread_carries_its_authored_rotation() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(bytes) = std::fs::read(root.root().join("ROM9/0/13.DAT")) else {
            eprintln!("SKIP (real-DAT guard): no ROM9/0/13.DAT");
            return;
        };
        let rotated = crate::chunk::walk(&bytes)
            .flatten()
            .filter(|c| {
                crate::kind::ChunkKind::from_u8(c.kind) == Some(crate::kind::ChunkKind::Generator)
            })
            .filter_map(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
            .filter_map(|d| d.position_variance)
            .filter(|v| v.rotation_z != 0.0 || v.rotation_y != 0.0)
            .count();
        assert!(rotated > 0, "no rotated 0x07 spread in ROM9/0/13.DAT");
    }

    // La Theine's rain curtain is the canonical precipitation generator: camera-following, a
    // sprite-sheet flipbook, a 9-bit particle count, a 20-unit spawn sphere and downward
    // FFXI-frame velocity + gravity. Every one of those is a field this module had to learn to
    // read; if any silently regresses to a default the rain goes back to a point emitter.
    #[test]
    fn real_dat_la_theine_rain_curtain() {
        let Some(bytes) = real_zone_dat(LA_THEINE_ZONE_DAT) else {
            return;
        };
        let mut found = false;
        for c in crate::chunk::walk(&bytes).flatten() {
            if c.name != *b"~1ra"
                || crate::kind::ChunkKind::from_u8(c.kind)
                    != Some(crate::kind::ChunkKind::Generator)
            {
                continue;
            }
            let def = ParticleGeneratorDef::parse(c.data).unwrap().unwrap();
            found = true;
            assert!(def.auto_run);
            assert!(def.batched);
            assert!(def.camera_relative);
            assert!(!def.camera_billboard);
            assert_eq!(def.mesh_kind, ParticleMeshKind::SpriteSheet);
            assert_eq!(def.mesh_id, *b"rain");
            assert_eq!(def.particles_per_emission, 299);
            assert_eq!(def.frames_per_emission, 30.0);
            assert_eq!(def.max_life_frames, 60.0);
            assert_eq!(def.base_position, [0.0, -35.0, 0.0]);
            assert!((def.init_velocity[1] - 0.3).abs() < 1e-6);
            assert!((def.accel.unwrap()[1] - 0.005).abs() < 1e-6);
            let pv = def.position_variance.expect("sec2 0x06 spawn sphere");
            assert_eq!(pv.radius_variance, 20.0);
            assert_eq!(pv.base_radius, 0.0);
            assert_eq!(pv.axis_scale, [1.0; 3]);
        }
        assert!(found, "DAT {LA_THEINE_ZONE_DAT} defines weat/rain/~1ra");
    }

    // Attohwa Chasm's dark smoke (`bm01`) authors setup word 0x4001. It faces the screen, as
    // the reference draw-log world matrices show.
    #[test]
    fn real_dat_attohwa_dark_smoke_setup_word_faces_the_screen() {
        let Some(bytes) = real_zone_dat(ATTOHWA_ZONE_DAT) else {
            return;
        };
        let mut seen = 0;
        for c in crate::chunk::walk(&bytes).flatten() {
            if c.name != *b"bm01"
                || crate::kind::ChunkKind::from_u8(c.kind)
                    != Some(crate::kind::ChunkKind::Generator)
            {
                continue;
            }
            let def = ParticleGeneratorDef::parse(c.data).unwrap().unwrap();
            eprintln!("bm01 batched={} bb={:?}", def.batched, def.billboard);
            if !def.batched {
                assert_eq!(def.billboard, ParticleBillboard::Xyz);
                assert!(def.camera_billboard);
                seen += 1;
            }
        }
        assert!(seen > 0, "DAT {ATTOHWA_ZONE_DAT} has a non-batched bm01");
    }

    const ATTOHWA_ZONE_DAT: u32 = 107;

    // One shipped generator for each orientation that the 0x4001 and 0x4000 words select.
    #[test]
    fn real_dat_setup_words_select_the_orientation() {
        use DrawBasis::{Vertical, World};
        use ParticleBillboard::{Xyz, Xz};
        for (file_id, name, batched, billboard, basis, count) in [
            // Castle Oztroja's Torch Stand glow, word 0x4001.
            (CASTLE_OZTROJA_ZONE_DAT, *b"hi  ", true, Xyz, World, 12),
            // Xarcabard [S]'s fire, word 0x4001.
            (XARCABARD_S_ZONE_DAT, *b"fir1", false, Xyz, World, 1),
            // Western Altepa Desert's upright glow, word 0x4000.
            (WESTERN_ALTEPA_ZONE_DAT, *b"in10", false, Xz, Vertical, 1),
            // Ifrit's Cauldron, the one batched sheet with word 0x4000. Its two namesakes have
            // word 0x0001.
            (IFRITS_CAULDRON_ZONE_DAT, *b"tba5", true, Xz, Vertical, 1),
        ] {
            let Some(bytes) = real_zone_dat(file_id) else {
                return;
            };
            let found = crate::chunk::walk(&bytes)
                .flatten()
                .filter(|c| {
                    c.name == name
                        && crate::kind::ChunkKind::from_u8(c.kind)
                            == Some(crate::kind::ChunkKind::Generator)
                })
                .map(|c| ParticleGeneratorDef::parse(c.data).unwrap().unwrap())
                .filter(|d| (d.batched, d.billboard, d.draw_basis) == (batched, billboard, basis))
                .count();
            assert_eq!(found, count, "{}", String::from_utf8_lossy(&name));
        }
    }

    const CASTLE_OZTROJA_ZONE_DAT: u32 = 251;
    const XARCABARD_S_ZONE_DAT: u32 = 237;
    const WESTERN_ALTEPA_ZONE_DAT: u32 = 225;
    const IFRITS_CAULDRON_ZONE_DAT: u32 = 305;

    // The 0x07 form scales the offset per axis; La Theine's ground-splash rings zero the Y scale
    // so the spread is a flat ellipse on the ground rather than a ball around the emitter.
    #[test]
    fn real_dat_la_theine_rain_splash_spreads_flat() {
        let Some(bytes) = real_zone_dat(LA_THEINE_ZONE_DAT) else {
            return;
        };
        let mut found = false;
        for c in crate::chunk::walk(&bytes).flatten() {
            if c.name != *b"~1h1"
                || crate::kind::ChunkKind::from_u8(c.kind)
                    != Some(crate::kind::ChunkKind::Generator)
            {
                continue;
            }
            let def = ParticleGeneratorDef::parse(c.data).unwrap().unwrap();
            found = true;
            assert!(!def.camera_relative, "splashes are placed in the world");
            let pv = def.position_variance.expect("sec2 0x07 spawn ellipse");
            assert!((pv.max_radius() - 10.0).abs() < 1e-4);
            assert_eq!(pv.axis_scale[1], 0.0);
            assert_eq!(pv.offset(1.0, 0.0, std::f32::consts::FRAC_PI_2)[1], 0.0);
        }
        assert!(found, "DAT {LA_THEINE_ZONE_DAT} defines weat/rain/~1h1");
    }

    // CYyGenerator.cpp CYyGenerator::ElemGenerate assigns far from the FIRST 0x4C word and near from the
    // second, and 25 shipped generators author near > far — swapping them would make those
    // silent everywhere instead of loud everywhere inside far.
    #[test]
    fn sound_setup_reads_far_then_near_and_ignores_the_third_word() {
        let mut setup = setup_with_link(LinkedDataKind::AUDIO);
        setup[4 + 8..4 + 12].copy_from_slice(b"2024");
        setup[4 + 16..4 + 20].copy_from_slice(&(-293.5f32).to_le_bytes());
        let mut p = Vec::new();
        p.extend_from_slice(&50.0f32.to_le_bytes());
        p.extend_from_slice(&30.0f32.to_le_bytes());
        p.extend_from_slice(&6.0f32.to_le_bytes());
        setup.extend(op(SOUND_SETUP_OPCODE, 4, &p));

        let body = build(&setup, 30, GEN_FLAG_AUTO_RUN);
        let def = SoundGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.sep_id, *b"2024");
        assert_eq!(def.far, 50.0);
        assert_eq!(def.near, 30.0);
        assert!(def.auto_run);
        assert!(def.is_placed());
        assert_eq!(def.frames_per_emission, 30.0);

        assert!(
            ParticleGeneratorDef::parse(&body).unwrap().is_none(),
            "a sound generator must never reach the particle sim"
        );
    }

    // CYyGenerator.cpp ElemGenerate case 0x6B — the payload is path_id char[4] plus two words;
    // the shipped kaw3/skw3 river emitters reference a rail no zone DAT in scope defines.
    #[test]
    fn sound_path_ref_reads_the_rail_name_and_ignores_the_trailing_words() {
        let mut setup = setup_with_link(LinkedDataKind::AUDIO);
        setup[4 + 8..4 + 12].copy_from_slice(b"5009");
        let mut p = Vec::new();
        p.extend_from_slice(b"kaw3");
        p.extend_from_slice(&7u32.to_le_bytes());
        p.extend_from_slice(&9u32.to_le_bytes());
        setup.extend(op(SOUND_PATH_REF_OPCODE, 4, &p));

        let body = build(&setup, 30, GEN_FLAG_AUTO_RUN);
        let def = SoundGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.path_ref, Some(*b"kaw3"));
        assert_eq!(def.sep_id, *b"5009");

        // A mesh generator carrying the same block parses it and declines to claim it.
        let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        setup.extend(op(SOUND_PATH_REF_OPCODE, 4, &p));
        let body = build(&setup, 30, GEN_FLAG_AUTO_RUN);
        assert!(SoundGeneratorDef::parse(&body).unwrap().is_none());
    }

    #[test]
    fn a_sound_reads_its_height_rule_and_its_audible_floor() {
        let def_of = |opcodes: &[u8]| {
            let mut setup = setup_with_link(LinkedDataKind::AUDIO);
            for &opcode in opcodes {
                setup.extend(op(opcode, 1, &[]));
            }
            let body = build(&setup, 30, GEN_FLAG_AUTO_RUN);
            SoundGeneratorDef::parse(&body).unwrap().unwrap()
        };
        let rules = |opcodes: &[u8]| {
            let def = def_of(opcodes);
            (def.height_weight, def.keep_audible)
        };
        assert_eq!(rules(&[]), (None, false));
        assert_eq!(rules(&[SOUND_HEIGHT_ONCE_OPCODE]), (Some(1.0), false));
        assert_eq!(rules(&[SOUND_HEIGHT_IGNORED_OPCODE]), (Some(0.0), false));
        assert_eq!(rules(&[SOUND_KEEP_AUDIBLE_OPCODE]), (None, true));
    }

    fn with_sec1(mut body: Vec<u8>, sec1: &[u8]) -> Vec<u8> {
        let at = body.len();
        body[0x70..0x74].copy_from_slice(&((at + 0x10) as u32).to_le_bytes());
        body.extend_from_slice(sec1);
        body
    }

    #[test]
    fn emit_cull_reads_max_then_min_then_unlink_bit_from_section_1() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut p = Vec::new();
        p.extend_from_slice(&40.0f32.to_le_bytes());
        p.extend_from_slice(&(-1.0f32).to_le_bytes());
        p.extend_from_slice(&1u32.to_le_bytes());
        let mut sec1 = op(0x04, 2, &[0, 0, 0, 0]);
        sec1.extend(op(SEC1_OPCODE_EMIT_CULL, 4, &p));
        sec1.extend(op(OPCODE_END, 0, &[]));

        let body = with_sec1(build(&setup, 1, GEN_FLAG_AUTO_RUN | 1), &sec1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.emit_cull,
            Some(EmitCull {
                max_distance: 40.0,
                min_distance: -1.0,
                unlink_out_of_range: true,
            })
        );

        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, GEN_FLAG_AUTO_RUN | 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.emit_cull, None, "no section 1: never culled");
    }

    // DAT 3431 smk0 ships `04 05 00 00 | 0 | "s0gn" | 0 | 30.0f`: the 5-word 0x04 names its rate
    // track at the second payload word. The 2-word filler form other tests use names none.
    #[test]
    fn emission_rate_reads_the_track_id_from_a_section_1_block() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut p = Vec::new();
        p.extend_from_slice(&0u32.to_le_bytes());
        p.extend_from_slice(b"s0gn");
        p.extend_from_slice(&0u32.to_le_bytes());
        p.extend_from_slice(&30.0f32.to_le_bytes());
        let mut sec1 = op(SEC1_OPCODE_EMISSION_RATE, 5, &p);
        sec1.extend(op(OPCODE_END, 0, &[]));
        let body = with_sec1(build(&setup, 1, GEN_FLAG_AUTO_RUN | 1), &sec1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.emission_rate_track, Some(*b"s0gn"));

        let mut sec1 = op(SEC1_OPCODE_EMISSION_RATE, 2, &[0, 0, 0, 0]);
        sec1.extend(op(OPCODE_END, 0, &[]));
        let body = with_sec1(build(&setup, 1, GEN_FLAG_AUTO_RUN | 1), &sec1);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(def.emission_rate_track, None);
    }

    // Mount Zhayolm `kaz1` ships `17 05 00 00 | 0 | "kaz1" | 1 | 0.0f` and `hne1` the same record
    // with selector 0.
    #[test]
    fn clock_emission_rate_reads_the_track_id_and_curve_from_a_section_1_block() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let parse = |sec1: &[u8]| {
            ParticleGeneratorDef::parse(&with_sec1(build(&setup, 1, GEN_FLAG_AUTO_RUN | 1), sec1))
                .unwrap()
                .unwrap()
        };
        for (track, selector, curve) in [
            (*b"kaz1", 1u32, KeyFrameCurve::Eased),
            (*b"hne1", 0, KeyFrameCurve::Linear),
        ] {
            let mut p = Vec::new();
            p.extend_from_slice(&0u32.to_le_bytes());
            p.extend_from_slice(&track);
            p.extend_from_slice(&selector.to_le_bytes());
            p.extend_from_slice(&0.0f32.to_le_bytes());
            let mut sec1 = op(SEC1_OPCODE_CLOCK_EMISSION_RATE, 5, &p);
            sec1.extend(op(OPCODE_END, 0, &[]));
            let def = parse(&sec1);
            assert_eq!(def.clock_emission_rate_track, Some(track));
            assert_eq!(def.clock_emission_rate_curve, curve);
            assert_eq!(def.emission_rate_track, None);
            assert_eq!(def.rate_track, None);
        }

        let mut short = op(SEC1_OPCODE_CLOCK_EMISSION_RATE, 2, &[0; 4]);
        short.extend(op(OPCODE_END, 0, &[]));
        assert_eq!(parse(&short).clock_emission_rate_track, None);
    }

    // Dragon Breath `sh04` (file 50302) ships 0x12 with `psx0` and 0x14 with `fpz0`, 5 words each.
    #[test]
    fn velocity_tracks_read_one_axis_from_each_section_1_block() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let record = |opcode: u8, track: &[u8; 4], selector: u32| {
            let mut p = Vec::new();
            p.extend_from_slice(&0u32.to_le_bytes());
            p.extend_from_slice(track);
            p.extend_from_slice(&selector.to_le_bytes());
            p.extend_from_slice(&0.0f32.to_le_bytes());
            op(opcode, 5, &p)
        };
        let parse = |sec1: &[u8]| {
            ParticleGeneratorDef::parse(&with_sec1(build(&setup, 1, GEN_FLAG_AUTO_RUN | 1), sec1))
                .unwrap()
                .unwrap()
        };
        let mut sec1 = record(SEC1_OPCODE_VELOCITY_X_TRACK, b"psx0", 0);
        sec1.extend(record(SEC1_OPCODE_VELOCITY_Z_TRACK, b"fpz0", 1));
        sec1.extend(op(OPCODE_END, 0, &[]));
        let def = parse(&sec1);
        assert_eq!(def.velocity_tracks, [Some(*b"psx0"), None, Some(*b"fpz0")]);
        assert_eq!(
            def.velocity_track_curves,
            [
                KeyFrameCurve::Linear,
                KeyFrameCurve::Linear,
                KeyFrameCurve::Eased
            ]
        );
        assert_eq!(parse(&op(OPCODE_END, 0, &[])).velocity_tracks, [None; 3]);
    }

    #[test]
    fn emission_from_rate_sets_period_and_count_from_particles_per_second() {
        // 20/s: period field trunc(60/20) = 3, so a 4-frame period; count trunc(20/60) = 0.
        assert_eq!(emission_from_rate(20.0), Some((4.0, 0)));
        // 56/s: field trunc(1.07) = 1; count 0.
        assert_eq!(emission_from_rate(56.0), Some((2.0, 0)));
        // 150/s: field 0, so every frame; count trunc(2.5) = 2.
        assert_eq!(emission_from_rate(150.0), Some((1.0, 2)));
        // A tiny rate caps the field at 0x7FFF.
        assert_eq!(emission_from_rate(1e-7), Some((32768.0, 0)));
        // The count keeps only the header's 9 bits.
        assert_eq!(emission_from_rate(60.0 * 513.0), Some((1.0, 1)));
        assert_eq!(emission_from_rate(0.0), None);
        assert_eq!(emission_from_rate(-1.0), None);
        assert_eq!(emission_from_rate(f32::NAN), None);
    }

    #[test]
    fn a_rate_sets_the_timing_and_only_shortens_the_wait() {
        let timing = EmissionTiming {
            frames_per_emission: 600.0,
            particles_per_emission: 3,
            wait_frames: 1000.0,
        };
        let mut rated = timing;
        assert!(rated.set_rate(0.1));
        // trunc(60 / 0.1) is 599 or 600 in f32, plus one frame.
        let (period, count) = emission_from_rate(0.1).unwrap();
        assert_eq!(
            (rated.frames_per_emission, rated.wait_frames),
            (period, period)
        );
        assert_eq!((rated.particles_per_emission, count), (0, 0));

        let mut due_soon = EmissionTiming {
            wait_frames: 5.0,
            ..timing
        };
        assert!(due_soon.set_rate(0.1));
        assert_eq!(due_soon.wait_frames, 5.0);

        let mut parked = timing;
        assert!(!parked.set_rate(0.0));
        assert_eq!(parked.wait_frames, 32767.0);
        assert_eq!(parked.frames_per_emission, 600.0, "the period holds");
    }

    #[test]
    fn a_clock_rate_needs_a_record_and_a_timed_generator() {
        let track = KeyFrameTrack {
            points: vec![(0.0, 2.0), (1.0, 2.0)],
            curve: KeyFrameCurve::Linear,
        };
        let named = Some(*b"tmse");
        assert_eq!(
            clock_emission_rate(named, false, Some(&track), 0.5),
            Some(2.0)
        );
        assert_eq!(clock_emission_rate(named, false, None, 0.5), Some(0.0));
        assert_eq!(clock_emission_rate(None, false, None, 0.5), None);
        assert_eq!(clock_emission_rate(named, true, Some(&track), 0.5), None);
    }

    fn rate_record(slot: u32, track: &[u8; 4], selector: u8, initial: f32) -> Vec<u8> {
        let mut p = Vec::new();
        p.extend_from_slice(&slot.to_le_bytes());
        p.extend_from_slice(track);
        p.extend_from_slice(&[selector, 0, 0, 0]);
        p.extend_from_slice(&initial.to_le_bytes());
        op(SEC1_OPCODE_EMISSION_RATE, 5, &p)
    }

    // docs/item-use-rate-track-observations.json rate_record: Potion kir0 carries one 20-byte
    // record with an empty slot, track k0gn, selector 0 and authored initial value 12.
    #[test]
    fn section_one_rate_record_keeps_track_selector_and_initial_value() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let mut sec1 = rate_record(0, b"k0gn", 0, 12.0);
        sec1.extend(op(OPCODE_END, 1, &[]));
        let def = ParticleGeneratorDef::parse(&with_sec1(build(&setup, 5, 0), &sec1))
            .unwrap()
            .unwrap();
        assert_eq!(
            def.rate_track,
            Some(ParticleRateTrack {
                track: *b"k0gn",
                selector: 0,
                authored_initial_value: 12.0,
                qualified: true,
            })
        );
        let plain = ParticleGeneratorDef::parse(&build(&setup, 5, 0))
            .unwrap()
            .unwrap();
        assert_eq!(plain.rate_track, None);
    }

    #[test]
    fn section_one_rate_record_outside_the_recorded_shape_is_unqualified() {
        let setup = setup_with_link(LinkedDataKind::SPRITE_SHEET);
        let parse = |sec1: &[u8]| {
            ParticleGeneratorDef::parse(&with_sec1(build(&setup, 5, 0), sec1))
                .unwrap()
                .unwrap()
                .rate_track
                .unwrap()
        };
        let end = op(OPCODE_END, 1, &[]);
        let filled_slot = [rate_record(1, b"k0gn", 0, 0.0), end.clone()].concat();
        let two = [
            rate_record(0, b"k0gn", 0, 0.0),
            rate_record(0, b"k0gn", 0, 0.0),
            end.clone(),
        ]
        .concat();
        let short = [op(SEC1_OPCODE_EMISSION_RATE, 2, &[0; 4]), end].concat();
        let unterminated = rate_record(0, b"k0gn", 0, 0.0);
        for sec1 in [filled_slot, two, short, unterminated] {
            assert!(!parse(&sec1).qualified);
        }
    }

    // docs/item-use-particle-lifetime-observations.json lifetime_contract: the bound at
    // record+0x24 applies only to a positive signed base life.
    #[test]
    fn life_reads_a_signed_base_and_the_bound_for_every_base_sign() {
        let parse = |base: i16, bound: i16| {
            let mut setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            setup[4 + 30..4 + 32].copy_from_slice(&base.to_le_bytes());
            setup[4 + 32..4 + 34].copy_from_slice(&bound.to_le_bytes());
            let def = ParticleGeneratorDef::parse(&build(&setup, 12, 0))
                .unwrap()
                .unwrap();
            (def.max_life_frames, def.life_variance_frames)
        };
        assert_eq!(parse(36, 6), (36.0, 6));
        assert_eq!(parse(36, -4), (36.0, -4));
        assert_eq!(parse(0, 6), (0.0, 6));
        assert_eq!(parse(-1, 6), (-1.0, 6));
        assert_eq!(parse(-5, 0), (-5.0, 0));
    }

    #[test]
    fn source_clock_reads_age_countdown_and_window_from_the_header() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut body = build(&setup, 12, 0);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert!(def.source_clock.is_zero());
        body[SOURCE_AGE_OFFSET..SOURCE_AGE_OFFSET + 4].copy_from_slice(&2.0f32.to_le_bytes());
        body[SOURCE_COUNTDOWN_OFFSET..SOURCE_COUNTDOWN_OFFSET + 4]
            .copy_from_slice(&(-3.0f32).to_le_bytes());
        body[SOURCE_WINDOW_OFFSET..SOURCE_WINDOW_OFFSET + 2]
            .copy_from_slice(&(-4i16).to_le_bytes());
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.source_clock,
            ParticleSourceClock {
                age: 2.0,
                countdown: -3.0,
                window: -4,
            }
        );
        assert!(!def.source_clock.is_zero());
    }

    // 0x11's config word is followPosition(0x1), followFacing(0x2), factor(>>2) - research/xim
    // ParticleGeneratorUpdaters.kt AssociationUpdater read.
    #[test]
    fn association_follow_reads_the_flags_and_factor_from_section_1() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let parse_cfg = |cfg: u32| {
            let mut sec1 = op(0x04, 2, &[0, 0, 0, 0]);
            sec1.extend(op(SEC1_OPCODE_ASSOCIATION, 2, &cfg.to_le_bytes()));
            sec1.extend(op(OPCODE_END, 0, &[]));
            let body = with_sec1(build(&setup, 1, GEN_FLAG_AUTO_RUN | 1), &sec1);
            ParticleGeneratorDef::parse(&body).unwrap().unwrap()
        };
        assert_eq!(
            parse_cfg(0x0003fd).association,
            Some(AssociationFollow {
                follow_position: true,
                follow_facing: false,
                factor: 0x3fd >> 2,
            })
        );
        assert_eq!(
            parse_cfg(0x0003ff).association,
            Some(AssociationFollow {
                follow_position: true,
                follow_facing: true,
                factor: 0x3ff >> 2,
            })
        );

        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, GEN_FLAG_AUTO_RUN | 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.association, None, "no section 1: no follow");
    }

    #[test]
    fn emit_view_box_reads_the_half_extents_and_the_depth_bit_from_section_1() {
        let record = |flags: u32| {
            let mut p = vec![0; 8];
            for half in [1.0f32, 4.0, 2.0] {
                p.extend(half.to_le_bytes());
            }
            p.extend(flags.to_le_bytes());
            p
        };
        for (flags, whole_depth) in [(0, false), (1, false), (2, true)] {
            let mut sec1 = op(SEC1_OPCODE_EMIT_VIEW_BOX, 7, &record(flags));
            sec1.extend(op(OPCODE_END, 1, &[]));
            let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
            let body = with_sec1(build(&setup, 1, GEN_FLAG_AUTO_RUN | 1), &sec1);
            let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
            assert_eq!(
                def.emit_view_box,
                Some(EmitViewBox {
                    half_extent: [1.0, 4.0, 2.0],
                    whole_depth,
                })
            );
        }
    }

    #[test]
    fn emit_cull_zero_max_defers_to_the_zone_draw_distance() {
        let authored = EmitCull {
            max_distance: 40.0,
            min_distance: -1.0,
            unlink_out_of_range: false,
        };
        assert!(!authored.out_of_range(40.0, 80.0));
        assert!(authored.out_of_range(40.5, 80.0));

        let zone = EmitCull {
            max_distance: 0.0,
            ..authored
        };
        assert!(!zone.out_of_range(79.0, 80.0));
        assert!(zone.out_of_range(81.0, 80.0));

        let near = EmitCull {
            min_distance: 5.0,
            ..authored
        };
        assert!(near.out_of_range(4.0, 80.0), "inside the near band");
        assert!(!near.out_of_range(5.0, 80.0));
    }

    #[test]
    fn particle_setups_are_not_sound_generators() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let body = build(&setup, 1, 1);
        assert!(SoundGeneratorDef::parse(&body).unwrap().is_none());
    }

    // West Ronfaure's waterfall spray (`taki/sef1`, a looping cue at far 30 / near 3) and
    // its bird calls (`aose/mb01`, a one-shot at far 10 with near left at 0 so Calc3D
    // substitutes the 3.0 default).
    #[test]
    fn real_dat_west_ronfaure_placed_sound_generators() {
        let Some(bytes) = real_zone_dat(crate::file_ids::WEST_RONFAURE_ZONE_DAT) else {
            return;
        };
        let mut waterfall = 0;
        let mut birds = 0;
        for c in crate::chunk::walk(&bytes).flatten() {
            if crate::kind::ChunkKind::from_u8(c.kind) != Some(crate::kind::ChunkKind::Generator) {
                continue;
            }
            let Ok(Some(def)) = SoundGeneratorDef::parse(c.data) else {
                continue;
            };
            if c.name == *b"sef1" {
                waterfall += 1;
                assert_eq!(def.sep_id, *b"2024");
                assert_eq!((def.far, def.near), (30.0, 3.0));
                assert!(def.is_placed());
                assert!(def.auto_run);
            }
            if c.name == *b"mb01" {
                birds += 1;
                assert_eq!(def.sep_id, *b"2084");
                assert_eq!((def.far, def.near), (10.0, 0.0));
                assert!(def.is_placed());
            }
        }
        assert!(waterfall >= 1, "f_ro/mode/ligh/taki/sef1");
        assert!(birds >= 1, "f_ro/effe/aose/mb01");
    }

    // Census guard over every shipped zone DAT: 5,895 sound generators, 5,735 of them
    // placed, and every one carrying a 0x4C block.
    #[test]
    fn real_dat_sound_generator_census() {
        const MIN_SOUND_GENERATORS: usize = 5800;
        const MIN_PLACED: usize = 5700;
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let mut seen = std::collections::HashSet::new();
        let (mut total, mut placed) = (0usize, 0usize);
        for &(_zone, file_id) in crate::zone_dat::ZONE_DAT_TABLE {
            if !seen.insert(file_id) {
                continue;
            }
            let Ok(loc) = root.resolve(file_id) else {
                continue;
            };
            let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
                continue;
            };
            for c in crate::chunk::walk(&bytes).flatten() {
                if crate::kind::ChunkKind::from_u8(c.kind)
                    != Some(crate::kind::ChunkKind::Generator)
                {
                    continue;
                }
                if let Ok(Some(def)) = SoundGeneratorDef::parse(c.data) {
                    total += 1;
                    placed += usize::from(def.is_placed());
                }
            }
        }
        assert!(total >= MIN_SOUND_GENERATORS, "sound generators: {total}");
        assert!(placed >= MIN_PLACED, "placed: {placed}");
    }

    #[test]
    fn op_07_rotation_applies_after_the_axis_scales() {
        let pv = PositionVariance {
            radius_variance: 0.0,
            base_radius: 2.0,
            axis_scale: [3.0, 1.0, 1.0],
            rotation_z: std::f32::consts::FRAC_PI_2,
            rotation_y: 0.0,
            offsets_batched_element: true,
        };
        let o = pv.offset(0.0, 0.0, 0.0);
        assert!(o[0].abs() < 1e-4 && (o[1] - 6.0).abs() < 1e-4 && o[2].abs() < 1e-4);
    }

    #[test]
    fn position_variance_draws_a_shell_from_the_base_radius() {
        let pv = PositionVariance {
            radius_variance: 20.0,
            base_radius: 4.0,
            axis_scale: [1.0; 3],
            rotation_z: 0.0,
            rotation_y: 0.0,
            offsets_batched_element: false,
        };
        assert_eq!(pv.max_radius(), 24.0);
        let len = |o: [f32; 3]| (o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).sqrt();
        assert!((len(pv.offset(0.0, 1.0, 0.5)) - 4.0).abs() < 1e-4);
        assert!((len(pv.offset(1.0, 1.0, 0.5)) - 24.0).abs() < 1e-4);
        assert!((len(pv.offset(0.5, -2.0, 1.2)) - 14.0).abs() < 1e-4);
    }

    // Op 0x07: the radius starts at the base, X is the polar axis, and the scales stretch each
    // axis after the turn.
    #[test]
    fn op_07_spread_puts_the_polar_axis_on_x() {
        let pv = PositionVariance {
            radius_variance: 20.0,
            base_radius: 4.0,
            axis_scale: [3.0, 0.8, 1.0],
            rotation_z: 0.0,
            rotation_y: 0.0,
            offsets_batched_element: true,
        };
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4);
        assert!(
            close(pv.offset(0.0, 1.0, 0.0), [12.0, 0.0, 0.0]),
            "u=0 sits at the base radius"
        );
        assert!(
            close(pv.offset(1.0, 0.7, 0.0), [72.0, 0.0, 0.0]),
            "pitch 0 is the +X pole"
        );
        let half_pi = std::f32::consts::FRAC_PI_2;
        assert!(close(pv.offset(0.5, half_pi, half_pi), [0.0, 11.2, 0.0]));
        assert!(close(pv.offset(0.5, 0.0, half_pi), [0.0, 0.0, -14.0]));
    }

    #[test]
    fn keyframe_track_interpolates_and_clamps() {
        let mut b = Vec::new();
        for (t, v) in [(0.0f32, 0.0f32), (0.5, 0.22), (1.0, 0.12)] {
            b.extend_from_slice(&t.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        }
        let kf = KeyFrameTrack::parse(&b);
        assert_eq!(kf.points.len(), 3);
        assert!((kf.sample(0.0) - 0.0).abs() < 1e-6);
        assert!((kf.sample(0.25) - 0.11).abs() < 1e-6);
        assert!((kf.sample(0.5) - 0.22).abs() < 1e-6);
        assert!((kf.sample(0.75) - 0.17).abs() < 1e-6);
        assert!((kf.sample(1.5) - 0.12).abs() < 1e-6, "clamps to last");
    }

    // The eased curve weights key 1 by 2f^2 in the first half of a segment and by
    // 1 - 2(1 - f)^2 in the second, so it passes through each key and the segment midpoint.
    fn find_particle_generator(rel: &str, id: &[u8; 4]) -> Option<ParticleGeneratorDef> {
        let root = crate::archive::open_test_install()?;
        let path = root.root().join(rel);
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping: {} unreadable", path.display());
            return None;
        };
        let tree = crate::chunk::walk_tree(&bytes);
        let mut stack = vec![&tree];
        while let Some(node) = stack.pop() {
            for child in &node.children {
                stack.push(child);
                let chunk = &child.chunk;
                if &chunk.name != id
                    || crate::kind::ChunkKind::from_u8(chunk.kind)
                        != Some(crate::kind::ChunkKind::Generator)
                {
                    continue;
                }
                if let Some(def) = ParticleGeneratorDef::parse(chunk.data).unwrap() {
                    return Some(def);
                }
            }
        }
        None
    }

    #[test]
    fn real_dat_rom9_0_8_1nma_scale_x_track_is_eased() {
        let Some(def) = find_particle_generator("ROM9/0/8.DAT", b"1nma") else {
            return;
        };
        assert!(def.scale_x_track.is_some());
        assert_eq!(def.scale_track_curves[0], KeyFrameCurve::Eased);
    }

    #[test]
    fn real_dat_rom_0_123_dis1_life_is_negative() {
        let Some(def) = find_particle_generator("ROM/0/123.DAT", b"dis1") else {
            return;
        };
        assert_eq!(def.max_life_frames, -32748.0);
        assert_eq!(def.life_variance_frames, 0);
    }

    // The warp-crystal washes of models 2826 and 2823 (kuluu-next-w7r7.96): a 20-yalm quad at
    // init scale 1 that the sec3 0x5A updater draws at 0.2 and 0.08 near the camera. The far
    // reading is the reference's ggg1 scale 0.1339 with the element about 25 yalms away.
    #[test]
    fn real_dat_warp_crystal_washes_scale_from_the_order_key() {
        let Some(grw1) = find_particle_generator("ROM9/2/98.DAT", b"grw1") else {
            return;
        };
        assert_eq!(grw1.init_scale, [1.0; 3]);
        assert_eq!(grw1.sort_offset, -2.0);
        let k = grw1.order_key_scale.expect("grw1 carries sec3 0x5A");
        assert!((k.base[0] - 0.2).abs() < 1e-6 && k.base[0] == k.base[2]);
        assert_eq!(k.threshold, 5.0);
        assert!((k.slope - 0.003).abs() < 1e-6);
        let near = k.scale(grw1.order_key(4.0));
        assert!(near.iter().all(|s| (s - 0.2).abs() < 1e-6), "{near:?}");

        let Some(ggg1) = find_particle_generator("ROM9/2/95.DAT", b"ggg1") else {
            return;
        };
        let k = ggg1.order_key_scale.expect("ggg1 carries sec3 0x5A");
        let near = k.scale(ggg1.order_key(4.0));
        assert!(near.iter().all(|s| (s - 0.08).abs() < 1e-6), "{near:?}");
        let far = k.scale(ggg1.order_key(24.95))[0];
        assert!((far - 0.1339).abs() < 1e-3, "{far}");
    }

    // The Selbina pier lamp flare: 5 degrees of roll for each yalm of ordering key.
    #[test]
    fn real_dat_selbina_lamp_flare_rolls_with_the_order_key() {
        let Some(lt07) = find_particle_generator("ROM/1/43.DAT", b"lt07") else {
            return;
        };
        assert!((lt07.sort_offset + 3.0).abs() < 1e-5);
        assert_eq!(lt07.init_rotation, [0.0; 3]);
        let roll = lt07.order_key_roll.expect("lt07 carries sec3 0x59");
        assert!((roll.per_key.to_degrees() - 5.0).abs() < 1e-3, "{roll:?}");
        assert_eq!(roll.phase, 0.0);
        let at = |depth: f32| roll.angle(lt07.order_key(depth)).to_degrees();
        assert!((at(15.0) - -120.0).abs() < 0.02, "{}", at(15.0));
        assert!((at(23.0) - -80.0).abs() < 0.02, "{}", at(23.0));
    }

    // Port Jeuno's water sheets and the ripple ring over them
    // (docs/water-ring-draw-order-implement-1462-w49-20261222.json).
    #[test]
    fn real_dat_port_jeuno_water_sheets_pin_and_the_ripple_ring_sorts_by_depth() {
        for (name, priority, offset) in [
            (b"col1", DrawPriority::Pinned, 10.0),
            (b"sea1", DrawPriority::Pinned, 1.0),
            (b"i900", DrawPriority::Depth, 0.0),
        ] {
            let Some(def) = find_particle_generator("ROM/1/42.DAT", name) else {
                return;
            };
            assert_eq!((def.draw_priority, def.sort_offset), (priority, offset));
        }
    }

    // The ordering key by draw priority: depth adds the offset, pinned keeps it, low priority
    // adds 400, and the flipped form needs an offset above 0.03.
    #[test]
    fn order_key_follows_the_draw_priority() {
        let mut def = ParticleGeneratorDef {
            sort_offset: -2.0,
            ..Default::default()
        };
        assert_eq!(def.order_key(10.0), 8.0);
        def.flipped_order_key = true;
        assert_eq!(def.order_key(10.0), 13.0);
        def.sort_offset = 0.02;
        assert_eq!(def.order_key(10.0), 10.02);
        def.draw_priority = DrawPriority::Pinned;
        assert_eq!(def.order_key(10.0), 0.02);
        def.draw_priority = DrawPriority::Low;
        assert_eq!(def.order_key(10.0), 410.02);
    }

    #[test]
    fn sec3_0x5a_parses_base_threshold_and_slope() {
        let def = parse_with_updaters(
            &setup_with_link(LinkedDataKind::STATIC_MESH),
            &op(
                0x5A,
                6,
                &[0.08f32, 0.09, 0.1, 5.0, 0.003]
                    .map(f32::to_le_bytes)
                    .concat(),
            ),
        );
        let k = def.order_key_scale.unwrap();
        assert_eq!(k.base, [0.08, 0.09, 0.1]);
        assert_eq!((k.threshold, k.slope), (5.0, 0.003));
        assert_eq!(k.scale(5.0), k.base);
        let grown = k.scale(15.0);
        assert!((grown[0] - 0.11).abs() < 1e-6 && (grown[2] - 0.13).abs() < 1e-6);
    }

    #[test]
    fn eased_sampler_gives_the_quadratic_midpoints() {
        let track = KeyFrameTrack {
            points: vec![(0.0, 0.0), (1.0, 8.0)],
            curve: KeyFrameCurve::Eased,
        };
        for (progress, want) in [(0.0, 0.0), (0.25, 1.0), (0.5, 4.0), (0.75, 7.0), (1.0, 8.0)] {
            assert!(
                (track.sample_from(progress, None) - want).abs() < 1e-6,
                "p {progress}: want {want}"
            );
        }
        let linear = KeyFrameTrack {
            points: vec![(0.0, 0.0), (1.0, 8.0)],
            curve: KeyFrameCurve::Linear,
        };
        for (progress, want) in [(0.25, 2.0), (0.5, 4.0), (0.75, 6.0)] {
            assert!(
                (linear.sample_from(progress, None) - want).abs() < 1e-6,
                "linear p {progress}: want {want}"
            );
        }
        assert!((track.sample_from(0.25, Some(2.0)) - 2.75).abs() < 1e-6);
        assert!((linear.sample_from(0.25, Some(2.0)) - 3.5).abs() < 1e-6);

        let flat = KeyFrameTrack {
            points: vec![(0.0, 1.0), (0.0, 4.0)],
            curve: KeyFrameCurve::Linear,
        };
        assert!(
            (flat.sample_from(0.0, None) - 4.0).abs() < 1e-6,
            "a zero-length segment returns the next key's value"
        );
        assert!((track.sample_from(-0.5, None) - 0.0).abs() < 1e-6);
        assert!((track.sample_from(2.0, None) - 8.0).abs() < 1e-6);
    }

    #[test]
    fn every_track_binding_reads_its_curve_flags() {
        let setup = setup_with_link(LinkedDataKind::STATIC_MESH);
        let mut sec2 = setup.clone();
        for (opcode, id, flags) in [
            (0x24u8, *b"rotx", 1u32),
            (0x25, *b"roty", 0),
            (0x26, *b"rotz", 0xF),
            (0x27, *b"scax", 1),
            (0x28, *b"scay", 0),
            (0x29, *b"scaz", 2),
            (0x2D, *b"alph", 1),
            (0x2A, *b"colr", 1),
            (0x2B, *b"colg", 0),
            (0x2C, *b"colb", 1),
            (0x60, *b"tr00", 1),
            (0x61, *b"tg00", 0),
            (0x62, *b"tb00", 1),
            (0x63, *b"ta00", 1),
            (0x64, *b"tsx0", 1),
            (0x65, *b"tsy0", 0),
            (0x66, *b"tsz0", 1),
            (0x69, *b"damp", 1),
        ] {
            let mut payload = [0u8; 12];
            payload[4..8].copy_from_slice(&id);
            payload[8..12].copy_from_slice(&flags.to_le_bytes());
            sec2.extend(op(opcode, 4, &payload));
        }
        sec2.extend(op(OPCODE_END, 0, &[]));
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3_body_index = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3_body_index + 0x10) as u32).to_le_bytes());
        for opcode in [0x0Fu8, 0x10, 0x11] {
            body.extend_from_slice(&op(opcode, 1, &[]));
        }
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        assert_eq!(
            def.rotation_track_curves,
            [
                KeyFrameCurve::Eased,
                KeyFrameCurve::Linear,
                KeyFrameCurve::Eased
            ]
        );
        assert_eq!(
            def.scale_track_curves,
            [
                KeyFrameCurve::Eased,
                KeyFrameCurve::Linear,
                KeyFrameCurve::Eased
            ]
        );
        assert_eq!(def.alpha_track_curve, KeyFrameCurve::Eased);
        assert_eq!(
            def.color_track_curves,
            [
                KeyFrameCurve::Eased,
                KeyFrameCurve::Linear,
                KeyFrameCurve::Eased
            ]
        );
        assert_eq!(
            def.tod_color_track_curves,
            [
                KeyFrameCurve::Eased,
                KeyFrameCurve::Linear,
                KeyFrameCurve::Eased,
                KeyFrameCurve::Eased
            ]
        );
        assert_eq!(
            def.tod_scale_track_curves,
            [
                KeyFrameCurve::Eased,
                KeyFrameCurve::Linear,
                KeyFrameCurve::Eased
            ]
        );
        assert_eq!(def.velocity_dampener_curve, KeyFrameCurve::Eased);

        let plain = ParticleGeneratorDef::parse(&build(&setup, 1, 1))
            .unwrap()
            .unwrap();
        assert_eq!(plain.rotation_track_curves, [KeyFrameCurve::Linear; 3]);
        assert_eq!(plain.scale_track_curves, [KeyFrameCurve::Linear; 3]);
        assert_eq!(plain.alpha_track_curve, KeyFrameCurve::Linear);
        assert_eq!(plain.color_track_curves, [KeyFrameCurve::Linear; 3]);
        assert_eq!(
            plain.tod_color_track_curves,
            [KeyFrameCurve::Linear; TOD_COLOR_CHANNELS]
        );
        assert_eq!(
            plain.tod_scale_track_curves,
            [KeyFrameCurve::Linear; TOD_SCALE_AXES]
        );
        assert_eq!(plain.velocity_dampener_curve, KeyFrameCurve::Linear);
    }

    #[test]
    fn eased_keyframe_track_eases_in_and_out_of_each_segment() {
        let kf = KeyFrameTrack {
            points: vec![(0.0, 0.0), (0.5, 8.0), (1.0, 0.0)],
            curve: KeyFrameCurve::Eased,
        };
        let eased =
            |p: f32, initial: Option<f32>| kf.sample_curve(KeyFrameCurve::Eased, p, initial);
        assert_eq!(eased(0.0, None), 0.0);
        assert!((eased(0.125, None) - 1.0).abs() < 1e-6, "f 0.25: w 0.125");
        assert!((eased(0.25, None) - 4.0).abs() < 1e-6, "segment midpoint");
        assert!((eased(0.375, None) - 7.0).abs() < 1e-6, "f 0.75: w 0.875");
        assert!((eased(0.5, None) - 8.0).abs() < 1e-6);
        assert!(
            (eased(0.625, None) - 7.0).abs() < 1e-6,
            "second segment eases out of key 1"
        );
        assert!((eased(1.5, None) - 0.0).abs() < 1e-6, "clamps to last");
        assert!(
            (eased(0.125, Some(4.0)) - 4.5).abs() < 1e-6,
            "the key-0 override joins the eased opening segment"
        );
        assert!(
            (kf.sample_from(0.25, None) - 4.0).abs() < 1e-6,
            "sample_from follows the track curve"
        );
        let linear = KeyFrameTrack {
            curve: KeyFrameCurve::Linear,
            ..kf.clone()
        };
        assert!(
            (linear.sample_from(0.25, None) - 4.0).abs() < 1e-6,
            "linear midpoint"
        );
        assert!(
            (linear.sample_from(0.125, None) - 2.0).abs() < 1e-6,
            "nibble 0 stays linear at f 0.25"
        );
        assert!(
            (linear.sample_from(0.375, None) - 6.0).abs() < 1e-6,
            "nibble 0 stays linear at f 0.75"
        );
    }

    #[test]
    fn billboard_flag_ladder_matches_xim() {
        use ParticleBillboard::*;
        for (flags, want) in [
            (0x0000u16, None),
            (0x00C0, Camera),
            (0x00C1, Camera),
            (0x0081, Movement),
            (0x0080, MovementHorizontal),
            (0x0040, Movement),
            (0x4000, Xz),
            (0x0001, Xyz),
            (0x4001, Xyz),
        ] {
            assert_eq!(
                ParticleBillboard::from_flags(flags),
                want,
                "flags 0x{flags:04X}",
            );
        }
    }

    // The two modes must not re-collapse into one bool: `sun0`/`kasa` are BillBoardType::Camera,
    // an axially-oriented solid whose mesh-local +X aims at the eye, while the moon sprite is
    // BillBoardType::XYZ, a flat screen billboard (research/xim GLDrawer.kt drawXimParticle). Drawing
    // the first as the second flattens the sun/moon glow domes into sky-filling sails.
    #[test]
    fn real_dat_celestial_billboard_modes_split() {
        let Some(bytes) = real_zone_dat(crate::file_ids::WEST_RONFAURE_ENV_DAT) else {
            return;
        };
        let mut seen = [0usize; 3];
        for c in crate::chunk::walk(&bytes).flatten() {
            if crate::kind::ChunkKind::from_u8(c.kind) != Some(crate::kind::ChunkKind::Generator) {
                continue;
            }
            let Ok(Some(def)) = ParticleGeneratorDef::parse(c.data) else {
                continue;
            };
            match &c.name {
                b"sun0" => {
                    seen[0] += 1;
                    assert_eq!(def.billboard, ParticleBillboard::Camera);
                    assert_eq!(def.mesh_kind, ParticleMeshKind::StaticMesh);
                    assert_eq!(def.mesh_id, *b"suns");
                    assert_eq!(def.init_scale, [70.0; 3]);
                }
                b"kasa" => {
                    seen[1] += 1;
                    assert_eq!(def.billboard, ParticleBillboard::Camera);
                    assert_eq!(def.mesh_kind, ParticleMeshKind::StaticMesh);
                    assert_eq!(def.mesh_id, *b"moon");
                    assert_eq!(def.init_scale, [20.0; 3]);
                }
                b"moon" => {
                    seen[2] += 1;
                    assert_eq!(def.billboard, ParticleBillboard::Xyz);
                    assert_eq!(def.mesh_kind, ParticleMeshKind::SpriteSheet);
                }
                _ => {}
            }
        }
        assert_eq!(
            seen,
            [1, 2, 2],
            "f_ro suny/sun0, {{fine,suny}}/moon/{{kasa,moon}}"
        );
    }

    // Why this is pinned (kuluu-nykm): the client used to resolve the sun billboard from a 0x21
    // sprite sheet whose texture category is "suns"/"suny". No shipped zone DAT has one — a
    // survey over all 298 resolvable zone DATs found zero — so that path was dead and the sun
    // silently stayed a procedural primitive. Retail's sun art is these Sun-attached StaticMesh
    // generators plus the lf0x screen-space flare chain. If this test ever fails the sprite-sheet
    // hypothesis is worth revisiting; until then it must not be re-added on a hunch.
    #[test]
    fn real_dat_sun_is_a_sun_attached_static_mesh_not_a_sprite_sheet() {
        let Some(bytes) = real_zone_dat(crate::file_ids::WEST_RONFAURE_ENV_DAT) else {
            return;
        };
        let mut sun_meshes = 0usize;
        for c in crate::chunk::walk(&bytes).flatten() {
            match crate::kind::ChunkKind::from_u8(c.kind) {
                Some(crate::kind::ChunkKind::Generator) => {
                    let Ok(Some(def)) = ParticleGeneratorDef::parse(c.data) else {
                        continue;
                    };
                    if def.attach_type != AttachType::Sun {
                        continue;
                    }
                    if !matches!(&c.name, b"sun0" | b"sun1") {
                        continue;
                    }
                    sun_meshes += 1;
                    assert_eq!(
                        def.mesh_kind,
                        ParticleMeshKind::StaticMesh,
                        "sun generator {} is an MMB, not a sprite sheet",
                        String::from_utf8_lossy(&c.name)
                    );
                    // `suns` under fine/suny weather, `sun2` under the overcast variants.
                    assert!(
                        matches!(&def.mesh_id, b"suns" | b"sun2"),
                        "unexpected sun mesh {}",
                        String::from_utf8_lossy(&def.mesh_id)
                    );
                }
                Some(crate::kind::ChunkKind::SpriteSheet) => {
                    let Some(sheet) = crate::sprite_sheet::ParticleSpriteSheet::parse(c.data)
                    else {
                        continue;
                    };
                    assert!(
                        sheet.category != "suns" && sheet.category != "suny",
                        "unexpected sun sprite sheet: {}/{}",
                        sheet.category,
                        sheet.id
                    );
                }
                _ => {}
            }
        }
        assert!(sun_meshes > 0, "file 201 defines Sun-attached sun0/sun1");
    }

    #[test]
    fn keyframe_stops_at_time_one() {
        let mut b = Vec::new();
        b.extend_from_slice(&0.0f32.to_le_bytes());
        b.extend_from_slice(&0.0f32.to_le_bytes());
        b.extend_from_slice(&1.0f32.to_le_bytes());
        b.extend_from_slice(&0.5f32.to_le_bytes());
        // trailing garbage past the terminator must be ignored
        b.extend_from_slice(&[0xAA; 16]);
        let kf = KeyFrameTrack::parse(&b);
        assert_eq!(kf.points.len(), 2);
    }
}
