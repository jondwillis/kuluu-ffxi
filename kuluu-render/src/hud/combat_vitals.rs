//! Semantic battle-vitals data and explicit TP update arithmetic, independent of drawing and update cadence.

use bevy::prelude::Resource;

#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct CombatVitalsFrame(pub Option<CombatVitals>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatVitals {
    pub self_id: u32,
    pub zone_generation: u64,
    /// Informational engagement target; a target switch does not define a new panel instance.
    pub target_id: u32,
    pub hp: CombatResource,
    pub mp: CombatResource,
    pub tp: CombatTp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatResource {
    pub current: u32,
    pub percentage: u8,
}

impl CombatResource {
    pub fn text(self) -> String {
        format!("{:4}", self.current)
    }

    pub fn fraction(self) -> f32 {
        self.percentage as f32 * 0.01
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatTp(u16);

impl CombatTp {
    pub fn new(tp: u32) -> Self {
        Self(tp.min(3000) as u16)
    }

    pub fn value(self) -> u16 {
        self.0
    }

    pub fn text(self) -> String {
        format!("{:4}", self.0)
    }

    /// Returns base then overlay. The caller supplies alpha from its explicit pulse update owner.
    pub fn layers(self, pulse_alpha: u8) -> Vec<TpLayer> {
        let (base, overlay) = match self.0 {
            0..=999 => return vec![TpLayer::new(TpTier::Low, self.0, 128)],
            // At exactly a tier boundary the reference draws one steady full bar.
            1000 => return vec![TpLayer::new(TpTier::FullAt1000, 1000, 128)],
            2000 => return vec![TpLayer::new(TpTier::FullAt2000, 1000, 128)],
            1000..=1999 => (TpTier::Low, Some(TpTier::Middle)),
            2000..=2999 => (TpTier::Middle, Some(TpTier::High)),
            _ => (TpTier::High, None),
        };
        let mut layers = vec![TpLayer::new(base, 1000, pulse_alpha)];
        if let Some(tier) = overlay {
            layers.push(TpLayer::new(tier, self.0 % 1001, 128));
        }
        layers
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TpTier {
    Low,
    Middle,
    High,
    /// Steady full bar at exactly 1000 TP.
    FullAt1000,
    /// Steady full bar at exactly 2000 TP.
    FullAt2000,
}

impl TpTier {
    /// Packed ARGB modulation, before authored art and material blending.
    pub fn modulation(self) -> u32 {
        match self {
            Self::Low => 0x8000_60b0,
            Self::Middle => 0x8000_b060,
            Self::High => 0x8020_60d0,
            Self::FullAt1000 => 0x8000_f0f0,
            Self::FullAt2000 => 0x8020_f0f0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TpLayer {
    pub tier: TpTier,
    pub thousandths: u16,
    pub modulation_argb: u32,
}

impl TpLayer {
    fn new(tier: TpTier, thousandths: u16, alpha: u8) -> Self {
        Self {
            tier,
            thousandths,
            modulation_argb: (tier.modulation() & 0x00ff_ffff) | (u32::from(alpha) << 24),
        }
    }

    pub fn fraction(self) -> f32 {
        self.thousandths as f32 / 1000.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TpPulseDirection {
    Increasing,
    Decreasing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TpPulseState {
    pub phase: f32,
    pub direction: TpPulseDirection,
}

impl TpPulseState {
    pub fn alpha(self) -> u8 {
        let scaled = (f64::from(self.phase) * 127.0).trunc() as i32;
        (scaled.min(255) - 127) as u8
    }
}

/// Panel-local arithmetic only. No clock or Bevy system selects its update cadence.
/// A new instance starts below the TP threshold; its first crossing initializes the phase.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TpPulse {
    prior_tp: u16,
    state: Option<TpPulseState>,
}

impl TpPulse {
    pub fn state(&self) -> Option<TpPulseState> {
        self.state
    }

    /// Advances once per caller-selected update. Below-threshold updates retain the phase and direction.
    pub fn update(&mut self, tp: CombatTp) -> Option<TpPulseState> {
        if tp.0 >= 1000 {
            if self.prior_tp < 1000 {
                self.state = Some(TpPulseState {
                    phase: 1.0,
                    direction: TpPulseDirection::Increasing,
                });
            } else if let Some(state) = &mut self.state {
                let multiplier = match state.direction {
                    TpPulseDirection::Increasing => 1.25,
                    TpPulseDirection::Decreasing => 0.75,
                };
                // Compare before storing float32; each dyadic product is exact in float64.
                let product = f64::from(state.phase) * multiplier;
                state.direction = next_direction(state.direction, product);
                state.phase = product as f32;
            }
        }
        self.prior_tp = tp.0;
        self.state
    }
}

fn next_direction(direction: TpPulseDirection, product: f64) -> TpPulseDirection {
    match direction {
        TpPulseDirection::Increasing if product > 2.0 => TpPulseDirection::Decreasing,
        TpPulseDirection::Decreasing if product < 1.0 => TpPulseDirection::Increasing,
        _ => direction,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_resources_use_supplied_percentages_without_estimating_maxima() {
        for (value, percentage, text, fraction) in [
            (34, 100, "  34", 1.0),
            (25, 73, "  25", 0.73),
            (12, 40, "  12", 0.4),
            (0, 0, "   0", 0.0),
            (0, 73, "   0", 0.73),
        ] {
            let resource = CombatResource {
                current: value,
                percentage,
            };
            assert_eq!(resource.text(), text);
            assert!((resource.fraction() - fraction).abs() < 0.000001);
        }
    }

    #[test]
    fn tp_layers_preserve_every_recorded_boundary_and_packed_tint() {
        use TpTier::{FullAt1000, FullAt2000, High, Low, Middle};
        let cases = [
            (0, 0, vec![(Low, 0)]),
            (390, 390, vec![(Low, 390)]),
            (999, 999, vec![(Low, 999)]),
            (1000, 1000, vec![(FullAt1000, 1000)]),
            (1001, 1001, vec![(Low, 1000), (Middle, 0)]),
            (1999, 1999, vec![(Low, 1000), (Middle, 998)]),
            (2000, 2000, vec![(FullAt2000, 1000)]),
            (2001, 2001, vec![(Middle, 1000), (High, 1000)]),
            (2002, 2002, vec![(Middle, 1000), (High, 0)]),
            (2999, 2999, vec![(Middle, 1000), (High, 997)]),
            (3000, 3000, vec![(High, 1000)]),
            (3100, 3000, vec![(High, 1000)]),
        ];
        assert_eq!(Low.modulation(), 0x8000_60b0);
        assert_eq!(Middle.modulation(), 0x8000_b060);
        assert_eq!(High.modulation(), 0x8020_60d0);
        for (input, capped, expected) in cases {
            let tp = CombatTp::new(input);
            assert_eq!(tp.value(), capped);
            assert_eq!(tp.text(), format!("{capped:4}"));
            let layers = tp.layers(227);
            assert_eq!(layers.len(), expected.len());
            for (index, (layer, (tier, thousandths))) in layers.iter().zip(expected).enumerate() {
                assert_eq!((layer.tier, layer.thousandths), (tier, thousandths));
                let alpha = if capped >= 1000 && index == 0 && !matches!(capped, 1000 | 2000) {
                    227
                } else {
                    128
                };
                assert_eq!(
                    layer.modulation_argb,
                    (tier.modulation() & 0x00ff_ffff) | (alpha << 24)
                );
                assert!((layer.fraction() - thousandths as f32 / 1000.0).abs() < 0.000001);
            }
        }
        assert_eq!(CombatTp::new(u32::MAX).value(), 3000);
        assert_eq!(CombatTp::new(0).text(), "   0");
        assert_eq!(CombatTp::new(390).text(), " 390");
    }

    #[test]
    fn pulse_matches_every_derived_phase_direction_and_wrapped_alpha() {
        use TpPulseDirection::{Decreasing, Increasing};
        let expected = [
            (1.0, Increasing, 0),
            (1.25, Increasing, 31),
            (1.5625, Increasing, 71),
            (1.953125, Increasing, 121),
            (2.44140625, Decreasing, 128),
            (1.8310546875, Decreasing, 105),
            (1.373291015625, Decreasing, 47),
            (1.02996826171875, Decreasing, 3),
            (0.7724761962890625, Increasing, 227),
        ];
        let mut pulse = TpPulse::default();
        assert_eq!(pulse.update(CombatTp::new(390)), None);
        for (phase, direction, alpha) in expected {
            let state = pulse.update(CombatTp::new(1000)).unwrap();
            assert_eq!(state.phase, phase as f32);
            assert_eq!(state.direction, direction);
            assert_eq!(state.alpha(), alpha);
        }
    }

    #[test]
    fn pulse_preserves_tier_continuity_but_reinitializes_after_a_low_crossing() {
        let mut pulse = TpPulse::default();
        assert_eq!(pulse.update(CombatTp::new(2000)).unwrap().phase, 1.0);
        assert_eq!(pulse.update(CombatTp::new(3000)).unwrap().phase, 1.25);
        assert_eq!(pulse.update(CombatTp::new(1999)).unwrap().phase, 1.5625);
        let retained = pulse.state();
        assert_eq!(pulse.update(CombatTp::new(999)), retained);
        assert_eq!(pulse.update(CombatTp::new(0)), retained);
        let entry = pulse.update(CombatTp::new(1001)).unwrap();
        assert_eq!(entry.phase, 1.0);
        assert_eq!(entry.direction, TpPulseDirection::Increasing);
        assert_eq!(entry.alpha(), 0);
    }

    #[test]
    fn pulse_uses_strict_turnarounds_and_extra_precision_before_float32_rounding() {
        use TpPulseDirection::{Decreasing, Increasing};
        assert_eq!(next_direction(Increasing, 2.0), Increasing);
        assert_eq!(next_direction(Decreasing, 1.0), Decreasing);
        assert_eq!(next_direction(Increasing, 2.01), Decreasing);
        assert_eq!(next_direction(Decreasing, 0.99), Increasing);
        let mut pulse = TpPulse {
            prior_tp: 1000,
            state: Some(TpPulseState {
                phase: 1.6,
                direction: Increasing,
            }),
        };
        let state = pulse.update(CombatTp::new(1000)).unwrap();
        assert_eq!(state.phase, 2.0);
        assert_eq!(state.direction, Decreasing);
        assert_eq!(
            TpPulseState {
                phase: 1.2519685,
                direction: Increasing
            }
            .alpha(),
            31
        );
    }
}
