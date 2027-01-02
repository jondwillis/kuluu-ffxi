//! Floating combat text: the damage number or "Miss!" a 0x028 result shows over its target.
//!
//! Observable baseline (pinned reference, game 30261102_0, baseline profile, 30 fps bursts):
//! - One popup per result, centred above the struck actor just under its nameplate. Damage and
//!   "Miss!" show over every struck actor: the local player, a party or alliance member, another
//!   player character and a monster. A new popup on the same actor draws at the same place over an
//!   older one; popups do not stack.
//! - HP a spell restores shows as a blue-white number over the one healed, the player or another
//!   character outside the party, for about 0.6 s; it takes the damage numbers' size and motion
//!   and rests about a tenth of a yalm lower.
//! - A drain number (a damage-class message that transfers HP, MP or TP) takes a recovery's fill
//!   and keeps a damage number's trail and rest height. The fill is darker when the local player
//!   drains, as a recovery's is when the local player is healed. Read from the reference binary,
//!   not yet seen in a trial
//!   (docs/combat-popup-rule-reference-research-implement-d433-w220-20261227.json).
//! - While a damage or recovery number moves, a coloured echo trails it: blue behind a recovery,
//!   red behind damage, added to what is behind it
//!   (docs/cure-heal-number-paired-observations-implement-084c-w37-20261224.json). It peaks at the
//!   top of the bounce and fades faster than its number.
//! - Config > Misc. > Damage Display Log draws no popups (`kuluu_render_core::damage_display`).
//! - Damage on another actor is near white over pink; damage on the local player is salmon
//!   red; "Miss!" is light green and also stands for a full resist and "no effect". All have a
//!   dark outline and bold oblique glyphs, filled with a vertical gradient. A popup shrinks with
//!   distance as the nameplate does, staying about twice the nameplate's letter height.
//! - A popup stands a fixed world drop below the target's nameplate reference point, and is
//!   drawn and depth-tested one yalm nearer the camera along the view axis, at the size of the
//!   unmoved point. So a number above the screen centre rises toward the name as the distance
//!   grows, and a number off the view axis sits farther from the screen centre than the name
//!   (docs/combat-popup-placement-rule-static-read-implement-2d89-w4-20261228.json).
//! - Where a popup and a name overlap, the name's letters cover the number. Scenery and actors
//!   in front hide a popup: the player's own head and a torso 0.8 yalm ahead of a monster do
//!   not cover its number, a head 1.3 yalms ahead does. A name has no such lead.
//! - Each popup lives 21 frames at 30 fps: one fading-in frame, opaque to frame 13, then a
//!   linear fade. During the first ten frames it bounces vertically in world space (a number
//!   rises, drops and settles lower; "Miss!" mirrors that) and then holds still.
//! - A popup appears when the attacker's routine reaches its damage callback (the hit), not on
//!   packet arrival: a spell's number after its effect lands, a ranged number with the impact
//!   spark. A closed skillchain's number waits for the chain effect's own release stage
//!   (docs/charts/combat-skillchain-number.md).
//! - A result with several entries (several targets, or several results on one target) shows one
//!   entry per damage callback. What the routine has not shown when it ends shows together, on
//!   the frame its last record has been waited through
//!   (docs/action-result-loop-implement-d433-w218-20261227.json).
//! - An additional effect's number follows its hit's number by about 0.35 s
//!   (docs/combat-popup-remaining-types-paired-implement-084c-w506-20261225.json).
//! - The number of a spikes block (spikes, counter, retaliation) shows over the attacker when the
//!   struck actor's `sb??` or `dcnt` routine reaches its release stage, with or without a main
//!   number. Without that stage it shows nothing
//!   (docs/combat-popup-rule-reference-research-implement-d433-w220-20261227.json).
//!
//! docs/combat-popup-observations.md records the action-type and observer trials.
//!
//! Kuluu rasters the text in its own DejaVu face and draws it as a camera-facing quad in the
//! nameplate pass, sorted just behind the names at its depth.

use std::collections::{HashMap, VecDeque};

use ab_glyph::FontArc;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use ffxi_dat::scheduler::{
    SchedulerStage, StageKind, RESULT_RELEASE_ADDITIONAL_SLOT, RESULT_RELEASE_OPCODE,
    RESULT_RELEASE_SPIKES_SLOT,
};
use ffxi_vocab::battle_message_class::is_transfer;
use kuluu_snapshot::{BattleResultSlot, CombatPopupResult, CombatPopupText, ViewerEvent};

use crate::camera::nameplate_anchor;
use crate::nameplate_billboard::{
    legibility_scale_for_view_depth, window_shaped_plate_scale, NameplateLettering,
};
use crate::nameplate_final_pass::FinalPassQuad;
use kuluu_render_actors::scene::NameplateLocator;
use kuluu_render_core::chat_filter::ChatFilterPolicy;
use kuluu_render_core::components::{InGameEntity, MountedRider, WorldEntity};
use kuluu_render_core::damage_display::{DamageDisplayPolicy, DamageDisplayPolicyPlugin};
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_effects::scheduler_runtime::{
    tick_active_schedulers, ActiveSchedulers, SchedulerStageEvent, SwinglessRounds,
};
use kuluu_render_ui::ui_style::Length;

/// The reference's animation clock: the popup keyframes are game frames at 30 fps.
const FRAME_RATE: f32 = 30.0;
/// Frames from the first visible frame to removal.
const LIFETIME_FRAMES: f32 = 21.0;
/// Opacity of the first frame; full opacity follows on the next.
const FADE_IN_ALPHA: f32 = 0.45;
/// The last fully opaque frame. Opacity falls linearly to zero at [`LIFETIME_FRAMES`].
const FADE_OUT_START: f32 = 13.0;

