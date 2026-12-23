//! The delivery box window for the Send and Receive boxes.
//!
//! One modal window, gated on `SceneSnapshot::delivery_box`. Its panes follow
//! the install's menu definitions: the 4x2 slot grid with the gil field, the
//! lower pane (Recipient for Send, Take, Drop and Return for Receive), the
//! inventory list, Current Gil, and the item detail strip. The shared numeric
//! picker ([`super::digit_spinner`]) stages quantity and gil.
//! Rendering reads the snapshot + [`DeliveryScreenState`]; the native input
//! layer drives focus and emits the delivery `AgentCommand`s.

use crate::hud::style::{self, pt};
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use bevy::prelude::*;
use ffxi_proto::decode::AugmentBadges;
use kuluu_snapshot::{DeliveryBoxNo, DeliveryBoxState, RecipientStatus, SceneSnapshot};

use crate::hud::detail_badges::DetailBadges;
use crate::hud::digit_spinner::{self, DigitSpinner, SpinnerSlot, SpinnerUnit};
use crate::hud::list_view::{self, ListViewport, LIST_ROWS};

mod notice;
pub mod send_rule;
pub use notice::{slot_notice, DeliveryMessageTable, DeliverySlotAnnouncer, DeliverySlotNotice};

/// Retail lays the 8 outgoing/incoming slots out 4 across, 2 down.
pub const GRID_COLS: usize = 4;
pub const GRID_ROWS: usize = 2;
pub const GRID_SLOTS: usize = GRID_COLS * GRID_ROWS;

/// LSB stores gil as item 65535 at LOC_INVENTORY slot 0.
pub const GIL_ITEM_NO: u16 = ffxi_proto::map::GIL_ITEM_NO;

/// Which region of the delivery screen currently has focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryFocus {
    /// A grid cell (outgoing staging slot or incoming parcel).
    Slot(usize),
    /// Recipient text field (outgoing only).
    Recipient,
    /// Current Gil line — focusing it opens the gil spinner (outgoing only).
    Gil,
    /// A row in the inventory item list. Reachable only from Enter on an empty
    /// outbox slot (untracked note 2026-07-17-moghouse-menu.md
    /// "Send flow" step 3), never as a sibling of the grid.
    InvRow(usize),
    /// The grid's OK button: dispatch every staged slot (outgoing).
    SendOk,
    /// The grid's Cancel button (outgoing).
    GridCancel,
    /// The Recipient pane's OK button (outgoing).
    RecipientOk,
    /// Close the box (PostClose).
    Exit,
    /// Take the focused incoming parcel (Accept→Get).
    TakeBtn,
    /// The Receive window's Drop button. It takes the cursor and shows its
    /// help; its action was not observed, so Enter on it does nothing.
    DropBtn,
    /// Return the focused incoming parcel to its sender.
    RejectBtn,
}

impl Default for DeliveryFocus {
    fn default() -> Self {
        DeliveryFocus::Slot(0)
    }
}

/// Help bar title and hint where the reference text is observed. Send box
/// with no recipient: the Recipient pane, and the grid with its empty slots,
/// OK and Cancel.
/// Send box with a confirmed recipient: an empty slot.
/// Receive box: every slot and each of Take, Drop and Return. The bar stays
/// drawn but empty while the Return question is open.
/// `None` for every other state.
pub fn help_bar_content(
    state: &DeliveryScreenState,
    delivery_box: Option<&DeliveryBoxState>,
) -> Option<(&'static str, &'static str)> {
    let delivery_box = delivery_box?;
    if let Some(binding) = &state.selector {
        return matches!(binding.target, SpinnerTarget::Gil { .. }).then_some(PRICE_SET_HELP);
    }
    let empty = |slot: usize| delivery_box.slots.get(slot).is_some_and(Option::is_none);
    if delivery_box.box_no == DeliveryBoxNo::Incoming {
        if state.return_question.is_some() {
            return Some(("", ""));
        }
        // The title stays "Delivery Box" on every slot and button. A dimmed
        // Return keeps its help.
        let hint = match state.focus {
            DeliveryFocus::Slot(_) => "Select an item from the delivery box.",
            DeliveryFocus::TakeBtn => "Take item out of delivery box.",
            DeliveryFocus::DropBtn => "Dispose of item from delivery box.",
            DeliveryFocus::RejectBtn => "Return item to sender.",
            _ => return None,
        };
        return Some(("Delivery Box", hint));
    }
    let no_recipient = !matches!(delivery_box.recipient_status, RecipientStatus::Ok { .. });
    match state.focus {
        DeliveryFocus::Recipient | DeliveryFocus::RecipientOk | DeliveryFocus::Exit
            if no_recipient =>
        {
            Some(SEND_HELP)
        }
        DeliveryFocus::Slot(slot) if no_recipient && empty(slot) => Some(CANCEL_DELIVERY_HELP),
        DeliveryFocus::SendOk | DeliveryFocus::GridCancel if no_recipient => {
            Some(CANCEL_DELIVERY_HELP)
        }
        // A filled slot without a recipient shows its item; no help was
        // observed there.
        DeliveryFocus::Slot(_) if no_recipient => None,
        // With a confirmed recipient the window keeps its own title and help.
        // Observed on empty and filled slots; assumed for the buttons and
        // the field. The cancel text belongs to the no-recipient grid.
        _ => Some(SEND_HELP),
    }
}

/// Sender of the focused parcel on the Receive grid.
fn focused_sender<'a>(d: &'a DeliveryBoxState, screen: &DeliveryScreenState) -> Option<&'a str> {
    focused_slot(screen)
        .and_then(|i| d.slots.get(i))
        .and_then(|c| c.as_ref())
        .and_then(|it| it.counterpart.as_deref())
}

/// The gil amount is the same control, title and help as the auction's Price Set.
const PRICE_SET_HELP: (&str, &str) = ("Price Set", crate::hud::auction::HELP_PRICE_SET);

const SEND_HELP: (&str, &str) = (
    "Deliveries",
    "After specifying recipient, place items in empty slots to send them to recipient's delivery box.",
);

const CANCEL_DELIVERY_HELP: (&str, &str) = (
    "Cancel Delivery",
    "You may be able to cancel deliveries if the recipients have not yet collected the items from their delivery box.",
);

/// The chat line the reference prints when the cursor enters the Send grid
/// with no recipient.
pub const CANCEL_DELIVERY_MODE_LINE: &str = "Entering cancel delivery mode.";

/// The question Enter on Return asks, in the shared Yes | No window.
pub const RETURN_QUESTION: &str = "Return this item to sender?";
/// [`DeliveryScreenState::return_question`] choices.
pub const RETURN_YES: usize = 0;
pub const RETURN_NO: usize = 1;

/// The only auction-house sender name observed. The reference dims Return
/// for it and words its gil as auction proceeds. Whether another name, or
/// only a prefix, gets the same treatment is not established.
pub const AUCTION_HOUSE_SENDER: &str = "AH-Jeuno";

fn auction_house_sender(name: Option<&str>) -> bool {
    name == Some(AUCTION_HOUSE_SENDER)
}

/// Draws the delivery box window and projects the deliverable inventory.
/// The delivery input owner drives [`DeliveryScreenState`]; this plugin reads
/// it. Without this plugin no delivery window spawns.
pub struct DeliveryPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl DeliveryPresentationPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for DeliveryPresentationPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        app.init_resource::<DeliveryScreenState>()
            .init_resource::<DeliveryInventory>()
            .init_resource::<DeliverySlotAnnouncer>()
            .init_resource::<DeliveryMessageTable>()
            .add_systems(
                self.spawn_schedule,
                (spawn_delivery_screen, spawn_chooser_cover),
            )
            .add_systems(
                Update,
                (
                    (
                        rebuild_delivery_inventory,
                        update_delivery_screen,
                        update_price_panel,
                        update_return_veil,
                    )
                        .chain(),
                    notice::announce_slot_notices,
                    cover_compass_for_chooser,
                ),
            );
    }
}

