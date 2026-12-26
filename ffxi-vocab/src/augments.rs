//! Standard augment description lines, built from the client's own rules.
//!
//! docs/augment-text-client-data-20261202.md records the observable model:
//! five packed words (id in the low 11 bits, raw value in the high 5) decode
//! into fixed stat fields and ordered lists (sections 3 and 4). The emitter
//! prints the fields in fixed stat order, splits lines with a five-unit
//! budget, and appends the trial line last (sections 5 to 7).
//!
//! Labels and formats are not in this crate. `description_lines` takes a
//! lookup for the string ids it emits; the installed client supplies them
//! from `d_msg` DAT 55692 (`ffxi_dat::augment_text::AugmentText`).

/// Sub-kind bits that select a different builder than the standard path
/// (docs/augment-text-client-data-20261202.md section 2).
const OTHER_BUILDER_BITS: u8 = 0xB8;
/// Sub-kind bit 0x40 marks a trial item: word 5 holds the trial number and
/// only the first four words decode (section 3).
const SUB_KIND_TRIAL: u8 = 0x40;
/// The format string id for the trial line (`[Trial %d]`).
const TRIAL_STRING_ID: u16 = 0x7FF;
/// Line-break token string id (section 1, entry 0).
const LINE_BREAK: u16 = 0;

/// Stat combination masks for ids 0x200..0x22F: low 7 bits add, high bits
/// (shifted down 7) subtract. Appendix A of the spec.
const STAT_COMBOS: [(u8, u8); 48] = [
    (0x01, 0x00),
    (0x02, 0x00),
    (0x04, 0x00),
    (0x08, 0x00),
    (0x10, 0x00),
    (0x20, 0x00),
    (0x40, 0x00),
    (0x00, 0x01),
    (0x00, 0x02),
    (0x00, 0x04),
    (0x00, 0x08),
    (0x00, 0x10),
    (0x00, 0x20),
    (0x00, 0x40),
    (0x01, 0x06),
    (0x01, 0x0A),
    (0x01, 0x0C),
    (0x02, 0x05),
    (0x02, 0x09),
    (0x02, 0x0C),
    (0x04, 0x03),
    (0x04, 0x09),
    (0x04, 0x0A),
    (0x08, 0x03),
    (0x08, 0x05),
    (0x08, 0x06),
    (0x08, 0x30),
    (0x08, 0x50),
    (0x08, 0x60),
    (0x10, 0x28),
    (0x10, 0x48),
    (0x10, 0x60),
    (0x20, 0x18),
    (0x20, 0x48),
    (0x20, 0x50),
    (0x40, 0x18),
    (0x40, 0x28),
    (0x40, 0x30),
    (0x03, 0x00),
    (0x05, 0x00),
    (0x09, 0x00),
    (0x0A, 0x00),
    (0x30, 0x00),
    (0x60, 0x00),
    (0x70, 0x00),
    (0x41, 0x00),
    (0x11, 0x00),
    (0x21, 0x00),
];

/// Element combination masks for ids 0x300..0x31D: low 8 bits add, high
/// byte subtract. Order is FIR, ICE, WND, ERT, LTG, WTR, LIT, DKN.
const ELEMENT_COMBOS: [(u8, u8); 30] = [
    (0x01, 0x00),
    (0x02, 0x00),
    (0x04, 0x00),
    (0x08, 0x00),
    (0x10, 0x00),
    (0x20, 0x00),
    (0x40, 0x00),
    (0x80, 0x00),
    (0x00, 0x01),
    (0x00, 0x02),
    (0x00, 0x04),
    (0x00, 0x08),
    (0x00, 0x10),
    (0x00, 0x20),
    (0x00, 0x40),
    (0x00, 0x80),
    (0x01, 0x20),
    (0x02, 0x01),
    (0x04, 0x02),
    (0x08, 0x04),
    (0x10, 0x08),
    (0x20, 0x10),
    (0x40, 0x80),
    (0x80, 0x40),
    (0x55, 0x00),
    (0xAA, 0x00),
    (0x55, 0xAA),
    (0xAA, 0x55),
    (0xFF, 0x00),
    (0x00, 0xFF),
];

/// Pet stat masks for ids 0x700..0x71F: low 7 bits add, bits 7..13 subtract.
const PET_STAT_MASKS: [u16; 15] = [
    0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0040, 0x0080, 0x0100, 0x0200, 0x0400, 0x0800,
    0x1000, 0x2000, 0x0007,
];

/// One weapon skill entry: a label token (string `label_base + 0x280`) then
/// the damage format (`fmt`) with the computed value.
#[derive(Debug, Clone, Copy, Default)]
struct WeaponEntry {
    label_base: u16,
    fmt: u16,
    value: i32,
}

/// The byte fields for string ids 0x80..0xFF, one slot per id.
#[derive(Debug)]
struct ByteFields([i8; 128]);

impl Default for ByteFields {
    fn default() -> Self {
        Self([0; 128])
    }
}