/// How long a basic attack's swings and a ranged finish wait for the attacker's damage callback.
/// An actor without a running routine releases its results here. A shot's callback is in the
/// `ldad` that the `ls??` routine started by `shlg` calls (docs/charts/combat-thrown-weapon.md).
const CALLBACK_FALLBACK_SECS: f32 = 3.0;
/// The same wait for every other category. A weapon skill reaches its callback about two seconds
/// after its 0x028, Stone about 4.6 s; the reference shows Stone's number about 4.8 s after it.
const ACTION_CALLBACK_FALLBACK_SECS: f32 = 8.0;
/// How long skillchain damage waits, from the additional-effect stage, for the chain effect's
/// release stage. The latest shipped one is 177 routine frames (2.95 s); the rest of this is the
/// effect file's load. A composition that plays no chain effect shows the number here.
const CHAIN_RELEASE_FALLBACK_SECS: f32 = 4.0;
/// How long skillchain damage waits for the additional-effect stage before it shows anyway.
const SKILLCHAIN_FALLBACK_SECS: f32 = 8.0;
/// Delay from a hit's number to its additional-effect number (reference: 0.3 to 0.4 s).
const ADDED_EFFECT_DELAY_SECS: f32 = 0.35;
/// How long a spikes-block number waits for its release stage before it is dropped.
const REACTION_WAIT_SECS: f32 = 8.0;

/// Horizontal stretch of the glyphs. A reference numeral is about as wide as it is tall: a
/// two-digit number spans about 2.1 times its height, and "Miss!" four times.
const NUMBER_STRETCH: f32 = 1.3;
const MISS_STRETCH: f32 = 1.3;
/// Popup sizes are points of a 720-line frame and scale with the viewport height, as the
/// nameplates do.
const FRAME_LINES: f32 = 720.0;
/// Outline offset of the eight dark copies behind the fill.
const OUTLINE: Length = Length::points(1.5);
const OUTLINE_COLOR: Color = Color::BLACK;
/// Font size of a full-size popup.
const NUMBER_SIZE: Length = Length::points(33.0);
const MISS_SIZE: Length = Length::points(28.0);
/// How far a popup sorts behind the name at its anchor's depth, in yalms. The name then blends
/// over it.
const SORT_BEHIND_NAME: f32 = 0.05;
/// How far a popup is drawn and depth-tested nearer the camera than it stands, in yalms along
/// the view axis. Read from the reference's text element draw
/// (docs/combat-popup-placement-rule-static-read-implement-2d89-w4-20261228.json).
const POPUP_VIEW_LEAD: f32 = 1.0;

/// The fill styles, as the (top, bottom) ends of their vertical gradient. The damage-on-monster
/// ends are measured; the self-damage and miss ends extend the measured upper and lower half
/// tones to the glyph edges.
const OTHER_DAMAGE_FILL: (Color, Color) =
    (Color::srgb_u8(252, 248, 248), Color::srgb_u8(251, 194, 194));
const SELF_DAMAGE_FILL: (Color, Color) =
    (Color::srgb_u8(248, 128, 124), Color::srgb_u8(240, 100, 96));
const MISS_FILL: (Color, Color) = (Color::srgb_u8(230, 255, 230), Color::srgb_u8(172, 232, 172));
/// HP recovery on the local player, and the local player's own drain, read cyan-white in the
/// reference. The ends come from lossless frames of a Cure on the player, as recorded in
/// docs/cure-heal-number-paired-observations-implement-084c-w37-20261224.json. They are the
/// static palette's darker blue, 6090C0.
const OWN_RECOVERY_FILL: (Color, Color) =
    (Color::srgb_u8(190, 253, 253), Color::srgb_u8(154, 230, 253));
/// Recovery on anyone else, and a drain by anyone else, take the palette's 90C0F0. No frame has
/// been sampled: these ends are [`OWN_RECOVERY_FILL`] rescaled from 6090C0 and clamped.
const RECOVERY_FILL: (Color, Color) =
    (Color::srgb_u8(255, 255, 255), Color::srgb_u8(231, 255, 255));

/// The colour an opaque echo adds to the stored bytes behind it, from the reference's authored
/// element colour through its two texture stages: each doubles and clamps, and the second
/// multiplies by the same colour again. [`echo_alpha`] scales it
/// (docs/popup-echo-blend-observations-implement-084c-w359-20261225.json).
const RECOVERY_ECHO: Color = Color::srgb_u8(23, 56, 255);
/// The same for the echo of a dealt number.
const DAMAGE_ECHO: Color = Color::srgb_u8(255, 23, 23);
/// The authored alpha track of an echo, as (share of the element's life, alpha).
const ECHO_ALPHA_TRACK: [(f32, f32); 6] = [
    (0.0, 0.0),
    (0.125, 0.62),
    (0.205, 0.36),
    (0.33, 0.18),
    (0.534, 0.18),
    (1.0, 0.0),
];
/// Life of the reference's number element, in 30 fps frames.
const ECHO_LIFE_FRAMES: f32 = 24.0;
/// Frames the element has lived when its number is first visible.
const ECHO_AGE_AT_FIRST_FRAME: f32 = 1.0;
/// Game frames by which the echo's position lags the number. The reference trail is 3 to 5 px of
/// a 720-line frame, one to two frames of the bounce.
const ECHO_LAG_FRAMES: f32 = 1.0;
/// Rise differences below this, in yalms, count as holding still.
const ECHO_STILL_YALMS: f32 = 1e-4;
/// How far an echo sorts behind its own number, in yalms, so the fill covers it.
const ECHO_SORT_STEP: f32 = 0.01;

