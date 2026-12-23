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
    if state.selector.is_some() {
        return None;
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
    let (Role::Spinner(slot), Some(b)) = (role, screen.selector.as_ref()) else {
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
        spinner: DigitSpinner::new(current_gil),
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

            exchange_panes::spawn_under(root, |detail| {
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
                                .with_children(|head| {
                                    head.spawn((
                                        DeliveryText(Role::DetailName),
                                        Text::new(""),
                                        text_font(13.0),
                                        TextColor(theme::TITLE),
                                    ));
                                });
                                for i in 0..style::DETAIL_ROWS_COMPACT {
                                    spawn_row_hidden(card, Role::DetailRow(i), 12.0, theme::TEXT);
                                }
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
    let resting_slot = (outgoing
        && matches!(
            focus,
            DeliveryFocus::Recipient | DeliveryFocus::RecipientOk | DeliveryFocus::Exit
        ))
    .then_some(screen.last_out_slot);

    // Frames: visibility + focus highlight.
    let pointer_ready = pointer_ready.is_some_and(|ready| ready.0);
    for (tag, mut node, mut border, mut bg, cell_focus, cursor, art_loaded) in frame_q.iter_mut() {
        let (visible, focused) = frame_state(
            tag.0,
            outgoing,
            focus,
            screen.selector.is_some(),
            resting_slot,
        );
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
        Role::RecipientLabel => (
            // Sent slots only dim their icon; the label keeps its plain form.
            if d.slots
                .iter()
                .flatten()
                .any(|s| s.item_no != 0 && s.stat != ffxi_proto::map::pbx::stat::SENT)
            {
                "Recipient (preparing)".to_string()
            } else {
                "Recipient".to_string()
            },
            theme::TEXT,
            outgoing,
        ),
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
                .filter(|it| it.quantity > 1)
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

fn frame_state(
    id: FrameId,
    outgoing: bool,
    focus: DeliveryFocus,
    selector_active: bool,
    resting_slot: Option<usize>,
) -> (bool, bool) {
    match id {
        FrameId::Cell(i) => (
            true,
            focus == DeliveryFocus::Slot(i) || resting_slot == Some(i),
        ),
        FrameId::GilField => (true, focus == DeliveryFocus::Gil),
        FrameId::RecipientField => (outgoing, focus == DeliveryFocus::Recipient),
        FrameId::SpinnerBox => (selector_active, false),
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
mod tests {
    use super::*;
    use kuluu_snapshot::DeliverySlot;

    #[test]
    fn the_send_box_names_its_observed_help_text() {
        let outgoing = DeliveryBoxState {
            box_no: DeliveryBoxNo::Outgoing,
            slots: vec![None; GRID_SLOTS],
            ..Default::default()
        };
        let mut screen = DeliveryScreenState::default();
        screen.open(DeliveryBoxNo::Outgoing);
        assert_eq!(
            help_bar_content(&screen, Some(&outgoing)).map(|(title, _)| title),
            Some("Deliveries")
        );
        screen.focus = DeliveryFocus::Slot(4);
        assert_eq!(
            help_bar_content(&screen, Some(&outgoing)).map(|(title, _)| title),
            Some("Cancel Delivery")
        );
        for focus in [DeliveryFocus::SendOk, DeliveryFocus::GridCancel] {
            screen.focus = focus;
            assert_eq!(
                help_bar_content(&screen, Some(&outgoing)).map(|(title, _)| title),
                Some("Cancel Delivery")
            );
        }
        for focus in [DeliveryFocus::RecipientOk, DeliveryFocus::Exit] {
            screen.focus = focus;
            assert_eq!(
                help_bar_content(&screen, Some(&outgoing)).map(|(title, _)| title),
                Some("Deliveries")
            );
        }
        // An empty slot with a confirmed recipient keeps the window's help.
        let named = DeliveryBoxState {
            recipient_status: RecipientStatus::Ok {
                same_account: false,
            },
            ..outgoing.clone()
        };
        screen.focus = DeliveryFocus::Slot(0);
        assert_eq!(
            help_bar_content(&screen, Some(&named)),
            Some(SEND_HELP),
            "not Cancel Delivery"
        );
        // Every other stop keeps it too once the recipient is confirmed.
        for focus in [
            DeliveryFocus::SendOk,
            DeliveryFocus::Recipient,
            DeliveryFocus::RecipientOk,
        ] {
            screen.focus = focus;
            assert_eq!(help_bar_content(&screen, Some(&named)), Some(SEND_HELP));
        }
        let mut staged = named.clone();
        staged.slots[0] = Some(DeliverySlot::default());
        screen.focus = DeliveryFocus::Slot(0);
        assert_eq!(
            help_bar_content(&screen, Some(&staged)),
            Some(SEND_HELP),
            "a filled slot keeps the title"
        );
        let unnamed = DeliveryBoxState {
            recipient_status: RecipientStatus::Unset,
            ..staged
        };
        assert_eq!(help_bar_content(&screen, Some(&unnamed)), None);
        let incoming = DeliveryBoxState {
            box_no: DeliveryBoxNo::Incoming,
            ..outgoing.clone()
        };
        screen.focus = DeliveryFocus::Slot(0);
        assert_eq!(
            help_bar_content(&screen, Some(&incoming)),
            Some(("Delivery Box", "Select an item from the delivery box."))
        );
        assert_eq!(help_bar_content(&screen, None), None);
    }

    #[test]
    fn receive_filled_slot_keeps_title_and_take_has_its_own_help() {
        let mut d = status_of(None, RecipientStatus::Unset);
        d.box_no = DeliveryBoxNo::Incoming;
        d.slots = vec![None; GRID_SLOTS];
        d.slots[0] = Some(DeliverySlot {
            item_no: ffxi_proto::map::GIL_ITEM_NO,
            quantity: 6,
            counterpart: Some("AH-Jeuno".into()),
            ..Default::default()
        });
        let mut screen = DeliveryScreenState {
            focus: DeliveryFocus::Slot(0),
            ..Default::default()
        };
        assert_eq!(
            help_bar_content(&screen, Some(&d)),
            Some(("Delivery Box", "Select an item from the delivery box."))
        );
        screen.focus = DeliveryFocus::TakeBtn;
        assert_eq!(
            help_bar_content(&screen, Some(&d)),
            Some(("Delivery Box", "Take item out of delivery box."))
        );
    }

    #[test]
    fn receive_sender_is_a_label_with_a_yellow_name_below() {
        let mut d = status_of(None, RecipientStatus::Unset);
        d.box_no = DeliveryBoxNo::Incoming;
        d.slots = vec![None; GRID_SLOTS];
        d.slots[0] = Some(DeliverySlot {
            item_no: 9,
            quantity: 1,
            counterpart: Some("AH-Jeuno".into()),
            ..Default::default()
        });
        let screen = DeliveryScreenState {
            focus: DeliveryFocus::Slot(0),
            ..Default::default()
        };
        let value = |role, screen: &DeliveryScreenState| {
            text_value(role, &d, screen, false, 0, false, &[], 0, 0, "", &[])
        };
        assert_eq!(
            value(Role::RecipientLabel, &screen),
            ("Sender:".to_string(), theme::TEXT, true)
        );
        assert_eq!(
            value(Role::SenderLine, &screen),
            ("AH-Jeuno".to_string(), COMMITTED_NAME, true)
        );
        let empty = DeliveryScreenState {
            focus: DeliveryFocus::Slot(1),
            ..Default::default()
        };
        assert!(!value(Role::RecipientLabel, &empty).2);
        assert!(!value(Role::SenderLine, &empty).2);
    }

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    fn delivery_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Image>();
        app.init_resource::<ItemDatRoot>();
        app.init_resource::<ItemIconCache>();
        app.init_resource::<SceneState>();
        app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();
        app.init_resource::<Time>();
        app.init_schedule(EnterGame);
        app.add_plugins(DeliveryPresentationPlugin::new(EnterGame));
        app
    }

    /// The plugin alone, with its required providers, spawns one window on
    /// its schedule and keeps it out of the layout while no box is open.
    #[test]
    fn the_plugin_spawns_one_closed_window_on_its_schedule() {
        let mut app = delivery_app();
        app.update();
        let roots = |app: &mut App| {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, With<DeliveryScreenRoot>>();
            q.iter(world).map(|node| node.display).collect::<Vec<_>>()
        };
        assert!(roots(&mut app).is_empty());
        app.world_mut().run_schedule(EnterGame);
        app.update();
        assert_eq!(roots(&mut app), [Display::None]);
    }

    #[test]
    fn a_ready_button_only_hides_its_own_fallback_caption() {
        let mut app = delivery_app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .delivery_box = Some(DeliveryBoxState {
            box_no: DeliveryBoxNo::Outgoing,
            slots: vec![None; GRID_SLOTS],
            ..default()
        });
        app.world_mut().run_schedule(EnterGame);
        let world = app.world_mut();
        let mut layers = world.query::<(Entity, &MenuCellArt)>();
        let exit = layers
            .iter(world)
            .find_map(|(entity, art)| (*art == MenuCellArt::Exit).then_some(entity))
            .unwrap();
        world.entity_mut(exit).remove::<MenuCellArt>();
        app.update();
        app.update();
        let world = app.world_mut();
        let mut labels = world.query::<(&DeliveryText, &Node)>();
        let mut caption = |id| {
            labels
                .iter(world)
                .find_map(|(role, node)| (role.0 == Role::Button(id)).then_some(node.display))
                .unwrap()
        };
        assert_eq!(caption(BtnId::Send), Display::None);
        assert_eq!(caption(BtnId::Cancel), Display::None);
        assert_eq!(caption(BtnId::RecipientOk), Display::None);
        assert_eq!(caption(BtnId::Exit), Display::Flex);
    }

    /// The send window covers the compass and clock like the shop does.
    #[test]
    fn the_window_root_covers_the_compass_and_clock() {
        let mut app = delivery_app();
        app.world_mut().run_schedule(EnterGame);
        let world = app.world_mut();
        let mut q = world.query_filtered::<(), (
            With<DeliveryScreenRoot>,
            With<crate::hud::item_screen::CoversCompassClock>,
        )>();
        assert_eq!(q.iter(world).count(), 1);
    }

    /// The picker the player actually sees: spawn the panel, open a stack
    /// quantity on it, run the real update system, and read the drawn row back
    /// off the entities. Covers the spawn/marker/update wiring that a direct
    /// `slot_style` call cannot.
    #[test]
    fn the_spawned_panel_draws_the_shared_quantity_row() {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Image>();
        app.init_resource::<ItemDatRoot>();
        app.init_resource::<ItemIconCache>();
        app.init_resource::<DeliveryInventory>();
        app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();

        let mut screen = DeliveryScreenState::default();
        screen.open(DeliveryBoxNo::Outgoing);
        screen.selector = Some(SpinnerBinding {
            spinner: DigitSpinner::item(12),
            target: SpinnerTarget::ItemQty {
                inv_slot: 1,
                out_slot: 0,
            },
        });
        app.insert_resource(screen);
        app.insert_resource(SceneState {
            snapshot: SceneSnapshot {
                delivery_box: Some(DeliveryBoxState {
                    box_no: DeliveryBoxNo::Outgoing,
                    slots: vec![None; GRID_SLOTS],
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        });

        app.add_systems(Startup, spawn_delivery_screen);
        app.add_systems(Update, update_delivery_screen);
        app.update();

        let drawn = drawn_spinner_row(&mut app);
        assert_eq!(drawn, "All \u{25c4} 1/12 \u{25ba}");
    }

    /// Until the menu art loads, cells and the recipient field keep a flat
    /// edge, and focus marks the field.
    #[test]
    fn flat_cells_mark_focus_until_their_art_loads() {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Image>();
        app.init_resource::<ItemDatRoot>();
        app.init_resource::<ItemIconCache>();
        app.init_resource::<DeliveryInventory>();
        app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();
        let mut screen = DeliveryScreenState::default();
        screen.open(DeliveryBoxNo::Outgoing);
        screen.focus = DeliveryFocus::Slot(0);
        app.insert_resource(screen);
        app.insert_resource(SceneState {
            snapshot: SceneSnapshot {
                delivery_box: Some(DeliveryBoxState {
                    box_no: DeliveryBoxNo::Outgoing,
                    slots: vec![None; GRID_SLOTS],
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        });
        app.add_systems(Startup, spawn_delivery_screen);
        app.add_systems(Update, update_delivery_screen);
        app.update();

        let edge = |app: &mut App, want: fn(FrameId) -> bool| {
            let world = app.world_mut();
            let mut q = world.query::<(&DeliveryFrame, &BorderColor, &MenuCellFocus)>();
            q.iter(world)
                .find(|(f, ..)| want(f.0))
                .map(|(_, b, focus)| (b.left, focus.0))
                .unwrap()
        };
        let field_edge = |app: &mut App| {
            let world = app.world_mut();
            let mut q = world.query::<(&DeliveryFrame, &BorderColor)>();
            q.iter(world)
                .find(|(f, _)| matches!(f.0, FrameId::RecipientField))
                .map(|(_, b)| b.left)
                .unwrap()
        };
        assert_eq!(field_edge(&mut app), theme::CELL_EDGE);
        assert_eq!(
            edge(&mut app, |id| matches!(id, FrameId::Cell(0))),
            (theme::CURSOR, true)
        );
        assert_eq!(
            edge(&mut app, |id| matches!(id, FrameId::Cell(1))),
            (theme::CELL_EDGE, false)
        );

        app.world_mut().resource_mut::<DeliveryScreenState>().focus = DeliveryFocus::Recipient;
        app.update();
        assert_eq!(field_edge(&mut app), theme::CURSOR);
        // The grid keeps its tint on the remembered slot.
        assert_eq!(
            edge(&mut app, |id| matches!(id, FrameId::Cell(0))),
            (theme::CURSOR, true)
        );
        assert_eq!(
            edge(&mut app, |id| matches!(id, FrameId::Cell(1))),
            (theme::CELL_EDGE, false)
        );
    }

    /// The cursor's pointer follows focus, and the resting slot has none.
    #[test]
    fn the_pointer_kind_follows_the_focused_control() {
        let at = |id, focus| cursor_for(id, focus, false);
        assert_eq!(
            at(FrameId::RecipientField, DeliveryFocus::Recipient),
            MenuCellCursor::Side
        );
        assert_eq!(
            at(FrameId::Cell(0), DeliveryFocus::Recipient),
            MenuCellCursor::Hidden
        );
        assert_eq!(
            at(FrameId::Cell(4), DeliveryFocus::Slot(4)),
            MenuCellCursor::Framed
        );
        assert_eq!(
            at(FrameId::Button(BtnId::Send), DeliveryFocus::SendOk),
            MenuCellCursor::Framed
        );
        assert_eq!(
            at(
                FrameId::Button(BtnId::RecipientOk),
                DeliveryFocus::RecipientOk
            ),
            MenuCellCursor::Side
        );
        assert_eq!(
            at(FrameId::Button(BtnId::Drop), DeliveryFocus::TakeBtn),
            MenuCellCursor::Hidden
        );
        assert_eq!(
            at(FrameId::Button(BtnId::Drop), DeliveryFocus::DropBtn),
            MenuCellCursor::Side
        );
        assert_eq!(
            cursor_for(FrameId::Cell(4), DeliveryFocus::Slot(4), true),
            MenuCellCursor::Hidden
        );
    }

    /// The Send box shows the grid's OK and Cancel and the Recipient pane's
    /// OK and Exit; the Receive box shows Take, Drop and Return.
    #[test]
    fn each_box_shows_its_own_buttons() {
        let shown = |outgoing: bool| {
            [
                BtnId::Send,
                BtnId::Cancel,
                BtnId::RecipientOk,
                BtnId::Exit,
                BtnId::Take,
                BtnId::Drop,
                BtnId::Reject,
            ]
            .into_iter()
            .filter(|id| {
                frame_state(
                    FrameId::Button(*id),
                    outgoing,
                    DeliveryFocus::Slot(0),
                    false,
                    None,
                )
                .0
            })
            .collect::<Vec<_>>()
        };
        assert_eq!(
            shown(true),
            [BtnId::Send, BtnId::Cancel, BtnId::RecipientOk, BtnId::Exit]
        );
        assert_eq!(shown(false), [BtnId::Take, BtnId::Drop, BtnId::Reject]);
    }

    /// The same panel, same nodes, showing a gil amount: only the bound target
    /// changes, and the unit follows it.
    #[test]
    fn the_same_row_draws_a_gil_amount_with_its_unit() {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<Image>();
        app.init_resource::<ItemDatRoot>();
        app.init_resource::<ItemIconCache>();
        app.init_resource::<DeliveryInventory>();
        app.init_resource::<crate::hud::party_frame::PartyFrameSettings>();

        let mut screen = DeliveryScreenState::default();
        screen.open(DeliveryBoxNo::Outgoing);
        let mut spinner = DigitSpinner::new(17_488);
        for _ in 0..3 {
            spinner.left();
        }
        for _ in 0..9 {
            spinner.up();
        }
        screen.selector = Some(SpinnerBinding {
            spinner,
            target: SpinnerTarget::Gil { out_slot: 0 },
        });
        app.insert_resource(screen);
        app.insert_resource(SceneState {
            snapshot: SceneSnapshot {
                delivery_box: Some(DeliveryBoxState {
                    box_no: DeliveryBoxNo::Outgoing,
                    slots: vec![None; GRID_SLOTS],
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        });

        app.add_systems(Startup, spawn_delivery_screen);
        app.add_systems(Update, update_delivery_screen);
        app.update();

        assert_eq!(
            drawn_spinner_row(&mut app),
            "All \u{25c4} 9,000/17,488 G \u{25ba}"
        );
    }

    /// Concatenate the panel's spinner cells in draw order.
    fn drawn_spinner_row(app: &mut App) -> String {
        let mut cells: Vec<(usize, String)> = app
            .world_mut()
            .query::<(&DeliveryText, &Text)>()
            .iter(app.world())
            .filter_map(|(tag, text)| match tag.0 {
                Role::Spinner(slot) => Some((slot_order(slot), text.0.clone())),
                _ => None,
            })
            .collect();
        cells.sort_by_key(|(order, _)| *order);
        cells.into_iter().map(|(_, s)| s).collect()
    }

    fn slot_order(slot: SpinnerSlot) -> usize {
        digit_spinner::slots()
            .position(|s| s == slot)
            .expect("slot is drawn by this panel")
    }

    fn ctx_out(inv_len: usize, recipient_ok: bool) -> DeliveryCtx {
        DeliveryCtx {
            box_no: DeliveryBoxNo::Outgoing,
            inv_len,
            recipient_ok,
        }
    }

    fn ctx_in() -> DeliveryCtx {
        DeliveryCtx {
            box_no: DeliveryBoxNo::Incoming,
            inv_len: 0,
            recipient_ok: false,
        }
    }

    fn button_text(id: BtnId, button_art: bool) -> (String, bool) {
        let state = DeliveryBoxState {
            box_no: DeliveryBoxNo::Incoming,
            slots: vec![None; ffxi_proto::map::pbx::SLOT_COUNT],
            ..Default::default()
        };
        let (text, _, visible) = text_value(
            Role::Button(id),
            &state,
            &DeliveryScreenState::default(),
            false,
            0,
            button_art,
            &[],
            0,
            0,
            "",
            &[],
        );
        (text, visible)
    }

    /// A flat button draws its caption; loaded button art carries its own.
    #[test]
    fn flat_buttons_show_their_captions() {
        assert_eq!(button_text(BtnId::Take, false), ("Take".to_string(), true));
        assert_eq!(
            button_text(BtnId::Reject, false),
            ("Return".to_string(), true)
        );
        assert_eq!(button_text(BtnId::Send, false), ("OK".to_string(), true));
        assert_eq!(button_text(BtnId::Exit, false), ("Exit".to_string(), true));
        assert!(!button_text(BtnId::Take, true).1);
    }

    #[test]
    fn grid_nav_within_4x2() {
        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::Slot(0),
            ..Default::default()
        };
        let ctx = ctx_out(5, true);
        focus_right(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(1));
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(5));
        focus_left(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(4));
        focus_up(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(0));
    }

    /// The Recipient pane's edges in `stringdl`, and Up into the grid at
    /// slot 5.
    #[test]
    fn the_recipient_pane_walks_its_buttons_and_enters_the_grid_at_slot_five() {
        let ctx = ctx_out(0, false);
        let mut s = DeliveryScreenState::default();
        s.open(DeliveryBoxNo::Outgoing);
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::RecipientOk);
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::RecipientOk);
        focus_right(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Exit);
        focus_right(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Exit);
        focus_left(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::RecipientOk);
        focus_up(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Recipient);
        s.last_out_slot = 6;
        focus_up(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(4));
    }

    /// The Send grid's edges with no recipient: rows stop at the top and bottom, the last column
    /// reaches OK or Cancel, and the gil field takes no cursor.
    #[test]
    fn the_send_grid_reaches_ok_and_cancel_and_stops_at_its_rows() {
        let ctx = ctx_out(0, false);
        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::Slot(4),
            ..Default::default()
        };
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(4));
        focus_up(&mut s, &ctx);
        focus_up(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(0));
        for _ in 0..4 {
            focus_right(&mut s, &ctx);
        }
        assert_eq!(s.focus, DeliveryFocus::SendOk);
        focus_right(&mut s, &ctx);
        focus_up(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::SendOk);
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::GridCancel);
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::GridCancel);
        focus_left(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(7));
        focus_right(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::GridCancel);
        focus_up(&mut s, &ctx);
        focus_left(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Slot(3));
    }

    /// With a confirmed recipient the gil field sits above the top row and
    /// OK, and steps down to OK, as `delivery` defines.
    #[test]
    fn a_confirmed_recipient_opens_the_gil_field() {
        let ctx = ctx_out(0, true);
        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::Slot(2),
            ..Default::default()
        };
        focus_up(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Gil);
        focus_up(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Gil);
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::SendOk);
        focus_up(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::Gil);
    }

    /// Retail activates the item list from Enter on an empty slot, not as a
    /// sibling region of the grid (untracked note
    /// 2026-07-17-moghouse-menu.md "Send flow" step 3).
    #[test]
    fn arrows_never_cross_between_the_grid_and_the_item_list() {
        let ctx = ctx_out(20, true);
        for start in [
            DeliveryFocus::Slot(3),
            DeliveryFocus::Slot(7),
            DeliveryFocus::Recipient,
            DeliveryFocus::Gil,
        ] {
            for step in [focus_left, focus_right, focus_up, focus_down] {
                let mut s = DeliveryScreenState {
                    focus: start,
                    ..Default::default()
                };
                step(&mut s, &ctx);
                assert!(
                    !matches!(s.focus, DeliveryFocus::InvRow(_)),
                    "{start:?} reached the item list with an arrow key"
                );
            }
        }

        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::InvRow(4),
            pick_slot: Some(2),
            ..Default::default()
        };
        for step in [focus_left, focus_right, focus_up, focus_down] {
            step(&mut s, &ctx);
            assert!(
                matches!(s.focus, DeliveryFocus::InvRow(_)),
                "an arrow key left the item list"
            );
        }
    }

    /// Enter on an empty slot carries that slot into the list, and Esc takes
    /// the cursor back to it.
    #[test]
    fn the_item_list_remembers_the_slot_it_was_entered_from() {
        let mut s = DeliveryScreenState::default();
        s.open(DeliveryBoxNo::Outgoing);
        assert_eq!(
            s.focus,
            DeliveryFocus::Recipient,
            "retail opens on the name"
        );

        s.enter_item_list(5, 20);
        assert_eq!(s.focus, DeliveryFocus::InvRow(0));
        assert_eq!(s.pick_slot, Some(5));

        focus_down(&mut s, &ctx_out(20, true));
        s.leave_item_list();
        assert_eq!(s.focus, DeliveryFocus::Slot(5));
        assert_eq!(s.pick_slot, None);
        assert_eq!(s.last_inv_row, 1, "the row it was left on is remembered");
    }

    /// The Receive panel opens on the grid, where the parcel is.
    #[test]
    fn the_receive_panel_opens_on_the_grid() {
        let mut s = DeliveryScreenState::default();
        s.open(DeliveryBoxNo::Incoming);
        assert_eq!(s.focus, DeliveryFocus::Slot(0));
        assert_eq!(s.box_no, Some(DeliveryBoxNo::Incoming));
    }

    #[test]
    fn inventory_scroll_clamps_to_len() {
        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::InvRow(0),
            ..Default::default()
        };
        let ctx = ctx_out(2, true);
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::InvRow(1));
        focus_down(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::InvRow(1), "clamps at last row");
    }

    /// Left/Right page the list the way every other reference item window (docs/items-window-observations.md) does.
    #[test]
    fn left_right_page_the_item_list() {
        let total = LIST_ROWS * 3;
        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::InvRow(0),
            ..Default::default()
        };
        let ctx = ctx_out(total, true);
        focus_right(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::InvRow(LIST_ROWS));
        assert_eq!(s.viewport.start, LIST_ROWS);
        focus_left(&mut s, &ctx);
        assert_eq!(s.focus, DeliveryFocus::InvRow(0));
        assert_eq!(s.viewport.start, 0);
    }

    /// Staging the last row leaves no cursor pointing past the shrunken list.
    #[test]
    fn a_shrinking_list_pulls_the_cursor_back() {
        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::InvRow(9),
            pick_slot: Some(1),
            last_inv_row: 9,
            ..Default::default()
        };
        s.reclamp(5);
        assert_eq!(s.focus, DeliveryFocus::InvRow(4));
        s.reclamp(0);
        assert_eq!(
            s.focus,
            DeliveryFocus::Slot(1),
            "an empty list is not a list"
        );
    }

    /// The Receive buttons: Right steps Take, Drop, Return and wraps, with
    /// no Exit among them; Left steps back; Up and Down stay on every button.
    /// Escape leaves the buttons.
    #[test]
    fn receive_buttons_wrap_and_keep_the_cursor_on_up_and_down() {
        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::TakeBtn,
            last_in_slot: 3,
            ..Default::default()
        };
        let mut seen = Vec::new();
        for _ in 0..3 {
            focus_up(&mut s, &ctx_in());
            focus_down(&mut s, &ctx_in());
            seen.push(s.focus);
            focus_right(&mut s, &ctx_in());
        }
        assert_eq!(
            seen,
            [
                DeliveryFocus::TakeBtn,
                DeliveryFocus::DropBtn,
                DeliveryFocus::RejectBtn
            ]
        );
        assert_eq!(s.focus, DeliveryFocus::TakeBtn, "Right wraps to Take");
        focus_left(&mut s, &ctx_in());
        assert_eq!(s.focus, DeliveryFocus::RejectBtn);
        focus_left(&mut s, &ctx_in());
        assert_eq!(s.focus, DeliveryFocus::DropBtn);
        s.leave_parcel_actions();
        assert_eq!(s.focus, DeliveryFocus::Slot(3));
    }

    /// Each Receive focus target has its help; the Return question blanks the
    /// bar without hiding it.
    #[test]
    fn every_receive_focus_has_its_help() {
        let mut d = status_of(None, RecipientStatus::Unset);
        d.box_no = DeliveryBoxNo::Incoming;
        d.slots = vec![None; GRID_SLOTS];
        let mut screen = DeliveryScreenState::default();
        screen.open(DeliveryBoxNo::Incoming);
        let mut help = |focus| {
            screen.focus = focus;
            help_bar_content(&screen, Some(&d))
        };
        assert_eq!(
            help(DeliveryFocus::DropBtn),
            Some(("Delivery Box", "Dispose of item from delivery box."))
        );
        assert_eq!(
            help(DeliveryFocus::RejectBtn),
            Some(("Delivery Box", "Return item to sender."))
        );
        for slot in 0..GRID_SLOTS {
            assert_eq!(
                help(DeliveryFocus::Slot(slot)).map(|(title, _)| title),
                Some("Delivery Box")
            );
        }
        screen.focus = DeliveryFocus::RejectBtn;
        screen.ask_return();
        assert_eq!(screen.return_question, Some(RETURN_NO));
        assert_eq!(help_bar_content(&screen, Some(&d)), Some(("", "")));
        screen.leave_parcel_actions();
        assert_eq!(screen.return_question, None);
    }

    /// Return dims for an auction-house parcel while the cursor is on the
    /// buttons, keeps its cursor and help, and draws plain from the grid and
    /// for any other sender.
    #[test]
    fn return_dims_for_the_auction_house_but_keeps_the_cursor() {
        let mut d = status_of(None, RecipientStatus::Unset);
        d.box_no = DeliveryBoxNo::Incoming;
        d.slots = vec![None; GRID_SLOTS];
        for (slot, sender) in [(0, "AH-Jeuno"), (1, "Gilmart")] {
            d.slots[slot] = Some(DeliverySlot {
                item_no: GIL_ITEM_NO,
                quantity: 5,
                counterpart: Some(sender.into()),
                ..Default::default()
            });
        }
        let mut screen = DeliveryScreenState {
            focus: DeliveryFocus::Slot(0),
            ..Default::default()
        };
        assert!(!return_dimmed(&d, &screen), "plain from the grid");
        screen.last_in_slot = 0;
        for focus in [
            DeliveryFocus::TakeBtn,
            DeliveryFocus::DropBtn,
            DeliveryFocus::RejectBtn,
        ] {
            screen.focus = focus;
            assert!(return_dimmed(&d, &screen));
        }
        assert_eq!(
            frame_state(
                FrameId::Button(BtnId::Reject),
                false,
                DeliveryFocus::RejectBtn,
                false,
                None
            ),
            (true, true),
            "the dimmed button still takes the cursor"
        );
        assert_eq!(
            cursor_for(
                FrameId::Button(BtnId::Reject),
                DeliveryFocus::RejectBtn,
                false
            ),
            MenuCellCursor::Side
        );
        assert_eq!(
            help_bar_content(&screen, Some(&d)),
            Some(("Delivery Box", "Return item to sender."))
        );
        screen.last_in_slot = 1;
        assert!(!return_dimmed(&d, &screen), "another sender keeps Return");
    }

    /// The chooser the generic dialog owner draws covers the compass and
    /// clock through the plugin's stand-in; another frame does not.
    #[test]
    fn the_delivery_chooser_covers_the_compass_and_clock() {
        let mut app = delivery_app();
        app.world_mut().run_schedule(EnterGame);
        let covered = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, (
                With<DeliveryChooserCover>,
                With<crate::hud::item_screen::CoversCompassClock>,
            )>();
            q.single(world).unwrap().display != Display::None
        };
        assert!(!covered(&mut app));
        let chooser = kuluu_snapshot::DialogState {
            npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
            prompt: Some(kuluu_snapshot::DELIVERY_CHOOSER_PROMPT.into()),
            ..Default::default()
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(chooser.clone());
        assert!(covered(&mut app));
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(kuluu_snapshot::DialogState {
                prompt: Some(kuluu_snapshot::MOG_MENU_ROOT_PROMPT.into()),
                ..chooser
            });
        assert!(!covered(&mut app), "the root menu window covers itself");
    }

    #[test]
    fn incoming_has_no_recipient_or_gil() {
        let mut s = DeliveryScreenState {
            focus: DeliveryFocus::Slot(1),
            ..Default::default()
        };
        focus_up(&mut s, &ctx_in());
        assert_eq!(
            s.focus,
            DeliveryFocus::Slot(1),
            "top row stays (no recipient)"
        );
        s.focus = DeliveryFocus::Slot(5);
        focus_down(&mut s, &ctx_in());
        assert_eq!(s.focus, DeliveryFocus::Slot(5), "bottom row stays (no gil)");
    }

    #[test]
    fn a_stack_opens_at_one_and_a_singleton_is_already_the_whole_stack() {
        let stack = InvRow {
            inv_slot: 3,
            item_no: 4096,
            quantity: 12,
            dim: false,
            name: String::new(),
        };
        let b = begin_item_stage(&stack, Some(0)).expect("binding");
        assert_eq!(b.spinner.value, 1, "stackable starts at 1");
        assert_eq!(b.spinner.cap, 12);

        let single = InvRow {
            inv_slot: 4,
            item_no: 5000,
            quantity: 1,
            dim: false,
            name: String::new(),
        };
        let b = begin_item_stage(&single, Some(2)).expect("binding");
        assert_eq!(b.spinner.confirm(), 1);
        assert!(b.spinner.is_all());
    }

    #[test]
    fn non_deliverable_and_full_box_reject_stage() {
        let ex = InvRow {
            inv_slot: 1,
            item_no: 1,
            quantity: 1,
            dim: true,
            name: String::new(),
        };
        assert!(begin_item_stage(&ex, Some(0)).is_none());
        let ok = InvRow { dim: false, ..ex };
        assert!(begin_item_stage(&ok, None).is_none(), "no target slot");
    }

    #[test]
    fn gil_stage_binds_slot_zero() {
        let b = begin_gil_stage(17_488, Some(1)).expect("binding");
        assert_eq!(b.spinner.cap, 17_488);
        assert_eq!(b.target.inventory_slot(), 0);
        assert_eq!(b.target.out_slot(), 1);
    }

    #[test]
    fn first_free_slot_finds_gap() {
        let mut d = DeliveryBoxState {
            box_no: DeliveryBoxNo::Outgoing,
            slots: vec![None; GRID_SLOTS],
            ..Default::default()
        };
        d.slots[0] = Some(DeliverySlot {
            item_no: 9,
            quantity: 1,
            ..Default::default()
        });
        assert_eq!(first_free_slot(&d), Some(1));
    }

    fn named_check(name: &str) -> DeliveryScreenState {
        let mut screen = DeliveryScreenState::default();
        screen.open(DeliveryBoxNo::Outgoing);
        screen.recipient_draft = Some(name.to_string());
        screen.begin_recipient_check(name.to_string(), 0);
        screen
    }

    fn status_of(name: Option<&str>, status: RecipientStatus) -> DeliveryBoxState {
        DeliveryBoxState {
            box_no: DeliveryBoxNo::Outgoing,
            recipient: name.map(str::to_string),
            recipient_status: status,
            ..Default::default()
        }
    }

    /// The reference prints no status text in the field: a pending check and a
    /// refusal both keep showing the typed name, and an edit shows a bar caret.
    #[test]
    fn the_field_keeps_the_name_through_a_check_and_a_refusal() {
        let mut screen = named_check("Zzqxnobody");
        let pending = status_of(Some("Zzqxnobody"), RecipientStatus::Pending);
        assert_eq!(recipient_value_text(&pending, &screen), "Zzqxnobody");
        assert_eq!(screen.focus, DeliveryFocus::Slot(0), "OK moves to slot 1");

        screen.follow_recipient_check(&pending);
        // The answer of an earlier check is still published: no move yet.
        let stale = status_of(None, RecipientStatus::NoSuchChar);
        screen.follow_recipient_check(&stale);
        assert_eq!(screen.focus, DeliveryFocus::Slot(0));
        // The server can answer before a Pending snapshot is seen.
        let mut screen = named_check("Zzqxnobody");
        let refused = DeliveryBoxState {
            recipient_checks: 1,
            ..stale
        };
        screen.follow_recipient_check(&refused);
        assert_eq!(screen.focus, DeliveryFocus::Recipient);
        assert!(screen.recipient_check.is_none());
        assert_eq!(recipient_value_text(&refused, &screen), "Zzqxnobody");

        screen.recipient_buf = Some("Zz".into());
        assert_eq!(recipient_value_text(&refused, &screen), "Zz|");
    }

    #[test]
    fn a_confirmed_name_leaves_the_cursor_on_slot_one() {
        let mut screen = named_check("Shadenative");
        let ok = status_of(
            Some("Shadenative"),
            RecipientStatus::Ok {
                same_account: false,
            },
        );
        screen.follow_recipient_check(&status_of(Some("Shadenative"), RecipientStatus::Pending));
        let ok = DeliveryBoxState {
            recipient_checks: 1,
            ..ok
        };
        screen.follow_recipient_check(&ok);
        assert_eq!(screen.focus, DeliveryFocus::Slot(0));
        assert_eq!(recipient_value_text(&ok, &screen), "Shadenative");
    }

    #[test]
    fn committed_names_are_coloured_and_edits_are_plain() {
        let d = status_of(Some("Shadenative"), RecipientStatus::Pending);
        let mut screen = named_check("Shadenative");
        let color = |screen: &DeliveryScreenState| {
            text_value(
                Role::RecipientValue,
                &d,
                screen,
                true,
                0,
                false,
                &[],
                0,
                0,
                "",
                &[],
            )
            .1
        };
        assert_eq!(color(&screen), COMMITTED_NAME);
        screen.recipient_buf = Some("Sha".into());
        assert_eq!(color(&screen), theme::TEXT);
    }

    #[test]
    fn the_label_reads_preparing_only_while_an_item_is_staged_unsent() {
        let mut d = status_of(
            Some("Shadenative"),
            RecipientStatus::Ok {
                same_account: false,
            },
        );
        d.slots = vec![None; GRID_SLOTS];
        let screen = DeliveryScreenState::default();
        let label = |d: &DeliveryBoxState| {
            text_value(
                Role::RecipientLabel,
                d,
                &screen,
                true,
                0,
                false,
                &[],
                0,
                0,
                "",
                &[],
            )
            .0
        };
        assert_eq!(label(&d), "Recipient");
        d.slots[0] = Some(DeliverySlot {
            item_no: 9,
            quantity: 1,
            ..Default::default()
        });
        assert_eq!(label(&d), "Recipient (preparing)");
        // A sent slot dims its icon; the label returns to its plain form.
        d.slots[0].as_mut().unwrap().stat = ffxi_proto::map::pbx::stat::SENT;
        assert_eq!(label(&d), "Recipient");
    }

    /// Dimming follows the Ex tag. A Rare-only item stays bright; an equipped
    /// bright item is still not deliverable, a server-contract reason apart
    /// from the visual rule.
    #[test]
    fn rows_grey_by_the_send_rule_and_worn_rows_grey() {
        let mut snap = SceneSnapshot::default();
        snap.containers.push(kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 80,
            items: vec![
                kuluu_snapshot::InventoryItem {
                    container: 0,
                    index: 1,
                    item_no: 100,
                    quantity: 1,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                },
                kuluu_snapshot::InventoryItem {
                    container: 0,
                    index: 2,
                    item_no: 200,
                    quantity: 1,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                },
                kuluu_snapshot::InventoryItem {
                    container: 0,
                    index: 3,
                    item_no: 300,
                    quantity: 1,
                    locked: true,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                },
            ],
        });
        // Item 100 is NoDelivery, 200 is Ex only, 300 is worn.
        snap.equipped_refs[0] = Some(kuluu_snapshot::EquippedRef {
            container: 0,
            container_index: 3,
        });
        let rows = build_inventory(&snap, |no| {
            let flags = match no {
                100 => 0x2000,
                200 => 0x4000,
                _ => 0,
            };
            (format!("i{no}"), flags, 0)
        });
        assert_eq!(
            rows.iter().map(|r| r.dim).collect::<Vec<_>>(),
            vec![true, false, true]
        );
        assert_eq!(inv_row_color(&rows[0], true), theme::FAINT);
        assert_eq!(inv_row_color(&rows[1], false), theme::TEXT);
        assert_eq!(inv_row_color(&rows[2], false), theme::FAINT);
    }
}
