//! Client-side fishing mini-game state machine.
//!
//! Drives the FFXI fishing protocol from the player's side: cast → wait for a bite →
//! fight the fish → report the outcome → release. The wire contract is the c2s 0x110
//! GP_CLI_COMMAND_FISHING_2 modes and the s2c 0x037 animation byte / 0x115 fish stats.
//!
//! Native fight state uses decoded 0x115 parameters and reports requests to the server.
//! Historical policy source: research/xim FishingAttemptInstance.kt / ActorSubStates.kt.
//! Confirm and pre-confirm inputs follow `docs/fishing-input-observations.md`.
//! Recovery arithmetic follows `docs/fishing-recovery-arithmetic.md`.
//! Status and early bite packet rules follow `docs/fishing-packet-state-observations.md`.
//! Prompt selection and scoring follow `docs/fishing-direction-observations.md`.
//! `docs/fishing-contract-audit.json` maps each contract to its evidence. Timing, packet
//! interleavings, and input branches it does not record remain unverified.
//! Historical citations do not establish reference fidelity.
//!
//! References:
//! - research/XiPackets/world/client/0x0110 (request modes + para/para2 encoding)
//! - research/XiPackets/world/server/0x0115 (fish stat semantics)
//! - vendor/server/src/map/utils/fishingutils.cpp (StartFishing / FishingAction)

use crate::state::{FishParams, FishingArrow, FishingInput, FishingMode};
use ffxi_proto::decode::animation::{fishing_phase, DEATH, FISHING_START, FISHING_START_OLD};
use std::time::Duration;

// Lengths, in 60 Hz ticks, of the result routines `fsh2` to `fsh6`. All seven fishing DATs
// (eight races, Hume M `ROM/90/15.DAT`) carry the same lengths. The reference queues Release
// (c2s 0x110 mode 4) once the result's routine stops playing, and the request leaves with the
// next periodic datagram (`docs/fishing-release-rule-survey-131d-w257-20261206.json`). The
// send hold and the server turnaround follow the routine, so neither is added here.

/// `fsh2`, caught fish (status 58, phase 2).
const CAUGHT_ROUTINE_TICKS: u16 = 292;

/// `fsh3`, rod break (status 59, phase 3).
const ROD_BREAK_ROUTINE_TICKS: u16 = 248;

/// `fsh4`, line break (status 60, phase 4).
const LINE_BREAK_ROUTINE_TICKS: u16 = 248;

/// `fsh5`, monster (status 61, phase 5).
const MONSTER_ROUTINE_TICKS: u16 = 198;

/// `fsh6`, no bite, give up and timeout (status 62, phase 6).
const STOP_ROUTINE_TICKS: u16 = 164;

/// The reference's routine ends this long after the result status plus the routine length.
/// Its status 62 Release leaves no earlier than 2.95 s after the status, and passes over a
/// datagram sent at 2.91 s (`docs/fishing-status62-release-lag-implement-d433-w81-20261225.json`).
const ROUTINE_END_LAG_TICKS: u16 = 10;

/// Seconds from a result animation phase to the Release request.
fn finish_delay(phase: u8) -> f32 {
    let ticks = match phase {
        2 => CAUGHT_ROUTINE_TICKS,
        3 => ROD_BREAK_ROUTINE_TICKS,
        4 => LINE_BREAK_ROUTINE_TICKS,
        5 => MONSTER_ROUTINE_TICKS,
        _ => STOP_ROUTINE_TICKS,
    };
    f32::from(ticks + ROUTINE_END_LAG_TICKS) / f32::from(TICKS_PER_SECOND)
}

/// Hook wait drawn when a fishing start carries no delay: 900 to 1500 ticks.
const DEFAULT_HOOK_TICKS_MIN: u16 = 900;
const DEFAULT_HOOK_TICKS_SPAN: u16 = 601;
const TICKS_PER_SECOND: u16 = 60;

/// Input lockout at the start of the bite wait: 180 ticks
/// (`docs/fishing-gap-research-20261202.md` rules 7 to 10).
const WAIT_INPUT_LOCKOUT_SECS: f32 = 3.0;

/// EndMiniGame `para` for a force-exit: Esc in the fight, or lost water.
const FORCE_EXIT_PARA: i32 = 200;

/// EndMiniGame `para` for a reel-in or cancel during the bite wait.
const EARLY_REEL_PARA: i32 = 201;

/// Release of a give-up that no result status answers. A give-up that is not an answer to the
/// fight goes straight to the release phase in the reference, which released 24 frames of the
/// 30 FPS baseline after mode 3. A result status inside that time holds Release for its routine
/// (`docs/fishing-packet-state-observations.md`, Release after a give-up).
const UNANSWERED_RELEASE_TICKS: u16 = 48;

/// Warn once while the remaining budget is positive and below this threshold.
const TIMEOUT_WARN_SECS: f32 = 7.0;

/// Ticks from the start of an arrow's window until the arrow is drawn. The window accepts input
/// from its first tick. The reference shows an unpressed arrow for its window minus 6 ticks and
/// removes it when the window ends
/// (`docs/fishing-arrow-visible-span-paired-observations-20261205.json`).
const ARROW_DRAW_DELAY_TICKS: i32 = 6;

/// Whether a self status byte clears the fishing busy flag. The reference clears it on
/// combined statuses 1-62 except 6 and 51-53
/// (`docs/fishing-cast-busy-observations.md`).
fn clears_fishing_busy(status: u8) -> bool {
    matches!(status, 1..=62) && !matches!(status, 6 | 51..=53)
}

/// Non-fishing statuses on which the reference returns before its status table, so the phase
/// stays as it is (`docs/fishing-packet-state-observations.md`, Status rule). The fishing
/// statuses among them are already excluded by [`fishing_phase`].
fn keeps_fishing_phase(status: u8) -> bool {
    matches!(status, 6 | 51..=53)
}

/// Statuses that end fishing only behind a second, unidentified reference flag.
const RELEASE_FLAG_STATUSES: std::ops::RangeInclusive<u8> = 1..=4;

