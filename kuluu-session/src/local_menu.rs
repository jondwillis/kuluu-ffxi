//! Client-local menus (Mog House exit door "Where to?" and the Mog Menu) driven
//! through the same [`DialogState`] frames the event VM produces, so the HUD
//! dialog panel and headless agents consume them unchanged. Terminal picks map to
//! [`MogHouseExit`]/[`AgentCommand::ChangeJob`]-shaped results; the session owns
//! the packet sends.
//!
//! [`AgentCommand::ChangeJob`]: crate::state::AgentCommand::ChangeJob

use ffxi_proto::decode::ServerLoginMyroom;
use ffxi_proto::map::pbx;

mod exits;
mod gardening;
mod job_grid;
mod job_lock;
mod layout;
mod mannequin;
mod remodel;
#[cfg(test)]
use exits::NOT_READY_FOR_MOG_GARDENS;
use exits::{areas_menu, listed_bit, rows_with_dim_floors};
pub use exits::{MogExitOptions, MogHouseOccupancy};
pub use gardening::{
    examine_line, GardeningRequest, GardeningStep, MoogleLine, PotMenu, SeedStack,
    CRYSTAL_SAFE_LINE, DRY_FLOWERS_ROW, DRY_LINES, EMPTY_LINES, EMPTY_POT_ROW, EXAMINE_ROW,
    EXIT_ROW, FEED_CRYSTAL_ROW, FEED_LINE, HARVEST_LINES, HARVEST_ROW, PLANT_SEEDS_ROW,
    POT_LIST_LINE, SEED_SAFE_LINE, SOW_LINE,
};
use layout::{layout_list_menu, layout_menu, layout_place_menu, placed_item_menu, remove_all_menu};
pub use mannequin::UNEQUIP_ALL_ROW;
use remodel::{remodel_confirm_menu, remodel_menu, unavailable_colour};
pub use remodel::{NO_CHANGES_ROW, REMODEL_STYLE_ROWS};

use crate::delivery_box::item_name;
use crate::furnishing::{LayoutPlacement, SafeFurnishings};
use kuluu_snapshot::{
    ChoiceColorRun, FurnishingPlacement, LayoutCell, LayoutEdit, MogHouseMenuLevel, JOB_RUN_DIM,
    JOB_RUN_MAIN_LEVEL, JOB_RUN_SUB_LEVEL,
};

use crate::state::{
    DeliveryBoxNo, DeliveryBoxOp, DeliveryItem, DialogGrid, DialogGridCell, DialogState,
    JobInfoState, MogHouseExit, MogMenuRow, MyRoomInfo,
};

/// Synthetic client-local actor ids, kept in a reserved top-of-range block: LSB
/// unique_no encodings ((4<<28)|(zone<<12)|targid at the largest) never reach
/// 0xFFFF_FF00 (vendor/server/src/map/zone_entities.cpp id assignment).
pub const MH_DOOR_ENTITY_ID: u32 = kuluu_snapshot::MH_DOOR_NPC_ID;
pub const MOG_MENU_ID: u32 = kuluu_snapshot::MOG_MENU_NPC_ID;

/// Nameplate/dialog speaker for the synthesized exit door, matching XIM's
/// re-creation: research/xim/src/jsMain/kotlin/xim/poc/game/configuration/assetviewer/AssetViewer.kt createMogHouseActors
/// (LSB spawns no door NPC, so there is no server-side name to echo).
pub const MH_DOOR_NAME: &str = "Door: Back to Town";
pub const MOG_MENU_NPC_NAME: &str = "Moogle";

/// The confirm the door asks when it leads only to the entry area.
pub const EXIT_CONFIRM_PROMPT: &str = kuluu_snapshot::MH_EXIT_CONFIRM_PROMPT;
pub const CONFIRM_YES_ROW: &str = "Yes";
pub const CONFIRM_NO_ROW: &str = "No";
pub const WHERE_TO_PROMPT: &str = kuluu_snapshot::MH_EXIT_DESTINATIONS_PROMPT;
pub const STAY_ROW: &str = "Stay in your room.";
pub const HOME_ROW: &str = "Area you entered from.";
/// A visitor's second row, in place of [`HOME_ROW`].
pub const LEAVE_ROW: &str = "Leave Mog House.";
pub const CHANGE_FLOORS_ROW: &str = "Change floors.";
pub const SELECT_AREA_ROW: &str = "Select an area to exit to.";
/// The last row of the second list; the reference draws it dim.
pub const MOG_GARDEN_ROW: &str = "Mog Garden.";
/// The text colour code of a row the character cannot choose (dim).
const DIALOG_COLOR_UNAVAILABLE: u8 = kuluu_snapshot::CHOICE_RUN_UNAVAILABLE;

// Mog Menu labels, order, prompts, and disabled rules follow a private-server
// client observed 2026-07-17 (untracked note 2026-07-17-moghouse-menu.md): an
// unverified lead, not a pinned-executable record.
pub const MOG_MENU_PROMPT: &str = kuluu_snapshot::MOG_MENU_ROOT_PROMPT;
pub const STORAGE_ROW: &str = "Storage";
pub const DELIVERY_BOX_ROW: &str = "Delivery Box";
pub const CHANGE_JOBS_ROW: &str = "Change Jobs";
pub const GARDENING_ROW: &str = "Gardening";
pub const LAYOUT_ROW: &str = "Layout";
/// The pinned reference draws this row as "Open Mog".
pub const OPEN_MOG_HOUSE_ROW: &str = "Open Mog";
/// The Open Mog row while the house is open to visitors.
pub const CLOSE_MOG_HOUSE_ROW: &str = "Close Mog";
pub const REMODEL_ROW: &str = "Remodel";
pub const REMOVE_ALL_ROW: &str = "Remove All";
/// The line the reference prints each time the Layout view opens.
pub const LAYOUT_LINE: MoogleLine = MoogleLine::Entry(54);
pub const CANCEL_ROW: &str = "Cancel";

pub const MOG_SAFE_ROW: &str = "Mog Safe";
pub const MOG_SAFE2_ROW: &str = "Mog Safe 2";

/// The first row of a placed mannequin's menu.
pub const EQUIP_ROW: &str = "Equip";
/// The rows of the placed-furnishing menu, after Enter over a placed item
/// (docs/mog-layout-reference-observations-20261216.json).
pub const REARRANGE_ROW: &str = "Rearrange";
pub const REMOVE_ROW: &str = "Remove";

pub const DELIVERY_PROMPT: &str = kuluu_snapshot::DELIVERY_CHOOSER_PROMPT;
pub const RECEIVE_ROW: &str = "Receive";
pub const SEND_ROW: &str = "Send";

// Unverified private-server lead. Does the reference order actions as Take, Drop, Return?
pub const TAKE_ROW: &str = "Take";
pub const DROP_ROW: &str = "Drop";
pub const RETURN_ROW: &str = "Return";
pub const SEND_ITEM_ROW: &str = "Send";
pub const TAKE_BACK_ROW: &str = "Take back";
pub const CANCEL_DELIVERY_ROW: &str = "Cancel delivery";

/// Unverified private-server lead. Does the reference use this wording for incoming mail?
pub const RECEIVE_PANEL_PROMPT: &str = "Select an item from the delivery box.";
/// Unverified private-server lead. Does the reference use this wording for outgoing mail?
pub const SEND_PANEL_PROMPT: &str =
    "Deliveries | After specifying recipient, place items in empty slots to send them to recipient's delivery box.";
/// Unverified lead. Does the reference place the recipient field above the grid?
pub const RECIPIENT_ROW_PREFIX: &str = "Recipient: ";
/// Prompt for the recipient name-entry frame.
pub const RECIPIENT_PROMPT: &str = "Enter a recipient name.";
pub const RECIPIENT_UNSET: &str = "(not specified)";
/// Unverified lead. Does the reference activate empty slots only after recipient confirmation?
pub const EMPTY_SLOT_SUFFIX: &str = "(empty)";
/// Unverified lead. Does the reference arrange eight slots in two rows of four?
pub const DELIVERY_GRID_COLS: u8 = 4;
/// Unverified private-server lead. Does the reference use this prompt for empty slots?
pub const PICK_ITEM_PROMPT: &str = "Items | Select an item.";
pub const QUANTITY_PROMPT: &str = "Select a quantity.";
pub const BACK_ROW: &str = "Back";

/// LSB server contract (GP_SERV_COMMAND_PBX_RESULT). Auction-house senders start with "AH".
/// Unverified lead. Does the reference hide Return or show it disabled?
const AH_SENDER_PREFIX: &str = "AH";

/// The line the reference prints each time the Change Jobs chooser opens in a
/// Mog House.
pub const CHANGE_JOBS_MOOGLE_LINE: &str = "Moogle : Chaaange...job! Kupopopooo!";
/// The job grid is two cells wide and draws a cell for each selectable job.
const JOB_GRID_COLS: u8 = 2;
/// Cell text of a job the character has not unlocked.
pub const LOCKED_JOB_CELL: &str = "???";

pub const MAIN_JOB_ROW: &str = "Main Job";
pub const SUPPORT_JOB_ROW: &str = "Support Job";

/// JOBTYPE 1=WAR..22=RUN are player-selectable; 23 (MON) is not.
/// vendor/server/data/enums/job.yaml JOBTYPE.
const SELECTABLE_JOB_MAX: u8 = 22;

/// District rows per MyRoomExitBit; the slot is the MYROOMEXITMODE Option1-4 value
/// LSB maps to a destination zone (vendor/server/src/map/packets/c2s/
/// 0x05e_maprect.cpp GP_CLI_COMMAND_MAPRECT::process).
fn district_rows(exit_bit: u8) -> &'static [(&'static str, u8)] {
    match exit_bit {
        1 => &[
            ("Southern San d'Oria", 1),
            ("Northern San d'Oria", 2),
            ("Port San d'Oria", 3),
        ],
        2 => &[
            ("Bastok Mines", 1),
            ("Bastok Markets", 2),
            ("Port Bastok", 3),
        ],
        3 => &[
            ("Windurst Waters", 1),
            ("Windurst Walls", 2),
            ("Port Windurst", 3),
            ("Windurst Woods", 4),
        ],
        4 => &[
            ("Ru'Lude Gardens", 1),
            ("Upper Jeuno", 2),
            ("Lower Jeuno", 3),
            ("Port Jeuno", 4),
        ],
        5 => &[("Al Zahbi", 1), ("Aht Urhgan Whitegate", 2)],
        9 => &[("Western Adoulin", 1), ("Eastern Adoulin", 2)],
        _ => &[],
    }
}