/// World-space drop below the nameplate anchor of the popup's first opaque frame. The settled
/// bounce adds to it: a number rests 0.51 yalm under the anchor, the sum of the reference's
/// attach drop (0.18) and its damage element's height (0.33), and "Miss!" rests 0.58 under it.
const NUMBER_DROP: f32 = 0.43;
const MISS_DROP: f32 = 0.65;
/// How much lower than damage a recovery number rests: the reference places its recovery element
/// 0.11 yalm below its damage element
/// (docs/cure-heal-number-paired-observations-implement-084c-w37-20261224.json).
const RECOVERY_EXTRA_DROP: f32 = 0.11;

/// Moves a popup centred at `center` [`POPUP_VIEW_LEAD`] nearer the camera along the view axis,
/// which also carries it away from the screen centre. Returns the new centre and the factor its
/// size takes to look as large as at `center`. A popup close to the eye keeps at least half its
/// depth.
fn lead_along_view(eye: Vec3, forward: Vec3, center: Vec3) -> (Vec3, f32) {
    let depth = (center - eye).dot(forward);
    if depth <= 0.0 {
        return (center, 1.0);
    }
    let lead = POPUP_VIEW_LEAD.min(depth * 0.5);
    (center - forward * lead, (depth - lead) / depth)
}

/// Vertical world offset per 30 fps frame from the first visible frame, up positive. The last
/// value holds for the rest of the popup's life. Measured at the player's depth, where one
/// world unit spans about 130 pixels of a 720-pixel frame.
const NUMBER_BOUNCE: [f32; 11] = [
    -0.074, 0.0, 0.062, 0.062, 0.016, -0.037, -0.11, -0.138, -0.156, -0.129, -0.10,
];
const MISS_BOUNCE: [f32; 11] = [
    0.055, 0.0, -0.025, -0.017, 0.009, 0.055, 0.092, 0.108, 0.106, 0.087, 0.074,
];
/// Fits [`NUMBER_BOUNCE`] to the reference's amplitude for damage and recovery numbers
/// (docs/cure-heal-number-paired-observations-implement-084c-w37-20261224.json). "Miss!" was not
/// measured there and keeps its keyframes unscaled.
const NUMBER_BOUNCE_SCALE: f32 = 0.8;

/// The baseline combat presentation that rides on the action routines: the skillchain effect,
/// the floating combat text and the battle-log release. Each member can be disabled on its own.
pub struct CombatPresentationPlugins;

impl PluginGroup for CombatPresentationPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(kuluu_render_effects::scheduler_runtime::additional_effect::SkillchainEffectPlugin)
            .add(DamageDisplayPolicyPlugin)
            .add(CombatPopupPlugin)
            .add(BattleLogReleasePlugin)
    }
}

/// Owns floating combat text. Baseline profile. Omitting it leaves the battle log, the
/// action routines and the nameplates unchanged; only the popups go.
pub struct CombatPopupPlugin;

/// Popup bookkeeping: collection, release, then layout before the attachment pass reads
/// final actor poses.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CombatPopupSet;

impl Plugin for CombatPopupPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingCombatPopups>()
            .init_resource::<CombatPopupFont>()
            .add_systems(
                Update,
                (
                    collect_combat_popups,
                    release_combat_popups,
                    layout_combat_popups,
                )
                    .chain()
                    .in_set(CombatPopupSet)
                    .after(tick_active_schedulers)
                    .after(crate::nameplate::update_nameplates_system),
            );
    }
}

/// The popup face: the bold oblique menu face, rastered here rather than by the UI.
#[derive(Resource)]
struct CombatPopupFont(FontArc);

impl Default for CombatPopupFont {
    fn default() -> Self {
        Self(
            FontArc::try_from_slice(kuluu_render_ui::ui_font::MENU_FONT)
                .expect("bundled menu font must parse"),
        )
    }
}

/// Which of the observed looks a popup takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupStyle {
    OtherDamage,
    SelfDamage,
    Recovery,
    /// Recovery on the local player.
    OwnRecovery,
    /// HP, MP or TP taken by someone else.
    Drain,
    /// HP, MP or TP the local player takes.
    OwnDrain,
    Miss,
}

impl PopupStyle {
    /// A drain goes by who acts, a recovery and damage by whom the number stands over.
    fn of(result: &CombatPopupResult, self_id: Option<u32>) -> Self {
        let on_self = self_id == Some(result.target_id);
        match result.text {
            CombatPopupText::Miss => Self::Miss,
            CombatPopupText::Recovery(_) if is_transfer(result.battle.message_id) => {
                if self_id == Some(result.battle.source_id) {
                    Self::OwnDrain
                } else {
                    Self::Drain
                }
            }
            CombatPopupText::Recovery(_) if on_self => Self::OwnRecovery,
            CombatPopupText::Recovery(_) => Self::Recovery,
            CombatPopupText::Damage(_) if on_self => Self::SelfDamage,
            CombatPopupText::Damage(_) => Self::OtherDamage,
        }
    }

    fn fill(self) -> (Color, Color) {
        match self {
            Self::OtherDamage => OTHER_DAMAGE_FILL,
            Self::SelfDamage => SELF_DAMAGE_FILL,
            Self::Recovery | Self::Drain => RECOVERY_FILL,
            Self::OwnRecovery | Self::OwnDrain => OWN_RECOVERY_FILL,
            Self::Miss => MISS_FILL,
        }
    }

    fn size(self) -> Length {
        match self {
            Self::Miss => MISS_SIZE,
            _ => NUMBER_SIZE,
        }
    }

