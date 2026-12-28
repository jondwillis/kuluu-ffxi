use crate::{DatError, Result};

pub const CIB_LEN: usize = 15;

/// Entries in the `GraphSize`-indexed scale table (the field is two bits wide
/// in vendor/server/src/map/packets/entity_update.cpp `flags1_t`).
pub const SCALE_COUNT: usize = 4;

/// The Info byte value every field treats as "not set" (research/xim resource/InfoSection.kt
/// nullIf0xFF).
pub const CIB_UNSET: u8 = 0xFF;

/// The movement byte of the Cib Info chunk (vekien/xi-model-viewer ui/js/dat/inspect.js
/// MOVEMENT_TYPE). A byte outside the table is kept as `Unknown` so it stays distinguishable
/// from a shipped `CIB_UNSET`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementType {
    Walking,
    Sliding,
    Large,
    Flying,
    Unset,
    Unknown(u8),
}

impl std::fmt::Display for MovementType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Walking => "Walking",
            Self::Sliding => "Sliding",
            Self::Large => "Large",
            Self::Flying => "Flying",
            Self::Unset => "Unset",
            Self::Unknown(b) => return write!(f, "Unknown({b:#04x})"),
        };
        f.write_str(name)
    }
}

impl MovementType {
    pub fn from_u8(b: u8) -> Self {
        match b {
            0 => Self::Walking,
            1 => Self::Sliding,
            2 => Self::Large,
            3 => Self::Flying,
            CIB_UNSET => Self::Unset,
            other => Self::Unknown(other),
        }
    }
}

/// The range-type byte of the Cib Info chunk (vekien/xi-model-viewer ui/js/dat/inspect.js
/// RANGE_TYPE). xim documents the gaps explicitly ("no 0x07 / no 0x08 / no 0x09",
/// research/xim resource/InfoSection.kt) and reads them as Unset; retail does ship 0x08 CIBs,
/// so an out-of-table byte is kept as `Unknown` rather than folded into Unset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeType {
    None,
    Wind,
    String,
    Marksmanship,
    ThrowingWeapon,
    ThrowingAmmo,
    Archery,
    HandbellIndi,
    HandbellGeo,
    Unset,
    Unknown(u8),
}

impl RangeType {
    pub fn from_u8(b: u8) -> Self {
        match b {
            0x00 => Self::None,
            0x01 => Self::Wind,
            0x02 => Self::String,
            0x03 => Self::Marksmanship,
            0x04 => Self::ThrowingWeapon,
            0x05 => Self::ThrowingAmmo,
            0x06 => Self::Archery,
            0x0a => Self::HandbellIndi,
            0x0b => Self::HandbellGeo,
            CIB_UNSET => Self::Unset,
            other => Self::Unknown(other),
        }
    }

    /// The Info byte this value was read from. Routine names are built from the byte itself.
    pub fn to_u8(self) -> u8 {
        match self {
            Self::None => 0x00,
            Self::Wind => 0x01,
            Self::String => 0x02,
            Self::Marksmanship => 0x03,
            Self::ThrowingWeapon => 0x04,
            Self::ThrowingAmmo => 0x05,
            Self::Archery => 0x06,
            Self::HandbellIndi => 0x0a,
            Self::HandbellGeo => 0x0b,
            Self::Unset => CIB_UNSET,
            Self::Unknown(b) => b,
        }
    }
}

/// The weapon-anim-style byte of the Cib Info chunk (viewer WEAPON_ANIM_STYLE).
/// Interpretation only: the loader still reads the raw `motion_index` byte as a DAT offset.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponAnimStyle {
    ClubStaff = 0,
    Sword = 1,
    HandToHand = 2,
    Dagger = 3,
    GreatSword = 4,
    AxeScythe = 5,
    Katana = 6,
    Kunai = 7,
    Polearm = 8,
}

