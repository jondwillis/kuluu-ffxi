const COMPRESS_RAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/compress.dat"));
const DECOMPRESS_RAW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/decompress.dat"));

// vendor/server/src/common/zlib.cpp populate_jump_table: entries above this are node pointers.
const DECOMPRESS_MAX_LEAF_BYTE: u32 = 0xFF;
// vendor/server/src/common/zlib.cpp zlib_compress: the code and bit-length tables are each
// indexed by a signed byte.
const COMPRESS_TABLE_MIN_ENTRIES: usize = 0x200;

#[derive(Debug, thiserror::Error)]
pub enum ZlibError {
    #[error("invalid magic byte: expected 0x01, got 0x{0:02x}")]
    BadMagic(u8),
    #[error("output buffer overflow ({0} bytes produced, max {1})")]
    OutputOverflow(usize, usize),
    #[error("input ran out before tree walk completed")]
    Truncated,
    #[error("malformed lookup table")]
    MalformedTable,
}

pub struct DecompressTable {
    nodes: Vec<u32>,
    root_idx: usize,
}

impl DecompressTable {
    pub fn new() -> Result<Self, ZlibError> {
        if !DECOMPRESS_RAW.len().is_multiple_of(4) || DECOMPRESS_RAW.is_empty() {
            return Err(ZlibError::MalformedTable);
        }
        let mut raw: Vec<u32> = DECOMPRESS_RAW
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();

        let base = raw[0].wrapping_sub(4);
        for v in raw.iter_mut() {
            if *v > DECOMPRESS_MAX_LEAF_BYTE {
                *v = (v.wrapping_sub(base)) / 4;
            }
        }

        let root_idx = raw[0] as usize;
        if root_idx + 4 > raw.len() {
            return Err(ZlibError::MalformedTable);
        }
        Ok(Self {
            nodes: raw,
            root_idx,
        })
    }

    pub fn decompress(&self, input: &[u8], bit_count: usize) -> Result<Vec<u8>, ZlibError> {
        if input.is_empty() {
            return Err(ZlibError::Truncated);
        }
        if input[0] != 1 {
            return Err(ZlibError::BadMagic(input[0]));
        }
        let data = &input[1..];
        // Every declared bit must be present; unused bits in the final byte are padding.
        if bit_count.div_ceil(8) > data.len() {
            return Err(ZlibError::Truncated);
        }
        let mut out: Vec<u8> = Vec::with_capacity(bit_count);
        let mut node = self.root_idx;
        for i in 0..bit_count {
            let byte_off = i / 8;
            let bit = ((data[byte_off] >> (i & 7)) & 1) as usize;

            node = self.nodes[node + bit] as usize;
            if node + 4 > self.nodes.len() {
                return Err(ZlibError::MalformedTable);
            }

            let left = self.nodes[node];
            let right = self.nodes[node + 1];
            if left == 0 && right == 0 {
                let data_byte = self.nodes[node + 3] as u8;
                out.push(data_byte);
                node = self.root_idx;
            }
        }
        // A declared stream that ends inside a code is a truncated symbol, not a prefix.
        if node != self.root_idx {
            return Err(ZlibError::Truncated);
        }
        Ok(out)
    }
}

pub struct CompressTable {
    raw: Vec<u32>,
}

impl CompressTable {
    pub fn new() -> Result<Self, ZlibError> {
        if !COMPRESS_RAW.len().is_multiple_of(4) || COMPRESS_RAW.is_empty() {
            return Err(ZlibError::MalformedTable);
        }
        let raw: Vec<u32> = COMPRESS_RAW
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        if raw.len() < COMPRESS_TABLE_MIN_ENTRIES {
            return Err(ZlibError::MalformedTable);
        }
        Ok(Self { raw })
    }