/// The decoded work record the emitter prints. Fields match the observable
/// model in docs/augment-text-client-data-20261202.md sections 4 and 5.
#[derive(Debug, Default)]
struct Work {
    trial: u16,
    dmg1: i16,
    dmg2: i16,
    delay1: i16,
    delay2: i16,
    delay_pct: i16,
    hp: i16,
    mp: i16,
    stats: [i8; 7],
    elements: [i8; 8],
    accuracy: i8,
    attack: i8,
    rng_acc: i8,
    rng_atk: i8,
    evasion: i16,
    def: i16,
    mag_acc: i8,
    mag_eva: i16,
    haste: i8,
    fields: ByteFields,
    list: Vec<(u16, i32)>,
    weapon: [WeaponEntry; 5],
    exp: i8,
    cap: i8,
    add_effect: Option<(u16, u16)>,
    slot: u16,
    pet_header: i32,
    pet_stats: [i8; 7],
    pet_list: Vec<(u16, i32)>,
}

fn add_i8(field: &mut i8, amount: i32) {
    *field = field.wrapping_add(amount as i8);
}

fn add_i16(field: &mut i16, amount: i32) {
    *field = field.wrapping_add(amount as i16);
}

impl Work {
    fn build(words: &[u16; 5], item_no: u16, sub_kind: u8) -> Self {
        let mut work = Self::default();
        if sub_kind & OTHER_BUILDER_BITS != 0 {
            return work;
        }
        let (count, trial) = if sub_kind & SUB_KIND_TRIAL != 0 {
            (4, words[4])
        } else {
            (5, 0)
        };
        work.trial = trial;
        for word in &words[..count] {
            work.decode_word(word & 0x7FF, i32::from(*word >> 11), item_no);
        }
        work
    }

    fn decode_word(&mut self, id: u16, v: i32, item_no: u16) {
        let value = v + 1;
        match id {
            0x001..=0x053 => self.apply_handler(id, value),
            0x060..=0x07F => self.apply_handler(id, value),
            0x080..=0x0FF => add_i8(&mut self.fields.0[(id - 0x80) as usize], value),
            0x100..=0x13F => self.list.push((id - 1, value)),
            0x140..=0x17F => {
                let mult = match id {
                    0x153 => 5,
                    0x156 | 0x168 => 10,
                    0x161 => 50,
                    _ => 1,
                };
                self.list.push((id, value * mult));
            }
            0x200..=0x22F => self.stat_combo(id - 0x200, value),
            0x280 => add_i8(&mut self.fields.0[(0x91 - 0x80) as usize], 2 * value),
            0x2E4..=0x2EF => self.weapon_stat(id, value),
            0x2F0..=0x2FF => self.weapon_stat(id, value),
            0x300..=0x31D => self.element_combo(id - 0x300, value),
            0x340..=0x347 => {
                if item_no >= 0x4000 {
                    self.add_effect = Some((id - 0x17F, (v + 5) as u16));
                }
            }
            0x348..=0x359 => {
                if item_no >= 0x4000 {
                    self.add_effect = Some((id - 0x17F, (v + 1) as u16));
                }
            }
            0x380..=0x38F => {
                if item_no >= 0x4000 {
                    self.list.push((id - 0x180, value));
                }
            }
            0x390..=0x392 => {
                self.list.push((((id - 0x36E) << 4) + v as u16, 1));
            }
            0x3A0..=0x3B7 => self.list.push((id - 0x150, v)),
            0x3B8..=0x3BF => self.list.push((id - 0x150, value)),
            0x3C0..=0x3CF => {
                self.list.push((id - 0x168, v));
                self.list.push((id - 0x150, 2 * value));
            }
            0x3D0..=0x3D7 => self.list.push((id - 0xD0, value)),
            0x3D8..=0x3E7 => self.list.push((id - 0x168, 2 * value)),
            0x3E8..=0x3EF => {
                self.list.push((id - 0x190, v));
                self.list.push((id - 0x170, 6 * value));
            }
            0x3F0..=0x3F7 => {
                self.list.push((id - 0x190, v));
                self.list.push((id - 0x180, 6 * value));
            }
            0x400..=0x47F => self.weapon_skill(id - 0x400, 5 * value),
            0x480..=0x4DF => {
                if let Some((base, mult)) = scaled_handler(id) {
                    self.apply_handler(base, value * mult);
                }
            }
            0x4E0..=0x4FF => self.list.push((id, value)),
            0x500..=0x517 | 0x530..=0x5BF => self.list.push((id - 0x1E0, value)),
            0x5C0 => self.list.push((0x36, value)),
            0x600..=0x67F => self.weapon_skill(id - 0x600, 5 * value),
            0x680..=0x690 => self.slot = id - 0x67F,
            0x700..=0x71F => self.pet_stat(id - 0x700, value),
            0x7FF => self.list.push((0x7FE, 1)),
            _ => {}
        }
    }

    fn weapon_stat(&mut self, id: u16, value: i32) {
        match id {
            0x2E4..=0x2E7 => add_i16(&mut self.dmg1, value + 32 * i32::from(id - 0x2E4)),
            0x2E8..=0x2E9 => add_i16(&mut self.dmg1, -(value + 32 * i32::from(id - 0x2E8))),
            0x2EA..=0x2ED => add_i16(&mut self.dmg2, value + 32 * i32::from(id - 0x2EA)),
            0x2EE..=0x2EF => add_i16(&mut self.dmg2, -(value + 32 * i32::from(id - 0x2EE))),
            0x2F0..=0x2F3 => add_i16(&mut self.delay1, value + 32 * i32::from(id - 0x2F0)),
            0x2F4..=0x2F7 => add_i16(&mut self.delay1, -(value + 32 * i32::from(id - 0x2F4))),
            0x2F8..=0x2FB => add_i16(&mut self.delay2, value + 32 * i32::from(id - 0x2F8)),
            0x2FC..=0x2FF => add_i16(&mut self.delay2, -(value + 32 * i32::from(id - 0x2FC))),
            _ => {}
        }
    }

