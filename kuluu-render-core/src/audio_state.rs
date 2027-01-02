//! Sound requests and audio settings that layers below the audio player read or write.
//! Producers write [`SfxEvent`]; the menus read and change [`AudioMuteState`].

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Message, Debug, Clone, Copy)]
pub struct SfxEvent {
    pub se_id: u32,

    pub volume: f32,

    // World-space emitter. `None` is a 2D cue (UI, system, zone ambient bed) that mixes dry.
    pub emitter: Option<Vec3>,

    /// The authored AudioRangeSetup `(near, far)` from the routine stage payload; `None`
    /// keeps the client point-source law in `audio::sfx_falloff`. A shipped 0.0 is not
    /// "unauthored" — Calc3D substitutes its class defaults for it.
    pub range: Option<(f32, f32)>,

    /// Calc3D vertical weighting: 3x for attached emitters, 1x for zone-static.
    pub vertical_weight: f32,

    /// The element's keep-audible flag: its start index is 1, not 0, when out of range.
    pub keep_audible: bool,

    /// An actor's footstep: the reference plays it centred and mixes it once, at its
    /// start (docs/charts/audio-own-footstep-volume.md).
    pub actor_step: bool,

    /// The sound generator that made this cue, so that [`SfxStop`] can end its voice.
    pub source: Option<SfxSource>,

    /// Life frames of the generator's sound element. An early end of its voice takes this long;
    /// 0 stops it at once.
    pub release_frames: f32,

    /// The actor that the generator of this cue is aimed at. Its voice also ends when the client
    /// frees that actor, unless the owner is casting.
    pub aimed_at: Option<Entity>,

    /// Set when the generator of this cue follows its attach frame while the sound plays.
    pub follow: Option<SfxFollow>,

    /// Set on the sound of a routine's 0x8A stage.
    pub scene: Option<SceneSound>,
}

/// The voice of a routine's 0x8A stage, which a 0x8B stage can end by its slot.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneSound {
    /// Unique for each start, so that a stop does not end a later sound of the same slot.
    pub handle: u32,
    /// The sound repeats until something ends it.
    pub loops: bool,
}

/// A routine's 0x8B stage.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneSoundStop {
    /// The voice that the slot holds. A slot that never started a sound gives `None`, which ends
    /// every voice of `se_id`.
    pub handle: Option<u32>,
    /// The sound that the stage names.
    pub se_id: u32,
}

/// What a playing voice takes its point from again, on each update.
#[derive(Debug, Clone, Copy)]
pub struct SfxFollow {
    pub sound: ffxi_dat::particle_gen::SoundGeneratorDef,
    pub owner: Entity,
    pub target: Option<Entity>,
    /// Instance and call of the routine whose position proxies stand in for the actors.
    pub routine: Option<(u64, u32)>,
    /// The generator's attach frame, as last blended.
    pub translation: Vec3,
    pub rotation: Quat,
    /// The fit of the frame at the start of the sound.
    pub position_fit: Vec3,
}

/// A sound generator on an actor: the owner of a voice.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SfxSource {
    pub owner: Entity,
    pub generator: [u8; 4],
    /// The target of the routine that made the voice, or that stops it. `None` on a voice lets a
    /// stop of any target end it; `None` on a stop ends the voices of every target.
    pub target: Option<Entity>,
}

impl SfxStop {
    /// Whether this stop ends the voice of `voice`.
    pub fn ends(&self, voice: &SfxSource) -> bool {
        let stop = &self.0;
        voice.owner == stop.owner
            && voice.generator == stop.generator
            && voice
                .target
                .zip(stop.target)
                .is_none_or(|(voiced, stopped)| voiced == stopped)
    }
}

/// Ends the voices of one sound generator. A routine's 0x1E dampen stage deletes the generator's live elements,
/// the sound among them (FFXiMain.dll 30261102_0, handler VA 0x10059C27 calls VA 0x100538E0; a 0x2D stop
/// calls VA 0x10053890, which only ends emission). The `st??` routine of a finished cast and the `sp??`
/// routine of an interrupted one dampen the casting sound, which is about 28 s long.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SfxStop(pub SfxSource);

impl SfxEvent {
    pub fn new(se_id: u32) -> Self {
        Self {
            se_id,
            volume: 1.0,
            emitter: None,
            range: None,
            vertical_weight: UNATTACHED_VERTICAL_WEIGHT,
            keep_audible: false,
            actor_step: false,
            source: None,
            release_frames: 0.0,
            aimed_at: None,
            follow: None,
            scene: None,
        }
    }