    fn stretch(self) -> f32 {
        match self {
            Self::Miss => MISS_STRETCH,
            _ => NUMBER_STRETCH,
        }
    }

    fn drop(self) -> f32 {
        match self {
            Self::Miss => MISS_DROP,
            Self::Recovery | Self::OwnRecovery => NUMBER_DROP + RECOVERY_EXTRA_DROP,
            Self::OtherDamage | Self::SelfDamage | Self::Drain | Self::OwnDrain => NUMBER_DROP,
        }
    }

    fn bounce(self) -> &'static [f32; 11] {
        match self {
            Self::Miss => &MISS_BOUNCE,
            _ => &NUMBER_BOUNCE,
        }
    }

    fn bounce_scale(self) -> f32 {
        match self {
            Self::Miss => 1.0,
            _ => NUMBER_BOUNCE_SCALE,
        }
    }

    fn echo(self) -> Option<Color> {
        match self {
            Self::Recovery | Self::OwnRecovery => Some(RECOVERY_ECHO),
            Self::OtherDamage | Self::SelfDamage | Self::Drain | Self::OwnDrain => {
                Some(DAMAGE_ECHO)
            }
            Self::Miss => None,
        }
    }
}

/// One live popup. `age` counts seconds since its first visible frame.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CombatPopup {
    pub target_id: u32,
    pub style: PopupStyle,
    pub age: f32,
}

/// The echo of one popup. It shares that popup's text and size, and leaves with it.
#[derive(Component, Debug, Clone, Copy)]
struct PopupEcho {
    popup: Entity,
}

/// A popup's rastered size in ems, outline padding included.
#[derive(Component, Debug, Clone, Copy)]
struct PopupExtent {
    width_em: f32,
    height_em: f32,
}

/// Opacity at `frame` (30 fps frames since the first visible frame), or `None` once gone.
pub fn popup_alpha(frame: f32) -> Option<f32> {
    if !(0.0..LIFETIME_FRAMES).contains(&frame) {
        return None;
    }
    Some(if frame < 1.0 {
        FADE_IN_ALPHA
    } else if frame <= FADE_OUT_START {
        1.0
    } else {
        (LIFETIME_FRAMES - frame) / (LIFETIME_FRAMES - FADE_OUT_START)
    })
}

/// World-space height of the popup above its anchor at `frame`, interpolated between the
/// measured keyframes.
pub fn popup_rise(style: PopupStyle, frame: f32) -> f32 {
    let keys = style.bounce();
    let last = keys.len() - 1;
    let frame = frame.max(0.0);
    let i = frame.floor() as usize;
    let key = if i >= last {
        keys[last]
    } else {
        let t = frame - i as f32;
        keys[i] + (keys[i + 1] - keys[i]) * t
    };
    key * style.bounce_scale() - style.drop()
}

/// Where the echo of a popup at `frame` stands, as [`popup_rise`] measures it, or `None` when the
/// style has no echo or the number has not moved over the lag.
fn echo_rise(style: PopupStyle, frame: f32) -> Option<f32> {
    style.echo()?;
    let past = popup_rise(style, frame - ECHO_LAG_FRAMES);
    ((popup_rise(style, frame) - past).abs() > ECHO_STILL_YALMS).then_some(past)
}

/// Opacity of an echo at `frame` of its popup. The reference's texture stages multiply the track by
/// itself and by four, so the echo is opaque only around the top of the bounce.
fn echo_alpha(frame: f32) -> f32 {
    let life = ((frame + ECHO_AGE_AT_FIRST_FRAME) / ECHO_LIFE_FRAMES).clamp(0.0, 1.0);
    let alpha = ECHO_ALPHA_TRACK
        .windows(2)
        .find(|pair| life <= pair[1].0)
        .map_or(0.0, |pair| {
            let ((from, start), (to, end)) = (pair[0], pair[1]);
            start + (end - start) * (life - from) / (to - from)
        });
    (4.0 * alpha * alpha).min(1.0)
}

struct PendingBatch {
    /// A basic attack's results are separate swings, each with its own damage callback.
    swings: bool,
    results: VecDeque<CombatPopupResult>,
    deadline: f32,
    /// An action other than a basic attack with more than one entry: what its damage callbacks
    /// leave shows when the caster's routine ends.
    ends_with_routine: bool,
    /// A damage callback showed an entry, so the action's routine has started.
    called: bool,
    /// The caster's routine has run a stage since the packet arrived, so its end is this
    /// batch's end.
    armed: bool,
}

/// A number that shows at its own time: a skillchain's, at the chain effect's release stage,
/// or an additional effect's, after the hit that carried it.
struct PendingChain {
    result: CombatPopupResult,
    show_at: Option<f32>,
    /// The attacker's additional-effect stage ran, so a release stage can take this number.
    effect_started: bool,
    deadline: f32,
}

/// A spikes-block number. The struck actor's release stage shows it over the attacker.
struct PendingReaction {
    result: CombatPopupResult,
    deadline: f32,
}

/// Results received but not yet shown, keyed by the attacker's id.
#[derive(Resource, Default)]
pub struct PendingCombatPopups {
    batches: HashMap<u32, VecDeque<PendingBatch>>,
    chains: HashMap<u32, Vec<PendingChain>>,
    reactions: HashMap<u32, VecDeque<PendingReaction>>,
}

impl PendingCombatPopups {
    pub fn is_empty(&self) -> bool {
        self.batches.is_empty() && self.chains.is_empty() && self.reactions.is_empty()
    }

    fn clear(&mut self) {
        self.batches.clear();
        self.chains.clear();
        self.reactions.clear();
    }

