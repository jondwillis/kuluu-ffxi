//! Floating combat text: the damage number or "Miss!" a 0x028 result shows over its target.
//!
//! Observable baseline (pinned reference, game 30261102_0, baseline profile, 30 fps bursts):
//! - One popup per result, centred above the struck actor just under its nameplate. Damage on
//!   another player character shows nothing, even in the party; a miss on one still shows. A new
//!   popup on the same actor draws at the same place over an older one; popups do not stack.
//! - Damage on another actor is near white over pink; damage on the local player is salmon
//!   red; "Miss!" is light green. All have a dark outline and bold oblique glyphs, filled with a
//!   vertical gradient. A popup shrinks with distance as the nameplate does, staying about twice
//!   the nameplate's letter height.
//! - Near the camera a settled number sits under the nameplate; far from it, the number rises
//!   onto the nameplate line. A world drop below the nameplate anchor plus a fixed screen lift
//!   reproduces both (docs/combat-popup-observations.md, "Placement, size and fill").
//! - Each popup lives 21 frames at 30 fps: one fading-in frame, opaque to frame 13, then a
//!   linear fade. During the first ten frames it bounces vertically in world space (a number
//!   rises, drops and settles lower; "Miss!" mirrors that) and then holds still.
//! - A popup appears when the attacker's routine reaches its damage callback (the hit), not on
//!   packet arrival: a spell's number after its effect lands, a ranged number with the impact
//!   spark. A closed skillchain's number follows the chain effect by about 0.9 s.
//!
//! docs/combat-popup-observations.md records the action-type and observer trials.
//!
//! Kuluu draws the text with its own DejaVu face and builds the gradient from horizontal bands.

use std::collections::{HashMap, VecDeque};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::{Font, FontSource};
use ffxi_dat::scheduler::StageKind;
use kuluu_snapshot::{CombatPopupResult, CombatPopupText, EntityKind, ViewerEvent};

use crate::camera::{nameplate_anchor, OperatorCamera};
use crate::components::{InGameEntity, MountedRider, WorldEntity};
use crate::hud::style::Length;
use crate::nameplate_billboard::{
    legibility_scale_for_view_depth, scale_for_view_depth, NameplateLettering,
};
use crate::scene::NameplateLocator;
use crate::scheduler_runtime::{tick_active_schedulers, SchedulerStageEvent};
use crate::snapshot::{EventLog, SceneState};

/// The reference's animation clock: the popup keyframes are game frames at 30 fps.
const FRAME_RATE: f32 = 30.0;
/// Frames from the first visible frame to removal.
const LIFETIME_FRAMES: f32 = 21.0;
/// Opacity of the first frame; full opacity follows on the next.
const FADE_IN_ALPHA: f32 = 0.45;
/// The last fully opaque frame. Opacity falls linearly to zero at [`LIFETIME_FRAMES`].
const FADE_OUT_START: f32 = 13.0;

/// How long a basic attack's swings wait for the attacker's damage callback. An actor without a
/// running routine releases its results here.
const CALLBACK_FALLBACK_SECS: f32 = 3.0;
/// The same wait for every other category. A weapon skill reaches its callback about two seconds
/// after its 0x028, Stone about 4.6 s; the reference shows Stone's number about 4.8 s after it.
const ACTION_CALLBACK_FALLBACK_SECS: f32 = 8.0;
/// A ranged finish runs no routine with a damage callback here, so its results show this long
/// after the 0x028: the reference number fades in with the impact spark about 0.9 s after it.
const RANGED_RELEASE_SECS: f32 = 0.9;
/// Delay from the attacker's additional-effect stage to the skillchain number (reference:
/// chain ring at frame 90, its number at frame 117).
const SKILLCHAIN_DELAY_SECS: f32 = 0.9;
/// How long skillchain damage waits for the additional-effect stage before it shows anyway.
const SKILLCHAIN_FALLBACK_SECS: f32 = 8.0;

/// Horizontal stretch of the glyphs. A reference numeral is about as wide as it is tall: a
/// two-digit number spans about 2.1 times its height, and "Miss!" four times.
const NUMBER_STRETCH: f32 = 1.3;
const MISS_STRETCH: f32 = 1.3;
/// Horizontal bands that make up the vertical fill gradient. At full size each band is about
/// two pixels of a 720-line frame, too fine to show as steps.
const FILL_BANDS: usize = 12;
/// Where the numerals' tops and baseline fall in the text line box, as fractions of its height
/// (the face's cap height and ascent over its line height). The gradient runs between them, so
/// the glyphs, not the empty line space, span the measured top and bottom colours.
const GLYPH_TOP: f32 = 0.17;
const GLYPH_BASELINE: f32 = 0.8;
/// Outline thickness at UI Scale 1.
const OUTLINE: Length = Length::points(1.5);
const OUTLINE_COLOR: Color = Color::BLACK;
const NUMBER_SIZE: Length = Length::points(33.0);
const MISS_SIZE: Length = Length::points(28.0);

