//! The routine tree of an effect DAT. The tree lives in `kuluu_render_gfx::action_assets`, and
//! `kuluu_render_actors::routine_timeline::ActiveScheduler::from_tree` runs one of its routines.

pub use kuluu_render_gfx::action_assets::routine_tree::RoutineTree;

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
