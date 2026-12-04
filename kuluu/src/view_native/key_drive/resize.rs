//! Decoder for the key-drive `resize` request.

use bevy::prelude::UVec2;

/// Bound accidental render allocations.
const MAX_LOGICAL_SIZE: u64 = 4096;

/// Decode a whole driver line holding only `{"resize":[w,h]}`, each side `1..=4096`.
/// Resize cannot share a line with another operation.
pub(super) fn parse(line: &serde_json::Value) -> Option<UVec2> {
    let object = line.as_object()?;
    let [width, height] = object.get("resize")?.as_array()?.as_slice() else {
        return None;
    };
    if object.len() != 1 {
        return None;
    }
    let (width, height) = (width.as_u64()?, height.as_u64()?);
    let range = 1..=MAX_LOGICAL_SIZE;
    (range.contains(&width) && range.contains(&height))
        .then(|| UVec2::new(width as u32, height as u32))
}
