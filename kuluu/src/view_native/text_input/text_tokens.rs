//! Send-time text tokens: `<t>`, `<me>`, `<pos>` and the other value tokens in
//! the text of a sent line.
//!
//! The reference replaces these tokens when a line is sent, in typed lines and
//! macro lines alike: `/echo T=<t> ME=<me> POS=<pos>` printed
//! `T=Surveysixn ME=Surveysixr POS=(M-5)`, and a macro `/party Current
//! position: <pos>!` sent `Current position: (M-5)!`. Tokens it left alone,
//! such as `<st>` in an `/echo`, stay literal here too.
//!
//! The vitals, job and pet tokens print as the reference printed them in the
//! paired `/echo` trial of 2026-12-01 (kuluu-next-1yjl.57): `<hp>` `352/1414`,
//! `<hpp>` `24%`, `<mp>` `63/254`, `<mpp>` `24%`, `<tp>` `0`, `<job>`
//! `DNC99/BLM49`, `<mjob>` `DNC99`, `<sjob>` `BLM49`, `<pet>` `Carbuncle`,
//! `<pethpp>` and `<petmpp>` `100%`. `<pettp>` printed `0` with no pet out,
//! while the other pet tokens stayed literal.
//!
//! `<petra>` and `<gatebreach>` expand only while the player's allegiance marks
//! a Conflict match (docs/ballista-brenner-match-research-20261202.md section
//! 2.3): the reference left them literal under allegiance 0 and printed `3`,
//! `0`, `OFF` and `ON` under allegiance 3, with `<gatebreach>` literal again
//! under allegiance 5.
//!
//! Both input routes submit through `apply_chat_action`, so expansion has one
//! call site there. It rewrites the text of the parsed outcome (chat, tell,
//! echo), not the raw line: an action's target argument such as `/check <t>`
//! must stay a token for the slash parser, which resolves it to an entity id
//! rather than to a name that several monsters can share.
//!
//! `<st>` as the target of a check, `/attack`, `/target` or an emote holds the line for
//! the sub-target cursor. Tab moves the cursor, Enter sends the line again
//! with the token resolved to the pick, and Escape drops the line. With no
//! current target the pick becomes the target. In chat text `<st>` stays literal, as the reference
//! sent `/say hi <st>`.

use bevy::input::keyboard::Key;
use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::input_mode::{SubTargetAction, SubTargetState};
use kuluu_render::{Action, Bindings, ChatBuffer, InputMode, SceneState, Target};
use kuluu_snapshot::SceneSnapshot;

use super::{
    apply_chat_action, gather_filtered_sub_targets, ChatAction, CommandTx, FeatureOutcomes,
    KeyEventStreams, KeybindsStateRes, SessionGates, SlashWriters,
};
use crate::view_native::slash_commands::{in_conflict, SlashOutcome};
use crate::view_native::target_selection::{
    party_cursor,
    sub_target::{sync_sub_target_open, target_key_over_cursor},
};
use kuluu_session::state::AgentCommand;

/// Selects send-time token expansion and the sub-target hold. Without it,
/// sent lines keep their tokens literally, `/check <st>` is a command error,
/// and chat still works.
pub struct TextTokenPlugin;

impl Plugin for TextTokenPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<TextTokens>()
            .add_message::<UnresolvedTextToken>()
            .add_systems(
                Update,
                held_line_pick_system
                    .in_set(crate::view_native::slash_commands::SlashSystems::Parse)
                    .after(super::text_input_system)
                    .after(super::chat::ChatInputDispatchSet)
                    .after(super::macros::macro_run_system)
                    .before(super::mouse_nav_dispatch_system)
                    .before(crate::view_native::client_options::OptionCommandSet)
                    .before(crate::view_native::command_feedback::CommandFeedbackSet)
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

/// Presence marks expansion as selected. The values are read from the scene
/// at send time, so a macro's `/target` line affects its later `<t>` lines.
/// It also keeps the line that waits for a sub-target pick.
#[derive(Resource, Debug, Default)]
pub struct TextTokens {
    held: Option<String>,
    /// A menu made the held line, so its command error repeats no line.
    menu_line: bool,
    pick: Option<u32>,
    /// The last confirmed sub-target pick and the zone it was made in.
    last_sub_target: Option<(Option<u16>, u32)>,
}

impl TextTokens {
    /// Keep `line` until the sub-target cursor confirms or cancels.
    pub(super) fn hold(&mut self, line: String) {
        self.held = Some(line);
        self.menu_line = false;
    }

    /// Keeps the line of a menu row, such as an Emote List pick.
    pub(super) fn hold_menu_line(&mut self, line: String) {
        self.held = Some(line);
        self.menu_line = true;
    }

    /// Whether the line that is sent now came from a menu row.
    pub(super) fn sends_menu_line(&self) -> bool {
        self.menu_line && self.pick.is_some()
    }

    /// The last pick (`<lastst>`), dropped once the zone differs.
    pub(super) fn last_sub_target(&self, zone: Option<u16>) -> Option<u32> {
        self.last_sub_target
            .filter(|(picked_in, _)| *picked_in == zone)
            .map(|(_, id)| id)
    }

    /// The confirmed pick while the held line is sent again.
    pub(super) fn pick(&self) -> Option<u32> {
        self.pick
    }
}

/// What one key does to a held line's sub-target cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeldKey {
    Stay,
    Cancel,
    Confirm(u32),
}

/// One key on the held line's cursor. Tab moves to the next candidate in the
/// view-sweep order and Shift+Tab to the previous one. Both leave self out
/// while another candidate qualifies: the reference never came back to self
/// in six presses. Arrows stay with the camera.
fn held_line_key(
    key: &Key,
    shift: bool,
    bindings: &Bindings,
    state: &mut SubTargetState,
    ents: &[kuluu_render::sub_target::SubTargetEntity],
) -> HeldKey {
    use ffxi_vocab::valid_target::TargetFlags;
    use kuluu_render::sub_target;
    let flags = TargetFlags(state.flags);
    if let Some(id) = state.candidate {
        if !ents
            .iter()
            .any(|e| e.id == id && sub_target::entity_valid(flags, e))
        {
            state.candidate = sub_target::initial_candidate(flags, None, ents);
        }
    }
    if let Some(cursor) = state.party.as_mut() {
        if party_cursor::row_key(key, bindings, cursor) {
            return HeldKey::Stay;
        }
    }
    if state.party.is_none() && bindings.matches_logical(Action::CycleTarget, key) {
        let others: Vec<_> = ents.iter().filter(|e| !e.is_self).copied().collect();
        let pool = if others.iter().any(|e| sub_target::entity_valid(flags, e)) {
            &others[..]
        } else {
            ents
        };
        state.candidate = sub_target::cycle_candidate(flags, state.candidate, pool, shift);
        return HeldKey::Stay;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        return HeldKey::Cancel;
    }
    if bindings.matches_logical(Action::NavConfirm, key)
        || bindings.matches_logical(Action::ConfirmAction, key)
    {
        let picked = match &state.party {
            Some(cursor) => cursor.member(),
            None => state.candidate,
        };
        return picked.map_or(HeldKey::Stay, HeldKey::Confirm);
    }
    HeldKey::Stay
}

