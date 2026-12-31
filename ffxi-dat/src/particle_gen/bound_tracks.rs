//! Keyframe tracks that a generator binds with one command and applies with another
//! (docs/charts/effects-stages-and-commands-ignored.md, "Life tracks").

use super::{u32_le, DatId, KeyFrameCurve};

/// The words of a binding record that this reader needs: the header, a runtime slot, the track
/// name and the curve word. Installed records carry one more float, which the reference ignores.
pub(super) const BINDING_MIN_WORDS: usize = 4;

/// A keyframe track by name, with the interpolation its binding record selects. The reference
/// links the first track of its search to a name of zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackRef {
    pub name: [u8; 4],
    pub curve: KeyFrameCurve,
}

impl TrackRef {
    /// Reads the binding record at `payload`, which holds at least [`BINDING_MIN_WORDS`].
    pub(super) fn read(body: &[u8], payload: usize) -> Self {
        TrackRef {
            name: DatId::from(body, payload + 4).0,
            curve: KeyFrameCurve::from_flags(u32_le(body, payload + 8)),
        }
    }
}

/// `N` element channels whose creation commands and update commands are two runs of opcodes in
/// the same order. A channel keeps its track only when its update command is present.
pub(super) struct ArmedTracks<const N: usize> {
    first_creation: u8,
    first_update: u8,
    bound: [Option<TrackRef>; N],
    armed: [bool; N],
}

impl<const N: usize> ArmedTracks<N> {
    pub(super) fn new(first_creation: u8, first_update: u8) -> Self {
        ArmedTracks {
            first_creation,
            first_update,
            bound: [None; N],
            armed: [false; N],
        }
    }

    pub(super) fn bind(&mut self, opcode: u8, body: &[u8], payload: usize) {
        self.bound[usize::from(opcode - self.first_creation)] = Some(TrackRef::read(body, payload));
    }

    pub(super) fn arm(&mut self, opcode: u8) {
        self.armed[usize::from(opcode - self.first_update)] = true;
    }

    pub(super) fn applied(&self) -> [Option<TrackRef>; N] {
        std::array::from_fn(|i| self.bound[i].filter(|_| self.armed[i]))
    }
}

/// The channels of an element that a rate track drives. A sample is the change per frame at
/// 60 Hz: texture turns for `uv`, half turns for `rotation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RateTracks {
    pub uv: [Option<TrackRef>; 2],
    pub rotation: [Option<TrackRef>; 3],
}

/// The creation command and the update command of the first rate channel, texture U. Texture V
/// and the x, y and z rotation follow.
pub(super) const SEC2_OPCODE_RATE_TRACK_FIRST: u8 = 0x74;
pub(super) const SEC2_OPCODE_RATE_TRACK_LAST: u8 = 0x78;
pub(super) const SEC3_OPCODE_RATE_TRACK_FIRST: u8 = 0x54;
pub(super) const SEC3_OPCODE_RATE_TRACK_LAST: u8 = 0x58;

pub(super) type ArmedRateTracks = ArmedTracks<5>;

impl From<ArmedRateTracks> for RateTracks {
    fn from(tracks: ArmedRateTracks) -> Self {
        let [u, v, x, y, z] = tracks.applied();
        RateTracks {
            uv: [u, v],
            rotation: [x, y, z],
        }
    }
}

/// The creation command and the update command of the track that replaces the x velocity. The y
/// and z velocity follow.
pub(super) const SEC2_OPCODE_VELOCITY_TRACK_X: u8 = 0x50;
pub(super) const SEC2_OPCODE_VELOCITY_TRACK_Z: u8 = 0x52;
pub(super) const SEC3_OPCODE_VELOCITY_TRACK_X: u8 = 0x30;
pub(super) const SEC3_OPCODE_VELOCITY_TRACK_Z: u8 = 0x32;

/// The tracks that turn an element by the fraction of the Vana'diel day, in half turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DayTurnTracks {
    /// The angle about x, y and z.
    pub rotation: [Option<TrackRef>; 3],
    /// The change of the x angle per frame at 60 Hz.
    pub rate_x: Option<TrackRef>,
}

