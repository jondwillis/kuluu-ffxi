//! Item-detail data: formatting of a focused item's DAT fields into display
//! rows, plus the sort-options state shared by the Items window. Rendering lives
//! in `hud::item_screen`; the composition helper is `hud::item_ui::focus_detail`.

use bevy::prelude::*;
use bevy::text::LineBreak;

use crate::hud::item_meta::{ItemDetail, ItemStatic};
use crate::hud::style::theme;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

/// Pale yellow of the augment line on the augment page.
const AUGMENT_LINE: Color = Color::Srgba(bevy::color::Srgba::new(1.0, 1.0, 0.92, 1.0));

pub(crate) mod flag {
    pub use ffxi_dat::item_dat::{ITEM_FLAG_EX as EX, ITEM_FLAG_RARE as RARE};
}

/// Retail item-tooltip charge/recast line:
/// `<cur/max remaining/[reuse, equip]>`, shown only for charged
/// (usable/enchanted) items. The remaining value is the larger of the live
/// countdown to next use and the equip-delay term (zdd.55.1).
/// The retail line format is unverified.
fn format_charge_line(detail: &ItemDetail) -> Option<String> {
    let charges = detail.charges_remaining?;
    let max = detail.static_.as_ref().and_then(|s| s.max_charges)?;
    let (remaining, reuse) = detail.recast?;
    let (equip_remaining, equip) = detail.equip_delay.unwrap_or((0, 0));
    let remaining = if charges == 0 {
        0
    } else {
        remaining.max(equip_remaining)
    };
    Some(format!(
        "<{charges}/{max} {}/[{}, {}]>",
        duration_text(remaining),
        duration_text(reuse),
        duration_text(equip)
    ))
}

/// The usage line's colour: one for a full item, one for an empty item, and the plain text colour
/// between them. The time left has no effect (FFXiMain.dll 30261102_0 VA 0x1013CFF0).
fn charge_color(detail: &ItemDetail) -> Color {
    let max = detail.static_.as_ref().and_then(|s| s.max_charges);
    match detail.charges_remaining {
        Some(0) => theme::TIMER_EMPTY,
        charges if charges == max => theme::TIMER,
        _ => theme::TEXT,
    }
}

/// The reference duration form: `H:MM:SS` at one hour and above, `M:SS`
/// below one hour.
fn duration_text(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if secs >= 3600 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub(crate) fn lookup_static(
    table: &ffxi_dat::item_dat::ItemTable,
    item_no: u16,
) -> Option<ItemStatic> {
    let s = table.lookup(item_no)?;
    Some(ItemStatic {
        name: s.name,
        log_name: s.log_name,
        description: s.description,

        slot_mask: s.slot_mask as u32,
        jobs_mask: s.jobs_mask,
        races_mask: s.races_mask,
        level: s.level as u16,
        item_level: s.item_level,
        skill: s.skill,
        flags: s.flags,
        item_type: s.item_type,
        max_charges: (s.max_charges != 0).then_some(s.max_charges),
        recast_base: (s.recast_base != 0).then_some(s.recast_base),
        equip_delay: s.use_delay.map(u32::from),
        furnishing: s.furnishing,
    })
}

/// The DAT fields the detail badges read: the flag word and the item type word.
pub(crate) fn static_badge_fields(
    table: &ffxi_dat::item_dat::ItemTable,
    item_no: u16,
) -> Option<(u16, u8)> {
    table.lookup(item_no).map(|s| (s.flags, s.item_type))
}

/// The name an item list shows, such as "Eye Drops": the item DAT's short
/// name, then the log-name table when the DAT is not available.
pub(crate) fn list_name(table: Option<&ffxi_dat::item_dat::ItemTable>, item_no: u16) -> String {
    crate::hud::item_meta::ItemDisplayName::list(table, item_no)
}

/// How many of the item one slot holds, from the item DAT, then the bundled
/// table when the DAT is not available.
pub(crate) fn stack_size(table: Option<&ffxi_dat::item_dat::ItemTable>, item_no: u16) -> u16 {
    table
        .and_then(|t| t.lookup(item_no))
        .map(|item| item.stack_size)
        .unwrap_or_else(|| ffxi_vocab::item_flags::stack_size(item_no) as u16)
}

/// One item's card text: the rows below the name, and where the description
/// and the item-level row sit among them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DetailCard {
    pub rows: Vec<String>,
    /// The description lines. Only these move to the next page.
    pub description: std::ops::Range<usize>,
    /// The right-aligned last row: `<Item Level:N>` or the furnishing
    /// storage line.
    pub footer: Option<usize>,
    /// The usage line `<cur/max remaining/[reuse, equip]>`, drawn right-aligned in
    /// `charge_color`.
    pub charge: Option<usize>,
    pub charge_color: Color,
    /// The signature line `[name]`, drawn right-aligned between the usage line and the footer.
    pub signature: Option<usize>,
    /// The instance's summary field, drawn right-aligned above the signature and the footer.
    pub summary: Option<usize>,
    /// The footer draws in grey.
    pub footer_greyed: bool,
}

/// What one item instance adds to its card: the summary field and the lines
/// of the augment page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InstanceDetail {
    pub summary: Option<String>,
    /// The item's rank is at its cap, which tints the summary.
    pub summary_capped: bool,
    pub page: Vec<String>,
}

/// One page of a [`DetailCard`], as a window draws it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct CardPage {
    pub rows: Vec<String>,
    /// The footer row a window draws right-aligned.
    pub right_aligned: Option<usize>,
    /// The usage line row on this page, drawn right-aligned in `charge_color`.
    pub charge: Option<usize>,
    pub charge_color: Color,
    /// The signature row on this page, drawn right-aligned.
    pub signature: Option<usize>,
    /// The instance lines (augments, escutcheon objectives) on this page.
    pub extra: std::ops::Range<usize>,
    /// The card has another page, so the window shows the page arrow.
    pub continues: bool,
    /// The row a window draws in grey.
    pub greyed: Option<usize>,
    /// The instance's summary field, drawn right-aligned.
    pub summary: Option<usize>,
    /// The summary draws in the rank cap tint.
    pub summary_capped: bool,
}

pub(crate) fn detail_card(detail: &ItemDetail) -> DetailCard {
    let mut rows = Vec::new();
    let Some(s) = &detail.static_ else {
        rows.push("(no item DAT — names only)".to_string());
        return DetailCard {
            rows,
            ..Default::default()
        };
    };

    // Rare/Ex are badges beside the title, not a row (hud::detail_badges).
    // Equipment may add race and job lines; furnishings add a storage footer.
    let equipment = s.slot_mask != 0;
    if equipment {
        rows.push(format!(
            "{}{}",
            equipment_tag(s),
            format_races(s.races_mask)
        ));
    }
    let start = rows.len();
    rows.extend(
        s.description
            .lines()
            .map(|line| kuluu_render_ui::ui_font::drawable_text(line).into_owned()),
    );
    let description = start..rows.len();
    if equipment && s.skill != FISHING_SKILL {
        rows.extend(jobs_lines(s.level, &format_jobs(s.jobs_mask)));
    }
    let charge = format_charge_line(detail).map(|line| {
        rows.push(line);
        rows.len() - 1
    });
    // The reference's order is the usage line, then the signature, then the item level
    // (`FFXiMain.dll` 30261102_0 VA 0x1013D900).
    let signature = detail.signature.as_ref().map(|name| {
        rows.push(format!(
            "[{}]",
            kuluu_render_ui::ui_font::drawable_text(name)
        ));
        rows.len() - 1
    });
    let footer = if let Some(line) = &detail.help_line {
        rows.push(kuluu_render_ui::ui_font::drawable_text(line).into_owned());
        Some(rows.len() - 1)
    } else if let Some(furnishing) = s.furnishing {
        kuluu_render_ui::ui_font::ElementIcon::from_index(furnishing.element).map(|element| {
            // The cell, not the bare glyph, so the card draws the element's icon.
            rows.push(format!("<{} STG:{}>", element.cell(), furnishing.storage));
            rows.len() - 1
        })
    } else {
        (equipment && s.item_level != 0).then(|| {
            rows.push(format!("<Item Level:{}>", s.item_level));
            rows.len() - 1
        })
    };
    DetailCard {
        rows,
        description,
        footer,
        charge,
        charge_color: charge_color(detail),
        signature,
        summary: None,
        footer_greyed: detail.help_line.is_some() && detail.help_line_greyed,
    }
}

/// The widest level-and-jobs line. On the reference Naegling card
/// (docs/parity-scorecard/items.json) the line breaks after
/// "Lv.99 WAR/RDM/THF/PLD/DRK/BST/" (30 characters), before "BRD/".
const JOBS_LINE_CHARS: usize = 32;

/// The level-and-jobs text, broken after a `/` where a line would pass
/// [`JOBS_LINE_CHARS`].
fn jobs_lines(level: u16, jobs: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = format!("Lv.{level} ");
    for (i, job) in jobs.split('/').enumerate() {
        let sep = if i == 0 { "" } else { "/" };
        if i > 0 && line.chars().count() + sep.len() + job.chars().count() > JOBS_LINE_CHARS {
            line.push('/');
            lines.push(std::mem::take(&mut line));
        } else {
            line.push_str(sep);
        }
        line.push_str(job);
    }
    lines.push(line);
    lines
}

impl DetailCard {
    /// How many description lines the first page keeps when the card has
    /// `capacity` rows below the name; `None` when it keeps them all. With `has_extra` the card
    /// pages even when its own rows fit, so an arrow row of its own also takes a line.
    fn first_page_description(&self, capacity: usize, has_extra: bool) -> Option<usize> {
        let fixed = self.rows.len() - self.description.len();
        // With no usage, summary, signature or item-level row, the page arrow takes a line of
        // its own (identified binary FFXiMain 2026-11-02, page builder 0x1013d900).
        let shares = [self.charge, self.summary, self.signature, self.footer];
        let arrow = usize::from(shares.iter().all(Option::is_none));
        let needed = self.rows.len() + if has_extra { arrow } else { 0 };
        if needed <= capacity {
            return None;
        }
        let kept = capacity.saturating_sub(fixed + arrow);
        (kept < self.description.len()).then_some(kept)
    }

    /// The pages of the card: the main page, one for the description lines it cuts, and one
    /// for `extra` (`FFXiMain.dll` 30261102_0 VA 0x1013D900).
    pub fn page_count(&self, capacity: usize, extra: &[String]) -> usize {
        let cut = self.first_page_description(capacity, !extra.is_empty());
        1 + usize::from(cut.is_some()) + usize::from(!extra.is_empty())
    }