    fn park(&mut self, actor_id: u32, action_kind: u8, results: &[CombatPopupResult], now: f32) {
        let (chain, rest): (Vec<CombatPopupResult>, Vec<CombatPopupResult>) =
            results.iter().partition(|r| r.skillchain);
        let (reactions, main): (Vec<CombatPopupResult>, Vec<CombatPopupResult>) = rest
            .into_iter()
            .partition(|r| r.battle.slot == BattleResultSlot::Reaction);
        if !reactions.is_empty() {
            self.reactions
                .entry(actor_id)
                .or_default()
                .extend(reactions.into_iter().map(|result| PendingReaction {
                    result,
                    deadline: now + REACTION_WAIT_SECS,
                }));
        }
        if !main.is_empty() {
            let swings = action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK;
            let wait = callback_wait(action_kind);
            let entries = main.iter().filter(|r| follow_delay(r).is_none()).count();
            self.batches
                .entry(actor_id)
                .or_default()
                .push_back(PendingBatch {
                    swings,
                    results: main.into_iter().collect(),
                    deadline: now + wait,
                    ends_with_routine: !swings && entries > 1,
                    called: false,
                    armed: false,
                });
        }
        if !chain.is_empty() {
            self.chains
                .entry(actor_id)
                .or_default()
                .extend(chain.into_iter().map(|result| PendingChain {
                    result,
                    show_at: None,
                    effect_started: false,
                    deadline: now + SKILLCHAIN_FALLBACK_SECS,
                }));
        }
    }

    /// The attacker's routine reached a damage callback: its oldest batch shows its next entry,
    /// a hit with the numbers that follow it.
    fn hit(&mut self, actor_id: u32, now: f32, out: &mut Vec<CombatPopupResult>) {
        let Some(queue) = self.batches.get_mut(&actor_id) else {
            return;
        };
        let mut released = Vec::new();
        if let Some(batch) = queue.front_mut() {
            batch.called = true;
            released.extend(batch.results.pop_front());
            while batch
                .results
                .front()
                .is_some_and(|result| follow_delay(result).is_some())
            {
                released.extend(batch.results.pop_front());
            }
            if batch.results.is_empty() {
                queue.pop_front();
            }
        }
        if queue.is_empty() {
            self.batches.remove(&actor_id);
        }
        self.release(actor_id, released, now, out);
    }