/// The three observed fill styles, as the (top, bottom) ends of their vertical gradient. The
/// damage-on-monster ends are measured; the other two extend the measured upper and lower
/// half tones to the glyph edges.
const OTHER_DAMAGE_FILL: (Color, Color) =
    (Color::srgb_u8(252, 248, 248), Color::srgb_u8(251, 194, 194));
const SELF_DAMAGE_FILL: (Color, Color) =
    (Color::srgb_u8(248, 128, 124), Color::srgb_u8(240, 100, 96));
const MISS_FILL: (Color, Color) = (Color::srgb_u8(230, 255, 230), Color::srgb_u8(172, 232, 172));

/// World-space drop below the nameplate anchor of the popup's first opaque frame. With the
/// number's settled bounce it rests 0.5 yalm under the anchor, then [`POPUP_LIFT`] raises it on
/// screen. The reference offset below the name fits that pair at every observed depth: about
/// 34 px under a near hare's name, on the name line over far hares and large models. "Miss!" is
/// fitted on the player only.
const NUMBER_DROP: f32 = 0.41;
const MISS_DROP: f32 = 0.65;
/// Screen-space rise of every popup above its projected point: half the full-size numeral
/// height. It does not shrink with distance, which is what brings a far number up to the name.
const POPUP_LIFT: Length = Length::points(12.0);

/// Vertical world offset per 30 fps frame from the first visible frame, up positive. The last
/// value holds for the rest of the popup's life. Measured at the player's depth, where one
/// world unit spans about 130 pixels of a 720-pixel frame.
const NUMBER_BOUNCE: [f32; 11] = [
    -0.074, 0.0, 0.062, 0.062, 0.016, -0.037, -0.11, -0.138, -0.156, -0.129, -0.10,
];
const MISS_BOUNCE: [f32; 11] = [
    0.055, 0.0, -0.025, -0.017, 0.009, 0.055, 0.092, 0.108, 0.106, 0.087, 0.074,
];

/// The baseline combat presentation that rides on the action routines: the skillchain effect
/// and the floating combat text. Each member can be disabled on its own.
pub struct CombatPresentationPlugins;

impl PluginGroup for CombatPresentationPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(crate::scheduler_runtime::additional_effect::SkillchainEffectPlugin)
            .add(CombatPopupPlugin)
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
            .add_systems(Startup, load_popup_font)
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
            )
            .add_systems(
                PostUpdate,
                keep_popup_font.before(bevy::ui::UiSystems::Prepare),
            );
    }
}

#[derive(Resource, Default)]
struct CombatPopupFont(Handle<Font>);

fn load_popup_font(mut fonts: ResMut<Assets<Font>>, mut face: ResMut<CombatPopupFont>) {
    face.0 = fonts.add(Font::from_bytes(crate::hud::typography::MENU_FONT.to_vec()));
}

/// The shared UI font pass replaces the face of new text; popup glyphs keep their own.
fn keep_popup_font(
    face: Res<CombatPopupFont>,
    mut glyphs: Query<&mut TextFont, (With<PopupGlyph>, Changed<TextFont>)>,
) {
    if face.0 == Handle::default() {
        return;
    }
    let source = FontSource::Handle(face.0.clone());
    for mut font in &mut glyphs {
        if font.font != source {
            font.font = source.clone();
        }
    }
}

/// Which of the observed looks a popup takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupStyle {
    OtherDamage,
    SelfDamage,
    Miss,
}

impl PopupStyle {
    fn of(text: CombatPopupText, target_id: u32, self_id: Option<u32>) -> Self {
        match text {
            CombatPopupText::Miss => Self::Miss,
            CombatPopupText::Damage(_) if self_id == Some(target_id) => Self::SelfDamage,
            CombatPopupText::Damage(_) => Self::OtherDamage,
        }
    }

    fn fill(self) -> (Color, Color) {
        match self {
            Self::OtherDamage => OTHER_DAMAGE_FILL,
            Self::SelfDamage => SELF_DAMAGE_FILL,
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
            _ => NUMBER_DROP,
        }
    }