/// Transient UI state for the delivery screen (focus, active spinner, in-flight
/// recipient text, and per-region cursor memory so returning to a region lands
/// where you left it — "top on enter, historical on back").
#[derive(Resource, Debug, Clone, Default)]
pub struct DeliveryScreenState {
    /// The box this state was reset for. The Receive/Send switch keeps the
    /// input mode, so the panels' focus regions would otherwise carry across.
    pub box_no: Option<DeliveryBoxNo>,
    pub focus: DeliveryFocus,
    pub selector: Option<SpinnerBinding>,
    /// `Some` while the recipient text field is being edited.
    pub recipient_buf: Option<String>,
    /// A name committed from the text field and not yet checked. The
    /// reference checks it only when OK under the field is pressed.
    pub recipient_draft: Option<String>,
    /// The name whose check the OK button started, until its result lands.
    pub recipient_check: Option<RecipientCheck>,
    /// The outbox slot the item list is staging into, set by the Enter that
    /// opened the list. Staging targets this, not whichever slot happens to be
    /// free when the pick lands.
    pub pick_slot: Option<usize>,
    pub viewport: ListViewport,
    pub last_out_slot: usize,
    pub last_in_slot: usize,
    pub last_inv_row: usize,
    /// The highlighted choice of the open "Return this item to sender?"
    /// question: 0 = Yes, 1 = No. `None` while no question is open.
    pub return_question: Option<usize>,
    /// The Send grid was left from its OK button, which keeps the grid cursor
    /// there while the Recipient pane has focus.
    pub resting_send_ok: bool,
}

/// A recipient check in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientCheck {
    pub name: String,
    /// The session's answer count when the check began. The answer to this
    /// check is the first one that changes it.
    pub answers_before: u32,
}

impl DeliveryScreenState {
    /// Retail opens the Send panel on the Recipient field and the Receive panel
    /// on the grid (untracked note 2026-07-17-moghouse-menu.md
    /// "Send flow" step 1, "Delivery Box receive with pending mail").
    pub fn open(&mut self, box_no: DeliveryBoxNo) {
        *self = DeliveryScreenState {
            box_no: Some(box_no),
            focus: match box_no {
                DeliveryBoxNo::Outgoing => DeliveryFocus::Recipient,
                DeliveryBoxNo::Incoming => DeliveryFocus::Slot(0),
            },
            ..Default::default()
        };
    }

    /// Enter on an empty outbox slot hands the cursor to the item list.
    pub fn enter_item_list(&mut self, slot: usize, inv_len: usize) {
        self.pick_slot = Some(slot);
        self.last_out_slot = slot;
        let row = clamp_row(self.last_inv_row, inv_len);
        self.focus = DeliveryFocus::InvRow(row);
        self.viewport.follow(row, inv_len);
    }

    /// OK under the field: the cursor goes to slot 1 while the check runs.
    /// [`Self::follow_recipient_check`] returns it to the field on refusal.
    pub fn begin_recipient_check(&mut self, name: String, answers_before: u32) {
        self.recipient_check = Some(RecipientCheck {
            name,
            answers_before,
        });
        self.focus = DeliveryFocus::Slot(0);
    }

    /// Esc out of the quantity control or the item list, back to the slot it was entered from.
    pub fn leave_item_list(&mut self) {
        if let DeliveryFocus::InvRow(i) = self.focus {
            self.last_inv_row = i;
        }
        self.focus = DeliveryFocus::Slot(clamp_slot(self.pick_slot.take().unwrap_or(0)));
    }

    /// Back to the grid cell the Take/Drop/Return buttons were acting on.
    /// Take and Return consume the parcel, so staying on the button would
    /// leave the cursor on a control aimed at an empty slot.
    pub fn leave_parcel_actions(&mut self) {
        self.return_question = None;
        self.focus = DeliveryFocus::Slot(clamp_slot(self.last_in_slot));
    }

    /// Enter on Return asks "Return this item to sender?" with No
    /// highlighted, as the reference does.
    pub fn ask_return(&mut self) {
        self.return_question = Some(RETURN_NO);
    }

    /// Escape out of the Send grid, back to the Recipient field. The grid
    /// remembers the slot it was left on.
    pub fn leave_send_grid(&mut self) {
        self.remember(DeliveryBoxNo::Outgoing);
        self.focus = DeliveryFocus::Recipient;
    }

    pub fn close(&mut self) {
        *self = DeliveryScreenState::default();
    }

    /// Settles the check that the OK button started. The reference moves the
    /// cursor to slot 1 when OK is pressed and returns it to the field,
    /// name kept and nothing printed, when the name is refused. A confirmed
    /// name leaves the cursor on slot 1. The session reports a timeout as a
    /// refusal.
    ///
    /// The status can still hold an earlier result when the check starts, so
    /// a refusal counts only after this check's Pending was seen.
    pub fn follow_recipient_check(&mut self, d: &DeliveryBoxState) {
        let Some(check) = self.recipient_check.as_ref() else {
            return;
        };
        if d.recipient_checks == check.answers_before {
            return;
        }
        match d.recipient_status {
            RecipientStatus::Ok { .. } => {
                self.recipient_check = None;
                self.recipient_draft = None;
                self.focus = DeliveryFocus::Slot(0);
            }
            RecipientStatus::NoSuchChar => {
                self.recipient_check = None;
                self.focus = DeliveryFocus::Recipient;
            }
            RecipientStatus::Pending | RecipientStatus::Unset => {}
        }
    }

    /// Keep the cursor on something the panel actually draws after the list
    /// under it changes length.
    pub fn reclamp(&mut self, inv_len: usize) {
        if let DeliveryFocus::InvRow(i) = self.focus {
            if inv_len == 0 {
                self.leave_item_list();
                return;
            }
            let row = clamp_row(i, inv_len);
            self.focus = DeliveryFocus::InvRow(row);
            self.viewport.follow(row, inv_len);
        }
        self.last_inv_row = clamp_row(self.last_inv_row, inv_len);
    }

    /// Remember the cursor position of grid/list regions before leaving them.
    fn remember(&mut self, box_no: DeliveryBoxNo) {
        match self.focus {
            DeliveryFocus::Slot(i) => match box_no {
                DeliveryBoxNo::Outgoing => self.last_out_slot = i,
                DeliveryBoxNo::Incoming => self.last_in_slot = i,
            },
            DeliveryFocus::InvRow(i) => self.last_inv_row = i,
            _ => {}
        }
        match self.focus {
            DeliveryFocus::Slot(_) => self.resting_send_ok = false,
            DeliveryFocus::SendOk => self.resting_send_ok = true,
            _ => {}
        }
    }
}

/// An inventory row surfaced in the send list. Gil is excluded (it's entered
/// via the Gil line, not the list).
///
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvRow {
    pub inv_slot: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// [`send_rule::send_row_grey`]: the list draws the row dim and inert.
    pub dim: bool,
    /// The item DAT's display name, so a list row and the card beside it show
    /// the item by the same name.
    pub name: String,
}

/// The send-box inventory list, rebuilt only when the snapshot changes (not
/// per frame — a per-frame filter/sort over the bag would hitch).
#[derive(Resource, Debug, Default, Clone)]
pub struct DeliveryInventory {
    pub rows: Vec<InvRow>,
    /// The log name of each staged grid slot's item, for the line printed
    /// when the item is taken back out.
    pub slot_log_names: Vec<Option<String>>,
}

/// Context the pure focus functions need: what the snapshot currently shows.
#[derive(Debug, Clone, Copy)]
pub struct DeliveryCtx {
    pub box_no: DeliveryBoxNo,
    pub inv_len: usize,
    pub recipient_ok: bool,
}