impl WeaponAnimStyle {
    pub fn from_u8(b: u8) -> Option<Self> {
        Some(match b {
            0 => Self::ClubStaff,
            1 => Self::Sword,
            2 => Self::HandToHand,
            3 => Self::Dagger,
            4 => Self::GreatSword,
            5 => Self::AxeScythe,
            6 => Self::Katana,
            7 => Self::Kunai,
            8 => Self::Polearm,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cib {
    pub name: [u8; 4],

    /// The Info movement byte (viewer parseInspectInfo b[0]). Flying/Sliding mobs have no
    /// ground stride to match, so their locomotion clips play at the authored rate.
    pub movement_type: MovementType,

    pub footstep_material: u8,

    pub footstep_size: u8,
    pub motion_index: u8,
    pub motion_option: u8,

    /// `is_shield` — read from the SUB slot's CIB. Selects the upper-body motion
    /// DAT as `base + is_shield + 1` (research/XIClient/src/XIClient/source/
    /// World/Actor/SkeletalMeshActor.cpp SkeletalMeshActor::GetUpperBodyDatIndex), so a shield swaps in a variant
    /// with its own joint count.
    pub is_shield: u8,

    /// The Info standard-joint byte (`research/xim resource/InfoSection.kt readInfoDefinition`,
    /// `nullIf0xFF`): a reference slot in the actor's own skeleton naming this model's
    /// weapon-handle joint. Measured on the retail install, Hume references 112..125 name bones
    /// 3,4,6,7,9,... - one per weapon animation type - and each main-hand model's mesh binds to that
    /// joint's child: a dagger (`motion_index` 3, byte `0x74`) names reference 116 = joint 9 and
    /// binds to joint 10. While the actor is display-engaged retail re-parents this joint onto the
    /// holding hand (`research/xim resource/SkeletonInstance.kt computeJointParentOverrides`).
    pub standard_joint: Option<u8>,
    pub unknown2: u8,
    pub weapon_unknown3: u8,

    /// `waist_type` — read from the BODY slot's CIB. Selects the waist/skirt
    /// motion DAT as `base + max(waist_type, 1) + 2` (SkeletalMeshActor.cpp SkeletalMeshActor::GetWaistDatIndex,
    /// via `ReadStdMotionRes` at :3014), which is how a robe gets skirt motion
    /// where plate legs get trousers.
    pub body_armour_waist: u8,

    /// Four authored model scales in percent, selected by the entity's
    /// `GraphSize` (research/XIClient/src/XIClient/include/CYy/Model/KzCib.h
    /// `KzCib::scale`; the index comes from
    /// research/XIClient/src/XIClient/source/World/Actor/SkeletalMeshActor.cpp
    /// `SkeletalMeshActor::GetCibScaleIndex`). Index 1 is the reference size a
    /// mounted rider normalises against
    /// (`SkeletalMeshActor::VirtActor209`'s `scale / GetScale(1)`), which is
    /// why xim reads that entry alone as a static-NPC scale
    /// (research/xim poc/Actor.kt getScale).
    pub scale: [u8; SCALE_COUNT],

    /// The Info range byte (viewer parseInspectInfo b[14]).
    pub range_type: RangeType,

    /// The percent of its rider's clip rate at which a ridden mount plays its clips
    /// (docs/charts/movement-mount-clip-rate.md). `None` when no chunk sets it; a chunk of
    /// [`CIB_LEN`] bytes does not hold it.
    pub mount_rate_percent: Option<u8>,
}

/// Where [`Cib::mount_rate_percent`] sits, just past the fields every chunk holds.
const MOUNT_RATE_AT: usize = CIB_LEN;

fn mount_rate_byte(body: &[u8]) -> Option<u8> {
    body.get(MOUNT_RATE_AT)
        .copied()
        .filter(|&byte| byte != CIB_UNSET)
}

/// The leading body bytes (movement, footstep material and size, motion index and option) whose
/// high bit means "not set". The other fields are unset only at [`CIB_UNSET`].
const SIGNED_FIELDS: usize = 5;

fn field_is_set(index: usize, byte: u8) -> bool {
    if index < SIGNED_FIELDS {
        byte & 0x80 == 0
    } else {
        byte != CIB_UNSET
    }
}

impl Cib {
    /// The one Info a model reads from all its Info chunks, given as (name, body) in file order.
    /// A model can split its Info over several chunks, also in nested directories. Each field
    /// takes the value of the first chunk that sets it
    /// (docs/ripple-actor-gate-and-large-fade-radius-static-implement-084c-w382-20261225.json).
    /// A field that no chunk sets keeps the first chunk's byte. The mount rate takes the last
    /// chunk that sets it (docs/charts/movement-mount-clip-rate.md). A chunk shorter than [`CIB_LEN`]
    /// is skipped, and so is a [`MOUNT_SEATS_NAME`] chunk. `None` without any Info chunk.
    pub fn merged<'a>(chunks: impl IntoIterator<Item = ([u8; 4], &'a [u8])>) -> Option<Self> {
        let mut chunks = chunks
            .into_iter()
            .filter(|&(name, _)| name != MOUNT_SEATS_NAME)
            .filter_map(|(name, body)| Some((name, body, body.first_chunk::<CIB_LEN>()?)));
        let (name, body, first) = chunks.next()?;
        let mut merged = *first;
        let mut mount_rate = mount_rate_byte(body);
        for (_, body, fields) in chunks {
            for (index, (field, later)) in merged.iter_mut().zip(fields).enumerate() {
                if !field_is_set(index, *field) && field_is_set(index, *later) {
                    *field = *later;
                }
            }
            mount_rate = mount_rate_byte(body).or(mount_rate);
        }
        Self::parse(name, &merged).ok().map(|cib| Self {
            mount_rate_percent: mount_rate,
            ..cib
        })
    }

    pub fn parse(name: [u8; 4], body: &[u8]) -> Result<Self> {
        if body.len() < CIB_LEN {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: CIB_LEN,
                available: body.len(),
            });
        }
        Ok(Self {
            name,
            movement_type: MovementType::from_u8(body[0x00]),
            footstep_material: body[0x01],
            footstep_size: body[0x02],
            motion_index: body[0x03],
            motion_option: body[0x04],
            is_shield: body[0x05],
            standard_joint: (body[0x06] != CIB_UNSET).then_some(body[0x06]),
            unknown2: body[0x07],
            weapon_unknown3: body[0x08],
            body_armour_waist: body[0x09],
            scale: [body[0x0A], body[0x0B], body[0x0C], body[0x0D]],
            range_type: RangeType::from_u8(body[0x0E]),
            mount_rate_percent: mount_rate_byte(body),
        })
    }

