//! s2c 0x069 CHOCOBO_RACING: the race data a chocobo race scene reads.
//!
//! Layout: docs/chocobo-racing-0x069-research-20261201.md. The pinned client's
//! handler and vendor/server/src/map/packets/s2c/0x069_chocobo_racing.h agree.
//! Offsets are body offsets (packet offset less the 4-byte header).

use super::DecodeError;

const MODE: usize = 0;
const INDEX: usize = 1;
const LENGTH: usize = 2;
const DATA: usize = 4;

const MODE_PARAMS: u8 = 1;
const MODE_CHOCOBOS: u8 = 2;
const MODE_SECTIONS: u8 = 3;
const MODE_RESULT: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChocoboRacing<'a> {
    /// The two race parameter words. `Index` and `Length` are not used.
    Params([u8; 8]),
    Chocobos {
        index: u8,
        data: &'a [u8],
    },
    Sections {
        index: u8,
        data: &'a [u8],
    },
    Result {
        data: &'a [u8],
    },
    /// Mode 0 or 5 and above: every part of the race has arrived.
    Complete,
}

impl<'a> ChocoboRacing<'a> {
    pub fn decode(body: &'a [u8]) -> Result<Self, DecodeError> {
        let part = |len: usize| {
            body.get(DATA..DATA + len)
                .ok_or(DecodeError::Truncated(DATA + len, body.len()))
        };
        let Some(&mode) = body.get(MODE) else {
            return Err(DecodeError::Truncated(DATA, body.len()));
        };
        let records = || {
            let header = body
                .get(..DATA)
                .ok_or(DecodeError::Truncated(DATA, body.len()))?;
            Ok::<_, DecodeError>((header[INDEX], part(usize::from(header[LENGTH]))?))
        };
        Ok(match mode {
            MODE_PARAMS => {
                let mut params = [0; 8];
                params.copy_from_slice(part(8)?);
                Self::Params(params)
            }
            MODE_CHOCOBOS => {
                let (index, data) = records()?;
                Self::Chocobos { index, data }
            }
            MODE_SECTIONS => {
                let (index, data) = records()?;
                Self::Sections { index, data }
            }
            MODE_RESULT => Self::Result { data: records()?.1 },
            _ => Self::Complete,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full 196-byte body: mode, index, length, pad, then `data`.
    fn body(mode: u8, index: u8, data: &[u8]) -> Vec<u8> {
        let mut body = vec![0; 196];
        body[MODE] = mode;
        body[INDEX] = index;
        body[LENGTH] = data.len() as u8;
        body[DATA..DATA + data.len()].copy_from_slice(data);
        body
    }

    #[test]
    fn each_mode_takes_its_part_of_the_body() {
        let params = [8, 0, 0, 0, 0, 0, 0, 0x80];
        assert_eq!(
            ChocoboRacing::decode(&body(MODE_PARAMS, 0, &params)).unwrap(),
            ChocoboRacing::Params(params)
        );
        let record = [7; 12];
        assert_eq!(
            ChocoboRacing::decode(&body(MODE_CHOCOBOS, 2, &record)).unwrap(),
            ChocoboRacing::Chocobos {
                index: 2,
                data: &record
            }
        );
        let sections = [3; 192];
        assert_eq!(
            ChocoboRacing::decode(&body(MODE_SECTIONS, 16, &sections)).unwrap(),
            ChocoboRacing::Sections {
                index: 16,
                data: &sections
            }
        );
        assert_eq!(
            ChocoboRacing::decode(&body(MODE_RESULT, 0, &[0x21, 0x43, 0x65, 0x87])).unwrap(),
            ChocoboRacing::Result {
                data: &[0x21, 0x43, 0x65, 0x87]
            }
        );
        for mode in [0, 5, 0xFF] {
            let body = body(mode, 0, &[]);
            assert_eq!(
                ChocoboRacing::decode(&body).unwrap(),
                ChocoboRacing::Complete
            );
        }
    }

    #[test]
    fn a_short_body_is_an_error() {
        for short in [
            &[][..],
            &[MODE_PARAMS, 0, 8, 0, 1],
            &[MODE_CHOCOBOS, 0],
            &[MODE_SECTIONS, 0, 12, 0, 1, 2],
            &[MODE_RESULT, 0, 200, 0],
        ] {
            assert!(ChocoboRacing::decode(short).is_err(), "{short:?}");
        }
    }
}