impl DeliveryCtx {
    pub fn from(snap: &SceneSnapshot, inv_len: usize) -> Option<Self> {
        let d = snap.delivery_box.as_ref()?;
        Some(Self {
            box_no: d.box_no,
            inv_len,
            recipient_ok: matches!(d.recipient_status, RecipientStatus::Ok { .. }),
        })
    }

    fn outgoing(&self) -> bool {
        self.box_no == DeliveryBoxNo::Outgoing
    }
}

fn row_of(slot: usize) -> usize {
    slot / GRID_COLS
}

fn col_of(slot: usize) -> usize {
    slot % GRID_COLS
}

/// Move focus by the edges of the install's menu definitions `delivery`
/// and `stringdl` (Send) and `post1` and `post2` (Receive). The gil field
/// takes the cursor only with a confirmed recipient: with none, Up on the top
/// row stays. The item list steps a row.
pub fn focus_up(state: &mut DeliveryScreenState, ctx: &DeliveryCtx) {
    state.remember(ctx.box_no);
    let gil_or = |stay: DeliveryFocus| {
        if ctx.outgoing() && ctx.recipient_ok {
            DeliveryFocus::Gil
        } else {
            stay
        }
    };
    state.focus = match state.focus {
        // Slot 5, wherever the cursor left the grid.
        DeliveryFocus::Recipient => DeliveryFocus::Slot(GRID_COLS),
        DeliveryFocus::RecipientOk => DeliveryFocus::Recipient,
        DeliveryFocus::Exit if ctx.outgoing() => DeliveryFocus::Recipient,
        DeliveryFocus::Slot(i) if row_of(i) == 0 => gil_or(DeliveryFocus::Slot(i)),
        DeliveryFocus::Slot(i) => DeliveryFocus::Slot(i - GRID_COLS),
        DeliveryFocus::SendOk => gil_or(DeliveryFocus::SendOk),
        DeliveryFocus::GridCancel => DeliveryFocus::SendOk,
        DeliveryFocus::InvRow(i) => step_list(state, i, ctx.inv_len, false),
        other => other,
    };
}

/// Up/Down inside a list step one row and pull the page along.
fn step_list(
    state: &mut DeliveryScreenState,
    cursor: usize,
    total: usize,
    down: bool,
) -> DeliveryFocus {
    let row = list_view::step_cursor(cursor, total, down);
    state.viewport.follow(row, total);
    DeliveryFocus::InvRow(row)
}

/// Move focus down. The bottom row stays; the
/// Recipient field steps to its OK button and the gil field to the grid's.
pub fn focus_down(state: &mut DeliveryScreenState, ctx: &DeliveryCtx) {
    state.remember(ctx.box_no);
    state.focus = match state.focus {
        DeliveryFocus::Recipient => DeliveryFocus::RecipientOk,
        DeliveryFocus::Slot(i) if row_of(i) + 1 < GRID_ROWS => DeliveryFocus::Slot(i + GRID_COLS),
        DeliveryFocus::Gil => DeliveryFocus::SendOk,
        DeliveryFocus::SendOk => DeliveryFocus::GridCancel,
        DeliveryFocus::InvRow(i) => step_list(state, i, ctx.inv_len, true),
        other => other,
    };
}

/// Move focus left: one grid cell, a button back to the grid's last column or
/// to its neighbour, or a page back inside the item list. Take, Drop and
/// Return wrap. Arrows stay within one surface: grid or list, not both.
pub fn focus_left(state: &mut DeliveryScreenState, ctx: &DeliveryCtx) {
    state.remember(ctx.box_no);
    state.focus = match state.focus {
        DeliveryFocus::Slot(i) if col_of(i) > 0 => DeliveryFocus::Slot(i - 1),
        DeliveryFocus::SendOk => DeliveryFocus::Slot(GRID_COLS - 1),
        DeliveryFocus::GridCancel => DeliveryFocus::Slot(GRID_SLOTS - 1),
        DeliveryFocus::InvRow(i) => page_list(state, i, ctx.inv_len, false),
        DeliveryFocus::Exit if ctx.outgoing() => DeliveryFocus::RecipientOk,
        // The reverse of the observed Right cycle; Left was not observed.
        DeliveryFocus::TakeBtn => DeliveryFocus::RejectBtn,
        DeliveryFocus::DropBtn => DeliveryFocus::TakeBtn,
        DeliveryFocus::RejectBtn => DeliveryFocus::DropBtn,
        other => other,
    };
}

/// Move focus right: one grid cell, the last column to the grid's OK or
/// Cancel (Send), a button to its neighbour, or a page forward inside the
/// item list.
pub fn focus_right(state: &mut DeliveryScreenState, ctx: &DeliveryCtx) {
    state.remember(ctx.box_no);
    state.focus = match state.focus {
        DeliveryFocus::Slot(i) if col_of(i) + 1 < GRID_COLS => DeliveryFocus::Slot(i + 1),
        DeliveryFocus::Slot(i) if ctx.outgoing() => {
            if row_of(i) == 0 {
                DeliveryFocus::SendOk
            } else {
                DeliveryFocus::GridCancel
            }
        }
        DeliveryFocus::InvRow(i) => page_list(state, i, ctx.inv_len, true),
        DeliveryFocus::RecipientOk => DeliveryFocus::Exit,
        // The Receive window has no Exit button: Right steps Take, Drop,
        // Return and wraps to Take.
        DeliveryFocus::TakeBtn => DeliveryFocus::DropBtn,
        DeliveryFocus::DropBtn => DeliveryFocus::RejectBtn,
        DeliveryFocus::RejectBtn => DeliveryFocus::TakeBtn,
        other => other,
    };
}

/// Left/Right inside a list page it, the way every other reference item window (docs/items-window-observations.md)
/// does ([`list_view::page_cursor`]); the cursor stays inside the list.
fn page_list(
    state: &mut DeliveryScreenState,
    cursor: usize,
    total: usize,
    forward: bool,
) -> DeliveryFocus {
    let row = list_view::page_cursor(cursor, total, forward);
    state.viewport.page(forward, total);
    state.viewport.follow(row, total);
    DeliveryFocus::InvRow(row)
}

/// The active digit's tint, which rides a cell's background rather than its
/// text (untracked note auction-house.md "Price Set").
fn spinner_slot_bg(screen: &DeliveryScreenState, role: Role) -> Color {
    let (Role::Spinner(slot) | Role::Price(slot), Some(b)) = (role, screen.selector.as_ref())
    else {
        return Color::NONE;
    };
    digit_spinner::slot_style(&b.spinner, slot, b.target.unit()).2
}

fn clamp_slot(slot: usize) -> usize {
    slot.min(GRID_SLOTS - 1)
}

fn clamp_row(row: usize, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        row.min(len - 1)
    }
}

/// What a confirmed amount applies to. Both route to a delivery `Set`: gil is
/// inventory slot 0 (LSB stores gil as item 65535 at LOC_INVENTORY[0]), items
/// use their inventory index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinnerTarget {
    ItemQty { inv_slot: u8, out_slot: u8 },
    Gil { out_slot: u8 },
}

impl SpinnerTarget {
    /// LOC_INVENTORY index for the `Set` (gil = slot 0).
    pub fn inventory_slot(&self) -> u8 {
        match self {
            SpinnerTarget::ItemQty { inv_slot, .. } => *inv_slot,
            SpinnerTarget::Gil { .. } => 0,
        }
    }

    pub fn out_slot(&self) -> u8 {
        match self {
            SpinnerTarget::ItemQty { out_slot, .. } | SpinnerTarget::Gil { out_slot } => *out_slot,
        }
    }

    pub fn unit(&self) -> SpinnerUnit {
        match self {
            SpinnerTarget::ItemQty { .. } => SpinnerUnit::Count,
            SpinnerTarget::Gil { .. } => SpinnerUnit::Gil,
        }
    }
}

