//! The body size that a model's own routine sets
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use super::ActorSubject;

/// The size of `subject` when its model's `init` set one. The event size writes the same value
/// later, so it wins. A ridden mount keeps the size that its rider gives it.
pub(super) fn sized_by_routine(subject: &ActorSubject, size: Option<f32>) -> Option<f32> {
    match subject {
        ActorSubject::Npc {
            scale_percent: None,
            ..
        }
        | ActorSubject::InitializedNpc {
            scale_percent: None,
            ..
        } => size,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_size_wins_over_the_size_of_the_init_routine() {
        let npc = |scale_percent| ActorSubject::Npc {
            file_id: 1771,
            graph_size: 0,
            scale_percent,
        };
        assert_eq!(sized_by_routine(&npc(None), Some(1.25)), Some(1.25));
        assert_eq!(sized_by_routine(&npc(Some(60)), Some(1.25)), None);
        assert_eq!(sized_by_routine(&npc(None), None), None);
    }
}