    fn stat_combo(&mut self, index: u16, value: i32) {
        let Some(&(plus, minus)) = STAT_COMBOS.get(index as usize) else {
            return;
        };
        let half = (0x0E..=0x25).contains(&index);
        let minus_value = if half { (value + 1) / 2 } else { value };
        for (bit, stat) in self.stats.iter_mut().enumerate() {
            if plus & (1 << bit) != 0 {
                add_i8(stat, value);
            }
            if minus & (1 << bit) != 0 {
                add_i8(stat, -minus_value);
            }
        }
    }

    fn element_combo(&mut self, index: u16, value: i32) {
        let Some(&(plus, minus)) = ELEMENT_COMBOS.get(index as usize) else {
            return;
        };
        for (bit, element) in self.elements.iter_mut().enumerate() {
            if plus & (1 << bit) != 0 {
                add_i8(element, value);
            }
            if minus & (1 << bit) != 0 {
                add_i8(element, -value);
            }
        }
    }

    fn pet_stat(&mut self, index: u16, value: i32) {
        self.pet_header = 1;
        let Some(&mask) = PET_STAT_MASKS.get(index as usize) else {
            return;
        };
        let half = (0x0E..=0x1F).contains(&index);
        let minus_value = if half { (value + 1) / 2 } else { value };
        for (bit, stat) in self.pet_stats.iter_mut().enumerate() {
            if mask & (1 << bit) != 0 {
                add_i8(stat, value);
            }
            if mask & (1 << (bit + 7)) != 0 {
                add_i8(stat, -minus_value);
            }
        }
    }

    /// Adds a pet list entry in code order, keeping equal codes in word
    /// order. The header of the most recent pet word is the block header.
    fn insert_pet(&mut self, header: i32, code: u16, value: i32) {
        self.pet_header = header;
        let at = self
            .pet_list
            .iter()
            .position(|&(existing, _)| existing > code)
            .unwrap_or(self.pet_list.len());
        self.pet_list.insert(at, (code, value));
    }

    /// Places a weapon skill into the first free slot. The client's table
    /// gives `fmt = 0x2F` up to index 0x74 and no format after that.
    fn weapon_skill(&mut self, index: u16, value: i32) {
        let fmt = if index < 0x75 { 0x2F } else { 0 };
        let Some(slot) = self.weapon.iter_mut().find(|entry| entry.fmt == 0) else {
            return;
        };
        *slot = WeaponEntry {
            label_base: index,
            fmt,
            value,
        };
    }