    pub fn compress(&self, input: &[u8]) -> Result<(usize, Vec<u8>), ZlibError> {
        let max_bits = input.len() * 32 + 8;
        let max_bytes = max_bits.div_ceil(8) + 1;
        let mut out = vec![0u8; max_bytes];
        let mut bit_pos: usize = 0;

        for &b in input {
            let signed = b as i8 as i32;
            let bit_count = self.raw[(signed + 0x180) as usize] as usize;
            let value = self.raw[(signed + 0x80) as usize];
            let v_bytes = value.to_le_bytes();
            for j in 0..bit_count {
                let bit = (v_bytes[j / 8] >> (j & 7)) & 1;
                let dst = bit_pos + j;
                let dst_byte = 1 + dst / 8;
                let dst_shift = dst & 7;
                out[dst_byte] = (out[dst_byte] & !(1 << dst_shift)) | (bit << dst_shift);
            }
            bit_pos += bit_count;
        }

        out[0] = 1;

        let total_bits = bit_pos + 8;
        let total_bytes = total_bits.div_ceil(8);
        out.truncate(total_bytes);
        Ok((total_bits, out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_compress_decompress() {
        let comp = CompressTable::new().unwrap();
        let dec = DecompressTable::new().unwrap();
        let inputs: &[&[u8]] = &[
            &[],
            &[0x00],
            &[0x01, 0x02, 0x03],
            b"hello world",
            &(0u8..=255).collect::<Vec<_>>(),
        ];
        for input in inputs {
            let (bits, encoded) = comp.compress(input).unwrap();

            let payload_bits = bits - 8;
            let out = dec.decompress(&encoded, payload_bits).unwrap();
            assert_eq!(&out, input, "roundtrip failed for {input:?}");
        }
    }

    #[test]
    fn declared_bits_without_data_are_truncated() {
        let dec = DecompressTable::new().unwrap();
        assert!(matches!(dec.decompress(&[1], 1), Err(ZlibError::Truncated)));
        assert!(matches!(
            dec.decompress(&[1, 0], 9),
            Err(ZlibError::Truncated)
        ));
    }

    #[test]
    fn shorter_buffers_never_return_a_prefix() {
        let comp = CompressTable::new().unwrap();
        let dec = DecompressTable::new().unwrap();
        let (bits, encoded) = comp.compress(b"hello world, truncated").unwrap();
        for len in 1..encoded.len() {
            assert!(
                matches!(
                    dec.decompress(&encoded[..len], bits - 8),
                    Err(ZlibError::Truncated)
                ),
                "buffer length {len} of {} was accepted",
                encoded.len()
            );
        }
    }

    #[test]
    fn stream_ending_inside_a_symbol_is_truncated() {
        let comp = CompressTable::new().unwrap();
        let dec = DecompressTable::new().unwrap();
        let (bits, encoded) = comp.compress(b"AB").unwrap();
        let (a_bits, _) = comp.compress(b"A").unwrap();
        let payload_bits = bits - 8;
        // Every cut that is not a symbol boundary must fail; boundaries decode whole symbols.
        for cut in 0..payload_bits {
            let result = dec.decompress(&encoded, cut);
            match cut {
                0 => assert_eq!(result.unwrap(), b""),
                c if c == a_bits - 8 => assert_eq!(result.unwrap(), b"A"),
                _ => assert!(
                    matches!(result, Err(ZlibError::Truncated)),
                    "cut {cut} accepted"
                ),
            }
        }
    }

    #[test]
    fn padding_after_declared_bits_is_ignored() {
        let comp = CompressTable::new().unwrap();
        let dec = DecompressTable::new().unwrap();
        let (bits, mut encoded) = comp.compress(b"pad").unwrap();
        if (bits - 8) % 8 != 0 {
            *encoded.last_mut().unwrap() |= 0xFF << ((bits - 8) % 8);
        }
        encoded.push(0xAA);
        assert_eq!(dec.decompress(&encoded, bits - 8).unwrap(), b"pad");
    }
}