    /// `struck_id`'s routine reached the release stage of a spikes block: the oldest such number
    /// of a result that struck it shows. `attacker_id` is the routine's target, when it has one.
    fn release_reaction(
        &mut self,
        struck_id: u32,
        attacker_id: Option<u32>,
        out: &mut Vec<CombatPopupResult>,
    ) {
        let struck = |held: &PendingReaction| held.result.battle.target_id == struck_id;
        let key = attacker_id
            .filter(|id| {
                self.reactions
                    .get(id)
                    .is_some_and(|queue| queue.iter().any(struck))
            })
            .or_else(|| {
                self.reactions
                    .iter()
                    .filter_map(|(&id, queue)| {
                        queue
                            .iter()
                            .find(|held| struck(held))
                            .map(|held| (id, held.deadline))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(id, _)| id)
            });
        let Some(key) = key else {
            return;
        };
        let Some(queue) = self.reactions.get_mut(&key) else {
            return;
        };
        if let Some(held) = queue.iter().position(struck).and_then(|i| queue.remove(i)) {
            out.push(held.result);
        }
        if queue.is_empty() {
            self.reactions.remove(&key);
        }
    }

    /// The attacker's routine ran a stage: every batch already waiting is now in a routine.
    fn arm(&mut self, actor_id: u32) {
        for batch in self.batches.get_mut(&actor_id).into_iter().flatten() {
            batch.armed = true;
        }
    }

    /// The attackers with a batch that would show if their routine has ended.
    fn awaiting_routine_end(&self) -> Vec<u32> {
        self.batches
            .iter()
            .filter(|(_, queue)| {
                queue
                    .iter()
                    .any(|batch| batch.ends_with_routine && batch.armed)
            })
            .map(|(&actor_id, _)| actor_id)
            .collect()
    }

    /// No routine of the attacker holds an action context: its armed batches show what they
    /// still hold. While a finished routine `lingers` on the attacker, a batch that saw no damage
    /// callback waits, because that routine can be an earlier one than its action's.
    fn routine_ended(
        &mut self,
        actor_id: u32,
        lingers: bool,
        now: f32,
        out: &mut Vec<CombatPopupResult>,
    ) {
        let Some(queue) = self.batches.get_mut(&actor_id) else {
            return;
        };
        let mut released = Vec::new();
        queue.retain_mut(|batch| {
            if !(batch.ends_with_routine && batch.armed && (batch.called || !lingers)) {
                return true;
            }
            released.extend(batch.results.drain(..));
            false
        });
        if queue.is_empty() {
            self.batches.remove(&actor_id);
        }
        self.release(actor_id, released, now, out);
    }

    /// The attacker drew no swing: every waiting swing batch shows its main hits now. The reference
    /// applies no add-effect or spikes number for such a result ([`SwinglessRounds`]).
    fn flush_swings(&mut self, actor_id: u32, out: &mut Vec<CombatPopupResult>) {
        self.reactions.remove(&actor_id);
        let Some(queue) = self.batches.get_mut(&actor_id) else {
            return;
        };
        queue.retain_mut(|batch| {
            if !batch.swings {
                return true;
            }
            out.extend(
                batch
                    .results
                    .drain(..)
                    .filter(|result| follow_delay(result).is_none()),
            );
            false
        });
        if queue.is_empty() {
            self.batches.remove(&actor_id);
        }
    }

    /// The attacker's swing was dropped: its waiting swing numbers never show
    /// ([`SwinglessRounds`]).
    fn discard_swings(&mut self, actor_id: u32) {
        self.reactions.remove(&actor_id);
        let Some(queue) = self.batches.get_mut(&actor_id) else {
            return;
        };
        queue.retain(|batch| !batch.swings);
        if queue.is_empty() {
            self.batches.remove(&actor_id);
        }
    }

    /// Shows the hits of `released` now and holds each number that follows its hit.
    fn release(
        &mut self,
        actor_id: u32,
        released: Vec<CombatPopupResult>,
        now: f32,
        out: &mut Vec<CombatPopupResult>,
    ) {
        for result in released {
            match follow_delay(&result) {
                Some(delay) => self.chains.entry(actor_id).or_default().push(PendingChain {
                    result,
                    show_at: Some(now + delay),
                    effect_started: false,
                    deadline: now + delay,
                }),
                None => out.push(result),
            }
        }
    }

    /// The caster's finish started no routine: its waiting actions show now ([`SwinglessRounds`]).
    fn flush_finishes(&mut self, actor_id: u32, now: f32, out: &mut Vec<CombatPopupResult>) {
        let Some(queue) = self.batches.get_mut(&actor_id) else {
            return;
        };
        let mut released = Vec::new();
        queue.retain_mut(|batch| {
            if batch.swings {
                return true;
            }
            released.extend(batch.results.drain(..));
            false
        });
        if queue.is_empty() {
            self.batches.remove(&actor_id);
        }
        self.release(actor_id, released, now, out);
    }

    /// The attacker's routine reached its additional-effect stage: the chain effect starts.
    fn chain_effect(&mut self, actor_id: u32, now: f32) {
        for chain in self.chains.get_mut(&actor_id).into_iter().flatten() {
            if chain.result.skillchain && !chain.effect_started {
                chain.effect_started = true;
                chain.deadline = now + CHAIN_RELEASE_FALLBACK_SECS;
            }
        }
    }

    /// The chain effect reached its release stage: the skillchain number shows.
    fn release_chain(&mut self, actor_id: u32, out: &mut Vec<CombatPopupResult>) {
        let Some(chains) = self.chains.get_mut(&actor_id) else {
            return;
        };
        chains.retain(|chain| {
            if chain.effect_started {
                out.push(chain.result);
            }
            !chain.effect_started
        });
        if chains.is_empty() {
            self.chains.remove(&actor_id);
        }
    }

    /// Releases everything whose wait ran out, and held numbers whose delay passed. A spikes-block
    /// number whose release stage never ran is dropped.
    fn expire(&mut self, now: f32, out: &mut Vec<CombatPopupResult>) {
        let mut expired: Vec<(u32, Vec<CombatPopupResult>)> = Vec::new();
        self.batches.retain(|&actor_id, queue| {
            queue.retain_mut(|batch| {
                if batch.deadline > now {
                    return true;
                }
                expired.push((actor_id, batch.results.drain(..).collect()));
                false
            });
            !queue.is_empty()
        });
        for (actor_id, released) in expired {
            self.release(actor_id, released, now, out);
        }
        self.chains.retain(|_, chains| {
            chains.retain(|chain| {
                let due = chain.show_at.is_some_and(|at| at <= now) || chain.deadline <= now;
                if due {
                    out.push(chain.result);
                }
                !due
            });
            !chains.is_empty()
        });
        self.reactions.retain(|_, queue| {
            queue.retain(|held| held.deadline > now);
            !queue.is_empty()
        });
    }
}

/// How long after its hit's number `result` shows, or `None` for a number that is the hit's own
/// or waits for the chain effect.
fn follow_delay(result: &CombatPopupResult) -> Option<f32> {
    (!result.skillchain && result.battle.slot == BattleResultSlot::AdditionalEffect)
        .then_some(ADDED_EFFECT_DELAY_SECS)
}

/// How long a 0x028 of category `action_kind` waits for its attacker's damage callback before
/// its results show anyway.
fn callback_wait(action_kind: u8) -> f32 {
    match action_kind {
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK | ffxi_proto::melee::CATEGORY_RANGED_FINISH => {
            CALLBACK_FALLBACK_SECS
        }
        _ => ACTION_CALLBACK_FALLBACK_SECS,
    }
}

/// Parks each 0x028's popups on its attacker. A zone change or a disconnect drops pending
/// results and removes every live popup.
fn collect_combat_popups(
    time: Res<Time>,
    events: Res<EventLog>,
    mut pending: ResMut<PendingCombatPopups>,
    live: Query<Entity, With<CombatPopup>>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let now = time.elapsed_secs();
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        match ev {
            ViewerEvent::CombatPopups {
                actor_id,
                action_kind,
                results,
            } => pending.park(*actor_id, *action_kind, results, now),
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. } => {
                pending.clear();
                for entity in &live {
                    commands.entity(entity).try_despawn();
                }
            }
            _ => {}
        }
    }
}

/// The routine stage that hands a hit to the damage callback: the 0x2B stage, or the `dada`
/// impact marker some melee routines link instead.
pub(crate) fn is_damage_callback(ev: &SchedulerStageEvent) -> bool {
    let stage = &ev.stage.stage;
    stage.kind == StageKind::DamageCallback
        || matches!(
            stage.kind,
            StageKind::SubRoutine | StageKind::BlockingSubRoutine
        ) && stage.id == kuluu_render_effects::scheduler_runtime::DADA_IMPACT_MARKER
}

/// Whether `stage` releases the number of an additional effect, which is where a chain effect
/// shows its skillchain damage.
pub fn releases_chain(stage: &SchedulerStage) -> bool {
    stage.raw_type == RESULT_RELEASE_OPCODE
        && u32::from_le_bytes(stage.id) == RESULT_RELEASE_ADDITIONAL_SLOT
}