    fn apply_handler(&mut self, id: u16, value: i32) {
        match id {
            0x01..=0x04 => add_i16(&mut self.hp, value + 32 * i32::from(id - 0x01)),
            0x05..=0x08 => add_i16(&mut self.hp, -(value + 32 * i32::from(id - 0x05))),
            0x09..=0x0C => add_i16(&mut self.mp, value + 32 * i32::from(id - 0x09)),
            0x0D..=0x10 => add_i16(&mut self.mp, -(value + 32 * i32::from(id - 0x0D))),
            0x11 => {
                add_i16(&mut self.hp, value);
                add_i16(&mut self.mp, value);
            }
            0x12 => {
                add_i16(&mut self.hp, value + 32);
                add_i16(&mut self.mp, value + 32);
            }
            0x13 => {
                add_i16(&mut self.hp, value);
                add_i16(&mut self.mp, -value);
            }
            0x14 => {
                add_i16(&mut self.hp, value + 32);
                add_i16(&mut self.mp, -(value + 32));
            }
            0x15 => {
                add_i16(&mut self.hp, -value);
                add_i16(&mut self.mp, value);
            }
            0x16 => {
                add_i16(&mut self.hp, -(value + 32));
                add_i16(&mut self.mp, value + 32);
            }
            0x17 => add_i8(&mut self.accuracy, value),
            0x18 => add_i8(&mut self.accuracy, -value),
            0x19 => add_i8(&mut self.attack, value),
            0x1A => add_i8(&mut self.attack, -value),
            0x1B => add_i8(&mut self.rng_acc, value),
            0x1C => add_i8(&mut self.rng_acc, -value),
            0x1D => add_i8(&mut self.rng_atk, value),
            0x1E => add_i8(&mut self.rng_atk, -value),
            0x1F => add_i16(&mut self.evasion, value),
            0x20 => add_i16(&mut self.evasion, -value),
            0x21 => add_i16(&mut self.def, value),
            0x22 => add_i16(&mut self.def, -value),
            0x23 => add_i8(&mut self.mag_acc, value),
            0x24 => add_i8(&mut self.mag_acc, -value),
            0x25 => add_i16(&mut self.mag_eva, value),
            0x26 => add_i16(&mut self.mag_eva, -value),
            0x27 => self.list.push((0x1D, value)),
            0x28 => self.list.push((0x1D, -value)),
            0x29 => self.list.push((0x1A, value)),
            0x2A => self.list.push((0x1B, -value)),
            0x2B => self.list.push((0x1C, value)),
            0x2C => {
                self.list.push((0x8E, value));
                self.list.push((0xC3, value));
            }
            0x2D => add_i16(&mut self.dmg1, value),
            0x2E => add_i16(&mut self.dmg1, -value),
            0x2F => add_i16(&mut self.delay_pct, value),
            0x30 => add_i16(&mut self.delay_pct, -value),
            0x31 => add_i8(&mut self.haste, value),
            0x32 => self.list.push((0x21, value)),
            0x33 => self.list.push((0x22, value)),
            0x34 => self.list.push((0x23, value)),
            0x35 => self.list.push((0x24, value)),
            0x36 => self.list.push((0x25, -value)),
            0x37 => self.list.push((0x26, -value)),
            0x38 => self.list.push((0x27, -value)),
            0x39 => self.list.push((0x28, value)),
            0x3A => add_i8(&mut self.fields.0[(0x86 - 0x80) as usize], -value),
            0x3B => self.list.push((0x30, 10 * value)),
            0x3C => self.list.push((0x31, value)),
            0x3D => self.list.push((0x32, value)),
            0x3E => add_i8(&mut self.accuracy, value + 32),
            0x3F => add_i8(&mut self.rng_acc, value + 32),
            0x40 => add_i8(&mut self.mag_acc, value + 32),
            0x41 => add_i8(&mut self.attack, value + 32),
            0x42 => add_i8(&mut self.rng_atk, value + 32),
            0x43 => self.list.push((0x33, value)),
            0x44 => {
                add_i8(&mut self.accuracy, value);
                add_i8(&mut self.attack, value);
            }
            0x45 => {
                add_i8(&mut self.rng_acc, value);
                add_i8(&mut self.rng_atk, value);
            }
            0x46 => {
                add_i8(&mut self.mag_acc, value);
                add_i8(&mut self.fields.0[(0x85 - 0x80) as usize], value);
            }
            0x47 => self.list.push((0x29, -value)),
            0x48 => add_i8(&mut self.exp, value),
            0x49 => add_i8(&mut self.exp, value + 32),
            0x4A => add_i8(&mut self.cap, value),
            0x4B => add_i8(&mut self.cap, value + 32),
            0x4C => add_i16(&mut self.dmg1, value + 32),
            0x4D => add_i16(&mut self.delay_pct, -(value + 32)),
            0x4E => add_i16(&mut self.hp, 2 * value),
            0x4F => add_i16(&mut self.hp, 3 * value),
            0x50 => self.list.push((0x62, value)),
            0x51 => self.list.push((0x63, value)),
            0x52 => add_i16(&mut self.mp, 2 * value),
            0x53 => add_i16(&mut self.mp, 3 * value),
            0x60 | 0x6A => self.insert_pet(1, 0x81, value),
            0x61 | 0x6B => self.insert_pet(1, 0x82, value),
            0x62 => self.insert_pet(1, 0x16, value),
            0x63 => self.insert_pet(1, 0x17, value),
            0x64 => self.insert_pet(1, 0x18, value),
            0x65 => self.insert_pet(1, 0x85, value),
            0x66 => self.insert_pet(1, 0x1A, value),
            0x67 => self.insert_pet(1, 0x1B, -value),
            0x68 => self.insert_pet(1, 0x1D, value),
            0x69 => self.insert_pet(1, 0x1D, -value),
            0x6C => self.insert_pet(1, 0x83, value),
            0x6D => self.insert_pet(1, 0x84, value),
            0x6E => self.insert_pet(1, 0x89, value),
            0x6F => self.insert_pet(1, 0x20, value),
            0x70 => self.insert_pet(1, 0x29, -value),
            0x71 => self.insert_pet(1, 0x14, value),
            0x72 => self.insert_pet(1, 0x15, value),
            0x73 => self.insert_pet(1, 0x8E, value),
            0x74 => self.insert_pet(1, 0xC3, value),
            0x75 => self.insert_pet(1, 0x19, value),
            0x76 => self.insert_pet(1, 0x25, -value),
            0x77 => self.insert_pet(1, 0x86, value),
            0x78 => self.insert_pet(2, 0x85, value),
            0x79 => self.insert_pet(1, 0x34, value),
            0x7A => self.insert_pet(1, 0x35, 20 * value),
            0x7B => self.insert_pet(1, 0x8F, value),
            0x7C => self.insert_pet(1, 0x61, value),
            0x7D => self.insert_pet(1, 0x62, value),
            0x7E => self.insert_pet(1, 0x16A, value),
            0x7F => self.insert_pet(1, 0x26, -value),
            _ => {}
        }
    }