    /// Whether the voice repeats its loop until something ends it.
    pub fn loops(&self) -> bool {
        self.scene.is_some_and(|scene| scene.loops)
    }

    pub fn at(se_id: u32, emitter: Vec3) -> Self {
        Self {
            emitter: Some(emitter),
            ..Self::new(se_id)
        }
    }

    /// A positional cue carrying its authored AudioRangeSetup falloff.
    pub fn at_ranged(se_id: u32, emitter: Vec3, near: f32, far: f32, vertical_weight: f32) -> Self {
        Self {
            emitter: Some(emitter),
            range: Some((near, far)),
            vertical_weight,
            ..Self::new(se_id)
        }
    }
}

// CYySepRes.cpp CYySepRes::Calc3D weights the vertical delta 3x unless the elem is unattached
// (`a8 == 1`). CYyGenerator.cpp CYyGenerator::ElemGenerate sets that flag exactly when the generator's
// attachment code is 0, which every zone-static emitter is.
pub const ATTACHED_VERTICAL_WEIGHT: f32 = 3.0;
pub const UNATTACHED_VERTICAL_WEIGHT: f32 = 1.0;

/// The sound of each Alarm Type choice 1 to 7, from the reference's table in
/// `FFXiMain.dll` and its sound log
/// (docs/social-sounds-paired-observations-20261201.json).
const PARTY_INVITATION_SOUNDS: [u32; 7] = [27, 31, 33, 34, 38, 29, 22];

/// The sound of an Alarm Type choice, or `None` for OFF.
pub fn party_invitation_sound(choice: u16) -> Option<u32> {
    let index = usize::from(choice).checked_sub(1)?;
    PARTY_INVITATION_SOUNDS.get(index).copied()
}

/// Set by a menu owner that plays its own cue for the level it closes in the
/// same system run. The menu cue observer then stays silent once and clears it.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuCueClaimed(pub bool);

/// The row under the menu cursor, as the player sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorRowState {
    Open,
    Dim,
}

impl CursorRowState {
    pub fn of(enabled: bool) -> Self {
        if enabled {
            Self::Open
        } else {
            Self::Dim
        }
    }
}

/// The cursor row of the drawn menu list that takes input. `None` while no list,
/// or more than one that disagree, is drawn with a cursor. The list painter
/// writes it.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuCursorRow(pub Option<CursorRowState>);

/// What one key did in a window that reads its own keys. The window plays nothing. The menu cue
/// observer plays these and then ignores the mode and level changes of the same frame.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCue {
    Move,
    Confirm,
    Refuse,
    Cancel,
    /// The focus went to another pane of the window.
    Switch,
}

impl MenuCue {
    /// The answer to a confirm on `row`.
    pub fn of_row(row: CursorRowState) -> Self {
        match row {
            CursorRowState::Open => Self::Confirm,
            CursorRowState::Dim => Self::Refuse,
        }
    }

    pub fn sound(self, table: &SystemSfxTable) -> Option<u32> {
        match self {
            Self::Move => table.ui_menu_move,
            Self::Confirm => table.ui_menu_confirm,
            Self::Refuse => table.ui_menu_error,
            Self::Cancel => table.ui_menu_cancel,
            Self::Switch => table.ui_window_switch,
        }
    }
}

/// A confirm key pressed in a menu, for the few frames in which its owner can answer.
///
/// The menu input owner calls [`Self::press`] and the menu cue observer calls
/// [`Self::step`] once a frame. A level that closes meanwhile closed by the confirm,
/// so it plays the confirm cue and not the cancel cue.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuConfirmRecent {
    frames: u8,
    /// The row the key confirmed, until something has sounded for it.
    row: Option<CursorRowState>,
    /// Frames left in which a window's own report stands for the key.
    window_answered: u8,
}

/// What [`MenuConfirmRecent`] says about the current frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuConfirmFrame {
    pub confirmed: bool,
    /// The row that nothing has sounded for, on the last frame an owner could answer.
    pub unanswered: Option<CursorRowState>,
}

impl MenuConfirmRecent {
    /// The frame of the key press, and one more for an owner that answers later.
    const FRAMES: u8 = 2;

    pub fn press(&mut self, row: Option<CursorRowState>) {
        self.frames = Self::FRAMES;
        self.row = row.filter(|_| self.window_answered == 0);
    }

    /// A window inside a menu reported its own cues for the key. It runs before the menu keys, so
    /// [`Self::press`] can follow in the same frame, before or after the sounds.
    pub fn answer_from_window(&mut self) {
        self.window_answered = Self::FRAMES;
        self.row = None;
    }

    /// Something sounded for the confirm.
    pub fn settle(&mut self) {
        self.row = None;
    }