/// An open picker plus what it will stage on confirm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpinnerBinding {
    pub spinner: DigitSpinner,
    pub target: SpinnerTarget,
}

/// Begin staging the inventory item at `row` into `target`, the outbox slot the
/// cursor entered the list from. `None` if the row is not deliverable.
pub fn begin_item_stage(row: &InvRow, target: Option<usize>) -> Option<SpinnerBinding> {
    if row.dim {
        return None;
    }
    let out_slot = target? as u8;
    Some(SpinnerBinding {
        spinner: DigitSpinner::item(row.quantity.max(1)),
        target: SpinnerTarget::ItemQty {
            inv_slot: row.inv_slot,
            out_slot,
        },
    })
}

/// Begin entering a gil amount to send into the first free outbox slot.
pub fn begin_gil_stage(current_gil: u32, first_free: Option<usize>) -> Option<SpinnerBinding> {
    let out_slot = first_free? as u8;
    Some(SpinnerBinding {
        spinner: DigitSpinner::price_set(current_gil),
        target: SpinnerTarget::Gil { out_slot },
    })
}

/// Build the send list rows from a snapshot's LOC_INVENTORY. `dat` answers the
/// item DAT for the display name, the flag word and the item type. Gil (slot 0
/// / item 65535) and empty slots are skipped.
pub fn build_inventory<G>(snap: &SceneSnapshot, dat: G) -> Vec<InvRow>
where
    G: Fn(u16) -> (String, u16, u8),
{
    let same_account = matches!(
        snap.delivery_box.as_ref().map(|d| &d.recipient_status),
        Some(RecipientStatus::Ok { same_account: true })
    );
    let linkshell_one = snap.self_chat_sources.as_ref().and_then(|chat| {
        let slot = chat.linkshells[0].reference.value;
        (slot.index != 0).then_some((slot.container, slot.index))
    });
    snap.inventory_main()
        .iter()
        .filter(|it| it.index != 0 && it.item_no != GIL_ITEM_NO && it.item_no != 0)
        .map(|it| {
            let (name, flags, item_type) = dat(it.item_no);
            let [kind, sub_kind] =
                crate::hud::item_ui::augment_header(snap, it.container, it.index, it.item_no)
                    .unwrap_or_default();
            let grey =
                send_rule::send_row_grey(send_rule::SendRowFacts {
                    flags,
                    aug_ex: AugmentBadges::decode(it.item_no, item_type, kind, sub_kind).added_ex,
                    same_account,
                    equipped: snap.equipped_refs.iter().flatten().any(|worn| {
                        worn.container == it.container && worn.container_index == it.index
                    }),
                    linkshell_one: linkshell_one == Some((it.container, it.index)),
                    lock_flg: it.lock_flg,
                });
            InvRow {
                inv_slot: it.index,
                item_no: it.item_no,
                quantity: it.quantity,
                dim: grey,
                name,
            }
        })
        .collect()
}

/// Current gil = quantity of the gil item at LOC_INVENTORY slot 0.
pub fn current_gil(snap: &SceneSnapshot) -> u32 {
    snap.inventory_main()
        .iter()
        .find(|it| it.index == 0 || it.item_no == GIL_ITEM_NO)
        .map(|it| it.quantity)
        .unwrap_or(0)
}

/// First empty outgoing slot, if any.
pub fn first_free_slot(d: &DeliveryBoxState) -> Option<usize> {
    d.slots.iter().position(|s| s.is_none())
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

use crate::hud::chrome::menu_frame;
use crate::hud::exchange_panes::{self, CELL_PX, GIL_FIELD_BG};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_ui::{self, transparent_placeholder};
use crate::hud::menu_cell_art::{
    self, MenuCellArt, MenuCellArtLoaded, MenuCellCursor, MenuCellFocus, MenuPointerReady,
};
use crate::hud::style::{text_font, theme};
use kuluu_render_core::snapshot::SceneState;

/// An icon button of the Send or Receive box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnId {
    /// The Send grid's OK.
    Send,
    /// The Send grid's Cancel.
    Cancel,
    /// The Recipient pane's OK.
    RecipientOk,
    Exit,
    Take,
    /// It takes the cursor and shows its help; no Drop action is observed.
    Drop,
    Reject,
}

impl BtnId {
    fn focus(self) -> DeliveryFocus {
        match self {
            BtnId::Send => DeliveryFocus::SendOk,
            BtnId::Cancel => DeliveryFocus::GridCancel,
            BtnId::RecipientOk => DeliveryFocus::RecipientOk,
            BtnId::Exit => DeliveryFocus::Exit,
            BtnId::Take => DeliveryFocus::TakeBtn,
            BtnId::Drop => DeliveryFocus::DropBtn,
            BtnId::Reject => DeliveryFocus::RejectBtn,
        }
    }

