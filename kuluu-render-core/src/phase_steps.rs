//! Range splitting shared by the byte-space UI and particle phase renderers.

#[derive(Debug, PartialEq, Eq)]
pub enum PhaseStep {
    Ordinary(std::ops::Range<usize>),
    /// Adjacent byte-space items share one scratch round trip.
    ByteSpace(std::ops::Range<usize>),
}

/// Splits `count` sorted phase items into ordered runs. `markers` lists the byte-space
/// item indices in ascending order; byte_space_particles.rs shares this split.
pub fn phase_steps(count: usize, markers: impl Iterator<Item = usize>) -> Vec<PhaseStep> {
    let mut start = 0;
    let mut steps = Vec::new();
    for index in markers {
        if let Some(PhaseStep::ByteSpace(run)) = steps.last_mut() {
            if run.end == index {
                run.end = index + 1;
                start = index + 1;
                continue;
            }
        }
        if start < index {
            steps.push(PhaseStep::Ordinary(start..index));
        }
        steps.push(PhaseStep::ByteSpace(index..index + 1));
        start = index + 1;
    }
    if start < count {
        steps.push(PhaseStep::Ordinary(start..count));
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_boundaries_preserve_prefix_middle_suffix_and_adjacent_draw_order() {
        assert_eq!(
            phase_steps(5, [1, 3].into_iter()),
            vec![
                PhaseStep::Ordinary(0..1),
                PhaseStep::ByteSpace(1..2),
                PhaseStep::Ordinary(2..3),
                PhaseStep::ByteSpace(3..4),
                PhaseStep::Ordinary(4..5),
            ]
        );
        assert_eq!(
            phase_steps(3, [0, 1, 2].into_iter()),
            vec![PhaseStep::ByteSpace(0..3)]
        );
        assert_eq!(
            phase_steps(6, [0, 1, 3, 4].into_iter()),
            vec![
                PhaseStep::ByteSpace(0..2),
                PhaseStep::Ordinary(2..3),
                PhaseStep::ByteSpace(3..5),
                PhaseStep::Ordinary(5..6),
            ]
        );
        assert_eq!(
            phase_steps(3, [].into_iter()),
            vec![PhaseStep::Ordinary(0..3)]
        );
        assert!(phase_steps(0, [].into_iter()).is_empty());
    }
}