    pub fn step(&mut self) -> MenuConfirmFrame {
        self.window_answered = self.window_answered.saturating_sub(1);
        if self.frames == 0 {
            return MenuConfirmFrame::default();
        }
        self.frames -= 1;
        MenuConfirmFrame {
            confirmed: true,
            unanswered: self.row.filter(|_| self.frames == 0),
        }
    }
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SystemSfxTable {
    pub zone_changed: Option<u32>,

    pub low_hp: Option<u32>,

    pub engaged_by: Option<u32>,

    pub engage_self: Option<u32>,

    pub swing_tick: Option<u32>,

    /// A Tell from another player, while the Tell row of Chat Filters has its
    /// chime.
    pub tell_received: Option<u32>,

    /// The sound of party call variant 0; variant N plays this id plus N.
    pub party_call: Option<u32>,

    /// Played together, in order, on the level-up message.
    pub level_up: Vec<u32>,

    pub skill_level_up: Option<u32>,

    pub ui_chat_open: Option<u32>,

    pub ui_chat_send: Option<u32>,

    pub ui_chat_cancel: Option<u32>,

    pub ui_menu_open: Option<u32>,

    pub ui_menu_move: Option<u32>,

    pub ui_menu_confirm: Option<u32>,

    pub ui_menu_cancel: Option<u32>,

    /// A confirm a window refuses.
    pub ui_menu_error: Option<u32>,

    /// The keys moved between two windows of one screen.
    pub ui_window_switch: Option<u32>,

    /// A target picked while there was none.
    pub target_set: Option<u32>,

    /// The target moved from one actor to another.
    pub target_change: Option<u32>,

    /// The target cycle key moved the target, after the set or change cue.
    pub target_cycle: Option<u32>,

    /// The Commands list opened from the world, on a target or on none.
    pub ui_commands_open: Option<u32>,

    /// The key that switches between the first-person and the chase camera.
    pub view_toggle: Option<u32>,

    /// The player's screenshot key, before the picture is written.
    pub screenshot: Option<u32>,

    /// A confirm advanced an event message page that waits for a key.
    pub event_page: Option<u32>,

    /// A furnishing being placed moved to another cell or wall slot.
    pub layout_step: Option<u32>,

    /// The Layout placed the furnishing.
    pub layout_place: Option<u32>,

    /// The target window accepted a confirm: a sub-target pick, or a talk to
    /// an actor in the world (also one the range or mount check refuses).
    pub target_confirm: Option<u32>,

    pub ui_command_ok: Option<u32>,

    pub ui_command_err: Option<u32>,
}

impl SystemSfxTable {
    /// Whether `event` is the sound that a menu window gives a confirm by itself:
    /// a confirm, cancel, error, window or target cue, or an Alarm Type preview.
    pub fn answers_a_confirm(&self, event: &SfxEvent) -> bool {
        let id = event.se_id;
        event.emitter.is_none()
            && ([
                self.ui_menu_confirm,
                self.ui_menu_cancel,
                self.ui_menu_error,
                self.ui_window_switch,
                self.target_confirm,
            ]
            .contains(&Some(id))
                || PARTY_INVITATION_SOUNDS.contains(&id))
    }

    /// The sounds of one target change. A request that leaves the target alone or drops it is
    /// silent. A cycle key adds its own cue after the set or change cue.
    pub fn target_cues(
        &self,
        before: Option<u32>,
        after: Option<u32>,
        cycled: bool,
    ) -> impl Iterator<Item = u32> {
        let moved = after.is_some() && before != after;
        let set = match before {
            None => self.target_set,
            Some(_) => self.target_change,
        };
        [
            set.filter(|_| moved),
            self.target_cycle.filter(|_| moved && cycled),
        ]
        .into_iter()
        .flatten()
    }

