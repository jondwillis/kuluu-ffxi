//! Builds dictionary files with invented words, so tests hold no listed word.

use super::*;

const TRIE_AT: [usize; 2] = [0x5000, 0xa000];
const IMAGE_SIZE: usize = 0xf000;

fn put_half(image: &mut [u8], at: usize, value: u16) {
    image[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_word(image: &mut [u8], at: usize, value: u32) {
    image[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// Writes a trie of literal tails: one word for each first letter.
fn put_trie(image: &mut [u8], base: usize, words: &[&str]) {
    let (nodes, tails) = (0x10, 0x200);
    put_word(image, base, 0x400);
    put_word(image, base + 4, 0x500);
    put_word(image, base + 8, tails);
    put_word(image, base + 12, nodes);
    let pools = base + TRIE_POOLS;
    let mut tail = 0;
    for (index, word) in words.iter().enumerate() {
        let node = index + 1;
        let bytes = word.as_bytes();
        put_half(
            image,
            base + TRIE_BYTE_STARTS + 2 * bytes[0] as usize,
            node as u16,
        );
        let at = pools + nodes as usize + NODE_SIZE * node;
        image[at] = NODE_TAIL;
        put_word(image, at + 4, tail as u32);
        for &letter in &bytes[1..] {
            image[pools + tails as usize + tail] = letter.wrapping_neg();
            tail += 1;
        }
        tail += 1;
    }
}

/// An image with space and `-` as separators and ASCII case folding.
fn image(masked: &[&str], allowed: &[&str]) -> Vec<u8> {
    let mut image = vec![0u8; IMAGE_SIZE];
    for &separator in b" -" {
        image[SEPARATORS + (separator >> 3) as usize] |= 1 << (separator & 7);
    }
    for byte in 0..=255u8 {
        image[BYTE_FOLD + byte as usize] = byte.to_ascii_lowercase();
    }
    put_word(&mut image, MASKED_TRIE, TRIE_AT[0] as u32);
    put_word(&mut image, ALLOWED_TRIE, TRIE_AT[1] as u32);
    put_trie(&mut image, TRIE_AT[0], masked);
    put_trie(&mut image, TRIE_AT[1], allowed);
    image
}

fn encrypt(mut plain: Vec<u8>, key: u64) -> Vec<u8> {
    let length = plain.len();
    let sum = plain[..length - 8]
        .as_chunks::<8>()
        .0
        .iter()
        .fold(0u32, |sum, block| {
            sum.wrapping_add(u32::from(block[0]))
                .wrapping_add(u32::from(block[4]))
        });
    plain[length - 4..].copy_from_slice(&sum.to_le_bytes());
    let keys = round_keys(key);
    let mut out = Vec::with_capacity(length);
    for (block, bytes) in plain.as_chunks::<8>().0.iter().enumerate() {
        let round = keys[block & 31];
        let value = u64::from_le_bytes(*bytes).rotate_right(32);
        let stage = (value ^ round ^ tweak((block * 8) as u32)).wrapping_add(round);
        let mut chain = (block as u8) ^ 0x45;
        for byte in stage.to_le_bytes() {
            let cipher = byte.wrapping_sub(0xc0).wrapping_add(byte_sum(round)) ^ chain;
            chain = cipher;
            out.push(cipher);
        }
    }
    out
}

/// A dictionary file that lists `masked` words and exempts `allowed` ones.
pub fn dictionary_file(masked: &[&str], allowed: &[&str]) -> Vec<u8> {
    encrypt(image(masked, allowed), DICTIONARY_KEY)
}