    fn emit(&self) -> Vec<(u16, i32)> {
        let mut out = Emitter::default();
        if (1..=16).contains(&self.slot) {
            out.append(self.slot + 0x67E, 1, 1);
        }
        out.append(0x1E, i32::from(self.dmg1), 1);
        out.append(0x1E, i32::from(self.dmg2), 1);
        out.append(0x2E, i32::from(self.delay1), 1);
        if self.trial == 0 {
            out.append(0x1F, i32::from(self.delay_pct), 1);
        }
        out.append(0x2E, i32::from(self.delay2), 1);
        out.append(0x09, i32::from(self.hp), 1);
        out.append(0x0A, i32::from(self.mp), 1);
        for (i, stat) in self.stats.iter().enumerate() {
            out.append(0x0B + i as u16, i32::from(*stat), 1);
        }
        for (i, element) in self.elements.iter().enumerate() {
            out.append(0x01 + i as u16, i32::from(*element), 1);
        }
        out.append(0x12, i32::from(self.accuracy), 1);
        out.append(0x13, i32::from(self.attack), 1);
        out.append(0x14, i32::from(self.rng_acc), 3);
        out.append(0x15, i32::from(self.rng_atk), 3);
        out.append(0x16, i32::from(self.evasion), 1);
        out.append(0x17, i32::from(self.def), 1);
        out.append(0x18, i32::from(self.mag_acc), 3);
        out.append(0x19, i32::from(self.mag_eva), 1);
        out.append(0x20, i32::from(self.haste), 1);
        for (i, field) in self.fields.0.iter().enumerate() {
            out.append(0x80 + i as u16, i32::from(*field), 5);
        }
        for &(string, value) in &self.list {
            out.append(string, value, 5);
        }
        for entry in self.weapon.iter().filter(|entry| entry.fmt != 0) {
            out.break_if_needed();
            out.append(entry.label_base + 0x280, 1, 2);
            out.append(entry.fmt, entry.value, 2);
        }
        out.append(0x500, i32::from(self.exp), 2);
        out.append(0x501, i32::from(self.cap), 3);
        if let Some((string, value)) = self.add_effect {
            out.append(string, i32::from(value), 5);
        }
        if self.pet_header != 0 {
            out.break_if_needed();
            match self.pet_header {
                1 => out.append(0x80, 1, 1),
                2 => out.append(0x87, 1, 1),
                _ => {}
            }
            for (i, stat) in self.pet_stats.iter().enumerate() {
                out.append(0x0B + i as u16, i32::from(*stat), 1);
            }
            for &(code, value) in &self.pet_list {
                match code {
                    0x81 => {
                        out.append(0x12, value, 2);
                        out.append(0x14, value, 2);
                    }
                    0x82 => {
                        out.append(0x13, value, 2);
                        out.append(0x15, value, 2);
                    }
                    0x83 => {
                        out.append(0x18, value, 4);
                        out.append(0x85, value, 4);
                    }
                    0x84 => {
                        out.append(0x8F, value, 2);
                        out.append(0x1A, value, 2);
                    }
                    0xAC => out.append(0x34, value, 2),
                    0xAD => out.append(0x35, value, 2),
                    _ => out.append(code, value, 5),
                }
            }
        }
        if self.trial > 0 && self.trial < 0x8000 {
            out.append(TRIAL_STRING_ID, i32::from(self.trial), 5);
        }
        out.tokens
    }
}

/// The scaled handlers for ids 0x480..0x4DF: the base handler id and its
/// multiplier (docs/augment-text-client-data-20261202.md Appendix A).
fn scaled_handler(id: u16) -> Option<(u16, i32)> {
    Some(match id {
        0x480 => (0x21, 10),
        0x481 => (0x1F, 3),
        0x482 => (0x25, 3),
        0x483 => (0x36, 2),
        0x484 => (0x37, 2),
        0x485 => (0x35, 2),
        0x486 => (0x3D, 2),
        0x4DE => (0x76, 2),
        0x4DF => (0x7F, 2),
        _ => return None,
    })
}

/// Token list builder: a line holds five units, and a token whose cost
/// exceeds the remaining budget starts a new line first. Zero values are
/// skipped before the budget check (section 5).
struct Emitter {
    tokens: Vec<(u16, i32)>,
    budget: i32,
}

impl Default for Emitter {
    fn default() -> Self {
        Self {
            tokens: Vec::new(),
            budget: 5,
        }
    }
}

impl Emitter {
    fn append(&mut self, string: u16, value: i32, cost: i32) {
        if value == 0 {
            return;
        }
        if self.budget < cost {
            self.tokens.push((LINE_BREAK, 0));
            self.budget = 5;
        }
        self.tokens.push((string, value));
        self.budget -= cost;
    }

    /// Starts a new line unless the current line is already fresh.
    fn break_if_needed(&mut self) {
        if self.budget < 5 {
            self.tokens.push((LINE_BREAK, 0));
            self.budget = 5;
        }
    }
}

/// The rendered tokens of an item's augment words, in emission order.
/// A token `(0, 0)` is a line break. `item_no` gates the additional-effect
/// and additional-effect-list ranges (`>= 0x4000`); `sub_kind` selects the
/// trial layout and rejects other builders.
pub fn tokens(words: &[u16; 5], item_no: u16, sub_kind: u8) -> Vec<(u16, i32)> {
    Work::build(words, item_no, sub_kind).emit()
}