    fn bounce(self) -> &'static [f32; 11] {
        match self {
            Self::Miss => &MISS_BOUNCE,
            _ => &NUMBER_BOUNCE,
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

/// A text layer of a popup and its full-opacity colour.
#[derive(Component, Clone, Copy)]
struct PopupGlyph(Color);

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
    if i >= last {
        return keys[last] - style.drop();
    }
    let t = frame - i as f32;
    keys[i] + (keys[i + 1] - keys[i]) * t - style.drop()
}

struct PendingBatch {
    /// A basic attack's results are separate swings, each with its own damage callback.
    swings: bool,
    results: VecDeque<CombatPopupResult>,
    deadline: f32,
}

struct PendingChain {
    result: CombatPopupResult,
    show_at: Option<f32>,
    deadline: f32,
}

/// Results received but not yet shown, keyed by the attacker's id.
#[derive(Resource, Default)]
pub struct PendingCombatPopups {
    batches: HashMap<u32, VecDeque<PendingBatch>>,
    chains: HashMap<u32, Vec<PendingChain>>,
}

impl PendingCombatPopups {
    pub fn is_empty(&self) -> bool {
        self.batches.is_empty() && self.chains.is_empty()
    }

    fn clear(&mut self) {
        self.batches.clear();
        self.chains.clear();
    }

    fn park(&mut self, actor_id: u32, action_kind: u8, results: &[CombatPopupResult], now: f32) {
        let (chain, main): (Vec<_>, Vec<_>) = results.iter().partition(|r| r.skillchain);
        if !main.is_empty() {
            let swings = action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK;
            let wait = match action_kind {
                ffxi_proto::melee::CATEGORY_BASIC_ATTACK => CALLBACK_FALLBACK_SECS,
                ffxi_proto::melee::CATEGORY_RANGED_FINISH => RANGED_RELEASE_SECS,
                _ => ACTION_CALLBACK_FALLBACK_SECS,
            };
            self.batches
                .entry(actor_id)
                .or_default()
                .push_back(PendingBatch {
                    swings,
                    results: main.into_iter().collect(),
                    deadline: now + wait,
                });
        }
        if !chain.is_empty() {
            self.chains
                .entry(actor_id)
                .or_default()
                .extend(chain.into_iter().map(|result| PendingChain {
                    result,
                    show_at: None,
                    deadline: now + SKILLCHAIN_FALLBACK_SECS,
                }));
        }
    }

    /// The attacker's routine reached a damage callback: its oldest batch shows one swing, or
    /// every result of a non-swing action.
    fn hit(&mut self, actor_id: u32, out: &mut Vec<CombatPopupResult>) {
        let Some(queue) = self.batches.get_mut(&actor_id) else {
            return;
        };
        if let Some(batch) = queue.front_mut() {
            if batch.swings {
                out.extend(batch.results.pop_front());
            } else {
                out.extend(batch.results.drain(..));
            }
            if batch.results.is_empty() {
                queue.pop_front();
            }
        }
        if queue.is_empty() {
            self.batches.remove(&actor_id);
        }
    }

    fn chain_effect(&mut self, actor_id: u32, now: f32) {
        for chain in self.chains.get_mut(&actor_id).into_iter().flatten() {
            chain.show_at.get_or_insert(now + SKILLCHAIN_DELAY_SECS);
        }
    }

