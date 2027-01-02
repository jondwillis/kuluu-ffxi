//! The actor of a creation movie: the body and the chosen head of a race,
//! posed together
//! (docs/character-creation-movie-format-implement-084c-w722-20261226.json).

use crate::archive::DatRoot;
use crate::creation_model::{
    CreationModel, HairShine, ModelMaterial, ModelMesh, ModelTexture, PosedMesh, Sheen,
};
use crate::creation_movie::{
    load_file, load_head_motion, race_block, CreationMovie, CreationMovieError, MotionChannels,
    Result,
};

const MODEL_FILES: u32 = 31_104;
const FILES_PER_RACE: u32 = 20;
const BODY: u32 = 2;
const HEADS: u32 = 4;
const HEAD_COUNT: u8 = 8;

/// The body joint that carries the head.
const HEAD_MOUNT: usize = 3;

const HUME_FEMALE: u8 = 2;

/// One mesh of the actor with the look its hair choice gives it.
#[derive(Debug, Clone, Copy)]
pub struct ActorPart<'a> {
    pub mesh: &'a ModelMesh,
    pub material: &'a ModelMaterial,
    pub texture: Option<&'a ModelTexture>,
    pub shine: Option<HairShine<'a>>,
    pub sheen: Option<Sheen<'a>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreationActor {
    body: CreationModel,
    head: CreationModel,
    head_motion: MotionChannels,
    /// The variant of the body's materials that suits the head's skin.
    body_variant: u8,
}

impl CreationActor {
    /// Loads the actor of `race`, numbered as for [`CreationMovie::load`],
    /// with one of its eight heads, numbered from 0.
    pub fn load(root: &DatRoot, race: u8, head: u8) -> Result<Self> {
        if head >= HEAD_COUNT {
            return Err(CreationMovieError::Head(race, head));
        }
        let first = MODEL_FILES + race_block(race)? * FILES_PER_RACE;
        let model = |offset: u32| {
            let file_id = first + offset;
            let geometry = load_file(root, file_id + 1, |bytes| Ok(bytes.to_vec()))?;
            load_file(root, file_id, |bytes| {
                CreationModel::parse(bytes, &geometry)
            })
        };
        Ok(Self {
            body: model(BODY)?,
            head: model(HEADS + 2 * u32::from(head))?,
            head_motion: load_head_motion(root, race, head)?,
            body_variant: body_variant(race, head),
        })
    }

    /// The meshes of the body, then of the head. `hair` is 0 or 1.
    pub fn parts(&self, hair: u8) -> Vec<ActorPart<'_>> {
        [(&self.body, self.body_variant), (&self.head, hair + 1)]
            .into_iter()
            .flat_map(|(model, variant)| {
                model.meshes.iter().map(move |mesh| {
                    let material = model.material(mesh, variant);
                    ActorPart {
                        mesh,
                        material,
                        texture: model.texture(material),
                        shine: model.hair_shine(material, variant),
                        sheen: model.sheen(material),
                    }
                })
            })
            .collect()
    }

    /// The same meshes in the same order, `seconds` into the movie.
    pub fn pose(&self, movie: &CreationMovie, seconds: f32) -> Result<Vec<PosedMesh>> {
        let body = self.body.pose(Some(movie.body()), seconds, None)?;
        let mount = body
            .joint(HEAD_MOUNT)
            .ok_or(CreationMovieError::Model("body without a neck"))?;
        let head = self
            .head
            .pose(Some(&self.head_motion), seconds, Some(mount))?;
        Ok([(&self.body, &body), (&self.head, &head)]
            .into_iter()
            .flat_map(|(model, pose)| model.meshes.iter().map(move |mesh| model.skin(mesh, pose)))
            .collect())
    }
}

/// Two Hume female heads have a skin tone of their own.
fn body_variant(race: u8, head: u8) -> u8 {
    match (race, head) {
        (HUME_FEMALE, 5) => 3,
        (HUME_FEMALE, 6) => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creation_model::{HairGlow, SheenAxes};

    #[test]
    fn only_two_hume_female_heads_change_the_body() {
        let variants = |race| [0, 1, 2, 3, 4, 5, 6, 7].map(|head| body_variant(race, head));
        assert_eq!(variants(HUME_FEMALE), [1, 1, 1, 1, 1, 3, 2, 1]);
        assert_eq!(variants(1), [1; 8]);
    }

    #[test]
    fn every_installed_head_has_hair_with_a_highlight() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let glow = |race| {
            let actor = CreationActor::load(&root, race, 0).unwrap();
            for hair in 0..2 {
                let shines = actor.parts(hair).iter().filter_map(|p| p.shine).count();
                assert!(shines > 0, "race {race} hair {hair}");
            }
            let parts = actor.parts(0);
            let shine = parts.iter().find_map(|part| part.shine).unwrap();
            shine.glow == HairGlow::Diffuse
        };
        // Hume female, Mithra and Galka, as the reference drew them.
        let wanted = [false, true, false, false, false, false, true, true];
        assert_eq!([1, 2, 3, 4, 5, 6, 7, 8].map(glow), wanted);
    }

    #[test]
    fn every_installed_actor_reflects_on_its_skin_clothes_and_eyes() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        for race in 1..=8 {
            let actor = CreationActor::load(&root, race, 0).unwrap();
            let parts = actor.parts(0);
            let worn = |eyes: bool| {
                parts
                    .iter()
                    .filter_map(|part| part.sheen)
                    .filter(|sheen| (sheen.axes == SheenAxes::World) == eyes)
                    .count()
            };
            assert_eq!(worn(true), 2, "race {race} eyes");
            assert!(worn(false) >= 3, "race {race} skin and clothes");
            assert!(
                parts
                    .iter()
                    .all(|part| part.shine.is_none() || part.sheen.is_none()),
                "race {race}: hair has a highlight alone"
            );
        }
    }

    #[test]
    fn every_installed_actor_stands_on_the_ground_as_its_movie_starts() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        for race in 1..=8 {
            let movie = CreationMovie::load(&root, race).unwrap();
            for head in 0..HEAD_COUNT {
                let actor = CreationActor::load(&root, race, head).unwrap();
                let posed = actor.pose(&movie, 0.0).unwrap();
                assert_eq!(posed.len(), actor.parts(1).len());
                let heights = || {
                    posed
                        .iter()
                        .flat_map(|mesh| mesh.positions.iter().map(|p| p[1]))
                };
                let sole = heights().fold(f32::INFINITY, f32::min);
                let top = heights().fold(f32::NEG_INFINITY, f32::max);
                assert!(sole.abs() < 0.1, "race {race} head {head}: sole {sole}");
                assert!(
                    (0.5..3.0).contains(&top),
                    "race {race} head {head}: top {top}"
                );
                assert!(
                    actor.parts(0).iter().all(|part| part.texture.is_some()),
                    "race {race} head {head}"
                );
            }
        }
    }
}