/// The world state a held line's pick reads and the submit path it re-enters,
/// bundled so the pick system stays one readable parameter list.
#[derive(bevy::ecs::system::SystemParam)]
struct HeldLinePick<'w, 's> {
    cmd_tx: Res<'w, CommandTx>,
    bindings: ResMut<'w, Bindings>,
    keybinds_state: ResMut<'w, KeybindsStateRes>,
    mode: ResMut<'w, InputMode>,
    target: Res<'w, Target>,
    assigner: kuluu_render::target_request::TargetAssigner<'w>,
    scene_state: ResMut<'w, SceneState>,
    session_gates: SessionGates<'w>,
    slash_writers: SlashWriters<'w, 's>,
    outcomes: FeatureOutcomes<'w>,
    cutscene_mode: Res<'w, kuluu_render::cutscene::CutsceneMode>,
}

/// Owns the keys of a held line's sub-target cursor. The keys of the frame
/// that opened it belong to the line's own submit and are skipped.
fn held_line_pick_system(
    mut events: KeyEventStreams,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    p: HeldLinePick,
    mut armed: Local<bool>,
) {
    let HeldLinePick {
        cmd_tx,
        mut bindings,
        mut keybinds_state,
        mut mode,
        target,
        mut assigner,
        mut scene_state,
        session_gates,
        mut slash_writers,
        mut outcomes,
        cutscene_mode,
    } = p;
    let pad: Vec<(Key, KeyCode)> = events
        .pad
        .read()
        .map(|e| (e.0.logical_key.clone(), e.0.key_code))
        .collect();
    let pressed: Vec<(Key, KeyCode)> = events
        .keyboard
        .read()
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| (ev.logical_key.clone(), ev.key_code))
        .chain(pad)
        .collect();
    let shift = keys.is_some_and(|k| k.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]));
    let picking =
        matches!(&*mode, InputMode::SubTarget(st) if st.action == SubTargetAction::HeldLine);
    let Some(tokens) = slash_writers.text_tokens.as_deref_mut() else {
        return;
    };
    if !picking {
        // Another owner closed the cursor, for example a zone change.
        tokens.held = None;
        *armed = false;
        return;
    }
    if !std::mem::replace(&mut *armed, true) {
        return;
    }
    if super::dialog::cutscene_input_locked(&cutscene_mode, &scene_state) {
        return;
    }
    for (key, key_code) in pressed {
        let InputMode::SubTarget(state) = &mut *mode else {
            return;
        };
        let sources = slash_writers.pick_sources();
        if target_key_over_cursor(state, key_code, &bindings, &scene_state, &sources) {
            continue;
        }
        let ents = gather_filtered_sub_targets(&scene_state, state.candidate_filter);
        match held_line_key(&key, shift, &bindings, state, &ents) {
            HeldKey::Stay => {}
            HeldKey::Cancel => {
                *armed = false;
                if let Some(tokens) = slash_writers.text_tokens.as_deref_mut() {
                    tokens.held = None;
                }
                *mode = (*state.return_to).clone();
                return;
            }
            HeldKey::Confirm(id) => {
                *armed = false;
                let Some(line) = slash_writers.text_tokens.as_deref_mut().and_then(|tokens| {
                    tokens.pick = Some(id);
                    tokens.last_sub_target = Some((scene_state.snapshot.zone_id, id));
                    tokens.held.take()
                }) else {
                    *mode = InputMode::World;
                    return;
                };
                if let Some(picks) = slash_writers.sub_target_picks.as_deref_mut() {
                    picks.record();
                }
                let mut picked = assigner.draft(&target);
                if picked.id.is_none() {
                    picked.id = Some(id);
                }
                // A menu that held the line stays open after its pick.
                let held_by = match &*state.return_to {
                    InputMode::Menu(stack) => Some(InputMode::Menu(stack.clone())),
                    _ => None,
                };
                *mode = InputMode::Chat(ChatBuffer::with_prefix(&line));
                // The cursor is gone before the line runs, so `/attack` does not refuse it.
                sync_sub_target_open(&mode, &mut scene_state);
                let entities = scene_state.snapshot.entities.clone();
                let self_pos = scene_state.snapshot.self_pos.pos;
                let current_target = picked.id;
                let fishing_gate = slash_writers.fishing_spot.0;
                apply_chat_action(
                    ChatAction::Submit,
                    &mut mode,
                    &entities,
                    self_pos,
                    current_target,
                    &mut picked,
                    &cmd_tx.0,
                    &mut scene_state,
                    &mut bindings,
                    &mut keybinds_state,
                    #[cfg(unix)]
                    session_gates.agent_paused.as_deref(),
                    session_gates.session_event_tx.as_deref(),
                    fishing_gate,
                    &mut slash_writers,
                    &mut outcomes,
                );
                assigner.commit(&target, &picked);
                if let Some(tokens) = slash_writers.text_tokens.as_deref_mut() {
                    tokens.pick = None;
                }
                if let Some(menu) = held_by {
                    *mode = menu;
                }
                return;
            }
        }
    }
}

/// A known token that had no value when its line was sent, such as `<t>` with
/// nothing targeted. The token stays literal in the sent text. Sub-target
/// tokens (`<st>`) are not reported; they need the picker, not a value.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedTextToken {
    pub token: String,
}

/// The token values for one send.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenValues {
    pub target_name: Option<String>,
    pub self_name: Option<String>,
    /// The map grid square in the reference's `(M-5)` form.
    pub grid_cell: Option<String>,
    /// The focus target's name while focus targeting is enabled (`<focust>`).
    pub focus_name: Option<String>,
    /// The name of the monster the party battles (`<bt>`): the engaged
    /// target, or else a monster the party or alliance has claimed.
    pub battle_name: Option<String>,
    /// The last sub-target pick's name (`<lastst>`).
    pub last_sub_target_name: Option<String>,
    /// Names in the eighteen `<pN>`/`<aNN>` slots
    /// (`crate::view_native::party_slots::slot_occupants`), in slot order.
    pub party_slots: Vec<Option<String>>,
    /// The player's HP, MP and TP, or `None` before the vitals and the
    /// maximums of 0x061 arrive.
    pub vitals: Option<VitalTexts>,
    /// Main job and level as `DNC99` (`<mjob>`).
    pub main_job: Option<String>,
    /// Support job and level as `BLM49` (`<sjob>`), or `None` without one.
    /// Without a support job the reference leaves `<sjob>` literal.
    pub sub_job: Option<String>,
    /// `<job>`: the main and support jobs as `DNC99/BLM49`, or the main job
    /// alone as `RDM76` without a support job.
    pub job: Option<String>,
    /// The own pet, or `None` with no pet out.
    pub pet: Option<PetTexts>,
    /// The Petra count (`<petra>`), or `None` outside a Conflict match.
    pub petra: Option<String>,
    /// `ON` or `OFF` (`<gatebreach>`), or `None` outside a Conflict match and
    /// for the two Brenner sides.
    pub gate_breach: Option<&'static str>,
}

/// The Wyvern and Griffon sides, for which `<gatebreach>` stays literal.
const BRENNER_ALLEGIANCES: std::ops::RangeInclusive<u8> = 5..=6;

/// Vitals token texts as the reference printed them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VitalTexts {
    /// Current and maximum HP as `352/1414`.
    pub hp: String,
    /// The server's HP percentage as `24%`.
    pub hpp: String,
    pub mp: String,
    pub mpp: String,
    pub tp: String,
}

/// Pet token texts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PetTexts {
    pub name: Option<String>,
    pub hpp: String,
    pub mpp: String,
    pub tp: String,
}