    /// The card with the summary field in angle brackets. The reference's page builder
    /// (`FFXiMain.dll` 30261102_0 VA 0x1013D900) puts that field above the signature and the
    /// item level.
    fn with_summary(&self, summary: &str) -> DetailCard {
        let at = self.signature.or(self.footer).unwrap_or(self.rows.len());
        let below = |row: usize| if row >= at { row + 1 } else { row };
        let mut card = self.clone();
        card.rows.insert(at, format!("<{summary}>"));
        card.signature = card.signature.map(below);
        card.footer = card.footer.map(below);
        card.summary = Some(at);
        card
    }

    /// Page `page` of [`Self::page_count`]. A later page repeats the equipment header, then
    /// shows either the description lines the first page cut or `extra`. Every page ends with
    /// the item-level row.
    pub fn page(&self, page: usize, capacity: usize, extra: Vec<String>) -> CardPage {
        let kept = self.first_page_description(capacity, !extra.is_empty());
        let continues = self.page_count(capacity, &extra) > 1;
        let cut = self.description.start + kept.unwrap_or(self.description.len());
        let tail_end = self.footer.unwrap_or(self.rows.len());
        let mut rows: Vec<String>;
        let mut extra_rows = 0..0;
        let mut charge = None;
        let mut signature = None;
        let mut summary = None;
        if page == 0 || !continues {
            rows = self.rows[..cut].to_vec();
            let tail_start = rows.len();
            rows.extend_from_slice(&self.rows[self.description.end..tail_end]);
            let placed = |row: usize| {
                if row >= self.description.end && row < tail_end {
                    Some(tail_start + (row - self.description.end))
                } else {
                    (row < cut).then_some(row)
                }
            };
            charge = self.charge.and_then(placed);
            signature = self.signature.and_then(placed);
            summary = self.summary.and_then(placed);
        } else if page == 1 && kept.is_some() {
            rows = self.rows[..self.description.start].to_vec();
            rows.extend_from_slice(&self.rows[cut..self.description.end]);
        } else {
            rows = self.rows[..self.description.start].to_vec();
            let start = rows.len();
            rows.extend(extra);
            extra_rows = start..rows.len();
        }
        let right_aligned = self.footer.map(|row| {
            rows.push(self.rows[row].clone());
            rows.len() - 1
        });
        CardPage {
            rows,
            right_aligned,
            charge,
            charge_color: self.charge_color,
            signature,
            extra: extra_rows,
            continues,
            greyed: right_aligned.filter(|_| self.footer_greyed),
            summary,
            summary_capped: false,
        }
    }

    /// The page to draw for one item instance, turned by `turn`. Only the first
    /// page shows the summary field.
    pub fn instance_page(
        &self,
        turn: &mut ItemDetailPage,
        focus: Option<(u8, u8, u16)>,
        capacity: usize,
        instance: InstanceDetail,
    ) -> CardPage {
        self.page_of(capacity, instance, |pages| turn.resolve(focus, pages))
    }

    /// The page of an event's help window, turned by `turn`. The window opens at the first
    /// page, or at the augment page when `at_augments` is set and the instance has one.
    pub fn event_page(
        &self,
        turn: &mut ItemDetailPage,
        focus: Option<(u8, u8, u16)>,
        capacity: usize,
        instance: InstanceDetail,
        at_augments: bool,
    ) -> CardPage {
        let at_augments = at_augments && !instance.page.is_empty();
        self.page_of(capacity, instance, |pages| {
            let opening = if at_augments { pages - 1 } else { 0 };
            turn.resolve_from(focus, pages, opening)
        })
    }

    /// The page that `choose` picks from the card's page count.
    fn page_of(
        &self,
        capacity: usize,
        instance: InstanceDetail,
        choose: impl FnOnce(usize) -> usize,
    ) -> CardPage {
        let card = match &instance.summary {
            Some(summary) => self.with_summary(summary),
            None => self.clone(),
        };
        let index = choose(card.page_count(capacity, &instance.page));
        let mut page = card.page(index, capacity, instance.page);
        page.summary_capped = page.summary.is_some() && instance.summary_capped;
        page
    }
}

impl CardPage {
    /// Whether a window draws `row` at the right.
    pub fn right_aligns(&self, row: usize) -> bool {
        [
            self.right_aligned,
            self.charge,
            self.signature,
            self.summary,
        ]
        .contains(&Some(row))
    }

    /// How `row` breaks and sits in the card's column. The summary field keeps
    /// one line, so it sizes to its text at the card's right.
    pub fn row_layout(&self, row: usize) -> (LineBreak, AlignSelf) {
        if self.summary == Some(row) {
            (LineBreak::NoWrap, AlignSelf::FlexEnd)
        } else {
            (LineBreak::WordBoundary, AlignSelf::Auto)
        }
    }

    /// The colour of a row that the card does not draw in the text colour.
    pub fn row_color(&self, row: usize) -> Option<Color> {
        if self.summary == Some(row) {
            self.summary_capped.then_some(theme::RANK_CAP)
        } else if self.extra.contains(&row) {
            Some(AUGMENT_LINE)
        } else if self.charge == Some(row) {
            Some(self.charge_color)
        } else {
            (self.greyed == Some(row)).then_some(theme::MUTED)
        }
    }

    /// The row the page arrow shares: the last of the usage, summary, signature and
    /// item-level rows on this page.
    fn arrow_row(&self) -> Option<usize> {
        self.right_aligned
            .or(self.signature)
            .or(self.summary)
            .or(self.charge)
    }

    /// The rows of a window that draws no separate page arrow: the arrow
    /// follows [`Self::arrow_row`], or ends the card on a row of its own.
    pub fn rows_with_arrow(&self) -> Vec<String> {
        let mut rows = self.rows.clone();
        if self.continues {
            let arrow = crate::hud::chat_panel::PROMPT_MARKER;
            let last_right = self.arrow_row();
            match last_right.and_then(|row| rows.get_mut(row)) {
                Some(row) => {
                    row.push(' ');
                    row.push_str(arrow);
                }
                None => rows.push(arrow.to_string()),
            }
        }
        rows
    }

    /// The rows of a window that draws its page arrow over the bottom right
    /// corner: a blank last row keeps the arrow off the text of a page with no
    /// [`Self::arrow_row`].
    pub fn rows_under_arrow(&self) -> Vec<String> {
        let mut rows = self.rows.clone();
        if self.continues && self.arrow_row().is_none() {
            rows.push(" ".to_string());
        }
        rows
    }

    /// The row a window right-aligns once [`Self::rows_with_arrow`] adds the
    /// arrow.
    pub fn right_aligned_with_arrow(&self) -> Option<usize> {
        match self.arrow_row() {
            Some(row) => Some(row),
            None if self.continues => Some(self.rows.len()),
            None => None,
        }
    }
}

/// Which page of the focused item's description shows. The numpad Minus key
/// turns it (`request_turn`) through the item's pages and back to the first.
/// The page returns to the first when the focused item instance changes or
/// the Items window closes.
#[derive(Resource, Default, Debug)]
pub struct ItemDetailPage {
    page: usize,
    turn: bool,
    focus: Option<(u8, u8, u16)>,
}

impl ItemDetailPage {
    pub fn request_turn(&mut self) {
        self.turn = true;
    }

    /// Whether a turn waits for the next draw.
    pub fn turn_requested(&self) -> bool {
        self.turn
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The page to draw for `focus`, which has `pages` pages.
    pub fn resolve(&mut self, focus: Option<(u8, u8, u16)>, pages: usize) -> usize {
        self.resolve_from(focus, pages, 0)
    }

    /// [`Self::resolve`] for a card whose new focus opens at page `opening`.
    fn resolve_from(
        &mut self,
        focus: Option<(u8, u8, u16)>,
        pages: usize,
        opening: usize,
    ) -> usize {
        if self.focus != focus {
            self.focus = focus;
            self.page = opening;
        }
        let turn = std::mem::take(&mut self.turn);
        if self.page >= pages {
            self.page = 0;
        } else if turn {
            self.page = (self.page + 1) % pages.max(1);
        }
        self.page
    }
}

/// The page of the Equipment window's candidate card. It turns as
/// [`ItemDetailPage`] does and returns to the first when the window closes.
#[derive(Resource, Default, Debug)]
pub struct EquipmentDetailPage(pub ItemDetailPage);

/// The page of the item card in the Auction House, Delivery Box and Check windows. One of them is
/// open at a time.
#[derive(Resource, Default, Debug)]
pub struct WindowCardPage(pub ItemDetailPage);

/// A mask covering every job the scraped table knows reads "All Jobs" (unverified lead: the reference
/// prints it for bait and level-1 gear whose DAT lists all 22).
fn format_jobs(jobs_mask: u32) -> String {
    let every_job = (1..32u32)
        .filter(|bit| ffxi_vocab::job_names::abbrev(*bit as u16).is_some())
        .all(|bit| jobs_mask & (1 << bit) != 0);
    if jobs_mask == 0 || every_job {
        return ALL_JOBS.to_string();
    }
    // The *client item DAT* jobs field is 0-indexed (bit == job id), unlike LSB's
    // item_equipment.jobs which is 1-indexed (bit == job - 1). Verified: White
    // Belt (MNK-only, job 2) has DAT jobs 0x04 = bit 2. This consumes the DAT
    // mask, so do NOT apply the -1 used by equip_info::fits_job.
    // Bit 0 is JOB_NONE; real jobs are 1..=22 (canonical codes scraped from LSB).
    let parts: Vec<&str> = (1..32u32)
        .filter(|bit| jobs_mask & (1 << bit) != 0)
        .filter_map(|bit| ffxi_vocab::job_names::abbrev(bit as u16))
        .collect();
    if parts.is_empty() {
        ALL_JOBS.to_string()
    } else {
        parts.join("/")
    }
}

const ALL_JOBS: &str = "All Jobs";

const ALL_RACES: &str = "All Races";

const FISHING_SKILL: u8 = 48;

/// Skill categories take precedence over armor masks; shields and unknown masks keep a bare race line.
fn equipment_tag(s: &ItemStatic) -> String {
    if s.skill == FISHING_SKILL {
        return "(Fishing Tackle)".to_string();
    }
    if let Some(skill) = (s.skill != 0)
        .then(|| ffxi_vocab::skill_names::lookup(s.skill))
        .flatten()
    {
        return format!("({skill})");
    }
    observed_slot_tag(s.slot_mask).map_or_else(String::new, |slot| format!("[{slot}]"))
}

/// Dual-ear and dual-ring masks share one category. Unobserved masks retain the bare race line.
fn observed_slot_tag(slot_mask: u32) -> Option<&'static str> {
    match slot_mask {
        0x0010 => Some("Head"),
        0x0020 => Some("Body"),
        0x0040 => Some("Hands"),
        0x0080 => Some("Legs"),
        0x0100 => Some("Feet"),
        0x0200 => Some("Neck"),
        0x0400 => Some("Waist"),
        0x1800 => Some("Ear"),
        0x6000 => Some("Ring"),
        0x8000 => Some("Back"),
        _ => None,
    }
}

