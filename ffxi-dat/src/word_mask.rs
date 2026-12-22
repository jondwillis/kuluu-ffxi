//! The PlayOnline profanity dictionary (`vulgar2.dic`) and the word mask it
//! drives, read from the install at run time. No word of the list is in Kuluu.
//!
//! The file is encrypted in 8-byte blocks with a fixed key; the last four bytes
//! of the plain image are a checksum. The image holds a separator bitmap, a
//! case-folding table and two tries: the masked words and the allowed words
//! that are exempt (format as `scripts/reference-patches/idle-activity-dic-mask.patch`
//! uses it; observed masking in docs/chat-language-filter-gate-observations-20261203-w51.json).

use std::path::{Path, PathBuf};

/// The dictionary's place beside the game folder in an install.
const DICTIONARY_PATH: &str = "PlayOnlineViewer/data/dic/vulgar2.dic";

/// The key the client decrypts the dictionary with.
const DICTIONARY_KEY: u64 = 1;

const SEPARATORS: usize = 0x10;
const PAIR_SEPARATOR_TRAILS: usize = 0x30;
const LEAD_CLASSES: usize = 0x50;
const TRAIL_CLASSES: usize = 0x150;
const PAIR_FOLD: usize = 0x250;
const BYTE_FOLD: usize = 0x4930;
const MASKED_TRIE: usize = 0x4a30;
const ALLOWED_TRIE: usize = 0x4a34;
const HEADER_END: usize = 0x4a38;
/// Trail classes per lead class in the two-byte tables.
const PAIR_STRIDE: usize = 48;

const TRIE_PAIR_STARTS: usize = 0x14;
const TRIE_BYTE_STARTS: usize = 0x46f4;
const TRIE_POOLS: usize = 0x48f4;
const NODE_SIZE: usize = 8;
const NODE_BRANCH: u8 = 1;
const NODE_TAIL: u8 = 2;
/// Longest literal tail a node may hold.
const TAIL_CAP: usize = 0xff;

const MASK_SINGLE: char = '?';
const MASK_PAIR: char = '○';

#[derive(Debug, thiserror::Error)]
pub enum WordMaskError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the dictionary is {0} bytes, too short or not a whole number of blocks")]
    Size(usize),
    #[error("the dictionary checksum does not match")]
    Checksum,
}

/// The dictionary's path for the game folder `game_root`.
pub fn dictionary_path(game_root: &Path) -> Option<PathBuf> {
    Some(game_root.parent()?.join(DICTIONARY_PATH))
}

pub struct WordMask {
    image: Vec<u8>,
}

impl std::fmt::Debug for WordMask {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WordMask")
            .field("bytes", &self.image.len())
            .finish()
    }
}

#[derive(Clone, Copy)]
struct Trie {
    base: usize,
    links: usize,
    keys: usize,
    tails: usize,
    nodes: usize,
    folds_pairs: bool,
}

impl WordMask {
    /// Loads the dictionary that belongs to the game folder `game_root`.
    pub fn load(game_root: &Path) -> Result<Self, WordMaskError> {
        let path = dictionary_path(game_root).unwrap_or_else(|| PathBuf::from(DICTIONARY_PATH));
        let file = std::fs::read(&path).map_err(|source| WordMaskError::Read { path, source })?;
        Self::from_encrypted(&file)
    }

    pub fn from_encrypted(file: &[u8]) -> Result<Self, WordMaskError> {
        if file.len() < HEADER_END + 8 || !file.len().is_multiple_of(8) {
            return Err(WordMaskError::Size(file.len()));
        }
        let image = decrypt(file, DICTIONARY_KEY).ok_or(WordMaskError::Checksum)?;
        Ok(Self { image })
    }

    /// `text` with every listed word masked, one mask character for each masked
    /// character. `None` when nothing matched.
    pub fn mask(&self, text: &str) -> Option<String> {
        let mut bytes = Vec::with_capacity(text.len());
        let mut starts = Vec::with_capacity(text.len());
        for character in text.chars() {
            starts.push(bytes.len());
            encode_shift_jis(character, &mut bytes);
        }
        starts.push(bytes.len());
        let masked = self.masked_ranges(&bytes);
        if masked.is_empty() {
            return None;
        }
        Some(
            text.chars()
                .enumerate()
                .map(|(index, character)| {
                    let (start, end) = (starts[index], starts[index + 1]);
                    let hit = masked.iter().any(|&(from, to)| start >= from && start < to)
                        && self.separator(&bytes, start) == 0;
                    match (hit, end - start) {
                        (false, _) => character,
                        (true, 1) => MASK_SINGLE,
                        (true, _) => MASK_PAIR,
                    }
                })
                .collect(),
        )
    }