    /// The factor on its rider's clip rate for a ridden mount's clips. 0 holds the frame.
    pub fn mount_clip_rate(&self) -> f32 {
        self.mount_rate_percent
            .map_or(1.0, |percent| f32::from(percent) / 100.0)
    }

    /// Which of a mount's sizes a rider of this race gets: the last scale byte of a playable race
    /// (docs/mount-size-and-seat-rule-implement-084c-w792-20261227.json).
    pub fn mount_size_index(&self) -> u8 {
        self.scale[SCALE_COUNT - 1]
    }

    /// How much a mount raises its rider's chase-camera span, in yalms: the byte that a weapon
    /// model uses for its range type, in hundredths. Unset raises nothing
    /// (docs/chase-pivot-mounted-span-static-read-implement-084c-w661-20261226.json).
    pub fn rider_camera_lift(&self) -> f32 {
        const HUNDREDTH: f32 = 0.01;
        match self.range_type.to_u8() {
            CIB_UNSET => 0.0,
            byte => f32::from(byte) * HUNDREDTH,
        }
    }

    /// The model multiplier for one `GraphSize`, per
    /// research/XIClient/src/XIClient/source/CYy/Model/KzCibCollect.cpp
    /// `KzCibCollect::GetScale`: an out-of-range index falls back to 0,
    /// `CIB_UNSET` means "no scale authored" and yields 1.0, and every other
    /// byte is a percentage. 100 therefore lands on 1.0 by the division
    /// itself, and a shipped 0 renders at zero size exactly as retail would.
    pub fn scale_factor(&self, graph_size: u8) -> f32 {
        let byte = self
            .scale
            .get(usize::from(graph_size))
            .copied()
            .unwrap_or(self.scale[0]);
        if byte == CIB_UNSET {
            1.0
        } else {
            f32::from(byte) / 100.0
        }
    }
}