/// The description lines of an item's augment words. `format` returns the
/// DAT format string for a token's string id; a missing format emits nothing.
pub fn description_lines<'a>(
    words: &[u16; 5],
    item_no: u16,
    sub_kind: u8,
    format: impl Fn(u16) -> Option<&'a str>,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for (string_id, value) in tokens(words, item_no, sub_kind) {
        if string_id == LINE_BREAK && value == 0 {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            continue;
        }
        if let Some(template) = format(string_id) {
            line.push_str(&format_token(template, value));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Prints one token with its DAT format, repeating the value for each `%d`
/// (`%+d` keeps the sign, `%%` is a literal percent) (section 6).
pub fn format_token(template: &str, value: i32) -> String {
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }
        match chars.peek() {
            Some('%') => {
                chars.next();
                out.push('%');
            }
            Some('+') => {
                chars.next();
                if chars.peek() == Some(&'d') {
                    chars.next();
                    out.push_str(&format!("{value:+}"));
                } else {
                    out.push_str("%+");
                }
            }
            Some('d') => {
                chars.next();
                out.push_str(&value.to_string());
            }
            _ => out.push('%'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(id: u16, value: u16) -> u16 {
        (value << 11) | id
    }

    fn words(pairs: &[(u16, u16)]) -> [u16; 5] {
        let mut out = [0u16; 5];
        for (slot, &(id, value)) in pairs.iter().enumerate() {
            out[slot] = word(id, value);
        }
        out
    }

    /// The DAT 55692 formats the worked examples use.
    fn fixture_format(id: u16) -> Option<&'static str> {
        Some(match id {
            0x009 => "HP%+d ",
            0x00A => "MP%+d ",
            0x012 => "Accuracy%+d ",
            0x013 => "Attack%+d ",
            0x014 => "Rng. Acc.%+d ",
            0x015 => "Rng. Atk.%+d ",
            0x016 => "Evasion%+d ",
            0x018 => "Mag. Acc.%+d ",
            0x01A => "Critical hit rate %+d%% ",
            0x01D => "Enmity%+d",
            0x01E => "DMG:%+d ",
            0x01F => "Delay:%+d%% ",
            0x02E => "Delay:%+d ",
            0x02F => "DMG:%+d%% ",
            0x080 => "Pet: ",
            0x085 => "\"Mag. Atk. Bns.\"%+d ",
            0x67F => "Main Wpn:",
            0x28B => "Savage Blade: ",
            0x7FF => "[Trial %d]",
            _ => return None,
        })
    }

    fn render(pairs: &[(u16, u16)], sub_kind: u8) -> Vec<String> {
        description_lines(&words(pairs), 12448, sub_kind, fixture_format)
    }

    #[test]
    fn worked_examples_reproduce_the_spec() {
        // Section 7, in table order. `/` in the spec is a line break.
        type Case = (&'static [(u16, u16)], u8, &'static [&'static str]);
        let cases: &[Case] = &[
            (
                &[(1, 10), (9, 15), (23, 3)],
                0x03,
                &["HP+11 MP+16 Accuracy+4 "],
            ),
            (
                &[(23, 3), (9, 15), (1, 10)],
                0x03,
                &["HP+11 MP+16 Accuracy+4 "],
            ),
            (&[(1, 10), (1, 5)], 0x03, &["HP+17 "]),
            (&[(1, 10), (5, 3)], 0x03, &["HP+7 "]),
            (
                &[(41, 2), (39, 3)],
                0x03,
                &["Critical hit rate +3% ", "Enmity+4"],
            ),
            (
                &[(39, 3), (41, 2)],
                0x03,
                &["Enmity+4", "Critical hit rate +3% "],
            ),
            (&[(27, 4), (29, 4)], 0x03, &["Rng. Acc.+5 ", "Rng. Atk.+5 "]),
            (
                &[(1, 9), (9, 9), (23, 4), (25, 4), (31, 4)],
                0x03,
                &["HP+10 MP+10 Accuracy+5 Attack+5 Evasion+5 "],
            ),
            (&[(70, 4)], 0x03, &["Mag. Acc.+5 ", "\"Mag. Atk. Bns.\"+5 "]),
            (&[(45, 2), (48, 3)], 0x03, &["DMG:+3 Delay:-4% "]),
            (
                &[(1, 10), (9, 15), (23, 3), (25, 1)],
                0x43,
                &["HP+11 MP+16 Accuracy+4 Attack+2 ", "[Trial 1234]"],
            ),
            (
                &[(96, 4), (1, 9)],
                0x03,
                &["HP+10 ", "Pet: Accuracy+5 Rng. Acc.+5 "],
            ),
            (&[(0x680, 0), (1, 9)], 0x03, &["Main Wpn:HP+10 "]),
            (&[(0x40B, 3)], 0x03, &["Savage Blade: DMG:+20% "]),
        ];
        for &(pairs, sub_kind, expected) in cases {
            let mut w = words(pairs);
            if sub_kind & 0x40 != 0 {
                w[4] = 1234;
            }
            assert_eq!(
                description_lines(&w, 12448, sub_kind, fixture_format),
                expected,
                "{pairs:x?} sub_kind {sub_kind:#x}"
            );
        }
    }

    #[test]
    fn bead_cases_reproduce_the_notes() {
        // Case A: Bronze Cap extdata 02 03 (23,3)(9,15)(1,10).
        assert_eq!(
            render(&[(23, 3), (9, 15), (1, 10)], 0x03),
            ["HP+11 MP+16 Accuracy+4 "]
        );
        // Case B: HP+17.
        assert_eq!(render(&[(1, 10), (1, 5)], 0x03), ["HP+17 "]);
        // Case C: Crit.hit rate then Enmity, each on its own line.
        assert_eq!(
            render(&[(41, 2), (39, 3)], 0x03),
            ["Critical hit rate +3% ", "Enmity+4"]
        );
        // Case D: Rng. Acc. and Rng. Atk. cost 3 units each.
        assert_eq!(
            render(&[(27, 4), (29, 4)], 0x03),
            ["Rng. Acc.+5 ", "Rng. Atk.+5 "]
        );
        // Case E: Attack and Evasion share a line; sub-kind 0x01 still builds text.
        assert_eq!(render(&[(25, 4), (31, 4)], 0x01), ["Attack+5 Evasion+5 "]);
        // Case F: trial item, sub-kind 0x43, word 5 is the trial number.
        let trial = [word(1, 10), word(9, 15), word(23, 3), word(25, 1), 1234];
        assert_eq!(
            description_lines(&trial, 12448, 0x43, fixture_format),
            ["HP+11 MP+16 Accuracy+4 Attack+2 ", "[Trial 1234]"]
        );
        // Cases G and H: the text path ignores the badge excluded-id list and
        // the DAT type; only the words decide the line.
        assert_eq!(render(&[(1, 10)], 0x03), ["HP+11 "]);
    }

    #[test]
    fn rule_families_match_appendix_a() {
        let v = 2;
        // HP and MP blocks.
        assert_eq!(tokens(&words(&[(0x02, v)]), 12448, 3), [(0x09, 35)]);
        assert_eq!(tokens(&words(&[(0x06, v)]), 12448, 3), [(0x09, -35)]);
        assert_eq!(tokens(&words(&[(0x0A, v)]), 12448, 3), [(0x0A, 35)]);
        assert_eq!(tokens(&words(&[(0x0E, v)]), 12448, 3), [(0x0A, -35)]);
        assert_eq!(
            tokens(&words(&[(0x12, v)]), 12448, 3),
            [(0x09, 35), (0x0A, 35)]
        );
        assert_eq!(
            tokens(&words(&[(0x13, v)]), 12448, 3),
            [(0x09, 3), (0x0A, -3)]
        );
        // Single stats, negative ids and the +33 forms.
        assert_eq!(tokens(&words(&[(0x17, v)]), 12448, 3), [(0x12, 3)]);
        assert_eq!(tokens(&words(&[(0x18, v)]), 12448, 3), [(0x12, -3)]);
        assert_eq!(tokens(&words(&[(0x3E, v)]), 12448, 3), [(0x12, 35)]);
        assert_eq!(
            tokens(&words(&[(0x44, v)]), 12448, 3),
            [(0x12, 3), (0x13, 3)]
        );
        assert_eq!(
            tokens(&words(&[(0x46, v)]), 12448, 3),
            [(0x18, 3), (0, 0), (0x85, 3)]
        );
        assert_eq!(tokens(&words(&[(0x3A, v)]), 12448, 3), [(0x86, -3)]);
        // List ranges and their multipliers.
        assert_eq!(tokens(&words(&[(0x27, v)]), 12448, 3), [(0x1D, 3)]);
        assert_eq!(tokens(&words(&[(0x28, v)]), 12448, 3), [(0x1D, -3)]);
        assert_eq!(tokens(&words(&[(0x2A, v)]), 12448, 3), [(0x1B, -3)]);
        assert_eq!(
            tokens(&words(&[(0x2C, v)]), 12448, 3),
            [(0x8E, 3), (0, 0), (0xC3, 3)]
        );
        assert_eq!(tokens(&words(&[(0x3B, v)]), 12448, 3), [(0x30, 30)]);
        assert_eq!(tokens(&words(&[(0x101, v)]), 12448, 3), [(0x100, 3)]);
        assert_eq!(tokens(&words(&[(0x153, v)]), 12448, 3), [(0x153, 15)]);
        assert_eq!(tokens(&words(&[(0x156, v)]), 12448, 3), [(0x156, 30)]);
        assert_eq!(tokens(&words(&[(0x161, v)]), 12448, 3), [(0x161, 150)]);
        assert_eq!(tokens(&words(&[(0x168, v)]), 12448, 3), [(0x168, 30)]);
        // Byte fields, with same-id summing.
        assert_eq!(
            tokens(&words(&[(0x80, 1), (0x80, 4)]), 12448, 3),
            [(0x80, 7)]
        );
        // Weapon fields.
        assert_eq!(tokens(&words(&[(0x2E5, v)]), 12448, 3), [(0x1E, 35)]);
        assert_eq!(tokens(&words(&[(0x2E9, v)]), 12448, 3), [(0x1E, -35)]);
        assert_eq!(tokens(&words(&[(0x2EA, v)]), 12448, 3), [(0x1E, 3)]);
        assert_eq!(tokens(&words(&[(0x2F1, v)]), 12448, 3), [(0x2E, 35)]);
        assert_eq!(tokens(&words(&[(0x2F6, v)]), 12448, 3), [(0x2E, -67)]);
        // Two words on the same field sum, and a zero sum is skipped.
        assert_eq!(tokens(&words(&[(0x2E5, v), (0x2E9, v)]), 12448, 3), []);
        // Stat combinations: full-minus and half-minus ranges.
        assert_eq!(tokens(&words(&[(0x207, v)]), 12448, 3), [(0x0B, -3)]);
        assert_eq!(
            tokens(&words(&[(0x20E, v)]), 12448, 3),
            [(0x0B, 3), (0x0C, -2), (0x0D, -2)]
        );
        assert_eq!(
            tokens(&words(&[(0x226, v)]), 12448, 3),
            [(0x0B, 3), (0x0C, 3)]
        );
        assert_eq!(
            tokens(&words(&[(0x22C, v)]), 12448, 3),
            [(0x0F, 3), (0x10, 3), (0x11, 3)]
        );
        // Element combinations.
        assert_eq!(
            tokens(&words(&[(0x310, v)]), 12448, 3),
            [(0x01, 3), (0x06, -3)]
        );
        assert_eq!(
            tokens(&words(&[(0x31A, v)]), 12448, 3),
            [
                (0x01, 3),
                (0x02, -3),
                (0x03, 3),
                (0x04, -3),
                (0x05, 3),
                (0, 0),
                (0x06, -3),
                (0x07, 3),
                (0x08, -3)
            ]
        );
        // Scaled handlers.
        assert_eq!(tokens(&words(&[(0x480, v)]), 12448, 3), [(0x17, 30)]);
        assert_eq!(tokens(&words(&[(0x483, v)]), 12448, 3), [(0x25, -6)]);
        assert_eq!(
            tokens(&words(&[(0x4DE, v)]), 12448, 3),
            [(0x80, 1), (0, 0), (0x25, -6)]
        );
        // Other list ranges and the item-id gate.
        assert_eq!(tokens(&words(&[(0x3A0, v)]), 12448, 3), [(0x250, 2)]);
        assert_eq!(tokens(&words(&[(0x3A0, 0)]), 12448, 3), []);
        assert_eq!(
            tokens(&words(&[(0x3C0, v)]), 12448, 3),
            [(0x258, 2), (0, 0), (0x270, 6)]
        );
        assert_eq!(
            tokens(&words(&[(0x3E8, v)]), 12448, 3),
            [(0x258, 2), (0, 0), (0x278, 18)]
        );
        assert_eq!(tokens(&words(&[(0x390, 1)]), 12448, 3), [(0x221, 1)]);
        assert_eq!(tokens(&words(&[(0x500, v)]), 12448, 3), [(0x320, 3)]);
        assert_eq!(tokens(&words(&[(0x5C0, v)]), 12448, 3), [(0x36, 3)]);
        assert_eq!(tokens(&words(&[(0x340, v)]), 0x4000, 3), [(0x1C1, 7)]);
        assert_eq!(tokens(&words(&[(0x340, v)]), 0x3FFF, 3), []);
        assert_eq!(tokens(&words(&[(0x348, v)]), 0x4000, 3), [(0x1C9, 3)]);
        assert_eq!(tokens(&words(&[(0x380, v)]), 0x3FFF, 3), []);
        // Pet handlers, pet stats, pet list sorting and the Avatar header.
        assert_eq!(
            tokens(&words(&[(0x60, v)]), 12448, 3),
            [(0x80, 1), (0x12, 3), (0x14, 3)]
        );
        assert_eq!(
            tokens(&words(&[(0x78, v)]), 12448, 3),
            [(0x87, 1), (0, 0), (0x85, 3)]
        );
        assert_eq!(
            tokens(&words(&[(0x700, v), (0x707, 1)]), 12448, 3),
            [(0x80, 1), (0x0B, 1)]
        );
        assert_eq!(
            tokens(&words(&[(0x702, v)]), 12448, 3),
            [(0x80, 1), (0x0D, 3)]
        );
        assert_eq!(
            tokens(&words(&[(0x70E, v)]), 12448, 3),
            [(0x80, 1), (0x0B, 3), (0x0C, 3), (0x0D, 3)]
        );
        assert_eq!(tokens(&words(&[(0x70F, v)]), 12448, 3), [(0x80, 1)]);
        // Pet entries sort ascending by code; equal codes keep word order.
        assert_eq!(
            tokens(&words(&[(0x6E, 1), (0x62, 2)]), 12448, 3),
            [(0x80, 1), (0, 0), (0x16, 3), (0, 0), (0x89, 2)]
        );
        assert_eq!(
            tokens(&words(&[(0x68, 1), (0x69, 2)]), 12448, 3),
            [(0x80, 1), (0, 0), (0x1D, 2), (0, 0), (0x1D, -3)]
        );
        // Weapon skills: five slots, label then format, each after a break.
        assert_eq!(
            tokens(&words(&[(0x40B, 3), (0x600, 0)]), 12448, 3),
            [(0x28B, 1), (0x2F, 20), (0, 0), (0x280, 1), (0x2F, 5)]
        );
        // Trial: word 5 is not decoded, the line appears only below 0x8000.
        let mut w = words(&[(1, 9)]);
        w[4] = 0x8000;
        assert_eq!(tokens(&w, 12448, 0x43), [(0x09, 10)]);
        let mut w = words(&[(1, 9)]);
        w[4] = 0x7FFF;
        assert_eq!(
            tokens(&w, 12448, 0x43),
            [(0x09, 10), (0, 0), (0x7FF, 0x7FFF)]
        );
        // Other builders produce no tokens.
        assert!(tokens(&words(&[(1, 9)]), 12448, 0x83).is_empty());
        assert!(tokens(&words(&[(1, 9)]), 12448, 0x10).is_empty());
    }

    #[test]
    fn format_repeats_the_value_and_keeps_the_sign() {
        assert_eq!(format_token("HP%+d ", 11), "HP+11 ");
        assert_eq!(format_token("HP%+d ", -3), "HP-3 ");
        assert_eq!(
            format_token("Critical hit rate %+d%% ", 3),
            "Critical hit rate +3% "
        );
        assert_eq!(format_token("[Trial %d]", 1234), "[Trial 1234]");
        assert_eq!(
            format_token("Acc%+d/R.Acc%+d/Atk.%+d/R.Atk%+d", 5),
            "Acc+5/R.Acc+5/Atk.+5/R.Atk+5"
        );
    }

    #[test]
    fn missing_formats_emit_no_text() {
        let lines = description_lines(&words(&[(1, 10)]), 12448, 3, |_| None);
        assert!(lines.is_empty());
    }
}