#[derive(Debug, Clone)]
enum Action {
    Close,
    Exit(MogHouseExit),
    /// The district list of the exit bit `listed`; a pick sends `exit_bit`.
    OpenAreas {
        listed: u8,
        exit_bit: u8,
    },
    OpenJobType,
    OpenJobList {
        support: bool,
    },
    PickJob {
        support: bool,
        job: u8,
    },
    OpenStorageList,
    OpenDeliveryBox,
    /// Start the 0x04D open flow for `box_no` (Receive/Send rows).
    DeliveryOpen {
        box_no: DeliveryBoxNo,
    },
    /// Open the per-slot action submenu for an occupied box slot.
    DeliverySlot {
        box_no: DeliveryBoxNo,
        slot: u8,
    },
    /// Rebuild the box-content menu from the stored slot snapshot.
    DeliveryBack,
    /// The retail Accept → Get take chain for an inbox slot.
    /// The retail chain is unverified here.
    DeliveryTake {
        box_no: DeliveryBoxNo,
        slot: u8,
    },
    /// A single pass-through 0x04D request (Reject/Clear/Send/Cancel/…).
    Delivery {
        op: DeliveryBoxOp,
    },
    /// The Send-panel recipient field: the session prompts for a name.
    DeliveryRecipient,
    /// An empty outbox grid cell: the session opens the item picker from its
    /// LOC_INVENTORY mirror.
    DeliveryPut {
        slot: u8,
    },
    /// An item-picker row: stage into `slot`, asking for a quantity first when
    /// the stack holds more than one.
    DeliveryPickItem {
        slot: u8,
        inventory_slot: u8,
        item_no: u16,
        quantity: u32,
    },
    /// A quantity row: emit the 0x04D Set for the stored recipient.
    DeliveryStage {
        slot: u8,
        inventory_slot: u8,
        quantity: u32,
    },
    Stub(&'static str),
    /// A row the reference draws dim: the menu stays as it is.
    Inert,
    /// A dim row whose Enter prints this errors entry; the menu stays.
    Refused(usize),
    /// Open Mog or Close Mog: open or close the house to visitors.
    ToggleHouse,
    OpenRemodel,
    /// The No changes row: back to the Mog Menu with Remodel selected.
    CloseRemodel,
    AskRemodel(u16),
    Remodel(u16),
    /// No on the remodel question: back to the style list.
    KeepStyle,
    /// The Gardening row, or the first row of the Layout menu: the safe
    /// chooser.
    OpenSafeChooser(MogHouseMenuLevel),
    /// The Layout row: the view from above and its menu.
    EnterLayout,
    /// The Back row of the Layout menu.
    LeaveLayout,
    /// A Layout safe row: the furnishings of that container.
    OpenLayoutList {
        container: u8,
    },
    /// A furnishing row, or Rearrange: the placement grid.
    StartPlacing(LayoutEdit),
    /// Enter in the view with no menu: the menu of a placed furnishing, or
    /// the Layout menu when none is placed.
    SelectPlaced,
    /// Remove on the placed-furnishing menu.
    RemovePlaced(FurnishingPlacement),
    /// Remove All: the Yes / No question.
    AskRemoveAll,
    /// Yes to Remove All, which asks again while a plant is growing.
    RemoveAll,
    /// Yes to disposing of what is growing.
    DisposeGrowing,
    /// No to a Remove All question: the view with no menu.
    ObjectSelect,
    /// A row of a Gardening level.
    Gardening(gardening::GardeningAction),
    /// A row of the mannequin's Equip levels.
    Mannequin(mannequin::MannequinAction),
}

/// What a frame carries beyond its rows: the grid of the job cells and the
/// coloured runs of the Change Jobs rows.
#[derive(Default)]
struct MenuView {
    grid: Option<DialogGrid>,
    colors: Vec<Vec<ChoiceColorRun>>,
    /// [`DialogState::nums`] of the Layout levels.
    nums: Vec<i32>,
    /// [`DialogState::item_rows`]: the item each Layout list row names.
    item_rows: Vec<Option<u16>>,
    /// The row the cursor starts on.
    default_choice: Option<u32>,
}

struct Menu {
    view: MenuView,
    /// Set for the Mog House levels that have their own presentation.
    level: Option<MogHouseMenuLevel>,
    npc_id: u32,
    npc_name: &'static str,
    prompt: String,
    rows: Vec<(String, Action)>,
}

/// Outcome of feeding a player response to the active local menu.
#[derive(Debug)]
pub enum Advance {
    Frame(DialogState),
    Exit(MogHouseExit),
    /// A job was picked: the session sends the change and shows `frame`, the
    /// Main Job / Support Job chooser, which stays open.
    ChangeJob {
        main_job: Option<u8>,
        sub_job: Option<u8>,
        frame: DialogState,
    },
    /// The Change Jobs row opened the chooser; the session prints the
    /// Moogle's line first when `line` is set.
    JobsOpened {
        line: Option<&'static str>,
        frame: DialogState,
    },
    /// The Storage row: close the menu. The native viewer draws the Storage
    /// list and its storage windows, and reopens the Mog Menu when the list
    /// closes (docs/moogle-storage-observations.md).
    OpenStorageList,
    /// The job grid refused the present main or support job, or the Moogle menu refused a row
    /// after a job choice: the session reports it and keeps `frame` open.
    JobRefused {
        frame: DialogState,
    },
    /// Print the errors entry `entry` and keep `frame` open.
    Refused {
        entry: usize,
        frame: DialogState,
    },
    /// No local action is emitted; keep `frame` open and carry `notice` for diagnostics.
    Stub {
        notice: &'static str,
        frame: DialogState,
    },
    /// Open Mog or Close Mog picked: the session tells the server and shows
    /// `frame`, the menu with the other label.
    /// Remodel was confirmed: the session sends the style. `frame` is the Mog
    /// Menu again, or `None` when `/remodel` opened the list without it.
    Remodel {
        style: u16,
        frame: Option<DialogState>,
    },
    HouseOpen {
        open: bool,
        frame: DialogState,
    },
    /// The Layout view opened: the session prints the Moogle's line and shows
    /// `frame`.
    LayoutEntered {
        frame: DialogState,
    },
    /// The Moogle refused the furnishing chosen in the Layout list: the session
    /// prints `line` and shows `frame`, the same list.
    LayoutRefused {
        line: MoogleLine,
        frame: DialogState,
    },
    /// The Layout view closed: the session tells the server and shows `frame`,
    /// the Mog Menu on its Layout row.
    LayoutLeft {
        frame: DialogState,
    },
    /// Remove or Remove All: the session sends one c2s 0x0FB for each of
    /// `removed`, in order, and shows `frame`, the view with no menu.
    LayoutRemoved {
        removed: Vec<FurnishingPlacement>,
        frame: DialogState,
    },
    /// The mannequin wears something else: the session sends c2s 0x03B and
    /// shows `frame`, the slot grid.
    Dress {
        dress: crate::furnishing::MannequinDress,
        frame: DialogState,
    },
    /// A Gardening step: the session prints its lines, sends its request and
    /// shows its frame.
    Gardening(GardeningStep),
    /// Receive/Send picked: the session opens the box (0x04D DeliOpen/PostOpen)
    /// and renders the content menu once the server-side flow settles.
    DeliveryOpen {
        box_no: DeliveryBoxNo,
    },
    /// A slot Take: the session drives the Accept → Get chain.
    DeliveryTake {
        box_no: DeliveryBoxNo,
        slot: u8,
    },
    /// A single 0x04D request the session sends as-is.
    Delivery {
        op: DeliveryBoxOp,
    },
    /// The recipient field was picked: the session raises a text-entry dialog
    /// frame; the answer comes back through [`LocalMenuSession::set_recipient`].
    DeliveryRecipient {
        frame: DialogState,
    },
    /// An empty outbox slot was picked: the session opens the item picker from
    /// its LOC_INVENTORY mirror via [`LocalMenuSession::open_delivery_pick`].
    DeliveryPut {
        slot: u8,
    },
    Close,
}

/// Outcome of one Escape on the active local menu.
#[derive(Debug)]
pub enum Back {
    /// The level below, or the level that replaces this one.
    Frame(DialogState),
    /// The Layout view closed; see [`Advance::LayoutLeft`].
    LayoutLeft(DialogState),
    /// The Gardening pot list again, with its line.
    Gardening(GardeningStep),
    /// Escape at the root: the caller closes the menu.
    Close,
}

#[derive(Default)]
pub struct LocalMenuSession {
    /// Root first. Unverified private-server lead (untracked note
    /// 2026-07-17-moghouse-menu.md): does the reference back out one level per
    /// Esc and close only from the root?
    levels: Vec<Menu>,
    /// A dedicated modal screen (the delivery panel) owns the display while the
    /// levels below it wait to be unwound back into.
    suspended: bool,
    job_info: Option<JobInfoState>,
    /// The Mog House is in a city of the player's home nation.
    home_house: bool,
    /// The player's home nation, once the server has sent it.
    home_nation: Option<u8>,
    /// The house is open to visitors.
    house_open: bool,
    /// The second floor is unlocked.
    second_floor: bool,
    /// The player holds the Mog Patio design plan.
    patio_plan: bool,
    /// The menu was opened by a Nomad Moogle outside any Mog House.
    nomad: bool,
    /// Snapshot behind the open box-content menu, so slot submenus can offer
    /// a Back row without re-querying the server.
    delivery: Option<(DeliveryBoxNo, [Option<DeliveryItem>; pbx::SLOT_COUNT])>,
    /// Send-panel recipient, kept across per-op menu rebuilds (retail keeps the
    /// locked name until the panel closes). Server-verified via 0x04D Query
    /// before empty-slot rows activate.
    /// That retail keeps it locked is unverified.
    recipient: Option<String>,
    /// The items of the Layout safes. Closing a menu keeps them.
    furniture: SafeFurnishings,
    /// The floor of the room the Layout menus edit: 0, or 1 on the second floor.
    layout_floor: u8,
    /// The pot menu rows last chosen, for empty and for sown pots. The
    /// reference starts each pot menu on its row until the session ends.
    garden_rows: [u32; PotMenu::COUNT],
    /// The row last chosen in a furnishing's menu and in a mannequin's, which
    /// are two menus with a row memory each.
    item_rows_chosen: [Option<String>; 2],
    /// The cursor row of the mannequin's item-first list while the grid has the keys.
    mannequin_row: u32,
}

impl LocalMenuSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// A frame is on screen right now. False while a modal screen has the
    /// display suspended, so choices route to that screen instead.
    pub fn active(&self) -> bool {
        !self.levels.is_empty() && !self.suspended
    }

    /// Levels are waiting to be unwound back into, whether or not one is drawn.
    pub fn has_levels(&self) -> bool {
        !self.levels.is_empty()
    }

    pub fn clear(&mut self) {
        self.levels.clear();
        self.suspended = false;
        self.delivery = None;
        self.recipient = None;
    }

    /// Hand the display to a dedicated modal screen, keeping the levels beneath
    /// it so its close can land back on the level that opened it.
    pub fn suspend(&mut self) {
        self.suspended = !self.levels.is_empty();
    }

    /// Take the display back from a modal screen.
    pub fn resume(&mut self) -> Option<DialogState> {
        if !self.suspended {
            return None;
        }
        self.suspended = false;
        self.levels.last().map(frame)
    }

    /// One Esc. `None` at the root, which is the caller's cue to close.
    pub fn pop(&mut self) -> Option<DialogState> {
        if self.suspended || self.levels.len() < 2 {
            return None;
        }
        let left = self.levels.pop()?;
        let mut back = frame(self.levels.last()?);
        back.query_serial = self.levels.len() as u32 - 1;
        // The reference returns to the first exit list on the row that opened the second.
        if left
            .rows
            .last()
            .is_some_and(|(label, _)| label == MOG_GARDEN_ROW)
        {
            back.default_choice = back
                .choices
                .iter()
                .position(|label| label == SELECT_AREA_ROW)
                .map(|row| row as u32);
        }
        Some(back)
    }

    /// One Escape. In the Layout menu the reference leaves the view from above
    /// with no menu; the next Escape closes the view
    /// (docs/mog-house-services-observations.json). Escape from the placement
    /// grid goes to the view with no menu and sends nothing
    /// (docs/mog-layout-reference-observations-20261216.json).
    pub fn back(&mut self) -> Back {
        if !self.suspended {
            if let Some(back) = self.gardening_back() {
                return back;
            }
        }
        match self.levels.last().and_then(|menu| menu.level) {
            Some(MogHouseMenuLevel::Layout) if !self.suspended => {
                Back::Frame(self.set(layout_place_menu()))
            }
            Some(MogHouseMenuLevel::LayoutPlace) if !self.suspended => {
                Back::LayoutLeft(self.leave_layout())
            }
            Some(
                MogHouseMenuLevel::LayoutPlacing
                | MogHouseMenuLevel::MannequinEquip
                | MogHouseMenuLevel::MannequinList,
            ) if !self.suspended => Back::Frame(self.object_select()),
            _ => self.pop().map_or(Back::Close, Back::Frame),
        }
    }

    /// The Layout view with no menu, over the Mog Menu.
    fn object_select(&mut self) -> DialogState {
        self.levels.truncate(1);
        self.push(layout_place_menu())
    }

    fn root_menu(&self) -> Menu {
        mog_menu(
            self.nomad,
            self.home_house,
            self.house_open,
            self.second_floor,
        )
    }

    /// The items of the Layout safes, which the session loop keeps current.
    pub fn furnishings_mut(&mut self) -> &mut SafeFurnishings {
        &mut self.furniture
    }

    /// Records the floor of the room that the next Layout menus edit.
    pub fn set_layout_floor(&mut self, floor: u8) {
        self.layout_floor = floor;
    }

    /// Enter on the placement grid at `cell` and `level`. The viewer checks
    /// the cell first. `riders` are the furnishings standing on the moved one.
    /// Returns the placements to send, in the reference's order of the riders
    /// and then the moved one
    /// (docs/mog-house-stacking-reference-implement-084c-w764-20261226.json),
    /// and the view with no menu. `None` when the grid is not open.
    pub fn place(
        &mut self,
        cell: LayoutCell,
        level: i8,
        riders: &[(u8, u8)],
    ) -> Option<(Vec<LayoutPlacement>, DialogState)> {
        if self.suspended {
            return None;
        }
        let menu = self.levels.last()?;
        if menu.level != Some(MogHouseMenuLevel::LayoutPlacing) {
            return None;
        }
        let edit = LayoutEdit::from_nums(&menu.view.nums)?;
        let placement = LayoutPlacement {
            floor: self.layout_floor,
            container: edit.container,
            slot: edit.slot,
            item: edit.item,
            column: cell.column,
            level,
            row: cell.row,
            rotation: cell.rotation,
        };
        let mut placements = self.rider_placements(edit.from, cell, riders);
        placements.push(placement);
        Some((placements, self.object_select()))
    }

    /// Enter in the view with no menu, on the furnishing in `container` and
    /// `slot`: its menu. `None` when that view is not open or the furnishing
    /// does not stand on this floor.
    pub fn select_placed(
        &mut self,
        container: u8,
        slot: u8,
        carrying: bool,
    ) -> Option<DialogState> {
        if self.suspended || self.levels.last()?.level != Some(MogHouseMenuLevel::LayoutPlace) {
            return None;
        }
        let placed = self
            .furniture
            .placed(self.layout_floor)
            .into_iter()
            .find(|placed| (placed.container, placed.slot) == (container, slot))?;
        let menu = self.item_menu(placed, carrying);
        Some(self.push(menu))
    }

    /// The menu of `placed`, on the row last chosen.
    fn item_menu(&self, placed: FurnishingPlacement, carrying: bool) -> Menu {
        let mut menu = placed_item_menu(placed, self.furniture.storage_holds_items(), carrying);
        menu.view.default_choice = self.item_rows_chosen[usize::from(placed.mannequin.is_some())]
            .as_ref()
            .and_then(|last| menu.rows.iter().position(|(label, _)| label == last))
            .map(|row| row as u32);
        menu
    }

    /// Unwinds to the Mog Menu, which the reference reopened on Layout.
    fn leave_layout(&mut self) -> DialogState {
        self.levels.truncate(1);
        let mut dialog = frame(self.levels.last().expect("the Mog Menu is the root"));
        dialog.default_choice = dialog
            .choices
            .iter()
            .position(|label| label == LAYOUT_ROW)
            .map(|row| row as u32);
        dialog
    }

    /// The nation whose districts the second floor's exit list names.
    pub fn set_home_nation(&mut self, nation: Option<u8>) {
        self.home_nation = nation;
    }

    /// Opens what the exit door offers: the Moogle's question, or the list of
    /// destinations as the owner or another character sees it.
    pub fn open_mh_exit(
        &mut self,
        myroom: &MyRoomInfo,
        mh_2f_unlocked: Option<bool>,
        occupancy: MogHouseOccupancy,
    ) -> DialogState {
        match (MogExitOptions::for_room(myroom, occupancy), occupancy) {
            (MogExitOptions::ConfirmOnly, _) => self.open_mh_confirm(myroom),
            (MogExitOptions::Destinations, MogHouseOccupancy::Owner) => {
                self.open_mh_destinations(myroom, mh_2f_unlocked)
            }
            (MogExitOptions::Destinations, _) => self.open_mh_visitor_destinations(myroom),
        }
    }

    /// The reference's Yes / No question for a character whose door leads only
    /// to the area it entered from. The cursor starts on No.
    fn open_mh_confirm(&mut self, myroom: &MyRoomInfo) -> DialogState {
        let mut dialog = self.open_root(Menu {
            view: MenuView::default(),
            level: None,
            npc_id: MH_DOOR_ENTITY_ID,
            npc_name: MOG_MENU_NPC_NAME,
            prompt: EXIT_CONFIRM_PROMPT.to_string(),
            rows: vec![
                (
                    CONFIRM_YES_ROW.to_string(),
                    Action::Exit(MogHouseExit::Home {
                        exit_bit: myroom.exit_bit,
                    }),
                ),
                (CONFIRM_NO_ROW.to_string(), Action::Close),
            ],
        });
        dialog.default_choice = Some(1);
        dialog
    }