    /// Releases everything whose wait ran out, and skillchain damage whose delay passed.
    fn expire(&mut self, now: f32, out: &mut Vec<CombatPopupResult>) {
        self.batches.retain(|_, queue| {
            queue.retain_mut(|batch| {
                if batch.deadline > now {
                    return true;
                }
                out.extend(batch.results.drain(..));
                false
            });
            !queue.is_empty()
        });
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
fn is_damage_callback(ev: &SchedulerStageEvent) -> bool {
    let stage = &ev.stage.stage;
    stage.kind == StageKind::DamageCallback
        || matches!(
            stage.kind,
            StageKind::SubRoutine | StageKind::BlockingSubRoutine
        ) && stage.id == crate::scheduler_runtime::DADA_IMPACT_MARKER
}

fn release_combat_popups(
    time: Res<Time>,
    state: Res<SceneState>,
    face: Res<CombatPopupFont>,
    mut stages: MessageReader<SchedulerStageEvent>,
    q_id: Query<&WorldEntity>,
    mut pending: ResMut<PendingCombatPopups>,
    mut commands: Commands,
) {
    let now = time.elapsed_secs();
    let mut due = Vec::new();
    for ev in stages.read() {
        let Ok(actor) = q_id.get(ev.actor) else {
            continue;
        };
        if is_damage_callback(ev) {
            pending.hit(actor.id, &mut due);
        } else if ev.stage.stage.kind == StageKind::AdditionalEffect {
            pending.chain_effect(actor.id, now);
        }
    }
    pending.expire(now, &mut due);
    let self_id = state.snapshot.self_char_id;
    for result in due {
        let target_kind = q_id
            .iter()
            .find(|w| w.id == result.target_id)
            .map(|w| w.kind);
        if shows_on_screen(result, target_kind, self_id) {
            spawn_popup(&mut commands, &face, result, self_id);
        }
    }
}

/// Whether a released result draws. Damage on a player character other than the local player
/// shows nothing, in or out of the party; a miss on that player still shows "Miss!".
fn shows_on_screen(
    result: CombatPopupResult,
    target_kind: Option<EntityKind>,
    self_id: Option<u32>,
) -> bool {
    match result.text {
        CombatPopupText::Miss => true,
        CombatPopupText::Damage(_) => {
            target_kind != Some(EntityKind::Pc) || self_id == Some(result.target_id)
        }
    }
}

/// Colour of fill band `band`, counted from the top: the gradient sampled at the band's middle,
/// interpolated in sRGB like the measured pixel values.
fn band_color((top, bottom): (Color, Color), band: usize) -> Color {
    let middle = (band as f32 + 0.5) / FILL_BANDS as f32;
    let t = ((middle - GLYPH_TOP) / (GLYPH_BASELINE - GLYPH_TOP)).clamp(0.0, 1.0);
    Color::from(top.to_srgba().mix(&bottom.to_srgba(), t))
}

fn glyph_font(face: &CombatPopupFont, size: Length) -> TextFont {
    TextFont {
        font: FontSource::Handle(face.0.clone()),
        font_size: size.into(),
        ..default()
    }
}

fn spawn_popup(
    commands: &mut Commands,
    face: &CombatPopupFont,
    result: CombatPopupResult,
    self_id: Option<u32>,
) {
    let style = PopupStyle::of(result.text, result.target_id, self_id);
    let text = match result.text {
        CombatPopupText::Damage(value) => value.to_string(),
        CombatPopupText::Miss => "Miss!".to_string(),
    };
    tracing::debug!(target: "combat", "POPUP target={} text={text} style={style:?}", result.target_id);
    let (top, bottom) = style.fill();
    let size = style.size();
    let outline = OUTLINE.rem();
    commands
        .spawn((
            InGameEntity,
            CombatPopup {
                target_id: result.target_id,
                style,
                age: 0.0,
            },
            Node {
                position_type: PositionType::Absolute,
                display: Display::None,
                margin: UiRect::top(-POPUP_LIFT.val()),
                ..default()
            },
            UiTransform {
                translation: Val2::percent(-50.0, -50.0),
                scale: Vec2::new(style.stretch(), 1.0),
                ..default()
            },
        ))
        .with_children(|popup| {
            for dx in [-outline, 0.0, outline] {
                for dy in [-outline, 0.0, outline] {
                    if dx == 0.0 && dy == 0.0 {
                        continue;
                    }
                    popup.spawn((
                        PopupGlyph(OUTLINE_COLOR),
                        Text::new(text.clone()),
                        glyph_font(face, size),
                        TextColor(OUTLINE_COLOR),
                        TextLayout::no_wrap(),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Rem(dx),
                            top: Val::Rem(dy),
                            ..default()
                        },
                    ));
                }
            }
            // The in-flow layer sizes the popup and shows the bottom colour; each band above
            // clips a copy of the text to its slice of the glyph box.
            popup.spawn((
                PopupGlyph(bottom),
                Text::new(text.clone()),
                glyph_font(face, size),
                TextColor(bottom),
                TextLayout::no_wrap(),
            ));
            let band_height = 100.0 / FILL_BANDS as f32;
            for band in 0..FILL_BANDS - 1 {
                let color = band_color((top, bottom), band);
                popup
                    .spawn(Node {
                        position_type: PositionType::Absolute,
                        left: Val::ZERO,
                        top: Val::Percent(band as f32 * band_height),
                        width: Val::Percent(100.0),
                        height: Val::Percent(band_height),
                        overflow: Overflow::clip(),
                        ..default()
                    })
                    .with_children(|clip| {
                        clip.spawn((
                            PopupGlyph(color),
                            Text::new(text.clone()),
                            glyph_font(face, size),
                            TextColor(color),
                            TextLayout::no_wrap(),
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::ZERO,
                                top: Val::Percent(-100.0 * band as f32),
                                ..default()
                            },
                        ));
                    });
            }
        });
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
    Without<CombatPopup>,
>;

/// The depth factor an overhead name of `lettering` takes at this view depth, relative to its
/// full size, or `None` where names are not drawn. It mirrors the plate sizing in
/// `nameplate_billboard`: legible lettering keeps its floor; the baseline letterings follow the
/// raw depth ramp, except that the local player's own name stays full size.
fn name_depth_scale(
    lettering: NameplateLettering,
    view_depth_yalms: f32,
    is_self: bool,
) -> Option<f32> {
    let legible = legibility_scale_for_view_depth(view_depth_yalms)?;
    Some(match lettering {
        NameplateLettering::Legible => legible,
        NameplateLettering::Owned | NameplateLettering::ShapeGroup if is_self => 1.0,
        NameplateLettering::Owned | NameplateLettering::ShapeGroup => {
            scale_for_view_depth(view_depth_yalms).unwrap_or(legible)
        }
    })
}

/// What a popup needs to size itself like the name over its target.
#[derive(SystemParam)]
struct NameScale<'w> {
    state: Res<'w, SceneState>,
    lettering: Option<Res<'w, NameplateLettering>>,
}

impl NameScale<'_> {
    fn at(&self, target_id: u32, view_depth: f32) -> Option<f32> {
        name_depth_scale(
            self.lettering.as_deref().copied().unwrap_or_default(),
            view_depth,
            self.state.snapshot.self_char_id == Some(target_id),
        )
    }
}

