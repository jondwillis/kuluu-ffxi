//! The race movies behind character creation: compressed motion channels and
//! the files each race plays
//! (docs/character-creation-movie-format-implement-084c-w722-20261226.json).

use crate::archive::DatRoot;

pub(crate) const MAGIC: &[u8] = b"SQLE";
const KIND: &[u8] = b"\nMOTION: PBChannel v.3,";
const KIND_OFFSET: usize = 0x10;
const HEADER_OFFSET: usize = 0x60;
const CHANNELS_OFFSET: usize = 0x74;

const MOVIE_FILES: u32 = 31_264;
const FILES_PER_RACE: u32 = 58;
const LENS: u32 = 0;
const CAMERA: u32 = 1;
const BODY: u32 = 8;
const HEAD: u32 = 14;
const FILES_PER_HEAD: u32 = 6;

/// Movie units are tenths of a zone unit.
pub(crate) const UNIT: f32 = 0.1;

#[derive(Debug, thiserror::Error)]
pub enum CreationMovieError {
    #[error("race {0} has no creation movie")]
    Race(u8),
    #[error("race {0} has no head {1}")]
    Head(u8, u8),
    #[error("creation movie file {file_id}: {reason}")]
    File { file_id: u32, reason: String },
    #[error("not a PBChannel v.3 motion")]
    Kind,
    #[error("not a creation model: {0}")]
    Model(&'static str),
    #[error("file ends inside its {0}")]
    Truncated(&'static str),
    #[error("motion channel stores {0} bits per step")]
    Width(u32),
    #[error("motion has {0} channels, expected {1}")]
    Channels(usize, usize),
}

pub(crate) type Result<T> = std::result::Result<T, CreationMovieError>;

fn word<const N: usize>(bytes: &[u8], at: usize, part: &'static str) -> Result<[u8; N]> {
    at.checked_add(N)
        .and_then(|end| bytes.get(at..end))
        .and_then(|slice| slice.try_into().ok())
        .ok_or(CreationMovieError::Truncated(part))
}

pub(crate) fn read_u32(bytes: &[u8], at: usize, part: &'static str) -> Result<u32> {
    word(bytes, at, part).map(u32::from_le_bytes)
}

pub(crate) fn read_f32(bytes: &[u8], at: usize, part: &'static str) -> Result<f32> {
    word(bytes, at, part).map(f32::from_le_bytes)
}

/// Evenly spaced values of a set of channels over one loop.
#[derive(Debug, Clone, PartialEq)]
pub struct MotionChannels {
    duration: f32,
    /// One value list per channel: one value for a constant channel, otherwise one per frame.
    channels: Vec<Vec<f32>>,
}

impl MotionChannels {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let kind = bytes.get(KIND_OFFSET..KIND_OFFSET + KIND.len());
        if !bytes.starts_with(MAGIC) || kind != Some(KIND) {
            return Err(CreationMovieError::Kind);
        }
        let duration = read_f32(bytes, HEADER_OFFSET, "header")?;
        let channel_count = read_u32(bytes, HEADER_OFFSET + 4, "header")? as usize;
        let frames = read_u32(bytes, HEADER_OFFSET + 8, "header")? as usize;
        let packed = read_u32(bytes, HEADER_OFFSET + 16, "header")? != 0;
        let body = &bytes[CHANNELS_OFFSET..];
        // A packed channel holds at least its own header, so a larger count is
        // damage and must not size an allocation.
        if channel_count > body.len() / 4 || frames == 0 {
            return Err(CreationMovieError::Truncated("channels"));
        }
        let channels = if packed {
            unpack(body, channel_count, frames)?
        } else {
            plain(body, channel_count, frames)?
        };
        Ok(Self { duration, channels })
    }

    pub(crate) fn channel_count(&self) -> usize {
        self.channels.len()
    }

    fn expect(self, count: usize) -> Result<Self> {
        if self.channels.len() < count {
            return Err(CreationMovieError::Channels(self.channels.len(), count));
        }
        Ok(self)
    }

    pub fn duration(&self) -> f32 {
        self.duration
    }

    /// The channel's value `seconds` into the loop, which repeats.
    fn sample(&self, channel: usize, seconds: f32) -> f32 {
        let values = &self.channels[channel];
        let last = values.len() - 1;
        if last == 0 || self.duration <= 0.0 {
            return values[0];
        }
        let position = seconds.rem_euclid(self.duration) / self.duration * last as f32;
        let from = (position as usize).min(last - 1);
        let step = position - from as f32;
        values[from] + (values[from + 1] - values[from]) * step
    }

    pub(crate) fn sample_from<const N: usize>(&self, first: usize, seconds: f32) -> [f32; N] {
        std::array::from_fn(|i| self.sample(first + i, seconds))
    }
}

/// Values of every channel, frame after frame.
fn plain(body: &[u8], channel_count: usize, frames: usize) -> Result<Vec<Vec<f32>>> {
    let size = channel_count
        .checked_mul(frames)
        .and_then(|values| values.checked_mul(4));
    if size.is_none_or(|size| size > body.len()) {
        return Err(CreationMovieError::Truncated("samples"));
    }
    (0..channel_count)
        .map(|channel| {
            (0..frames)
                .map(|frame| read_f32(body, (frame * channel_count + channel) * 4, "samples"))
                .collect()
        })
        .collect()
}

/// Channel after channel: a first value, then one scaled step per later frame.
fn unpack(body: &[u8], channel_count: usize, frames: usize) -> Result<Vec<Vec<f32>>> {
    let mut at = 0;
    let mut channels = Vec::with_capacity(channel_count);
    for _ in 0..channel_count {
        let size = read_u32(body, at, "channel header")? as usize;
        let width = read_u32(body, at + 4, "channel header")?;
        let scale = read_f32(body, at + 8, "channel header")?;
        let first = read_f32(body, at + 12, "channel header")?;
        at += 16;
        let steps = at
            .checked_add(size)
            .and_then(|end| body.get(at..end))
            .ok_or(CreationMovieError::Truncated("channel steps"))?;
        at += size;
        channels.push(match width {
            0 => vec![first],
            2 | 4 | 8 | 16 => {
                let width = width as usize;
                if (frames - 1)
                    .checked_mul(width)
                    .is_none_or(|bits| bits > steps.len() * 8)
                {
                    return Err(CreationMovieError::Truncated("channel steps"));
                }
                let mut total = 0_i64;
                std::iter::once(first)
                    .chain((0..frames - 1).map(|step| {
                        total += i64::from(signed_step(steps, step, width));
                        first + total as f32 * scale
                    }))
                    .collect()
            }
            other => return Err(CreationMovieError::Width(other)),
        });
    }
    Ok(channels)
}

/// The `index`-th step: a sign bit above its magnitude, high bits first.
fn signed_step(steps: &[u8], index: usize, width: usize) -> i32 {
    let raw = if width == 16 {
        (u32::from(steps[index * 2]) << 8) | u32::from(steps[index * 2 + 1])
    } else {
        let bit = index * width;
        let shift = 8 - width - bit % 8;
        (u32::from(steps[bit / 8]) >> shift) & ((1 << width) - 1)
    };
    let sign = 1 << (width - 1);
    let magnitude = (raw & (sign - 1)) as i32;
    if raw & sign == 0 {
        magnitude
    } else {
        -magnitude
    }
}

/// The place of a race's files. They follow the races' names, not their
/// numbers.
pub(crate) fn race_block(race: u8) -> Result<u32> {
    Ok(match race {
        1 => 4,
        2 => 3,
        3 => 1,
        4 => 0,
        5 => 7,
        6 => 6,
        7 => 5,
        8 => 2,
        _ => return Err(CreationMovieError::Race(race)),
    })
}

fn race_files(race: u8) -> Result<u32> {
    Ok(MOVIE_FILES + race_block(race)? * FILES_PER_RACE)
}

/// Reads a whole file and decodes it, and names the file in any error.
pub(crate) fn load_file<T>(
    root: &DatRoot,
    file_id: u32,
    decode: impl FnOnce(&[u8]) -> Result<T>,
) -> Result<T> {
    let failed = |reason: String| CreationMovieError::File { file_id, reason };
    let location = root
        .resolve(file_id)
        .map_err(|error| failed(error.to_string()))?;
    let bytes =
        std::fs::read(location.path_under(root)).map_err(|error| failed(error.to_string()))?;
    decode(&bytes).map_err(|error| failed(error.to_string()))
}

/// The movie of one head, numbered from 0. It runs beside the race's movie.
pub(crate) fn load_head_motion(root: &DatRoot, race: u8, head: u8) -> Result<MotionChannels> {
    let file_id = race_files(race)? + HEAD + FILES_PER_HEAD * u32::from(head);
    load_file(root, file_id, MotionChannels::parse)
}

/// One moment of a race's movie. Positions and directions are on the axes of
/// the zone file with Y and Z negated, so +Y is up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CreationShot {
    pub eye: [f32; 3],
    /// Unit vectors to the right of, above and behind the view.
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub back: [f32; 3],
    /// Vertical field of view in degrees.
    pub fov_degrees: f32,
    /// The actor's hips.
    pub hips: [f32; 3],
    /// The direction the hips face.
    pub facing: [f32; 3],
}