/// The creation command and the update command of the first [`DayTurnTracks::rotation`] axis.
pub(super) const SEC2_OPCODE_DAY_ROTATION_FIRST: u8 = 0x8B;
pub(super) const SEC2_OPCODE_DAY_ROTATION_LAST: u8 = 0x8D;
pub(super) const SEC3_OPCODE_DAY_ROTATION_FIRST: u8 = 0x66;
pub(super) const SEC3_OPCODE_DAY_ROTATION_LAST: u8 = 0x68;

/// The creation command and the update command of the track that replaces the haze offset.
pub(super) const SEC2_OPCODE_HAZE_OFFSET_TRACK: u8 = 0x39;
pub(super) const SEC3_OPCODE_HAZE_OFFSET_TRACK: u8 = 0x24;

/// The creation command and the update command of [`DayTurnTracks::rate_x`].
pub(super) const SEC2_OPCODE_DAY_RATE_X: u8 = 0x83;
pub(super) const SEC3_OPCODE_DAY_RATE_X: u8 = 0x61;

pub(super) fn day_turn_tracks(rotation: &ArmedTracks<3>, rate_x: &ArmedTracks<1>) -> DayTurnTracks {
    let [rate_x] = rate_x.applied();
    DayTurnTracks {
        rotation: rotation.applied(),
        rate_x,
    }
}

/// The tracks of the environment highlight. Each replaces one angle of the 0x55 vector, in half
/// turns, or one 0x55 colour channel, as a fraction of a whole byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpecularTracks {
    pub rotation: [Option<TrackRef>; 3],
    pub color: [Option<TrackRef>; 3],
}

/// The creation command and the update command of the first highlight channel, the x angle. The
/// y and z angles, then red, green, blue and alpha follow.
pub(super) const SEC2_OPCODE_SPECULAR_TRACK_FIRST: u8 = 0x59;
pub(super) const SEC2_OPCODE_SPECULAR_TRACK_LAST: u8 = 0x5F;
pub(super) const SEC3_OPCODE_SPECULAR_TRACK_FIRST: u8 = 0x35;
pub(super) const SEC3_OPCODE_SPECULAR_TRACK_LAST: u8 = 0x3B;

pub(super) type ArmedSpecularTracks = ArmedTracks<7>;

impl From<ArmedSpecularTracks> for SpecularTracks {
    fn from(tracks: ArmedSpecularTracks) -> Self {
        // No draw stage reads the alpha of the highlight texture, so its track has no effect.
        let [x, y, z, red, green, blue, _] = tracks.applied();
        SpecularTracks {
            rotation: [x, y, z],
            color: [red, green, blue],
        }
    }
}

/// A value for each generator property that a track of the generator's own life can drive. The
/// tracks write the creation values, so only later elements take them; the frame turn also moves
/// the live elements that follow the generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeneratorChannels<T> {
    /// The speed away from the ring centre (creation command 0x08).
    pub speed: Option<T>,
    /// The random part of the ring radius, then its fixed part (creation command 0x1F).
    pub ring_radius_variance: Option<T>,
    pub ring_radius: Option<T>,
    /// The turn of the ring about z and y, in half turns (creation command 0x1F).
    pub ring_rotation_z: Option<T>,
    pub ring_rotation_y: Option<T>,
    /// The authored position (creation command 0x01).
    pub base_position: [Option<T>; 3],
    /// The turn of the attach frame about the x, y and z axes of the world, in half turns.
    pub frame_turn: [Option<T>; 3],
    /// The birth velocity (creation command 0x02).
    pub velocity: [Option<T>; 3],
}

// A derived impl would ask for `T: Default`.
impl<T> Default for GeneratorChannels<T> {
    fn default() -> Self {
        GeneratorChannels {
            speed: None,
            ring_radius_variance: None,
            ring_radius: None,
            ring_rotation_z: None,
            ring_rotation_y: None,
            base_position: [None, None, None],
            frame_turn: [None, None, None],
            velocity: [None, None, None],
        }
    }
}

impl<T> GeneratorChannels<T> {
    pub fn map<U>(&self, value: impl Fn(&T) -> U) -> GeneratorChannels<U> {
        let one = |channel: &Option<T>| channel.as_ref().map(&value);
        let three = |[x, y, z]: &[Option<T>; 3]| [one(x), one(y), one(z)];
        GeneratorChannels {
            speed: one(&self.speed),
            ring_radius_variance: one(&self.ring_radius_variance),
            ring_radius: one(&self.ring_radius),
            ring_rotation_z: one(&self.ring_rotation_z),
            ring_rotation_y: one(&self.ring_rotation_y),
            base_position: three(&self.base_position),
            frame_turn: three(&self.frame_turn),
            velocity: three(&self.velocity),
        }
    }