    /// The exit-door destination menu. "Change floors." is dim until the
    /// 2F-unlock bit (char_sync.cpp CCharSyncPacket::CCharSyncPacket) is known
    /// true or the player stands on the 2F. The server's rejection of a locked
    /// 2F request is log-only.
    pub fn open_mh_destinations(
        &mut self,
        myroom: &MyRoomInfo,
        mh_2f_unlocked: Option<bool>,
    ) -> DialogState {
        let on_2f = myroom.sub_map == ServerLoginMyroom::SUB_MAP_2F;
        let mut rows = vec![
            (STAY_ROW.to_string(), Action::Close),
            (
                HOME_ROW.to_string(),
                Action::Exit(MogHouseExit::Home {
                    exit_bit: myroom.exit_bit,
                }),
            ),
        ];
        let exit_bit = myroom.exit_bit;
        let other_floor = if on_2f {
            Action::Exit(MogHouseExit::Mog1F { exit_bit })
        } else if mh_2f_unlocked == Some(true) {
            Action::Exit(MogHouseExit::Mog2F { exit_bit })
        } else {
            Action::Inert
        };
        let colors = rows_with_dim_floors(matches!(other_floor, Action::Inert));
        rows.push((CHANGE_FLOORS_ROW.to_string(), other_floor));
        let listed = listed_bit(myroom, self.home_nation);
        if !district_rows(listed).is_empty() {
            rows.push((
                SELECT_AREA_ROW.to_string(),
                Action::OpenAreas { listed, exit_bit },
            ));
        }
        let mut dialog = self.open_root(Menu {
            view: MenuView {
                colors,
                ..MenuView::default()
            },
            level: None,
            npc_id: MH_DOOR_ENTITY_ID,
            npc_name: MH_DOOR_NAME,
            prompt: WHERE_TO_PROMPT.to_string(),
            rows,
        });
        // The reference opens this list on its first row every time.
        dialog.default_choice = Some(0);
        dialog
    }

    /// The door list in another character's house. The reference shows four rows
    /// with "Change floors." dim. "Leave Mog House." sent the owner's home exit
    /// bytes and arrived at the entry point
    /// (docs/mog-house-visitor-signal-observations-20261215.json).
    fn open_mh_visitor_destinations(&mut self, myroom: &MyRoomInfo) -> DialogState {
        let exit_bit = myroom.exit_bit;
        let mut rows = vec![
            (STAY_ROW.to_string(), Action::Close),
            (
                LEAVE_ROW.to_string(),
                Action::Exit(MogHouseExit::Home { exit_bit }),
            ),
            (CHANGE_FLOORS_ROW.to_string(), Action::Inert),
        ];
        if !district_rows(exit_bit).is_empty() {
            rows.push((
                SELECT_AREA_ROW.to_string(),
                Action::OpenAreas {
                    listed: exit_bit,
                    exit_bit,
                },
            ));
        }
        let mut dialog = self.open_root(Menu {
            view: MenuView {
                colors: rows_with_dim_floors(true),
                ..MenuView::default()
            },
            level: None,
            npc_id: MH_DOOR_ENTITY_ID,
            npc_name: MH_DOOR_NAME,
            prompt: WHERE_TO_PROMPT.to_string(),
            rows,
        });
        dialog.default_choice = Some(0);
        dialog
    }

    /// The Mog Menu (opened by s2c 0x02E or `AgentCommand::OpenMogMenu`).
    pub fn open_mog_menu(&mut self, job_info: Option<JobInfoState>) -> DialogState {
        self.job_info = job_info;
        let menu = self.root_menu();
        self.open_root(menu)
    }

    /// Takes `row` of the open Mog Menu. `None` when the menu draws it dim or
    /// does not list it.
    pub fn take_root_row(&mut self, row: MogMenuRow) -> Option<Advance> {
        let wanted = match row {
            MogMenuRow::Layout => LAYOUT_ROW,
            MogMenuRow::Gardening => GARDENING_ROW,
            MogMenuRow::Remodel => REMODEL_ROW,
        };
        let choice = self
            .levels
            .last()?
            .rows
            .iter()
            .position(|(label, action)| {
                label == wanted && !matches!(action, Action::Inert | Action::Refused(_))
            })?;
        let advance = self.advance(Some(choice as u32));
        if row == MogMenuRow::Remodel {
            self.drop_menu_under_remodel();
        }
        Some(advance)
    }

    /// Takes the newest job data the server sent, so the grid shows a change
    /// made while the menu stayed open.
    pub fn set_job_info(&mut self, info: Option<JobInfoState>) {
        if info.is_some() {
            self.job_info = info;
        }
    }

    /// Records whether the second floor is unlocked, which enables Remodel,
    /// and whether the Mog Patio design plan is owned.
    pub fn set_remodel(&mut self, second_floor: bool, patio_plan: bool) {
        self.second_floor = second_floor;
        self.patio_plan = patio_plan;
    }

    /// Records whether the Mog House is in a city of the player's home
    /// nation, and whether it is open to visitors. The next Mog Menu enables
    /// Layout and Open Mog only in a home nation house, and shows Close Mog
    /// with a dim Layout row while the house is open.
    pub fn set_house(&mut self, home_house: bool, house_open: bool) {
        self.home_house = home_house;
        self.house_open = house_open;
    }

    /// Records whether the next Mog Menu comes from a Nomad Moogle outside any
    /// Mog House. The reference lists only Storage, Delivery Box and Change
    /// Jobs there (docs/nomad-moogle-menu-observations.md).
    pub fn set_nomad(&mut self, nomad: bool) {
        self.nomad = nomad;
    }

    /// The box-content menu, rendered once the 0x04D open flow settles: one row
    /// per occupied slot, Cancel closes the box (PostClose). Retail shows this
    /// as an 8-slot grid panel; the dialog list carries the same choices.
    /// The retail panel is unverified here.
    pub fn open_delivery_box(
        &mut self,
        box_no: DeliveryBoxNo,
        slots: &[Option<DeliveryItem>; pbx::SLOT_COUNT],
    ) -> DialogState {
        self.delivery = Some((box_no, slots.clone()));
        let mut rows: Vec<(String, Action)> = Vec::new();
        if box_no == DeliveryBoxNo::Outgoing {
            rows.push((
                format!(
                    "{RECIPIENT_ROW_PREFIX}{}",
                    self.recipient.as_deref().unwrap_or(RECIPIENT_UNSET)
                ),
                Action::DeliveryRecipient,
            ));
        }
        // Build the retail 2x4 grid overlay alongside the flat rows: each
        // selectable cell records the choice index of the row it activates.
        // The retail grid shape is unverified here.
        let mut cells: Vec<DialogGridCell> = Vec::with_capacity(pbx::SLOT_COUNT);
        for (i, cell) in slots.iter().enumerate() {
            match cell {
                Some(item) => {
                    cells.push(DialogGridCell {
                        choice: Some(rows.len() as u32),
                        item_no: Some(item.item_no),
                        quantity: item.quantity,
                        sent: item.sent(),
                    });
                    rows.push((
                        delivery_slot_label(box_no, item),
                        Action::DeliverySlot {
                            box_no,
                            slot: i as u8,
                        },
                    ));
                }
                // Empty cells stay focusable so the cursor always lands on the
                // grid (even for an empty box) instead of skipping to Cancel.
                // Placing an item requires a locked recipient; otherwise
                // activation is a no-op notice.
                None => {
                    let action = match box_no {
                        DeliveryBoxNo::Outgoing if self.recipient.is_some() => {
                            Action::DeliveryPut { slot: i as u8 }
                        }
                        DeliveryBoxNo::Outgoing => {
                            Action::Stub("Specify a recipient before placing items.")
                        }
                        DeliveryBoxNo::Incoming => Action::Stub("This slot is empty."),
                    };
                    cells.push(DialogGridCell {
                        choice: Some(rows.len() as u32),
                        ..DialogGridCell::default()
                    });
                    rows.push((format!("Slot {} {EMPTY_SLOT_SUFFIX}", i + 1), action));
                }
            }
        }
        rows.push((
            CANCEL_ROW.to_string(),
            Action::Delivery {
                op: DeliveryBoxOp::PostClose { box_no },
            },
        ));
        let mut f = self.set(Menu {
            view: MenuView::default(),
            level: None,
            npc_id: MOG_MENU_ID,
            npc_name: MOG_MENU_NPC_NAME,
            prompt: match box_no {
                DeliveryBoxNo::Incoming => RECEIVE_PANEL_PROMPT.to_string(),
                DeliveryBoxNo::Outgoing => SEND_PANEL_PROMPT.to_string(),
            },
            rows,
        });
        f.grid = Some(DialogGrid {
            cols: DELIVERY_GRID_COLS,
            rows: (pbx::SLOT_COUNT as u8).div_ceil(DELIVERY_GRID_COLS),
            cells,
        });
        f
    }

    /// Re-open the Receive/Send submenu (after a PostClose ack).
    pub fn open_delivery_submenu(&mut self) -> DialogState {
        self.set(delivery_menu())
    }

    /// The Query-verified recipient, if one is locked.
    pub fn recipient(&self) -> Option<&str> {
        self.recipient.as_deref()
    }

    /// Lock a Query-verified recipient (`None` clears it) and rebuild the open
    /// Send panel so its empty-slot rows (de)activate accordingly.
    pub fn set_recipient(&mut self, name: Option<String>) -> Option<DialogState> {
        self.recipient = name;
        match self.delivery.clone() {
            Some((DeliveryBoxNo::Outgoing, slots)) => {
                Some(self.open_delivery_box(DeliveryBoxNo::Outgoing, &slots))
            }
            _ => None,
        }
    }

    /// The item picker for an empty outbox `slot`. `items` is the session's
    /// LOC_INVENTORY view, already filtered to sendable stacks (no EX, no
    /// equipped gear; FLAG_CAN_SEND_ACCT gating happens server-side too).
    pub fn open_delivery_pick(&mut self, slot: u8, items: &[PickableItem]) -> DialogState {
        let rows = items
            .iter()
            .map(|it| {
                (
                    format!("{} x{}", item_name(it.item_no), it.quantity),
                    Action::DeliveryPickItem {
                        slot,
                        inventory_slot: it.inventory_slot,
                        item_no: it.item_no,
                        quantity: it.quantity,
                    },
                )
            })
            .chain(std::iter::once((
                BACK_ROW.to_string(),
                Action::DeliveryBack,
            )))
            .collect();
        self.set(Menu {
            view: MenuView::default(),
            level: None,
            npc_id: MOG_MENU_ID,
            npc_name: MOG_MENU_NPC_NAME,
            prompt: PICK_ITEM_PROMPT.to_string(),
            rows,
        })
    }

    /// Emit the 0x04D Set for a staged pick; the recipient must still be
    /// locked (it is menu-gated, so a miss means state was torn down under us).
    fn stage(&mut self, slot: u8, inventory_slot: u8, quantity: u32) -> Advance {
        let Some(recipient) = self.recipient.clone() else {
            self.clear();
            return Advance::Close;
        };
        self.levels.clear();
        Advance::Delivery {
            op: DeliveryBoxOp::Set {
                slot,
                inventory_slot,
                quantity,
                recipient,
            },
        }
    }