/// The camera and body track of the movie one race plays through creation.
#[derive(Debug, Clone, PartialEq)]
pub struct CreationMovie {
    lens: MotionChannels,
    camera: MotionChannels,
    body: MotionChannels,
}

impl CreationMovie {
    /// Loads the movie of `race`, numbered 1 to 8 from Hume male to Galka.
    pub fn load(root: &DatRoot, race: u8) -> Result<Self> {
        let first = race_files(race)?;
        let read = |offset: u32| load_file(root, first + offset, MotionChannels::parse);
        Self::new(read(LENS)?, read(CAMERA)?, read(BODY)?)
    }

    fn new(lens: MotionChannels, camera: MotionChannels, body: MotionChannels) -> Result<Self> {
        Ok(Self {
            lens: lens.expect(1)?,
            camera: camera.expect(16)?,
            body: body.expect(7)?,
        })
    }

    pub fn duration(&self) -> f32 {
        self.camera.duration()
    }

    pub(crate) fn body(&self) -> &MotionChannels {
        &self.body
    }

    pub fn shot(&self, seconds: f32) -> CreationShot {
        // Rows of a matrix whose columns are the view's axes and its position.
        let matrix: [f32; 16] = self.camera.sample_from(0, seconds);
        let column = |i: usize| [matrix[i], matrix[4 + i], matrix[8 + i]];
        CreationShot {
            eye: column(3).map(|v| v * UNIT),
            right: unit(column(0)),
            up: unit(column(1)),
            back: unit(column(2)),
            fov_degrees: self.lens.sample(0, seconds),
            hips: self.body.sample_from(0, seconds).map(|v: f32| v * UNIT),
            facing: hips_facing(self.body.sample_from(3, seconds)),
        }
    }
}

