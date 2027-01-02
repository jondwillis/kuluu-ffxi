//! The pointer on a scrolled list: the grip, the rest of the scroll bar, the wheel and the middle
//! button. Each one scrolls the rows, and the cursor keeps its drawn row
//! (docs/pointer-groundtargetst-paired-observations-20261202.json case P8,
//! docs/charts/input-window-pointer.md#scrolled-lists). Each list applies
//! [`ScrollGripDrag::page_for`] to its own thumb while it has the keys. Without
//! [`ScrollGripPlugin`] all of these are inert.

use bevy::ecs::message::MessageCursor;
use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::events::PointerRelease;
use bevy::picking::PickingSystems;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use kuluu_render_core::audio_state::MenuCue;
use kuluu_render_core::pointer_state::MousePointer;
use kuluu_render_core::schedule_sets::PointerSet;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::pointer_marks::{over_scroll_grip, ScrollGrip, GRIP_HIT_MARGIN};

/// The clocks here count 1/60 s ticks.
const TICKS_PER_SEC: f32 = 60.0;
/// A held press on the bar steps again after this many ticks, and then from the restart count, as
/// a held direction does (docs/charts/input-menu-repeat.md#held-direction-repeat).
const HOLD_DELAY_TICKS: f32 = 16.0;
const HOLD_RESTART_TICKS: f32 = 14.0;
/// Each end of the bar steps one row, over this many points.
const BAR_END: f32 = 4.0;
/// Trackpad travel that counts as one wheel notch.
const WHEEL_PIXELS_PER_NOTCH: f32 = 32.0;
/// A page that scrolls by points moves this far for a row step and for a page step
/// (docs/charts/input-window-pointer.md#help-desk-page).
const POINTS_PER_ROW_STEP: f32 = 15.0;
const POINTS_PER_PAGE_STEP: f32 = 150.0;
/// A list's frame is at least this many bars wide.
const FRAME_BARS: f32 = 6.0;

/// Names a grip whose window redraws its thumb as a new entity, so a hold outlives the redraw.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ScrollGripKey(pub(crate) &'static str);

/// Which list a held grip pages: a thumb that stays, or a [`ScrollGripKey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GripId {
    Thumb(Entity),
    Key(&'static str),
}

impl From<Entity> for GripId {
    fn from(thumb: Entity) -> Self {
        Self::Thumb(thumb)
    }
}

impl From<ScrollGripKey> for GripId {
    fn from(key: ScrollGripKey) -> Self {
        Self::Key(key.0)
    }
}

/// One scroll without the grip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrollStep {
    /// Rows toward the end of the list; negative is toward its start.
    Rows(isize),
    Page {
        forward: bool,
    },
}

impl ScrollStep {
    /// The points the step moves a page that scrolls by points; positive is toward its end.
    fn points(self) -> f32 {
        match self {
            Self::Rows(rows) => rows as f32 * POINTS_PER_ROW_STEP,
            Self::Page { forward: true } => POINTS_PER_PAGE_STEP,
            Self::Page { forward: false } => -POINTS_PER_PAGE_STEP,
        }
    }

    /// The offset of a page of `content` in a view of `view` after the step, all in the unit of
    /// which one point is `per_point`. The page stops at its ends.
    pub(crate) fn scrolled(self, offset: f32, view: f32, content: f32, per_point: f32) -> f32 {
        (offset + self.points() * per_point).clamp(0.0, (content - view).max(0.0))
    }

    /// The first row and cursor after the step. A page step at the end of the list puts the
    /// cursor on the first or last drawn row.
    fn applied(self, start: usize, cursor: usize, total: usize, page: usize) -> (usize, usize) {
        let max_start = total.saturating_sub(page);
        let next = match self {
            Self::Rows(rows) => start.saturating_add_signed(rows),
            Self::Page { forward: true } => start.saturating_add(page),
            Self::Page { forward: false } => start.saturating_sub(page),
        }
        .min(max_start);
        let last = total.saturating_sub(1);
        let cursor = match self {
            Self::Page { forward: true } if next == start => (start + page).saturating_sub(1),
            Self::Page { forward: false } if next == start => start,
            _ => (cursor + next).saturating_sub(start),
        };
        (next, cursor.min(last))
    }
}