/// One thing the machine wants the surrounding runtime to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FishingOut {
    /// Send the start action (c2s 0x1A, ActionID Fish) targeting self.
    StartCast,
    /// Send a c2s 0x110 GP_CLI_COMMAND_FISHING_2 with these fields.
    Request {
        mode: FishingMode,
        para: i32,
        para2: i32,
    },
    /// The fight began with this fish.
    FightStarted { fish: FishParams },
    /// Publish the current mini-game HUD/pose view.
    Progress {
        fish_hp: u16,
        arrow: Option<FishingArrow>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum FightSub {
    Setup,
    Center {
        accumulated: i32,
        settled: i32,
    },
    /// `window` is the full prompt length and `remaining` what is left of it, both in 60 Hz ticks.
    Arrow {
        window: i32,
        remaining: i32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Fight {
    fish: FishParams,
    fish_hp: i32,
    pending_response: Option<ArrowResponse>,
    pending_confirm: bool,
    elapsed: f32,
    sub: FightSub,
    timeout_warned: bool,
    next_arrow_left: bool,
    arrow_golden: bool,
}

impl Fight {
    fn time_limit(&self) -> f32 {
        f32::from(self.fish.time)
    }

    fn remaining_time(&self) -> f32 {
        (self.time_limit() - self.elapsed).max(0.0)
    }

    fn current_arrow(&self) -> Option<FishingArrow> {
        let drawn = matches!(
            self.sub,
            FightSub::Arrow { window, remaining }
                if remaining > 0 && window - remaining >= ARROW_DRAW_DELAY_TICKS
        );
        (self.fish_hp > 0 && drawn).then_some(FishingArrow {
            left: self.next_arrow_left,
            golden: self.arrow_golden,
        })
    }

    fn hp_u16(&self) -> u16 {
        self.fish_hp as u16
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ArrowResponse {
    Correct,
    Wrong,
    Center,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct RecoveryClock {
    submillisecond_nanos: u32,
    subtick_units: u32,
}

impl RecoveryClock {
    fn advance(&mut self, elapsed: Duration) -> i32 {
        let nanos = elapsed.as_nanos() + u128::from(self.submillisecond_nanos);
        let millis = nanos / 1_000_000;
        self.submillisecond_nanos = (nanos % 1_000_000) as u32;
        // The original timer substitutes one millisecond for a zero measurement.
        let units = millis.max(1) * 60 + u128::from(self.subtick_units);
        self.subtick_units = (units % 1000) as u32;
        // Excess whole ticks are discarded; fractional elapsed time survives the cap.
        (units / 1000).min(4) as i32
    }
}

/// Baseline prompt units use the four-update mean, independently of recovery ticks.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct PromptClock {
    frames: [f64; 4],
    next: usize,
}

impl PromptClock {
    fn advance(&mut self, elapsed: Duration) -> i32 {
        self.frames[self.next] = elapsed.as_secs_f64() * 60.0;
        self.next = (self.next + 1) % self.frames.len();
        (self.frames.iter().sum::<f64>() * 0.25)
            .trunc()
            .clamp(2.0, 20.0) as i32
    }
}

/// SplitMix64 supplies portable local draws; the original shared seed and sequence remain unverified.
#[derive(Debug, Clone)]
struct PromptRandom {
    state: u64,
}

impl PromptRandom {
    fn draw(&mut self) -> u16 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((value ^ (value >> 31)) >> 49) as u16
    }
}

fn fallback_seed() -> u64 {
    thread_local! {
        static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    NEXT.with(|next| {
        let seed = next.get().wrapping_add(1);
        next.set(seed);
        seed
    })
}

fn golden_threshold(first: u16, second: u16) -> u32 {
    u32::from((first % 51).max(1)) + u32::from((second % 51).max(1))
}

fn prompt_duration(delay: u16, draw: u16, golden: bool) -> i32 {
    let ordinary = 10 * (u32::from(draw) % (2 * u32::from(delay.max(1))) + 2);
    if golden {
        // Preserve the stored binary32 coefficient without rounding the product to binary32.
        (f64::from(ordinary) * f64::from(0.7_f32)).trunc() as i32
    } else {
        ordinary as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Idle,
    /// Sent the start action; awaiting the server's FISHING_START confirmation. The
    /// reference has no cast timeout, so only an explicit server or lifecycle event ends it
    /// (`docs/fishing-cast-busy-observations.md`).
    Casting,
    /// Cast confirmed; counting the hook delay down before requesting a hook check.
    Waiting {
        remaining: f32,
        /// What is left of the input lockout.
        lockout: f32,
        /// Confirm was pressed during the lockout. It ends the cast once the lockout
        /// is over, and the hook wait stops counting down.
        early_reel: bool,
    },
    /// Sent mode 2 (CheckHook); awaiting 0x115 (bite) or a STOP animation (nothing).
    CheckingHook,
    /// Reeling: the local mini-game is running.
    Fighting(Fight),
    /// Sent mode 3 (EndMiniGame) from the fight; awaiting the server's resolution animation.
    /// The reference sends no Release while the status stays 57.
    Ending,
    /// Sent mode 3 for an early reel or for lost water; Release follows with or without a
    /// result animation.
    GaveUp {
        remaining: f32,
    },
    /// Resolution animation playing; counts down, then sends mode 4 (Release).
    Finishing {
        remaining: f32,
        /// The server's result phase (2..=6). Phase 5 is a monster, whose Release a
        /// server clear does not cancel.
        result: u8,
    },
    /// Sent mode 4 (Release); awaiting the server clearing the fishing animation.
    Releasing {
        result: u8,
    },
}

/// A mode 3 with no intuition value: an early reel or a force-exit
/// (`docs/fishing-packet-state-observations.md`, Release after a give-up). Historical source:
/// XiPackets 0x0110.
fn end_request(para: i32) -> FishingOut {
    FishingOut::Request {
        mode: FishingMode::EndMiniGame,
        para,
        para2: 0,
    }
}

/// Mode 4: para and para2 are both 0.
fn release_request() -> FishingOut {
    FishingOut::Request {
        mode: FishingMode::Release,
        para: 0,
        para2: 0,
    }
}

/// The fishing protocol driver. Fed server events (`on_cast`, `on_hooked`, `on_phase`),
/// player input (`input`), and time (`tick`); emits [`FishingOut`] actions.
#[derive(Debug, Clone)]
pub struct FishingMachine {
    auto_play: bool,
    state: State,
    recovery_clock: RecoveryClock,
    prompt_clock: PromptClock,
    random: PromptRandom,
    /// The last self 0x037 status, which outlives a fishing session.
    server_status: u8,
    /// The reference's fishing busy flag: set by a sent fish action and cleared only by
    /// an active status, 0x052 type 4, or a zone/disconnect teardown
    /// (`docs/fishing-cast-busy-observations.md`).
    cast_pending: bool,
    /// The first 0x115 of this cast that has not yet started a fight. The fight takes it when
    /// mode 2 goes out, and a new fish action drops it
    /// (`docs/fishing-packet-state-observations.md`, Bite packet rule).
    bite: Option<FishParams>,
}

impl FishingMachine {
    pub fn new(auto_play: bool) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let seed = {
            use rand::TryRng as _;
            rand::rngs::SysRng
                .try_next_u64()
                .unwrap_or_else(|_| fallback_seed())
        };
        #[cfg(target_arch = "wasm32")]
        let seed = fallback_seed();
        Self::with_seed(auto_play, seed)
    }

    /// Select an independent random stream, including deterministic replay and browser host seeding.
    /// This does not reproduce the original client's shared random sequence.
    pub fn with_seed(auto_play: bool, seed: u64) -> Self {
        Self {
            auto_play,
            state: State::Idle,
            recovery_clock: RecoveryClock::default(),
            prompt_clock: PromptClock::default(),
            random: PromptRandom { state: seed },
            server_status: 0,
            cast_pending: false,
            bite: None,
        }
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    /// The self fishing phase (0..=6), or `None` when idle. After a result it is the
    /// server's result phase, so a reader never takes a finished fight for a running one.
    pub fn phase(&self) -> Option<u8> {
        match self.state {
            State::Idle => None,
            State::Casting | State::Waiting { .. } | State::CheckingHook => Some(0),
            State::Fighting(_) | State::Ending | State::GaveUp { .. } => Some(1),
            State::Finishing { result, .. } | State::Releasing { result } => Some(result),
        }
    }

    /// Whether the reference fishing busy flag is set.
    pub fn is_cast_pending(&self) -> bool {
        self.cast_pending
    }

    /// Player requested `/fish`. A repeat while busy or fishing is silent.
    pub fn start(&mut self) -> Vec<FishingOut> {
        if self.cast_pending || !matches!(self.state, State::Idle | State::Casting) {
            return Vec::new();
        }
        self.state = State::Casting;
        self.cast_pending = true;
        self.bite = None;
        vec![FishingOut::StartCast]
    }

    /// Server confirmed the cast (0x037 fishing start + hook delay, in seconds). The hook
    /// wait arms only when the status changes into a fishing start; a repeat of the same
    /// status does not restart it. A change while still waiting restarts it. Call before
    /// [`Self::on_server_status`] for the same packet. With no delay the wait is drawn
    /// from 15 to 25 seconds (static reading, not observed:
    /// docs/fishing-gap-research-20261202.md item 1).
    pub fn on_cast(&mut self, hook_delay: u16) {
        if matches!(self.server_status, FISHING_START | FISHING_START_OLD)
            || !matches!(
                self.state,
                State::Casting | State::Waiting { .. } | State::Idle
            )
        {
            return;
        }
        let remaining = if hook_delay == 0 {
            let ticks = DEFAULT_HOOK_TICKS_MIN + self.random.draw() % DEFAULT_HOOK_TICKS_SPAN;
            f32::from(ticks) / f32::from(TICKS_PER_SECOND)
        } else {
            f32::from(hook_delay)
        };
        self.state = State::Waiting {
            remaining,
            lockout: WAIT_INPUT_LOCKOUT_SECS,
            early_reel: false,
        };
    }

    /// Record the status of every self 0x037, so [`Self::on_cast`] can tell a change from
    /// a repeat. An active status also clears the fishing busy flag and ends a cast that
    /// the server never confirmed. A status that leaves fishing ends the session and sends
    /// nothing.
    pub fn on_server_status(&mut self, status: u8) {
        self.server_status = status;
        if clears_fishing_busy(status) {
            self.cast_pending = false;
            if matches!(self.state, State::Casting) {
                self.state = State::Idle;
            }
        }
        if self.status_ends_fishing(status) {
            self.state = State::Idle;
            self.bite = None;
        }
    }

    /// `docs/fishing-packet-state-observations.md`, Status rule. A K.O. in the bite wait or the
    /// fight sent no packet. Statuses 1, 2 and 4 are unrecorded there, and leave them running. After mode 2 every status outside fishing ends the session.
    fn status_ends_fishing(&self, status: u8) -> bool {
        if fishing_phase(status).is_some() || keeps_fishing_phase(status) {
            return false;
        }
        match self.state {
            // No server confirmation yet, so there is no fishing status to leave.
            State::Idle | State::Casting => false,
            // The reference sends Release 3.5-3.7 s after a natural monster result although
            // the server clears the status at 2.8 s
            // (`docs/fishing-natural-61-release-retrial-survey-131d-w487-20261208.json`), so a
            // clear keeps that timer running.
            State::Finishing { result: 5, .. } => false,
            State::Waiting { .. } | State::Fighting(_) => {
                status == DEATH || !RELEASE_FLAG_STATUSES.contains(&status)
            }
            State::CheckingHook
            | State::Ending
            | State::GaveUp { .. }
            | State::Finishing { .. }
            | State::Releasing { .. } => true,
        }
    }

    /// The server released the fishing lock (s2c 0x052 EVENTUCOFF, mode Fishing): a
    /// rejected cast (no rod, no bait, no fishing spot, too soon), an interrupt, or the
    /// final release after a catch. Reset to idle from any state.
    /// vendor/server/src/map/utils/fishingutils.cpp (StartFishing / InterruptFishing).
    pub fn abort(&mut self) {
        self.state = State::Idle;
        self.cast_pending = false;
        self.bite = None;
        self.recovery_clock = RecoveryClock::default();
        self.prompt_clock = PromptClock::default();
    }

    /// The server ended fishing (s2c 0x052). A pending natural monster Release survives
    /// it, as it survives the phase clear; every other state resets as in [`Self::abort`].
    pub fn on_server_end(&mut self) {
        self.cast_pending = false;
        if !matches!(self.state, State::Finishing { result: 5, .. }) {
            self.abort();
        }
    }

    /// A fish bit (0x115). The first packet is stored in any state and later ones are ignored.
    /// The fight begins from it at once after mode 2, and otherwise when mode 2 goes out.
    pub fn on_hooked(&mut self, params: FishParams) -> Vec<FishingOut> {
        if matches!(self.state, State::Fighting(_)) {
            return Vec::new();
        }
        self.bite.get_or_insert(params);
        if matches!(self.state, State::CheckingHook) {
            self.start_fight()
        } else {
            Vec::new()
        }
    }

    fn start_fight(&mut self) -> Vec<FishingOut> {
        let Some(params) = self.bite.take() else {
            return Vec::new();
        };
        let fight = Fight {
            fish: params,
            fish_hp: i32::from(params.stamina),
            pending_response: None,
            pending_confirm: false,
            elapsed: 0.0,
            sub: FightSub::Setup,
            timeout_warned: false,
            next_arrow_left: true,
            arrow_golden: false,
        };
        let progress = FishingOut::Progress {
            fish_hp: fight.hp_u16(),
            arrow: None,
        };
        self.state = State::Fighting(fight);
        vec![FishingOut::FightStarted { fish: params }, progress]
    }

    /// The server's fishing animation byte changed (phase 0..=6). Drives the resolution →
    /// release handshake and the no-bite path. `None` changes nothing here: only the status
    /// byte tells whether a status outside fishing ends the session
    /// ([`Self::on_server_status`]).
    pub fn on_phase(&mut self, phase: Option<u8>) {
        match (phase, &self.state) {
            // Nothing bit (server sent STOP straight after our hook check), or the
            // resolution animation for a completed fight: play it out, then release.
            (Some(p), State::CheckingHook | State::Ending | State::GaveUp { .. })
                if (2..=6).contains(&p) =>
            {
                self.state = State::Finishing {
                    remaining: finish_delay(p),
                    result: p,
                };
            }
            // A server-set result while casting or fighting abandons the fight at once.
            // The reference sends no EndMiniGame (mode 3) first; it releases after the
            // result routine. Dropping the fight state also stops further scoring.
            (Some(p), State::Waiting { .. } | State::Fighting(_)) if (2..=6).contains(&p) => {
                self.state = State::Finishing {
                    remaining: finish_delay(p),
                    result: p,
                };
            }
            _ => {}
        }
    }

    /// Accept player/agent input. Directional scoring runs on the next elapsed-time tick.
    /// Confirmation waits for a pending response so it reports stamina after scoring and recovery.
    pub fn input(&mut self, input: FishingInput) -> Vec<FishingOut> {
        if let State::Waiting {
            lockout,
            early_reel,
            ..
        } = &mut self.state
        {
            // Only Confirm survives the lockout; Cancel inside it is lost and the direction
            // keys never end the wait (docs/fishing-release-send-reference-observations-
            // implement-0e8f-w27-20261224.json).
            let locked = *lockout > 0.0;
            return match input {
                FishingInput::Confirm | FishingInput::Hook if locked => {
                    *early_reel = true;
                    Vec::new()
                }
                FishingInput::Confirm | FishingInput::Hook => self.give_up(EARLY_REEL_PARA),
                FishingInput::Cancel if !locked => self.give_up(EARLY_REEL_PARA),
                _ => Vec::new(),
            };
        }
        // The reference tests the water from mode 2, before any 0x115
        // (`docs/fishing-packet-state-observations.md`, Ground checks).
        if input == FishingInput::WaterLost && matches!(self.state, State::CheckingHook) {
            return self.give_up(FORCE_EXIT_PARA);
        }
        // Snapshot the bits we need so the borrow on `self.state` ends before we mutate it.
        let (sub, next_arrow_left) = match &self.state {
            State::Fighting(f) => (f.sub, f.next_arrow_left),
            _ => return Vec::new(),
        };

        match input {
            FishingInput::Cancel | FishingInput::WaterLost => {
                if matches!(&self.state, State::Fighting(fight) if fight.pending_confirm) {
                    return Vec::new();
                }
                if input == FishingInput::WaterLost {
                    return self.give_up(FORCE_EXIT_PARA);
                }
                self.state = State::Ending;
                vec![end_request(FORCE_EXIT_PARA)]
            }
            FishingInput::Confirm | FishingInput::Hook => {
                if let State::Fighting(fight) = &mut self.state {
                    if fight.pending_response.is_some() {
                        fight.pending_confirm = true;
                        return Vec::new();
                    }
                }
                self.confirm()
            }
            FishingInput::Left | FishingInput::Right => {
                if !matches!(
                    sub,
                    FightSub::Setup
                        | FightSub::Arrow {
                            remaining: ..=0,
                            ..
                        }
                ) && self.has_stamina()
                {
                    let pressed_left = matches!(input, FishingInput::Left);
                    if let State::Fighting(fight) = &mut self.state {
                        fight.pending_response.get_or_insert(
                            if matches!(sub, FightSub::Center { .. }) {
                                ArrowResponse::Center
                            } else if pressed_left == next_arrow_left {
                                ArrowResponse::Correct
                            } else {
                                ArrowResponse::Wrong
                            },
                        );
                    }
                    Vec::new()
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// Send mode 3 and go to the release phase, without a wait for the server's answer.
    fn give_up(&mut self, para: i32) -> Vec<FishingOut> {
        self.state = State::GaveUp {
            remaining: f32::from(UNANSWERED_RELEASE_TICKS) / f32::from(TICKS_PER_SECOND),
        };
        vec![end_request(para)]
    }

    fn has_stamina(&self) -> bool {
        matches!(&self.state, State::Fighting(f) if f.fish_hp > 0)
    }

    fn confirm(&mut self) -> Vec<FishingOut> {
        let State::Fighting(fight) = &self.state else {
            return Vec::new();
        };
        let maximum = i32::from(fight.fish.stamina);
        let para = if maximum == 0 {
            0
        } else {
            100 * fight.fish_hp / maximum
        };
        let para2 = fight.fish.intuition as i32;
        self.state = State::Ending;
        vec![FishingOut::Request {
            mode: FishingMode::EndMiniGame,
            para,
            para2,
        }]
    }

    /// Advance `dt` seconds.
    pub fn tick(&mut self, dt: f32) -> Vec<FishingOut> {
        let elapsed = if dt.is_finite() && dt >= 0.0 {
            Duration::from_secs_f32(dt)
        } else {
            Duration::ZERO
        };
        self.tick_elapsed(elapsed)
    }

    /// Advance using the runtime's monotonic elapsed interval, independently of rendered frames.
    pub fn tick_elapsed(&mut self, elapsed: Duration) -> Vec<FishingOut> {
        let recovery_ticks = self.recovery_clock.advance(elapsed);
        let prompt_units = self.prompt_clock.advance(elapsed);
        let dt = elapsed.as_secs_f32();
        match &mut self.state {
            State::Casting => Vec::new(),
            State::Waiting {
                remaining,
                lockout,
                early_reel,
            } => {
                *lockout -= dt;
                if *early_reel {
                    return if *lockout <= 0.0 {
                        self.give_up(EARLY_REEL_PARA)
                    } else {
                        Vec::new()
                    };
                }
                *remaining -= dt;
                if *remaining <= 0.0 {
                    self.state = State::CheckingHook;
                    // mode 2: para and para2 are both 0.
                    let mut out = vec![FishingOut::Request {
                        mode: FishingMode::CheckHook,
                        para: 0,
                        para2: 0,
                    }];
                    out.extend(self.start_fight());
                    out
                } else {
                    Vec::new()
                }
            }
            State::Fighting(_) => self.tick_fight(dt, recovery_ticks, prompt_units),
            State::GaveUp { remaining } => {
                *remaining -= dt;
                if *remaining <= 0.0 {
                    // Phase 1 stays published: no result status came.
                    self.state = State::Releasing { result: 1 };
                    vec![release_request()]
                } else {
                    Vec::new()
                }
            }
            State::Finishing { remaining, result } => {
                *remaining -= dt;
                if *remaining <= 0.0 {
                    self.state = State::Releasing { result: *result };
                    vec![release_request()]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }

    fn tick_fight(&mut self, dt: f32, recovery_ticks: i32, prompt_units: i32) -> Vec<FishingOut> {
        let mut out = Vec::new();
        let State::Fighting(fight) = &mut self.state else {
            return out;
        };
        fight.elapsed += dt;

        if fight.fish_hp > 0 {
            let response = fight.pending_response.take();
            let arrow_drawn = fight.current_arrow().is_some();
            match fight.sub {
                FightSub::Setup => {
                    let threshold = golden_threshold(self.random.draw(), self.random.draw());
                    fight.arrow_golden = fight.fish.intuition >= threshold;
                    fight.sub = FightSub::Center {
                        accumulated: 0,
                        settled: 0,
                    };
                }
                FightSub::Center {
                    accumulated,
                    settled,
                } => {
                    let settled = settled + prompt_units;
                    if settled > 30 && response.is_some() {
                        fight.fish_hp += prompt_units * i32::from(fight.fish.arrow_regen) / 2;
                    }
                    let accumulated = accumulated
                        + prompt_units * 20 * i32::from(fight.fish.move_frequency.max(1));
                    if accumulated >= 6000 {
                        fight.next_arrow_left = self.random.draw() & 1 != 0;
                        let window = prompt_duration(
                            fight.fish.arrow_delay,
                            self.random.draw(),
                            fight.arrow_golden,
                        );
                        fight.sub = FightSub::Arrow {
                            window,
                            remaining: window,
                        };
                    } else {
                        fight.sub = FightSub::Center {
                            accumulated,
                            settled,
                        };
                    }
                }
                FightSub::Arrow { window, remaining } => {
                    let mut remaining = remaining - prompt_units;
                    if remaining <= 0 {
                        fight.sub = FightSub::Setup;
                    } else {
                        let response = if self.auto_play && arrow_drawn {
                            Some(ArrowResponse::Correct)
                        } else {
                            response
                        };
                        match response {
                            Some(ArrowResponse::Correct) => {
                                fight.fish_hp -= i32::from(fight.fish.arrow_damage)
                                    * if fight.arrow_golden { 2 } else { 1 };
                                remaining = 0;
                            }
                            Some(ArrowResponse::Wrong) => {
                                let penalty = i32::from(fight.fish.arrow_regen)
                                    / if fight.arrow_golden { 4 } else { 1 };
                                fight.fish_hp += penalty.max(1);
                                remaining = 0;
                            }
                            _ => {}
                        }
                        fight.sub = FightSub::Arrow { window, remaining };
                    }
                }
            }
            // Scoring may cross zero; recover before clamping within this same update.
            let regeneration = i32::from(fight.fish.regen) - 128;
            fight.fish_hp = (fight.fish_hp + regeneration * recovery_ticks)
                .clamp(0, i32::from(fight.fish.stamina));
        }

        let remaining = fight.remaining_time();
        if !fight.pending_confirm
            && !fight.timeout_warned
            && remaining > 0.0
            && remaining < TIMEOUT_WARN_SECS
        {
            fight.timeout_warned = true;
            let para = remaining.trunc() as i32;
            out.push(FishingOut::Request {
                mode: FishingMode::PotentialTimeout,
                para,
                para2: 0,
            });
        }

        if fight.pending_confirm {
            out.extend(self.confirm());
        } else if fight.remaining_time() <= 0.0 {
            self.state = State::Ending;
            out.push(FishingOut::Request {
                mode: FishingMode::EndMiniGame,
                para: 300,
                para2: 0,
            });
        } else if self.auto_play && fight.fish_hp == 0 {
            out.extend(self.confirm());
        } else {
            out.push(self.progress());
        }
        out
    }

    fn progress(&self) -> FishingOut {
        if let State::Fighting(f) = &self.state {
            FishingOut::Progress {
                fish_hp: f.hp_u16(),
                arrow: f.current_arrow(),
            }
        } else {
            FishingOut::Progress {
                fish_hp: 0,
                arrow: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fish(stamina: u16, intuition: u32) -> FishParams {
        FishParams {
            stamina,
            arrow_delay: 5,
            // Neutral regeneration keeps control-only fixtures independent of elapsed ticks.
            regen: 128,
            move_frequency: 3,
            arrow_damage: 5,
            arrow_regen: 2,
            time: 30,
            angler_sense: 0,
            intuition,
        }
    }

    /// Confirm a cast whose hook wait has already elapsed.
    fn confirm_now(machine: &mut FishingMachine) {
        machine.on_cast(1);
        machine.state = State::Waiting {
            remaining: 0.0,
            lockout: 0.0,
            early_reel: false,
        };
    }

    const EARLY_REEL: FishingOut = FishingOut::Request {
        mode: FishingMode::EndMiniGame,
        para: EARLY_REEL_PARA,
        para2: 0,
    };

    /// docs/fishing-paired-observations-20261202.json case W.
    #[test]
    fn enter_in_the_wait_lockout_ends_the_cast_when_the_lockout_ends() {
        let mut m = FishingMachine::with_seed(false, 1);
        m.start();
        m.on_cast(10);
        assert!(m.tick(1.0).is_empty());
        assert!(m.input(FishingInput::Confirm).is_empty());
        assert!(m.tick(1.75).is_empty());
        assert_eq!(m.tick(0.25), vec![EARLY_REEL]);
        assert_eq!(
            m.tick(20.0),
            vec![release_request()],
            "no hook check follows"
        );
    }

    /// docs/fishing-release-send-reference-observations-implement-0e8f-w27-20261224.json.
    #[test]
    fn esc_in_the_wait_lockout_is_lost_and_the_wait_runs_to_its_hook_check() {
        let mut m = FishingMachine::with_seed(false, 1);
        m.start();
        m.on_cast(10);
        assert!(m.tick(1.0).is_empty());
        assert!(m.input(FishingInput::Cancel).is_empty());
        assert!(m.tick(8.75).is_empty());
        assert_eq!(
            requests(&m.tick(0.25)),
            vec![(FishingMode::CheckHook, 0, 0)]
        );
    }

    #[test]
    fn direction_keys_never_end_the_wait() {
        for at in [1.0, 5.0] {
            let mut m = FishingMachine::with_seed(false, 1);
            m.start();
            m.on_cast(10);
            assert!(m.tick(at).is_empty());
            assert!(m.input(FishingInput::Left).is_empty());
            assert!(m.input(FishingInput::Right).is_empty());
            assert_eq!(
                requests(&m.tick(10.0 - at)),
                vec![(FishingMode::CheckHook, 0, 0)]
            );
        }
    }

    #[test]
    fn enter_or_esc_after_the_wait_lockout_ends_the_cast_at_once() {
        for input in [FishingInput::Confirm, FishingInput::Cancel] {
            let mut m = FishingMachine::with_seed(false, 1);
            m.start();
            m.on_cast(10);
            assert!(m.tick(5.0).is_empty());
            assert_eq!(m.input(input), vec![EARLY_REEL]);
            assert!(m.tick(0.5).is_empty(), "no hook check follows");
            m.on_phase(Some(6));
            assert!(matches!(m.state, State::Finishing { result: 6, .. }));
        }
    }

    #[test]
    fn hook_wait_arms_on_a_status_change_and_ignores_a_repeat() {
        let waiting = |m: &FishingMachine| match m.state {
            State::Waiting { remaining, .. } => remaining,
            other => panic!("not waiting: {other:?}"),
        };
        let packet = |m: &mut FishingMachine, delay| {
            m.on_cast(delay);
            m.on_server_status(FISHING_START);
        };
        let mut m = FishingMachine::with_seed(false, 1);
        m.start();
        packet(&mut m, 8);
        packet(&mut m, 300);
        assert_eq!(waiting(&m), 8.0, "a repeat does not rearm");
        m.on_server_status(0);
        packet(&mut m, 300);
        assert_eq!(waiting(&m), 300.0);
    }

    #[test]
    fn hook_wait_without_a_delay_is_drawn_from_fifteen_to_twenty_five_seconds() {
        for seed in 0..64 {
            let mut m = FishingMachine::with_seed(false, seed);
            m.on_cast(0);
            let State::Waiting { remaining, .. } = m.state else {
                panic!("not waiting");
            };
            assert!((15.0..=25.0).contains(&remaining), "{remaining}");
        }
    }

    fn requests(out: &[FishingOut]) -> Vec<(FishingMode, i32, i32)> {
        out.iter()
            .filter_map(|o| match o {
                FishingOut::Request { mode, para, para2 } => Some((*mode, *para, *para2)),
                _ => None,
            })
            .collect()
    }

    fn stamina(machine: &FishingMachine) -> i32 {
        let State::Fighting(fight) = &machine.state else {
            panic!("expected an active fight");
        };
        fight.fish_hp
    }

    #[test]
    fn prompt_clock_uses_four_frame_mean_and_baseline_bounds() {
        let mut clock = PromptClock::default();
        for _ in 0..12 {
            assert_eq!(clock.advance(Duration::from_millis(33)), 2);
        }
        for _ in 0..4 {
            clock.advance(Duration::from_millis(50));
        }
        assert_eq!(clock.frames, [3.0; 4]);
        assert_eq!(clock.advance(Duration::from_millis(34)), 2);
        assert_eq!(clock.advance(Duration::from_secs(2)), 20);
        for _ in 0..4 {
            clock.advance(Duration::ZERO);
        }
        assert_eq!(clock.advance(Duration::ZERO), 2);
    }

    #[test]
    fn golden_threshold_and_wide_duration_match_recorded_vectors() {
        for (first, second, threshold) in [
            (0, 0, 2),
            (1, 1, 2),
            (50, 50, 100),
            (51, 102, 2),
            (32767, 32767, 50),
        ] {
            assert_eq!(golden_threshold(first, second), threshold);
        }
        for (delay, draw, golden, expected) in [
            (0, 0, false, 20),
            (1, 1, false, 30),
            (15, 29, false, 310),
            (14, 9, true, 76),
            (14, 21, true, 160),
            (14, 10, true, 83),
            (14, 27, true, 202),
            (14, 18, true, 139),
            (14, 12, true, 97),
        ] {
            assert_eq!(prompt_duration(delay, draw, golden), expected);
        }
        assert_eq!((110.0_f32 * 0.7_f32).trunc() as i32, 77);
    }

    #[test]
    fn golden_selection_uses_intuition_instead_of_sense() {
        for sense in [0, 1, 2, 3] {
            for intuition in [0, 1, 100, u32::MAX] {
                let mut params = fish(1000, intuition);
                params.angler_sense = sense;
                let mut machine = manual_fight(params);
                machine.tick_elapsed(Duration::from_millis(33));
                let State::Fighting(fight) = machine.state else {
                    panic!("fight")
                };
                assert_eq!(fight.arrow_golden, intuition >= 100);
            }
        }
    }

    #[test]
    fn first_prompt_uses_normalized_frequency_accumulator() {
        for frequency in [0, 1, 3, 7, 13, 15, u16::MAX] {
            let mut params = fish(1000, 0);
            params.move_frequency = frequency;
            let mut machine = manual_fight(params);
            let expected = 1 + 6000_u32.div_ceil(40 * u32::from(frequency.max(1)));
            for step in 1..=expected {
                machine.tick_elapsed(Duration::from_millis(33));
                let prompted = matches!(
                    machine.state,
                    State::Fighting(Fight {
                        sub: FightSub::Arrow { .. },
                        ..
                    })
                );
                assert_eq!(
                    prompted,
                    step == expected,
                    "frequency={frequency},step={step}"
                );
            }
        }
    }

    #[test]
    fn seeded_cycles_allow_repeated_directions_and_new_golden_selection() {
        let mut params = fish(1000, 37);
        params.move_frequency = 15;
        params.arrow_delay = 1;
        let mut machine = manual_fight(params);
        let mut arrows = Vec::new();
        let mut previous = None;
        for _ in 0..600 {
            let out = machine.tick_elapsed(Duration::from_millis(33));
            let arrow = out.iter().find_map(|item| match item {
                FishingOut::Progress { arrow, .. } => *arrow,
                _ => None,
            });
            if previous.is_none() {
                if let Some(arrow) = arrow {
                    arrows.push(arrow);
                }
            }
            previous = arrow;
        }
        assert!(arrows.len() > 10);
        assert!(arrows.windows(2).any(|pair| pair[0].left == pair[1].left));
        assert!(arrows.iter().any(|arrow| arrow.golden));
        assert!(arrows.iter().any(|arrow| !arrow.golden));
    }

    #[test]
    fn an_unpressed_arrow_is_drawn_for_its_window_minus_six_ticks() {
        for window in [20, 40, 60, 70, 90] {
            let mut machine = manual_fight(fish(1000, 0));
            if let State::Fighting(fight) = &mut machine.state {
                fight.sub = FightSub::Arrow {
                    window,
                    remaining: window,
                };
            }
            let drawn: Vec<bool> = (0..window)
                .map(|_| {
                    let State::Fighting(fight) = &machine.state else {
                        panic!("the fight ended");
                    };
                    let drawn = fight.current_arrow().is_some();
                    machine.tick_fight(0.0, 0, 1);
                    drawn
                })
                .collect();
            assert!(drawn[..6].iter().all(|drawn| !drawn), "window {window}");
            assert!(drawn[6..].iter().all(|drawn| *drawn), "window {window}");
        }
    }

    #[test]
    fn a_press_counts_before_the_arrow_is_drawn() {
        let mut machine = manual_fight(fish(1000, 0));
        if let State::Fighting(fight) = &mut machine.state {
            fight.sub = FightSub::Arrow {
                window: 60,
                remaining: 60,
            };
            fight.next_arrow_left = true;
            assert_eq!(fight.current_arrow(), None);
        }
        let before = stamina(&machine);
        machine.input(FishingInput::Left);
        machine.tick_fight(0.0, 0, 2);
        assert!(stamina(&machine) < before);
    }

    #[test]
    fn response_magnitudes_preserve_zero_hit_and_golden_penalty_rules() {
        for (response, golden, damage, penalty, hp, expected) in [
            (ArrowResponse::Correct, false, 0, 140, 1000, 1000),
            (ArrowResponse::Correct, false, 570, 140, 2000, 1430),
            (ArrowResponse::Correct, true, 720, 180, 2079, 639),
            (ArrowResponse::Wrong, false, 570, 140, 1000, 1140),
            (ArrowResponse::Wrong, true, 570, 140, 1000, 1035),
            (ArrowResponse::Wrong, false, 0, 0, 1000, 1001),
            (ArrowResponse::Wrong, true, 0, 3, 1000, 1001),
            (ArrowResponse::Wrong, true, 0, 65535, 1000, 17383),
        ] {
            let mut params = fish(65535, 0);
            params.arrow_damage = damage;
            params.arrow_regen = penalty;
            let mut machine = manual_fight(params);
            if let State::Fighting(fight) = &mut machine.state {
                fight.fish_hp = hp;
                fight.sub = FightSub::Arrow {
                    window: 60,
                    remaining: 60,
                };
                fight.arrow_golden = golden;
                fight.pending_response = Some(response);
            }
            machine.tick_fight(0.0, 0, 2);
            assert_eq!(stamina(&machine), expected);
        }
    }

    #[test]
    fn active_expiry_discards_queued_direction_before_confirmation() {
        let mut machine = manual_fight(fish(10, 7));
        if let State::Fighting(fight) = &mut machine.state {
            fight.sub = FightSub::Arrow {
                window: 2,
                remaining: 2,
            };
            fight.next_arrow_left = true;
        }
        machine.input(FishingInput::Left);
        machine.input(FishingInput::Confirm);
        assert_eq!(
            requests(&machine.tick_fight(0.0, 0, 2)),
            [(FishingMode::EndMiniGame, 100, 7)]
        );
    }

    #[test]
    fn response_closes_on_the_following_update_without_reusing_input() {
        let mut machine = manual_fight(fish(100, 0));
        if let State::Fighting(fight) = &mut machine.state {
            fight.sub = FightSub::Arrow {
                window: 60,
                remaining: 60,
            };
            fight.next_arrow_left = true;
        }
        machine.input(FishingInput::Left);
        machine.tick_fight(0.0, 0, 2);
        assert_eq!(stamina(&machine), 95);
        assert!(matches!(
            machine.state,
            State::Fighting(Fight {
                sub: FightSub::Arrow { remaining: 0, .. },
                ..
            })
        ));
        machine.input(FishingInput::Left);
        machine.tick_fight(0.0, 0, 2);
        assert!(matches!(
            machine.state,
            State::Fighting(Fight {
                sub: FightSub::Setup,
                ..
            })
        ));
        machine.input(FishingInput::Right);
        machine.tick_fight(0.0, 0, 2);
        assert_eq!(stamina(&machine), 95);
    }

    #[test]
    fn center_input_penalty_requires_more_than_thirty_settle_units() {
        let mut params = fish(2000, 0);
        params.move_frequency = 1;
        params.arrow_regen = 180;
        let mut machine = manual_fight(params);
        if let State::Fighting(fight) = &mut machine.state {
            fight.fish_hp = 1000;
            fight.sub = FightSub::Center {
                accumulated: 0,
                settled: 28,
            };
        }
        machine.input(FishingInput::Left);
        machine.tick_fight(0.0, 0, 2);
        assert_eq!(stamina(&machine), 1000);
        machine.input(FishingInput::Left);
        machine.input(FishingInput::Right);
        machine.tick_fight(0.0, 0, 2);
        assert_eq!(stamina(&machine), 1180);
        machine.tick_fight(0.0, 0, 2);
        assert_eq!(stamina(&machine), 1180);
        machine.abort();
        assert_eq!(machine.prompt_clock, PromptClock::default());
    }

    #[test]
    fn recovery_matches_signed_tick_and_scoring_vectors() {
        for (hp, regen, ticks, damage, expected) in [
            (10, 130, 0, 0, 10),
            (10, 130, 2, 0, 14),
            (10, 130, 4, 0, 18),
            (10, 128, 4, 0, 10),
            (10, 127, 4, 0, 6),
            (2, 127, 4, 0, 0),
            (0, 130, 4, 0, 0),
            (99, 130, 2, 0, 100),
            (10, 130, 2, 10, 4),
            (10, 130, 2, 12, 2),
            (10, 130, 2, 14, 0),
        ] {
            let mut params = fish(100, 5);
            params.regen = regen;
            params.arrow_damage = damage;
            let mut machine = manual_fight(params);
            if let State::Fighting(fight) = &mut machine.state {
                fight.fish_hp = hp;
                fight.pending_response = (damage > 0).then_some(ArrowResponse::Correct);
                fight.sub = FightSub::Arrow {
                    window: 60,
                    remaining: 60,
                };
                fight.arrow_golden = false;
            }
            machine.tick_fight(0.0, ticks, 2);
            assert_eq!(
                stamina(&machine),
                expected,
                "hp={hp}, regen={regen}, ticks={ticks}, damage={damage}"
            );
        }
    }

    #[test]
    fn recovery_clock_carries_elapsed_time_and_discards_excess_whole_ticks() {
        let mut clock = RecoveryClock::default();
        assert_eq!(clock.advance(Duration::from_millis(33)), 1);
        assert_eq!(clock.advance(Duration::from_millis(33)), 2);
        assert_eq!(clock.advance(Duration::from_millis(34)), 3);
        assert_eq!(clock.subtick_units, 0);
        assert_eq!(clock.advance(Duration::from_millis(1000)), 4);
        assert_eq!(clock.advance(Duration::from_millis(1)), 0);
        assert_eq!(clock.subtick_units, 60);
    }

    #[test]
    fn recovery_clock_preserves_submillisecond_intervals() {
        let mut clock = RecoveryClock::default();
        let ticks: i32 = (0..100)
            .map(|_| clock.advance(Duration::from_micros(16_667)))
            .sum();
        assert_eq!(ticks, 99);
        assert_eq!(clock.submillisecond_nanos, 700_000);
        assert_eq!(clock.subtick_units, 960);
    }

    #[test]
    fn released_neutral_prompts_never_add_wrong_direction_penalties() {
        let mut machine = manual_fight(fish(2037, 46));
        if let State::Fighting(fight) = &mut machine.state {
            fight.fish_hp = 1317;
            fight.fish.arrow_regen = 180;
        }
        for _ in 0..120 {
            machine.tick_elapsed(Duration::from_millis(34));
            assert_eq!(stamina(&machine), 1317);
        }
    }

    #[test]
    fn released_recovery_uses_elapsed_time_and_caps_at_incoming_maximum() {
        let mut params = fish(3100, 20);
        params.regen = 130;
        let mut machine = manual_fight(params);
        if let State::Fighting(fight) = &mut machine.state {
            fight.fish_hp = 2658;
        }
        for _ in 0..100 {
            machine.tick_elapsed(Duration::from_millis(10));
        }
        assert_eq!(stamina(&machine), 2778);
        for _ in 0..400 {
            machine.tick_elapsed(Duration::from_millis(10));
        }
        assert_eq!(stamina(&machine), 3100);
    }

    #[test]
    fn pending_response_recovers_before_one_terminal_confirmation() {
        let mut params = fish(10, 20);
        params.regen = 130;
        params.arrow_damage = 10;
        let mut machine = manual_fight(params);
        if let State::Fighting(fight) = &mut machine.state {
            fight.sub = FightSub::Arrow {
                window: 60,
                remaining: 60,
            };
            fight.next_arrow_left = true;
        }
        assert!(machine.input(FishingInput::Left).is_empty());
        assert!(machine.input(FishingInput::Left).is_empty());
        assert!(machine.input(FishingInput::Confirm).is_empty());
        assert!(machine.input(FishingInput::Confirm).is_empty());
        assert!(machine.input(FishingInput::Cancel).is_empty());
        let out = machine.tick_elapsed(Duration::from_millis(34));
        assert_eq!(requests(&out), [(FishingMode::EndMiniGame, 40, 20)]);
        assert!(machine.tick(1.0).is_empty());
    }

    #[test]
    fn queued_confirmation_precedes_timeout_for_accepted_input() {
        let mut params = fish(10, 20);
        params.regen = 130;
        params.arrow_damage = 10;
        params.time = 1;
        let mut machine = manual_fight(params);
        if let State::Fighting(fight) = &mut machine.state {
            fight.elapsed = 0.99;
            fight.sub = FightSub::Arrow {
                window: 60,
                remaining: 60,
            };
            fight.next_arrow_left = true;
        }
        machine.input(FishingInput::Left);
        machine.input(FishingInput::Confirm);
        let out = machine.tick_elapsed(Duration::from_millis(34));
        assert_eq!(requests(&out), [(FishingMode::EndMiniGame, 40, 20)]);
    }

    #[test]
    fn abort_discards_pending_response_confirmation_and_clock_carry() {
        let mut machine = manual_fight(fish(10, 5));
        if let State::Fighting(fight) = &mut machine.state {
            fight.sub = FightSub::Arrow {
                window: 60,
                remaining: 60,
            };
            fight.next_arrow_left = true;
        }
        machine.tick_elapsed(Duration::from_millis(1));
        machine.input(FishingInput::Left);
        machine.input(FishingInput::Confirm);
        machine.abort();
        assert_eq!(machine.recovery_clock, RecoveryClock::default());
        assert!(machine.tick(1.0).is_empty());
        machine.start();
        confirm_now(&mut machine);
        machine.tick(0.1);
        machine.on_hooked(fish(50, 7));
        assert_eq!(stamina(&machine), 50);
        assert_eq!(
            requests(&machine.input(FishingInput::Confirm)),
            [(FishingMode::EndMiniGame, 100, 7)]
        );
    }

    #[test]
    fn start_emits_cast_and_is_idempotent() {
        let mut m = FishingMachine::with_seed(true, 0);
        assert_eq!(m.start(), vec![FishingOut::StartCast]);
        assert!(m.is_active());
        assert!(m.is_cast_pending());
        assert_eq!(m.phase(), Some(0));
        // Already fishing: a second /fish does nothing.
        assert!(m.start().is_empty());
    }

    #[test]
    fn waits_hook_delay_then_requests_check_hook() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        m.on_cast(3); // 3-second hook delay
        assert!(m.tick(1.0).is_empty());
        assert!(m.tick(1.0).is_empty());
        let out = m.tick(1.5);
        assert_eq!(
            requests(&out),
            vec![(FishingMode::CheckHook, 0, 0)],
            "check-hook fires once the delay elapses"
        );
    }

    #[test]
    fn no_bite_stop_animation_then_release() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1); // -> CheckingHook
                     // Server reports nothing bit by sending the STOP animation (phase 6).
        m.on_phase(Some(6));
        // The stop animation plays out, then we ask to be released.
        let mut released = false;
        for _ in 0..200 {
            if requests(&m.tick(0.1)).contains(&(FishingMode::Release, 0, 0)) {
                released = true;
                break;
            }
        }
        assert!(released, "stop animation must lead to a Release request");
        m.on_server_status(0);
        assert!(!m.is_active());
    }

    #[test]
    fn auto_play_catches_fish_and_reports_intuition() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1); // -> CheckingHook
        m.on_hooked(fish(20, 0x64));
        assert_eq!(m.phase(), Some(1));

        // Drive the auto-played mini-game to completion.
        let mut caught = None;
        for _ in 0..2000 {
            for r in requests(&m.tick(0.1)) {
                if r.0 == FishingMode::EndMiniGame {
                    caught = Some(r);
                }
            }
            if caught.is_some() {
                break;
            }
        }
        assert_eq!(
            caught,
            Some((FishingMode::EndMiniGame, 0, 0x64)),
            "a caught fish reports para=0 and para2=intuition"
        );
    }

    #[test]
    fn caught_fish_resolution_then_release_then_idle() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(10, 7));
        for _ in 0..2000 {
            let out = m.tick(0.1);
            if requests(&out)
                .iter()
                .any(|r| r.0 == FishingMode::EndMiniGame)
            {
                break;
            }
        }
        // Server animates the catch (phase 2 = caught fish).
        m.on_phase(Some(2));
        let mut release = false;
        for _ in 0..200 {
            if requests(&m.tick(0.1)).contains(&(FishingMode::Release, 0, 0)) {
                release = true;
                break;
            }
        }
        assert!(release);
        m.on_server_status(0);
        assert!(!m.is_active());
    }

    #[test]
    fn lost_water_gives_up_after_mode_2_and_not_before() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        m.on_cast(15);
        assert!(m.input(FishingInput::WaterLost).is_empty());
        assert_eq!(
            requests(&m.tick(15.0)),
            vec![(FishingMode::CheckHook, 0, 0)]
        );
        assert_eq!(
            requests(&m.input(FishingInput::WaterLost)),
            vec![(FishingMode::EndMiniGame, 200, 0)]
        );
        assert!(m.input(FishingInput::WaterLost).is_empty());
        assert!(m.on_hooked(fish(50, 0)).is_empty());
        assert!(m.tick(0.75).is_empty());
        assert_eq!(m.tick(0.1), vec![release_request()]);
        assert!(m.tick(20.0).is_empty());
    }

    #[test]
    fn a_result_status_holds_the_release_of_a_give_up_for_its_routine() {
        let mut m = manual_fight(fish(50, 0));
        assert_eq!(
            requests(&m.input(FishingInput::WaterLost)),
            vec![(FishingMode::EndMiniGame, 200, 0)]
        );
        m.on_phase(Some(6));
        assert!(m.tick(1.0).is_empty());
        assert_eq!(m.tick(finish_delay(6)), vec![release_request()]);
    }

    #[test]
    fn an_escape_in_the_fight_releases_only_after_a_result_status() {
        let mut m = manual_fight(fish(50, 0));
        assert_eq!(
            requests(&m.input(FishingInput::Cancel)),
            vec![(FishingMode::EndMiniGame, 200, 0)]
        );
        assert!(m.tick(20.0).is_empty());
    }

    #[test]
    fn cancel_force_exits_with_para_200() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(50, 0));
        let out = m.input(FishingInput::Cancel);
        assert_eq!(requests(&out), vec![(FishingMode::EndMiniGame, 200, 0)]);
    }

    #[test]
    fn manual_prompts_and_reels_before_confirm() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(10, 5));
        let arrow = (0..20)
            .find_map(|_| match m.tick(0.1).last() {
                Some(FishingOut::Progress {
                    arrow: Some(arrow), ..
                }) => Some(*arrow),
                _ => None,
            })
            .expect("manual reel prompts must not require confirm");
        assert!(m
            .input(if arrow.left {
                FishingInput::Left
            } else {
                FishingInput::Right
            })
            .is_empty());
        let out = m.tick(0.0);
        assert!(requests(&out).is_empty());
        assert!(out.contains(&FishingOut::Progress {
            fish_hp: 5,
            arrow: None
        }));
    }

    #[test]
    fn manual_confirm_reports_full_stamina_once() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(3162, 5));
        assert_eq!(
            requests(&m.input(FishingInput::Hook)),
            [(FishingMode::EndMiniGame, 100, 5)]
        );
        assert!(m.input(FishingInput::Hook).is_empty());
        assert!(requests(&m.tick(1.0)).is_empty());
    }

    fn manual_fight(params: FishParams) -> FishingMachine {
        let mut machine = FishingMachine::with_seed(false, 0);
        machine.start();
        confirm_now(&mut machine);
        machine.tick(0.1);
        machine.on_hooked(params);
        machine
    }

    fn reel_correct(machine: &mut FishingMachine) -> Vec<FishingOut> {
        let arrow = (0..20)
            .find_map(|_| match machine.tick(0.1).last() {
                Some(FishingOut::Progress {
                    arrow: Some(arrow), ..
                }) => Some(*arrow),
                _ => None,
            })
            .expect("active fight must offer a reel response");
        assert!(machine
            .input(if arrow.left {
                FishingInput::Left
            } else {
                FishingInput::Right
            })
            .is_empty());
        machine.tick(0.0)
    }

    #[test]
    fn confirm_truncates_remaining_percentage_and_preserves_intuition_bits() {
        for (remaining, maximum, expected) in [
            (3162, 3162, 100),
            (3161, 3162, 99),
            (1581, 3162, 50),
            (1, 3162, 0),
            (0, 3162, 0),
            (0, 0, 0),
        ] {
            let mut params = fish(maximum, 0xfedc_ba98);
            params.arrow_damage = maximum - remaining;
            let mut machine = manual_fight(params);
            if let State::Fighting(fight) = &mut machine.state {
                fight.fish_hp = i32::from(remaining);
            }
            assert_eq!(
                requests(&machine.input(FishingInput::Confirm)),
                [(FishingMode::EndMiniGame, expected, 0xfedc_ba98_u32 as i32)],
                "remaining={remaining}, maximum={maximum}"
            );
            assert!(machine.input(FishingInput::Confirm).is_empty());
            assert!(machine.input(FishingInput::Cancel).is_empty());
        }
    }

    #[test]
    fn confirm_uses_integer_stamina_after_recovery() {
        let mut params = fish(10, 5);
        params.arrow_damage = 2;
        params.regen = 129;
        let mut machine = manual_fight(params);
        reel_correct(&mut machine);
        machine.tick_elapsed(Duration::from_millis(17));
        assert_eq!(
            requests(&machine.input(FishingInput::Confirm)),
            [(FishingMode::EndMiniGame, 90, 5)]
        );
    }

    #[test]
    fn manual_depletion_waits_for_confirm_without_regeneration_or_more_arrows() {
        let mut params = fish(10, 5);
        params.arrow_damage = 10;
        params.regen = 129;
        let mut machine = manual_fight(params);
        let depleted = reel_correct(&mut machine);
        assert_eq!(
            depleted,
            [FishingOut::Progress {
                fish_hp: 0,
                arrow: None
            }]
        );
        for _ in 0..10 {
            assert_eq!(
                machine.tick(0.1),
                [FishingOut::Progress {
                    fish_hp: 0,
                    arrow: None
                }]
            );
            assert!(machine.input(FishingInput::Left).is_empty());
            assert!(machine.input(FishingInput::Right).is_empty());
        }
        assert_eq!(
            requests(&machine.input(FishingInput::Confirm)),
            [(FishingMode::EndMiniGame, 0, 5)]
        );
    }

    #[test]
    fn depleted_manual_fight_can_cancel_or_timeout() {
        for cancel in [true, false] {
            let mut machine = manual_fight(fish(0, 5));
            let out = if cancel {
                machine.input(FishingInput::Cancel)
            } else {
                machine.tick(31.0)
            };
            let expected = if cancel { 200 } else { 300 };
            assert!(requests(&out).contains(&(FishingMode::EndMiniGame, expected, 0)));
        }
    }

    #[test]
    fn confirm_after_abort_is_ignored_and_fresh_bite_uses_its_own_parameters() {
        let mut machine = manual_fight(fish(100, 5));
        machine.abort();
        assert!(machine.input(FishingInput::Confirm).is_empty());
        assert!(machine.tick(1.0).is_empty());
        machine.start();
        confirm_now(&mut machine);
        machine.tick(0.1);
        machine.on_hooked(fish(50, 7));
        assert_eq!(
            requests(&machine.input(FishingInput::Confirm)),
            [(FishingMode::EndMiniGame, 100, 7)]
        );
    }

    #[test]
    fn legacy_hook_json_remains_a_confirmation_alias() {
        let input: FishingInput = serde_json::from_str("\"hook\"").unwrap();
        let mut machine = manual_fight(fish(50, 7));
        assert_eq!(
            requests(&machine.input(input)),
            [(FishingMode::EndMiniGame, 100, 7)]
        );
        let input: FishingInput = serde_json::from_str("\"confirm\"").unwrap();
        assert_eq!(input, FishingInput::Confirm);
    }

    #[test]
    fn warning_matches_positive_countdown_boundaries() {
        for (ticks, expected) in [
            (600, None),
            (420, None),
            (419, Some(6)),
            (360, Some(6)),
            (359, Some(5)),
            (61, Some(1)),
            (60, Some(1)),
            (59, Some(0)),
            (1, Some(0)),
            (0, None),
            (-1, None),
        ] {
            let mut machine = manual_fight(fish(1000, 5));
            if let State::Fighting(fight) = &mut machine.state {
                fight.elapsed = 30.0 - ticks as f32 / 60.0;
            }
            let out = requests(&machine.tick_elapsed(Duration::ZERO));
            let warnings: Vec<_> = out
                .iter()
                .filter(|r| r.0 == FishingMode::PotentialTimeout)
                .map(|r| r.1)
                .collect();
            assert_eq!(
                warnings,
                expected.into_iter().collect::<Vec<_>>(),
                "remaining ticks={ticks}"
            );
            if ticks <= 0 {
                assert_eq!(out, [(FishingMode::EndMiniGame, 300, 0)]);
            }
        }
    }

    #[test]
    fn warning_is_sent_once_and_abort_allows_a_fresh_warning() {
        let mut machine = manual_fight(fish(1000, 5));
        for attempt in 0..2 {
            let mut warnings = Vec::new();
            for _ in 0..300 {
                warnings.extend(
                    requests(&machine.tick_elapsed(Duration::from_millis(100)))
                        .into_iter()
                        .filter(|r| r.0 == FishingMode::PotentialTimeout),
                );
            }
            assert_eq!(warnings, [(FishingMode::PotentialTimeout, 6, 0)]);
            if attempt == 0 {
                machine.abort();
                machine.start();
                confirm_now(&mut machine);
                machine.tick(0.1);
                machine.on_hooked(fish(1000, 5));
            }
        }
    }

    #[test]
    fn direct_expiry_never_submits_a_same_update_warning() {
        let mut machine = manual_fight(fish(1000, 5));
        assert_eq!(
            requests(&machine.tick_elapsed(Duration::from_secs(31))),
            [(FishingMode::EndMiniGame, 300, 0)]
        );
        assert!(machine.tick(1.0).is_empty());
    }

    #[test]
    fn zero_initial_budget_expires_on_the_first_active_update() {
        let mut params = fish(1000, 5);
        params.time = 0;
        let mut machine = manual_fight(params);
        assert_eq!(
            requests(&machine.tick_elapsed(Duration::from_millis(1))),
            [(FishingMode::EndMiniGame, 300, 0)]
        );
    }

    #[test]
    fn accepted_terminal_input_precedes_zero_budget_expiry() {
        for (input, para, intuition) in [
            (FishingInput::Confirm, 100, 5),
            (FishingInput::Cancel, 200, 0),
        ] {
            let mut params = fish(1000, 5);
            params.time = 0;
            let mut machine = manual_fight(params);
            assert_eq!(
                requests(&machine.input(input)),
                [(FishingMode::EndMiniGame, para, intuition)]
            );
            assert!(machine.tick(0.1).is_empty());
        }
    }

    #[test]
    fn timeout_fails_with_para_300() {
        let mut m = FishingMachine::with_seed(false, 0); // no auto-play: never presses, runs out the clock
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(9999, 0)); // unbeatable without input
        let mut failed = false;
        for _ in 0..1000 {
            if requests(&m.tick(0.5)).contains(&(FishingMode::EndMiniGame, 300, 0)) {
                failed = true;
                break;
            }
        }
        assert!(failed, "running out the timer reports para=300");
    }

    #[test]
    fn a_status_before_the_cast_is_confirmed_keeps_it_pending() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        m.on_server_status(0);
        m.on_phase(None);
        assert!(m.is_active());
        assert!(m.is_cast_pending());
    }

    /// Enter the bite wait as the packet of a cast confirmation does.
    fn waiting() -> FishingMachine {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        m.on_cast(5);
        m.on_server_status(FISHING_START);
        m
    }

    /// docs/fishing-packet-state-observations.md, Status rule.
    #[test]
    fn a_status_out_of_fishing_ends_the_wait_and_the_fight_without_a_packet() {
        for status in [0, 5, 7, 33, 37, 44, 49, 54, 55, 63, 255] {
            let mut m = waiting();
            m.on_server_status(status);
            assert!(!m.is_active(), "wait, status {status}");
            assert!(m.tick(20.0).is_empty(), "wait, status {status}");

            let mut m = manual_fight(fish(100, 5));
            m.on_server_status(status);
            assert_eq!(m.phase(), None, "fight, status {status}");
            assert!(m.tick(40.0).is_empty(), "fight, status {status}");
            assert!(m.input(FishingInput::Confirm).is_empty());
        }
    }

    #[test]
    fn a_ko_in_the_bite_wait_ends_the_cast_without_a_packet() {
        let mut m = waiting();
        m.on_server_status(DEATH);
        assert!(!m.is_active());
        assert!(m.tick(20.0).is_empty());
    }

    #[test]
    fn a_ko_in_the_fight_ends_it_without_a_packet() {
        let mut m = manual_fight(fish(100, 5));
        m.on_server_status(DEATH);
        assert_eq!(m.phase(), None);
        assert!(m.tick(40.0).is_empty());
        assert!(m.input(FishingInput::Confirm).is_empty());
    }

    #[test]
    fn gated_and_fishing_statuses_leave_the_phase() {
        for status in [6, 38, 43, 50, 51, 52, 53, 56, 57] {
            let mut m = waiting();
            m.on_server_status(status);
            assert_eq!(m.phase(), Some(0), "status {status}");
            assert_eq!(
                requests(&m.tick(10.0)),
                [(FishingMode::CheckHook, 0, 0)],
                "status {status}"
            );
        }
    }

    /// docs/fishing-packet-state-observations.md, Bite packet rule.
    #[test]
    fn an_early_bite_packet_supplies_the_fight_when_the_wait_ends() {
        let mut m = waiting();
        assert!(m.on_hooked(fish(100, 100)).is_empty());
        assert!(m.on_hooked(fish(50, 35)).is_empty());
        assert_eq!(m.phase(), Some(0));
        let out = m.tick(10.0);
        assert_eq!(requests(&out), [(FishingMode::CheckHook, 0, 0)]);
        assert!(out.contains(&FishingOut::FightStarted {
            fish: fish(100, 100)
        }));
        assert_eq!(m.phase(), Some(1));
        assert!(m.on_hooked(fish(50, 35)).is_empty(), "the server's bite");
        assert_eq!(
            requests(&m.input(FishingInput::Confirm)),
            [(FishingMode::EndMiniGame, 100, 100)]
        );
    }

    #[test]
    fn a_new_cast_drops_a_stored_bite_packet() {
        let mut m = FishingMachine::with_seed(false, 0);
        assert!(m.on_hooked(fish(100, 100)).is_empty());
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        assert_eq!(m.phase(), Some(0));
        assert!(m.input(FishingInput::Confirm).is_empty());
        assert!(m.input(FishingInput::Cancel).is_empty());
    }

    #[test]
    fn rejected_cast_aborts_to_idle() {
        // No rod / no bait / no fishing spot: the server replies with EVENTUCOFF (mode
        // Fishing) and never FISHING_START. abort() must clear the pending cast.
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        assert!(m.is_active());
        m.abort();
        assert!(!m.is_active());
        assert_eq!(m.phase(), None);
    }

    #[test]
    fn unconfirmed_cast_stays_busy_past_six_seconds_and_repeat_fish_is_silent() {
        let mut m = FishingMachine::with_seed(true, 0);
        assert_eq!(m.start(), vec![FishingOut::StartCast]);
        for _ in 0..200 {
            assert!(m.tick(0.1).is_empty());
        }
        assert!(m.is_active());
        assert!(m.is_cast_pending());
        assert_eq!(m.phase(), Some(0));
        assert!(m.start().is_empty());
    }

    #[test]
    fn server_end_clears_cast_pending_and_allows_recast() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        for _ in 0..100 {
            m.tick(0.1);
        }
        m.on_server_end();
        assert!(!m.is_active());
        assert!(!m.is_cast_pending());
        assert_eq!(m.start(), vec![FishingOut::StartCast]);
    }

    #[test]
    fn abort_clears_cast_pending_and_allows_recast() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        for _ in 0..100 {
            m.tick(0.1);
        }
        m.abort();
        assert!(!m.is_active());
        assert!(!m.is_cast_pending());
        assert_eq!(m.start(), vec![FishingOut::StartCast]);
    }

    #[test]
    fn active_status_clears_cast_pending_and_allows_recast() {
        for status in [1, 5, 7, 37, 44, 49, 50, 54, 55, 56, 57, 62] {
            let mut m = FishingMachine::with_seed(true, 0);
            m.start();
            m.tick(7.0);
            m.on_server_status(status);
            assert!(!m.is_cast_pending(), "status {status}");
            assert_eq!(m.start(), vec![FishingOut::StartCast], "status {status}");
        }
    }

    #[test]
    fn statuses_outside_the_clear_set_keep_cast_pending() {
        for status in [0, 6, 51, 52, 53, 63] {
            let mut m = FishingMachine::with_seed(true, 0);
            m.start();
            m.tick(7.0);
            m.on_server_status(status);
            assert!(m.is_cast_pending(), "status {status}");
            assert!(m.is_active(), "status {status}");
            assert!(m.start().is_empty(), "status {status}");
        }
    }

    #[test]
    fn fishing_start_confirmation_clears_busy_but_stays_active() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        m.on_cast(5);
        m.on_server_status(FISHING_START);
        assert!(!m.is_cast_pending());
        assert!(m.is_active());
        assert!(m.start().is_empty());
    }

    #[test]
    fn abort_ends_an_active_fight() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(50, 0));
        assert_eq!(m.phase(), Some(1));
        m.abort();
        assert!(!m.is_active());
    }

    #[test]
    fn none_resets_once_releasing() {
        let mut m = FishingMachine::with_seed(true, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1); // CheckingHook
        m.on_phase(Some(6)); // Finishing
        for _ in 0..200 {
            if requests(&m.tick(0.1)).contains(&(FishingMode::Release, 0, 0)) {
                break;
            }
        }
        m.on_server_status(0);
        assert!(!m.is_active());
        assert_eq!(m.phase(), None);
    }

    #[test]
    fn a_result_reports_its_phase_until_the_server_clears_it() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(50, 0));
        m.on_phase(Some(3));
        assert_eq!(m.phase(), Some(3));
        for _ in 0..200 {
            if requests(&m.tick(0.1)).contains(&(FishingMode::Release, 0, 0)) {
                break;
            }
        }
        assert!(matches!(m.state, State::Releasing { result: 3 }));
        assert_eq!(m.phase(), Some(3));
        m.on_server_status(0);
        assert_eq!(m.phase(), None);
    }

    /// Ticks needed from a result phase until the Release request is emitted.
    fn release_after(phase: u8) -> f32 {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1); // CheckingHook
        m.on_phase(Some(phase));
        let mut t = 0.0;
        while t < 20.0 {
            t += 0.01;
            if requests(&m.tick(0.01)).contains(&(FishingMode::Release, 0, 0)) {
                return t;
            }
        }
        panic!("no release for phase {phase}");
    }

    #[test]
    fn release_delay_follows_the_result_phase() {
        for (phase, expected) in [
            (2, 302.0 / 60.0),
            (3, 258.0 / 60.0),
            (4, 258.0 / 60.0),
            (5, 208.0 / 60.0),
            (6, 174.0 / 60.0),
        ] {
            let got = release_after(phase);
            assert!(
                (got - expected).abs() < 0.05,
                "phase {phase}: released after {got}, expected {expected}"
            );
        }
    }

    /// Release leaves with the first datagram after the delay. Status 62 takes the eighth
    /// after the result, as in the reference; its routine length alone would take the seventh.
    #[test]
    fn stop_result_release_takes_the_eighth_datagram() {
        assert_eq!(release_datagram(6), 8);
    }

    #[test]
    fn other_results_release_on_the_same_datagram_as_their_routine_length() {
        for (phase, datagram) in [(2, 13), (3, 11), (4, 11), (5, 9)] {
            assert_eq!(release_datagram(phase), datagram, "phase {phase}");
        }
    }

    fn release_datagram(phase: u8) -> u32 {
        /// Mean idle interval of Kuluu's periodic datagram
        /// (`docs/fishing-send-cadence-observations-implement-0e8f-w43-20261224.json`).
        const SEND_INTERVAL_SECS: f32 = 0.404;
        (release_after(phase) / SEND_INTERVAL_SECS).ceil() as u32
    }

    #[test]
    fn line_break_releases_later_than_stop() {
        assert!(release_after(4) - release_after(6) > 1.3);
    }

    #[test]
    fn result_during_fight_releases_without_end_mini_game() {
        for (phase, expected) in [(3, 258.0 / 60.0), (5, 208.0 / 60.0)] {
            let mut m = FishingMachine::with_seed(false, 0);
            m.start();
            confirm_now(&mut m);
            m.tick(0.1);
            m.on_hooked(fish(50, 0));
            assert_eq!(m.phase(), Some(1));
            m.on_phase(Some(phase));
            assert!(matches!(m.state, State::Finishing { .. }));
            let mut t = 0.0_f32;
            let mut released = None;
            while t < 20.0 && released.is_none() {
                t += 0.01;
                let reqs = requests(&m.tick(0.01));
                assert!(!reqs.iter().any(|r| r.0 == FishingMode::EndMiniGame));
                if reqs.contains(&(FishingMode::Release, 0, 0)) {
                    released = Some(t);
                }
            }
            let got = released.expect("release after result");
            assert!((got - expected).abs() < 0.05, "phase {phase}: {got}");
        }
    }

    #[test]
    fn result_while_waiting_releases_after_delay() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        m.on_cast(100);
        m.on_phase(Some(5));
        assert!(matches!(m.state, State::Finishing { .. }));
        let mut t = 0.0_f32;
        loop {
            t += 0.01;
            let reqs = requests(&m.tick(0.01));
            assert!(!reqs.iter().any(|r| r.0 == FishingMode::CheckHook));
            if reqs.contains(&(FishingMode::Release, 0, 0)) {
                break;
            }
            assert!(t < 20.0);
        }
        assert!((t - 208.0 / 60.0).abs() < 0.05);
    }

    #[test]
    fn natural_monster_clear_before_timer_still_sends_release() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(50, 0));
        m.on_phase(Some(5));
        m.tick(2.8);
        m.on_server_status(0);
        assert!(m.is_active());
        let reqs = requests(&m.tick(1.0));
        assert!(reqs.contains(&(FishingMode::Release, 0, 0)));
    }

    #[test]
    fn natural_clear_after_non_monster_result_sends_no_release() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(50, 0));
        m.on_phase(Some(4));
        m.tick(1.0);
        m.on_server_status(0);
        assert!(!m.is_active());
        assert!(requests(&m.tick(5.0)).is_empty());
    }

    #[test]
    fn natural_monster_server_end_after_clear_still_sends_release() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(50, 0));
        m.on_phase(Some(5));
        m.tick(2.8);
        m.on_server_status(0);
        m.on_server_end();
        assert!(m.is_active());
        let reqs = requests(&m.tick(1.0));
        assert!(reqs.contains(&(FishingMode::Release, 0, 0)));
    }

    #[test]
    fn server_end_after_non_monster_result_resets() {
        let mut m = FishingMachine::with_seed(false, 0);
        m.start();
        confirm_now(&mut m);
        m.tick(0.1);
        m.on_hooked(fish(50, 0));
        m.on_phase(Some(4));
        m.on_server_end();
        assert!(!m.is_active());
        assert!(requests(&m.tick(5.0)).is_empty());
    }
}