/// The race line, one entry per mask. The words are the 14 race strings of the client table
/// ROM/97/40.DAT, and every equipment mask in the item DATs is one of them.
fn format_races(races_mask: u16) -> String {
    // The item DAT races field is 1-indexed by race id (bit 0 = race None):
    // Hume M/F = bits 1/2, Elvaan M/F = 3/4, Taru M/F = 5/6, Mithra = 7, Galka = 8.
    // Checked against the DAT of an identified retail-2026 install: Mithran Gaiters = 0x0080 (bit 7), Galkan Sandals =
    // 0x0100 (bit 8). "All races" is 0x01FE (bits 1..=8), not 0.
    match races_mask {
        0x012A => "All \u{2642}",
        0x00D4 => "All \u{2640}",
        0x0006 => "H",
        0x0002 => "H\u{2642}",
        0x0004 => "H\u{2640}",
        0x0018 => "E",
        0x0008 => "E\u{2642}",
        0x0010 => "E\u{2640}",
        0x0060 => "T",
        0x0020 => "T\u{2642}",
        0x0040 => "T\u{2640}",
        0x0080 => "M",
        0x0100 => "G",
        _ => ALL_RACES,
    }
    .to_string()
}

/// Defaults to Manual: the baseline reference (Config Inventory Sort OFF) lists
/// the bag in slot order and never sorts on its own.
/// `auto` turns on once the Auto prompt is answered Yes. `cursor` is the
/// Options row the box reopens on: Auto first, then the last row used.
///
/// `order` is the Inventory display order as slot indices. The reference
/// keeps it client-side and per character across relogs; Auto Yes under
/// Sort Type 1 rewrites it and Manual moves edit it
/// (docs/items-auto-sort-observations.md). Empty means slot order. The kuluu
/// crate loads and saves it per character.
///
/// `auto_pending` is set by an Auto Yes from either input path.
/// [`apply_items_auto_order`] applies the configured Sort Type and clears it.
#[derive(Resource, Debug, Clone, Default)]
pub struct SortOptions {
    pub auto: bool,
    pub cursor: SortOptionId,
    pub order: Vec<u8>,
    pub auto_pending: bool,
    /// The window key steps through the bag panes before the Options box. The
    /// reference does not; [`crate::hud::item_bag_tabs::ItemBagTabsPlugin`]
    /// sets it.
    pub window_key_cycles_bags: bool,
}

/// Which pane of the Items window has keyboard focus. The item list owns focus
/// by default; the "Select active window" key (`Action::SelectActiveWindow`)
/// moves it into the sort-options box so Auto / Manual become navigable
/// (see [`crate::hud::item_screen::select_active_window`]), and NavLeft /
/// NavCancel returns to the list.
///
/// The sort cursor only exists while the sort box has focus, and it is always
/// a valid `SortOptionId` — the invariant lives in this type rather than in a
/// (bool, usize) pair every caller must keep in sync.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemMenuFocus {
    #[default]
    List,
    Sort(SortOptionId),
    /// The "Sort items?" prompt Auto opens; `yes` is the Commands cursor.
    SortConfirm {
        yes: bool,
    },
    /// Manual's move mode: the list owns the cursor ("Select item to move.").
    /// `picked` is the inventory slot Enter picked; the next Enter inserts it
    /// at the cursor row.
    Move {
        picked: Option<u8>,
    },
    /// Done in the Option box of the Treasure Pool, which draws in the place of the sort box.
    PoolDone,
}

impl ItemMenuFocus {
    /// Whether a box beside the list has the keys.
    pub fn beside_list(&self) -> bool {
        self.sort_focused() || *self == Self::PoolDone
    }

    /// Whether the Options box (or its Auto prompt) owns the keys.
    pub fn sort_focused(&self) -> bool {
        matches!(self, Self::Sort(_) | Self::SortConfirm { .. })
    }

    /// The sort option under the cursor, if the sort box has focus.
    pub fn sort_selection(&self) -> Option<SortOptionId> {
        match *self {
            Self::Sort(id) => Some(id),
            _ => None,
        }
    }

    /// Move focus into the sort box with the cursor on `id` (keyboard entry
    /// lands on the currently active mode; mouse hover lands on the hovered
    /// row).
    pub fn enter_sort(&mut self, id: SortOptionId) {
        *self = Self::Sort(id);
    }

    /// Return focus to the item list.
    pub fn exit_sort(&mut self) {
        *self = Self::List;
    }
}

/// Rows of the Items window's Options box, in reference order (docs/items-window-observations.md) (Auto, Manual,
/// Recycle Bin). Recycle Bin is not a sort mode: confirming it browses the
/// recycle-bin container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOptionId {
    #[default]
    Auto,
    Manual,
    RecycleBin,
}

pub const SORT_OPTIONS: &[SortOptionId] = &[
    SortOptionId::Auto,
    SortOptionId::Manual,
    SortOptionId::RecycleBin,
];

impl SortOptions {
    /// The `SortOptionId` currently in effect.
    pub fn active(&self) -> SortOptionId {
        if self.auto {
            SortOptionId::Auto
        } else {
            SortOptionId::Manual
        }
    }
}

/// Apply a sort choice (mouse path). Auto orders the list by category and id
/// (see `menu::inventory_rows`); Manual shows raw inventory order. Returns
/// whether a sort mode changed hands; Recycle Bin leaves the mode alone.
pub fn apply_sort_option(sort: &mut SortOptions, id: SortOptionId) -> bool {
    match id {
        SortOptionId::Auto => {
            sort.auto = true;
            true
        }
        SortOptionId::Manual => {
            sort.auto = false;
            true
        }
        SortOptionId::RecycleBin => false,
    }
}

/// A keypress routed to the sort box while it has focus. `Other` is any key
/// not bound to sort-box navigation; it must still reach [`sort_pane_key`] so
/// the box swallows it instead of letting it leak into list navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortPaneKey {
    Up,
    Down,
    Confirm,
    Exit,
    Other,
}

/// Handle one keypress while the Options box or its Auto prompt has focus.
/// Options: Up/Down wrap through
/// [`SORT_OPTIONS`]; Confirm on Auto opens the prompt on No, on Manual enters
/// move mode, on Recycle Bin is reported for the caller to open the bin; Exit
/// returns to the list. Prompt: Up/Down toggle Yes/No; Yes sorts and returns
/// to the list, No or Exit return to Options on Auto. Returns the option that
/// took effect: `Auto` after Yes, `Manual` on entering move mode, `RecycleBin`.
pub fn sort_pane_key(
    focus: &mut ItemMenuFocus,
    sort: &mut SortOptions,
    key: SortPaneKey,
) -> Option<SortOptionId> {
    match *focus {
        ItemMenuFocus::Sort(cursor) => match key {
            SortPaneKey::Up | SortPaneKey::Down => {
                let next = step_sort_option(cursor, if key == SortPaneKey::Up { -1 } else { 1 });
                sort.cursor = next;
                focus.enter_sort(next);
                None
            }
            SortPaneKey::Confirm => match cursor {
                SortOptionId::Auto => {
                    *focus = ItemMenuFocus::SortConfirm { yes: false };
                    None
                }
                SortOptionId::Manual => {
                    *focus = ItemMenuFocus::Move { picked: None };
                    Some(SortOptionId::Manual)
                }
                SortOptionId::RecycleBin => Some(SortOptionId::RecycleBin),
            },
            SortPaneKey::Exit => {
                focus.exit_sort();
                None
            }
            SortPaneKey::Other => None,
        },
        ItemMenuFocus::SortConfirm { yes } => match key {
            SortPaneKey::Up | SortPaneKey::Down => {
                *focus = ItemMenuFocus::SortConfirm { yes: !yes };
                None
            }
            SortPaneKey::Confirm if yes => {
                sort.auto = true;
                sort.auto_pending = true;
                focus.exit_sort();
                Some(SortOptionId::Auto)
            }
            SortPaneKey::Confirm | SortPaneKey::Exit => {
                focus.enter_sort(SortOptionId::Auto);
                None
            }
            SortPaneKey::Other => None,
        },
        ItemMenuFocus::List | ItemMenuFocus::Move { .. } | ItemMenuFocus::PoolDone => None,
    }
}

/// Step `delta` rows through [`SORT_OPTIONS`], wrapping at both ends.
fn step_sort_option(id: SortOptionId, delta: isize) -> SortOptionId {
    let len = SORT_OPTIONS.len() as isize;
    let pos = SORT_OPTIONS.iter().position(|&o| o == id).unwrap_or(0) as isize;
    SORT_OPTIONS[(pos + delta).rem_euclid(len) as usize]
}

/// Emitted when the user activates a sort option, so the client sends the
/// server ITEM_STACK request. `container` is the LSB CONTAINER_ID to sort.
#[derive(Message, Debug, Clone, Copy)]
pub struct InventorySortRequested {
    pub container: u8,
}

/// Config > Gameplay > Inventory. `enabled` is the Sort row and `kind` the
/// Type row. The host writes it from the character's stored values.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemAutoSort {
    pub enabled: bool,
    pub kind: ItemSortType,
}

/// Type 1 re-sorts the Items list on Auto Yes and when an item arrives with
/// Sort ON. Type 2 sends the same request but leaves the list as it is
/// (docs/items-auto-sort-observations.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ItemSortType {
    #[default]
    One,
    Two,
}

/// Items sort state: arrival detection, DAT sort values, Auto Yes policy.
/// The Items menu owns the list and its input; this plugin owns only the
/// display order those inputs request.
pub struct ItemAutoSortPlugin;

