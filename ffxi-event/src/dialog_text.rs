//! Display text of event messages: formatting markers, colour marks and the
//! bracket alternatives that the dmsg decoder leaves as text.

use ffxi_dat::dmsg::{
    plain_marker, AUTO_MARKER_PREFIX, CHOICE_MARKER_PREFIX, MARKER_PLAYER_GENDER,
    MARKER_SLOT_CHOICE, MESSAGE_CUE_MARKER_PREFIX, PLURAL_MARKER_PREFIX, SET_COLOR_MARKER_PREFIX,
};

use crate::vm::{NameSlot, NAME_SLOTS};

/// Strip the formatting markers the dmsg decoder emits (`{Auto:N}` layout
/// terminators, `{SetColor:N}` text-color codes, `{MessageCue:N}` sound cues)
/// and resolve `{Choice:N}[a/b/…]`
/// and `{Plural:N}[a/b]` alternatives (see [`resolve_choice_brackets`] and
/// [`resolve_plural_brackets`]). The remaining substitution
/// placeholders (`{PlayerName}`, `{SpeakerName}`, `{Num:N}`, …) are left for the
/// caller, which has the runtime names/parameters they need.
pub fn clean_display(s: &str, params: &[i32]) -> String {
    let stripped = strip_marker(s, AUTO_MARKER_PREFIX);
    let stripped = strip_marker(&stripped, SET_COLOR_MARKER_PREFIX);
    let stripped = strip_marker(&stripped, MESSAGE_CUE_MARKER_PREFIX);
    resolve_plural_brackets(&resolve_choice_brackets(&stripped, params), params)
        .trim()
        .to_string()
}

/// The sound effect ids that the `{MessageCue:p}` markers of `s` request, in
/// text order. Message parameter `p` holds the id: the pinned reference's
/// message processor reads it from the parameter table that `{Num:p}` prints
/// and requests that sound effect (static read; not yet heard). Parameters
/// 8..39 are the event work range. An absent, zero or negative parameter
/// requests nothing.
pub fn message_sounds(s: &str, params: &[i32]) -> Vec<u32> {
    s.split(MESSAGE_CUE_MARKER_PREFIX)
        .skip(1)
        .filter_map(|rest| rest.split_once('}')?.0.parse::<usize>().ok())
        .filter_map(|index| u32::try_from(*params.get(index)?).ok())
        .filter(|&se_id| se_id != 0)
        .collect()
}

/// [`clean_display`] for a zone-text log line, which the reference prints with
/// its leading spaces (docs/ballista-conflict-hud-paired-observations-20261222.json).
/// Each `{SetColor:n}` stays as a colour mark, which [`text_color_code`] reads.
pub fn clean_log_line(s: &str, params: &[i32]) -> String {
    let stripped = strip_marker(s, AUTO_MARKER_PREFIX);
    let stripped = strip_marker(&stripped, MESSAGE_CUE_MARKER_PREFIX);
    let marked = mark_set_color(&stripped);
    resolve_plural_brackets(&resolve_choice_brackets(&marked, params), params)
        .trim_start_matches(|c: char| c.is_whitespace() && c != ' ')
        .trim_end_matches(|c: char| c.is_whitespace() || text_color_code(c).is_some())
        .to_string()
}

/// First private-use character of the text-colour marks. Mark `COLOR_MARK_BASE
/// + n` stands for the text colour code `n` that `{SetColor:n}` set. The 256
/// marks must stay apart from the icon characters of decoded game text, such as
/// the rank flags from U+E100.
const COLOR_MARK_BASE: u32 = 0xE300;

/// The private-use character that marks the start of a run in text colour
/// `code`, for text that [`split_color_runs`] splits later. Code 1 restores
/// the default colour.
pub fn color_mark(code: u8) -> char {
    char::from_u32(COLOR_MARK_BASE + u32::from(code)).unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// The text colour code that the colour mark `c` sets, or `None` for a
/// character of the text.
pub fn text_color_code(c: char) -> Option<u8> {
    u8::try_from(u32::from(c).checked_sub(COLOR_MARK_BASE)?).ok()
}

/// The text colour code that restores the default colour.
const DEFAULT_COLOR_CODE: u8 = 1;

/// A run of a menu row drawn in a text colour other than the default.
///
/// `start..end` are byte offsets into the row's cleaned text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorRun {
    pub start: usize,
    pub end: usize,
    /// The colour code that `{SetColor:n}` set.
    pub code: u8,
}