/// The names in the eighteen `<pN>`/`<aNN>` slots, the own party in
/// `row_order`.
fn party_slot_names(
    snapshot: &SceneSnapshot,
    self_name: Option<&String>,
    row_order: &[u32],
) -> Vec<Option<String>> {
    use crate::view_native::party_slots::{slot_occupants, SlotOccupant};
    slot_occupants(&snapshot.party, snapshot.self_char_id, row_order)
        .iter()
        .map(|occupant| match occupant {
            Some(SlotOccupant::Member(member)) => {
                member.name.clone().filter(|n| !n.is_empty()).or_else(|| {
                    self_name
                        .filter(|_| Some(member.id) == snapshot.self_char_id)
                        .cloned()
                })
            }
            Some(SlotOccupant::SelfPlayer) => self_name.cloned(),
            None => None,
        })
        .collect()
}

impl TokenValues {
    /// Puts the `<pN>` names in the order Party > Rearrange gave the own
    /// party's list.
    pub fn with_party_order(mut self, snapshot: &SceneSnapshot, row_order: &[u32]) -> Self {
        let self_name = self.self_name.clone();
        self.party_slots = party_slot_names(snapshot, self_name.as_ref(), row_order);
        self
    }

    /// Values from the published scene. `grid_cell` is the selected map cell's
    /// label (`CurrentMapCell::label`); without one `<pos>` has no value.
    pub fn from_scene(
        snapshot: &SceneSnapshot,
        target: Option<u32>,
        grid_cell: Option<String>,
    ) -> Self {
        let target_name = target
            .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
            .and_then(|e| e.name.clone())
            .filter(|name| !name.is_empty());
        let self_name = snapshot
            .char_name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| {
                snapshot
                    .self_char_id
                    .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
                    .and_then(|e| e.name.clone())
            });
        let party_slots = party_slot_names(snapshot, self_name.as_ref(), &[]);
        let self_row = snapshot
            .self_char_id
            .filter(|_| snapshot.self_vitals_ready)
            .and_then(|id| snapshot.party.iter().find(|m| m.id == id));
        let vitals = self_row.zip(snapshot.stats).map(|(row, stats)| VitalTexts {
            hp: format!("{}/{}", row.hp, stats.hp_max),
            hpp: format!("{}%", row.hp_pct),
            mp: format!("{}/{}", row.mp, stats.mp_max),
            mpp: format!("{}%", row.mp_pct),
            tp: row.tp.to_string(),
        });
        // 0x061 carries both jobs and levels together; the party row is the
        // fallback, as for the status window.
        let jobs = snapshot
            .received_clistatus_jobs
            .map(|j| (j.main_job, j.main_level, j.sub_job, j.sub_level))
            .or_else(|| self_row.map(|m| (m.main_job, m.main_job_lv, m.sub_job, m.sub_job_lv)))
            .filter(|(main, level, ..)| *main != 0 && *level != 0);
        let job_text = |job: u8, level: u8| {
            ffxi_vocab::job_names::abbrev(u16::from(job)).map(|code| format!("{code}{level}"))
        };
        let main_job = jobs.and_then(|(job, level, ..)| job_text(job, level));
        let sub_job = jobs
            .filter(|(.., sub, level)| *sub != 0 && *level != 0)
            .and_then(|(.., sub, level)| job_text(sub, level));
        let job = main_job.as_ref().map(|main| match sub_job.as_ref() {
            Some(sub) => format!("{main}/{sub}"),
            None => main.clone(),
        });
        let pet = snapshot.own_pet.as_ref().map(|pet| PetTexts {
            name: pet.name.clone().filter(|n| !n.is_empty()),
            hpp: format!("{}%", pet.hp_pct),
            mpp: format!("{}%", pet.mp_pct),
            tp: pet.tp.to_string(),
        });
        let allegiance = snapshot
            .self_char_id
            .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
            .map(|e| e.char_flags.allegiance)
            .filter(|&a| in_conflict(a));
        let petra = allegiance.map(|_| snapshot.self_conflict.petra_count.to_string());
        let gate_breach = allegiance
            .filter(|a| !BRENNER_ALLEGIANCES.contains(a))
            .map(|_| match snapshot.self_conflict.gate_breach {
                true => "ON",
                false => "OFF",
            });
        Self {
            petra,
            gate_breach,
            target_name,
            self_name,
            grid_cell,
            focus_name: None,
            battle_name: None,
            last_sub_target_name: None,
            party_slots,
            vitals,
            main_job,
            sub_job,
            job,
            pet,
        }
    }

    /// The same values with the focus target's name filled in.
    pub fn with_focus(mut self, focus_name: Option<String>) -> Self {
        self.focus_name = focus_name;
        self
    }

    /// The same values with the names of the battle target and of the last
    /// sub-target pick filled in, each looked up among the scene's entities.
    ///
    /// The reference expanded `<bt>` while idle as long as a party member or
    /// pet fought a party-claimed monster
    /// (docs/text-token-sweep-paired-observations-implement-0e8f-w63-20261224.json).
    /// Which of two claimed monsters it names is unobserved; the lowest id is
    /// taken here.
    pub fn with_battle_and_last_pick(
        mut self,
        snapshot: &SceneSnapshot,
        last_pick: Option<u32>,
    ) -> Self {
        let name_of = |id: u32| {
            snapshot
                .entities
                .iter()
                .find(|e| e.id == id)
                .and_then(|e| e.name.clone())
                .filter(|name| !name.is_empty())
        };
        let engaged = match snapshot.current_goal {
            Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => name_of(target_id),
            _ => None,
        };
        self.battle_name = engaged.or_else(|| {
            let ctx = kuluu_render::name_claim::SelfContext {
                self_id: snapshot.self_char_id,
                party: &snapshot.party,
                self_server_status: snapshot.self_server_status,
                live_dead: None,
            };
            snapshot
                .entities
                .iter()
                .filter(|e| kuluu_render::name_claim::is_party_claimed(e, ctx))
                .map(|e| e.id)
                .min()
                .and_then(name_of)
        });
        self.last_sub_target_name = last_pick.and_then(name_of);
        self
    }

    fn value(&self, token: &str) -> Option<Option<&str>> {
        match token {
            "t" => Some(self.target_name.as_deref()),
            "me" => Some(self.self_name.as_deref()),
            "pos" => Some(self.grid_cell.as_deref()),
            "petra" => Some(self.petra.as_deref()),
            "gatebreach" => Some(self.gate_breach),
            "focust" => Some(self.focus_name.as_deref()),
            "bt" => Some(self.battle_name.as_deref()),
            "lastst" => Some(self.last_sub_target_name.as_deref()),
            "hp" | "hpp" | "mp" | "mpp" | "tp" => Some(self.vitals.as_ref().map(|v| match token {
                "hp" => v.hp.as_str(),
                "hpp" => v.hpp.as_str(),
                "mp" => v.mp.as_str(),
                "mpp" => v.mpp.as_str(),
                _ => v.tp.as_str(),
            })),
            "job" => Some(self.job.as_deref()),
            "mjob" => Some(self.main_job.as_deref()),
            "sjob" => Some(self.sub_job.as_deref()),
            "pet" => Some(self.pet.as_ref().and_then(|p| p.name.as_deref())),
            "pethpp" => Some(self.pet.as_ref().map(|p| p.hpp.as_str())),
            "petmpp" => Some(self.pet.as_ref().map(|p| p.mpp.as_str())),
            // With no pet out the reference printed 0.
            "pettp" => Some(Some(self.pet.as_ref().map_or("0", |p| p.tp.as_str()))),
            _ => {
                let slot = crate::view_native::party_slots::token_slot(token)?;
                Some(self.party_slots.get(slot).and_then(|n| n.as_deref()))
            }
        }
    }
}