impl Plugin for ItemAutoSortPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InventoryArrivals>()
            .init_resource::<ItemSortValues>()
            .add_systems(
                Update,
                (
                    prepare_item_sort_values,
                    apply_items_auto_order,
                    sort_arriving_items_system,
                )
                    .chain(),
            );
    }
}

/// Item DAT sort values for the items of every container, keyed by item id. `None`
/// records an item the DAT has no value for.
///
/// The reference's Type 1 order is ascending DAT sort value, then item id
/// (docs/items-auto-sort-observations.md). Equipment uses the same value.
#[derive(Resource, Debug, Default)]
pub struct ItemSortValues {
    values: std::collections::HashMap<u16, Option<u16>>,
}

impl ItemSortValues {
    /// Sort key for `item`. Without a DAT value it falls back to an
    /// approximate value for the item's id range, so usable items lead,
    /// then weapons, armor and everything else.
    pub fn key(&self, item: u16) -> (u16, u16) {
        let value = self
            .values
            .get(&item)
            .copied()
            .flatten()
            .unwrap_or_else(|| match super::menu::item_auto_sort_key(item).0 {
                0 => 200,
                super::menu::SORT_GROUP_WEAPON => 10_000,
                super::menu::SORT_GROUP_ARMOR => 50_000,
                _ => 65_000,
            });
        (value, item)
    }

    #[cfg(test)]
    pub(crate) fn insert(&mut self, item: u16, value: Option<u16>) {
        self.values.insert(item, value);
    }
}

/// Reads DAT sort values for container items not yet looked up. Waits while
/// the item DAT is unavailable; [`ItemSortValues::key`] falls back meanwhile.
fn prepare_item_sort_values(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    root: Option<Res<super::item_dat_root::ItemDatRoot>>,
    cache: Option<ResMut<super::item_dat_root::ItemIconCache>>,
    mut sort_values: ResMut<ItemSortValues>,
) {
    let (Some(root), Some(mut cache)) = (root, cache) else {
        return;
    };
    if !scene.is_changed() {
        return;
    }
    let mut missing: Vec<u16> = scene
        .snapshot
        .containers
        .iter()
        .flat_map(|bag| &bag.items)
        .map(|item| item.item_no)
        .filter(|id| !sort_values.values.contains_key(id))
        .collect();
    if missing.is_empty() {
        return;
    }
    let Some(table) = cache.table(&root) else {
        return;
    };
    missing.sort_unstable();
    missing.dedup();
    for id in missing {
        sort_values.values.insert(id, table.sort_value(id));
    }
}

/// Applies an Auto Yes: Type 1 rewrites the display order to
/// [`super::menu::items_auto_order`]; Type 2 keeps it. The ITEM_STACK
/// request goes out from the input path that answered the prompt.
pub fn apply_items_auto_order(
    auto_sort: Option<Res<ItemAutoSort>>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    sort_values: Res<ItemSortValues>,
    mut sort: ResMut<SortOptions>,
) {
    if !sort.auto_pending {
        return;
    }
    sort.auto_pending = false;
    let kind = auto_sort.map(|a| a.kind).unwrap_or_default();
    if kind == ItemSortType::One {
        sort.order = super::menu::items_auto_order(&scene.snapshot, &sort_values);
    }
}

/// The Inventory as last seen in a zone, to tell an arriving item from a
/// repeated snapshot. `None` until the first look after a zone change. No
/// look counts until the login load is complete: the server sends the worn
/// items ahead of the rest of the bag, and the reference keeps every item at
/// its slot position
/// (docs/scorecard-unverified-rows-implement-084c-w540-20261225.json).
#[derive(Resource, Debug, Default)]
pub struct InventoryArrivals {
    seen: Option<Vec<(u8, u16, u32)>>,
}

pub fn drain_inventory_arrivals(mut arrivals: ResMut<InventoryArrivals>) {
    *arrivals = InventoryArrivals::default();
}

/// Whether `now` holds an item or a quantity that `before` did not.
fn item_arrived(before: &[(u8, u16, u32)], now: &[(u8, u16, u32)]) -> bool {
    now.iter().any(|&(index, item, quantity)| {
        !before
            .iter()
            .any(|&(i, n, q)| i == index && n == item && q >= quantity)
    })
}

/// Puts each item that landed in a new slot last in the display order. An empty
/// order means slot order, so it is written out only when an arrival would not
/// already be last by slot. The reference lists an item moved in from the Mog
/// Safe last (docs/mogsafe-order-survey-8d0c-w85-20261208.json).
fn append_arrivals_to_order(
    order: &mut Vec<u8>,
    before: &[(u8, u16, u32)],
    now: &[(u8, u16, u32)],
    vacated: &[u8],
) {
    let arrived: Vec<u8> = now
        .iter()
        .map(|&(index, ..)| index)
        .filter(|index| !before.iter().any(|&(i, ..)| i == *index))
        .collect();
    if arrived.is_empty() {
        return;
    }
    if order.is_empty() {
        let kept: Vec<u8> = before
            .iter()
            .map(|&(index, ..)| index)
            .filter(|index| !vacated.contains(index))
            .collect();
        let last = kept.iter().copied().max().unwrap_or(0);
        if arrived.iter().all(|&index| index > last) {
            return;
        }
        let mut seeded = kept;
        seeded.sort_unstable();
        *order = seeded;
    }
    for index in arrived {
        if !order.contains(&index) {
            order.push(index);
        }
    }
}

/// Inventory Sort ON: each item arrival sends ITEM_STACK (c2s 0x03A), and
/// Type 1 also rewrites the display order to the Auto order. With Sort OFF
/// the new item follows the saved order, at the end of the list, also when
/// it lands in a slot an earlier merge emptied
/// (docs/items-auto-sort-observations.md).
///
/// The reference sends the request about 0.4 s after the arrival; this sends
/// it on the frame the arrival shows. The Inventory is not compared during an
/// event, because the transport refuses ITEM_STACK there; the arrival is
/// handled when the event ends.
pub fn sort_arriving_items_system(
    auto_sort: Option<Res<ItemAutoSort>>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    sort_values: Res<ItemSortValues>,
    mut arrivals: ResMut<InventoryArrivals>,
    mut sort: ResMut<SortOptions>,
    mut sort_req: MessageWriter<InventorySortRequested>,
) {
    const CONTAINER: u8 = ffxi_proto::map::container::LOC_INVENTORY;
    if !scene.is_changed() {
        return;
    }
    let snap = &scene.snapshot;
    if snap.stage != kuluu_snapshot::Stage::InZone
        || snap.dialog.is_some()
        || !snap.inventory_initial_load_complete
    {
        return;
    }
    let Some(items) = snap.container(CONTAINER).map(|c| c.items.as_slice()) else {
        return;
    };
    let now: Vec<(u8, u16, u32)> = items
        .iter()
        .map(|s| (s.index, s.item_no, s.quantity))
        .collect();
    let Some(before) = arrivals.seen.replace(now.clone()) else {
        return;
    };
    // A slot that empties leaves the display order, so a later item in that
    // slot is appended like any arrival. Observed after an Auto merge; drops
    // and uses are assumed to behave the same.
    let vacated: Vec<u8> = before
        .iter()
        .map(|&(index, ..)| index)
        .filter(|&index| !now.iter().any(|&(i, ..)| i == index))
        .collect();
    if sort.order.iter().any(|slot| vacated.contains(slot)) {
        sort.order.retain(|slot| !vacated.contains(slot));
    }
    append_arrivals_to_order(&mut sort.order, &before, &now, &vacated);
    let auto_sort = auto_sort.map(|auto_sort| *auto_sort).unwrap_or_default();
    if !auto_sort.enabled || !item_arrived(&before, &now) {
        return;
    }
    if auto_sort.kind == ItemSortType::One {
        sort.order = super::menu::items_auto_order(snap, &sort_values);
    }
    sort_req.write(InventorySortRequested {
        container: CONTAINER,
    });
}