/// [`clean_display`] for speech and menu option text, keeping each
/// `{SetColor:n}` as a private-use colour mark. [`split_color_runs`] turns
/// the marks into runs. The marks survive the name and number substitutions
/// that follow.
pub(crate) fn clean_display_marked(s: &str, params: &[i32]) -> String {
    let stripped = strip_marker(s, AUTO_MARKER_PREFIX);
    let stripped = strip_marker(&stripped, MESSAGE_CUE_MARKER_PREFIX);
    let marked = mark_set_color(&stripped);
    resolve_plural_brackets(&resolve_choice_brackets(&marked, params), params)
        .trim()
        .to_string()
}

/// Replace each `{SetColor:n}` with its colour mark.
fn mark_set_color(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(SET_COLOR_MARKER_PREFIX) {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            rest = "";
            break;
        };
        let body = &rest[start + SET_COLOR_MARKER_PREFIX.len()..start + end];
        let code = body.trim_start_matches(':').parse::<u8>().ok();
        if let Some(mark) = code.and_then(|c| char::from_u32(COLOR_MARK_BASE + u32::from(c))) {
            out.push(mark);
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

/// Split a menu option that carries colour marks into its text and the runs
/// drawn in a colour other than the default. A run lasts until the next mark
/// or the end of the text. Text without marks returns unchanged.
pub fn split_color_runs(marked: &str) -> (String, Vec<ColorRun>) {
    let mut text = String::with_capacity(marked.len());
    let mut runs: Vec<ColorRun> = Vec::new();
    let mut open: Option<(usize, u8)> = None;
    let close = |open: &mut Option<(usize, u8)>, runs: &mut Vec<ColorRun>, end: usize| {
        if let Some((start, code)) = open.take() {
            if end > start && code != DEFAULT_COLOR_CODE {
                runs.push(ColorRun { start, end, code });
            }
        }
    };
    for ch in marked.chars() {
        match text_color_code(ch) {
            Some(code) => {
                close(&mut open, &mut runs, text.len());
                open = Some((text.len(), code));
            }
            None => text.push(ch),
        }
    }
    close(&mut open, &mut runs, text.len());
    (text, runs)
}

/// Remove every `prefix…}` run — a formatting marker with no visible text.
fn strip_marker(s: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find(prefix) {
        out.push_str(&rest[..start]);
        match rest[start..].find('}') {
            Some(end) => rest = &rest[start + end + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Alternative picked for a `{Choice:N}[a/b/…]` run when the selecting message
/// parameter isn't available (`params[N]` missing or negative). Retail reads
/// message parameter `N` and shows that alternative; without it we take the
/// first alternative, which is correct for the common case where a
/// nation/gender variant simply lists its default first. A parameter past the
/// last alternative prints nothing (zone 104 entry 7461 with parameter 44,
/// docs/ballista-survey-131d-w118-20261205.json).
const UNRESOLVED_CHOICE_ALT: usize = 0;

/// Collapse `{Choice:N}[opt0/opt1/…]` runs to a single alternative — the dmsg
/// decoder emits the `{Choice:N}` marker from control code 0x0C and leaves the
/// following `[a/b]` bracket as literal text. `N` indexes `params` (the trigger
/// packet's numeric parameters) and `params[N]` selects the alternative; when
/// that parameter is unavailable we take [`UNRESOLVED_CHOICE_ALT`]. A
/// `{Choice:N}` with no following bracket is left verbatim. A single space
/// between the marker and the bracket goes with the marker, so `x {Choice:0} [a/b]`
/// with parameter 0 at 0 resolves to `x a`.
pub(crate) fn resolve_choice_brackets(s: &str, params: &[i32]) -> String {
    resolve_brackets(s, CHOICE_MARKER_PREFIX, true, true, |index, _| {
        Some(
            index
                .and_then(|i| params.get(i))
                .and_then(|&v| usize::try_from(v).ok())
                .unwrap_or(UNRESOLVED_CHOICE_ALT),
        )
    })
}

/// The message parameters a name slot tag can name.
pub const NAME_SLOT_PARAMS: usize = 8;

/// Collapse `{Plural:N}[singular/plural]` runs (dmsg code `7F 92 N`) to the
/// singular when `params[N]` is 1 and to the plural otherwise. The reference
/// prints "within 1 minute." and "(2 uses remain.)" from such runs. Without
/// the parameter the bracket stays as text. A marker with no bracket after
/// it is dropped, like other formatting markers. A single space between the
/// marker and the bracket is dropped with the marker: zone 100 entry 8328,
/// `bovine 7F 92 00 [brand/brands]`, printed "12 bovine brands" in the
/// reference (kuluu-next-yxn4.62).
pub(crate) fn resolve_plural_brackets(s: &str, params: &[i32]) -> String {
    resolve_brackets(s, PLURAL_MARKER_PREFIX, false, true, |index, _| {
        let n = *params.get(index?)?;
        Some(usize::from(n != 1))
    })
}

/// Collapse `{PlayerGender}[male/female]` runs (dmsg code `7F 85`) to the
/// branch for the local player: the first when `female` is `Some(false)`, the
/// second when it is `Some(true)`. A single space between the marker and the
/// bracket is dropped with the marker. With an unknown gender the bracket
/// stays as text. A marker with no bracket after it is dropped.
pub fn resolve_gender_brackets(s: &str, female: Option<bool>) -> String {
    let marker = plain_marker(MARKER_PLAYER_GENDER);
    let prefix = &marker[..marker.len() - 1];
    resolve_brackets(s, prefix, false, true, |_, _| female.map(usize::from))
}

/// The name slot that message parameter `index` numbers. A parameter the message
/// does not carry reads 0. `None` for a slot number outside the table.
pub fn name_slot<'a>(
    index: usize,
    params: &[i32],
    slots: &'a [NameSlot; NAME_SLOTS],
) -> Option<&'a NameSlot> {
    slots.get(usize::try_from(params.get(index).copied().unwrap_or(0)).ok()?)
}

/// Collapse `{SlotChoice:N}[a/b]` runs (dmsg inline kind 0x85) to the
/// alternative that the low byte of the slot's number picks. A number past the
/// last alternative prints nothing. A tag operand past the eight message
/// parameters leaves the bracket as text.
pub fn resolve_slot_choice_brackets(
    s: &str,
    params: &[i32],
    slots: &[NameSlot; NAME_SLOTS],
) -> String {
    let prefix = format!("{{{MARKER_SLOT_CHOICE}:");
    resolve_brackets(s, &prefix, false, true, |index, alternatives| {
        let index = index.filter(|&i| i < NAME_SLOT_PARAMS)?;
        Some(
            name_slot(index, params, slots)
                .map_or(alternatives, |slot| usize::from(slot.number as u8)),
        )
    })
}

/// Replace each `<prefix>N}[a/b/…]` run with the alternative `select` picks
/// from the parameter index `N` and the number of alternatives. When `select`
/// returns `None`, the bracket stays as text. A marker without a bracket is
/// kept when `keep_bare` is set and dropped otherwise. With `join_space`, a
/// single space between the marker and its bracket goes with the marker.
fn resolve_brackets(
    s: &str,
    prefix: &str,
    keep_bare: bool,
    join_space: bool,
    select: impl Fn(Option<usize>, usize) -> Option<usize>,
) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find(prefix) {
        let after_tag = &rest[pos + prefix.len()..];
        let Some(close) = after_tag.find('}') else {
            break;
        };
        let mut tail = &after_tag[close + 1..];
        if join_space && tail.starts_with(" [") {
            tail = &tail[1..];
        }
        out.push_str(&rest[..pos]);
        match tail
            .strip_prefix('[')
            .and_then(|b| b.find(']').map(|e| (b, e)))
        {
            Some((inner, end)) => {
                let alts: Vec<&str> = inner[..end].split('/').collect();
                let index = after_tag[..close].parse::<usize>().ok();
                match select(index, alts.len()) {
                    Some(selected) => out.push_str(alts.get(selected).copied().unwrap_or("")),
                    None => out.push_str(&tail[..end + 2]),
                }
                rest = &inner[end + 1..];
            }
            None => {
                if keep_bare {
                    out.push_str(&rest[pos..pos + prefix.len() + close + 1]);
                }
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(index: usize) -> String {
        format!("{MESSAGE_CUE_MARKER_PREFIX}{index}}}")
    }

    #[test]
    fn message_cue_requests_the_sound_id_its_parameter_holds() {
        let mut params = vec![0; 40];
        for (index, se_id) in [(0, 11), (7, 17), (8, 18), (30, 130), (39, 139)] {
            params[index] = se_id;
            let line = format!("Or maybe not!{}", cue(index));
            assert_eq!(message_sounds(&line, &params), vec![se_id as u32]);
        }
        let two = format!("{}text{}", cue(7), cue(0));
        assert_eq!(message_sounds(&two, &params), vec![17, 11]);
    }

    #[test]
    fn message_cue_without_a_sound_id_requests_nothing() {
        let params = [0, -1];
        for index in [0, 1, 2, 255] {
            assert!(message_sounds(&cue(index), &params).is_empty(), "{index}");
        }
        assert!(message_sounds("no cue {Num:0}", &[5]).is_empty());
    }
}