/// `text` with every resolvable token replaced, and the known tokens that had
/// no value. Token names match without regard to case. Unknown tokens and
/// unresolved ones stay as typed.
pub fn expand(text: &str, values: &TokenValues) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut unresolved = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after
            .find(['<', '>'])
            .filter(|&i| after.as_bytes()[i] == b'>')
        else {
            out.push('<');
            rest = after;
            continue;
        };
        let name = &after[..close];
        let typed = &rest[open..open + close + 2];
        match values.value(&name.to_ascii_lowercase()) {
            Some(Some(value)) => out.push_str(value),
            Some(None) => {
                unresolved.push(typed.to_string());
                out.push_str(typed);
            }
            None => out.push_str(typed),
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    (out, unresolved)
}

/// Expand the text a parsed slash outcome sends or prints. Other outcomes,
/// including actions with target tokens, pass through unchanged.
pub fn expand_outcome(outcome: &mut SlashOutcome, values: &TokenValues) -> Vec<String> {
    let mut unresolved = Vec::new();
    let mut apply = |text: &mut String| {
        let (expanded, missing) = expand(text, values);
        *text = expanded;
        unresolved.extend(missing);
    };
    match outcome {
        SlashOutcome::Command(AgentCommand::Chat { text, .. })
        | SlashOutcome::SendChatChannel { text, .. }
        | SlashOutcome::Echo(text) => apply(text),
        SlashOutcome::Command(AgentCommand::Tell { to, text }) => {
            apply(to);
            apply(text);
        }
        _ => {}
    }
    unresolved
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kuluu_snapshot::{Entity as WireEntity, Vec3 as WireVec3};

    pub(crate) fn named_entity(id: u32, name: &str) -> WireEntity {
        WireEntity {
            id,
            act_index: id as u16,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: Some(name.into()),
            pos: WireVec3::default(),
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    fn values() -> TokenValues {
        TokenValues {
            target_name: Some("Surveysixn".into()),
            self_name: Some("Surveysixr".into()),
            grid_cell: Some("(M-5)".into()),
            ..Default::default()
        }
    }

    #[test]
    fn p0_is_the_player_whatever_the_server_order() {
        let member = |id: u32, name: &str| kuluu_snapshot::PartyMember {
            id,
            name: Some(name.into()),
            ..crate::view_native::slash_commands::tests::party_member(id, id as u16, 0)
        };
        let snapshot = SceneSnapshot {
            self_char_id: Some(2),
            party: vec![member(1, "Lead"), member(2, "Me")],
            ..Default::default()
        };
        let values = TokenValues::from_scene(&snapshot, None, None);
        assert_eq!(expand("<p0> <p1>", &values).0, "Me Lead");
    }

    #[test]
    fn conflict_tokens_follow_allegiance() {
        let at = |allegiance: u8, gate_breach: bool| {
            let mut me = named_entity(2, "Me");
            me.char_flags.allegiance = allegiance;
            let snapshot = SceneSnapshot {
                self_char_id: Some(2),
                entities: vec![me],
                self_conflict: kuluu_snapshot::SelfConflict {
                    board: Default::default(),
                    petra_count: 3,
                    gate_breach,
                },
                ..Default::default()
            };
            let values = TokenValues::from_scene(&snapshot, None, None);
            expand("<petra> <GateBreach>", &values).0
        };
        assert_eq!(at(3, true), "3 ON");
        assert_eq!(at(2, false), "3 OFF");
        for brenner in [5, 6] {
            assert_eq!(at(brenner, true), "3 <GateBreach>");
        }
        for outside in [0, 1, 8, 9, 0x28, 0x2b, 100] {
            assert_eq!(at(outside, true), "<petra> <GateBreach>", "{outside}");
        }
    }

    #[test]
    fn focus_and_party_tokens_expand() {
        let values = TokenValues {
            focus_name: Some("Friend".into()),
            party_slots: vec![Some("Selfy".into()), Some("Friend".into())],
            ..Default::default()
        };
        let (text, missing) = expand("<focust> <p0> <p1> <p2> <ft> <fthpp>", &values);
        assert_eq!(text, "Friend Selfy Friend <p2> <ft> <fthpp>");
        assert_eq!(missing, vec!["<p2>".to_string()]);
        assert_eq!(expand("<focust>", &TokenValues::default()).0, "<focust>");
    }

    #[test]
    fn party_slots_follow_the_players_own_party() {
        let member = |id: u32, name: &str, party_no: u8| kuluu_snapshot::PartyMember {
            id,
            name: Some(name.into()),
            ..crate::view_native::slash_commands::tests::party_member(id, id as u16, party_no)
        };
        // The player is in party 1; party 0 is the other alliance party.
        let snapshot = SceneSnapshot {
            self_char_id: Some(4),
            party: vec![
                member(1, "OtherLead", 0),
                member(2, "OtherMate", 0),
                member(5, "Mate", 1),
                member(4, "Me", 1),
            ],
            ..Default::default()
        };
        let values = TokenValues::from_scene(&snapshot, None, None);
        let (text, missing) = expand("<p0> <p1> <p2> <a10> <a11> <a12> <a20> <a21>", &values);
        assert_eq!(text, "Me Mate <p2> OtherLead OtherMate <a12> <a20> <a21>");
        assert_eq!(
            missing,
            vec![
                "<p2>".to_string(),
                "<a12>".to_string(),
                "<a20>".to_string(),
                "<a21>".to_string()
            ]
        );

        // Solo, only `<p0>` is the player and no alliance slot resolves.
        let solo = SceneSnapshot {
            char_name: Some("Me".into()),
            ..Default::default()
        };
        let values = TokenValues::from_scene(&solo, None, None);
        assert_eq!(expand("<p0> <p1> <a10>", &values).0, "Me <p1> <a10>");
    }

    #[test]
    fn alliance_slots_list_the_other_parties_in_list_order() {
        let member = |id: u32, name: &str, party_no: u8| kuluu_snapshot::PartyMember {
            id,
            name: Some(name.into()),
            ..crate::view_native::slash_commands::tests::party_member(id, id as u16, party_no)
        };
        // The player is in party 1; parties 0 and 2 are the other alliance parties.
        let snapshot = SceneSnapshot {
            self_char_id: Some(1),
            party: vec![
                member(2, "HighLead", 2),
                member(1, "Me", 1),
                member(3, "LowLead", 0),
                member(4, "LowMate", 0),
                member(5, "HighMate", 2),
            ],
            ..Default::default()
        };
        let values = TokenValues::from_scene(&snapshot, None, None);
        assert_eq!(
            expand("<p0> <p1> <a10> <a11> <a12> <a20> <a21> <a22>", &values).0,
            "Me <p1> HighLead HighMate <a12> LowLead LowMate <a22>"
        );
    }

    /// Reference trial of 2026-12-20: engaged on a Pugil, `<bt>` printed
    /// `Pugil`; after a sub-target pick `<lastst>` printed the pick.
    #[test]
    fn battle_and_last_pick_tokens_take_scene_names() {
        let mut snapshot = SceneSnapshot::default();
        snapshot.entities.push(named_entity(9, "Pugil"));
        snapshot.entities.push(named_entity(10, "Worm"));
        snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: 9,
            attack_issued: true,
        });
        let values = TokenValues::default().with_battle_and_last_pick(&snapshot, Some(10));
        let (text, missing) = expand("<bt> <lastst> <BT>", &values);
        assert_eq!(text, "Pugil Worm Pugil");
        assert!(missing.is_empty());
        snapshot.current_goal = None;
        let values = TokenValues::default().with_battle_and_last_pick(&snapshot, None);
        let (text, missing) = expand("<bt> <lastst>", &values);
        assert_eq!(text, "<bt> <lastst>");
        assert_eq!(missing, vec!["<bt>".to_string(), "<lastst>".to_string()]);
    }

    #[test]
    fn solo_party_row_without_a_name_takes_the_player_name() {
        let snapshot = SceneSnapshot {
            self_char_id: Some(1),
            char_name: Some("Me".into()),
            party: vec![kuluu_snapshot::PartyMember {
                name: None,
                ..crate::view_native::slash_commands::tests::party_member(1, 1, 0)
            }],
            ..Default::default()
        };
        let values = TokenValues::from_scene(&snapshot, None, None);
        assert_eq!(expand("<p0> <p1>", &values).0, "Me <p1>");
    }

    #[test]
    fn battle_token_takes_a_party_claimed_monster_while_idle() {
        let mut snapshot = SceneSnapshot {
            self_char_id: Some(1),
            party: vec![
                crate::view_native::slash_commands::tests::party_member(1, 1, 0),
                crate::view_native::slash_commands::tests::party_member(2, 2, 0),
            ],
            ..Default::default()
        };
        let mut hare = named_entity(9, "Forest Hare");
        hare.kind = kuluu_snapshot::EntityKind::Mob;
        snapshot.entities.push(hare);
        let bt = |snapshot: &SceneSnapshot| {
            let values = TokenValues::default().with_battle_and_last_pick(snapshot, None);
            expand("<bt>", &values).0
        };
        assert_eq!(bt(&snapshot), "<bt>");
        snapshot.entities[0].claim_id = 2;
        assert_eq!(bt(&snapshot), "Forest Hare");
        snapshot.entities[0].claim_id = 77;
        assert_eq!(bt(&snapshot), "<bt>");
    }

    #[test]
    fn last_sub_target_is_dropped_in_another_zone() {
        let tokens = TextTokens {
            last_sub_target: Some((Some(101), 9)),
            ..Default::default()
        };
        assert_eq!(tokens.last_sub_target(Some(101)), Some(9));
        assert_eq!(tokens.last_sub_target(Some(102)), None);
    }

    #[test]
    fn each_token_takes_its_value() {
        let (text, missing) = expand("T=<t> ME=<me> POS=<pos>", &values());
        assert_eq!(text, "T=Surveysixn ME=Surveysixr POS=(M-5)");
        assert!(missing.is_empty());
    }

    #[test]
    fn the_reference_echo_line_keeps_sub_target_tokens() {
        let (text, missing) = expand("T=<t> ME=<me> POS=<pos> ST=<st> STPC=<stpc>", &values());
        assert_eq!(
            text,
            "T=Surveysixn ME=Surveysixr POS=(M-5) ST=<st> STPC=<stpc>"
        );
        assert!(missing.is_empty());
    }

    #[test]
    fn unknown_tokens_and_stray_brackets_stay_literal() {
        for line in ["<zz> <> a < b > c", "1 < 2", "<<t>", "<t", "x>y"] {
            let (text, _) = expand(line, &TokenValues::default());
            assert_eq!(text, line);
        }
        assert_eq!(expand("<<t>", &values()).0, "<Surveysixn");
    }

    #[test]
    fn token_names_ignore_case() {
        assert_eq!(
            expand("<T> <Me> <POS>", &values()).0,
            "Surveysixn Surveysixr (M-5)"
        );
    }

    #[test]
    fn no_target_leaves_the_token_and_reports_it() {
        let values = TokenValues {
            target_name: None,
            ..values()
        };
        let (text, missing) = expand("Help! I'm being chased by <t> at: <pos>!", &values);
        assert_eq!(text, "Help! I'm being chased by <t> at: (M-5)!");
        assert_eq!(missing, vec!["<t>".to_string()]);
    }

    #[test]
    fn outcomes_with_text_expand_and_actions_do_not() {
        let mut chat = SlashOutcome::Command(AgentCommand::Chat {
            kind: 4,
            text: "Current position: <pos>!".into(),
        });
        expand_outcome(&mut chat, &values());
        assert!(matches!(
            chat,
            SlashOutcome::Command(AgentCommand::Chat { ref text, .. }) if text == "Current position: (M-5)!"
        ));

        let mut tell = SlashOutcome::Command(AgentCommand::Tell {
            to: "<t>".into(),
            text: "I am <me>".into(),
        });
        expand_outcome(&mut tell, &values());
        assert!(matches!(
            tell,
            SlashOutcome::Command(AgentCommand::Tell { ref to, ref text })
                if to == "Surveysixn" && text == "I am Surveysixr"
        ));

        let mut echo = SlashOutcome::Echo("<me>".into());
        expand_outcome(&mut echo, &values());
        assert!(matches!(echo, SlashOutcome::Echo(ref t) if t == "Surveysixr"));

        let mut target = SlashOutcome::SetTarget(Some(7));
        assert!(expand_outcome(&mut target, &values()).is_empty());
    }

    #[test]
    fn values_come_from_the_scene() {
        let mut snapshot = SceneSnapshot {
            char_name: Some("Surveysixr".into()),
            ..Default::default()
        };
        snapshot.entities.push(named_entity(20, "Surveysixn"));
        let got = TokenValues::from_scene(&snapshot, Some(20), Some("(D-8)".into()));
        assert_eq!(got.target_name.as_deref(), Some("Surveysixn"));
        assert_eq!(got.self_name.as_deref(), Some("Surveysixr"));
        assert_eq!(got.grid_cell.as_deref(), Some("(D-8)"));

        let none = TokenValues::from_scene(&snapshot, None, None);
        assert_eq!(none.target_name, None);
        assert_eq!(none.grid_cell, None);
    }

    /// The reference's DNC99/BLM49 fixture of the 2026-12-01 `/echo` trial.
    fn dancer_scene() -> SceneSnapshot {
        let me = kuluu_snapshot::PartyMember {
            hp: 352,
            mp: 63,
            tp: 0,
            hp_pct: 24,
            mp_pct: 24,
            main_job: 19,
            main_job_lv: 99,
            sub_job: 4,
            sub_job_lv: 49,
            ..crate::view_native::slash_commands::tests::party_member(7, 7, 0)
        };
        SceneSnapshot {
            self_char_id: Some(7),
            self_vitals_ready: true,
            party: vec![me],
            stats: Some(kuluu_snapshot::CharStats {
                hp_max: 1414,
                mp_max: 254,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn vitals_and_job_tokens_print_the_reference_forms() {
        let values = TokenValues::from_scene(&dancer_scene(), None, None);
        let (text, missing) = expand(
            "HP=<hp> HPP=<hpp> MP=<mp> MPP=<mpp> TP=<tp> JOB=<job> <mjob> <sjob> <pettp> <pet>",
            &values,
        );
        assert_eq!(
            text,
            "HP=352/1414 HPP=24% MP=63/254 MPP=24% TP=0 JOB=DNC99/BLM49 DNC99 BLM49 0 <pet>"
        );
        assert_eq!(missing, vec!["<pet>".to_string()]);
    }

    #[test]
    fn vitals_wait_for_readiness_and_maximums() {
        let mut scene = dancer_scene();
        scene.stats = None;
        let values = TokenValues::from_scene(&scene, None, None);
        assert_eq!(expand("<hp> <tp>", &values).0, "<hp> <tp>");

        let mut scene = dancer_scene();
        scene.self_vitals_ready = false;
        let values = TokenValues::from_scene(&scene, None, None);
        assert_eq!(expand("<hpp>", &values).0, "<hpp>");
    }

    #[test]
    fn jobs_prefer_the_status_packet_and_omit_a_missing_support_job() {
        let mut scene = dancer_scene();
        scene.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 1,
            main_level: 75,
            sub_job: 0,
            sub_level: 0,
        });
        let values = TokenValues::from_scene(&scene, None, None);
        assert_eq!(
            expand("<mjob> <sjob> <job>", &values).0,
            "WAR75 <sjob> WAR75"
        );
    }

    #[test]
    fn pet_tokens_read_the_own_pet() {
        let mut scene = dancer_scene();
        scene.own_pet = Some(kuluu_snapshot::PetState {
            name: Some("Carbuncle".into()),
            hp_pct: 100,
            mp_pct: 100,
            tp: 0,
            ..Default::default()
        });
        let values = TokenValues::from_scene(&scene, None, None);
        assert_eq!(
            expand("<pet> <pethpp> <petmpp> <pettp>", &values).0,
            "Carbuncle 100% 100% 0"
        );

        // Without a pet only `<pettp>` prints a value, as the reference does.
        scene.own_pet = None;
        let values = TokenValues::from_scene(&scene, None, None);
        let (text, missing) = expand("<pet> <pethpp> <petmpp> <pettp>", &values);
        assert_eq!(text, "<pet> <pethpp> <petmpp> 0");
        assert_eq!(
            missing,
            vec![
                "<pet>".to_string(),
                "<pethpp>".to_string(),
                "<petmpp>".to_string()
            ]
        );
    }

    fn candidate(id: u32, dist: f32, is_self: bool) -> kuluu_render::sub_target::SubTargetEntity {
        kuluu_render::sub_target::SubTargetEntity {
            id,
            is_self,
            is_pc: is_self,
            is_party: false,
            is_alliance: false,
            is_enemy: false,
            is_npc: !is_self,
            is_own_pet: false,
            is_dead: false,
            dist_sq: dist * dist,
            bearing: 0.0,
            ahead: true,
            in_range: dist <= kuluu_render::sub_target::SUB_TARGET_RANGE,
            drawn: true,
        }
    }

    fn held_state(candidate: Option<u32>) -> SubTargetState {
        let flags = kuluu_render::sub_target::action_flags(SubTargetAction::HeldLine);
        let mut state = SubTargetState::open(SubTargetAction::HeldLine, flags.0, InputMode::World);
        state.candidate = candidate;
        state
    }

    #[test]
    fn tab_leaves_self_out_while_another_candidate_qualifies() {
        let bindings = Bindings::default();
        let ents = [
            candidate(1, 0.0, true),
            candidate(30, 6.5, false),
            candidate(40, 7.1, false),
        ];
        let mut state = held_state(Some(1));
        let mut seen = Vec::new();
        for _ in 0..4 {
            assert_eq!(
                held_line_key(&Key::Tab, false, &bindings, &mut state, &ents),
                HeldKey::Stay
            );
            seen.push(state.candidate);
        }
        assert_eq!(seen, [Some(30), Some(40), Some(30), Some(40)]);

        let alone = [candidate(1, 0.0, true)];
        let mut state = held_state(Some(1));
        held_line_key(&Key::Tab, false, &bindings, &mut state, &alone);
        assert_eq!(state.candidate, Some(1));
    }

    #[test]
    fn shift_tab_cycles_backwards_and_starts_from_the_last_candidate() {
        let bindings = Bindings::default();
        let mut ents = [
            candidate(1, 0.0, true),
            candidate(30, 6.5, false),
            candidate(40, 7.1, false),
            candidate(50, 9.0, false),
        ];
        ents[1].bearing = 0.2;
        ents[2].bearing = 0.8;
        ents[3].bearing = 5.6;
        let mut state = held_state(Some(1));
        let mut seen = Vec::new();
        for _ in 0..4 {
            held_line_key(&Key::Tab, true, &bindings, &mut state, &ents);
            seen.push(state.candidate);
        }
        assert_eq!(seen, [Some(50), Some(40), Some(30), Some(50)]);
        let mut state = held_state(Some(1));
        let mut forward = Vec::new();
        for _ in 0..4 {
            held_line_key(&Key::Tab, false, &bindings, &mut state, &ents);
            forward.push(state.candidate);
        }
        assert_eq!(forward, [Some(30), Some(40), Some(50), Some(30)]);
    }

    #[test]
    fn enter_confirms_the_candidate_and_escape_cancels() {
        let bindings = Bindings::default();
        let ents = [candidate(1, 0.0, true), candidate(30, 6.5, false)];
        let mut state = held_state(Some(30));
        assert_eq!(
            held_line_key(&Key::Enter, false, &bindings, &mut state, &ents),
            HeldKey::Confirm(30)
        );
        assert_eq!(
            held_line_key(&Key::Escape, false, &bindings, &mut state, &ents),
            HeldKey::Cancel
        );
        // Arrows turn the camera in the reference and leave the cursor.
        assert_eq!(
            held_line_key(&Key::ArrowRight, false, &bindings, &mut state, &ents),
            HeldKey::Stay
        );
        assert_eq!(state.candidate, Some(30));
        // A candidate that walked out of range re-parks before the key.
        let mut gone = held_state(Some(99));
        assert_eq!(
            held_line_key(&Key::Enter, false, &bindings, &mut gone, &ents),
            HeldKey::Confirm(1)
        );
    }

    mod composition {
        use super::*;
        use crate::view_native::text_input::{ChatInputPlugin, MacroPlugins};
        use crate::view_native::AppPhase;
        use bevy::input::keyboard::{Key, KeyboardInput};
        use bevy::input::ButtonState;
        use kuluu_render::input_mode::ChatBuffer;
        use kuluu_render::{InputMode, SceneState, Target};

        fn app(tokens: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
            let (tx, rx) = tokio::sync::mpsc::channel(16);
            let mut app = super::super::super::cs_input_lock_tests::gate_app(tx);
            app.insert_resource(InputMode::World)
                .add_plugins(bevy::state::app::StatesPlugin)
                .init_state::<AppPhase>()
                .init_resource::<ButtonInput<KeyCode>>()
                .add_plugins((ChatInputPlugin, MacroPlugins));
            if tokens {
                app.add_plugins(TextTokenPlugin);
            }
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.char_name = Some("Surveysixr".into());
                scene.snapshot.entities.push(named_entity(20, "Surveysixn"));
            }
            app.world_mut().resource_mut::<Target>().id = Some(20);
            app.world_mut()
                .resource_mut::<NextState<AppPhase>>()
                .set(AppPhase::InGame);
            app.update();
            (app, rx)
        }

        fn press(app: &mut App, key_code: KeyCode, logical_key: Key) {
            app.world_mut()
                .resource_mut::<Messages<KeyboardInput>>()
                .write(KeyboardInput {
                    key_code,
                    logical_key,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window: bevy::prelude::Entity::PLACEHOLDER,
                });
            app.update();
        }

        fn submit(app: &mut App, line: &str) {
            app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix(line)));
            press(app, KeyCode::Enter, Key::Enter);
        }

        /// Self (1) at the origin, the NPC Surveysixn (20) 6 yalms away and
        /// a monster (40) 20 yalms away; no current target.
        fn pick_app(tokens: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
            let (mut app, rx) = app(tokens);
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.self_char_id = Some(1);
                scene.snapshot.entities.push(named_entity(1, "Surveysixr"));
                let npc = scene
                    .snapshot
                    .entities
                    .iter_mut()
                    .find(|e| e.id == 20)
                    .unwrap();
                npc.kind = kuluu_snapshot::EntityKind::Npc;
                npc.pos.x = 6.0;
                let mut mob = named_entity(40, "Forest Hare");
                mob.kind = kuluu_snapshot::EntityKind::Mob;
                mob.pos.x = 20.0;
                scene.snapshot.entities.push(mob);
            }
            app.world_mut().resource_mut::<Target>().id = None;
            (app, rx)
        }

        fn held_candidate(app: &App) -> Option<Option<u32>> {
            match app.world().resource::<InputMode>() {
                InputMode::SubTarget(st) if st.action == SubTargetAction::HeldLine => {
                    Some(st.candidate)
                }
                _ => None,
            }
        }

        fn checks(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<u32> {
            std::iter::from_fn(|| rx.try_recv().ok())
                .filter_map(|c| match c {
                    AgentCommand::CheckTarget { target_id, .. } => Some(target_id),
                    _ => None,
                })
                .collect()
        }

        fn sent_texts(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<String> {
            std::iter::from_fn(|| rx.try_recv().ok())
                .filter_map(|c| match c {
                    AgentCommand::Chat { text, .. } => Some(text),
                    _ => None,
                })
                .collect()
        }

        #[test]
        fn a_refused_emote_from_a_menu_repeats_no_line() {
            use crate::view_native::command_feedback::CommandFeedbackEmitted;
            use crate::view_native::command_surface::CommandFeedback;
            use crate::view_native::refused_requests::RefusedRequestsPlugin;
            use crate::view_native::style_lock::StyleLockState;
            use kuluu_render::EventLog;
            for menu in [true, false] {
                let (mut app, mut rx) = pick_app(true);
                app.init_resource::<Time<Real>>()
                    .init_resource::<EventLog>()
                    .init_resource::<StyleLockState>()
                    .add_plugins(RefusedRequestsPlugin);
                submit(&mut app, "/wave <st>");
                assert!(held_candidate(&app).flatten().is_some());
                let mut tokens = app.world_mut().resource_mut::<TextTokens>();
                if menu {
                    tokens.hold_menu_line("/wave <st>".into());
                }
                press(&mut app, KeyCode::Enter, Key::Enter);
                assert!(std::iter::from_fn(|| rx.try_recv().ok())
                    .any(|command| matches!(command, AgentCommand::Emote { .. })));
                app.world_mut()
                    .resource_mut::<Messages<CommandFeedbackEmitted>>()
                    .clear();
                app.world_mut().resource_mut::<EventLog>().push(
                    kuluu_snapshot::ViewerEvent::RequestRefused {
                        packet_id: ffxi_proto::map::c2s::MOTION,
                    },
                );
                app.update();
                let shown: Vec<_> = app
                    .world_mut()
                    .resource_mut::<Messages<CommandFeedbackEmitted>>()
                    .drain()
                    .map(|emitted| emitted.0)
                    .collect();
                let want = if menu {
                    CommandFeedback::KeyCommandError
                } else {
                    CommandFeedback::CommandError {
                        echo: "/wave <st>".into(),
                    }
                };
                assert_eq!(shown, [want], "menu {menu}");
            }
        }

        fn echo_lines(app: &App) -> Vec<String> {
            app.world()
                .resource::<SceneState>()
                .local_toasts
                .iter()
                .filter(|l| l.channel == kuluu_snapshot::ChatChannel::Echo)
                .map(|l| l.text.clone())
                .collect()
        }

        #[test]
        fn typed_lines_expand_through_the_plugin() {
            let (mut app, mut rx) = app(true);
            submit(&mut app, "/say Help! I'm being chased by <t>!");
            submit(&mut app, "/echo T=<t> ME=<me> ST=<st>");
            assert_eq!(
                sent_texts(&mut rx),
                ["Help! I'm being chased by Surveysixn!"]
            );
            assert_eq!(echo_lines(&app), ["T=Surveysixn ME=Surveysixr ST=<st>"]);
        }

        #[test]
        fn without_the_plugin_lines_stay_literal_and_chat_still_works() {
            let (mut app, mut rx) = app(false);
            assert!(!app.world().contains_resource::<TextTokens>());
            submit(&mut app, "/say chased by <t>");
            submit(&mut app, "/echo ME=<me>");
            assert_eq!(sent_texts(&mut rx), ["chased by <t>"]);
            assert_eq!(echo_lines(&app), ["ME=<me>"]);
        }

        #[test]
        fn macro_lines_expand_at_send_time_through_the_same_step() {
            let (mut app, mut rx) = app(true);
            app.world_mut()
                .resource_mut::<super::super::super::macros::MacroRun>()
                .start(&[
                    "/target Surveysixn".to_string(),
                    "/wait 0".to_string(),
                    "/party <me> sees <t> at <pos>".to_string(),
                ]);
            app.world_mut().resource_mut::<Target>().id = None;
            let mut cursor = app
                .world()
                .resource::<Messages<UnresolvedTextToken>>()
                .get_cursor();
            let mut reported = Vec::new();
            for _ in 0..4 {
                app.update();
                let messages = app.world().resource::<Messages<UnresolvedTextToken>>();
                reported.extend(cursor.read(messages).map(|m| m.token.clone()));
            }
            // No map grid is published in this app, so `<pos>` stays literal
            // and is reported.
            assert_eq!(sent_texts(&mut rx), ["Surveysixr sees Surveysixn at <pos>"]);
            assert_eq!(reported, ["<pos>"]);
        }

        #[test]
        fn check_st_holds_the_line_and_enter_checks_the_pick() {
            let (mut app, mut rx) = pick_app(true);
            submit(&mut app, "/check <st>");
            // The submitting Enter neither confirms nor sends.
            assert_eq!(held_candidate(&app), Some(Some(1)));
            app.update();
            assert_eq!(held_candidate(&app), Some(Some(1)));
            assert!(checks(&mut rx).is_empty());
            press(&mut app, KeyCode::Tab, Key::Tab);
            assert_eq!(held_candidate(&app), Some(Some(20)));
            press(&mut app, KeyCode::Enter, Key::Enter);
            assert_eq!(checks(&mut rx), [20]);
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            // With no target before, the pick becomes the target.
            assert_eq!(app.world().resource::<Target>().id, Some(20));
            assert_eq!(app.world().resource::<TextTokens>().held, None);
        }

        #[test]
        fn a_held_pick_keeps_the_current_target() {
            let (mut app, mut rx) = pick_app(true);
            app.world_mut().resource_mut::<Target>().id = Some(40);
            submit(&mut app, "/check <st>");
            // A hostile main target hands the cursor to the caster.
            assert_eq!(held_candidate(&app), Some(Some(1)));
            app.update();
            press(&mut app, KeyCode::Tab, Key::Tab);
            press(&mut app, KeyCode::Enter, Key::Enter);
            assert_eq!(checks(&mut rx), [20]);
            assert_eq!(app.world().resource::<Target>().id, Some(40));
        }

        #[test]
        fn a_check_line_with_the_check_window_open_is_refused() {
            let (mut app, mut rx) = pick_app(true);
            app.world_mut()
                .resource_mut::<kuluu_render::hud::check_view::CheckTarget>()
                .open(20, false);
            for line in ["/check <st>", "/check <t>"] {
                submit(&mut app, line);
                app.update();
                assert_eq!(held_candidate(&app), None, "{line} opens no cursor");
                assert!(checks(&mut rx).is_empty(), "{line} sends no check");
            }
        }

        #[test]
        fn target_stnpc_makes_the_pick_the_main_target() {
            let (mut app, _rx) = pick_app(true);
            app.world_mut().resource_mut::<Target>().id = Some(20);
            submit(&mut app, "/target <stnpc>");
            assert_eq!(held_candidate(&app), Some(Some(20)));
            app.update();
            press(&mut app, KeyCode::Tab, Key::Tab);
            press(&mut app, KeyCode::Enter, Key::Enter);
            assert_eq!(app.world().resource::<Target>().id, Some(40));
        }

        #[test]
        fn bow_stnpc_bows_at_the_pick_and_keeps_the_main_target() {
            let (mut app, mut rx) = pick_app(true);
            app.world_mut().resource_mut::<Target>().id = Some(20);
            submit(&mut app, "/bow <stnpc>");
            app.update();
            press(&mut app, KeyCode::Tab, Key::Tab);
            press(&mut app, KeyCode::Enter, Key::Enter);
            let bowed: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok())
                .filter_map(|c| match c {
                    AgentCommand::Emote { target_id, .. } => Some(target_id),
                    _ => None,
                })
                .collect();
            assert_eq!(bowed, [Some(40)]);
            assert_eq!(app.world().resource::<Target>().id, Some(20));
        }

        #[test]
        fn escape_drops_the_held_line() {
            let (mut app, mut rx) = pick_app(true);
            submit(&mut app, "/check <st>");
            app.update();
            press(&mut app, KeyCode::Tab, Key::Tab);
            press(&mut app, KeyCode::Escape, Key::Escape);
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert_eq!(app.world().resource::<TextTokens>().held, None);
            assert_eq!(app.world().resource::<Target>().id, None);
            app.update();
            assert!(checks(&mut rx).is_empty());
        }

        #[test]
        fn stpc_offers_players_only() {
            let (mut app, mut rx) = pick_app(true);
            app.world_mut().resource_mut::<Target>().id = Some(20);
            submit(&mut app, "/check <stpc>");
            assert_eq!(held_candidate(&app), Some(Some(1)));
            app.update();
            press(&mut app, KeyCode::Tab, Key::Tab);
            assert_eq!(held_candidate(&app), Some(Some(1)));
            press(&mut app, KeyCode::Enter, Key::Enter);
            assert_eq!(checks(&mut rx), [1]);
        }

        #[test]
        fn a_macro_check_st_line_holds_the_same_way() {
            let (mut app, mut rx) = pick_app(true);
            app.world_mut()
                .resource_mut::<super::super::super::macros::MacroRun>()
                .start(&["/check <stpc>".to_string()]);
            app.update();
            assert_eq!(held_candidate(&app), Some(Some(1)));
            app.update();
            press(&mut app, KeyCode::Enter, Key::Enter);
            assert_eq!(checks(&mut rx), [1]);
        }

        #[test]
        fn a_macro_runs_its_later_lines_only_after_the_pick() {
            for (key_code, key, expected) in [
                (KeyCode::Enter, Key::Enter, &["s1", "s2"][..]),
                (KeyCode::Escape, Key::Escape, &["s1"][..]),
            ] {
                let (mut app, _rx) = pick_app(true);
                app.world_mut()
                    .resource_mut::<super::super::super::macros::MacroRun>()
                    .start(&["/echo s1", "/target <st>", "/echo s2"].map(str::to_string));
                app.update();
                app.update();
                app.update();
                assert_eq!(held_candidate(&app), Some(Some(1)));
                assert_eq!(echo_lines(&app), ["s1"], "the open cursor holds s2");

                press(&mut app, key_code, key);
                app.update();
                app.update();
                assert_eq!(echo_lines(&app), expected);
            }
        }

        #[test]
        fn attack_st_opens_on_self_past_a_hostile_target_and_attacks_the_pick() {
            let engaged = |rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>| -> Vec<u32> {
                std::iter::from_fn(|| rx.try_recv().ok())
                    .filter_map(|c| match c {
                        AgentCommand::Engage { target_id } => Some(target_id),
                        _ => None,
                    })
                    .collect()
            };
            let (mut app, mut rx) = pick_app(true);
            submit(&mut app, "/attack <st>");
            assert_eq!(held_candidate(&app), Some(Some(1)));
            app.update();
            press(&mut app, KeyCode::Escape, Key::Escape);
            assert!(engaged(&mut rx).is_empty());

            app.world_mut().resource_mut::<Target>().id = Some(20);
            submit(&mut app, "/attack <st>");
            assert_eq!(held_candidate(&app), Some(Some(20)));
            app.update();
            press(&mut app, KeyCode::Escape, Key::Escape);

            app.world_mut().resource_mut::<Target>().id = Some(40);
            submit(&mut app, "/attack <st>");
            assert_eq!(held_candidate(&app), Some(Some(1)));
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::SubTarget(st) if st.command_range()
                    == Some(kuluu_render::input_mode::ATTACK_COMMAND_RANGE)
            ));
            app.update();
            press(&mut app, KeyCode::Tab, Key::Tab);
            press(&mut app, KeyCode::Tab, Key::Tab);
            assert_eq!(held_candidate(&app), Some(Some(40)));
            // The cursor still counts as open until the confirm closes it, and
            // `/attack` refuses under an open cursor.
            app.world_mut().resource_mut::<SceneState>().sub_target_open = true;
            press(&mut app, KeyCode::Enter, Key::Enter);
            assert_eq!(engaged(&mut rx), [40]);
        }

        #[test]
        fn without_the_plugin_check_st_is_a_command_error() {
            let (mut app, mut rx) = pick_app(false);
            submit(&mut app, "/check <st>");
            assert_eq!(held_candidate(&app), None);
            app.update();
            assert!(checks(&mut rx).is_empty());
        }

        fn lock_target(app: &App) -> Option<u32> {
            app.world().resource::<kuluu_render::LockOn>().target_id
        }

        #[test]
        fn lockon_toggles_the_lock_on_the_selected_target() {
            let (mut app, mut rx) = app(false);
            submit(&mut app, "/lockon");
            assert_eq!(lock_target(&app), Some(20));
            submit(&mut app, "/lockon");
            assert_eq!(lock_target(&app), None);
            assert_eq!(app.world().resource::<Target>().id, Some(20));
            assert!(
                std::iter::from_fn(|| rx.try_recv().ok()).next().is_none(),
                "/lockon sends no server command"
            );
        }

        #[test]
        fn lockon_with_no_target_changes_nothing() {
            let (mut app, mut rx) = app(false);
            app.world_mut().resource_mut::<Target>().id = None;
            submit(&mut app, "/lockon");
            assert_eq!(lock_target(&app), None);
            assert!(std::iter::from_fn(|| rx.try_recv().ok()).next().is_none());
        }

        #[test]
        fn lockon_releases_a_lock_held_without_a_target() {
            let (mut app, _rx) = app(false);
            app.world_mut()
                .resource_mut::<kuluu_render::LockOn>()
                .target_id = Some(20);
            app.world_mut().resource_mut::<Target>().id = None;
            submit(&mut app, "/lockon");
            assert_eq!(lock_target(&app), None);
        }

        #[test]
        fn check_with_a_target_token_checks_that_entity() {
            let (mut app, mut rx) = app(true);
            submit(&mut app, "/check <t>");
            let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            assert!(
                sent.iter()
                    .any(|c| matches!(c, AgentCommand::CheckTarget { target_id: 20, .. })),
                "{sent:?}"
            );
        }
    }
}