/// Which list a step scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepTarget {
    /// The wheel, wherever the pointer is.
    ListWithKeys,
    Bar(GripId),
}

/// A middle press in a list, which scrolls until the next press. The distance from the press
/// sets the speed.
#[derive(Debug, Clone, Copy)]
struct MiddleScroll {
    id: GripId,
    press_y: f32,
    ticks_left: f32,
}

#[derive(Resource, Debug, Default)]
pub struct ScrollGripDrag {
    held: Option<GripHold>,
    step: Option<(StepTarget, ScrollStep)>,
    middle: Option<MiddleScroll>,
    /// Ticks since the last step of a held press on the bar.
    bar_ticks: f32,
    /// The left press that is down began on a bar.
    bar_press: bool,
    /// Frames in which a release still belongs to that press. Picking can report it one frame
    /// after [`MousePointer`].
    bar_release_frames: u8,
    /// A list took a new page or cursor this frame.
    scrolled: bool,
    /// The list that scrolled keeps its cursor outside the menu level.
    own_cursor: bool,
}

#[derive(Debug, Clone, Copy)]
struct GripHold {
    id: GripId,
    press_y: f32,
    track_height: f32,
    /// Pointer travel since the press, as a fraction of the track.
    travel: f32,
    /// The list's first row when its owner first saw the hold.
    origin: Option<usize>,
}

impl ScrollGripDrag {
    /// The state of a frame in which the wheel turned by `rows` toward the player.
    #[cfg(test)]
    pub(crate) fn wheel_turned(rows: isize) -> Self {
        Self {
            step: Some((StepTarget::ListWithKeys, ScrollStep::Rows(rows))),
            ..default()
        }
    }

    /// Whether a left press that began on a scroll bar is down or came up this frame.
    pub fn bar_has_press(&self) -> bool {
        self.bar_press || self.bar_release_frames > 0
    }

    /// [`Self::page_for`] for a list in a menu whose cursor is not the cursor of its menu level,
    /// so the menu cues do not see it move.
    pub(crate) fn page_for_own_cursor(
        &mut self,
        id: impl Into<GripId>,
        start: usize,
        cursor: usize,
        total: usize,
        page: usize,
    ) -> Option<(usize, usize)> {
        let next = self.page_for(id, start, cursor, total, page);
        self.own_cursor |= next.is_some();
        next
    }

    /// The first row and cursor the pointer asks of the list of grip `id`, when they differ from
    /// `start` and `cursor`. Call it only while the list has the keys.
    pub(crate) fn page_for(
        &mut self,
        id: impl Into<GripId>,
        start: usize,
        cursor: usize,
        total: usize,
        page: usize,
    ) -> Option<(usize, usize)> {
        let id = id.into();
        let for_list = |target| match target {
            StepTarget::ListWithKeys => true,
            StepTarget::Bar(bar) => bar == id,
        };
        if let Some((_, step)) = self.step.take_if(|(target, _)| for_list(*target)) {
            let next = step.applied(start, cursor, total, page);
            let changed = next != (start, cursor);
            self.scrolled |= changed;
            return changed.then_some(next);
        }
        self.grip_page(id, start, cursor, total, page)
    }

    /// The step a press on the bar of grip `id` asks, for a list that steps its cursor. The
    /// wheel of such a list has its own owner.
    pub(crate) fn bar_step(&mut self, id: impl Into<GripId>) -> Option<ScrollStep> {
        let bar = StepTarget::Bar(id.into());
        self.step
            .take_if(|(target, _)| *target == bar)
            .map(|(_, step)| step)
    }

    /// Asks for the sound of a cursor move that [`Self::bar_step`] made.
    pub(crate) fn report_move(&mut self) {
        self.scrolled = true;
    }

