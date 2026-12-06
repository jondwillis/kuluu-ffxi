//! The routines of one resource directory tree, resolved by name nearest-first.
//!
//! A zone door directory nests its routines: a street lamp's `_l00` holds `ligh/evst` and
//! `lt08/lton`. FFXiMain.dll 30261102_0 resolves such a name by searching the starting
//! directory's subtree first, then each enclosing directory's subtree in turn (VA 0x10072290,
//! docs/door-type-lamp-light-routines-static-research-20261205.md).

use std::cmp::Reverse;

use ffxi_dat::chunk::ChunkNode;
use ffxi_dat::kind::ChunkKind;
use ffxi_dat::scheduler::{RoutineActivation, Scheduler};

use super::{ActiveScheduler, RoutineLookup};

/// Every routine of a directory tree, each with the directory path it was read from.
#[derive(Debug, Clone, Default)]
pub struct RoutineTree {
    routines: Vec<TreeRoutine>,
}

#[derive(Debug, Clone)]
struct TreeRoutine {
    /// Directory names from the tree root down to the directory that holds the routine.
    dir: Vec<[u8; 4]>,
    scheduler: Scheduler,
    activation: RoutineActivation,
}

impl RoutineTree {
    /// Every routine under the directory `root`, in file order.
    pub fn from_dir(root: &ChunkNode<'_>) -> Self {
        fn walk(node: &ChunkNode<'_>, dir: &mut Vec<[u8; 4]>, out: &mut Vec<TreeRoutine>) {
            dir.push(node.chunk.name);
            for child in &node.children {
                match ChunkKind::from_u8(child.chunk.kind) {
                    Some(ChunkKind::Rmp) => walk(child, dir, out),
                    Some(ChunkKind::Scheduler) => {
                        if let Ok(scheduler) = Scheduler::parse_in_dir(
                            node.chunk.name,
                            child.chunk.name,
                            child.chunk.data,
                        ) {
                            out.push(TreeRoutine {
                                dir: dir.clone(),
                                scheduler,
                                activation: RoutineActivation::parse(child.chunk.data),
                            });
                        }
                    }
                    _ => {}
                }
            }
            dir.pop();
        }
        let mut routines = Vec::new();
        walk(root, &mut Vec::new(), &mut routines);
        Self { routines }
    }

    /// Adds `scheduler` as held by the directory path `dir`, root first. It neither loops nor
    /// auto-starts.
    pub fn push(&mut self, dir: Vec<[u8; 4]>, scheduler: Scheduler) {
        self.routines.push(TreeRoutine {
            dir,
            scheduler,
            activation: RoutineActivation::default(),
        });
    }

    /// The directory path and name of each routine that starts when its DAT loads
    /// ([`RoutineActivation::auto_starts`]), in file order.
    pub fn auto_starts(&self) -> impl Iterator<Item = (&[[u8; 4]], [u8; 4])> {
        self.routines
            .iter()
            .filter(|r| r.activation.auto_starts())
            .map(|r| (r.dir.as_slice(), r.scheduler.name))
    }

    pub fn is_empty(&self) -> bool {
        self.routines.is_empty()
    }

    /// The directory path a stage authored in `local_dir` searches from. A directory that holds
    /// the routine named `routine` wins over another directory with the same name.
    pub fn dir_of(&self, routine: &[u8; 4], local_dir: [u8; 4]) -> Option<&[[u8; 4]]> {
        let in_local = |r: &&TreeRoutine| r.dir.last() == Some(&local_dir);
        self.routines
            .iter()
            .filter(in_local)
            .find(|r| r.scheduler.name == *routine)
            .or_else(|| self.routines.iter().find(in_local))
            .map(|r| r.dir.as_slice())
    }

    /// The routines in the order a search from `from` meets them: the deepest enclosing
    /// directory's subtree first, and inside one subtree the shallower routine first. Ties
    /// keep file order.
    fn search_order(&self, from: &[[u8; 4]]) -> Vec<&TreeRoutine> {
        let mut order: Vec<&TreeRoutine> = self.routines.iter().collect();
        order.sort_by_key(|r| {
            let shared = r.dir.iter().zip(from).take_while(|(a, b)| a == b).count();
            (Reverse(shared), r.dir.len())
        });
        order
    }

    fn find(&self, from: &[[u8; 4]], name: &[u8; 4]) -> Option<&TreeRoutine> {
        self.search_order(from)
            .into_iter()
            .find(|r| r.scheduler.name == *name)
    }

    /// The routine named `name` as a search from the directory path `from` finds it.
    pub fn resolve(&self, from: &[[u8; 4]], name: &[u8; 4]) -> Option<&Scheduler> {
        self.find(from, name).map(|r| &r.scheduler)
    }

    /// The routine named `name`, resolved from `from` and flattened to run. Its sub-routine
    /// calls resolve the same way from the routine's own directory.
    pub fn active(&self, from: &[[u8; 4]], name: &[u8; 4]) -> Option<ActiveScheduler> {
        let found = self.find(from, name)?;
        let scope: Vec<Scheduler> = self
            .search_order(&found.dir)
            .into_iter()
            .map(|r| r.scheduler.clone())
            .collect();
        ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&scope), name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routine(name: &[u8; 4]) -> Scheduler {
        Scheduler {
            name: *name,
            stages: Vec::new(),
        }
    }

    // The street lamp layout of zone DAT 345: the routine started from `ligh` lives in the
    // sibling directory `lt08`.
    fn lamp() -> RoutineTree {
        let mut tree = RoutineTree::default();
        tree.push(vec![*b"_l00", *b"lt08"], routine(b"lton"));
        tree.push(vec![*b"_l00", *b"ligh"], routine(b"evst"));
        tree.push(vec![*b"_l00", *b"ligh"], routine(b"eved"));
        tree
    }

    #[test]
    fn a_name_resolves_through_the_enclosing_directory() {
        let tree = lamp();
        let from = tree.dir_of(b"evst", *b"ligh").unwrap().to_vec();
        assert_eq!(from, vec![*b"_l00", *b"ligh"]);
        assert!(tree.resolve(&from, b"lton").is_some());
        assert!(
            tree.resolve(&[*b"_l00"], b"evst").is_some(),
            "nested ligh/evst is found"
        );
        assert!(tree.resolve(&from, b"none").is_none());
    }

    #[test]
    fn the_nearest_copy_of_a_name_wins() {
        let mut tree = RoutineTree::default();
        let deep = |frame| Scheduler {
            name: *b"lton",
            stages: vec![super::super::tests::stage(
                frame,
                ffxi_dat::scheduler::StageKind::Particle,
                0x02,
                *b"RR09",
            )],
        };
        tree.push(vec![*b"root", *b"far_", *b"down"], deep(1));
        tree.push(vec![*b"root", *b"near"], deep(2));
        tree.push(vec![*b"root", *b"from", *b"kid_"], deep(3));
        let from = [*b"root", *b"from"];
        assert_eq!(tree.resolve(&from, b"lton").unwrap().stages[0].frame, 3);
        let wide = [*b"root", *b"else"];
        assert_eq!(
            tree.resolve(&wide, b"lton").unwrap().stages[0].frame,
            2,
            "outside the start subtree the shallower copy is nearer"
        );
    }
}