    /// The byte ranges of the listed words. An allowed word at a position
    /// exempts it.
    fn masked_ranges(&self, text: &[u8]) -> Vec<(usize, usize)> {
        let masked = self.trie(MASKED_TRIE);
        let allowed = self.trie(ALLOWED_TRIE);
        let mut ranges = Vec::new();
        let mut at = 0;
        while at < text.len() {
            let separator = self.separator(text, at);
            if separator > 0 {
                at += separator;
            } else if let Some(end) = self.word_end(&allowed, text, at) {
                at = end;
            } else if let Some(end) = self.word_end(&masked, text, at) {
                ranges.push((at, end));
                at = end;
            } else {
                at += if self.is_pair(text, at) { 2 } else { 1 };
            }
        }
        ranges
    }

    /// The end of the word of `trie` that starts at `at`. Separators inside the
    /// text do not break a word.
    fn word_end(&self, trie: &Trie, text: &[u8], at: usize) -> Option<usize> {
        let first = self.fold(trie, text, at);
        let start = if self.is_pair(text, at) {
            let [lead, trail] = [(first & 0xff) as usize, ((first >> 8) & 0xff) as usize];
            let class = self.byte(LEAD_CLASSES + lead) as usize
                + PAIR_STRIDE * self.byte(TRAIL_CLASSES + trail) as usize;
            self.half(trie.base + TRIE_PAIR_STARTS + 2 * class)
        } else if first < 0x100 {
            self.half(trie.base + TRIE_BYTE_STARTS + 2 * first as usize)
        } else {
            0
        };
        if start == 0 {
            return None;
        }
        let mut at = at + if first < 0x100 { 1 } else { 2 };
        let mut node = trie.nodes + NODE_SIZE * start as usize;
        // Every step consumes text or ends, so a looping dictionary still stops.
        for _ in 0..=text.len() {
            let kind = self.byte(node);
            let link = self.half(node + 2) as usize;
            let pool = self.word(node + 4) as usize;
            let next = match kind {
                NODE_BRANCH => {
                    at = self.skip_separators(text, at)?;
                    let code = self.fold(trie, text, at);
                    at += if code < 0x100 { 1 } else { 2 };
                    let count = self.byte(node + 1) as usize;
                    let index = self.find_key(trie.keys + 2 * pool, count, code as u16)?;
                    if link == 0 {
                        0
                    } else {
                        self.half(trie.links + 2 * (link + index))
                    }
                }
                NODE_TAIL => {
                    at = self.match_tail(trie, trie.tails + pool, text, at)?;
                    if link == 0 {
                        0
                    } else {
                        self.half(trie.links + 2 * link)
                    }
                }
                _ => return None,
            };
            if next == 0 {
                return Some(at.min(text.len()));
            }
            node = trie.nodes + NODE_SIZE * next as usize;
        }
        None
    }

    fn match_tail(&self, trie: &Trie, tail: usize, text: &[u8], mut at: usize) -> Option<usize> {
        let word: Vec<u8> = (0..TAIL_CAP)
            .map(|index| self.byte(tail + index))
            .take_while(|&stored| stored != 0)
            .map(u8::wrapping_neg)
            .collect();
        if word.len() >= TAIL_CAP {
            return None;
        }
        let mut letter = 0;
        while letter < word.len() {
            at = self.skip_separators(text, at)?;
            if self.fold(trie, &word, letter) != self.fold(trie, text, at) {
                return None;
            }
            letter += if self.is_pair(&word, letter) { 2 } else { 1 };
            at += if self.is_pair(text, at) { 2 } else { 1 };
        }
        Some(at)
    }

    /// The position of the next character of a word, or `None` past the end.
    fn skip_separators(&self, text: &[u8], mut at: usize) -> Option<usize> {
        loop {
            if at >= text.len() {
                return None;
            }
            match self.separator(text, at) {
                0 => return Some(at),
                length => at += length,
            }
        }
    }