    pub fn advance(&mut self, choice: Option<u32>) -> Advance {
        let Some(menu) = self.levels.last() else {
            return Advance::Close;
        };
        let action = match choice.and_then(|c| menu.rows.get(c as usize)) {
            Some((label, action)) => {
                if menu.level == Some(MogHouseMenuLevel::LayoutItem) {
                    let mannequin = menu.rows.iter().any(|(row, _)| row == EQUIP_ROW);
                    self.item_rows_chosen[usize::from(mannequin)] = Some(label.clone());
                }
                action.clone()
            }
            // An empty Layout or Gardening list, or the grid, keeps the view open.
            None if menu
                .level
                .is_some_and(|level| level.is_layout_view() || level.is_gardening_view()) =>
            {
                return Advance::Frame(frame(menu));
            }
            None => {
                self.clear();
                return Advance::Close;
            }
        };
        match action {
            Action::Close => {
                self.clear();
                Advance::Close
            }
            Action::Exit(kind) => {
                self.clear();
                Advance::Exit(kind)
            }
            Action::OpenAreas { listed, exit_bit } => {
                // The reference opens the second list on its first row.
                let mut list = self.push(areas_menu(listed, exit_bit));
                list.default_choice = Some(0);
                Advance::Frame(list)
            }
            Action::OpenJobType => match self.job_info {
                Some(info) => Advance::JobsOpened {
                    line: (!self.nomad).then_some(CHANGE_JOBS_MOOGLE_LINE),
                    frame: self.push(job_type_menu(&info)),
                },
                None => Advance::Stub {
                    notice: "Job data has not arrived yet (no 0x01B JOB_INFO) — try again.",
                    frame: frame(self.levels.last().expect("menu still active")),
                },
            },
            Action::OpenJobList { support } => match self.job_info {
                Some(info) => Advance::Frame(self.push(job_list_menu(&info, support))),
                None => Advance::Stub {
                    notice: "Job data has not arrived yet (no 0x01B JOB_INFO) - try again.",
                    frame: frame(self.levels.last().expect("menu still active")),
                },
            },
            Action::PickJob { support, job } => self.pick_job(support, job),
            Action::OpenStorageList => {
                self.clear();
                Advance::OpenStorageList
            }
            // Retail lets you choose which box to open (Receive default); the
            // dedicated screen also toggles between them in-window.
            // Reference observation for the Receive default: docs/delivery-input-observations.md.
            Action::OpenDeliveryBox => Advance::Frame(self.push(delivery_menu())),
            Action::DeliveryOpen { box_no } => Advance::DeliveryOpen { box_no },
            Action::DeliverySlot { box_no, slot } => {
                let item = self
                    .delivery
                    .as_ref()
                    .and_then(|(_, slots)| slots.get(slot as usize))
                    .and_then(Clone::clone);
                match item {
                    Some(item) => Advance::Frame(self.set(delivery_slot_menu(box_no, slot, &item))),
                    None => {
                        self.clear();
                        Advance::Close
                    }
                }
            }
            Action::DeliveryBack => match self.delivery.take() {
                Some((box_no, slots)) => Advance::Frame(self.open_delivery_box(box_no, &slots)),
                None => {
                    self.clear();
                    Advance::Close
                }
            },
            Action::DeliveryTake { box_no, slot } => {
                self.clear();
                Advance::DeliveryTake { box_no, slot }
            }
            Action::Delivery { op } => {
                // The locked recipient stays until the Send panel closes; PostClose is the
                // panel closing. Unverified lead: does the reference keep it that long?
                let recipient = (!matches!(op, DeliveryBoxOp::PostClose { .. }))
                    .then(|| self.recipient.take())
                    .flatten();
                self.clear();
                self.recipient = recipient;
                Advance::Delivery { op }
            }
            Action::DeliveryRecipient => Advance::DeliveryRecipient {
                frame: recipient_entry_frame(),
            },
            Action::DeliveryPut { slot } => Advance::DeliveryPut { slot },
            Action::DeliveryPickItem {
                slot,
                inventory_slot,
                item_no,
                quantity,
            } => {
                if quantity > 1 {
                    Advance::Frame(self.set(quantity_menu(slot, inventory_slot, item_no, quantity)))
                } else {
                    self.stage(slot, inventory_slot, 1)
                }
            }
            Action::DeliveryStage {
                slot,
                inventory_slot,
                quantity,
            } => self.stage(slot, inventory_slot, quantity),
            Action::Stub(notice) => Advance::Stub {
                notice,
                frame: frame(self.levels.last().expect("menu still active")),
            },
            Action::Inert => Advance::Frame(self.dim_row_frame()),
            Action::Refused(entry) => Advance::Refused {
                entry,
                frame: frame(self.levels.last().expect("menu still active")),
            },
            Action::OpenSafeChooser(level) => Advance::Frame(self.push(safe_chooser_menu(level))),
            Action::EnterLayout => {
                // With furnishings on the floor the reference opens the view
                // with no menu.
                let menu = if self.furniture.placed(self.layout_floor).is_empty() {
                    self.layout_menu()
                } else {
                    layout_place_menu()
                };
                Advance::LayoutEntered {
                    frame: self.push(menu),
                }
            }
            Action::LeaveLayout => Advance::LayoutLeft {
                frame: self.leave_layout(),
            },
            Action::OpenLayoutList { container } => {
                // The reference opened the storage list on its first row each
                // time, also after a carry from a later row was cancelled
                // (docs/mog-house-layout-check-implement-d433-w161-20261226.json).
                let mut list = self.push(layout_list_menu(
                    container,
                    &self.furniture.rows(container, self.layout_floor),
                ));
                list.default_choice = Some(0);
                Advance::Frame(list)
            }
            Action::StartPlacing(edit) => self.start_placing(edit, choice),
            Action::SelectPlaced => {
                // Without a viewer's object cursor: the first placed
                // furnishing in slot order, where the cursor starts.
                match self.furniture.placed(self.layout_floor).first() {
                    Some(placed) => {
                        let menu = self.item_menu(*placed, self.furniture.carries(placed));
                        Advance::Frame(self.push(menu))
                    }
                    None => {
                        let menu = self.layout_menu();
                        Advance::Frame(self.set(menu))
                    }
                }
            }
            Action::RemovePlaced(placed) => Advance::LayoutRemoved {
                removed: vec![placed],
                frame: self.object_select(),
            },
            Action::AskRemoveAll => {
                self.object_select();
                Advance::Frame(self.push(remove_all_menu()))
            }
            Action::RemoveAll => self.confirm_remove_all(),
            Action::DisposeGrowing => self.dispose_growing(),
            Action::ObjectSelect => Advance::Frame(self.object_select()),
            Action::Gardening(action) => self.gardening(action, choice),
            Action::Mannequin(action) => self.mannequin(action),
            // The reference reopens the style list on No changes. Only this
            // entry names the row, so No on the question keeps the style.
            Action::OpenRemodel => {
                let mut list = self.push(remodel_menu(self.patio_plan));
                list.default_choice = Some(0);
                Advance::Frame(list)
            }
            Action::CloseRemodel => self
                .return_to_remodel_row()
                .map_or(Advance::Close, Advance::Frame),
            Action::AskRemodel(style) => {
                Advance::Frame(self.push(remodel_confirm_menu(style, self.patio_plan)))
            }
            Action::Remodel(style) => Advance::Remodel {
                style,
                frame: self.return_to_remodel_row(),
            },
            Action::KeepStyle => self
                .pop()
                .or_else(|| self.return_to_remodel_row())
                .map_or(Advance::Close, Advance::Frame),
            Action::ToggleHouse => {
                self.house_open = !self.house_open;
                let menu = self.root_menu();
                let dialog = frame(&menu);
                *self.levels.last_mut().expect("menu still active") = menu;
                Advance::HouseOpen {
                    open: self.house_open,
                    frame: dialog,
                }
            }
        }
    }

    /// Start a fresh tree at `menu`.
    fn open_root(&mut self, menu: Menu) -> DialogState {
        self.levels.clear();
        self.suspended = false;
        self.push(menu)
    }

    /// Redraw the level in place (its rows changed), keeping the stack depth.
    fn set(&mut self, menu: Menu) -> DialogState {
        let f = frame(&menu);
        self.levels.pop();
        self.levels.push(menu);
        f
    }

    /// [`Self::set`], numbered as the level it replaces.
    fn replace_top(&mut self, menu: Menu) -> DialogState {
        let mut f = self.set(menu);
        f.query_serial = self.levels.len() as u32 - 1;
        f
    }

    /// The Layout menu, with Remove All dim while Storage holds items.
    fn layout_menu(&self) -> Menu {
        layout_menu(self.furniture.storage_holds_items())
    }

    /// Drill one level down; [`Self::pop`] is what comes back up.
    fn push(&mut self, menu: Menu) -> DialogState {
        let mut f = frame(&menu);
        self.levels.push(menu);
        // A level is its own frame to the cursor bookkeeping, which hashes the row count but not the labels.
        f.query_serial = self.levels.len() as u32 - 1;
        f
    }
}

fn frame(menu: &Menu) -> DialogState {
    DialogState {
        event_id: menu.npc_id,
        npc_id: menu.npc_id,
        npc_name: Some(menu.npc_name.to_string()),
        act_index: 0,
        event_num: 0,
        event_para: 0,
        mode: 0,
        event_num2: 0,
        event_para2: 0,
        strings: Vec::new(),
        nums: menu.view.nums.clone(),
        prompt: Some(menu.prompt.clone()),
        choices: menu.rows.iter().map(|(label, _)| label.clone()).collect(),
        text_entry: false,
        text_max_len: None,
        concierge_list: false,
        area_picker: None,
        grid: menu.view.grid.clone(),
        cancel_armed: true,
        speaker_index: None,
        contains_item: false,
        auto_advance: None,
        appended_from: 0,
        continues_message: false,
        placement: None,
        default_choice: menu.view.default_choice,
        map_rows: Vec::new(),
        item_rows: menu.view.item_rows.clone(),
        item_row_data: Vec::new(),
        item_card: None,
        maze_view: None,
        choice_item_tags: Vec::new(),
        prompt_item_tag: None,
        choice_colors: menu.view.colors.clone(),
        prompt_colors: Vec::new(),
        log_mode: None,
        query_serial: 0,
    }
}

/// The root has seven rows and no Cancel row in the pinned reference
/// (docs/mog-house-services-observations.json). Escape closes it.
fn mog_menu(nomad: bool, home_house: bool, house_open: bool, second_floor: bool) -> Menu {
    // The reference draws Layout and Open Mog dim outside the home nation and
    // Remodel dim in both observed houses
    // (docs/mog-house-row-availability-observations.json).
    // Layout is dim while the house is open to visitors
    // (docs/mog-house-services-observations.json).
    let layout = if home_house && !house_open {
        Action::EnterLayout
    } else {
        Action::Inert
    };
    let open_row = if house_open {
        CLOSE_MOG_HOUSE_ROW
    } else {
        OPEN_MOG_HOUSE_ROW
    };
    let toggle = if home_house {
        Action::ToggleHouse
    } else {
        Action::Inert
    };
    // The server refuses a remodel while the house is open
    // (vendor/server/src/map/packets/c2s/0x0cb_myroom_is.cpp).
    let remodel = if home_house && second_floor && !house_open {
        Action::OpenRemodel
    } else {
        Action::Inert
    };
    let mut rows = vec![
        (STORAGE_ROW.to_string(), Action::OpenStorageList),
        (DELIVERY_BOX_ROW.to_string(), Action::OpenDeliveryBox),
        (CHANGE_JOBS_ROW.to_string(), Action::OpenJobType),
    ];
    if nomad {
        return mog_level(MogHouseMenuLevel::Root, rows);
    }
    rows.extend([
        (
            GARDENING_ROW.to_string(),
            Action::OpenSafeChooser(MogHouseMenuLevel::GardeningSafe),
        ),
        (LAYOUT_ROW.to_string(), layout),
        (open_row.to_string(), toggle),
        (REMODEL_ROW.to_string(), remodel),
    ]);
    let colors = rows
        .iter()
        .map(|(label, action)| unavailable_colour(label, matches!(action, Action::Inert)))
        .collect();
    let mut menu = mog_level(MogHouseMenuLevel::Root, rows);
    menu.view.colors = colors;
    menu
}

fn mog_level(level: MogHouseMenuLevel, rows: Vec<(String, Action)>) -> Menu {
    Menu {
        view: MenuView::default(),
        level: Some(level),
        npc_id: MOG_MENU_ID,
        npc_name: MOG_MENU_NPC_NAME,
        prompt: level.prompt().to_string(),
        rows,
    }
}

/// Mog Safe and Mog Safe 2. In Layout each opens the furnishings of its
/// container. In Gardening, Mog Safe opens its placed flowerpots.
fn safe_chooser_menu(level: MogHouseMenuLevel) -> Menu {
    if level == MogHouseMenuLevel::GardeningSafe {
        return mog_level(
            level,
            gardening::safe_rows(|container| gardening::GardeningAction::OpenPotList { container }),
        );
    }
    let open = |container| Action::OpenLayoutList { container };
    let [safe, safe2] = crate::furnishing::LAYOUT_CONTAINERS;
    mog_level(
        level,
        vec![
            (MOG_SAFE_ROW.to_string(), open(safe)),
            (MOG_SAFE2_ROW.to_string(), open(safe2)),
        ],
    )
}

fn delivery_menu() -> Menu {
    let rows = vec![
        (
            RECEIVE_ROW.to_string(),
            Action::DeliveryOpen {
                box_no: DeliveryBoxNo::Incoming,
            },
        ),
        (
            SEND_ROW.to_string(),
            Action::DeliveryOpen {
                box_no: DeliveryBoxNo::Outgoing,
            },
        ),
    ];
    mog_level(MogHouseMenuLevel::DeliveryChooser, rows)
}

/// One sendable LOC_INVENTORY stack offered by the item picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickableItem {
    pub inventory_slot: u8,
    pub item_no: u16,
    pub quantity: u32,
}

/// Empty choices with this prompt select free-text input in the session.
/// Unverified lead. Does the reference overlay name entry on the Send panel?
fn recipient_entry_frame() -> DialogState {
    DialogState {
        event_id: MOG_MENU_ID,
        npc_id: MOG_MENU_ID,
        npc_name: Some(MOG_MENU_NPC_NAME.to_string()),
        act_index: 0,
        event_num: 0,
        event_para: 0,
        mode: 0,
        event_num2: 0,
        event_para2: 0,
        strings: Vec::new(),
        nums: Vec::new(),
        prompt: Some(RECIPIENT_PROMPT.to_string()),
        choices: Vec::new(),
        text_entry: true,
        text_max_len: None,
        concierge_list: false,
        area_picker: None,
        grid: None,
        cancel_armed: true,
        speaker_index: None,
        contains_item: false,
        auto_advance: None,
        appended_from: 0,
        continues_message: false,
        placement: None,
        default_choice: None,
        map_rows: Vec::new(),
        item_rows: Vec::new(),
        item_row_data: Vec::new(),
        item_card: None,
        maze_view: None,
        choice_item_tags: Vec::new(),
        prompt_item_tag: None,
        choice_colors: Vec::new(),
        prompt_colors: Vec::new(),
        log_mode: None,
        query_serial: 0,
    }
}

/// Quantity rows 1..=stack for a picked stack. Retail uses a numeric spinner;
/// the dialog list carries the same range.
/// The retail spinner is unverified here.
fn quantity_menu(slot: u8, inventory_slot: u8, item_no: u16, quantity: u32) -> Menu {
    let rows = (1..=quantity)
        .map(|q| {
            (
                format!("{} x{q}", item_name(item_no)),
                Action::DeliveryStage {
                    slot,
                    inventory_slot,
                    quantity: q,
                },
            )
        })
        .chain(std::iter::once((
            BACK_ROW.to_string(),
            Action::DeliveryBack,
        )))
        .collect();
    Menu {
        view: MenuView::default(),
        level: None,
        npc_id: MOG_MENU_ID,
        npc_name: MOG_MENU_NPC_NAME,
        prompt: QUANTITY_PROMPT.to_string(),
        rows,
    }
}

/// Unverified lead from a private server. Does the reference show the item,
/// count and counterpart with "(preparing)" or "(sent)" on outgoing mail?
fn delivery_slot_label(box_no: DeliveryBoxNo, item: &DeliveryItem) -> String {
    let name = item_name(item.item_no);
    let who = item.counterpart.as_deref().unwrap_or("?");
    match box_no {
        DeliveryBoxNo::Incoming => format!("{name} x{} — from {who}", item.quantity),
        DeliveryBoxNo::Outgoing => {
            let suffix = if item.sent() {
                " (sent)"
            } else {
                " (preparing)"
            };
            format!("{name} x{} — to {who}{suffix}", item.quantity)
        }
    }
}