pub fn item_detail_open(mode: &InputMode) -> bool {
    match mode.menu_presentation() {
        InputMode::Menu(stack) => stack
            .current()
            .map(|l| matches!(l.kind, MenuKind::Items))
            .unwrap_or(false),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Card line widths measured in the reference at 1280x720.
    #[test]
    fn card_lines_lay_out_near_the_reference_width() {
        use kuluu_render_ui::ui_style::text_size;
        for (line, reference) in [
            ("A fishing rod made of willowwood.", 268.0),
            ("(Fishing Tackle)All Races", 199.0),
            ("Hume M boots", 108.0),
            ("Lv.1 All Jobs", 101.0),
        ] {
            let width = kuluu_render_ui::ui_font::list_text_width_px(line, text_size::LIST.pt())
                + text_size::LIST_ROW_TRACKING_PX * line.chars().count() as f32;
            assert!(
                (0.9..=1.1).contains(&(width / reference)),
                "{line}: {width}"
            );
        }
    }

    fn slot(index: u8, item_no: u16, quantity: u32) -> kuluu_snapshot::InventoryItem {
        kuluu_snapshot::InventoryItem {
            container: ffxi_proto::map::container::LOC_INVENTORY,
            index,
            item_no,
            quantity,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        }
    }

    fn one_row_card() -> DetailCard {
        DetailCard {
            rows: vec!["DEF:2".to_string()],
            description: 0..1,
            ..Default::default()
        }
    }

    #[test]
    fn the_first_page_ends_with_the_bracketed_summary_in_the_cap_tint() {
        let instance = InstanceDetail {
            summary: Some("Type:A/Rank:30[30]/NextRP:0".to_string()),
            summary_capped: true,
            page: vec!["[1]Attack+5 ".to_string()],
        };
        let card = one_row_card();
        let mut turn = ItemDetailPage::default();
        let focus = Some((0, 1, 12448));
        let page = card.instance_page(&mut turn, focus, 11, instance.clone());
        assert_eq!(page.rows, ["DEF:2", "<Type:A/Rank:30[30]/NextRP:0>"]);
        assert!(page.continues && page.right_aligns(1) && !page.right_aligns(0));
        assert_eq!(page.row_layout(1), (LineBreak::NoWrap, AlignSelf::FlexEnd));
        assert_eq!(
            page.row_layout(0),
            (LineBreak::WordBoundary, AlignSelf::Auto)
        );
        assert_eq!(page.row_color(1), Some(theme::RANK_CAP));
        assert_eq!(
            page.rows_with_arrow()[1],
            format!(
                "<Type:A/Rank:30[30]/NextRP:0> {}",
                crate::hud::chat_panel::PROMPT_MARKER
            )
        );
        assert_eq!(page.right_aligned_with_arrow(), Some(1));
        assert_eq!(page.row_color(0), None);
        turn.request_turn();
        let page = card.instance_page(&mut turn, focus, 11, instance.clone());
        assert_eq!(page.rows, ["[1]Attack+5 "]);
        assert_eq!(page.summary, None);
        assert_eq!(page.row_color(0), Some(AUGMENT_LINE));
        let below_cap = InstanceDetail {
            summary_capped: false,
            ..instance
        };
        let page = card.instance_page(&mut ItemDetailPage::default(), focus, 11, below_cap);
        assert_eq!(page.row_color(1), None);
    }

    #[test]
    fn an_event_card_opens_at_its_augment_page_only_on_request() {
        let card = DetailCard {
            rows: vec!["DMG:1".into()],
            description: 0..1,
            ..Default::default()
        };
        let augmented = InstanceDetail {
            page: vec!["[1]Attack+5".into()],
            ..Default::default()
        };
        let focus = Some((0, 0, 4181));
        let rows = |instance: &InstanceDetail, at_augments| {
            let mut turn = ItemDetailPage::default();
            card.event_page(&mut turn, focus, 11, instance.clone(), at_augments)
                .rows
        };
        assert_eq!(rows(&augmented, false), ["DMG:1"]);
        assert_eq!(rows(&augmented, true), ["[1]Attack+5"]);
        assert_eq!(rows(&InstanceDetail::default(), true), ["DMG:1"]);

        let mut turn = ItemDetailPage::default();
        for shown in ["[1]Attack+5", "DMG:1", "[1]Attack+5"] {
            let page = card.event_page(&mut turn, focus, 11, augmented.clone(), true);
            assert_eq!(page.rows, [shown], "the key turns on and wraps");
            turn.request_turn();
        }
    }

    #[test]
    fn the_page_turns_only_with_a_continuation_and_resets_on_a_new_focus() {
        let cap = Some((0, 5, 12448));
        let mut page = ItemDetailPage::default();
        assert_eq!(page.resolve(cap, 2), 0);
        page.request_turn();
        assert_eq!(page.resolve(cap, 2), 1);
        assert_eq!(page.resolve(cap, 2), 1, "no turn without a press");
        page.request_turn();
        assert_eq!(page.resolve(cap, 2), 0);
        page.request_turn();
        assert_eq!(page.resolve(cap, 2), 1);
        assert_eq!(page.resolve(Some((0, 6, 12448)), 2), 0, "another slot");
        page.request_turn();
        assert_eq!(page.resolve(Some((0, 6, 12448)), 1), 0, "no second page");
        page.request_turn();
        assert_eq!(page.resolve(Some((0, 6, 12448)), 2), 1);
        page.reset();
        assert_eq!(page.resolve(Some((0, 6, 12448)), 2), 0, "window closed");
    }

    #[test]
    fn the_augment_page_keeps_the_equipment_header() {
        let card = detail_card(&ItemDetail {
            static_: Some(ItemStatic {
                description: "DEF:2".into(),
                slot_mask: 0x0010,
                races_mask: 0x01FE,
                jobs_mask: 1 << 1,
                level: 1,
                ..Default::default()
            }),
            ..Default::default()
        });
        assert_eq!(card.page_count(11, &["HP+11".into()]), 2);
        let page = card.page(1, 11, vec!["HP+11".into()]);
        assert_eq!(page.rows, ["[Head]All Races", "HP+11"]);
        assert_eq!(page.extra, 1..2);
        assert_eq!(page.right_aligned, None);
    }

    #[test]
    fn an_arrival_is_a_new_slot_or_a_larger_stack() {
        let before = [(1, 4096, 3), (2, 640, 1)];
        assert!(!item_arrived(&before, &before));
        assert!(!item_arrived(&before, &[(1, 4096, 2), (2, 640, 1)]));
        assert!(!item_arrived(&before, &[(2, 640, 1)]));
        assert!(item_arrived(&before, &[(1, 4096, 4), (2, 640, 1)]));
        assert!(item_arrived(
            &before,
            &[(1, 4096, 3), (2, 640, 1), (3, 642, 1)]
        ));
        assert!(item_arrived(&before, &[(1, 4097, 3), (2, 640, 1)]));
    }

    fn arrival_app(auto_sort: ItemAutoSort) -> App {
        let mut app = App::new();
        app.add_message::<InventorySortRequested>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<InventoryArrivals>()
            .init_resource::<ItemSortValues>()
            .init_resource::<SortOptions>()
            .insert_resource(auto_sort)
            .add_systems(Update, sort_arriving_items_system);
        set_inventory(&mut app, &[slot(1, 12631, 1), slot(2, 640, 1)]);
        app.update();
        app
    }

    fn set_inventory(app: &mut App, items: &[kuluu_snapshot::InventoryItem]) {
        let mut scene = app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>();
        scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
        scene.snapshot.inventory_initial_load_complete = true;
        scene.snapshot.containers = vec![kuluu_snapshot::ContainerView {
            id: ffxi_proto::map::container::LOC_INVENTORY,
            capacity: 30,
            items: items.to_vec(),
        }];
    }

    fn sort_requests(app: &mut App) -> usize {
        app.world_mut()
            .resource_mut::<Messages<InventorySortRequested>>()
            .drain()
            .count()
    }

    /// The server sends the worn items first and marks the load complete after
    /// the rest of the bag.
    fn login_app() -> App {
        let mut app = arrival_app(ItemAutoSort::default());
        app.insert_resource(InventoryArrivals::default());
        set_inventory(&mut app, &[slot(5, 12631, 1)]);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .inventory_initial_load_complete = false;
        app.update();
        set_inventory(
            &mut app,
            &[slot(1, 640, 1), slot(3, 4096, 1), slot(5, 12631, 1)],
        );
        app.update();
        app
    }

    fn order_of(app: &App) -> Vec<u8> {
        app.world().resource::<SortOptions>().order.clone()
    }

    #[test]
    fn the_login_load_leaves_worn_items_at_their_slots() {
        let app = login_app();
        assert!(
            order_of(&app).is_empty(),
            "slot order: {:?}",
            order_of(&app)
        );
    }

    #[test]
    fn after_login_an_arrival_goes_last_and_a_vacated_slot_leaves() {
        let mut app = login_app();
        let bag = [
            slot(1, 640, 1),
            slot(2, 4098, 1),
            slot(3, 4096, 1),
            slot(5, 12631, 1),
        ];
        set_inventory(&mut app, &bag);
        app.update();
        assert_eq!(order_of(&app), [1, 3, 5, 2]);
        set_inventory(&mut app, &[bag[0], bag[1], bag[3]]);
        app.update();
        assert_eq!(order_of(&app), [1, 5, 2]);
        // A zone change forgets what was seen; the order stays.
        app.insert_resource(InventoryArrivals::default());
        set_inventory(&mut app, &[bag[0], bag[1], bag[3]]);
        app.update();
        assert_eq!(order_of(&app), [1, 5, 2]);
    }

    /// Tunic, Copper Ore, then a Fire Crystal arriving in slot 3.
    fn crystal_arrives(app: &mut App) {
        set_inventory(app, &[slot(1, 12631, 1), slot(2, 640, 1), slot(3, 4096, 1)]);
        app.update();
    }

    #[test]
    fn sort_on_type_1_sorts_the_list_and_asks_the_server_on_arrival() {
        let mut app = arrival_app(ItemAutoSort {
            enabled: true,
            kind: ItemSortType::One,
        });
        assert_eq!(sort_requests(&mut app), 0, "the first look is no arrival");
        crystal_arrives(&mut app);
        assert_eq!(sort_requests(&mut app), 1);
        assert_eq!(app.world().resource::<SortOptions>().order, [3, 1, 2]);
        app.update();
        assert_eq!(sort_requests(&mut app), 0, "one request for one arrival");
    }

    /// Sort values from the 30261102_0 item DAT for the zdd.72 fixture.
    fn fixture_values() -> ItemSortValues {
        let mut values = ItemSortValues::default();
        for (item, value) in [
            (4096, 0),
            (4098, 0),
            (605, 200),
            (4112, 200),
            (16465, 10199),
            (17284, 12272),
            (21272, 11499),
            (28652, 50099),
            (12631, 50299),
            (536, 65000),
            (856, 65000),
        ] {
            values.insert(item, Some(value));
        }
        values
    }

    #[test]
    fn the_sort_key_is_the_dat_value_then_the_item_id() {
        let values = fixture_values();
        let mut ids = [
            856u16, 12631, 4112, 28652, 17284, 605, 21272, 4098, 536, 16465, 4096,
        ];
        ids.sort_by_key(|&id| values.key(id));
        // docs/items-auto-sort-observations.md: Pickaxe after the crystals,
        // Troll Gun before Chakram, the shield before the tunic.
        assert_eq!(
            ids,
            [4096, 4098, 605, 4112, 16465, 21272, 17284, 28652, 12631, 536, 856]
        );
        // Without a DAT value an item falls back to its id range.
        assert_eq!(values.key(4413), (200, 4413));
        assert_eq!(values.key(17174), (10_000, 17174));
        assert_eq!(values.key(13005), (50_000, 13005));
        assert_eq!(values.key(1126), (65_000, 1126));
        let mut values = values;
        values.insert(1126, None);
        assert_eq!(values.key(1126), (65_000, 1126));
    }

    fn auto_yes_app(kind: ItemSortType) -> App {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .insert_resource(fixture_values())
            .insert_resource(ItemAutoSort {
                enabled: false,
                kind,
            })
            .insert_resource(SortOptions {
                order: vec![2, 1],
                auto_pending: true,
                ..Default::default()
            })
            .add_systems(Update, apply_items_auto_order);
        // Slots: Chakram, Troll Gun, Pickaxe, Fire Crystal.
        set_inventory(
            &mut app,
            &[
                slot(1, 17284, 1),
                slot(2, 21272, 1),
                slot(3, 605, 1),
                slot(4, 4096, 8),
            ],
        );
        app.update();
        app
    }

    #[test]
    fn auto_yes_under_type_1_writes_the_dat_order() {
        let app = auto_yes_app(ItemSortType::One);
        let sort = app.world().resource::<SortOptions>();
        assert_eq!(sort.order, [4, 3, 2, 1]);
        assert!(!sort.auto_pending);
    }

    #[test]
    fn auto_yes_under_type_2_keeps_the_display_order() {
        let app = auto_yes_app(ItemSortType::Two);
        let sort = app.world().resource::<SortOptions>();
        assert_eq!(sort.order, [2, 1]);
        assert!(!sort.auto_pending);
    }

    #[test]
    fn sort_on_type_2_asks_the_server_and_keeps_the_list() {
        let mut app = arrival_app(ItemAutoSort {
            enabled: true,
            kind: ItemSortType::Two,
        });
        crystal_arrives(&mut app);
        assert_eq!(sort_requests(&mut app), 1);
        assert!(app.world().resource::<SortOptions>().order.is_empty());
    }

    #[test]
    fn an_item_in_a_vacated_slot_is_appended() {
        let mut app = arrival_app(ItemAutoSort::default());
        app.world_mut().resource_mut::<SortOptions>().order = vec![2, 1];
        // A merge empties slot 1; the next item lands there.
        set_inventory(&mut app, &[slot(2, 640, 1)]);
        app.update();
        assert_eq!(app.world().resource::<SortOptions>().order, [2]);
        set_inventory(&mut app, &[slot(1, 4097, 1), slot(2, 640, 1)]);
        app.update();
        assert_eq!(app.world().resource::<SortOptions>().order, [2, 1]);
        assert_eq!(sort_requests(&mut app), 0);
    }

    #[test]
    fn an_item_arriving_before_the_last_slot_is_listed_last() {
        let mut app = arrival_app(ItemAutoSort::default());
        // The inventory holds slots 1 and 2; slot 5 fills, then slot 3.
        set_inventory(
            &mut app,
            &[slot(1, 12631, 1), slot(2, 640, 1), slot(5, 4096, 1)],
        );
        app.update();
        assert!(app.world().resource::<SortOptions>().order.is_empty());
        set_inventory(
            &mut app,
            &[
                slot(1, 12631, 1),
                slot(2, 640, 1),
                slot(3, 4097, 1),
                slot(5, 4096, 1),
            ],
        );
        app.update();
        assert_eq!(app.world().resource::<SortOptions>().order, [1, 2, 5, 3]);
        set_inventory(
            &mut app,
            &[
                slot(1, 12631, 1),
                slot(2, 640, 1),
                slot(3, 4097, 1),
                slot(4, 4098, 1),
                slot(5, 4096, 1),
            ],
        );
        app.update();
        assert_eq!(app.world().resource::<SortOptions>().order, [1, 2, 5, 3, 4]);
    }

    #[test]
    fn sort_off_sends_nothing_and_keeps_the_list() {
        let mut app = arrival_app(ItemAutoSort::default());
        crystal_arrives(&mut app);
        assert_eq!(sort_requests(&mut app), 0);
        assert!(app.world().resource::<SortOptions>().order.is_empty());
    }

    #[test]
    fn duration_text_uses_minutes_below_one_hour() {
        assert_eq!(duration_text(0), "0:00");
        assert_eq!(duration_text(8), "0:08");
        assert_eq!(duration_text(30), "0:30");
        assert_eq!(duration_text(1800), "30:00");
        assert_eq!(duration_text(3599), "59:59");
        assert_eq!(duration_text(3600), "1:00:00");
        assert_eq!(duration_text(86_400), "24:00:00");
        assert_eq!(duration_text(82_557), "22:55:57");
    }

    fn charged_detail(
        charges: Option<u8>,
        max: Option<u8>,
        recast: Option<(u32, u32)>,
    ) -> ItemDetail {
        ItemDetail {
            static_: Some(ItemStatic {
                max_charges: max,
                ..Default::default()
            }),
            charges_remaining: charges,
            recast,
            ..Default::default()
        }
    }

    #[test]
    fn charge_line_none_for_non_charged_item() {
        // No live charges (extdata header not 0x01) => no line.
        assert_eq!(
            format_charge_line(&charged_detail(None, Some(1), Some((0, 86_400)))),
            None
        );
    }

    #[test]
    fn charge_line_ready_item_zero_countdown() {
        assert_eq!(
            format_charge_line(&charged_detail(Some(1), Some(1), Some((0, 86_400)))),
            Some("<1/1 0:00/[24:00:00, 0:00]>".to_string())
        );
    }

    #[test]
    fn charge_line_on_cooldown_shows_live_countdown() {
        assert_eq!(
            format_charge_line(&charged_detail(Some(1), Some(1), Some((82_557, 86_400)))),
            Some("<1/1 22:55:57/[24:00:00, 0:00]>".to_string())
        );
    }

    #[test]
    fn charge_line_multi_charge_partial() {
        assert_eq!(
            format_charge_line(&charged_detail(Some(2), Some(3), Some((0, 1800)))),
            Some("<2/3 0:00/[30:00, 0:00]>".to_string())
        );
    }

    #[test]
    fn charge_line_colour_follows_the_charge_count_only() {
        for (charges, recast, color, line) in [
            (3, 0, theme::TIMER, "<3/3 0:00/[15:00, 0:00]>"),
            (3, 600, theme::TIMER, "<3/3 10:00/[15:00, 0:00]>"),
            (2, 0, theme::TEXT, "<2/3 0:00/[15:00, 0:00]>"),
            (2, 600, theme::TEXT, "<2/3 10:00/[15:00, 0:00]>"),
            (0, 600, theme::TIMER_EMPTY, "<0/3 0:00/[15:00, 0:00]>"),
        ] {
            let detail = charged_detail(Some(charges), Some(3), Some((recast, 900)));
            let card = detail_card(&detail);
            assert_eq!(card.rows[card.charge.expect("charge row")], line);
            let page = card.page(0, crate::hud::style::DETAIL_ROWS, Vec::new());
            assert_eq!(page.charge_color, color, "{line}");
        }
    }

    #[test]
    fn detail_card_marks_the_charge_row_and_the_equipment_footer() {
        let card = detail_card(&ItemDetail {
            static_: Some(ItemStatic {
                description: "DMG:2 Delay:280\nEnchantment: Costume".into(),
                slot_mask: 0x0003,
                races_mask: 0x01FE,
                level: 1,
                max_charges: Some(1),
                recast_base: Some(3600),
                equip_delay: Some(30),
                item_level: 119,
                ..Default::default()
            }),
            charges_remaining: Some(1),
            recast: Some((0, 3600)),
            equip_delay: Some((30, 30)),
            ..Default::default()
        });
        let charge = card.charge.expect("charge row");
        assert_eq!(card.rows[charge], "<1/1 0:30/[1:00:00, 0:30]>");
        assert_eq!(card.footer, Some(card.rows.len() - 1));
        assert_eq!(card.rows[card.footer.unwrap()], "<Item Level:119>");
        let page = card.page(0, crate::hud::style::DETAIL_ROWS, Vec::new());
        assert_eq!(page.charge, Some(charge));
        assert_eq!(page.right_aligned, card.footer);
    }

    /// The void grey is a static lead, not observed
    /// (docs/einherjar-entry-research-20261202.md).
    #[test]
    fn unobserved_void_exdata_line_greys_the_footer_row() {
        for greyed in [false, true] {
            let card = detail_card(&ItemDetail {
                static_: Some(ItemStatic {
                    description: "A sand-filled hourglass.".into(),
                    ..Default::default()
                }),
                help_line: Some("<DynamisSan : 2026, Nov. 29 17:23:20>".into()),
                help_line_greyed: greyed,
                ..Default::default()
            });
            let page = card.page(0, crate::hud::style::DETAIL_ROWS, Vec::new());
            assert_eq!(page.right_aligned, Some(1));
            assert_eq!(page.greyed, greyed.then_some(1));
        }
    }

    /// The Hatchling Shield footer of result item5inf in
    /// docs/static-alias-sample-survey-8d0c-w58-20261208.json.
    #[test]
    fn charge_line_of_a_ready_unequipped_day_recast_item() {
        let mut detail = charged_detail(Some(1), Some(1), Some((0, 86_400)));
        detail.equip_delay = Some((30, 30));
        assert_eq!(
            format_charge_line(&detail),
            Some("<1/1 0:30/[24:00:00, 0:30]>".to_string())
        );
    }

    #[test]
    fn charge_line_shows_the_larger_of_recast_and_equip_delay() {
        let mut detail = charged_detail(Some(1), Some(1), Some((0, 3600)));
        detail.equip_delay = Some((30, 30));
        assert_eq!(
            format_charge_line(&detail),
            Some("<1/1 0:30/[1:00:00, 0:30]>".to_string())
        );
        detail.recast = Some((120, 3600));
        assert_eq!(
            format_charge_line(&detail),
            Some("<1/1 2:00/[1:00:00, 0:30]>".to_string())
        );
        detail.equip_delay = Some((0, 30));
        detail.recast = Some((0, 3600));
        assert_eq!(
            format_charge_line(&detail),
            Some("<1/1 0:00/[1:00:00, 0:30]>".to_string())
        );
    }

    #[test]
    fn jobs_all_when_unrestricted() {
        assert_eq!(format_jobs(0), "All Jobs");
        let every: u32 = (1..32u32)
            .filter(|bit| ffxi_vocab::job_names::abbrev(*bit as u16).is_some())
            .fold(0, |m, bit| m | (1 << bit));
        assert_eq!(format_jobs(every), "All Jobs");
        assert_eq!(
            format_jobs(every | 1),
            "All Jobs",
            "the JOB_NONE bit is ignored"
        );

        // The client item DAT jobs field is 0-indexed (bit == job id).
        // bit 1 = WAR (job 1), bit 2 = MNK (job 2) — White Belt's DAT jobs is
        // 0x04 = bit 2 = MNK. bit 4 = BLM (job 4).
        assert_eq!(format_jobs(1 << 1), "WAR");
        assert_eq!(format_jobs(1 << 2), "MNK");
        assert_eq!(format_jobs((1 << 1) | (1 << 4)), "WAR/BLM");
    }

    fn detail_of(s: ItemStatic) -> Vec<String> {
        detail_card(&ItemDetail {
            static_: Some(s),
            ..Default::default()
        })
        .rows
    }

    #[test]
    fn furnishing_detail_adds_the_observed_storage_footer() {
        let card = detail_card(&ItemDetail {
            static_: Some(ItemStatic {
                description: "Furnishing:\nA sturdy wooden box.".into(),
                furnishing: Some(ffxi_dat::item_dat::Furnishing {
                    element: 5,
                    storage: 5,
                }),
                ..Default::default()
            }),
            ..Default::default()
        });
        // The mark is the element's icon cell, so the card draws it as an
        // icon and not as a letter of the line.
        let water = kuluu_render_ui::ui_font::ElementIcon::Water;
        let footer = format!("<{} STG:5>", water.cell());
        assert_eq!(
            card.rows,
            ["Furnishing:", "A sturdy wooden box.", footer.as_str()]
        );
        assert!(kuluu_render_ui::ui_font::tint_runs(&card.rows[2])
            .contains(&kuluu_render_ui::ui_font::TextRun::Element(water)));
        assert_eq!(card.footer, Some(2));
        let page = card.page(0, crate::hud::style::DETAIL_ROWS, Vec::new());
        assert_eq!(page.right_aligned, Some(2));
        assert_eq!(page.right_aligned_with_arrow(), Some(2));
    }

    #[test]
    fn equipment_rows_match_the_reference() {
        let boots = ItemStatic {
            description: "DEF:1".into(),
            slot_mask: 0x0100,
            jobs_mask: 0,
            races_mask: 0x0002,
            level: 1,
            ..Default::default()
        };
        assert_eq!(
            detail_of(boots),
            ["[Feet]H\u{2642}", "DEF:1", "Lv.1 All Jobs"]
        );
        let sword = ItemStatic {
            description: "DMG:5 Delay:228".into(),
            slot_mask: 0x0003,
            races_mask: 0x01FE,
            level: 1,
            skill: 3,
            ..Default::default()
        };
        assert_eq!(
            detail_of(sword)[..2],
            ["(Sword)All Races", "DMG:5 Delay:228"]
        );
        let unobserved_slot = ItemStatic {
            slot_mask: 0x0040_0000,
            races_mask: 0x01FE,
            ..Default::default()
        };
        assert_eq!(detail_of(unobserved_slot)[0], "All Races");
    }

    /// A Naegling-shaped weapon: nine description lines, thirteen jobs and
    /// item level 119.
    fn long_weapon() -> ItemStatic {
        let jobs = [1, 5, 6, 7, 8, 9, 10, 11, 13, 14, 16, 17, 22]
            .iter()
            .fold(0u32, |mask, job| mask | (1 << job));
        ItemStatic {
            description: (1..=9)
                .map(|i| format!("line {i}"))
                .collect::<Vec<_>>()
                .join("\n"),
            slot_mask: 0x0003,
            races_mask: 0x01FE,
            jobs_mask: jobs,
            level: 99,
            item_level: 119,
            skill: 3,
            ..Default::default()
        }
    }

    #[test]
    fn the_signature_line_sits_between_the_usage_line_and_the_item_level() {
        let detail = ItemDetail {
            static_: Some(ItemStatic {
                max_charges: Some(1),
                recast_base: Some(3600),
                ..long_weapon()
            }),
            charges_remaining: Some(1),
            recast: Some((0, 3600)),
            signature: Some("Shadecrafter".to_string()),
            ..Default::default()
        };
        let card = detail_card(&detail);
        let signature = card.signature.expect("signature row");
        assert_eq!(card.rows[signature], "[Shadecrafter]");
        assert_eq!(card.charge, Some(signature - 1));
        assert_eq!(card.footer, Some(signature + 1));

        let first = card.page(0, crate::hud::style::DETAIL_ROWS, Vec::new());
        let row = first.signature.expect("signature row on the first page");
        assert_eq!(first.rows[row], "[Shadecrafter]");
        assert!(first.right_aligns(row));

        let second = card.page(1, 11, vec!["DMG+5".into()]);
        assert_eq!(second.signature, None);
        assert!(!second.rows.iter().any(|row| row == "[Shadecrafter]"));
    }

    #[test]
    fn item_level_row_follows_the_wrapped_jobs_lines() {
        let card = detail_card(&ItemDetail {
            static_: Some(long_weapon()),
            ..Default::default()
        });
        assert_eq!(card.description, 1..10);
        assert_eq!(
            card.rows[10..],
            [
                "Lv.99 WAR/RDM/THF/PLD/DRK/BST/",
                "BRD/RNG/NIN/DRG/BLU/COR/RUN",
                "<Item Level:119>",
            ]
        );
        assert_eq!(card.footer, Some(12));
        let short = ItemStatic {
            item_level: 0,
            ..long_weapon()
        };
        assert!(!detail_of(short).iter().any(|row| row.starts_with("<Item")));
    }

    #[test]
    fn a_long_card_moves_its_last_description_lines_to_the_second_page() {
        let card = detail_card(&ItemDetail {
            static_: Some(long_weapon()),
            ..Default::default()
        });
        // Eleven rows below the name: slot, two jobs lines and the item level
        // leave seven description lines on the first page.
        assert_eq!(card.page_count(11, &[]), 2);
        let first = card.page(0, 11, Vec::new());
        assert_eq!(first.rows.len(), 11);
        assert_eq!(first.rows[7], "line 7");
        assert_eq!(first.rows[8], "Lv.99 WAR/RDM/THF/PLD/DRK/BST/");
        assert_eq!(first.right_aligned, Some(10));
        assert!(first.continues);
        let augments = vec!["DMG+5".to_string()];
        assert_eq!(card.page_count(11, &augments), 3);
        let second = card.page(1, 11, augments.clone());
        assert_eq!(
            second.rows,
            ["(Sword)All Races", "line 8", "line 9", "<Item Level:119>"]
        );
        assert!(second.extra.is_empty());
        assert_eq!(second.right_aligned, Some(3));
        let third = card.page(2, 11, augments);
        assert_eq!(
            third.rows,
            ["(Sword)All Races", "DMG+5", "<Item Level:119>"]
        );
        assert_eq!(third.extra, 1..2);
        assert_eq!(third.right_aligned, Some(2));
        assert!(second.continues && third.continues);
        let mut turn = ItemDetailPage::default();
        let shown: Vec<_> = (0..4)
            .map(|_| {
                let page = turn.resolve(None, 3);
                turn.request_turn();
                page
            })
            .collect();
        assert_eq!(shown, [0, 1, 2, 0]);
        assert_eq!(
            first.rows_with_arrow()[10],
            format!("<Item Level:119> {}", crate::hud::chat_panel::PROMPT_MARKER)
        );
    }

    #[test]
    fn augments_on_a_full_card_without_a_shared_row_cut_a_line_for_the_arrow() {
        let card = detail_card(&ItemDetail {
            static_: Some(ItemStatic {
                item_level: 0,
                ..long_weapon()
            }),
            ..Default::default()
        });
        let capacity = card.rows.len();
        assert_eq!(card.page_count(capacity, &[]), 1);
        let augments = vec!["DMG+5".to_string()];
        assert_eq!(card.page_count(capacity, &augments), 3);
        let first = card.page(0, capacity, augments);
        assert_eq!(first.rows_with_arrow().len(), capacity);
    }

    #[test]
    fn the_summary_of_a_full_card_stays_inside_it() {
        let card = detail_card(&ItemDetail {
            static_: Some(long_weapon()),
            ..Default::default()
        });
        let instance = InstanceDetail {
            summary: Some("Rank:1".to_string()),
            ..Default::default()
        };
        let mut turn = ItemDetailPage::default();
        let focus = Some((0, 1, 12448));
        let first = card.instance_page(&mut turn, focus, 11, instance.clone());
        assert_eq!(first.rows.len(), 11);
        assert_eq!(first.summary, Some(9));
        assert_eq!(first.right_aligned, Some(10));
        assert_eq!(first.rows[6], "line 6");
        assert_eq!(first.rows[9], "<Rank:1>");
        assert!(first.rows_with_arrow()[10].ends_with(crate::hud::chat_panel::PROMPT_MARKER));
        turn.request_turn();
        let second = card.instance_page(&mut turn, focus, 11, instance);
        assert_eq!(
            second.rows[1], "line 7",
            "no line is lost between the pages"
        );
    }

    #[test]
    fn the_summary_sits_above_the_signature_and_the_item_level() {
        let card = detail_card(&ItemDetail {
            static_: Some(ItemStatic {
                description: "DEF:1".into(),
                ..long_weapon()
            }),
            signature: Some("Shadecrafter".to_string()),
            ..Default::default()
        });
        let instance = InstanceDetail {
            summary: Some("Rank:1".to_string()),
            page: vec!["DMG+5".into()],
            ..Default::default()
        };
        let mut turn = ItemDetailPage::default();
        let page = card.instance_page(&mut turn, Some((0, 1, 12448)), 11, instance);
        let summary = page.summary.expect("summary row");
        assert_eq!(
            page.rows[summary..],
            ["<Rank:1>", "[Shadecrafter]", "<Item Level:119>"]
        );
        assert_eq!(page.signature, Some(summary + 1));
        assert_eq!(page.right_aligned, Some(summary + 2));
        assert_eq!(page.right_aligned_with_arrow(), Some(summary + 2));
    }

    #[test]
    fn a_usage_line_alone_shares_its_row_with_the_page_arrow() {
        let detail = ItemDetail {
            static_: Some(ItemStatic {
                max_charges: Some(1),
                recast_base: Some(3600),
                item_level: 0,
                ..long_weapon()
            }),
            charges_remaining: Some(1),
            recast: Some((0, 3600)),
            ..Default::default()
        };
        let card = detail_card(&detail);
        let first = card.page(0, 11, Vec::new());
        assert!(first.continues);
        assert_eq!(first.rows.len(), 11);
        let charge = first.charge.expect("usage row");
        assert_eq!(charge, 10);
        assert_eq!(first.right_aligned_with_arrow(), Some(charge));
        assert_eq!(first.rows_with_arrow().len(), 11);
        assert!(first.rows_with_arrow()[charge].ends_with(crate::hud::chat_panel::PROMPT_MARKER));
        assert_eq!(first.rows_under_arrow(), first.rows);
        let second = card.page(1, 11, Vec::new());
        assert_eq!(second.rows_under_arrow().len(), second.rows.len() + 1);
    }

    #[test]
    fn a_card_that_fits_has_one_page_without_an_arrow() {
        let card = detail_card(&ItemDetail {
            static_: Some(ItemStatic {
                description: "DEF:1".into(),
                ..long_weapon()
            }),
            ..Default::default()
        });
        assert_eq!(card.page_count(11, &[]), 1);
        let page = card.page(0, 11, Vec::new());
        assert_eq!(page.rows, card.rows);
        assert_eq!(page.rows_with_arrow(), card.rows);
        // Without an item-level row the arrow takes a row of its own.
        let card = detail_card(&ItemDetail {
            static_: Some(ItemStatic {
                item_level: 0,
                ..long_weapon()
            }),
            ..Default::default()
        });
        let first = card.page(0, 11, Vec::new());
        assert_eq!(first.rows.len(), 10);
        assert_eq!(first.right_aligned_with_arrow(), Some(10));
        assert_eq!(first.rows_with_arrow().len(), 11);
    }

    #[test]
    fn armor_categories_cover_accessories_and_preserve_shield_race_lines() {
        for (mask, expected) in [
            (0x0010, "[Head]All Races"),
            (0x0020, "[Body]All Races"),
            (0x0200, "[Neck]All Races"),
            (0x0400, "[Waist]All Races"),
            (0x1800, "[Ear]All Races"),
            (0x6000, "[Ring]All Races"),
            (0x8000, "[Back]All Races"),
            (0x0002, "All Races"),
        ] {
            let rows = detail_of(ItemStatic {
                slot_mask: mask,
                description: "DEF:1".into(),
                level: 1,
                ..Default::default()
            });
            assert_eq!(rows, [expected, "DEF:1", "Lv.1 All Jobs"]);
        }
    }

    #[test]
    fn fishing_rods_and_bait_use_tackle_category_without_level_jobs() {
        for mask in [0x0004, 0x0008] {
            let rows = detail_of(ItemStatic {
                slot_mask: mask,
                skill: FISHING_SKILL,
                description: "First line\nSecond line".into(),
                level: 1,
                ..Default::default()
            });
            assert_eq!(
                rows,
                ["(Fishing Tackle)All Races", "First line", "Second line"]
            );
        }
    }

    #[test]
    fn detail_title_capitalizes_the_log_name() {
        use crate::hud::item_ui::detail_title;
        assert_eq!(detail_title("onion sword"), "Onion sword");
        assert_eq!(detail_title("Hume M boots"), "Hume M boots");
        assert_eq!(detail_title(""), "");
    }

    #[test]
    fn races_collapse_per_gender_bits() {
        assert_eq!(format_races(0), "All Races");
        assert_eq!(
            format_races(0x01FE),
            "All Races",
            "all 8 race bits set; 1-indexed race ids: Hume M = bit 1, Mithra = bit 7, Galka = bit 8"
        );
        assert_eq!(format_races(0x0002), "H\u{2642}");
        assert_eq!(format_races(0x00D4), "All \u{2640}");
        assert_eq!(format_races(0x012A), "All \u{2642}");
        assert_eq!(format_races(0x0006), "H");
        assert_eq!(format_races(0x0040), "T\u{2640}");
        assert_eq!(format_races(0x0080), "M"); // Mithran Gaiters, not Galka
        assert_eq!(format_races(0x0100), "G");
    }

    #[test]
    fn select_an_item_when_off_items_view() {
        let mode = InputMode::World;
        assert!(!item_detail_open(&mode));
    }

    #[test]
    fn sort_defaults_to_manual() {
        assert!(!SortOptions::default().auto);
    }

    #[test]
    fn options_are_auto_manual_recycle_bin() {
        assert_eq!(
            SORT_OPTIONS,
            &[
                SortOptionId::Auto,
                SortOptionId::Manual,
                SortOptionId::RecycleBin
            ]
        );
    }

    #[test]
    fn apply_sort_option_selects_mode() {
        let mut s = SortOptions {
            auto: true,
            ..Default::default()
        };
        assert!(apply_sort_option(&mut s, SortOptionId::Manual));
        assert!(!s.auto);
        assert!(apply_sort_option(&mut s, SortOptionId::Auto));
        assert!(s.auto);
        assert!(!apply_sort_option(&mut s, SortOptionId::RecycleBin));
        assert!(s.auto, "recycle bin leaves the sort mode alone");
    }

    #[test]
    fn focus_defaults_to_list() {
        let focus = ItemMenuFocus::default();
        assert!(!focus.sort_focused());
        assert_eq!(focus.sort_selection(), None);
    }

    #[test]
    fn focus_enter_and_exit_sort() {
        let mut focus = ItemMenuFocus::default();
        focus.enter_sort(SortOptionId::Manual);
        assert!(focus.sort_focused());
        assert_eq!(focus.sort_selection(), Some(SortOptionId::Manual));
        focus.exit_sort();
        assert!(!focus.sort_focused());
        assert_eq!(focus.sort_selection(), None);
    }

    #[test]
    fn sort_pane_up_down_wrap_through_options() {
        let mut focus = ItemMenuFocus::Sort(SortOptionId::Auto);
        let mut sort = SortOptions {
            auto: true,
            ..Default::default()
        };
        // Up from the first row wraps to the last.
        assert_eq!(sort_pane_key(&mut focus, &mut sort, SortPaneKey::Up), None);
        assert_eq!(focus.sort_selection(), Some(SortOptionId::RecycleBin));
        // Down from the last row wraps back to the first.
        assert_eq!(
            sort_pane_key(&mut focus, &mut sort, SortPaneKey::Down),
            None
        );
        assert_eq!(focus.sort_selection(), Some(SortOptionId::Auto));
        assert_eq!(
            sort_pane_key(&mut focus, &mut sort, SortPaneKey::Down),
            None
        );
        assert_eq!(focus.sort_selection(), Some(SortOptionId::Manual));
        // Navigation alone never touches the applied mode.
        assert!(sort.auto);
    }

    #[test]
    fn auto_asks_first_and_yes_sorts_back_to_the_list() {
        let mut focus = ItemMenuFocus::Sort(SortOptionId::Auto);
        let mut sort = SortOptions::default();
        assert_eq!(
            sort_pane_key(&mut focus, &mut sort, SortPaneKey::Confirm),
            None
        );
        // The prompt opens on No.
        assert_eq!(focus, ItemMenuFocus::SortConfirm { yes: false });
        assert!(!sort.auto);
        assert_eq!(sort_pane_key(&mut focus, &mut sort, SortPaneKey::Up), None);
        assert_eq!(focus, ItemMenuFocus::SortConfirm { yes: true });
        assert_eq!(
            sort_pane_key(&mut focus, &mut sort, SortPaneKey::Confirm),
            Some(SortOptionId::Auto)
        );
        assert!(sort.auto);
        assert!(sort.auto_pending, "Yes asks for the Sort Type's order");
        assert_eq!(focus, ItemMenuFocus::List);
    }

    #[test]
    fn no_or_escape_on_the_prompt_returns_to_auto_unchanged() {
        for key in [SortPaneKey::Confirm, SortPaneKey::Exit] {
            let mut focus = ItemMenuFocus::SortConfirm { yes: false };
            let mut sort = SortOptions::default();
            assert_eq!(sort_pane_key(&mut focus, &mut sort, key), None);
            assert_eq!(focus, ItemMenuFocus::Sort(SortOptionId::Auto));
            assert!(!sort.auto);
        }
        let mut focus = ItemMenuFocus::SortConfirm { yes: true };
        let mut sort = SortOptions::default();
        sort_pane_key(&mut focus, &mut sort, SortPaneKey::Exit);
        assert_eq!(focus, ItemMenuFocus::Sort(SortOptionId::Auto));
        assert!(!sort.auto);
        assert!(!sort.auto_pending);
    }

    #[test]
    fn manual_enters_move_mode_and_bin_is_reported() {
        let mut focus = ItemMenuFocus::Sort(SortOptionId::Manual);
        let mut sort = SortOptions {
            auto: true,
            ..Default::default()
        };
        assert_eq!(
            sort_pane_key(&mut focus, &mut sort, SortPaneKey::Confirm),
            Some(SortOptionId::Manual)
        );
        assert_eq!(focus, ItemMenuFocus::Move { picked: None });
        assert!(sort.auto, "move mode leaves the display order alone");
        let mut focus = ItemMenuFocus::Sort(SortOptionId::RecycleBin);
        assert_eq!(
            sort_pane_key(&mut focus, &mut sort, SortPaneKey::Confirm),
            Some(SortOptionId::RecycleBin)
        );
    }

    #[test]
    fn options_cursor_is_remembered() {
        let mut focus = ItemMenuFocus::Sort(SortOptionId::Auto);
        let mut sort = SortOptions::default();
        assert_eq!(sort.cursor, SortOptionId::Auto);
        sort_pane_key(&mut focus, &mut sort, SortPaneKey::Down);
        sort_pane_key(&mut focus, &mut sort, SortPaneKey::Down);
        assert_eq!(sort.cursor, SortOptionId::RecycleBin);
        sort_pane_key(&mut focus, &mut sort, SortPaneKey::Exit);
        assert_eq!(sort.cursor, SortOptionId::RecycleBin);
    }

    #[test]
    fn sort_pane_exit_returns_focus_to_list() {
        let mut focus = ItemMenuFocus::Sort(SortOptionId::Auto);
        let mut sort = SortOptions {
            auto: true,
            ..Default::default()
        };
        assert_eq!(
            sort_pane_key(&mut focus, &mut sort, SortPaneKey::Exit),
            None
        );
        assert!(!focus.sort_focused());
    }

    #[test]
    fn sort_pane_swallows_unbound_keys() {
        let mut focus = ItemMenuFocus::Sort(SortOptionId::Auto);
        let mut sort = SortOptions {
            auto: true,
            ..Default::default()
        };
        assert_eq!(
            sort_pane_key(&mut focus, &mut sort, SortPaneKey::Other),
            None
        );
        assert_eq!(focus, ItemMenuFocus::Sort(SortOptionId::Auto));
        assert!(sort.auto);
    }

    #[test]
    fn sort_pane_is_noop_while_list_focused() {
        let mut focus = ItemMenuFocus::List;
        let mut sort = SortOptions {
            auto: true,
            ..Default::default()
        };
        for key in [
            SortPaneKey::Up,
            SortPaneKey::Down,
            SortPaneKey::Confirm,
            SortPaneKey::Exit,
            SortPaneKey::Other,
        ] {
            assert_eq!(sort_pane_key(&mut focus, &mut sort, key), None);
            assert_eq!(focus, ItemMenuFocus::List);
            assert!(sort.auto);
        }
    }

    #[test]
    fn sort_options_active_mirrors_auto_flag() {
        assert_eq!(
            SortOptions {
                auto: true,
                ..Default::default()
            }
            .active(),
            SortOptionId::Auto
        );
        assert_eq!(
            SortOptions {
                auto: false,
                ..Default::default()
            }
            .active(),
            SortOptionId::Manual
        );
    }
}