    /// The channel that a section 1 command binds.
    pub(super) fn slot(&mut self, opcode: u8) -> Option<&mut Option<T>> {
        Some(match opcode {
            0x05 => &mut self.speed,
            0x06 => &mut self.ring_radius_variance,
            0x07 => &mut self.ring_radius,
            0x08 => &mut self.ring_rotation_z,
            0x09 => &mut self.ring_rotation_y,
            0x0B..=0x0D => &mut self.base_position[usize::from(opcode - 0x0B)],
            0x0E..=0x10 => &mut self.frame_turn[usize::from(opcode - 0x0E)],
            0x12..=0x14 => &mut self.velocity[usize::from(opcode - 0x12)],
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::{LinkedDataKind, ParticleGeneratorDef};
    use super::*;

    const EASED: u32 = 1;

    fn binding(opcode: u8, name: &[u8; 4], curve: u32) -> Vec<u8> {
        let mut payload = [0u8; 16];
        payload[4..8].copy_from_slice(name);
        payload[8..12].copy_from_slice(&curve.to_le_bytes());
        op(opcode, 5, &payload)
    }

    fn parse(creation: &[Vec<u8>], updates: &[u8]) -> ParticleGeneratorDef {
        let mut sec2 = setup_with_link(LinkedDataKind::STATIC_MESH);
        sec2.extend(creation.concat());
        let mut body = build(&sec2, 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec3 = body.len();
        body[0x78..0x7C].copy_from_slice(&((sec3 + 0x10) as u32).to_le_bytes());
        for update in updates {
            body.extend(op(*update, 1, &[]));
        }
        ParticleGeneratorDef::parse(&body).unwrap().unwrap()
    }

    #[test]
    fn rate_tracks_bind_each_channel_that_its_update_command_applies() {
        let creation = [
            binding(0x74, b"uuuu", 0),
            binding(0x75, b"vvvv", EASED),
            binding(0x76, b"xxxx", 0),
            binding(0x77, b"yyyy", 0),
            binding(0x78, b"zzzz", EASED),
        ];
        let track = |name: &[u8; 4], curve| Some(TrackRef { name: *name, curve });
        let all = parse(&creation, &[0x54, 0x55, 0x56, 0x57, 0x58]).rate_tracks;
        assert_eq!(
            all.uv,
            [
                track(b"uuuu", KeyFrameCurve::Linear),
                track(b"vvvv", KeyFrameCurve::Eased)
            ]
        );
        assert_eq!(
            all.rotation,
            [
                track(b"xxxx", KeyFrameCurve::Linear),
                track(b"yyyy", KeyFrameCurve::Linear),
                track(b"zzzz", KeyFrameCurve::Eased)
            ]
        );
        let some = parse(&creation, &[0x55, 0x57]).rate_tracks;
        assert_eq!(some.uv, [None, all.uv[1]]);
        assert_eq!(some.rotation, [None, all.rotation[1], None]);
        assert_eq!(parse(&creation, &[]).rate_tracks, RateTracks::default());
    }

    #[test]
    fn day_tracks_bind_the_angles_and_the_x_rate() {
        let creation = [
            binding(0x83, b"rate", 0),
            binding(0x8B, b"xxxx", EASED),
            binding(0x8D, b"zzzz", 0),
        ];
        let tracks = parse(&creation, &[0x61, 0x66, 0x67, 0x68]).day_turn_tracks;
        let id = |track: Option<TrackRef>| track.map(|t| t.name);
        assert_eq!(
            tracks.rotation.map(id),
            [Some(*b"xxxx"), None, Some(*b"zzzz")]
        );
        assert_eq!(id(tracks.rate_x), Some(*b"rate"));
        assert_eq!(tracks.rotation[0].unwrap().curve, KeyFrameCurve::Eased);
        assert_eq!(
            parse(&creation, &[]).day_turn_tracks,
            DayTurnTracks::default()
        );
    }

    #[test]
    fn a_velocity_track_needs_its_update_command_and_the_position_step() {
        const POSITION_STEP: u8 = 0x02;
        let creation = [
            binding(0x50, b"xxxx", EASED),
            binding(0x51, b"yyyy", 0),
            binding(0x52, b"zzzz", 0),
        ];
        let tracks = |updates: &[u8]| parse(&creation, updates).velocity_tracks;
        let names = |updates: &[u8]| tracks(updates).map(|t| t.map(|t| t.name));
        assert_eq!(
            names(&[POSITION_STEP, 0x30, 0x31, 0x32]),
            [Some(*b"xxxx"), Some(*b"yyyy"), Some(*b"zzzz")]
        );
        assert_eq!(names(&[POSITION_STEP, 0x31]), [None, Some(*b"yyyy"), None]);
        assert_eq!(tracks(&[0x30, 0x31, 0x32]), [None; 3]);
        let eased = tracks(&[POSITION_STEP, 0x30])[0].unwrap();
        assert_eq!(eased.curve, KeyFrameCurve::Eased);
    }

    #[test]
    fn a_binding_without_a_name_stays_bound() {
        let track = |creation: &[Vec<u8>]| parse(creation, &[0x24]).haze_offset_track;
        assert_eq!(
            track(&[binding(0x39, &[0; 4], 0)]).map(|t| t.name),
            Some([0; 4])
        );
        assert_eq!(track(&[]), None);
    }

    #[test]
    fn the_haze_offset_track_needs_its_update_command() {
        let creation = [binding(0x39, b"dam0", 0)];
        let track = |updates: &[u8]| parse(&creation, updates).haze_offset_track;
        assert_eq!(track(&[0x24]).map(|t| t.name), Some(*b"dam0"));
        assert_eq!(track(&[]), None);
    }

    #[test]
    fn highlight_tracks_bind_each_channel_that_its_update_command_applies() {
        let commands: Vec<u8> = (0x59..=0x5F).collect();
        let creation: Vec<_> = commands
            .iter()
            .map(|command| binding(*command, &[*command; 4], 0))
            .collect();
        let names = |tracks: [Option<TrackRef>; 3]| tracks.map(|t| t.map(|t| t.name[0]));
        let all = parse(&creation, &[0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B]).specular_tracks;
        assert_eq!(names(all.rotation), [Some(0x59), Some(0x5A), Some(0x5B)]);
        assert_eq!(names(all.color), [Some(0x5C), Some(0x5D), Some(0x5E)]);
        let some = parse(&creation, &[0x36, 0x3A]).specular_tracks;
        assert_eq!(names(some.rotation), [None, Some(0x5A), None]);
        assert_eq!(names(some.color), [None, None, Some(0x5E)]);
    }

    #[test]
    fn each_generator_command_binds_its_own_channel() {
        let commands: Vec<u8> = (0x05..=0x09)
            .chain(0x0B..=0x10)
            .chain(0x12..=0x14)
            .collect();
        let mut body = build(&setup_with_link(LinkedDataKind::STATIC_MESH), 1, 1);
        body.extend_from_slice(&SEC2_TERMINATOR);
        let sec1 = body.len();
        body[0x70..0x74].copy_from_slice(&((sec1 + 0x10) as u32).to_le_bytes());
        for command in &commands {
            body.extend(binding(*command, &[b'a' + command; 4], EASED));
        }
        body.extend_from_slice(&SEC2_TERMINATOR);
        let def = ParticleGeneratorDef::parse(&body).unwrap().unwrap();
        let commands_of = def.generator_tracks.map(|track| {
            assert_eq!(track.curve, KeyFrameCurve::Eased);
            track.name[0] - b'a'
        });
        let expected = GeneratorChannels {
            speed: Some(0x05),
            ring_radius_variance: Some(0x06),
            ring_radius: Some(0x07),
            ring_rotation_z: Some(0x08),
            ring_rotation_y: Some(0x09),
            base_position: [Some(0x0B), Some(0x0C), Some(0x0D)],
            frame_turn: [Some(0x0E), Some(0x0F), Some(0x10)],
            velocity: [Some(0x12), Some(0x13), Some(0x14)],
        };
        assert_eq!(commands_of, expected);
    }

    #[test]
    fn an_update_command_without_its_binding_applies_no_track() {
        let def = parse(&[binding(0x74, b"uuuu", 0)], &[0x58]);
        assert_eq!(def.rate_tracks, RateTracks::default());
    }
}