/// The name of a mount model's seat chunk. It is not an Info: the reference copies it to the
/// mount's rider fields and never merges it into the Info fields
/// (FFXiMain.dll 30261102_0, VA 0x100CF311).
pub const MOUNT_SEATS_NAME: [u8; 4] = *b"moun";

const MOUNT_SEATS_LEN: usize = 16;

/// One turn unit in radians: a full circle over 255.5
/// (docs/mount-rider-turn-static-read-implement-084c-w825-20261227.json).
const TURN_UNIT_RADIANS: f32 = std::f32::consts::TAU / 255.5;
const PLAYABLE_RACES: usize = 8;

/// How each playable race sits on a mount: the `moun` Info chunk of the mount model
/// (docs/mount-size-and-seat-rule-implement-084c-w792-20261227.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountSeats {
    turns: [u8; PLAYABLE_RACES],
    poses: [u8; PLAYABLE_RACES],
}

impl MountSeats {
    pub fn parse(body: &[u8]) -> Option<Self> {
        let body = body.first_chunk::<MOUNT_SEATS_LEN>()?;
        let mut seats = Self {
            turns: [0; PLAYABLE_RACES],
            poses: [0; PLAYABLE_RACES],
        };
        seats.turns.copy_from_slice(&body[..PLAYABLE_RACES]);
        seats.poses.copy_from_slice(&body[PLAYABLE_RACES..]);
        Some(seats)
    }

    fn of_race(bytes: &[u8; PLAYABLE_RACES], race: u8) -> Option<u8> {
        bytes
            .get(usize::from(race.saturating_sub(1)))
            .copied()
            .filter(|&byte| byte != CIB_UNSET)
    }

    /// The rider's turn away from the mount's heading, in radians.
    pub fn turn(&self, race: u8) -> f32 {
        Self::of_race(&self.turns, race).map_or(0.0, |byte| f32::from(byte) * TURN_UNIT_RADIANS)
    }

    /// The digit that names the rider's clips, such as `6hi?` for 6. 0 keeps the plain names.
    pub fn pose(&self, race: u8) -> u8 {
        Self::of_race(&self.poses, race).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mount_rate_is_a_percent_that_the_last_setting_chunk_gives() {
        let chunk = |byte: Option<u8>| {
            let mut body = vec![0u8; CIB_LEN];
            body.extend(byte);
            body
        };
        let merged = |bytes: &[Option<u8>]| {
            let bodies: Vec<_> = bytes.iter().copied().map(chunk).collect();
            Cib::merged(bodies.iter().map(|body| (*b"info", body.as_slice())))
                .unwrap()
                .mount_clip_rate()
        };
        assert_eq!(merged(&[None]), 1.0);
        assert_eq!(merged(&[Some(CIB_UNSET)]), 1.0);
        assert_eq!(merged(&[Some(100)]), 1.0);
        assert_eq!(merged(&[Some(0)]), 0.0);
        assert_eq!(merged(&[Some(50)]), 0.5);
        assert_eq!(merged(&[Some(50), Some(150)]), 1.5);
        assert_eq!(merged(&[Some(50), Some(CIB_UNSET), None]), 0.5);
    }

    #[test]
    fn shipped_mounts_2_12_and_26_hold_their_clip_rates() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        const FIRST_MOUNT_DAT: u32 = 0x1_9131;
        for (mount_id, rate) in [(2, 1.0), (12, 0.5), (26, 1.5)] {
            let loc = root.resolve(FIRST_MOUNT_DAT + mount_id - 1).unwrap();
            let dir = crate::resource_dir::ResourceDir::from_bytes(
                std::fs::read(loc.path_under(&root)).unwrap(),
            );
            let cib = dir.merged_cib().unwrap();
            assert_eq!(cib.mount_clip_rate(), rate, "mount {mount_id}");
        }
    }