    /// The caption the flat fallback draws until the button art loads; the
    /// art carries its own. The wire command behind Return is PBX Reject.
    fn caption(self) -> &'static str {
        match self {
            BtnId::Send | BtnId::RecipientOk => "OK",
            BtnId::Cancel => "Cancel",
            BtnId::Exit => "Exit",
            BtnId::Take => "Take",
            BtnId::Drop => "Drop",
            BtnId::Reject => "Return",
        }
    }

    fn outgoing(self) -> bool {
        matches!(
            self,
            BtnId::Send | BtnId::Cancel | BtnId::RecipientOk | BtnId::Exit
        )
    }

    fn art(self) -> MenuCellArt {
        match self {
            BtnId::Send => MenuCellArt::Ok,
            BtnId::Cancel => MenuCellArt::Cancel,
            BtnId::RecipientOk => MenuCellArt::OkPlain,
            BtnId::Exit => MenuCellArt::Exit,
            BtnId::Take => MenuCellArt::Take,
            BtnId::Drop => MenuCellArt::Drop,
            BtnId::Reject => MenuCellArt::Return,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    RecipientLabel,
    RecipientValue,
    CellQty(usize),
    StagedGil,
    SenderLine,
    Spinner(SpinnerSlot),
    /// A cell of the gil amount control that replaces the item card.
    Price(SpinnerSlot),
    DetailName,
    DetailRow(usize),
    InvRow(usize),
    InvQty(usize),
    Button(BtnId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IconId {
    Cell(usize),
    Inv(usize),
    Detail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameId {
    Cell(usize),
    GilField,
    RecipientField,
    SpinnerBox,
    Button(BtnId),
}

/// This screen's item detail badge row (kuluu-next-zdd.14.3).
#[derive(Component)]
pub(crate) struct DeliveryDetailBadges;

#[derive(Component)]
pub(crate) struct DeliveryScreenRoot;

#[derive(Component)]
pub(crate) struct DeliveryText(Role);

#[derive(Component)]
pub(crate) struct DeliveryIcon(IconId);

#[derive(Component)]
pub(crate) struct DeliveryFrame(FrameId);

/// The item card of the detail strip, hidden while the gil amount is entered.
#[derive(Component)]
pub(crate) struct DeliveryDetailCard;

/// The gil amount control that takes the item card's place in the detail strip.
#[derive(Component)]
pub(crate) struct DeliveryPricePanel;

/// The cursor bar behind list row `i`.
#[derive(Component)]
pub(crate) struct DeliveryRowBar(usize);

const RECIPIENT_FIELD_HEIGHT_PX: f32 = 24.0;
const RECIPIENT_FIELD_BG: Color = Color::srgba(0.0, 0.02, 0.35, 0.9);

pub(crate) fn spawn_delivery_screen(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = transparent_placeholder(&mut images);

    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            DeliveryScreenRoot,
            // The reference draws no compass or clock in the send window.
            super::item_screen::CoversCompassClock,
            exchange_panes::root_node(),
        ))
        .with_children(|root| {
            exchange_panes::spawn_upper(
                root,
                |left| {
                    left.spawn(exchange_panes::pane(menu_frame()))
                        .with_children(|grid| {
                            exchange_panes::spawn_gil_row(
                                grid,
                                |_| {},
                                |gil| {
                                    gil.spawn((
                                        DeliveryFrame(FrameId::GilField),
                                        MenuCellFocus(false),
                                        MenuCellCursor::Hidden,
                                        exchange_panes::gil_amount_node(),
                                        BorderColor::all(theme::CELL_EDGE),
                                        BackgroundColor(GIL_FIELD_BG),
                                    ))
                                    .with_children(|field| {
                                        menu_cell_art::spawn_art_layer(
                                            field,
                                            MenuCellArt::GilField,
                                        );
                                        spawn_text(field, Role::StagedGil, 12.0, theme::TEXT);
                                    });
                                },
                            );
                            exchange_panes::spawn_grid(
                                grid,
                                |slots| {
                                    for slot in 0..GRID_SLOTS {
                                        spawn_slot_cell(slots, slot, placeholder.clone());
                                    }
                                },
                                |buttons| {
                                    spawn_button(buttons, BtnId::Send);
                                    spawn_button(buttons, BtnId::Cancel);
                                },
                            );
                        });
                    left.spawn(exchange_panes::lower_pane(menu_frame()))
                        .with_children(|lower| {
                            spawn_row_hidden(lower, Role::RecipientLabel, 13.0, theme::TEXT);
                            spawn_row_hidden(lower, Role::SenderLine, 13.0, theme::TEXT);
                            lower
                                .spawn((
                                    DeliveryFrame(FrameId::RecipientField),
                                    MenuCellCursor::Hidden,
                                    Node {
                                        height: pt(RECIPIENT_FIELD_HEIGHT_PX),
                                        border: UiRect::all(pt(1.0)),
                                        align_items: AlignItems::Center,
                                        padding: UiRect::left(pt(4.0)),
                                        // Room at the left for the pointer.
                                        margin: UiRect::horizontal(pt(12.0)),
                                        ..default()
                                    },
                                    BorderColor::all(theme::CELL_EDGE),
                                    BackgroundColor(RECIPIENT_FIELD_BG),
                                ))
                                .with_children(|field| {
                                    menu_cell_art::spawn_pointer_anchor(field);
                                    // The name clips here, not on the field: the
                                    // pointer hangs outside the field's left edge.
                                    field.spawn(list_view::row_label_clip()).with_children(
                                        |clip| {
                                            spawn_text(
                                                clip,
                                                Role::RecipientValue,
                                                13.0,
                                                theme::TEXT,
                                            );
                                        },
                                    );
                                });
                            exchange_panes::spawn_button_row(lower, |buttons| {
                                for id in [
                                    BtnId::RecipientOk,
                                    BtnId::Take,
                                    BtnId::Drop,
                                    BtnId::Exit,
                                    BtnId::Reject,
                                ] {
                                    spawn_button(buttons, id);
                                }
                            });
                        });
                },
                |list| {
                    for i in 0..LIST_ROWS {
                        spawn_inv_row(list, i, placeholder.clone());
                    }
                },
            );

            exchange_panes::spawn_under(root, |strip| {
                strip
                    .spawn((
                        DeliveryPricePanel,
                        Node {
                            display: Display::None,
                            align_self: AlignSelf::FlexStart,
                            ..default()
                        },
                    ))
                    .with_children(|panel| {
                        digit_spinner::spawn_price_set(panel, |s| DeliveryText(Role::Price(s)));
                    });
                strip
                    .spawn((
                        DeliveryDetailCard,
                        Node {
                            flex_direction: FlexDirection::Column,
                            ..default()
                        },
                    ))
                    .with_children(|detail| {
                        detail.spawn((DeliveryDetailBadges, DetailBadges::node()));
                        detail
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: pt(6.0),
                                ..default()
                            })
                            .with_children(|detail| {
                                let (slot, mut node, face, edge) = list_view::slot_plate();
                                node.width = pt(CELL_PX);
                                node.height = pt(CELL_PX);
                                detail
                                    .spawn((slot, node, face, edge))
                                    .with_children(|plate| {
                                        plate.spawn((
                                            DeliveryIcon(IconId::Detail),
                                            Node {
                                                position_type: PositionType::Absolute,
                                                left: pt(-1.0),
                                                top: pt(-2.0),
                                                width: pt(CELL_PX),
                                                height: pt(CELL_PX),
                                                display: Display::None,
                                                ..default()
                                            },
                                            ImageNode::new(placeholder.clone()),
                                        ));
                                    });
                                detail
                                    .spawn(Node {
                                        flex_direction: FlexDirection::Column,
                                        ..default()
                                    })
                                    .with_children(|card| {
                                        card.spawn(Node {
                                            flex_direction: FlexDirection::Row,
                                            align_items: AlignItems::Center,
                                            column_gap: pt(6.0),
                                            ..default()
                                        })
                                        .with_children(
                                            |head| {
                                                head.spawn((
                                                    DeliveryText(Role::DetailName),
                                                    Text::new(""),
                                                    text_font(13.0),
                                                    TextColor(theme::TITLE),
                                                ));
                                            },
                                        );
                                        for i in 0..style::DETAIL_ROWS_COMPACT {
                                            spawn_row_hidden(
                                                card,
                                                Role::DetailRow(i),
                                                12.0,
                                                theme::TEXT,
                                            );
                                        }
                                    });
                            });
                    });
            });

            // The staging counter has no observed reference place yet; it
            // follows the panes.
            let (mut n, bg, bd) = menu_frame();
            n.display = Display::None;
            root.spawn((DeliveryFrame(FrameId::SpinnerBox), n, bg, bd))
                .with_children(|p| {
                    digit_spinner::spawn_row(p, digit_spinner::slots(), |s| {
                        DeliveryText(Role::Spinner(s))
                    });
                });
        });
}

fn spawn_text(p: &mut ChildSpawnerCommands, role: Role, size: f32, color: Color) {
    style::spawn_text(p, DeliveryText(role), size, color).insert(TextLayout::no_wrap());
}

fn spawn_row_hidden(p: &mut ChildSpawnerCommands, role: Role, size: f32, color: Color) {
    p.spawn((
        DeliveryText(role),
        TintedText::default(),
        text_font(size),
        TextColor(color),
        Node {
            display: Display::None,
            ..default()
        },
    ));
}

/// A grid slot: the cell art, then the item icon and its stack count over it.
fn spawn_slot_cell(p: &mut ChildSpawnerCommands, slot: usize, placeholder: Handle<Image>) {
    p.spawn((
        DeliveryFrame(FrameId::Cell(slot)),
        MenuCellFocus(false),
        MenuCellCursor::Hidden,
        exchange_panes::cell_node(),
        BorderColor::all(theme::CELL_EDGE),
        BackgroundColor(theme::CELL_BG),
    ))
    .with_children(|cell| {
        menu_cell_art::spawn_art_layer(cell, MenuCellArt::Slot);
        cell.spawn((
            DeliveryIcon(IconId::Cell(slot)),
            Node {
                width: pt(CELL_PX - 4.0),
                height: pt(CELL_PX - 4.0),
                flex_shrink: 0.0,
                display: Display::None,
                ..default()
            },
            ImageNode::new(placeholder),
        ));
        crate::hud::item_grid::spawn_stack_count(
            cell,
            DeliveryText(Role::CellQty(slot)),
            Node {
                position_type: PositionType::Absolute,
                right: pt(-1.0),
                bottom: pt(-3.0),
                ..default()
            },
        );
    });
}