    /// The cues the pinned reference was observed to request, one field at a time.
    ///
    /// The menu cues are mapped: the main menu opening plays se000014, each cursor move
    /// se000001, a confirm se000002 and a cancel se000003 (reference sound log, game
    /// 30261102_0, baseline profile). Two observed sounds come from routine stages instead, so a table
    /// entry would play them twice. The level-up pair se012094 and se000007 comes from the
    /// `lvup` routine (scheduler_runtime dispatch_sound_stages). The sound after a win
    /// (se006084 unarmed, se006066 with a sword) is the weapon sheathe (`audio::weapon_draw`).
    /// The error and window switch cues are se000004 and se000013, the names the
    /// binary's cue functions load (FFXiMain 2026-11-02, 0x10037c50 and
    /// 0x10037e90). The target cues are system sounds 9 and 10, observed at the reference's sound
    /// wrappers (docs/world-target-sounds-paired-implement-084c-w18-20261223.json).
    /// The chat line, Commands list, view, screenshot, event page and Layout cues are read from
    /// the callers of those wrappers (docs/charts/audio-system-sound-triggers.md).
    /// Other cues stay unmapped until observed.
    pub fn reference_baseline() -> Self {
        Self {
            ui_menu_open: Some(14),
            ui_menu_move: Some(1),
            ui_menu_confirm: Some(2),
            ui_menu_cancel: Some(3),
            ui_menu_error: Some(4),
            ui_window_switch: Some(13),
            ui_chat_send: Some(2),
            ui_chat_cancel: Some(3),
            ui_commands_open: Some(11),
            view_toggle: Some(14),
            screenshot: Some(16),
            event_page: Some(15),
            layout_step: Some(8058),
            layout_place: Some(8060),
            target_set: Some(9),
            target_change: Some(10),
            target_cycle: Some(10),
            target_confirm: Some(9),
            party_call: Some(17),
            tell_received: Some(40),
            ..Self::default()
        }
    }
}

/// `/battlebgm`: battle music starts only from the player's own engagement. While it
/// is off, a party-claimed monster in reach starts it too.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BattleMusicSelfOnly(pub bool);

#[derive(Resource, Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct AudioMuteState {
    pub bgm: bool,

    pub sfx: bool,

    /// Master volume, 0.0..=1.0. Multiplied into every BGM and SFX gain at
    /// playback. Mute still hard-overrides to silence regardless of this.
    /// `#[serde(default = ...)]` keeps old audio.json (pre-volume) loading at
    /// full volume instead of silent.
    #[serde(default = "default_master_volume")]
    pub master: f32,

    /// Config > Gameplay Music Volume, 0.0..=1.0, applied under `master`.
    /// The level-to-gain curve is unobserved; the gain is linear in the level.
    /// It belongs to the character in play, so it is not saved with this resource.
    #[serde(skip, default = "default_master_volume")]
    pub music: f32,

    /// Config > Gameplay Sound Effects Volume, 0.0..=1.0, applied under
    /// `master` to sound effects and the zone's sounds. It belongs to the
    /// character in play, so it is not saved with this resource.
    #[serde(skip, default = "default_master_volume")]
    pub effects: f32,

    /// The title Config volume while the lobby is up. It replaces `music` and
    /// `effects`, which are in-world settings.
    #[serde(skip)]
    pub title: Option<TitleAudio>,
}

/// The gains of the title Config volume, each 0.0..=1.0 under `master`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleAudio {
    /// Linear gain of the title music.
    pub music_gain: f32,
    /// The sound effects level, on the scale of [`AudioMuteState::effects`].
    pub effects: f32,
}

impl Default for AudioMuteState {
    fn default() -> Self {
        // Not muted, full volume. The derived default would give master = 0.0
        // (f32::default), i.e. silent — wrong for a fresh install.
        Self {
            bgm: false,
            sfx: false,
            master: default_master_volume(),
            music: default_master_volume(),
            effects: default_master_volume(),
            title: None,
        }
    }
}

/// Full volume. New installs, pre-volume `audio.json` files and a character
/// with no stored volume start here.
fn default_master_volume() -> f32 {
    1.0
}

/// Volume menu step: 0..=100 in fives, stored as 0.0..=1.0.
pub const VOLUME_STEP: i32 = 5;

impl AudioMuteState {
    /// Master volume as an integer 0..=100 for menu display.
    pub fn master_pct(&self) -> i32 {
        (self.master * 100.0).round().clamp(0.0, 100.0) as i32
    }

    /// Gain of the music: silent while muted.
    pub fn bgm_gain(&self) -> f32 {
        if self.bgm {
            0.0
        } else {
            self.master * self.title.map_or(self.music, |title| title.music_gain)
        }
    }

    /// Gain of sound effects. Callers skip effects while `sfx` mutes them.
    pub fn sfx_gain(&self) -> f32 {
        self.master * self.effects_level()
    }

    /// The sound effects level in force: the title Config's in the lobby.
    pub fn effects_level(&self) -> f32 {
        self.title.map_or(self.effects, |title| title.effects)
    }

    /// Nudge master volume by `delta` steps of [`VOLUME_STEP`] percent,
    /// clamped to 0..=100. `delta` is +1 / -1 from the menu left/right.
    pub fn cycle_master(&mut self, delta: i32) {
        let pct = (self.master_pct() + delta * VOLUME_STEP).clamp(0, 100);
        self.master = pct as f32 / 100.0;
    }
}