    /// The index of `key` among the `count` sorted, negated keys at `offset`.
    fn find_key(&self, offset: usize, count: usize, key: u16) -> Option<usize> {
        let at = |index: usize| self.half(offset + 2 * index).wrapping_neg();
        let (mut low, mut high) = (0, count.checked_sub(1)?);
        while low < high {
            let middle = (low + high) / 2;
            if at(middle) < key {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        (at(low) == key).then_some(low)
    }

    fn trie(&self, header: usize) -> Trie {
        let base = self.word(header) as usize;
        let pools = base + TRIE_POOLS;
        Trie {
            base,
            links: pools + self.word(base) as usize,
            keys: pools + self.word(base + 4) as usize,
            tails: pools + self.word(base + 8) as usize,
            nodes: pools + self.word(base + 12) as usize,
            folds_pairs: self.word(base + 16) != 0,
        }
    }

    fn is_pair(&self, text: &[u8], at: usize) -> bool {
        let (Some(&lead), Some(&trail)) = (text.get(at), text.get(at + 1)) else {
            return false;
        };
        self.byte(LEAD_CLASSES + lead as usize) != 0
            && self.byte(TRAIL_CLASSES + trail as usize) != 0
    }

    /// The length of the separator at `at`: 0 for none.
    fn separator(&self, text: &[u8], at: usize) -> usize {
        let bit =
            |table: usize, byte: u8| self.byte(table + (byte >> 3) as usize) >> (byte & 7) & 1;
        let Some(&lead) = text.get(at) else { return 0 };
        if self.is_pair(text, at) {
            let both = bit(PAIR_SEPARATOR_TRAILS, text[at + 1]) & bit(SEPARATORS, lead);
            2 * both as usize
        } else {
            bit(SEPARATORS, lead) as usize
        }
    }

    /// The code the character at `at` matches under.
    fn fold(&self, trie: &Trie, text: &[u8], at: usize) -> u32 {
        let lead = text.get(at).copied().unwrap_or(0);
        if !self.is_pair(text, at) {
            return u32::from(self.byte(BYTE_FOLD + lead as usize));
        }
        let trail = text[at + 1];
        if !trie.folds_pairs {
            return u32::from(u16::from_le_bytes([lead, trail]));
        }
        let class = self.byte(LEAD_CLASSES + lead as usize) as usize
            + PAIR_STRIDE * self.byte(TRAIL_CLASSES + trail as usize) as usize;
        u32::from(self.half(PAIR_FOLD + 2 * class))
    }

    fn byte(&self, offset: usize) -> u8 {
        self.image.get(offset).copied().unwrap_or(0)
    }

    fn half(&self, offset: usize) -> u16 {
        u16::from_le_bytes([self.byte(offset), self.byte(offset + 1)])
    }

    fn word(&self, offset: usize) -> u32 {
        u32::from(self.half(offset)) | u32::from(self.half(offset + 2)) << 16
    }
}

fn encode_shift_jis(character: char, out: &mut Vec<u8>) {
    let mut utf8 = [0; 4];
    let (bytes, _, unmappable) = encoding_rs::SHIFT_JIS.encode(character.encode_utf8(&mut utf8));
    if unmappable || bytes.is_empty() || bytes.len() > 2 {
        // A control byte that no listed word holds.
        out.push(0x7f);
    } else {
        out.extend_from_slice(&bytes);
    }
}

/// The round keys a 64-bit key expands to.
fn round_keys(key: u64) -> [u64; 32] {
    let (low, high) = (key as u32, (key >> 32) as u32);
    let mut seed = [0u8; 8];
    seed[..4].copy_from_slice(&high.rotate_right(16).to_le_bytes());
    seed[4..].copy_from_slice(&low.rotate_left(8).to_le_bytes());
    seed[0] = seed[0].wrapping_add(0x45);
    for i in 1..8 {
        let previous = seed[i - 1];
        let sum = seed[i].wrapping_add(previous).wrapping_sub(0x2c);
        seed[i] = (previous << 2) ^ sum ^ 0x45;
    }
    let mut keys = [u64::from_le_bytes(seed); 32];
    for i in 1..32 {
        keys[i] = keys[i - 1].wrapping_mul(5);
    }
    keys
}

fn byte_sum(key: u64) -> u8 {
    key.to_le_bytes()
        .iter()
        .fold(0, |sum, &byte| sum.wrapping_add(byte))
}

fn tweak(offset: u32) -> u64 {
    let offset = u64::from(offset);
    let spread = (0..3).fold(offset, |value, _| value << 10 | offset);
    spread.wrapping_add(0xa165_2347)
}

/// Decrypts whole 8-byte blocks; `None` when the trailing checksum is wrong.
fn decrypt(file: &[u8], key: u64) -> Option<Vec<u8>> {
    let keys = round_keys(key);
    let mut plain = Vec::with_capacity(file.len());
    let (mut sum, mut before_last) = (0u32, 0u32);
    for (block, cipher) in file.as_chunks::<8>().0.iter().enumerate() {
        let offset = (block * 8) as u32;
        if offset as usize + 8 == file.len() {
            before_last = sum;
        }
        let round = keys[block & 31];
        let salt = byte_sum(round);
        let mut chain = (block as u8) ^ 0x45;
        let mut stage = [0u8; 8];
        for (out, &byte) in stage.iter_mut().zip(cipher) {
            *out = (byte ^ chain).wrapping_add(0xc0).wrapping_sub(salt);
            chain = byte;
        }
        let value =
            (u64::from_le_bytes(stage).wrapping_sub(round) ^ tweak(offset) ^ round).rotate_left(32);
        let bytes = value.to_le_bytes();
        sum = sum
            .wrapping_add(u32::from(bytes[0]))
            .wrapping_add(u32::from(bytes[4]));
        plain.extend_from_slice(&bytes);
    }
    let check = u32::from_le_bytes(plain.get(plain.len().checked_sub(4)?..)?.try_into().ok()?);
    (check == before_last).then_some(plain)
}

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
#[cfg(test)]
mod tests;