    /// Mounts 12, 24 and 36 keep `moun` before `info`. Read as an Info, its bytes give the
    /// model a scale of 2 to 5 percent, and the mount cannot be seen.
    #[test]
    fn shipped_mount_dats_read_their_info_past_the_seat_chunk() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        const FIRST_MOUNT_DAT: u32 = 0x1_9131;
        let dir = |mount_id: u32| {
            let loc = root.resolve(FIRST_MOUNT_DAT + mount_id - 1).unwrap();
            crate::resource_dir::ResourceDir::from_bytes(
                std::fs::read(loc.path_under(&root)).unwrap(),
            )
        };
        // (mount, scale percent, Hume male pose, Tarutaru female pose)
        for (mount_id, percent, hume, taru) in [
            (12, 100, 3, 3),
            (13, 50, 5, 5),
            (24, 115, 5, 5),
            (32, 85, 3, 3),
            (36, 65, 2, 3),
            (37, 85, 2, 3),
        ] {
            let dir = dir(mount_id);
            let cib = dir.merged_cib().unwrap();
            assert_eq!(
                cib.scale_factor(0),
                percent as f32 / 100.0,
                "mount {mount_id}"
            );
            let seats = dir.mount_seats().unwrap();
            assert_eq!(seats.pose(1), hume, "mount {mount_id}");
            assert_eq!(seats.pose(6), taru, "mount {mount_id}");
            assert_eq!(seats.pose(9), 0);
        }
    }

    /// Every race ships the four rider clips of every pose number that a mount DAT names, so no
    /// mount and race pair needs a fallback.
    #[test]
    fn every_shipped_rider_pose_has_its_clips_for_every_race() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let dll = crate::main_dll::MainDll::load(root.root()).unwrap();
        let read = |file_id: u32| {
            let loc = root.resolve(file_id).ok()?;
            std::fs::read(loc.path_under(&root)).ok()
        };
        for race in 1u8..=8 {
            let base = dll.base_action_animation_index(race).unwrap();
            let bytes = read(u32::from(base + crate::main_dll::ACTION_ANIM_MOUNT_OFFSET)).unwrap();
            let clips: Vec<String> = crate::resource_dir::ResourceDir::from_bytes(bytes)
                .collect_animations()
                .iter()
                .map(|a| a.id.as_str().to_string())
                .collect();
            let mut mounts = 0;
            for mount_id in 1u32..=39 {
                let Some(bytes) = read(0x1_9131 + mount_id - 1) else {
                    continue;
                };
                let Some(pose) = crate::resource_dir::ResourceDir::from_bytes(bytes)
                    .mount_seats()
                    .map(|seats| seats.pose(race))
                    .filter(|&pose| pose != 0)
                else {
                    continue;
                };
                mounts += 1;
                for stem in ["hi", "un", "lk", "vb"] {
                    let name = format!("{pose}{stem}");
                    assert!(
                        clips.iter().any(|c| c.starts_with(&name)),
                        "race {race} mount {mount_id}: no {name}"
                    );
                }
            }
            assert!(mounts > 30, "race {race}: {mounts} mounts");
        }
    }

    #[test]
    fn parses_all_fields() {
        let body: [u8; CIB_LEN] = [
            0x10, 0x02, 0x01, 0x05, 0x00, 0x11, 0x12, 0x13, 0x14, 0x15, 0x80, 0x81, 0x82, 0x83,
            0x07,
        ];
        let c = Cib::parse(*b"cib0", &body).unwrap();
        assert_eq!(c.footstep_material, 0x02);
        assert_eq!(c.footstep_size, 0x01);
        assert_eq!(c.motion_index, 0x05);
        assert_eq!(c.scale, [0x80, 0x81, 0x82, 0x83]);
        // The movement byte is outside the viewer's MOVEMENT_TYPE table; xim would throw, we keep it.
        assert_eq!(c.movement_type, MovementType::Unknown(0x10));
        // The range byte is one of xim's documented gaps; xim reads it as Unset.
        assert_eq!(c.range_type, RangeType::Unknown(0x07));
    }

    #[test]
    fn mount_seats_give_each_race_a_turn_and_a_pose() {
        // The tiger of game 30261102_0: a female Hume sits sideways.
        let seats = MountSeats::parse(&[
            0x00, 0x40, 0x00, 0x40, 0x00, 0x00, 0x40, 0x00, 6, 3, 6, 3, 3, 3, 3, 6,
        ])
        .unwrap();
        assert_eq!((seats.turn(1), seats.pose(1)), (0.0, 6));
        assert!((seats.turn(2) - 1.5739).abs() < 1e-3);
        assert_eq!((seats.pose(2), seats.pose(8)), (3, 6));
        assert_eq!((seats.turn(9), seats.pose(9)), (0.0, 0));
        assert_eq!(MountSeats::parse(&[0; 8]), None);
    }

    #[test]
    fn scale_factor_matches_getscale() {
        let mut body = [0u8; CIB_LEN];
        body[0x0A] = 100;
        body[0x0B] = 85;
        body[0x0C] = CIB_UNSET;
        body[0x0D] = 0;
        let c = Cib::parse(*b"scal", &body).unwrap();

        assert_eq!(c.scale_factor(0), 1.0);
        assert_eq!(c.scale_factor(1), 0.85);
        assert_eq!(c.scale_factor(2), 1.0, "CIB_UNSET is 'no scale authored'");
        assert_eq!(c.scale_factor(3), 0.0, "a shipped 0 really is zero-size");
        assert_eq!(c.scale_factor(4), c.scale_factor(0), "out of range -> 0");
    }

    #[test]
    fn rider_camera_lift_is_the_range_byte_in_hundredths_and_nothing_when_unset() {
        let lift = |byte: u8| {
            let mut body = [CIB_UNSET; CIB_LEN];
            body[0x0E] = byte;
            Cib::parse(*b"info", &body).unwrap().rider_camera_lift()
        };
        assert_eq!(lift(CIB_UNSET), 0.0);
        assert!((lift(0x96) - 1.5).abs() < 1e-6);
        assert!((lift(0xC8) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn range_type_round_trips_every_byte() {
        for b in 0..=u8::MAX {
            assert_eq!(RangeType::from_u8(b).to_u8(), b);
        }
    }

    #[test]
    fn rejects_short_body() {
        let body = vec![0u8; CIB_LEN - 1];
        assert!(matches!(
            Cib::parse(*b"shrt", &body),
            Err(DatError::TruncatedChunk {
                needed: 15,
                available: 14,
                ..
            })
        ));
    }

    #[test]
    fn extra_trailing_bytes_are_ignored() {
        let mut body = vec![0u8; CIB_LEN];
        body[0x01] = 0x42;
        body.extend_from_slice(&[0xFF; 8]);
        let c = Cib::parse(*b"long", &body).unwrap();
        assert_eq!(c.footstep_material, 0x42);
    }

    /// The bat's raw Info body as the viewer reads it (ROM/4/106.DAT, file id 1564; its
    /// variants 1556/1561/1563/1565 carry the same bytes). All sixteen on-disk bytes are
    /// fed in: CIB_LEN is 15 and the uninterpreted sixteenth is ignored by design.
    #[test]
    fn bat_info_chunk() {
        let body = [
            0x03, 0x06, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x55, 0x64, 0x73, 0x8C,
            0xFF, 0xFF,
        ];
        let c = Cib::parse(*b"cib0", &body).unwrap();
        assert_eq!(c.movement_type, MovementType::Flying);
        assert_eq!(c.scale, [85, 100, 115, 140]);
        assert_eq!(c.range_type, RangeType::Unset);
        assert!((c.scale_factor(0) - 0.85).abs() < f32::EPSILON);
        assert!((c.scale_factor(3) - 1.40).abs() < f32::EPSILON);
    }

    #[test]
    fn merged_info_takes_each_field_from_the_first_chunk_that_sets_it() {
        const U: u8 = CIB_UNSET;
        let body_only = [U, U, U, U, U, U, U, U, U, 2, U, U, U, U, U];
        let feet = [U, 1, 0, U, U, U, U, U, U, U, U, U, U, U, U];
        let base = [0, 9, 2, 4, 1, 1, 113, 5, 6, 3, 82, 87, U, 0, 7];
        let last = [3, 8, 1, 6, 2, 0, 114, 7, 8, 4, 10, 20, 92, 30, 8];
        let c = Cib::merged([
            (*b"inf1", &body_only[..]),
            (*b"inf2", &feet[..]),
            (*b"inf3", &base[..]),
            (*b"inf4", &last[..]),
        ])
        .expect("four Info chunks");
        assert_eq!(&c.name, b"inf1");
        assert_eq!(c.movement_type, MovementType::Walking);
        assert_eq!((c.footstep_material, c.footstep_size), (1, 0));
        assert_eq!((c.motion_index, c.motion_option), (4, 1));
        assert_eq!(c.is_shield, 1);
        assert_eq!(c.standard_joint, Some(113));
        assert_eq!((c.unknown2, c.weapon_unknown3), (5, 6));
        assert_eq!(c.body_armour_waist, 2);
        assert_eq!(c.scale, [82, 87, 92, 0], "each size class merges alone");
        assert_eq!(c.range_type, RangeType::Unknown(7));
    }

    #[test]
    fn merged_info_reads_a_high_byte_as_unset_only_in_the_signed_fields() {
        const U: u8 = CIB_UNSET;
        let high = [
            0x80, 0x80, 0x81, 0xF0, 0xFE, U, U, U, U, U, 0x80, 140, 200, U, 0x82,
        ];
        let later = [3, 4, 1, 2, 5, U, U, U, U, U, 100, 100, 100, 100, 6];
        let c = Cib::merged([(*b"inf1", &high[..]), (*b"inf2", &later[..])]).unwrap();
        assert_eq!(c.movement_type, MovementType::Flying);
        assert_eq!((c.footstep_material, c.footstep_size), (4, 1));
        assert_eq!((c.motion_index, c.motion_option), (2, 5));
        assert_eq!(c.scale, [0x80, 140, 200, 100]);
        assert_eq!(c.range_type, RangeType::Unknown(0x82));
    }

    #[test]
    fn merged_info_of_one_chunk_is_that_chunk() {
        let body = [
            0x80, 236, 236, 240, 236, 0x11, 0x12, 0x13, 0x14, 0x15, 0x80, 0x81, 0xFF, 0x83, 0x07,
        ];
        let short = [0u8; CIB_LEN - 1];
        assert_eq!(
            Cib::merged([(*b"shrt", &short[..]), (*b"info", &body[..])]),
            Some(Cib::parse(*b"info", &body).unwrap()),
            "a short chunk holds no Info"
        );
        assert_eq!(Cib::merged([(*b"shrt", &short[..])]), None);
        assert_eq!(Cib::merged([]), None);
    }

    #[test]
    fn enums_cover_the_viewer_tables() {
        assert_eq!(MovementType::from_u8(0), MovementType::Walking);
        assert_eq!(MovementType::from_u8(1), MovementType::Sliding);
        assert_eq!(MovementType::from_u8(2), MovementType::Large);
        assert_eq!(MovementType::from_u8(3), MovementType::Flying);
        assert_eq!(MovementType::from_u8(0xFF), MovementType::Unset);
        assert_eq!(MovementType::from_u8(4), MovementType::Unknown(4));

        assert_eq!(RangeType::from_u8(0x06), RangeType::Archery);
        assert_eq!(RangeType::from_u8(0x0a), RangeType::HandbellIndi);
        assert_eq!(RangeType::from_u8(0x0b), RangeType::HandbellGeo);
        assert_eq!(RangeType::from_u8(0x07), RangeType::Unknown(0x07));
        assert_eq!(RangeType::from_u8(0x08), RangeType::Unknown(0x08));

        assert_eq!(
            WeaponAnimStyle::from_u8(0),
            Some(WeaponAnimStyle::ClubStaff)
        );
        assert_eq!(WeaponAnimStyle::from_u8(8), Some(WeaponAnimStyle::Polearm));
        assert_eq!(WeaponAnimStyle::from_u8(9), None);
    }
}
