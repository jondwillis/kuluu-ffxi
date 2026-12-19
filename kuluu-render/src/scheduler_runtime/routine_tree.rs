//! Runs a routine of a [`RoutineTree`]. The tree itself lives in `crate::action_assets`.

pub use crate::action_assets::routine_tree::RoutineTree;

use super::{ActiveScheduler, RoutineLookup};

impl RoutineTree {
    /// The routine named `name`, resolved from `from` and flattened to run. Its sub-routine
    /// calls resolve the same way from the routine's own directory.
    pub fn active(&self, from: &[[u8; 4]], name: &[u8; 4]) -> Option<ActiveScheduler> {
        let scope = self.scope(from, name)?;
        ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&scope), name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::scheduler::Scheduler;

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