/// Whether `stage` releases the number of a spikes block.
fn releases_reaction(stage: &SchedulerStage) -> bool {
    stage.raw_type == RESULT_RELEASE_OPCODE
        && u32::from_le_bytes(stage.id) == RESULT_RELEASE_SPIKES_SLOT
}

fn release_combat_popups(
    time: Res<Time>,
    state: Res<SceneState>,
    face: Res<CombatPopupFont>,
    policy: Option<Res<DamageDisplayPolicy>>,
    chat_filters: Option<Res<ChatFilterPolicy>>,
    mut images: ResMut<Assets<Image>>,
    mut stages: MessageReader<SchedulerStageEvent>,
    q_id: Query<(&WorldEntity, Option<&ActiveSchedulers>)>,
    mut pending: ResMut<PendingCombatPopups>,
    swingless: Option<Res<SwinglessRounds>>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs();
    let mut due = Vec::new();
    for actor_id in swingless.iter().flat_map(|rounds| rounds.discarded(now)) {
        pending.discard_swings(actor_id);
    }
    for actor_id in swingless.iter().flat_map(|rounds| rounds.due(now)) {
        pending.flush_swings(actor_id, &mut due);
    }
    for actor_id in swingless.iter().flat_map(|rounds| rounds.due_finishes(now)) {
        pending.flush_finishes(actor_id, now, &mut due);
    }
    for ev in stages.read() {
        let Ok((actor, _)) = q_id.get(ev.actor) else {
            continue;
        };
        pending.arm(actor.id);
        if releases_reaction(&ev.stage.stage) {
            let attacker = ev
                .target
                .and_then(|target| q_id.get(target).ok())
                .map(|(world, _)| world.id);
            pending.release_reaction(actor.id, attacker, &mut due);
        } else if releases_chain(&ev.stage.stage) {
            pending.release_chain(actor.id, &mut due);
        } else if is_damage_callback(ev) {
            pending.hit(actor.id, now, &mut due);
        } else if ev.stage.stage.kind == StageKind::AdditionalEffect {
            pending.chain_effect(actor.id, now);
        }
    }
    for actor_id in pending.awaiting_routine_end() {
        let mut open = false;
        let mut lingers = false;
        for (actor, routines) in &q_id {
            if let Some(routines) = routines.filter(|_| actor.id == actor_id) {
                lingers = true;
                open |= routines.holds_action_context();
            }
        }
        if !open {
            pending.routine_ended(actor_id, lingers, now, &mut due);
        }
    }
    pending.expire(now, &mut due);
    let self_id = state.snapshot.self_char_id;
    // Omitting the policy plugin leaves Both and no Chat Filters gate.
    let (policy, filter) = match policy.as_deref().copied() {
        Some(policy) => {
            let filter = chat_filters
                .as_deref()
                .copied()
                .unwrap_or_default()
                .filter(&state.snapshot);
            (policy, Some(filter))
        }
        None => (DamageDisplayPolicy::default(), None),
    };
    for result in due {
        if !policy.allows_popup(&result.battle)
            || filter
                .as_ref()
                .is_some_and(|filter| filter.hides(&result.battle))
        {
            continue;
        }
        spawn_popup(&mut commands, &mut images, &face, result, self_id);
    }
}

fn spawn_popup(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    face: &CombatPopupFont,
    result: CombatPopupResult,
    self_id: Option<u32>,
) {
    let style = PopupStyle::of(&result, self_id);
    let text = match result.text {
        CombatPopupText::Damage(value) | CombatPopupText::Recovery(value) => value.to_string(),
        CombatPopupText::Miss => "Miss!".to_string(),
    };
    tracing::debug!(target: "combat", "POPUP target={} text={text} style={style:?}", result.target_id);
    let raster = raster::raster_popup(
        &face.0,
        &text,
        style.fill(),
        OUTLINE_COLOR,
        OUTLINE.pt() / style.size().pt(),
    );
    let popup = commands
        .spawn((
            InGameEntity,
            CombatPopup {
                target_id: result.target_id,
                style,
                age: 0.0,
            },
            PopupExtent {
                width_em: raster.width_em,
                height_em: raster.height_em,
            },
            FinalPassQuad {
                texture: images.add(raster.image),
                alpha: 0.0,
                sort_behind: SORT_BEHIND_NAME,
                additive: false,
            },
            Transform::from_translation(Vec3::new(0.0, -1_000_000.0, 0.0)),
            Visibility::Hidden,
        ))
        .id();
    let Some(color) = style.echo() else {
        return;
    };
    let echo = raster::raster_popup(
        &face.0,
        &text,
        (color, color),
        color,
        OUTLINE.pt() / style.size().pt(),
    );
    commands.spawn((
        InGameEntity,
        PopupEcho { popup },
        FinalPassQuad {
            texture: images.add(echo.image),
            alpha: 0.0,
            sort_behind: SORT_BEHIND_NAME + ECHO_SORT_STEP,
            additive: true,
        },
        Transform::from_translation(Vec3::new(0.0, -1_000_000.0, 0.0)),
        Visibility::Hidden,
    ));
}

type ActorAnchorQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static Transform,
        &'static WorldEntity,
        Option<&'static NameplateLocator>,
        Has<MountedRider>,
    ),
    (Without<CombatPopup>, Without<PopupEcho>),
>;

