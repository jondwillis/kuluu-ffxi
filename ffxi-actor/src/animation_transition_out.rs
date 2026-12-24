use crate::animation::SkeletonAnimationCoordinator;
use ffxi_dat::datid::DatId;

impl SkeletonAnimationCoordinator {
    /// Sets the blend that replaces the live layers of clip `id` when their successor gives no
    /// blend of its own.
    pub fn set_transition_out(&mut self, id: DatId, frames: f32) {
        if !frames.is_finite() || frames < 0.0 {
            return;
        }
        for animator in self.animations.iter_mut().flatten() {
            let live = animator
                .current_animation
                .iter_mut()
                .chain(animator.transition.iter_mut().map(|t| &mut t.next));
            for context in live.filter(|c| c.animation.id.parameterized_match(&id)) {
                context
                    .transition_params
                    .get_or_insert_with(Default::default)
                    .transition_out_time = frames;
            }
        }
    }
}