/// Inbox actions omit Return for auction-house mail. Outbox actions depend on dispatch state.
/// Unverified lead. Does the reference order inbox actions as Take, Drop, Return?
fn delivery_slot_menu(box_no: DeliveryBoxNo, slot: u8, item: &DeliveryItem) -> Menu {
    let mut rows: Vec<(String, Action)> = Vec::new();
    match box_no {
        DeliveryBoxNo::Incoming => {
            rows.push((TAKE_ROW.to_string(), Action::DeliveryTake { box_no, slot }));
            rows.push((
                DROP_ROW.to_string(),
                Action::Delivery {
                    op: DeliveryBoxOp::Clear { box_no, slot },
                },
            ));
            let from_ah = item
                .counterpart
                .as_deref()
                .is_some_and(|s| s.starts_with(AH_SENDER_PREFIX));
            if !from_ah {
                rows.push((
                    RETURN_ROW.to_string(),
                    Action::Delivery {
                        op: DeliveryBoxOp::Reject { slot },
                    },
                ));
            }
        }
        DeliveryBoxNo::Outgoing => {
            if item.sent() {
                rows.push((
                    CANCEL_DELIVERY_ROW.to_string(),
                    Action::Delivery {
                        op: DeliveryBoxOp::Cancel { slot },
                    },
                ));
            } else {
                rows.push((
                    SEND_ITEM_ROW.to_string(),
                    Action::Delivery {
                        op: DeliveryBoxOp::Send { slot },
                    },
                ));
                rows.push((
                    TAKE_BACK_ROW.to_string(),
                    Action::Delivery {
                        op: DeliveryBoxOp::Get { box_no, slot },
                    },
                ));
            }
        }
    }
    rows.push((CANCEL_ROW.to_string(), Action::DeliveryBack));
    Menu {
        view: MenuView::default(),
        level: None,
        npc_id: MOG_MENU_ID,
        npc_name: MOG_MENU_NPC_NAME,
        prompt: delivery_slot_label(box_no, item),
        rows,
    }
}

fn job_type_menu(info: &JobInfoState) -> Menu {
    let support = if info.sub_job_unlocked {
        Action::OpenJobList { support: true }
    } else {
        Action::Inert
    };
    let mut menu = mog_level(
        MogHouseMenuLevel::JobType,
        vec![
            (
                MAIN_JOB_ROW.to_string(),
                Action::OpenJobList { support: false },
            ),
            (SUPPORT_JOB_ROW.to_string(), support),
        ],
    );
    if !info.sub_job_unlocked {
        menu.view.colors = vec![
            Vec::new(),
            vec![ChoiceColorRun {
                start: 0,
                end: SUPPORT_JOB_ROW.len() as u32,
                code: JOB_RUN_DIM,
            }],
        ];
    }
    menu
}