    /// The offset the pointer asks of the page of grip `id`, which scrolls by points, when it
    /// differs from `offset`. The lengths are as for [`ScrollStep::scrolled`], and the grip sets
    /// any place. The move asks for its sound. Call it only while the page has the keys.
    pub(crate) fn offset_for(
        &mut self,
        id: impl Into<GripId>,
        offset: f32,
        view: f32,
        content: f32,
        per_point: f32,
    ) -> Option<f32> {
        let id = id.into();
        let for_page = |target| match target {
            StepTarget::ListWithKeys => true,
            StepTarget::Bar(bar) => bar == id,
        };
        let next = if let Some((_, step)) = self.step.take_if(|(target, _)| for_page(*target)) {
            step.scrolled(offset, view, content, per_point)
        } else {
            let hold = self.held.as_mut().filter(|hold| hold.id == id)?;
            let origin = *hold.origin.get_or_insert(offset.max(0.0).round() as usize) as f32;
            (origin + hold.travel * content).clamp(0.0, (content - view).max(0.0))
        };
        // A change under half a unit draws the same page.
        let moved = (next - offset).abs() >= 0.5;
        if moved {
            self.report_page_moved();
        }
        moved.then_some(next)
    }

    /// Asks for the sound of a page that scrolled under an unmoved cursor.
    pub(crate) fn report_page_moved(&mut self) {
        self.scrolled = true;
        self.own_cursor = true;
    }

    /// The first row and cursor that the held grip `id` asks, when they differ from `start` and
    /// `cursor`.
    pub(crate) fn grip_page(
        &mut self,
        id: impl Into<GripId>,
        start: usize,
        cursor: usize,
        total: usize,
        page: usize,
    ) -> Option<(usize, usize)> {
        let id = id.into();
        let hold = self.held.as_mut().filter(|hold| hold.id == id)?;
        let origin = *hold.origin.get_or_insert(start);
        let rows = (hold.travel * total as f32).round() as isize;
        let next = origin
            .saturating_add_signed(rows)
            .min(total.saturating_sub(page));
        self.scrolled |= next != start;
        (next != start).then(|| {
            let cursor = (cursor + next).saturating_sub(start);
            (next, cursor.min(total.saturating_sub(1)))
        })
    }
}

pub(crate) struct ScrollGripPlugin;

impl Plugin for ScrollGripPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScrollGripDrag>()
            .add_systems(
                PreUpdate,
                (
                    (track_scroll_grip_system, step_scroll_system)
                        .chain()
                        .after(PointerSet::Collect),
                    drop_bar_release
                        .after(step_scroll_system)
                        .after(PickingSystems::Last),
                ),
            )
            .add_systems(PostUpdate, report_scrolled_rows);
    }
}

/// Adds [`ScrollGripPlugin`] once; every list window that owns a scrollbar calls this.
pub(crate) fn add_scroll_grip(app: &mut App) {
    if !app.is_plugin_added::<ScrollGripPlugin>() {
        app.add_plugins(ScrollGripPlugin);
    }
}

fn track_scroll_grip_system(
    pointer: Option<Res<MousePointer>>,
    grips: Query<
        (
            Entity,
            &ChildOf,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&ScrollGripKey>,
        ),
        With<ScrollGrip>,
    >,
    tracks: Query<&ComputedNode>,
    mut drag: ResMut<ScrollGripDrag>,
    mut was_down: Local<bool>,
) {
    let Some(pointer) = pointer else {
        return;
    };
    let pressed = pointer.left && !std::mem::replace(&mut *was_down, pointer.left);
    if !pointer.left {
        *was_down = false;
        if drag.held.is_some() {
            drag.held = None;
        }
        return;
    }
    if pressed {
        drag.held = pointer.left_track.press_pos.and_then(|at| {
            grips
                .iter()
                .find(|(_, _, node, place, visible, _)| over_scroll_grip(at, node, place, visible))
                .and_then(|(thumb, parent, .., key)| {
                    let track = tracks.get(parent.parent()).ok()?;
                    let track_height = track.size().y * track.inverse_scale_factor();
                    (track_height > 0.0).then_some(GripHold {
                        id: key.map_or(GripId::Thumb(thumb), |key| GripId::from(*key)),
                        press_y: at.y,
                        track_height,
                        travel: 0.0,
                        origin: None,
                    })
                })
        });
    }
    if let (Some(at), Some(hold)) = (pointer.cursor_pos, drag.held.as_mut()) {
        hold.travel = (at.y - hold.press_y) / hold.track_height;
    }
}

/// What part of the bar the pointer is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BarPart {
    Grip,
    Step(ScrollStep),
}