/// The text layers under each popup, for the per-frame opacity pass.
#[derive(SystemParam)]
struct PopupLayers<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    glyphs: Query<'w, 's, (&'static PopupGlyph, &'static mut TextColor)>,
}

/// Ages every popup, places it over its target's projected anchor, scales it with the
/// target's nameplate and applies its opacity. A popup whose target left the scene goes with it.
fn layout_combat_popups(
    time: Res<Time>,
    names: NameScale,
    cam_q: Query<(&Camera, &Transform), With<OperatorCamera>>,
    actors: ActorAnchorQuery,
    mut popups: Query<(
        Entity,
        &mut CombatPopup,
        &mut Node,
        &mut UiTransform,
        &Children,
    )>,
    mut text_layers: PopupLayers,
    mut commands: Commands,
) {
    if popups.is_empty() {
        return;
    }
    let anchors: HashMap<u32, Option<Vec3>> = actors
        .iter()
        .map(|(t, w, locator, mounted)| (w.id, nameplate_anchor(t, locator, mounted)))
        .collect();
    let camera = cam_q.single().ok().and_then(|(camera, t)| {
        Some((
            camera,
            GlobalTransform::from(*t),
            camera.logical_viewport_size()?,
        ))
    });
    let dt = time.delta_secs();
    for (entity, mut popup, mut node, mut transform, layers) in &mut popups {
        let frame = popup.age * FRAME_RATE;
        popup.age += dt;
        let (Some(alpha), Some(anchor)) = (popup_alpha(frame), anchors.get(&popup.target_id))
        else {
            commands.entity(entity).try_despawn();
            continue;
        };
        let screen = anchor
            .zip(camera.as_ref())
            .and_then(|(anchor, (camera, global, size))| {
                let world = anchor + Vec3::Y * popup_rise(popup.style, frame);
                let depth = (world - global.translation()).dot(*global.forward());
                let scale = names.at(popup.target_id, depth)?;
                let point = camera.world_to_viewport(global, world).ok()?;
                Some((point / *size * 100.0, scale))
            });
        match screen {
            Some((at, scale)) => {
                node.display = Display::Flex;
                node.left = Val::Vw(at.x);
                node.top = Val::Vh(at.y);
                transform.scale = Vec2::new(popup.style.stretch() * scale, scale);
            }
            None => node.display = Display::None,
        }
        let mut stack: Vec<Entity> = layers.iter().collect();
        while let Some(layer) = stack.pop() {
            if let Ok((glyph, mut color)) = text_layers.glyphs.get_mut(layer) {
                color.0 = glyph.0.with_alpha(glyph.0.alpha() * alpha);
            }
            if let Ok(nested) = text_layers.children.get(layer) {
                stack.extend(nested.iter());
            }
        }
    }
}

#[cfg(test)]
mod tests;