/// One cell for each selectable job, in job order, two to a row. A job the
/// character has not unlocked reads '???' and refuses Enter.
fn job_list_menu(info: &JobInfoState, support: bool) -> Menu {
    let mut rows: Vec<(String, Action)> = Vec::new();
    let mut colors = Vec::new();
    for job in 1..=SELECTABLE_JOB_MAX {
        let unlocked = info.unlocked & (1u32 << job) != 0;
        if !unlocked {
            rows.push((LOCKED_JOB_CELL.to_string(), Action::Inert));
            colors.push(Vec::new());
            continue;
        }
        let name = ffxi_vocab::job_names::lookup(job as u16).unwrap_or("Unknown");
        let level = info
            .job_levels
            .get(job as usize)
            .copied()
            .unwrap_or_default();
        let label = format!("{name} L.{level}");
        let code = if job == info.mjob_no {
            Some(JOB_RUN_MAIN_LEVEL)
        } else if job == info.sjob_no {
            Some(JOB_RUN_SUB_LEVEL)
        } else {
            None
        };
        colors.push(
            code.map(|code| ChoiceColorRun {
                start: name.len() as u32 + 1,
                end: label.len() as u32,
                code,
            })
            .into_iter()
            .collect(),
        );
        rows.push((label, Action::PickJob { support, job }));
    }
    let cells = (0..rows.len() as u32)
        .map(|choice| DialogGridCell {
            choice: Some(choice),
            ..DialogGridCell::default()
        })
        .collect();
    let mut menu = mog_level(MogHouseMenuLevel::JobGrid, rows);
    menu.view = MenuView {
        grid: Some(DialogGrid {
            cols: JOB_GRID_COLS,
            rows: SELECTABLE_JOB_MAX.div_ceil(JOB_GRID_COLS),
            cells,
        }),
        colors,
        ..MenuView::default()
    };
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(sub_map: u8, exit_bit: u8) -> MyRoomInfo {
        MyRoomInfo {
            model: 257,
            sub_map,
            exit_bit,
        }
    }

    pub(super) fn pick(
        session: &mut LocalMenuSession,
        frame: &DialogState,
        label: &str,
    ) -> Advance {
        let idx = frame
            .choices
            .iter()
            .position(|c| c.starts_with(label))
            .unwrap_or_else(|| panic!("row `{label}` in {:?}", frame.choices));
        session.advance(Some(idx as u32))
    }

    /// The survey characters have no exit quests and no 2F unlock. The
    /// reference asks one Moogle question with the cursor on No.
    #[test]
    fn a_character_without_progress_gets_the_yes_no_confirm() {
        for unlocked in [None, Some(false)] {
            let mut s = LocalMenuSession::new();
            let f = s.open_mh_exit(&room(0, 0), unlocked, MogHouseOccupancy::Owner);
            assert_eq!(f.npc_name.as_deref(), Some("Moogle"));
            assert_eq!(f.prompt.as_deref(), Some("Heading outside, kupo?"));
            assert_eq!(f.choices, vec!["Yes", "No"]);
            assert_eq!(f.default_choice, Some(1));
            assert_eq!(f.npc_id, kuluu_snapshot::MH_DOOR_NPC_ID);
            match pick(&mut s, &f, "Yes") {
                Advance::Exit(kind) => assert_eq!(kind.wire_pair(), (0, 0)),
                _ => panic!("Yes zones to the entry area"),
            }
            let f = s.open_mh_exit(&room(0, 0), unlocked, MogHouseOccupancy::Owner);
            assert!(matches!(pick(&mut s, &f, "No"), Advance::Close));
        }
    }

    /// Reference: prompt 'Which area do you want to exit to?', four rows with
    /// no top-level Mog Garden, cursor on the first row at each opening.
    #[test]
    fn the_unlocked_destination_list_has_four_rows_and_opens_on_the_first() {
        let mut s = LocalMenuSession::new();
        let f = s.open_mh_exit(&room(0, 1), Some(true), MogHouseOccupancy::Owner);
        assert_eq!(
            f.prompt.as_deref(),
            Some("Which area do you want to exit to?")
        );
        assert_eq!(
            f.choices,
            vec![
                "Stay in your room.",
                "Area you entered from.",
                "Change floors.",
                "Select an area to exit to."
            ]
        );
        assert_eq!(f.default_choice, Some(0));
    }

    /// Reference visitor in another character's 1F: Stay, Leave Mog House., a dim
    /// Change floors., and Select an area. Leave sends the home exit.
    #[test]
    fn a_visitor_gets_leave_and_a_dim_change_floors() {
        for unlocked in [None, Some(false), Some(true)] {
            let mut s = LocalMenuSession::new();
            let f = s.open_mh_exit(&room(0, 1), unlocked, MogHouseOccupancy::Visitor);
            assert_eq!(f.npc_name.as_deref(), Some(MH_DOOR_NAME));
            assert_eq!(f.prompt.as_deref(), Some(WHERE_TO_PROMPT));
            assert_eq!(
                f.choices,
                vec![
                    "Stay in your room.",
                    "Leave Mog House.",
                    "Change floors.",
                    "Select an area to exit to."
                ]
            );
            assert_eq!(f.default_choice, Some(0));
            assert_eq!(colour_code(&f, 2), Some(DIALOG_COLOR_UNAVAILABLE));
            assert!([0, 1, 3].iter().all(|&row| colour_code(&f, row).is_none()));
            assert!(
                matches!(pick(&mut s, &f, CHANGE_FLOORS_ROW), Advance::Frame(_)),
                "the dim row only redraws"
            );
            match pick(&mut s, &f, LEAVE_ROW) {
                Advance::Exit(kind) => assert_eq!(kind.wire_pair(), (1, 0)),
                _ => panic!("Leave zones to the entry area"),
            }
        }
    }

    #[test]
    fn only_a_known_guest_byte_makes_a_visitor() {
        use MogHouseOccupancy::{Owner, Visitor};
        assert_eq!(MogHouseOccupancy::from_guest(Some(true)), Visitor);
        assert_eq!(MogHouseOccupancy::from_guest(Some(false)), Owner);
        assert_eq!(MogHouseOccupancy::from_guest(None), Owner);
    }

    #[test]
    fn only_a_gated_city_leaves_the_occupancy_unrecorded() {
        use MogHouseOccupancy::{Owner, Unrecorded, Visitor};
        assert_eq!(MogHouseOccupancy::in_zone(None, 230), Unrecorded);
        assert_eq!(MogHouseOccupancy::in_zone(None, 243), Owner);
        assert_eq!(MogHouseOccupancy::in_zone(Some(false), 230), Owner);
        assert_eq!(MogHouseOccupancy::in_zone(Some(true), 230), Visitor);
    }

    #[test]
    fn the_destination_list_waits_for_an_exit_quest_or_the_second_floor() {
        use MogExitOptions::{ConfirmOnly, Destinations};
        use MogHouseOccupancy::{Owner, Unrecorded, Visitor};
        const UPSTAIRS: u8 = ServerLoginMyroom::SUB_MAP_2F;
        let options = |sub, bit, who| MogExitOptions::for_room(&room(sub, bit), who);
        for who in [Owner, Visitor, Unrecorded] {
            assert_eq!(options(0, 0, who), ConfirmOnly);
            assert_eq!(options(0, 1, who), Destinations);
        }
        assert_eq!(options(UPSTAIRS, 0, Owner), Destinations);
        assert_eq!(options(UPSTAIRS, 1, Unrecorded), ConfirmOnly);
    }

    #[test]
    fn upstairs_lists_the_home_nation_and_sends_the_login_bit() {
        const UPSTAIRS: u8 = ServerLoginMyroom::SUB_MAP_2F;
        for (floor, bit, nation, second, sent) in [
            (UPSTAIRS, 0, Some(0), Some("Northern San d'Oria"), (0, 2)),
            (UPSTAIRS, 0, Some(1), Some("Bastok Markets"), (0, 2)),
            (UPSTAIRS, 3, Some(2), Some("Windurst Walls"), (3, 2)),
            (UPSTAIRS, 2, Some(0), Some("Northern San d'Oria"), (2, 2)),
            (UPSTAIRS, 1, None, Some("Northern San d'Oria"), (1, 2)),
            (UPSTAIRS, 0, None, None, (0, 0)),
            (0, 2, Some(0), Some("Bastok Markets"), (2, 2)),
        ] {
            let mut s = LocalMenuSession::new();
            s.set_home_nation(nation);
            let f = s.open_mh_exit(&room(floor, bit), Some(true), MogHouseOccupancy::Owner);
            let Some(second) = second else {
                assert!(!f.choices.iter().any(|row| row == SELECT_AREA_ROW));
                continue;
            };
            let Advance::Frame(areas) = pick(&mut s, &f, SELECT_AREA_ROW) else {
                panic!("the district list opens");
            };
            assert_eq!(areas.choices[1], second);
            match pick(&mut s, &areas, second) {
                Advance::Exit(kind) => assert_eq!(kind.wire_pair(), sent),
                other => panic!("{second}: {other:?}"),
            }
        }
    }

    #[test]
    fn before_the_house_record_the_door_lists_the_rows_of_another_house() {
        let mut s = LocalMenuSession::new();
        let f = s.open_mh_exit(&room(0, 1), None, MogHouseOccupancy::Unrecorded);
        assert_eq!(
            f.choices,
            vec![STAY_ROW, LEAVE_ROW, CHANGE_FLOORS_ROW, SELECT_AREA_ROW]
        );
        assert_eq!(colour_code(&f, 2), Some(DIALOG_COLOR_UNAVAILABLE));
    }

    /// LSB sends a non-zero exit bit only after the region's exit quest, so the
    /// area list opens without the 2F unlock, with "Change floors." dim.
    #[test]
    fn a_finished_exit_quest_opens_the_destinations_without_the_unlock() {
        use MogExitOptions::Destinations;
        for exit_bit in [1, 9] {
            for unlocked in [None, Some(false)] {
                assert_eq!(
                    MogExitOptions::for_room(&room(0, exit_bit), MogHouseOccupancy::Owner),
                    Destinations
                );
                let mut s = LocalMenuSession::new();
                let f = s.open_mh_exit(&room(0, exit_bit), unlocked, MogHouseOccupancy::Owner);
                assert_eq!(
                    f.choices,
                    vec![STAY_ROW, HOME_ROW, CHANGE_FLOORS_ROW, SELECT_AREA_ROW]
                );
                assert_eq!(colour_code(&f, 2), Some(DIALOG_COLOR_UNAVAILABLE));
            }
        }
    }

    /// Esc backs out one level and closes the menu only at the top level.
    /// Unverified private-server lead (untracked note
    /// 2026-07-17-moghouse-menu.md): does the reference do the same?
    #[test]
    fn esc_unwinds_one_level_and_closes_only_at_the_root() {
        let mut s = LocalMenuSession::new();
        let root = s.open_mog_menu(Some(job_info()));
        assert!(s.pop().is_none(), "root has nothing to back out to");

        let delivery = match pick(&mut s, &root, DELIVERY_BOX_ROW) {
            Advance::Frame(f) => f,
            other => panic!("{other:?}"),
        };
        assert!(delivery.choices.iter().any(|c| c == RECEIVE_ROW));

        let back = s.pop().expect("Delivery Box backs out to the root");
        assert_eq!(back.choices, root.choices);
        assert!(s.pop().is_none(), "back at the root");
    }

    #[test]
    fn layout_and_open_mog_answer_only_in_a_home_nation_house() {
        for home in [false, true] {
            let mut s = LocalMenuSession::new();
            s.set_house(home, false);
            let root = s.open_mog_menu(Some(job_info()));
            match pick(&mut s, &root, LAYOUT_ROW) {
                Advance::LayoutEntered { frame } if home => {
                    assert!(matches!(
                        pick(&mut s, &frame, BACK_ROW),
                        Advance::LayoutLeft { .. }
                    ));
                }
                Advance::Frame(frame) if !home => assert_eq!(frame.choices, root.choices),
                other => panic!("Layout home={home}: {other:?}"),
            }
            if !home {
                assert!(matches!(
                    pick(&mut s, &root, OPEN_MOG_HOUSE_ROW),
                    Advance::Frame(frame) if frame.choices == root.choices
                ));
            }
            assert!(matches!(
                pick(&mut s, &root, REMODEL_ROW),
                Advance::Frame(frame) if frame.choices == root.choices
            ));
            assert!(matches!(
                pick(&mut s, &root, GARDENING_ROW),
                Advance::Frame(frame) if frame.choices == [MOG_SAFE_ROW, MOG_SAFE2_ROW]
            ));
        }
    }

    /// `/layout` and `/garden` take the row the menu would take, and a dim
    /// Layout row opens nothing.
    #[test]
    fn a_command_takes_its_mog_menu_row_only_when_the_row_is_enabled() {
        for home in [false, true] {
            let mut s = LocalMenuSession::new();
            s.set_house(home, false);
            s.open_mog_menu(Some(job_info()));
            match s.take_root_row(MogMenuRow::Layout) {
                Some(Advance::LayoutEntered { .. }) if home => {}
                None if !home => {}
                other => panic!("Layout home={home}: {other:?}"),
            }
            s.open_mog_menu(Some(job_info()));
            assert!(matches!(
                s.take_root_row(MogMenuRow::Gardening),
                Some(Advance::Frame(frame)) if frame.choices == [MOG_SAFE_ROW, MOG_SAFE2_ROW]
            ));
        }
    }

    #[test]
    fn open_mog_toggles_the_label_and_dims_layout_while_open() {
        let mut s = LocalMenuSession::new();
        s.set_house(true, false);
        let root = s.open_mog_menu(Some(job_info()));
        let open = match pick(&mut s, &root, OPEN_MOG_HOUSE_ROW) {
            Advance::HouseOpen { open: true, frame } => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(open.choices[5], CLOSE_MOG_HOUSE_ROW);
        assert_eq!(open.default_choice, None, "the cursor row is kept");
        assert!(matches!(
            pick(&mut s, &open, LAYOUT_ROW),
            Advance::Frame(frame) if frame.choices == open.choices
        ));
        let closed = match pick(&mut s, &open, CLOSE_MOG_HOUSE_ROW) {
            Advance::HouseOpen { open: false, frame } => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(closed.choices, root.choices);

        // A menu opened while the house is open starts with Close Mog.
        let mut s = LocalMenuSession::new();
        s.set_house(true, true);
        let root = s.open_mog_menu(Some(job_info()));
        assert_eq!(root.choices[5], CLOSE_MOG_HOUSE_ROW);
    }

    /// The Gardening and Layout levels the reference showed
    /// (docs/mog-house-services-observations.json).
    #[test]
    fn gardening_opens_the_safe_chooser_and_layout_opens_and_leaves_its_view() {
        let level = |frame: &DialogState| {
            MogHouseMenuLevel::ALL
                .into_iter()
                .find(|level| frame.prompt.as_deref() == Some(level.prompt()))
        };
        let mut s = LocalMenuSession::new();
        s.set_house(true, false);
        let root = s.open_mog_menu(Some(job_info()));
        let safes = match pick(&mut s, &root, GARDENING_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(level(&safes), Some(MogHouseMenuLevel::GardeningSafe));
        assert_eq!(safes.choices, [MOG_SAFE_ROW, MOG_SAFE2_ROW]);
        assert!(matches!(
            pick(&mut s, &safes, MOG_SAFE2_ROW),
            Advance::Frame(frame) if frame.choices == safes.choices
        ));
        assert!(matches!(s.back(), Back::Frame(frame) if frame.choices == root.choices));

        let layout = match pick(&mut s, &root, LAYOUT_ROW) {
            Advance::LayoutEntered { frame } => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(layout.choices, [LAYOUT_ROW, REMOVE_ALL_ROW, BACK_ROW]);
        let chooser = match pick(&mut s, &layout, LAYOUT_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(level(&chooser), Some(MogHouseMenuLevel::LayoutSafe));
        assert!(matches!(
            s.back(),
            Back::Frame(frame) if level(&frame) == Some(MogHouseMenuLevel::Layout)
        ));
        // Back leaves the view and lands on the Layout row of the Mog Menu.
        match pick(&mut s, &layout, BACK_ROW) {
            Advance::LayoutLeft { frame } => {
                assert_eq!(frame.choices, root.choices);
                assert_eq!(frame.default_choice, Some(4));
            }
            other => panic!("{other:?}"),
        }

        // Escape first hides the Layout menu; the second Escape leaves.
        let layout = match pick(&mut s, &root, LAYOUT_ROW) {
            Advance::LayoutEntered { frame } => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(level(&layout), Some(MogHouseMenuLevel::Layout));
        let place = match s.back() {
            Back::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(level(&place), Some(MogHouseMenuLevel::LayoutPlace));
        // With nothing placed, Enter there reopens the Layout menu.
        assert!(matches!(
            s.advance(Some(0)),
            Advance::Frame(frame) if level(&frame) == Some(MogHouseMenuLevel::Layout)
        ));
        assert!(matches!(
            s.back(),
            Back::Frame(frame) if level(&frame) == Some(MogHouseMenuLevel::LayoutPlace)
        ));
        assert!(matches!(
            s.back(),
            Back::LayoutLeft(frame) if frame.choices == root.choices
        ));
        assert!(matches!(s.back(), Back::Close));
    }

    fn layout_level(frame: &DialogState) -> Option<MogHouseMenuLevel> {
        MogHouseMenuLevel::ALL
            .into_iter()
            .find(|level| frame.prompt.as_deref() == Some(level.prompt()))
    }

    /// A Layout session over a Mog Safe of a bed, a table and Herb Seeds,
    /// opened on its safe chooser.
    pub(super) fn layout_safe_chooser() -> (LocalMenuSession, DialogState) {
        use crate::furnishing::tests::attr;
        let mut s = LocalMenuSession::new();
        s.set_house(true, false);
        for a in [
            attr(1, 1, 2, &[]),
            attr(1, 2, 23, &[]),
            attr(1, 4, 572, &[]),
        ] {
            s.furnishings_mut().apply_attr(&a);
        }
        let root = s.open_mog_menu(Some(job_info()));
        let layout = match pick(&mut s, &root, LAYOUT_ROW) {
            Advance::LayoutEntered { frame } => frame,
            other => panic!("{other:?}"),
        };
        let chooser = match pick(&mut s, &layout, LAYOUT_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        (s, chooser)
    }

    /// The safe list, the grid, and Escape from each
    /// (docs/mog-layout-reference-observations-20261216.json).
    #[test]
    fn a_layout_safe_lists_its_furnishings_and_opens_the_grid() {
        let (mut s, chooser) = layout_safe_chooser();
        let list = match pick(&mut s, &chooser, MOG_SAFE_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(layout_level(&list), Some(MogHouseMenuLevel::LayoutList));
        assert_eq!(list.nums, [1, 1, 2], "the safe, then each row's slot");
        assert_eq!(
            list.default_choice,
            Some(0),
            "the list opens on its first row"
        );
        assert_eq!(list.item_rows, [Some(2), Some(23)], "no Herb Seeds");
        assert_eq!(list.choices.len(), 2);
        assert!(matches!(
            s.back(),
            Back::Frame(frame) if layout_level(&frame) == Some(MogHouseMenuLevel::LayoutSafe)
        ));

        // Mog Safe 2 lists its own container, here empty; Enter keeps it.
        let empty = match pick(&mut s, &chooser, MOG_SAFE2_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            (empty.nums.as_slice(), empty.choices.len()),
            ([9].as_slice(), 0)
        );
        assert!(matches!(
            s.advance(Some(0)),
            Advance::Frame(frame) if layout_level(&frame) == Some(MogHouseMenuLevel::LayoutList)
        ));
        s.back();

        let list = match pick(&mut s, &chooser, MOG_SAFE_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        let grid = match pick(&mut s, &list, "Maple Table") {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(layout_level(&grid), Some(MogHouseMenuLevel::LayoutPlacing));
        assert!(grid.choices.is_empty(), "the grid has no menu");
        assert_eq!(
            LayoutEdit::from_nums(&grid.nums),
            Some(LayoutEdit {
                container: 1,
                slot: 2,
                item: 23,
                from: None,
                mannequin: None,
            })
        );
        // Escape leaves the grid for the view with no menu and sends nothing.
        assert!(matches!(
            s.back(),
            Back::Frame(frame) if layout_level(&frame) == Some(MogHouseMenuLevel::LayoutPlace)
        ));
        let cell = LayoutCell {
            column: 0,
            row: 0,
            rotation: 0,
        };
        assert!(s.place(cell, 0, &[]).is_none(), "the grid closed");
    }

    #[test]
    fn enter_on_the_grid_places_and_returns_to_the_view_with_no_menu() {
        let (mut s, chooser) = layout_safe_chooser();
        let list = match pick(&mut s, &chooser, MOG_SAFE_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            pick(&mut s, &list, "Simple Bed"),
            Advance::Frame(_)
        ));
        let cell = LayoutCell {
            column: 0,
            row: 9,
            rotation: 0,
        };
        let (placements, frame) = s.place(cell, 0, &[]).expect("the grid is open");
        assert_eq!(
            placements,
            [LayoutPlacement {
                floor: 0,
                container: 1,
                slot: 1,
                item: 2,
                column: 0,
                level: 0,
                row: 9,
                rotation: 0,
            }]
        );
        assert_eq!(layout_level(&frame), Some(MogHouseMenuLevel::LayoutPlace));
        assert!(s.place(cell, 0, &[]).is_none(), "the grid closed");
        assert!(matches!(s.back(), Back::LayoutLeft(_)));
    }

    #[test]
    fn a_placed_furnishing_opens_its_menu_and_removes() {
        use crate::furnishing::tests::{attr, BED};
        let (mut s, _) = layout_safe_chooser();
        s.furnishings_mut().apply_attr(&attr(1, 1, 2, BED));
        s.back();
        let place = match s.back() {
            Back::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(layout_level(&place), Some(MogHouseMenuLevel::LayoutPlace));
        assert_eq!(s.select_placed(1, 9, false), None);
        let chosen = s
            .select_placed(1, 1, false)
            .expect("the object cursor's furnishing");
        assert_eq!(layout_level(&chosen), Some(MogHouseMenuLevel::LayoutItem));
        assert!(matches!(s.back(), Back::Frame(_)));
        let item = match s.advance(Some(0)) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(layout_level(&item), Some(MogHouseMenuLevel::LayoutItem));
        assert_eq!(
            item.choices,
            [REARRANGE_ROW, REMOVE_ROW, LAYOUT_ROW, REMOVE_ALL_ROW]
        );
        assert_eq!(item.default_choice, None, "the cursor starts on Rearrange");
        assert!(matches!(
            s.back(),
            Back::Frame(frame) if layout_level(&frame) == Some(MogHouseMenuLevel::LayoutPlace)
        ));

        // Rearrange opens the grid from the stored cell.
        s.advance(Some(0));
        let grid = match pick(&mut s, &item, REARRANGE_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        let edit = LayoutEdit::from_nums(&grid.nums).expect("the grid carries its edit");
        assert_eq!(
            edit.from,
            Some(LayoutCell {
                column: 0,
                row: 6,
                rotation: 0,
            })
        );
        s.back();

        // Remove sends one removal and returns to the view with no menu.
        s.advance(Some(0));
        match pick(&mut s, &item, REMOVE_ROW) {
            Advance::LayoutRemoved { removed, frame } => {
                assert_eq!(
                    removed.iter().map(|p| (p.item, p.slot)).collect::<Vec<_>>(),
                    [(2, 1)]
                );
                assert_eq!(layout_level(&frame), Some(MogHouseMenuLevel::LayoutPlace));
            }
            other => panic!("{other:?}"),
        }

        // The next furnishing's menu starts on the row last chosen.
        let again = s
            .select_placed(1, 1, false)
            .expect("the furnishing still stands");
        assert_eq!(again.default_choice, Some(1));
    }

    #[test]
    fn layout_opens_with_no_menu_over_placed_furnishings() {
        use crate::furnishing::tests::{attr, BED};
        let mut s = LocalMenuSession::new();
        s.set_house(true, false);
        s.furnishings_mut().apply_attr(&attr(1, 1, 2, BED));
        let root = s.open_mog_menu(Some(job_info()));
        let place = match pick(&mut s, &root, LAYOUT_ROW) {
            Advance::LayoutEntered { frame } => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(layout_level(&place), Some(MogHouseMenuLevel::LayoutPlace));
        assert!(matches!(
            s.back(),
            Back::LayoutLeft(frame) if frame.choices == root.choices
        ));
    }

    #[test]
    fn remove_all_asks_first_and_escape_is_no() {
        use crate::furnishing::tests::{attr, BED};
        let (mut s, _) = layout_safe_chooser();
        s.furnishings_mut().apply_attr(&attr(1, 1, 2, BED));
        s.furnishings_mut().apply_attr(&attr(1, 2, 23, BED));
        let layout = match s.back() {
            Back::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        let ask = match pick(&mut s, &layout, REMOVE_ALL_ROW) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert_eq!(layout_level(&ask), Some(MogHouseMenuLevel::LayoutRemoveAll));
        assert_eq!(ask.choices, [CONFIRM_YES_ROW, CONFIRM_NO_ROW]);
        assert_eq!(ask.default_choice, Some(1), "the cursor starts on No");
        assert!(matches!(
            s.back(),
            Back::Frame(frame) if layout_level(&frame) == Some(MogHouseMenuLevel::LayoutPlace)
        ));

        s.advance(Some(0));
        s.advance(Some(3));
        assert!(matches!(
            pick(&mut s, &ask, CONFIRM_NO_ROW),
            Advance::Frame(frame) if layout_level(&frame) == Some(MogHouseMenuLevel::LayoutPlace)
        ));
        s.advance(Some(0));
        s.advance(Some(3));
        match pick(&mut s, &ask, CONFIRM_YES_ROW) {
            Advance::LayoutRemoved { removed, frame } => {
                assert_eq!(removed.iter().map(|p| p.slot).collect::<Vec<_>>(), [1, 2]);
                assert_eq!(layout_level(&frame), Some(MogHouseMenuLevel::LayoutPlace));
            }
            other => panic!("{other:?}"),
        }
        // On the second floor nothing is placed: the object cursor falls back
        // to the Layout menu, whose Remove All then removes nothing.
        s.set_layout_floor(1);
        let menu = match s.advance(Some(0)) {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        let ask = match pick(&mut s, &menu, "Remove All") {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            pick(&mut s, &ask, CONFIRM_YES_ROW),
            Advance::LayoutRemoved { removed, .. } if removed.is_empty()
        ));
    }

    #[test]
    fn one_escape_leaves_the_delivery_chooser_for_the_mog_menu() {
        let mut s = LocalMenuSession::new();
        let root = s.open_mog_menu(Some(job_info()));
        match pick(&mut s, &root, DELIVERY_BOX_ROW) {
            Advance::Frame(f) => assert_eq!(f.choices, [RECEIVE_ROW, SEND_ROW]),
            other => panic!("{other:?}"),
        }
        assert!(matches!(s.back(), Back::Frame(f) if f.choices == root.choices));
    }

    /// The delivery panel owns the display while it is open, and handing it
    /// back lands on the Receive/Send submenu rather than the world.
    #[test]
    fn suspended_panel_resumes_onto_the_level_that_opened_it() {
        let mut s = LocalMenuSession::new();
        let root = s.open_mog_menu(Some(job_info()));
        let submenu = match pick(&mut s, &root, DELIVERY_BOX_ROW) {
            Advance::Frame(f) => f,
            other => panic!("{other:?}"),
        };
        match pick(&mut s, &submenu, RECEIVE_ROW) {
            Advance::DeliveryOpen { .. } => {}
            other => panic!("{other:?}"),
        }
        s.suspend();
        assert!(!s.active(), "the panel owns the display");
        assert!(s.has_levels(), "the levels beneath it survive");
        assert!(
            s.pop().is_none(),
            "Esc belongs to the panel while suspended"
        );

        let back = s.resume().expect("close hands the display back");
        assert_eq!(back.choices, submenu.choices);
        assert!(s.active());

        let up = s.pop().expect("and Esc there reaches the root");
        assert_eq!(up.choices, root.choices);
    }

    pub(super) fn job_info() -> JobInfoState {
        let mut job_levels = [0u8; ffxi_proto::decode::JobInfo::MAX_JOBTYPE];
        job_levels[1] = 75;
        job_levels[3] = 37;
        JobInfoState {
            mjob_no: 1,
            sjob_no: 3,
            unlocked: 0b1_1011,
            sub_job_unlocked: true,
            job_levels,
            equip_lock_slots: 0,
            mastery_rank: 0,
            can_thumbs_up_mentor: 0,
            mentor_rank: 0,
            job_mastery_flags: 0,
            job_mastery_levels: [0; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
        }
    }

    #[test]
    fn synthetic_ids_stay_outside_lsb_unique_no_space() {
        const LSB_DYNAMIC_KIND: u32 = 4;
        const LSB_KIND_SHIFT: u32 = 28;
        const LSB_ZONE_SHIFT: u32 = 12;
        const LSB_ZONE_MAX: u32 = 0xFFF;
        const LSB_TARGID_MAX: u32 = 0xFFF;
        let lsb_ceiling = (LSB_DYNAMIC_KIND << LSB_KIND_SHIFT)
            | (LSB_ZONE_MAX << LSB_ZONE_SHIFT)
            | LSB_TARGID_MAX;
        for id in [MH_DOOR_ENTITY_ID, MOG_MENU_ID] {
            assert!(id > lsb_ceiling, "0x{id:08X} collides with server id space");
        }
        assert_ne!(MH_DOOR_ENTITY_ID, MOG_MENU_ID);
    }

    /// Pins the LSB MYROOMEXITBIT/MYROOMEXITMODE contract
    /// (vendor/server/src/map/packets/c2s/0x05e_maprect.h GP_CLI_COMMAND_MAPRECT_MYROOMEXITBIT).
    #[test]
    fn terminal_exit_rows_map_to_lsb_wire_pairs() {
        assert_eq!(MogHouseExit::Home { exit_bit: 1 }.wire_pair(), (1, 0));
        assert_eq!(MogHouseExit::Mog2F { exit_bit: 1 }.wire_pair(), (1, 125));
        assert_eq!(MogHouseExit::Mog1F { exit_bit: 1 }.wire_pair(), (1, 126));
        assert_eq!(
            MogHouseExit::MogGarden { exit_bit: 1 }.wire_pair(),
            (1, 127)
        );

        let mut s = LocalMenuSession::new();
        let f = s.open_mh_destinations(&room(0, 1), Some(true));
        match pick(&mut s, &f, HOME_ROW) {
            Advance::Exit(kind) => assert_eq!(kind.wire_pair(), (1, 0)),
            _ => panic!("Home row must be a terminal exit"),
        }

        // The LSB server contract assigns zero to MYROOMEXITBIT::Default.
        // Unverified lead from XiPackets. Does the reference derive the
        // Home exit bit from the zone?
        let f = s.open_mh_destinations(&room(0, 0), None);
        match pick(&mut s, &f, HOME_ROW) {
            Advance::Exit(kind) => assert_eq!(kind.wire_pair(), (0, 0)),
            _ => panic!("Home row must be a terminal exit"),
        }

        let f = s.open_mh_destinations(&room(0, 1), Some(true));
        assert!(!f.choices.iter().any(|c| c.starts_with("Mog Garden")));
    }

    /// A chosen exit leaves no menu to answer, so a second confirm cannot
    /// send a second exit.
    #[test]
    fn an_exit_answers_the_menu_once() {
        let mut s = LocalMenuSession::new();
        let f = s.open_mh_destinations(&room(0, 1), Some(true));
        assert!(matches!(pick(&mut s, &f, HOME_ROW), Advance::Exit(_)));
        assert!(matches!(pick(&mut s, &f, HOME_ROW), Advance::Close));
    }

    #[test]
    fn change_floors_row_direction_and_gating() {
        let mut s = LocalMenuSession::new();

        let f = s.open_mh_destinations(&room(ServerLoginMyroom::SUB_MAP_2F, 1), None);
        match pick(&mut s, &f, CHANGE_FLOORS_ROW) {
            Advance::Exit(kind) => assert_eq!(kind.wire_pair(), (1, 126), "2F goes down"),
            _ => panic!("2F must always show Change floors."),
        }

        let f = s.open_mh_destinations(&room(0, 1), Some(true));
        match pick(&mut s, &f, CHANGE_FLOORS_ROW) {
            Advance::Exit(kind) => assert_eq!(kind.wire_pair(), (1, 125), "1F goes up"),
            _ => panic!("unlocked 1F must show Change floors."),
        }

        let f = s.open_mh_destinations(&room(0, 1), None);
        assert!(
            matches!(pick(&mut s, &f, CHANGE_FLOORS_ROW), Advance::Frame(_)),
            "an unknown 2F unlock sends nothing (server rejection is silent)"
        );
        s.clear();
    }

    #[test]
    fn district_submenu_maps_slots_to_city_exits() {
        let mut s = LocalMenuSession::new();
        let f = s.open_mh_destinations(&room(0, 3), None);
        let root_serial = f.query_serial;
        let f = match pick(&mut s, &f, SELECT_AREA_ROW) {
            Advance::Frame(f) => f,
            _ => panic!("area row opens the district submenu"),
        };
        assert_ne!(
            f.query_serial, root_serial,
            "the lists differ as frames, so the cursor resets"
        );
        assert_eq!(
            f.choices,
            vec![
                "Windurst Waters",
                "Windurst Walls",
                "Port Windurst",
                "Windurst Woods",
                MOG_GARDEN_ROW,
            ]
        );
        assert_eq!(f.prompt.as_deref(), Some(WHERE_TO_PROMPT));
        assert_eq!(f.default_choice, Some(0), "the second list opens on row 1");
        let back = s.pop().expect("Escape returns to the first list");
        let row = back.default_choice.expect("the cursor row is named") as usize;
        assert_eq!(
            back.choices[row], SELECT_AREA_ROW,
            "the first list returns on the row that opened the second"
        );
        let f = match pick(&mut s, &back, SELECT_AREA_ROW) {
            Advance::Frame(f) => f,
            _ => panic!("area row reopens the district submenu"),
        };
        assert_eq!(colour_code(&f, 4), Some(DIALOG_COLOR_UNAVAILABLE));
        assert!(colour_code(&f, 0).is_none());
        assert!(
            matches!(
                pick(&mut s, &f, MOG_GARDEN_ROW),
                Advance::Refused {
                    entry: NOT_READY_FOR_MOG_GARDENS,
                    ..
                }
            ),
            "the dim row names why and stays"
        );
        match pick(&mut s, &f, "Windurst Walls") {
            Advance::Exit(kind) => assert_eq!(kind.wire_pair(), (3, 2)),
            _ => panic!("district row must be a terminal exit"),
        }
    }

    /// Pins every district row's label → (MyRoomExitBit, MyRoomExitMode) pair to
    /// LSB's destination-zone formulas — row order IS the destination, including
    /// the three irregular ones (Jeuno's Ru'Lude-first base, Whitegate's split
    /// Al Zahbi/Whitegate base, Adoulin's mode-2 Eastern special case)
    /// (vendor/server/src/map/packets/c2s/0x05e_maprect.cpp GP_CLI_COMMAND_MAPRECT::process + zone.h) —
    /// plus the `from_bit_slot` inverse and membership in the PacketValidator
    /// oneOf enums (0x05e_maprect.h GP_CLI_COMMAND_MAPRECT_MYROOMEXITBIT), whose rejection is a silent drop.
    #[test]
    fn district_rows_match_lsb_destination_zone_formulas() {
        let expected: &[(u8, &[(&str, u8)])] = &[
            (
                1,
                &[
                    ("Southern San d'Oria", 1),
                    ("Northern San d'Oria", 2),
                    ("Port San d'Oria", 3),
                ],
            ),
            (
                2,
                &[
                    ("Bastok Mines", 1),
                    ("Bastok Markets", 2),
                    ("Port Bastok", 3),
                ],
            ),
            (
                3,
                &[
                    ("Windurst Waters", 1),
                    ("Windurst Walls", 2),
                    ("Port Windurst", 3),
                    ("Windurst Woods", 4),
                ],
            ),
            (
                4,
                &[
                    ("Ru'Lude Gardens", 1),
                    ("Upper Jeuno", 2),
                    ("Lower Jeuno", 3),
                    ("Port Jeuno", 4),
                ],
            ),
            (5, &[("Al Zahbi", 1), ("Aht Urhgan Whitegate", 2)]),
            (9, &[("Western Adoulin", 1), ("Eastern Adoulin", 2)]),
        ];
        const VALID_BITS: std::ops::RangeInclusive<u8> = 0..=9;
        const VALID_MODES: [u8; 8] = [0, 1, 2, 3, 4, 125, 126, 127];

        for &(bit, rows) in expected {
            let mut s = LocalMenuSession::new();
            let f = s.open_mh_destinations(&room(0, bit), None);
            let f = match pick(&mut s, &f, SELECT_AREA_ROW) {
                Advance::Frame(f) => f,
                _ => panic!("area row opens the district submenu"),
            };
            let labels: Vec<&str> = rows.iter().map(|&(l, _)| l).collect();
            assert_eq!(
                f.choices[..rows.len()],
                labels[..],
                "row order is the destination for bit {bit}"
            );
            s.clear();

            for &(label, slot) in rows {
                let f = s.open_mh_destinations(&room(0, bit), None);
                let f = match pick(&mut s, &f, SELECT_AREA_ROW) {
                    Advance::Frame(f) => f,
                    _ => panic!("area row opens the district submenu"),
                };
                let kind = match pick(&mut s, &f, label) {
                    Advance::Exit(kind) => kind,
                    _ => panic!("`{label}` must be a terminal exit"),
                };
                assert_eq!(kind.wire_pair(), (bit, slot), "{label}");
                assert_eq!(
                    MogHouseExit::from_bit_slot(bit, slot).wire_pair(),
                    (bit, slot),
                    "from_bit_slot must invert wire_pair for {label}"
                );
                let (b, m) = kind.wire_pair();
                assert!(VALID_BITS.contains(&b), "{label} bit {b} out of enum");
                assert!(VALID_MODES.contains(&m), "{label} mode {m} out of enum");
            }
        }
    }

    #[test]
    fn exit_bit_zero_hides_area_row() {
        let mut s = LocalMenuSession::new();
        let f = s.open_mh_destinations(&room(0, 0), None);
        assert!(!f.choices.iter().any(|c| c == SELECT_AREA_ROW));
        assert!(f.choices.iter().any(|c| c == STAY_ROW));
        s.clear();
    }

    fn level_of(frame: &DialogState) -> Option<MogHouseMenuLevel> {
        MogHouseMenuLevel::ALL
            .into_iter()
            .find(|level| Some(level.prompt()) == frame.prompt.as_deref())
    }

    pub(super) fn open_chooser(s: &mut LocalMenuSession, info: JobInfoState) -> DialogState {
        let root = s.open_mog_menu(Some(info));
        match pick(s, &root, CHANGE_JOBS_ROW) {
            Advance::JobsOpened { frame, .. } => frame,
            other => panic!("Change Jobs opens the chooser: {other:?}"),
        }
    }

    fn colour_code(frame: &DialogState, row: usize) -> Option<u8> {
        frame.choice_colors.get(row)?.first().map(|run| run.code)
    }

    #[test]
    fn the_chooser_lists_main_and_support_without_cancel() {
        let mut s = LocalMenuSession::new();
        let f = open_chooser(&mut s, job_info());
        assert_eq!(f.choices, [MAIN_JOB_ROW, SUPPORT_JOB_ROW]);
        assert_eq!(level_of(&f), Some(MogHouseMenuLevel::JobType));
        assert!(f.choice_colors.is_empty(), "both rows are usable");
    }

    #[test]
    fn the_moogle_line_prints_in_a_mog_house_only() {
        let mut s = LocalMenuSession::new();
        let root = s.open_mog_menu(Some(job_info()));
        match pick(&mut s, &root, CHANGE_JOBS_ROW) {
            Advance::JobsOpened { line, .. } => {
                assert_eq!(line, Some("Moogle : Chaaange...job! Kupopopooo!"))
            }
            other => panic!("{other:?}"),
        }
        s.set_nomad(true);
        let root = s.open_mog_menu(Some(job_info()));
        match pick(&mut s, &root, CHANGE_JOBS_ROW) {
            Advance::JobsOpened { line, .. } => assert_eq!(line, None),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_locked_support_job_is_a_dim_row_that_refuses_enter() {
        let mut s = LocalMenuSession::new();
        let info = JobInfoState {
            sub_job_unlocked: false,
            ..job_info()
        };
        let f = open_chooser(&mut s, info);
        assert_eq!(f.choices, [MAIN_JOB_ROW, SUPPORT_JOB_ROW]);
        assert_eq!(colour_code(&f, 1), Some(JOB_RUN_DIM));
        assert_eq!(colour_code(&f, 0), None);
        match pick(&mut s, &f, SUPPORT_JOB_ROW) {
            Advance::Frame(again) => assert_eq!(again.choices, f.choices),
            other => panic!("the dim row keeps the chooser: {other:?}"),
        }
        assert!(s.active());
    }

    #[test]
    fn the_job_grid_has_22_cells_two_wide_with_locked_cells_unknown() {
        let mut s = LocalMenuSession::new();
        let f = open_chooser(&mut s, job_info());
        let grid = match pick(&mut s, &f, MAIN_JOB_ROW) {
            Advance::Frame(f) => f,
            other => panic!("Main Job opens the grid: {other:?}"),
        };
        assert_eq!(level_of(&grid), Some(MogHouseMenuLevel::JobGrid));
        assert_eq!(grid.choices.len(), 22);
        let shape = grid.grid.as_ref().expect("a grid");
        assert_eq!((shape.cols, shape.rows), (2, 11));
        assert_eq!(shape.cells.len(), 22);
        assert!(shape.cells.iter().all(|cell| cell.choice.is_some()));
        assert_eq!(grid.choices[0], "Warrior L.75");
        assert_eq!(grid.choices[1], "???", "Monk is not unlocked");
        assert_eq!(grid.choices[2], "White Mage L.37");
        assert_eq!(grid.choices[3], "Black Mage L.0");
        assert!(grid.choices[4..].iter().all(|c| c == "???"));
        assert_eq!(colour_code(&grid, 0), Some(JOB_RUN_MAIN_LEVEL));
        assert_eq!(colour_code(&grid, 2), Some(JOB_RUN_SUB_LEVEL));
        let run = grid.choice_colors[0][0];
        assert_eq!(
            &grid.choices[0][run.start as usize..run.end as usize],
            "L.75"
        );
    }

    #[test]
    fn a_locked_cell_refuses_enter() {
        let mut s = LocalMenuSession::new();
        let f = open_chooser(&mut s, job_info());
        let grid = match pick(&mut s, &f, MAIN_JOB_ROW) {
            Advance::Frame(f) => f,
            other => panic!("{other:?}"),
        };
        match s.advance(Some(1)) {
            Advance::Frame(again) => assert_eq!(again.choices, grid.choices),
            other => panic!("a locked cell keeps the grid: {other:?}"),
        }
        assert!(s.active());
    }

    #[test]
    fn a_job_pick_changes_the_job_and_returns_to_the_chooser() {
        let mut s = LocalMenuSession::new();
        let f = open_chooser(&mut s, job_info());
        let f = match pick(&mut s, &f, MAIN_JOB_ROW) {
            Advance::Frame(f) => f,
            other => panic!("{other:?}"),
        };
        let chooser_serial = f.query_serial - 1;
        match pick(&mut s, &f, "Black Mage") {
            Advance::ChangeJob {
                main_job,
                sub_job,
                frame,
            } => {
                assert_eq!(frame.query_serial, chooser_serial);
                assert_eq!((main_job, sub_job), (Some(4), None));
                assert_eq!(frame.choices, [MAIN_JOB_ROW, SUPPORT_JOB_ROW]);
            }
            other => panic!("job pick must yield ChangeJob: {other:?}"),
        }
        assert!(s.active(), "the menu stays open while the server answers");
        assert!(
            matches!(s.back(), Back::Frame(root) if level_of(&root) == Some(MogHouseMenuLevel::Root)),
            "one Escape leaves the chooser for the Mog Menu"
        );
    }

    #[test]
    fn a_support_pick_fills_the_support_job_only() {
        let mut s = LocalMenuSession::new();
        let f = open_chooser(&mut s, job_info());
        let f = match pick(&mut s, &f, SUPPORT_JOB_ROW) {
            Advance::Frame(f) => f,
            other => panic!("{other:?}"),
        };
        match pick(&mut s, &f, "Black Mage") {
            Advance::ChangeJob {
                main_job, sub_job, ..
            } => assert_eq!((main_job, sub_job), (None, Some(4))),
            other => panic!("support pick must yield ChangeJob: {other:?}"),
        }
    }

    #[test]
    fn the_next_grid_shows_the_levels_the_server_confirmed() {
        let mut s = LocalMenuSession::new();
        let f = open_chooser(&mut s, job_info());
        let grid = match pick(&mut s, &f, MAIN_JOB_ROW) {
            Advance::Frame(f) => f,
            other => panic!("{other:?}"),
        };
        match pick(&mut s, &grid, "Black Mage") {
            Advance::ChangeJob { frame, .. } => assert_eq!(frame.choices.len(), 2),
            other => panic!("{other:?}"),
        }
        s.set_job_info(Some(JobInfoState {
            mjob_no: 4,
            ..job_info()
        }));
        let grid = match pick(&mut s, &f, MAIN_JOB_ROW) {
            Advance::Frame(f) => f,
            other => panic!("{other:?}"),
        };
        assert_eq!(colour_code(&grid, 0), None, "Warrior is no longer main");
        assert_eq!(colour_code(&grid, 3), Some(JOB_RUN_MAIN_LEVEL));
    }

    /// Top-level order from a private-server client observed 2026-07-17
    /// (untracked note 2026-07-17-moghouse-menu.md): an unverified lead rather
    /// than a pinned-executable record.
    #[test]
    fn mog_menu_matches_retail_order() {
        let mut s = LocalMenuSession::new();
        let f = s.open_mog_menu(None);
        assert_eq!(
            f.choices,
            vec![
                STORAGE_ROW,
                DELIVERY_BOX_ROW,
                CHANGE_JOBS_ROW,
                GARDENING_ROW,
                LAYOUT_ROW,
                OPEN_MOG_HOUSE_ROW,
                REMODEL_ROW,
            ]
        );
        s.clear();
    }

    #[test]
    fn nomad_root_lists_only_the_three_services() {
        let mut s = LocalMenuSession::new();
        s.set_nomad(true);
        let f = s.open_mog_menu(None);
        assert_eq!(
            f.choices,
            vec![STORAGE_ROW, DELIVERY_BOX_ROW, CHANGE_JOBS_ROW]
        );
        s.set_nomad(false);
        assert_eq!(s.open_mog_menu(None).choices.len(), 7);
        s.clear();
    }

    /// The native viewer draws the Storage list, so the Storage row closes
    /// the Mog Menu and hands over (docs/moogle-storage-observations.md).
    #[test]
    fn the_storage_row_closes_the_menu_and_hands_over() {
        let mut s = LocalMenuSession::new();
        let f = s.open_mog_menu(None);
        assert!(matches!(
            pick(&mut s, &f, STORAGE_ROW),
            Advance::OpenStorageList
        ));
        assert!(!s.active(), "the Storage row closes the menu");
        assert!(!s.has_levels());
    }

    #[test]
    fn delivery_rows_open_their_boxes() {
        // The Delivery Box row opens a Receive/Send chooser (Receive default),
        // each row starting the open flow for its box.
        for (row, expected) in [
            (RECEIVE_ROW, DeliveryBoxNo::Incoming),
            (SEND_ROW, DeliveryBoxNo::Outgoing),
        ] {
            let mut s = LocalMenuSession::new();
            let f = s.open_mog_menu(None);
            let sub = match pick(&mut s, &f, DELIVERY_BOX_ROW) {
                Advance::Frame(f) => f,
                _ => panic!("Delivery Box opens the Receive/Send chooser"),
            };
            assert_eq!(sub.prompt.as_deref(), Some(DELIVERY_PROMPT));
            assert_eq!(sub.choices, vec![RECEIVE_ROW, SEND_ROW]);
            assert_eq!(level_of(&sub), Some(MogHouseMenuLevel::DeliveryChooser));
            assert_eq!(sub.choices[0], RECEIVE_ROW, "Receive is the default row");
            match pick(&mut s, &sub, row) {
                Advance::DeliveryOpen { box_no } => assert_eq!(box_no, expected),
                _ => panic!("`{row}` must start the open flow"),
            }
            s.suspend();
            assert!(!s.active(), "protocol takes over until the flow settles");
            assert!(s.has_levels(), "and the submenu waits to be returned to");
        }
    }

    fn incoming_item(from: &str) -> DeliveryItem {
        DeliveryItem {
            item_no: 4869,
            quantity: 2,
            counterpart: Some(from.to_string()),
            stat: pbx::stat::INCOMING,
            sale: None,
        }
    }

    #[test]
    fn delivery_box_menu_lists_slots_and_slot_actions() {
        let mut slots: [Option<DeliveryItem>; pbx::SLOT_COUNT] = Default::default();
        slots[1] = Some(incoming_item("Atti"));
        slots[4] = Some(incoming_item("AH-Jeuno"));

        let mut s = LocalMenuSession::new();
        let f = s.open_delivery_box(DeliveryBoxNo::Incoming, &slots);
        assert_eq!(f.prompt.as_deref(), Some(RECEIVE_PANEL_PROMPT));
        assert_eq!(
            f.choices.len(),
            pbx::SLOT_COUNT + 1,
            "all 8 slots focusable (even empty) + Cancel"
        );
        assert!(f.choices[0].ends_with(EMPTY_SLOT_SUFFIX));
        assert!(f.choices[1].contains("from Atti"));

        let sub = match pick(&mut s, &f, &f.choices[1].clone()) {
            Advance::Frame(f) => f,
            _ => panic!("occupied slot opens its action submenu"),
        };
        assert_eq!(
            sub.choices,
            vec![TAKE_ROW, DROP_ROW, RETURN_ROW, CANCEL_ROW],
            "retail Take / Drop / Return order"
        );
        match pick(&mut s, &sub, TAKE_ROW) {
            Advance::DeliveryTake { box_no, slot } => {
                assert_eq!(box_no, DeliveryBoxNo::Incoming);
                assert_eq!(slot, 1);
            }
            _ => panic!("Take must start the Accept→Get chain"),
        }

        // AH mail: Return is disabled (sender prefix rule).
        let f = s.open_delivery_box(DeliveryBoxNo::Incoming, &slots);
        let sub = match pick(&mut s, &f, &f.choices[4].clone()) {
            Advance::Frame(f) => f,
            _ => panic!(),
        };
        assert!(!sub.choices.iter().any(|c| c == RETURN_ROW));

        // Back returns to the box menu without touching the server.
        match pick(&mut s, &sub, CANCEL_ROW) {
            Advance::Frame(back) => assert_eq!(back.choices, f.choices),
            _ => panic!("slot Cancel must return to the box menu"),
        }
    }

    #[test]
    fn outbox_slot_actions_depend_on_sent_state() {
        let mut slots: [Option<DeliveryItem>; pbx::SLOT_COUNT] = Default::default();
        slots[0] = Some(DeliveryItem {
            stat: pbx::stat::STAGED,
            ..incoming_item("Atti")
        });
        slots[2] = Some(DeliveryItem {
            stat: pbx::stat::SENT,
            ..incoming_item("Atti")
        });

        let mut s = LocalMenuSession::new();
        let f = s.open_delivery_box(DeliveryBoxNo::Outgoing, &slots);
        // choices[0] is the recipient row; slot rows follow (empty slots
        // included, so slot N maps to choice N+1).
        assert!(f.choices[0].starts_with(RECIPIENT_ROW_PREFIX));
        assert!(f.choices[1].ends_with("(preparing)"));
        assert!(f.choices[2].ends_with(EMPTY_SLOT_SUFFIX));
        assert!(f.choices[3].ends_with("(sent)"));

        let sub = match pick(&mut s, &f, &f.choices[1].clone()) {
            Advance::Frame(f) => f,
            _ => panic!(),
        };
        assert_eq!(sub.choices, vec![SEND_ITEM_ROW, TAKE_BACK_ROW, CANCEL_ROW]);
        match pick(&mut s, &sub, SEND_ITEM_ROW) {
            Advance::Delivery {
                op: DeliveryBoxOp::Send { slot },
            } => assert_eq!(slot, 0),
            other => panic!("staged Send must dispatch, got {other:?}"),
        }

        let f = s.open_delivery_box(DeliveryBoxNo::Outgoing, &slots);
        let sub = match pick(&mut s, &f, &f.choices[3].clone()) {
            Advance::Frame(f) => f,
            _ => panic!(),
        };
        assert_eq!(sub.choices, vec![CANCEL_DELIVERY_ROW, CANCEL_ROW]);
    }

    #[test]
    fn delivery_box_cancel_closes_via_post_close() {
        let mut s = LocalMenuSession::new();
        let slots: [Option<DeliveryItem>; pbx::SLOT_COUNT] = Default::default();
        let f = s.open_delivery_box(DeliveryBoxNo::Incoming, &slots);
        match pick(&mut s, &f, CANCEL_ROW) {
            Advance::Delivery {
                op: DeliveryBoxOp::PostClose { box_no },
            } => assert_eq!(box_no, DeliveryBoxNo::Incoming),
            other => panic!("box Cancel must PostClose, got {other:?}"),
        }
        assert!(!s.active());
    }

    #[test]
    fn dismiss_and_out_of_range_close() {
        let mut s = LocalMenuSession::new();
        let f = s.open_mog_menu(None);
        assert!(matches!(s.advance(None), Advance::Close));
        assert!(!s.active());

        let f2 = s.open_mog_menu(None);
        assert_eq!(f.choices, f2.choices);
        assert!(matches!(s.advance(Some(99)), Advance::Close));
        assert!(!s.active());
    }
}