/// The part at `y` of a bar from `track.0` to `track.1` with its thumb from `thumb.0` to
/// `thumb.1`. The thumb comes before the ends, because it covers them at the ends of the list.
fn bar_part(y: f32, track: (f32, f32), thumb: (f32, f32)) -> Option<BarPart> {
    if y < track.0 || y > track.1 {
        return None;
    }
    Some(if (thumb.0..=thumb.1).contains(&y) {
        BarPart::Grip
    } else if y < track.0 + BAR_END {
        BarPart::Step(ScrollStep::Rows(-1))
    } else if y > track.1 - BAR_END {
        BarPart::Step(ScrollStep::Rows(1))
    } else {
        BarPart::Step(ScrollStep::Page {
            forward: y > thumb.1,
        })
    })
}

/// The step of a middle scroll `offset` points from its press, and the ticks between two steps.
fn middle_speed(offset: f32, window_height: f32) -> Option<(ScrollStep, f32)> {
    let forward = offset > 0.0;
    let row = ScrollStep::Rows(if forward { 1 } else { -1 });
    if window_height <= 0.0 {
        return None;
    }
    let share = offset.abs() / window_height;
    if share > 1.0 / 4.0 {
        Some((ScrollStep::Page { forward }, 24.0))
    } else if share > 1.0 / 10.0 {
        Some((row, 9.0))
    } else if share > 1.0 / 20.0 {
        Some((row, 15.0))
    } else {
        None
    }
}

type GripParts = (
    Entity,
    &'static ChildOf,
    &'static ComputedNode,
    &'static UiGlobalTransform,
    &'static InheritedVisibility,
    Option<&'static ScrollGripKey>,
);

/// The scroll bars on screen.
#[derive(SystemParam)]
struct ScrollBars<'w, 's> {
    grips: Query<'w, 's, GripParts, With<ScrollGrip>>,
    boxes: Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform)>,
    parents: Query<'w, 's, &'static ChildOf>,
}

impl ScrollBars<'_, '_> {
    /// The drawn rectangle of a node in logical points.
    fn rect(node: &ComputedNode, at: &UiGlobalTransform) -> Rect {
        let scale = node.inverse_scale_factor();
        Rect::from_center_size(at.translation * scale, node.size() * scale)
    }

    /// Each drawn bar: its grip, its track, and the rectangles of the track and the thumb.
    fn shown(&self) -> Vec<(GripId, Entity, Rect, Rect)> {
        self.grips
            .iter()
            .filter_map(|(thumb, track, node, at, visible, key)| {
                let grip = Self::rect(node, at);
                if !visible.get() || grip.height() <= 0.0 {
                    return None;
                }
                let track = track.parent();
                let (track_node, track_at) = self.boxes.get(track).ok()?;
                let id = key.map_or(GripId::Thumb(thumb), |key| GripId::from(*key));
                Some((id, track, Self::rect(track_node, track_at), grip))
            })
            .collect()
    }

    /// The bar and its part under the pointer.
    fn part_at(&self, at: Vec2) -> Option<(GripId, BarPart)> {
        self.shown().into_iter().find_map(|(id, _, track, thumb)| {
            let half = track.width() / 2.0 + GRIP_HIT_MARGIN;
            if (at.x - track.center().x).abs() > half {
                return None;
            }
            let ends = |rect: Rect| (rect.min.y, rect.max.y);
            bar_part(at.y, ends(track), ends(thumb)).map(|part| (id, part))
        })
    }

    /// The list whose frame holds the pointer.
    fn list_at(&self, at: Vec2) -> Option<GripId> {
        self.shown().into_iter().find_map(|(id, track, bar, _)| {
            let frame = self
                .parents
                .iter_ancestors(track)
                .filter_map(|entity| self.boxes.get(entity).ok())
                .map(|(node, place)| Self::rect(node, place))
                .find(|rect| rect.width() >= bar.width() * FRAME_BARS)?;
            frame.contains(at).then_some(id)
        })
    }

    fn draws(&self, id: GripId) -> bool {
        self.shown().iter().any(|(shown, ..)| *shown == id)
    }
}

/// Wheel notches that arrived this frame, positive toward the player.
#[derive(SystemParam)]
struct WheelNotches<'w, 's> {
    wheel: Option<Res<'w, Messages<MouseWheel>>>,
    cursor: Local<'s, MessageCursor<MouseWheel>>,
    carry: Local<'s, f32>,
}