/// The hips face down the third axis of their joint. The turn is stored
/// vector first.
fn hips_facing([x, y, z, w]: [f32; 4]) -> [f32; 3] {
    unit([
        -2.0 * (x * z + w * y),
        -2.0 * (y * z - w * x),
        x * x + y * y - z * z - w * w,
    ])
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = v.iter().map(|c| c * c).sum::<f32>().sqrt();
    if length > f32::EPSILON {
        v.map(|c| c / length)
    } else {
        v
    }
}

#[cfg(test)]
impl MotionChannels {
    /// A one-second motion that holds one value per channel.
    pub(crate) fn still(values: &[f32]) -> Self {
        Self {
            duration: 1.0,
            channels: values.iter().map(|&value| vec![value]).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A motion of `(width, scale, first, steps)` channels.
    fn motion(duration: f32, frames: u32, channels: &[(u32, f32, f32, &[u8])]) -> Vec<u8> {
        let mut bytes = header(duration, channels.len() as u32, frames, 1);
        for (width, scale, first, steps) in channels {
            bytes.extend((steps.len() as u32).to_le_bytes());
            bytes.extend(width.to_le_bytes());
            bytes.extend(scale.to_le_bytes());
            bytes.extend(first.to_le_bytes());
            bytes.extend(*steps);
        }
        bytes
    }

    fn header(duration: f32, channels: u32, frames: u32, packed: u32) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.resize(KIND_OFFSET, 0);
        bytes.extend(KIND);
        bytes.resize(HEADER_OFFSET, 0);
        bytes.extend(duration.to_le_bytes());
        bytes.extend(channels.to_le_bytes());
        bytes.extend(frames.to_le_bytes());
        bytes.extend(0.5_f32.to_le_bytes());
        bytes.extend(packed.to_le_bytes());
        bytes
    }

    #[test]
    fn steps_of_every_width_add_up_from_the_first_value() {
        let parsed = MotionChannels::parse(&motion(
            4.0,
            5,
            &[
                (0, 1.0, 7.5, &[0]),
                (2, 0.5, 1.0, &[0b0111_0001]),
                (4, 1.0, 0.0, &[0x1a, 0x70]),
                (8, 2.0, 0.0, &[0x03, 0x81, 0x7f, 0xff]),
                (16, 1.0, -1.0, &[0x01, 0x00, 0x80, 0x01, 0, 0, 0, 2]),
            ],
        ))
        .unwrap();
        assert_eq!(parsed.duration(), 4.0);
        assert_eq!(
            parsed.channels,
            [
                vec![7.5],
                vec![1.0, 1.5, 1.0, 1.0, 1.5],
                vec![0.0, 1.0, -1.0, 6.0, 6.0],
                vec![0.0, 6.0, 4.0, 258.0, 4.0],
                vec![-1.0, 255.0, 254.0, 254.0, 256.0],
            ]
        );
    }

    #[test]
    fn an_unpacked_motion_lists_every_channel_frame_by_frame() {
        let mut bytes = header(1.0, 2, 3, 0);
        for value in [1.0_f32, 10.0, 2.0, 20.0, 3.0, 30.0] {
            bytes.extend(value.to_le_bytes());
        }
        let parsed = MotionChannels::parse(&bytes).unwrap();
        assert_eq!(
            parsed.channels,
            [vec![1.0, 2.0, 3.0], vec![10.0, 20.0, 30.0]]
        );
    }

    #[test]
    fn a_sample_blends_its_neighbours_and_the_loop_repeats() {
        let motion = MotionChannels {
            duration: 2.0,
            channels: vec![vec![0.0, 10.0, 30.0]],
        };
        assert_eq!(motion.sample(0, 0.5), 5.0);
        assert_eq!(motion.sample(0, 1.5), 20.0);
        assert_eq!(motion.sample(0, 2.5), 5.0);
    }

    #[test]
    fn damaged_motions_are_refused() {
        let good = motion(1.0, 3, &[(8, 1.0, 0.0, &[1, 2])]);
        for end in 0..good.len() {
            assert!(MotionChannels::parse(&good[..end]).is_err(), "{end}");
        }
        for (bytes, reason) in [
            (motion(1.0, 4, &[(8, 1.0, 0.0, &[1, 2])]), "short steps"),
            (motion(1.0, 3, &[(5, 1.0, 0.0, &[1, 2])]), "odd width"),
            (header(1.0, u32::MAX, 3, 0), "channel count"),
            (header(1.0, 0, u32::MAX, 0), "no channels to read"),
        ] {
            let parsed = MotionChannels::parse(&bytes).and_then(|motion| motion.expect(1));
            assert!(parsed.is_err(), "{reason}");
        }
    }

    #[test]
    fn a_shot_reads_the_view_columns_and_the_hips() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let movie = CreationMovie::new(
            MotionChannels::still(&[40.0]),
            MotionChannels::still(&[
                0.0, 0.0, 1.0, 20.0, //
                0.0, 1.0, 0.0, 15.0, //
                -1.0, 0.0, 0.0, -30.0, //
                0.0, 0.0, 0.0, 1.0,
            ]),
            MotionChannels::still(&[1.0, 10.0, -2.0, half, half, 0.0, 0.0]),
        )
        .unwrap();
        let shot = movie.shot(0.25);
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0e-5);
        assert_eq!(shot.fov_degrees, 40.0);
        assert!(close(shot.eye, [2.0, 1.5, -3.0]));
        assert!(close(shot.right, [0.0, 0.0, -1.0]));
        assert!(close(shot.up, [0.0, 1.0, 0.0]));
        assert!(close(shot.back, [1.0, 0.0, 0.0]));
        assert!(close(shot.hips, [0.1, 1.0, -0.2]));
        assert!(close(shot.facing, [0.0, 0.0, 1.0]));
    }

    #[test]
    fn each_race_has_its_own_block() {
        let firsts = [1, 2, 3, 4, 5, 6, 7, 8].map(|race| race_files(race).unwrap());
        assert_eq!(
            firsts,
            [31_496, 31_438, 31_322, 31_264, 31_670, 31_612, 31_554, 31_380]
        );
        assert!(race_files(0).is_err() && race_files(9).is_err());
    }

    #[test]
    fn every_installed_movie_decodes_to_square_views() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        for race in 1..=8 {
            let movie = CreationMovie::load(&root, race).unwrap();
            assert!(movie.duration() > 40.0, "race {race}");
            for second in 0..movie.duration() as u32 {
                let shot = movie.shot(second as f32);
                let dot =
                    |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
                assert!(dot(shot.right, shot.up).abs() < 0.1, "race {race}");
                assert!(dot(shot.up, shot.back).abs() < 0.1, "race {race}");
                assert!((20.0..45.0).contains(&shot.fov_degrees), "race {race}");
            }
        }
    }
}
