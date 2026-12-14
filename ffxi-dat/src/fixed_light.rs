//! The kind 0x5E model chunk (`ChunkKind::Blur`, named `effe` on Monoceros and `carv` on an
//! avatar model).
//!
//! Identified binary (the FFXiMain build behind reference pin 4cb22de1), recorded in
//! docs/actor-fixed-ambient-0x5e-implement-f3aa-w4-20261214.json: an actor whose model carries
//! this chunk draws with a fixed grey ambient instead of the area ambient. Bit 0x02 of payload
//! byte 0 keeps the actor's directional and point lights; without it they are switched off.
//! The rest of the payload has no known reader on the draw path and is not parsed.

/// The ambient that replaces the area entity ambient, per channel (0x70 of 0xFF).
pub const FIXED_AMBIENT: f32 = 112.0 / 255.0;

const KEEPS_LIGHTS: u8 = 0x02;

/// The lighting rule of a model that carries a kind 0x5E chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedLight {
    /// Whether the actor's directional and point lights stay on beside the fixed ambient.
    pub keeps_lights: bool,
}

impl FixedLight {
    /// Reads the flag byte of a kind 0x5E chunk payload. `None` for an empty payload.
    pub fn parse(payload: &[u8]) -> Option<Self> {
        let flags = *payload.first()?;
        Some(Self {
            keeps_lights: flags & KEEPS_LIGHTS != 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_0x02_of_byte_0_keeps_the_lights() {
        assert_eq!(
            FixedLight::parse(&[0x0b, 0x05]),
            Some(FixedLight { keeps_lights: true })
        );
        assert_eq!(
            FixedLight::parse(&[0x09, 0x04]),
            Some(FixedLight {
                keeps_lights: false
            })
        );
        assert_eq!(FixedLight::parse(&[]), None);
    }
}