impl WheelNotches<'_, '_> {
    fn take(&mut self) -> isize {
        let Some(wheel) = self.wheel.as_deref() else {
            return 0;
        };
        let turned: f32 = self
            .cursor
            .read(wheel)
            .map(|event| match event.unit {
                MouseScrollUnit::Line => event.y,
                MouseScrollUnit::Pixel => event.y / WHEEL_PIXELS_PER_NOTCH,
            })
            .sum();
        let total = *self.carry - turned;
        *self.carry = total.fract();
        total.trunc() as isize
    }
}

/// Turns the wheel, a press on the bar beside the grip and a middle scroll into the step of this
/// frame. A step that no list takes is dropped at the next frame.
fn step_scroll_system(
    pointer: Option<Res<MousePointer>>,
    time: Option<Res<Time<Real>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut keys: Option<MessageReader<KeyboardInput>>,
    mut wheel: WheelNotches,
    bars: ScrollBars,
    mut drag: ResMut<ScrollGripDrag>,
    mut was: Local<(bool, bool, bool)>,
) {
    let notches = wheel.take();
    let key_pressed = keys
        .as_mut()
        .is_some_and(|keys| keys.read().any(|key| key.state.is_pressed()));
    let Some(pointer) = pointer else {
        return;
    };
    let ticks = time.map_or(0.0, |time| time.delta_secs() * TICKS_PER_SEC);
    let down = (pointer.left, pointer.right, pointer.middle);
    let before = std::mem::replace(&mut *was, down);
    let left_pressed = down.0 && !before.0;
    let middle_pressed = down.2 && !before.2;
    let any_pressed = left_pressed || middle_pressed || (down.1 && !before.1);
    let drag = &mut *drag;

    drag.step = (notches != 0).then_some((StepTarget::ListWithKeys, ScrollStep::Rows(notches)));
    drag.bar_release_frames = drag.bar_release_frames.saturating_sub(1);

    let part = pointer.cursor_pos.and_then(|at| bars.part_at(at));
    if left_pressed {
        drag.bar_press = part.is_some();
    } else if !down.0 && std::mem::take(&mut drag.bar_press) {
        drag.bar_release_frames = 2;
    }
    if drag.bar_press && drag.held.is_none() {
        let fires = if left_pressed {
            drag.bar_ticks = 0.0;
            true
        } else {
            drag.bar_ticks += ticks;
            drag.bar_ticks > HOLD_DELAY_TICKS
        };
        if let Some((id, BarPart::Step(step))) = part.filter(|_| fires) {
            drag.step = Some((StepTarget::Bar(id), step));
            if !left_pressed {
                drag.bar_ticks = HOLD_RESTART_TICKS;
            }
        }
    }

    if any_pressed || key_pressed {
        let was_scrolling = drag.middle.take().is_some();
        if middle_pressed && !was_scrolling {
            drag.middle = pointer.cursor_pos.and_then(|at| {
                bars.list_at(at).map(|id| MiddleScroll {
                    id,
                    press_y: at.y,
                    ticks_left: 0.0,
                })
            });
        }
        return;
    }
    let (Some(at), Some(mut middle)) = (pointer.cursor_pos, drag.middle) else {
        return;
    };
    if !bars.draws(middle.id) {
        drag.middle = None;
        return;
    }
    let height = windows.single().map_or(0.0, Window::height);
    middle.ticks_left -= ticks;
    if middle.ticks_left <= 0.0 {
        middle.ticks_left = 0.0;
        if let Some((step, wait)) = middle_speed(at.y - middle.press_y, height) {
            drag.step = Some((StepTarget::Bar(middle.id), step));
            middle.ticks_left = wait;
        }
    }
    drag.middle = Some(middle);
}

/// The release that ends a press on a bar confirms no row, wherever the pointer went.
fn drop_bar_release(drag: Res<ScrollGripDrag>, releases: Option<ResMut<Messages<PointerRelease>>>) {
    if drag.bar_release_frames > 0 {
        if let Some(mut releases) = releases {
            releases.clear();
        }
    }
}