/// The depth factor an overhead name of `lettering` takes at this view depth, relative to its
/// full size, or `None` where names are not drawn. It mirrors the plate sizing in
/// `nameplate_billboard`: legible lettering keeps its floor; the baseline letterings follow the
/// raw depth ramp, including the local player's own name.
fn name_depth_scale(lettering: NameplateLettering, view_depth_yalms: f32) -> Option<f32> {
    let legible = legibility_scale_for_view_depth(view_depth_yalms)?;
    Some(match lettering {
        NameplateLettering::Legible => legible,
        NameplateLettering::Owned | NameplateLettering::ShapeGroup => {
            window_shaped_plate_scale(view_depth_yalms, legible)
        }
    })
}

/// What a popup needs to size itself like the name over its target.
#[derive(SystemParam)]
struct NameScale<'w> {
    lettering: Option<Res<'w, NameplateLettering>>,
}

impl NameScale<'_> {
    fn at(&self, view_depth: f32) -> Option<f32> {
        name_depth_scale(
            self.lettering.as_deref().copied().unwrap_or_default(),
            view_depth,
        )
    }
}

/// Where one quad of a popup goes this frame.
#[derive(Clone, Copy)]
struct Placed {
    transform: Transform,
    /// Yalms from the quad back to the depth of the name anchor.
    behind: f32,
    alpha: f32,
}

/// The quads of one live popup this frame. `None` hides a quad.
#[derive(Clone, Copy)]
struct PopupPlacement {
    fill: Option<Placed>,
    echo: Option<Placed>,
}

fn apply_placement(
    placed: Option<Placed>,
    sort_step: f32,
    transform: &mut Transform,
    quad: &mut FinalPassQuad,
    vis: &mut Visibility,
) {
    let Some(placed) = placed else {
        *vis = Visibility::Hidden;
        return;
    };
    *transform = placed.transform;
    *vis = Visibility::Visible;
    quad.alpha = placed.alpha;
    // Sort at the name's depth, then a step behind it.
    quad.sort_behind = placed.behind.max(0.0) + SORT_BEHIND_NAME + sort_step;
}

/// Ages every popup, places it and its echo over its target's projected anchor, scales them with
/// the target's nameplate and applies their opacity. A popup whose target left the scene goes
/// with it, and an echo goes with its popup.
fn layout_combat_popups(
    time: Res<Time>,
    names: NameScale,
    cam_q: Query<
        (&Transform, &Projection),
        (
            With<OperatorCamera>,
            Without<CombatPopup>,
            Without<PopupEcho>,
        ),
    >,
    actors: ActorAnchorQuery,
    mut popups: Query<(
        Entity,
        &mut CombatPopup,
        &PopupExtent,
        &mut FinalPassQuad,
        &mut Transform,
        &mut Visibility,
    )>,
    mut echoes: Query<
        (
            Entity,
            &PopupEcho,
            &mut FinalPassQuad,
            &mut Transform,
            &mut Visibility,
        ),
        Without<CombatPopup>,
    >,
    mut commands: Commands,
) {
    if popups.is_empty() && echoes.is_empty() {
        return;
    }
    let anchors: HashMap<u32, Option<Vec3>> = actors
        .iter()
        .map(|(t, w, locator, mounted)| (w.id, nameplate_anchor(t, locator, mounted)))
        .collect();
    let camera = cam_q
        .single()
        .ok()
        .and_then(|(t, projection)| match projection {
            Projection::Perspective(p) => Some((*t, (p.fov * 0.5).tan())),
            _ => None,
        });
    let dt = time.delta_secs();
    let mut placements: HashMap<Entity, PopupPlacement> = HashMap::new();
    for (entity, mut popup, extent, mut quad, mut transform, mut vis) in &mut popups {
        let frame = popup.age * FRAME_RATE;
        popup.age += dt;
        let (Some(alpha), Some(anchor)) = (popup_alpha(frame), anchors.get(&popup.target_id))
        else {
            commands.entity(entity).try_despawn();
            continue;
        };
        let style = popup.style;
        let place = |rise: f32, alpha: f32| -> Option<Placed> {
            let (anchor, (cam, half_fov_tan)) = anchor.zip(camera.as_ref())?;
            let forward = Vec3::from(cam.forward());
            let world = anchor + Vec3::Y * rise;
            let depth = (world - cam.translation).dot(forward);
            let scale = names.at(depth)?;
            // World height of the whole viewport at this depth.
            let view_height = 2.0 * depth * half_fov_tan;
            let em = style.size().pt() / FRAME_LINES * view_height * scale;
            let anchor_depth = (anchor - cam.translation).dot(forward);
            let (center, size) = lead_along_view(cam.translation, forward, world);
            Some(Placed {
                transform: Transform {
                    translation: center,
                    rotation: cam.rotation,
                    scale: Vec3::new(
                        extent.width_em * em * style.stretch() * size,
                        extent.height_em * em * size,
                        1.0,
                    ),
                },
                behind: anchor_depth - (center - cam.translation).dot(forward),
                alpha,
            })
        };
        let placement = PopupPlacement {
            fill: place(popup_rise(style, frame), alpha),
            echo: echo_rise(style, frame).and_then(|rise| place(rise, echo_alpha(frame))),
        };
        apply_placement(placement.fill, 0.0, &mut transform, &mut quad, &mut vis);
        placements.insert(entity, placement);
    }
    for (entity, echo, mut quad, mut transform, mut vis) in &mut echoes {
        match placements.get(&echo.popup) {
            Some(placement) => apply_placement(
                placement.echo,
                ECHO_SORT_STEP,
                &mut transform,
                &mut quad,
                &mut vis,
            ),
            None => commands.entity(entity).try_despawn(),
        }
    }
}

mod battle_log;
mod raster;

pub use battle_log::{BattleLogReleasePlugin, HeldBattleLog};

#[cfg(test)]
mod tests;