fn spawn_button(p: &mut ChildSpawnerCommands, id: BtnId) {
    p.spawn((
        DeliveryFrame(FrameId::Button(id)),
        MenuCellFocus(false),
        MenuCellCursor::Hidden,
        Node {
            display: Display::None,
            ..exchange_panes::button_node()
        },
        BackgroundColor(theme::CELL_BG),
        BorderColor::all(theme::CELL_EDGE),
    ))
    .with_children(|b| {
        menu_cell_art::spawn_art_layer(b, id.art());
        b.spawn((
            DeliveryText(Role::Button(id)),
            Text::new(id.caption()),
            text_font(10.0),
            TextColor(theme::TEXT),
        ));
        if id == BtnId::Reject {
            // Last child, so it draws over the art and the caption.
            b.spawn((
                ReturnDimVeil,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    right: Val::ZERO,
                    top: Val::ZERO,
                    bottom: Val::ZERO,
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(theme::FRAME_BG),
            ));
        }
    });
}

/// Covers the Return button while it is drawn dimmed, fading it toward the
/// pane behind it. The reference draws the dimmed button faint and almost
/// transparent.
#[derive(Component)]
pub(crate) struct ReturnDimVeil;

/// Whether Return is drawn dimmed. The reference dimmed it for an auction
/// house parcel while the cursor was on the buttons, and drew it plain while
/// the cursor was on the grid. The dimmed button still takes the cursor.
pub fn return_dimmed(d: &DeliveryBoxState, screen: &DeliveryScreenState) -> bool {
    d.box_no == DeliveryBoxNo::Incoming
        && matches!(
            screen.focus,
            DeliveryFocus::TakeBtn | DeliveryFocus::DropBtn | DeliveryFocus::RejectBtn
        )
        && auction_house_sender(focused_sender(d, screen))
}

/// Swaps the item card for the gil amount control while it is open, and draws
/// the control's field background, which has no text node.
fn update_price_panel(
    screen: Res<DeliveryScreenState>,
    mut panels: Query<&mut Node, (With<DeliveryPricePanel>, Without<DeliveryDetailCard>)>,
    mut cards: Query<&mut Node, (With<DeliveryDetailCard>, Without<DeliveryPricePanel>)>,
    mut fields: Query<(&DeliveryText, &mut BackgroundColor), Without<Text>>,
) {
    let entering = screen
        .selector
        .as_ref()
        .filter(|b| matches!(b.target, SpinnerTarget::Gil { .. }));
    let show = |wanted: bool| {
        if wanted {
            Display::Flex
        } else {
            Display::None
        }
    };
    for (mut node, want) in panels
        .iter_mut()
        .map(|n| (n, show(entering.is_some())))
        .chain(cards.iter_mut().map(|n| (n, show(entering.is_none()))))
    {
        if node.display != want {
            node.display = want;
        }
    }
    for (tag, mut background) in &mut fields {
        let Role::Price(SpinnerSlot::Field) = tag.0 else {
            continue;
        };
        let want = entering.map_or(Color::NONE, |b| {
            digit_spinner::slot_style(&b.spinner, SpinnerSlot::Field, b.target.unit()).2
        });
        if background.0 != want {
            background.0 = want;
        }
    }
}

fn update_return_veil(
    state: Res<SceneState>,
    screen: Res<DeliveryScreenState>,
    mut veils: Query<&mut Node, With<ReturnDimVeil>>,
) {
    let dimmed = state
        .snapshot
        .delivery_box
        .as_ref()
        .is_some_and(|d| return_dimmed(d, &screen));
    let want = if dimmed { Display::Flex } else { Display::None };
    for mut node in &mut veils {
        if node.display != want {
            node.display = want;
        }
    }
}

/// Stands in for the Delivery Box chooser, which the generic dialog owner
/// draws, so the compass and clock yield to it as the reference's do.
#[derive(Component)]
pub(crate) struct DeliveryChooserCover;

fn spawn_chooser_cover(mut commands: Commands) {
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        DeliveryChooserCover,
        super::item_screen::CoversCompassClock,
        Node {
            position_type: PositionType::Absolute,
            width: Val::ZERO,
            height: Val::ZERO,
            display: Display::None,
            ..default()
        },
    ));
}

/// The reference hides the compass and clock from the chooser on, through
/// the Receive window and its question; the delivery window covers them
/// while a box is open.
fn cover_compass_for_chooser(
    state: Res<SceneState>,
    mut covers: Query<&mut Node, With<DeliveryChooserCover>>,
) {
    let chooser = state
        .snapshot
        .dialog
        .as_ref()
        .is_some_and(|dialog| dialog.is_delivery_chooser());
    let want = if chooser {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut covers {
        if node.display != want {
            node.display = want;
        }
    }
}

/// A list row through the shared compact item row: cursor bar, icon with
/// its stack count on it, and the clipped name. The reference draws every
/// row's slot, with or without an item.
fn spawn_inv_row(p: &mut ChildSpawnerCommands, i: usize, placeholder: Handle<Image>) {
    list_view::spawn_compact_item_row(
        p,
        placeholder,
        (),
        DeliveryRowBar(i),
        DeliveryIcon(IconId::Inv(i)),
        DeliveryText(Role::InvQty(i)),
        DeliveryText(Role::InvRow(i)),
    );
}

/// Rebuild the deliverable inventory list only when the snapshot changes.
pub(crate) fn rebuild_delivery_inventory(
    state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut inv: ResMut<DeliveryInventory>,
) {
    if !state.is_changed() {
        return;
    }
    let snap = &state.snapshot;
    let Some(d) = snap.delivery_box.as_ref() else {
        if !inv.rows.is_empty() {
            inv.rows.clear();
        }
        if !inv.slot_log_names.is_empty() {
            inv.slot_log_names.clear();
        }
        return;
    };
    let table = icon_cache.table(&dat_root);
    let dat = |item_no: u16| -> (String, u16, u8) {
        let s = table
            .as_ref()
            .and_then(|t| crate::hud::item_detail::lookup_static(t, item_no));
        let (flags, item_type) = s.as_ref().map_or((0, 0), |s| (s.flags, s.item_type));
        (
            crate::hud::bazaar_view::item_name(item_no, s.map(|s| s.name)),
            flags,
            item_type,
        )
    };
    let rows = build_inventory(snap, dat);
    if inv.rows != rows {
        inv.rows = rows;
    }
    let slot_log_names: Vec<Option<String>> = d
        .slots
        .iter()
        .map(|cell| {
            cell.as_ref().map(|it| {
                table
                    .as_ref()
                    .and_then(|t| crate::hud::item_detail::lookup_static(t, it.item_no))
                    .map(|s| s.log_name)
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| {
                        ffxi_vocab::item_names::lookup(it.item_no)
                            .map_or_else(|| format!("item #{}", it.item_no), str::to_lowercase)
                    })
            })
        })
        .collect();
    if inv.slot_log_names != slot_log_names {
        inv.slot_log_names = slot_log_names;
    }
}

/// What the field shows: the edit buffer with a bar caret at the insertion
/// point, else the committed name. The reference prints no status text in the
/// field, so a pending or refused check keeps showing the name.
fn recipient_value_text(d: &DeliveryBoxState, screen: &DeliveryScreenState) -> String {
    if let Some(buf) = &screen.recipient_buf {
        return format!("{buf}{CARET}");
    }
    screen
        .recipient_draft
        .clone()
        .or_else(|| d.recipient.clone())
        .unwrap_or_default()
}

/// The caret glyph, the same bar the shared text field draws.
const CARET: char = '|';

/// Committed recipient name colour, sampled from the reference's yellow-green
/// text.
const COMMITTED_NAME: Color = Color::srgb(207.0 / 255.0, 191.0 / 255.0, 0.0);