/// Sounds the cursor move of a scrolled list. In a menu level the menu cues see the move
/// themselves.
fn report_scrolled_rows(
    mut drag: ResMut<ScrollGripDrag>,
    mode: Option<Res<InputMode>>,
    cues: Option<ResMut<Messages<MenuCue>>>,
) {
    if !drag.scrolled {
        return;
    }
    drag.scrolled = false;
    let own_cursor = std::mem::take(&mut drag.own_cursor);
    if !own_cursor && mode.is_some_and(|mode| matches!(*mode, InputMode::Menu(_))) {
        return;
    }
    if let Some(mut cues) = cues {
        cues.write(MenuCue::Move);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_scrolls_by_15_points_a_notch_and_150_a_page_step() {
        let thumb = Entity::PLACEHOLDER;
        let wheel = |offset| {
            stepping(StepTarget::ListWithKeys, ScrollStep::Rows(1))
                .offset_for(thumb, offset, 200.0, 600.0, 1.0)
        };
        assert_eq!(wheel(0.0), Some(15.0));
        assert_eq!(wheel(390.0), Some(400.0));
        assert_eq!(wheel(400.0), None);
        let page = ScrollStep::Page { forward: true };
        assert_eq!(page.scrolled(0.0, 200.0, 600.0, 1.0), 150.0);
        assert_eq!(page.scrolled(0.0, 400.0, 1200.0, 2.0), 300.0);
        let back = ScrollStep::Page { forward: false };
        assert_eq!(back.scrolled(100.0, 200.0, 600.0, 1.0), 0.0);
        assert_eq!(back.scrolled(0.0, 200.0, 150.0, 1.0), 0.0);
    }

    #[test]
    fn the_grip_of_a_page_sets_any_offset() {
        let thumb = Entity::PLACEHOLDER;
        let mut drag = ScrollGripDrag {
            held: Some(GripHold {
                id: thumb.into(),
                press_y: 0.0,
                track_height: 100.0,
                travel: 0.1,
                origin: None,
            }),
            ..default()
        };
        assert_eq!(drag.offset_for(thumb, 40.0, 200.0, 600.0, 1.0), Some(100.0));
        assert_eq!(drag.offset_for(thumb, 100.0, 200.0, 600.0, 1.0), None);
        assert!(drag.scrolled && drag.own_cursor);
    }

    fn stepping(target: StepTarget, step: ScrollStep) -> ScrollGripDrag {
        ScrollGripDrag {
            step: Some((target, step)),
            ..default()
        }
    }

    #[test]
    fn a_wheel_step_scrolls_the_list_that_asks_first_and_only_once() {
        let mut drag = stepping(StepTarget::ListWithKeys, ScrollStep::Rows(1));
        let thumb = Entity::PLACEHOLDER;
        assert_eq!(drag.page_for(thumb, 0, 2, 33, 10), Some((1, 3)));
        assert_eq!(drag.page_for(thumb, 1, 3, 33, 10), None);
        assert!(drag.scrolled);
    }

    #[test]
    fn a_wheel_step_at_the_end_of_the_list_moves_nothing() {
        let thumb = Entity::PLACEHOLDER;
        for (start, rows) in [(0, -1), (23, 1)] {
            let mut drag = stepping(StepTarget::ListWithKeys, ScrollStep::Rows(rows));
            assert_eq!(drag.page_for(thumb, start, start + 2, 33, 10), None);
            assert!(!drag.scrolled);
        }
    }

    #[test]
    fn a_page_step_keeps_the_drawn_row_and_then_goes_to_the_edge_row() {
        let forward = ScrollStep::Page { forward: true };
        let back = ScrollStep::Page { forward: false };
        assert_eq!(forward.applied(0, 2, 33, 10), (10, 12));
        assert_eq!(forward.applied(20, 22, 33, 10), (23, 25));
        assert_eq!(forward.applied(23, 25, 33, 10), (23, 32));
        assert_eq!(back.applied(5, 7, 33, 10), (0, 2));
        assert_eq!(back.applied(0, 2, 33, 10), (0, 0));
    }

    #[test]
    fn a_step_on_a_bar_scrolls_only_its_own_list() {
        let bar = StepTarget::Bar(GripId::Key("list"));
        let mut drag = stepping(bar, ScrollStep::Rows(1));
        assert_eq!(drag.page_for(ScrollGripKey("other"), 0, 0, 20, 8), None);
        assert_eq!(
            drag.page_for(ScrollGripKey("list"), 0, 0, 20, 8),
            Some((1, 1))
        );
    }

    #[test]
    fn the_bar_has_a_grip_two_ends_and_a_page_on_each_side() {
        let part = |y| bar_part(y, (0.0, 100.0), (30.0, 50.0));
        assert_eq!(part(40.0), Some(BarPart::Grip));
        assert_eq!(part(2.0), Some(BarPart::Step(ScrollStep::Rows(-1))));
        assert_eq!(part(98.0), Some(BarPart::Step(ScrollStep::Rows(1))));
        let page = |forward| Some(BarPart::Step(ScrollStep::Page { forward }));
        assert_eq!(part(20.0), page(false));
        assert_eq!(part(70.0), page(true));
        assert_eq!(part(101.0), None);
        // At the start of the list the thumb covers that end of the bar.
        assert_eq!(
            bar_part(2.0, (0.0, 100.0), (0.0, 20.0)),
            Some(BarPart::Grip)
        );
    }

    #[test]
    fn a_middle_scroll_is_faster_the_farther_the_pointer_is() {
        assert_eq!(middle_speed(30.0, 720.0), None);
        let down = ScrollStep::Rows(1);
        assert_eq!(middle_speed(40.0, 720.0), Some((down, 15.0)));
        assert_eq!(middle_speed(80.0, 720.0), Some((down, 9.0)));
        let up = ScrollStep::Page { forward: false };
        assert_eq!(middle_speed(-200.0, 720.0), Some((up, 24.0)));
    }

    #[test]
    fn a_release_that_ends_a_bar_press_reaches_no_row() {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::Pointer;
        use bevy::picking::pointer::{Location, PointerButton, PointerId};
        for (frames, left) in [(1, 0), (0, 1)] {
            let mut app = App::new();
            app.insert_resource(ScrollGripDrag {
                bar_release_frames: frames,
                ..default()
            })
            .add_message::<PointerRelease>()
            .add_systems(Update, drop_bar_release);
            let location = Location {
                target: NormalizedRenderTarget::None {
                    width: 1,
                    height: 1,
                },
                position: Vec2::ZERO,
            };
            app.world_mut().write_message(PointerRelease {
                entity: Entity::PLACEHOLDER,
                pointer: Pointer::new(PointerId::Mouse, location),
                button: PointerButton::Primary,
                hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            });
            app.world_mut().run_schedule(Update);
            let kept = app.world().resource::<Messages<PointerRelease>>().len();
            assert_eq!(kept, left);
        }
    }

    fn holding(travel: f32) -> ScrollGripDrag {
        ScrollGripDrag {
            held: Some(GripHold {
                id: GripId::Thumb(Entity::PLACEHOLDER),
                press_y: 0.0,
                track_height: 100.0,
                travel,
                origin: None,
            }),
            ..default()
        }
    }

    #[test]
    fn a_held_grip_pages_the_list_and_keeps_the_cursor_row() {
        let mut drag = holding(0.5);
        let thumb = Entity::PLACEHOLDER;
        // 33 rows, ten per page: half the track is seventeen rows down.
        assert_eq!(drag.page_for(thumb, 0, 2, 33, 10), Some((17, 19)));
        assert_eq!(drag.page_for(thumb, 17, 19, 33, 10), None);
        drag.held.as_mut().unwrap().travel = 2.0;
        assert_eq!(drag.page_for(thumb, 17, 19, 33, 10), Some((23, 25)));
        drag.held.as_mut().unwrap().travel = -2.0;
        assert_eq!(drag.page_for(thumb, 23, 25, 33, 10), Some((0, 2)));
    }

    #[test]
    fn a_keyed_hold_pages_after_the_thumb_is_redrawn() {
        let mut drag = holding(0.5);
        drag.held.as_mut().unwrap().id = GripId::Key("list");
        let key = ScrollGripKey("list");
        assert_eq!(drag.page_for(key, 0, 0, 20, 8), Some((10, 10)));
        assert_eq!(drag.page_for(ScrollGripKey("other"), 10, 10, 20, 8), None);
    }

    #[test]
    fn an_unheld_thumb_moves_nothing() {
        let mut drag = ScrollGripDrag::default();
        assert_eq!(drag.page_for(Entity::PLACEHOLDER, 0, 0, 33, 10), None);
    }
}
