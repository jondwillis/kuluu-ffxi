//! The resource that a generator command without a resource name takes
//! (docs/charts/effects-stages-and-commands-ignored.md, "A command without a name").

use std::collections::HashMap;
use std::sync::Arc;

use ffxi_dat::particle_gen::KeyFrameTrack;

/// The name field of a command that leaves the choice to the resource search.
pub const NO_NAME: [u8; 4] = [0; 4];

/// The first resource of one kind in file order, for each directory and for the whole file.
#[derive(Debug, Clone)]
pub struct First<T> {
    by_dir: HashMap<[u8; 4], T>,
    in_file: Option<T>,
}

impl<T> Default for First<T> {
    fn default() -> Self {
        First {
            by_dir: HashMap::new(),
            in_file: None,
        }
    }
}

impl<T: Clone> First<T> {
    /// Notes the next resource of the file, in directory `dir`.
    pub fn note(&mut self, dir: [u8; 4], resource: &T) {
        self.by_dir.entry(dir).or_insert_with(|| resource.clone());
        self.in_file.get_or_insert_with(|| resource.clone());
    }

    /// The first resource of `dir`. A directory without one takes the first of the file, where
    /// the reference searches each enclosing directory in turn.
    pub fn get(&self, dir: [u8; 4]) -> Option<&T> {
        self.by_dir.get(&dir).or(self.in_file.as_ref())
    }

    fn extend_missing_from(&mut self, lower: &Self) {
        for (dir, resource) in &lower.by_dir {
            self.by_dir.entry(*dir).or_insert_with(|| resource.clone());
        }
        if self.in_file.is_none() {
            self.in_file.clone_from(&lower.in_file);
        }
    }
}

/// The resources that commands without a name take.
#[derive(Debug, Clone, Default)]
pub struct UnnamedResources {
    pub keyframes: First<KeyFrameTrack>,
    pub point_sets: First<Arc<[[f32; 3]]>>,
}

impl UnnamedResources {
    pub(super) fn extend_missing_from(&mut self, lower: &Self) {
        self.keyframes.extend_missing_from(&lower.keyframes);
        self.point_sets.extend_missing_from(&lower.point_sets);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_resource_of_the_directory_wins_then_that_of_the_file() {
        let mut first = First::default();
        for (dir, value) in [(b"aaaa", 1), (b"bbbb", 2), (b"bbbb", 3)] {
            first.note(*dir, &value);
        }
        let of = |first: &First<i32>, dir: &[u8; 4]| first.get(*dir).copied();
        assert_eq!(of(&first, b"bbbb"), Some(2));
        assert_eq!(of(&first, b"cccc"), Some(1));
        assert_eq!(of(&First::default(), b"aaaa"), None);

        let mut upper = First::default();
        upper.note(*b"bbbb", &4);
        upper.extend_missing_from(&first);
        assert_eq!(of(&upper, b"bbbb"), Some(4));
        assert_eq!(of(&upper, b"aaaa"), Some(1));
        assert_eq!(of(&upper, b"cccc"), Some(4));
    }
}