/// The inventory list viewport only moves while the cursor is in the list, so
/// a background inventory change does not scroll it under the player.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_delivery_screen(
    state: Res<SceneState>,
    screen: Res<DeliveryScreenState>,
    inv: Res<DeliveryInventory>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut badges_q: Query<&mut DetailBadges, With<DeliveryDetailBadges>>,
    mut root_q: Query<
        &mut Node,
        (
            With<DeliveryScreenRoot>,
            Without<DeliveryText>,
            Without<DeliveryIcon>,
            Without<DeliveryFrame>,
        ),
    >,
    mut text_q: Query<
        (
            &DeliveryText,
            Option<&ChildOf>,
            &mut Text,
            Option<&mut TintedText>,
            &mut TextColor,
            &mut Node,
            Option<&mut BackgroundColor>,
        ),
        (
            Without<DeliveryScreenRoot>,
            Without<DeliveryIcon>,
            Without<DeliveryFrame>,
        ),
    >,
    mut icon_q: Query<
        (&DeliveryIcon, &mut Node, &mut ImageNode),
        (
            Without<DeliveryScreenRoot>,
            Without<DeliveryText>,
            Without<DeliveryFrame>,
        ),
    >,
    mut frame_q: Query<
        (
            &DeliveryFrame,
            &mut Node,
            &mut BorderColor,
            &mut BackgroundColor,
            Option<&mut MenuCellFocus>,
            Option<&mut MenuCellCursor>,
            Has<MenuCellArtLoaded>,
        ),
        (
            Without<DeliveryScreenRoot>,
            Without<DeliveryText>,
            Without<DeliveryIcon>,
        ),
    >,
    mut bar_q: Query<(&DeliveryRowBar, &mut Visibility)>,
    pointer_ready: Option<Res<MenuPointerReady>>,
) {
    let snap = &state.snapshot;
    let Some(d) = snap.delivery_box.as_ref() else {
        if let Ok(mut node) = root_q.single_mut() {
            if node.display != Display::None {
                node.display = Display::None;
                // The shared pointer follows any cell that still asks for it.
                for (.., cursor, _) in frame_q.iter_mut() {
                    if let Some(mut cursor) = cursor {
                        *cursor = MenuCellCursor::Hidden;
                    }
                }
            }
        }
        return;
    };
    if let Ok(mut node) = root_q.single_mut() {
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
    }

    let outgoing = d.box_no == DeliveryBoxNo::Outgoing;
    let focus = screen.focus;
    let staged_gil: u32 = d
        .slots
        .iter()
        .flatten()
        .filter(|s| s.item_no == GIL_ITEM_NO)
        .map(|s| s.quantity)
        .sum();
    // Detail: the item under focus (inventory row or grid slot).
    let focus_item = match focus {
        DeliveryFocus::InvRow(i) => inv.rows.get(i).map(|r| r.item_no),
        _ => focused_slot(&screen)
            .and_then(|i| d.slots.get(i))
            .and_then(|c| c.as_ref())
            .map(|it| it.item_no),
    };
    let focus_slot = match focus {
        DeliveryFocus::InvRow(i) => inv
            .rows
            .get(i)
            .map(|r| (ffxi_proto::map::container::LOC_INVENTORY, r.inv_slot)),
        _ => None,
    };
    // The reference leaves the strip empty with no item under the cursor.
    let (detail_name, detail_rows) = match focus_item {
        Some(_) => item_ui::focus_detail(focus_item, focus_slot, snap, &dat_root, &mut icon_cache),
        None => Default::default(),
    };
    let badge_input = item_ui::with_slot(
        item_ui::badge_input(focus_item, &dat_root, &mut icon_cache),
        focus_slot,
        snap,
    );
    for mut badges in &mut badges_q {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }

    let total = inv.rows.len();
    let inv_cursor = match focus {
        DeliveryFocus::InvRow(i) => i,
        _ => screen.last_inv_row.min(total.saturating_sub(1)),
    };
    let inv_start = screen.viewport.start.min(ListViewport::max_start(total));

    // Text nodes.
    for (tag, parent, mut text, mut ti, mut color, mut node, background) in text_q.iter_mut() {
        if let Some(mut background) = background {
            let want = spinner_slot_bg(&screen, tag.0);
            if background.0 != want {
                background.0 = want;
            }
        }
        let button_art = matches!(tag.0, Role::Button(_))
            && parent
                .and_then(|parent| frame_q.get(parent.parent()).ok())
                .is_some_and(|(.., loaded)| loaded);
        let (s, c, visible) = text_value(
            tag.0,
            d,
            &screen,
            outgoing,
            staged_gil,
            button_art,
            &inv.rows,
            inv_start,
            inv_cursor,
            &detail_name,
            &detail_rows,
        );
        write_game_text(&mut text, ti.as_mut(), s);
        if color.0 != c {
            color.0 = c;
        }
        let want = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }

    // Icons.
    for (tag, mut node, mut image) in icon_q.iter_mut() {
        let item_no = match tag.0 {
            IconId::Cell(i) => d.slots.get(i).and_then(|c| c.as_ref()).map(|it| it.item_no),
            IconId::Inv(i) => inv.rows.get(inv_start + i).map(|r| r.item_no),
            IconId::Detail => focus_item,
        };
        let handle = item_no.and_then(|no| icon_cache.ensure(no, &dat_root, &mut images));
        match handle {
            Some(h) => {
                image.image = h;
                if node.display != Display::Flex {
                    node.display = Display::Flex;
                }
                // Sent outgoing cells dim.
                if let IconId::Cell(i) = tag.0 {
                    let sent = d
                        .slots
                        .get(i)
                        .and_then(|c| c.as_ref())
                        .map(|it| it.stat == ffxi_proto::map::pbx::stat::SENT)
                        .unwrap_or(false);
                    image.color = if sent {
                        theme::SENT_ICON_TINT
                    } else {
                        Color::WHITE
                    };
                }
            }
            None => {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
        }
    }

    // While the cursor is in the Recipient pane, the Send grid keeps its
    // tint on the slot it remembers: slot 1 at open, then the slot Escape
    // left.
    let resting_slot = resting_slot(&screen, outgoing);
    let resting_send_ok = outgoing && screen.resting_send_ok && in_recipient_pane(focus);

    // Frames: visibility + focus highlight.
    let pointer_ready = pointer_ready.is_some_and(|ready| ready.0);
    for (tag, mut node, mut border, mut bg, cell_focus, cursor, art_loaded) in frame_q.iter_mut() {
        let (visible, mut focused) = frame_state(
            tag.0,
            outgoing,
            focus,
            screen
                .selector
                .as_ref()
                .is_some_and(|b| matches!(b.target, SpinnerTarget::ItemQty { .. })),
            resting_slot,
        );
        focused |= resting_send_ok && tag.0 == FrameId::Button(BtnId::Send);
        let want = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
        if let Some(mut cell_focus) = cell_focus {
            if cell_focus.0 != focused {
                cell_focus.0 = focused;
            }
        }
        let want_cursor = cursor_for(tag.0, focus, screen.selector.is_some());
        if let Some(mut cursor) = cursor {
            if *cursor != want_cursor {
                *cursor = want_cursor;
            }
        }
        // Loaded art replaces a cell's flat fill and edge. The counter box
        // rests on the panel chrome's edge.
        let flat_edge = match (focused, tag.0) {
            (true, _) => theme::CURSOR,
            (false, FrameId::SpinnerBox) => crate::hud::chrome::PANEL_EDGE,
            (false, _) => theme::CELL_EDGE,
        };
        let (edge, fill) = match tag.0 {
            _ if art_loaded => (Color::NONE, Some(Color::NONE)),
            FrameId::SpinnerBox => (flat_edge, None),
            // The pointer marks the field once its sprites exist.
            FrameId::RecipientField if pointer_ready => {
                (theme::CELL_EDGE, Some(RECIPIENT_FIELD_BG))
            }
            FrameId::RecipientField => (flat_edge, Some(RECIPIENT_FIELD_BG)),
            FrameId::GilField => (flat_edge, Some(GIL_FIELD_BG)),
            FrameId::Button(_) if focused => (flat_edge, Some(theme::CURSOR_BG)),
            FrameId::Button(_) | FrameId::Cell(_) => (flat_edge, Some(theme::CELL_BG)),
        };
        let want_border = BorderColor::all(edge);
        if *border != want_border {
            *border = want_border;
        }
        if let Some(fill) = fill {
            if bg.0 != fill {
                bg.0 = fill;
            }
        }
    }

    for (bar, mut visibility) in &mut bar_q {
        let want = if focus == DeliveryFocus::InvRow(inv_start + bar.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn text_value(
    role: Role,
    d: &DeliveryBoxState,
    screen: &DeliveryScreenState,
    outgoing: bool,
    staged_gil: u32,
    button_art: bool,
    rows: &[InvRow],
    inv_start: usize,
    inv_cursor: usize,
    detail_name: &str,
    detail_rows: &[String],
) -> (String, Color, bool) {
    match role {
        // The Receive grid labels the focused parcel's sender with a bare
        // "Sender:" line above the name.
        Role::RecipientLabel if !outgoing => (
            "Sender:".to_string(),
            theme::TEXT,
            focused_sender(d, screen).is_some(),
        ),
        Role::RecipientLabel => (recipient_label(d, screen), theme::TEXT, outgoing),
        Role::RecipientValue => {
            let color = if screen.recipient_buf.is_some() {
                theme::TEXT
            } else {
                COMMITTED_NAME
            };
            (recipient_value_text(d, screen), color, outgoing)
        }
        Role::CellQty(i) => {
            let qty = d
                .slots
                .get(i)
                .and_then(|c| c.as_ref())
                // A gil cell carries no count; the field above the grid totals it.
                .filter(|it| it.quantity > 1 && it.item_no != GIL_ITEM_NO)
                .map(|it| it.quantity);
            match qty {
                Some(q) => (q.to_string(), theme::TEXT, true),
                None => (String::new(), theme::MUTED, false),
            }
        }
        // Assumed, not observed with gil staged: the field above the grid
        // totals the gil in the box's slots. It reads 0 in an empty box.
        Role::StagedGil => (ffxi_vocab::gil::group_digits(staged_gil), theme::TEXT, true),
        // Retail labels the focused parcel's sender under the Receive grid
        // (untracked note 2026-07-17-moghouse-menu.md,
        // "Delivery Box receive with pending mail").
        // The name sits on its own line below the "Sender:" label, in the
        // committed-name colour.
        Role::SenderLine => match focused_sender(d, screen) {
            Some(name) if !outgoing => (name.to_string(), COMMITTED_NAME, true),
            _ => (String::new(), theme::TEXT, false),
        },
        Role::Spinner(slot) => match &screen.selector {
            Some(b) => {
                let (s, c, _) = digit_spinner::slot_style(&b.spinner, slot, b.target.unit());
                (s, c, true)
            }
            None => (String::new(), theme::TEXT, false),
        },
        Role::Price(slot) => match &screen.selector {
            Some(b) => {
                let (s, c, _) = digit_spinner::slot_style(&b.spinner, slot, b.target.unit());
                (s, c, true)
            }
            None => (String::new(), theme::TEXT, false),
        },
        Role::DetailName => (detail_name.to_string(), theme::TITLE, true),
        Role::DetailRow(i) => match detail_rows.get(i) {
            Some(line) => (line.clone(), theme::TEXT, true),
            None => (String::new(), theme::TEXT, false),
        },
        Role::InvRow(i) => {
            let list_idx = inv_start + i;
            match rows.get(list_idx) {
                Some(r) => {
                    let cursor =
                        matches!(screen.focus, DeliveryFocus::InvRow(_)) && list_idx == inv_cursor;
                    (r.name.clone(), inv_row_color(r, cursor), true)
                }
                None => (String::new(), theme::TEXT, false),
            }
        }
        Role::InvQty(i) => match rows.get(inv_start + i) {
            Some(r) => match crate::hud::item_screen::stack_count_label(r.item_no, r.quantity) {
                Some(label) => (label, theme::TEXT, true),
                None => (String::new(), theme::TEXT, false),
            },
            None => (String::new(), theme::TEXT, false),
        },
        Role::Button(id) => (id.caption().to_string(), theme::TEXT, !button_art),
    }
}

fn inv_row_color(row: &InvRow, cursor: bool) -> Color {
    list_view::row_color(cursor && !row.dim, !row.dim)
}

/// The grid cell the panel is acting on: the focused cell, or the cell the
/// focused action button acts on.
fn focused_slot(screen: &DeliveryScreenState) -> Option<usize> {
    match screen.focus {
        DeliveryFocus::Slot(i) => Some(i),
        DeliveryFocus::TakeBtn | DeliveryFocus::DropBtn | DeliveryFocus::RejectBtn => {
            Some(screen.last_in_slot)
        }
        _ => None,
    }
}

fn in_recipient_pane(focus: DeliveryFocus) -> bool {
    matches!(
        focus,
        DeliveryFocus::Recipient | DeliveryFocus::RecipientOk | DeliveryFocus::Exit
    )
}

/// The Send slot the grid keeps tinted while the Recipient pane has focus.
fn resting_slot(screen: &DeliveryScreenState, outgoing: bool) -> Option<usize> {
    (outgoing && !screen.resting_send_ok && in_recipient_pane(screen.focus))
        .then_some(screen.last_out_slot)
}

/// "Recipient", with the state of the parcel under the grid cursor. A staged
/// parcel anywhere reads as preparing while the cursor is on no parcel.
fn recipient_label(d: &DeliveryBoxState, screen: &DeliveryScreenState) -> String {
    use ffxi_proto::map::pbx::stat;
    let slot = focused_slot(screen).or_else(|| resting_slot(screen, true));
    let state = slot
        .and_then(|i| d.slots.get(i))
        .and_then(|c| c.as_ref())
        .map(|it| it.stat)
        .or_else(|| {
            d.slots
                .iter()
                .flatten()
                .any(|s| s.item_no != 0 && s.stat != stat::SENT && s.stat != stat::CANCELED)
                .then_some(stat::STAGED)
        });
    match state {
        None => "Recipient",
        Some(stat::SENT) => "Recipient (sent)",
        Some(stat::CANCELED) => "Recipient (canceled)",
        Some(_) => "Recipient (preparing)",
    }
    .to_string()
}

fn frame_state(
    id: FrameId,
    outgoing: bool,
    focus: DeliveryFocus,
    item_selector_active: bool,
    resting_slot: Option<usize>,
) -> (bool, bool) {
    match id {
        FrameId::Cell(i) => (
            true,
            focus == DeliveryFocus::Slot(i) || resting_slot == Some(i),
        ),
        FrameId::GilField => (true, focus == DeliveryFocus::Gil),
        FrameId::RecipientField => (outgoing, focus == DeliveryFocus::Recipient),
        FrameId::SpinnerBox => (item_selector_active, false),
        FrameId::Button(bid) => (bid.outgoing() == outgoing, focus == bid.focus()),
    }
}

/// The pointer on the cell under the cursor. The grid's menu `delivery`
/// draws the framed pointer; the lower pane's menus `stringdl` and `post2`
/// draw the hand, as the gil field does in the trade window. The quantity
/// counter and the item list take the cursor away from the panes.
fn cursor_for(id: FrameId, focus: DeliveryFocus, selector_active: bool) -> MenuCellCursor {
    if selector_active {
        return MenuCellCursor::Hidden;
    }
    match id {
        FrameId::Cell(i) if focus == DeliveryFocus::Slot(i) => MenuCellCursor::Framed,
        FrameId::Button(bid) if focus == bid.focus() => match bid {
            BtnId::Send | BtnId::Cancel => MenuCellCursor::Framed,
            _ => MenuCellCursor::Side,
        },
        FrameId::GilField if focus == DeliveryFocus::Gil => MenuCellCursor::Side,
        FrameId::RecipientField if focus == DeliveryFocus::Recipient => MenuCellCursor::Side,
        _ => MenuCellCursor::Hidden,
    }
}

#[cfg(test)]
mod tests;
