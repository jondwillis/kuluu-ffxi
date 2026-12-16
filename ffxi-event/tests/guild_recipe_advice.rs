//! Ramua's synthesis advice (zone 231 event 625) as the pinned reference
//! presents it (docs/craft-commerce-paired-observations-20261128.json, case
//! `recipe-advice`): the rank question, the recipe list after the 0x8C list
//! request, then the advice lines after the detail request. The test answers
//! each c2s 0x058 request with the s2c 0x031 reply a server sends for the
//! reference fixture (Woodworking 8, Amateur). Skips without a retail DAT
//! install (set FFXI_DAT_PATH to the reference game install).

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::SceneAction;
use ffxi_event::{DialogFrame, DialogRunner, DialogStep, RecipeReply, RecipeRequest};

const NORTHERN_SAN_DORIA: u16 = 231;
const RAMUA_EVENT: u16 = 625;
const MAX_PARKS: usize = 200;

const BANQUET_TABLE: u16 = 3653;
const FLUTE: u16 = 17345;
const EARTH_CRYSTAL: u16 = 4099;
const BANQUET_TABLE_MATERIALS: [u16; 3] = [3553, 3554, 3555];

fn load() -> Option<(EventDat, StringDat)> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(
            NORTHERN_SAN_DORIA,
        ))
        .ok()?;
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()?;
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(NORTHERN_SAN_DORIA))
        .ok()?;
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).ok()?).ok()?;
    Some((dat, strings))
}

/// The reply a server sends for one request: the Amateur list holds banquet
/// tables and flutes; the banquet table needs an earth crystal and one of each
/// kit part (vendor/server/sql/synth_recipes.sql, recipe 1).
fn reply_to(request: &RecipeRequest) -> RecipeReply {
    let mut body = [0; 16];
    match request.mode {
        2 => {
            body[..2].copy_from_slice(&[BANQUET_TABLE, FLUTE]);
            RecipeReply {
                body,
                mode: 2,
                ..RecipeReply::default()
            }
        }
        3 => {
            body[..3].copy_from_slice(&BANQUET_TABLE_MATERIALS);
            body[8..11].copy_from_slice(&[1, 1, 1]);
            RecipeReply {
                head: [BANQUET_TABLE, 0, 0, 0, EARTH_CRYSTAL, 0],
                body,
                mode: 3,
                next: 0,
            }
        }
        mode => panic!("unexpected recipe request mode {mode}"),
    }
}

struct Driver {
    runner: DialogRunner,
    requests: Vec<RecipeRequest>,
}

impl Driver {
    /// Run to the next frame, answering each recipe request as the server would.
    fn next(&mut self, choice: Option<u32>, strings: &StringDat) -> DialogStep {
        let mut step = self.runner.advance(choice, strings);
        for _ in 0..MAX_PARKS {
            for action in self.runner.take_scene_actions() {
                if let SceneAction::RecipeRequest(request) = action {
                    self.runner.apply_recipe_reply(&reply_to(&request));
                    self.requests.push(request);
                }
            }
            step = match step {
                DialogStep::Waiting => self.runner.tick(1.0 / 30.0, strings),
                DialogStep::AwaitServerAck(_) => self.runner.ack_server(strings),
                other => return other,
            };
        }
        panic!("event 625 stalled: {step:?}");
    }

    fn frame(&mut self, choice: Option<u32>, strings: &StringDat) -> DialogFrame {
        match self.next(choice, strings) {
            DialogStep::Frame(frame) => *frame,
            other => panic!("expected a frame, got {other:?}"),
        }
    }

    /// Dismiss message frames until a selection opens.
    fn selection(&mut self, choice: Option<u32>, strings: &StringDat) -> DialogFrame {
        let mut frame = self.frame(choice, strings);
        while frame.choices.is_empty() {
            frame = self.frame(None, strings);
        }
        frame
    }
}

fn row(frame: &DialogFrame, label: &str) -> u32 {
    frame
        .choices
        .iter()
        .position(|c| c == label)
        .unwrap_or_else(|| panic!("no {label} row in {:?}", frame.choices)) as u32
}

#[test]
fn recipe_list_and_advice_follow_the_reference_order() {
    let Some((dat, strings)) = load() else {
        return;
    };
    let block = dat
        .blocks
        .iter()
        .find(|b| b.event_entry_exact(RAMUA_EVENT).is_some())
        .expect("a block owns Ramua's event");
    // oldImageSupportOnTrigger: skill cap 10, real skill 8, free support NPC
    // (message parameter 2), Guild_Member 2 (Woodworking), some gil, no image active.
    let params = vec![10, 8, 2, 2, 1000, 0, 0, 0];
    let runner = DialogRunner::start(block, RAMUA_EVENT, 0, params).unwrap();
    let mut driver = Driver {
        runner,
        requests: Vec::new(),
    };
    let request = driver.selection(None, &strings);
    assert_eq!(request.text, "Request...?");
    let ranks = driver.selection(
        Some(row(&request, "Information on synthesis materials.")),
        &strings,
    );
    assert_eq!(ranks.text, "Which rank of synthesis do you ask about?");
    assert_eq!(ranks.choices, ["Never mind.", "Amateur."]);
    assert!(driver.requests.is_empty(), "no request before the rank");

    let recipes = driver.selection(Some(row(&ranks, "Amateur.")), &strings);
    assert_eq!(
        driver.requests,
        [RecipeRequest {
            skill: 1,
            level: 8,
            mode: 2,
            param2: 16,
            ..RecipeRequest::default()
        }],
        "the Amateur list request: Woodworking, level 8, rank 0, first page"
    );
    assert_eq!(recipes.text, "Which synthesis recipe do you ask about?");
    // The host names the items from the parameters: None, Banquet tables, Flutes.
    assert_eq!(
        recipes.choices,
        [
            "None.",
            "{Capitalize}{ItemPlural}{Item:0}.",
            "{Capitalize}{ItemPlural}{Item:1}."
        ]
    );
    assert_eq!(
        recipes.params[..2],
        [i32::from(BANQUET_TABLE), i32::from(FLUTE)]
    );

    let offer = driver.frame(Some(1), &strings);
    assert_eq!(
        driver.requests[1],
        RecipeRequest {
            skill: 1,
            level: 8,
            mode: 3,
            ..RecipeRequest::default()
        },
        "the detail request names list row 0"
    );
    assert_eq!(
        offer.text,
        "Yes. Why not try {ItemArticle:0} {Item:0}?\nIt requires..."
    );
    assert_eq!(offer.params[0], i32::from(BANQUET_TABLE));

    let needs = driver.frame(None, &strings);
    assert_eq!(
        needs.text,
        "Necessary skills: Woodworking   \nNecessary crystal: {Capitalize}{Item:4}\nNecessary items:"
    );
    assert_eq!(needs.params[4], i32::from(EARTH_CRYSTAL));

    let items = driver.frame(None, &strings);
    assert_eq!(
        items.text,
        "{Num:4} x {ItemNumber:4}{Item:0}\n{Num:5} x {ItemNumber:5}{Item:1}\n{Num:6} x {ItemNumber:6}{Item:2}"
    );
    assert_eq!(items.params[..3], BANQUET_TABLE_MATERIALS.map(i32::from));
    assert_eq!(items.params[4..7], [1, 1, 1]);

    let tip = driver.frame(None, &strings);
    assert!(tip
        .text
        .starts_with("I heard that if you travel to the forest"));
    assert!(matches!(
        driver.next(None, &strings),
        DialogStep::Ended { end_para: 0 }
    ));
}
