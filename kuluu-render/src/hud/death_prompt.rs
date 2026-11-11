//! The KO prompt as the reference draws it (kuluu-next-ehv,
//! artifacts/kuluu-7m8-28-20261101): the top bar reads "K.O." with its help
//! line, a small window holds the Time Left clock and "Back to Home Point",
//! and choosing it asks "Return to Home Point?" with No selected.

use bevy::prelude::*;

use crate::hud::chrome::OwnAdditiveBody;
use crate::hud::list_view::{POINTER_FRAMES, POINTER_FRAME_SECS, POINTER_SIDE};
use crate::hud::style::{self, theme};
use crate::snapshot::resolve_self;
use crate::snapshot::SceneState;
use crate::ui_element_atlas::{
    spawn_element_quads, UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot, UiElementQuad,
};

/// The K.O. window under the top bar.
#[derive(Component)]
pub struct DeathPromptPanel;

#[derive(Component)]
pub struct DeathPromptClockText;

#[derive(Component)]
pub struct DeathPromptHomePointText;

/// The lower-left Yes/No box: the home-point confirmation, or a Raise or
/// Tractor offer.
#[derive(Component)]
pub struct DeathPromptConfirmPanel;

#[derive(Component)]
pub struct DeathPromptConfirmText;

/// One choice's slot in the Yes/No box; `true` is Yes.
#[derive(Component)]
pub struct DeathPromptChoice(pub bool);

/// A choice's bar: the cursor bar or the resting one. The pair swap as the
/// cursor moves.
#[derive(Component)]
pub struct DeathPromptChoiceBar {
    pub yes: bool,
    pub selected: bool,
}

/// The hand at the cursor choice.
#[derive(Component)]
pub struct DeathPromptPointer(pub bool);

/// The hand at "Back to Home Point" while no Yes/No box is open.
#[derive(Component)]
pub struct DeathPromptHomePointer;

#[derive(Component)]
pub struct DeathPromptPointerFrame(pub usize);

/// A node that receives menu art once the UI DAT is readable.
#[derive(Component, Clone, Copy)]
pub enum DeathPromptArt {
    Bar { selected: bool },
    Shadow,
    Pointer,
    HomePointBar,
    HomePointShadow,
}

/// Draws the KO prompt, its confirmation choice and the Home Point clock.
/// The decision owner reads and moves [`DeathPromptSelection`]; this plugin
/// draws it and publishes [`DeathPromptHelp`] for the help bar. Without it
/// no KO prompt spawns.
pub struct DeathPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl DeathPresentationPlugin {
    /// `schedule` spawns the prompt; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for DeathPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DeathPromptSelection>()
            .init_resource::<DeathPromptHelp>()
            .add_systems(self.spawn_schedule, spawn_death_prompt)
            .add_systems(
                Update,
                (load_death_prompt_art, update_death_prompt_system),
            );
    }
}

#[derive(Resource, Debug, Default)]
pub struct DeathPromptSelection {
    observed_offer: Option<kuluu_snapshot::DeathMenuOffer>,
    accept: bool,
    confirming: bool,
}

impl DeathPromptSelection {
    /// A new or withdrawn offer starts over on its default with the
    /// confirmation shut: Raise opens on Yes, Tractor on No.
    pub fn sync(&mut self, offer: Option<kuluu_snapshot::DeathMenuOffer>) {
        if self.observed_offer != offer {
            self.observed_offer = offer;
            self.accept = offer == Some(kuluu_snapshot::DeathMenuOffer::Raise);
            self.confirming = false;
        }
    }

    /// Moves the cursor to Yes or No; it does not wrap.
    pub fn choose(&mut self, accept: bool) {
        self.accept = accept;
    }

    pub fn toggle(&mut self) {
        self.accept = !self.accept;
    }

    pub fn accepts_offer(&self) -> bool {
        self.accept
    }

    /// Opens "Return to Home Point?" on No.
    pub fn open_confirm(&mut self) {
        self.confirming = true;
        self.accept = false;
    }

    pub fn close_confirm(&mut self) {
        self.confirming = false;
        self.accept = false;
    }

    pub fn confirming(&self) -> bool {
        self.confirming
    }
}

/// The top bar's title and help while KO; `menu_help_bar` shows it ahead of
/// the macro bar. A Raise offer names its choice there; the bar stays up but
/// blank while the home-point or Tractor box is open.
#[derive(Resource, Debug, Default, PartialEq)]
pub struct DeathPromptHelp(pub Option<(String, String)>);

const KO_TITLE: &str = "K.O.";
const KO_HELP: &str =
    "Wait for someone to revive you within the time limit, or give up and return to your current home point.";
const HOME_POINT_ITEM: &str = "Back to Home Point";
const HOME_POINT_CONFIRM: &str = "Return to Home Point?";
const RAISE_TITLE: &str = "Revival";
// The reference indents the second line.
const RAISE_QUESTION: &str = "Allow yourself\n to be revived?";
const RAISE_ACCEPT_HELP: &str = "Accept revival.";
const RAISE_DECLINE_HELP: &str = "Decline revival.";
const TRACTOR_QUESTION: &str = "Accept Tractor?";

// The K.O. window in reference pixels at 1280x720, from the draw log of
// the window behind each Yes/No box (artifacts/kuluu-0d2-20261102).
const KO_BOX_TOP_PX: f32 = 94.0;
const KO_BOX_SIZE: Vec2 = Vec2::new(144.0, 44.0);
const KO_CLOCK_AT: Vec2 = Vec2::new(1.0, 5.0);
const HOME_POINT_BAR_AT: Vec2 = Vec2::new(3.0, 22.0);
const HOME_POINT_BAR_SIZE: Vec2 = Vec2::new(136.0, 16.0);
/// The native face is wider than the reference's; at the choice size the
/// label would run past the bar and the window.
const HOME_POINT_FONT: f32 = 12.0;
/// The item bar has no stored element: the reference stretches the lower
/// half of `menu    buttonto` across three quads. Each is a texel rectangle
/// `[x, y, width, height]` and its left edge on the bar.
const HOME_POINT_BAR_QUADS: [([u16; 4], f32); 3] = [
    ([0, 32, 57, 16], 0.0),
    ([32, 32, 23, 15], 57.0),
    ([8, 32, 56, 16], 80.0),
];
/// The shadow repeats the quads one texel row shorter.
const HOME_POINT_SHADOW_ROWS: u16 = 15;
const HOME_POINT_SHADOW_AT: Vec2 = Vec2::new(3.0, 4.0);
/// The `menu    comwin` bar quads' DAT vertex alpha, so this bar takes the
/// same texel alpha as the Yes/No bars.
const BUTTON_VERTEX_ALPHA: u8 = 0x70;

// The Yes/No boxes in reference pixels at 1280x720, measured from the
// reference's draw log of each box (artifacts/kuluu-0d2-20261102). Slots are
// the resting bar's top-left from the box's outer corner. The home-point
// confirmation uses the Tractor box.
const RAISE_BOX: BoxGeometry = BoxGeometry {
    left: Val::Px(16.0),
    bottom: Val::Px(48.0),
    size: Vec2::new(112.0, 64.0),
    question_at: Vec2::new(2.0, 4.0),
    question_font: 12.0,
    slots: [Vec2::new(21.0, 30.0), Vec2::new(21.0, 46.0)],
};
const TRACTOR_BOX: BoxGeometry = BoxGeometry {
    left: Val::Px(130.0),
    bottom: Val::Px(40.0),
    size: Vec2::new(252.0, 88.0),
    question_at: Vec2::new(4.0, 4.0),
    question_font: 15.0,
    slots: [Vec2::new(58.0, 66.0), Vec2::new(154.0, 66.0)],
};

/// Box placement, question and choice slots for one kind of Yes/No box.
struct BoxGeometry {
    left: Val,
    bottom: Val,
    size: Vec2,
    question_at: Vec2,
    question_font: f32,
    /// Yes, then No.
    slots: [Vec2; 2],
}

/// The window frame's edge; absolute children are placed inside it.
const BOX_BORDER_PX: f32 = 1.0;

/// The choice bar: the two `menu    buttonto` quads of `menu    comwin`
/// element 0.
const CHOICE_BAR: &str = "menu    comwin  ";
const CHOICE_BAR_TEXTURE: &str = "menu    buttonto";
const CHOICE_SIZE: Vec2 = Vec2::new(88.0, 16.0);
const CHOICE_FONT: f32 = 13.0;
const CHOICE_LABEL_AT: Vec2 = Vec2::new(5.0, 1.0);
/// The cursor bar and its label sit up and left of the resting bar.
const SELECTED_SHIFT: Vec2 = Vec2::new(-1.0, -1.0);
const SHADOW_AT: Vec2 = Vec2::new(2.0, 2.0);
const POINTER_AT: Vec2 = Vec2::new(1.0, 1.0);
/// The bar adds onto its own shadow, not the window body: the reference's
/// cursor bar reads (133, 87, 48), darker in blue than the body under it.
const SHADOW_BODY: Vec4 = Vec4::new(0.0, 0.0, 0.0, 1.0);

// Vertex colours (ARGB) of the bars and labels in the draw log.
const SELECTED_BAR_ARGB: u32 = 0xa961_3c20;
const RESTING_BAR_ARGB: u32 = 0xa961_6180;
const BAR_SHADOW_ARGB: u32 = 0xa901_0101;
const SELECTED_LABEL_ARGB: u32 = 0xc080_5020;
const RESTING_LABEL_ARGB: u32 = 0xc080_8080;
const LABEL_SHADOW: Color = Color::srgba(0.0, 0.0, 0.0, 0.38);

const SECS_PER_MIN: u32 = 60;

/// A UI vertex colour under the reference's MODULATE2X stage: each channel
/// doubles, so 0x80 is full strength.
fn modulate_2x(argb: u32) -> Color {
    let channel = |shift: u32| ((argb >> shift) & 0xff) as f32 * 2.0 / 255.0;
    Color::srgba(
        channel(16).min(1.0),
        channel(8).min(1.0),
        channel(0).min(1.0),
        channel(24).min(1.0),
    )
}

fn at(offset: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(offset.x),
        top: Val::Px(offset.y),
        ..default()
    }
}

fn spawn_death_prompt(mut commands: Commands) {
    let (mut node, bg, chrome) = crate::hud::chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.top = Val::Px(KO_BOX_TOP_PX);
    node.left = Val::Px(style::HUD_MARGIN_PX);
    node.width = Val::Px(KO_BOX_SIZE.x);
    node.height = Val::Px(KO_BOX_SIZE.y);
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            DeathPromptPanel,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                DeathPromptClockText,
                Text::new(String::new()),
                style::text_font(12.0),
                TextColor(theme::TEXT),
                TextLayout::no_wrap(),
                at(KO_CLOCK_AT - BOX_BORDER_PX),
            ));
            p.spawn((
                DeathPromptArt::HomePointShadow,
                at(HOME_POINT_BAR_AT + HOME_POINT_SHADOW_AT - BOX_BORDER_PX),
            ));
            p.spawn((
                DeathPromptArt::HomePointBar,
                Node {
                    width: Val::Px(HOME_POINT_BAR_SIZE.x),
                    height: Val::Px(HOME_POINT_BAR_SIZE.y),
                    ..at(HOME_POINT_BAR_AT - BOX_BORDER_PX)
                },
            ))
            .with_children(|bar| {
                bar.spawn((
                    DeathPromptHomePointText,
                    Text::new(HOME_POINT_ITEM),
                    style::text_font(HOME_POINT_FONT),
                    TextColor(modulate_2x(SELECTED_LABEL_ARGB)),
                    TextShadow {
                        offset: Vec2::splat(2.0),
                        color: LABEL_SHADOW,
                    },
                    TextLayout::no_wrap(),
                    at(CHOICE_LABEL_AT),
                    ZIndex(1),
                ));
                bar.spawn((
                    DeathPromptHomePointer,
                    DeathPromptArt::Pointer,
                    at(POINTER_AT),
                    Visibility::Hidden,
                    ZIndex(2),
                ));
            });
        });

    let (_, bg, chrome) = crate::hud::chrome::menu_frame();
    commands
        .spawn((
            crate::components::InGameEntity,
            DeathPromptConfirmPanel,
            box_layout(&TRACTOR_BOX, false),
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                DeathPromptConfirmText,
                Text::new(String::new()),
                style::text_font(TRACTOR_BOX.question_font),
                TextColor(theme::TEXT),
                TextLayout::no_wrap(),
                at(TRACTOR_BOX.question_at - BOX_BORDER_PX),
            ));
            for (yes, slot) in [true, false].into_iter().zip(TRACTOR_BOX.slots) {
                p.spawn((DeathPromptChoice(yes), choice_node(slot)))
                    .with_children(|choice| spawn_choice(choice, yes));
            }
        });
}

fn choice_node(slot: Vec2) -> Node {
    Node {
        width: Val::Px(CHOICE_SIZE.x),
        height: Val::Px(CHOICE_SIZE.y),
        ..at(slot - BOX_BORDER_PX)
    }
}

/// The shadow, both bars with their labels, and the hand, back to front.
fn spawn_choice(choice: &mut ChildSpawnerCommands, yes: bool) {
    let label = if yes { "Yes" } else { "No" };
    choice.spawn((DeathPromptArt::Shadow, at(SHADOW_AT)));
    for selected in [false, true] {
        let (shift, argb) = if selected {
            (SELECTED_SHIFT, SELECTED_LABEL_ARGB)
        } else {
            (Vec2::ZERO, RESTING_LABEL_ARGB)
        };
        choice
            .spawn((
                DeathPromptChoiceBar { yes, selected },
                DeathPromptArt::Bar { selected },
                Node {
                    width: Val::Px(CHOICE_SIZE.x),
                    height: Val::Px(CHOICE_SIZE.y),
                    ..at(shift)
                },
                Visibility::Hidden,
            ))
            .with_children(|bar| {
                bar.spawn((
                    Text::new(label),
                    style::text_font(CHOICE_FONT),
                    TextColor(modulate_2x(argb)),
                    TextShadow {
                        offset: Vec2::splat(2.0),
                        color: LABEL_SHADOW,
                    },
                    TextLayout::no_wrap(),
                    at(CHOICE_LABEL_AT),
                    // Drawn over the bar quads the art loader adds later.
                    ZIndex(1),
                ));
            });
    }
    choice.spawn((
        DeathPromptPointer(yes),
        DeathPromptArt::Pointer,
        at(POINTER_AT),
        Visibility::Hidden,
    ));
}

/// Fills the bars, shadows and hands with menu art once the UI DAT is
/// readable. Without it the labels still show.
fn load_death_prompt_art(
    mut commands: Commands,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    pending: Query<(Entity, &DeathPromptArt)>,
) {
    let (Some(mut atlas), Some(dat_root)) = (atlas, dat_root) else {
        return;
    };
    if dat_root.0.is_none() || pending.is_empty() {
        return;
    }
    let Some(bar) =
        atlas.ensure_element_texture(CHOICE_BAR, 0, CHOICE_BAR_TEXTURE, &dat_root, &mut images)
    else {
        return;
    };
    let frames: Option<Vec<_>> = (0..POINTER_FRAMES)
        .map(|i| atlas.ensure_element(POINTER_SIDE, i, &dat_root, &mut images))
        .collect();
    let Some(frames) = frames else {
        return;
    };
    // The element's quads start at (18, 8); the bar's node is its corner.
    let origin = bar
        .iter()
        .map(|q| q.rect.min)
        .fold(Vec2::splat(f32::INFINITY), Vec2::min);
    let bar_in = |argb: u32, additive: bool| -> Vec<UiElementQuad> {
        bar.iter()
            .map(|q| UiElementQuad {
                rect: Rect::from_corners(q.rect.min - origin, q.rect.max - origin),
                color: modulate_2x(argb),
                additive,
                ..q.clone()
            })
            .collect()
    };
    let button_alpha = crate::nameplate_color::quad_color([0, 0, 0, BUTTON_VERTEX_ALPHA]).alpha();
    let mut home_point_quad = |[x, y, w, h]: [u16; 4], left: f32| {
        let image = atlas.ensure_texture_region(
            CHOICE_BAR_TEXTURE,
            [x, y, w, h],
            button_alpha,
            &dat_root,
            &mut images,
        )?;
        Some(UiElementQuad {
            image,
            rect: Rect::new(left, 0.0, left + f32::from(w), f32::from(h)),
            color: Color::WHITE,
            additive: true,
            rotation: Rot2::IDENTITY,
        })
    };
    let home_point_bar: Option<Vec<_>> = HOME_POINT_BAR_QUADS
        .iter()
        .map(|&(region, left)| home_point_quad(region, left))
        .collect();
    let home_point_shadow: Option<Vec<_>> = HOME_POINT_BAR_QUADS
        .iter()
        .map(|&([x, y, w, _], left)| home_point_quad([x, y, w, HOME_POINT_SHADOW_ROWS], left))
        .collect();
    let (Some(home_point_bar), Some(home_point_shadow)) = (home_point_bar, home_point_shadow)
    else {
        return;
    };
    let tinted = |quads: &[UiElementQuad], argb: u32, additive: bool| -> Vec<UiElementQuad> {
        quads
            .iter()
            .map(|q| UiElementQuad {
                color: modulate_2x(argb),
                additive,
                ..q.clone()
            })
            .collect()
    };
    for (entity, art) in &pending {
        let mut node = commands.entity(entity);
        node.remove::<DeathPromptArt>();
        match *art {
            DeathPromptArt::HomePointShadow => {
                let quads = tinted(&home_point_shadow, BAR_SHADOW_ARGB, false);
                node.with_children(|p| spawn_element_quads(p, quads, None));
            }
            DeathPromptArt::HomePointBar => {
                let quads = tinted(&home_point_bar, SELECTED_BAR_ARGB, true);
                spawn_additive_bar(&mut node, quads, additive.as_deref_mut());
            }
            DeathPromptArt::Shadow => {
                let quads = bar_in(BAR_SHADOW_ARGB, false);
                node.with_children(|p| spawn_element_quads(p, quads, None));
            }
            DeathPromptArt::Bar { selected } => {
                let argb = if selected {
                    SELECTED_BAR_ARGB
                } else {
                    RESTING_BAR_ARGB
                };
                let quads = bar_in(argb, true);
                spawn_additive_bar(&mut node, quads, additive.as_deref_mut());
            }
            DeathPromptArt::Pointer => {
                node.with_children(|p| {
                    for (i, quads) in frames.iter().cloned().enumerate() {
                        p.spawn((
                            DeathPromptPointerFrame(i),
                            at(Vec2::ZERO),
                            Visibility::Hidden,
                        ))
                        .with_children(|f| spawn_element_quads(f, quads, additive.as_deref_mut()));
                    }
                });
            }
        }
    }
}

/// A bar's quads added onto its own shadow. Without the additive material
/// they fall back to alpha-blended images.
fn spawn_additive_bar(
    node: &mut EntityCommands,
    quads: Vec<UiElementQuad>,
    materials: Option<&mut Assets<UiAdditiveMaterial>>,
) {
    let Some(materials) = materials else {
        node.with_children(|p| spawn_element_quads(p, quads, None));
        return;
    };
    node.with_children(|p| {
        for quad in quads {
            let material = materials.add(UiAdditiveMaterial {
                body: SHADOW_BODY,
                ..UiAdditiveMaterial::for_quad(&quad)
            });
            p.spawn((
                Node {
                    width: Val::Px(quad.rect.width()),
                    height: Val::Px(quad.rect.height()),
                    ..at(quad.rect.min)
                },
                MaterialNode(material),
                OwnAdditiveBody,
            ));
        }
    });
}

/// The server sends the homepoint timer only on status changes, so the clock
/// counts down locally from the last value.
#[derive(Default)]
pub struct DeathClockAnchor {
    server_secs: Option<u32>,
    anchor_elapsed: f64,
}

#[allow(clippy::type_complexity)]
fn update_death_prompt_system(
    time: Res<Time>,
    state: Res<SceneState>,
    mut selection: ResMut<DeathPromptSelection>,
    mut help: ResMut<DeathPromptHelp>,
    mut anchor: Local<DeathClockAnchor>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<DeathPromptPanel>>,
        Query<&mut Node, With<DeathPromptConfirmPanel>>,
        Query<(&mut Node, &mut TextFont), With<DeathPromptConfirmText>>,
        Query<(&mut Node, &DeathPromptChoice)>,
    )>,
    mut texts: ParamSet<(
        Query<&mut Text, With<DeathPromptClockText>>,
        Query<&mut Text, With<DeathPromptConfirmText>>,
    )>,
    mut shown: ParamSet<(
        Query<(&DeathPromptChoiceBar, &mut Visibility)>,
        Query<(&DeathPromptPointer, &mut Visibility)>,
        Query<(&DeathPromptPointerFrame, &mut Visibility)>,
        Query<&mut Visibility, With<DeathPromptHomePointer>>,
    )>,
) {
    let snap = &state.snapshot;
    let dead = is_dead(&state);
    let offer = dead.then_some(snap.death_menu_offer).flatten();
    selection.sync(offer);
    // A revive or home-point zone-in ends the KO; the next one starts closed.
    if !dead && selection.confirming() {
        selection.close_confirm();
    }
    let boxed = dead && (offer.is_some() || selection.confirming());
    let geometry = box_geometry(offer);

    set_display(nodes.p0().single_mut().ok(), dead);
    if let Ok(mut node) = nodes.p1().single_mut() {
        let want = box_layout(geometry, boxed);
        if *node != want {
            *node = want;
        }
    }
    if let Ok((mut node, mut font)) = nodes.p2().single_mut() {
        let want = at(geometry.question_at - BOX_BORDER_PX);
        if *node != want {
            *node = want;
        }
        if font.font_size != geometry.question_font.into() {
            font.font_size = geometry.question_font.into();
        }
    }
    for (mut node, choice) in &mut nodes.p3() {
        let slot = geometry.slots[usize::from(!choice.0)];
        let want = choice_node(slot);
        if *node != want {
            *node = want;
        }
    }

    let accept = selection.accepts_offer();
    for (bar, mut visibility) in &mut shown.p0() {
        set_visibility(&mut visibility, (bar.yes == accept) == bar.selected);
    }
    for (pointer, mut visibility) in &mut shown.p1() {
        set_visibility(&mut visibility, pointer.0 == accept);
    }
    for mut visibility in &mut shown.p3() {
        set_visibility(&mut visibility, !boxed);
    }
    let step = (time.elapsed_secs() / POINTER_FRAME_SECS) as usize % POINTER_FRAMES;
    for (frame, mut visibility) in &mut shown.p2() {
        set_visibility(&mut visibility, frame.0 == step);
    }

    let want_help = dead.then(|| match (boxed, offer) {
        (true, Some(kuluu_snapshot::DeathMenuOffer::Raise)) => (
            RAISE_TITLE.to_string(),
            if accept {
                RAISE_ACCEPT_HELP
            } else {
                RAISE_DECLINE_HELP
            }
            .to_string(),
        ),
        (true, _) => (String::new(), String::new()),
        (false, _) => (KO_TITLE.to_string(), KO_HELP.to_string()),
    });
    if help.0 != want_help {
        help.0 = want_help;
    }

    let now = time.elapsed_secs_f64();
    let server = dead.then_some(snap.death_homepoint_secs).flatten();
    if anchor.server_secs != server {
        anchor.server_secs = server;
        anchor.anchor_elapsed = now;
    }
    let clock = match anchor.server_secs {
        Some(secs) => {
            let ticked = (now - anchor.anchor_elapsed).max(0.0) as u32;
            format!("Time Left: {}", format_mmss(secs.saturating_sub(ticked)))
        }
        None => String::new(),
    };
    set_text(texts.p0().single_mut().ok(), &clock);
    set_text(texts.p1().single_mut().ok(), confirm_question(offer));
}

fn set_display(node: Option<Mut<Node>>, shown: bool) {
    let want = if shown { Display::Flex } else { Display::None };
    if let Some(mut node) = node {
        if node.display != want {
            node.display = want;
        }
    }
}

/// Children inherit, so a shown bar or hand follows its box.
fn set_visibility(visibility: &mut Mut<Visibility>, shown: bool) {
    let want = if shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if **visibility != want {
        **visibility = want;
    }
}

fn set_text(text: Option<Mut<Text>>, label: &str) {
    if let Some(mut text) = text {
        if text.0 != label {
            text.0 = label.to_string();
        }
    }
}

fn format_mmss(secs: u32) -> String {
    format!("{}:{:02}", secs / SECS_PER_MIN, secs % SECS_PER_MIN)
}

fn confirm_question(offer: Option<kuluu_snapshot::DeathMenuOffer>) -> &'static str {
    match offer {
        None => HOME_POINT_CONFIRM,
        Some(kuluu_snapshot::DeathMenuOffer::Raise) => RAISE_QUESTION,
        Some(kuluu_snapshot::DeathMenuOffer::Tractor) => TRACTOR_QUESTION,
    }
}

fn box_geometry(offer: Option<kuluu_snapshot::DeathMenuOffer>) -> &'static BoxGeometry {
    match offer {
        Some(kuluu_snapshot::DeathMenuOffer::Raise) => &RAISE_BOX,
        None | Some(kuluu_snapshot::DeathMenuOffer::Tractor) => &TRACTOR_BOX,
    }
}

/// The Yes/No box's frame. Its children are all placed absolutely.
fn box_layout(geometry: &BoxGeometry, shown: bool) -> Node {
    let (mut node, ..) = crate::hud::chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.padding = UiRect::ZERO;
    node.border = UiRect::all(Val::Px(BOX_BORDER_PX));
    node.left = geometry.left;
    node.bottom = geometry.bottom;
    node.width = Val::Px(geometry.size.x);
    node.height = Val::Px(geometry.size.y);
    node.display = if shown { Display::Flex } else { Display::None };
    node
}

pub fn drain_death_prompt_selection(
    mut selection: ResMut<DeathPromptSelection>,
    mut help: ResMut<DeathPromptHelp>,
) {
    *selection = DeathPromptSelection::default();
    help.0 = None;
}

pub fn is_dead(state: &SceneState) -> bool {
    let snap = &state.snapshot;
    resolve_self(&snap.party, snap.self_char_id)
        .map(|m| m.hp_pct == 0)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    #[test]
    fn the_plugin_spawns_one_hidden_prompt_on_its_schedule() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<Assets<Image>>()
            .init_schedule(EnterGame)
            .add_plugins(DeathPresentationPlugin::new(EnterGame));
        app.update();
        let panels = |app: &mut App| {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, With<DeathPromptPanel>>();
            q.iter(world).map(|node| node.display).collect::<Vec<_>>()
        };
        assert!(panels(&mut app).is_empty());
        app.world_mut().run_schedule(EnterGame);
        app.update();
        assert_eq!(panels(&mut app), [Display::None]);
        assert_eq!(*app.world().resource::<DeathPromptHelp>(), DeathPromptHelp(None));
    }
    use kuluu_snapshot::PartyMember;

    fn member(id: u32, hp_pct: u8) -> PartyMember {
        PartyMember {
            id,
            act_index: 1,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct,
            mp_pct: 100,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            in_mog_house: false,
            party_no: 0,
        }
    }

    #[test]
    fn is_dead_true_when_self_party_row_at_zero() {
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![member(7, 0)];
        assert!(is_dead(&state));
    }

    #[test]
    fn is_dead_false_when_self_alive() {
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![member(7, 50)];
        assert!(!is_dead(&state));
    }

    #[test]
    fn is_dead_false_when_party_empty() {
        let state = SceneState::default();
        assert!(!is_dead(&state));
    }

    #[test]
    fn is_dead_falls_back_to_first_member_when_self_id_unknown() {
        let mut state = SceneState::default();
        state.snapshot.self_char_id = None;
        state.snapshot.party = vec![member(99, 0)];
        assert!(is_dead(&state));
    }

    #[test]
    fn offers_and_the_home_point_ask_their_own_question() {
        use kuluu_snapshot::DeathMenuOffer;

        assert_eq!(confirm_question(None), "Return to Home Point?");
        assert_eq!(
            confirm_question(Some(DeathMenuOffer::Raise)),
            "Allow yourself\n to be revived?"
        );
        assert_eq!(
            confirm_question(Some(DeathMenuOffer::Tractor)),
            "Accept Tractor?"
        );
    }

    #[test]
    fn mmss_zero_pads_the_seconds_field() {
        assert_eq!(format_mmss(0), "0:00");
        assert_eq!(format_mmss(9), "0:09");
        assert_eq!(format_mmss(3595), "59:55");
    }

    #[test]
    fn the_confirmation_opens_on_no_and_an_offer_closes_it() {
        use kuluu_snapshot::DeathMenuOffer;

        let mut selection = DeathPromptSelection::default();
        selection.open_confirm();
        assert!(selection.confirming());
        assert!(!selection.accepts_offer());
        selection.toggle();
        assert!(selection.accepts_offer());
        selection.sync(Some(DeathMenuOffer::Tractor));
        assert!(!selection.confirming());
        assert!(!selection.accepts_offer());
    }

    /// KO in world input: the K.O. help and clock show; opening the
    /// confirmation blanks the bar and shows the Yes/No box.
    #[test]
    fn the_prompt_follows_the_ko_and_the_confirmation() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<DeathPromptSelection>();
        world.init_resource::<DeathPromptHelp>();
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![member(7, 0)];
        state.snapshot.death_homepoint_secs = Some(3595);
        world.insert_resource(state);
        world.run_system_once(spawn_death_prompt).unwrap();
        world.run_system_once(update_death_prompt_system).unwrap();

        let help = &world.resource::<DeathPromptHelp>().0;
        assert_eq!(help.as_ref().map(|h| h.0.as_str()), Some("K.O."));
        let clock = world
            .query_filtered::<&Text, With<DeathPromptClockText>>()
            .single(&world)
            .unwrap();
        assert_eq!(clock.0, "Time Left: 59:55");
        let confirm_shown = |world: &mut World| {
            world
                .query_filtered::<&Node, With<DeathPromptConfirmPanel>>()
                .single(world)
                .unwrap()
                .display
                == Display::Flex
        };
        assert!(!confirm_shown(&mut world));
        let home_hand = |world: &mut World| {
            *world
                .query_filtered::<&Visibility, With<DeathPromptHomePointer>>()
                .single(world)
                .unwrap()
                == Visibility::Inherited
        };
        assert!(home_hand(&mut world));

        world.resource_mut::<DeathPromptSelection>().open_confirm();
        world.run_system_once(update_death_prompt_system).unwrap();
        assert!(confirm_shown(&mut world));
        assert!(!home_hand(&mut world));
        let placed = world
            .query_filtered::<&Node, With<DeathPromptConfirmPanel>>()
            .single(&world)
            .map(|n| (n.left, n.bottom, n.width))
            .unwrap();
        assert_eq!(placed, (Val::Px(130.0), Val::Px(40.0), Val::Px(252.0)));
        assert_eq!(
            world.resource::<DeathPromptHelp>().0,
            Some((String::new(), String::new()))
        );

        world.resource_mut::<SceneState>().snapshot.party = vec![member(7, 100)];
        world.run_system_once(update_death_prompt_system).unwrap();
        assert!(!world.resource::<DeathPromptSelection>().confirming());
        assert_eq!(world.resource::<DeathPromptHelp>().0, None);
    }

    /// Raise opens on Yes and Tractor on No (kuluu-sem-20261101 r04, r10); a
    /// repeated offer keeps the player's choice.
    #[test]
    fn each_offer_opens_on_its_own_default() {
        use kuluu_snapshot::DeathMenuOffer;

        let mut selection = DeathPromptSelection::default();
        selection.sync(Some(DeathMenuOffer::Raise));
        assert!(selection.accepts_offer());
        selection.choose(false);
        selection.sync(Some(DeathMenuOffer::Raise));
        assert!(!selection.accepts_offer());
        selection.sync(Some(DeathMenuOffer::Tractor));
        assert!(!selection.accepts_offer());
    }

    /// Raise names its choice in the top bar and stacks its choices in a
    /// small box; Tractor blanks the bar and puts them side by side in a wide
    /// one. The cursor bar and hand follow the selection.
    #[test]
    fn offers_take_their_own_help_and_layout() {
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_snapshot::DeathMenuOffer;

        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<DeathPromptSelection>();
        world.init_resource::<DeathPromptHelp>();
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(7);
        state.snapshot.party = vec![member(7, 0)];
        state.snapshot.death_menu_offer = Some(DeathMenuOffer::Raise);
        world.insert_resource(state);
        world.run_system_once(spawn_death_prompt).unwrap();
        world.run_system_once(update_death_prompt_system).unwrap();
        let help = |world: &World| world.resource::<DeathPromptHelp>().0.clone();
        let slot = |world: &mut World, yes: bool| {
            world
                .query::<(&Node, &DeathPromptChoice)>()
                .iter(world)
                .find(|(_, c)| c.0 == yes)
                .map(|(n, _)| (n.left, n.top))
                .unwrap()
        };
        let box_width = |world: &mut World| {
            world
                .query_filtered::<&Node, With<DeathPromptConfirmPanel>>()
                .single(world)
                .unwrap()
                .width
        };
        let cursor_bar = |world: &mut World| {
            let shown: Vec<_> = world
                .query::<(&DeathPromptChoiceBar, &Visibility)>()
                .iter(world)
                .filter(|(_, v)| **v != Visibility::Hidden)
                .map(|(b, _)| (b.yes, b.selected))
                .collect();
            assert_eq!(shown.len(), 2, "one bar per choice");
            shown.into_iter().find(|&(_, selected)| selected).unwrap().0
        };
        assert_eq!(
            help(&world),
            Some(("Revival".into(), "Accept revival.".into()))
        );
        assert_eq!(box_width(&mut world), Val::Px(112.0));
        assert_eq!(slot(&mut world, true), (Val::Px(20.0), Val::Px(29.0)));
        assert_eq!(slot(&mut world, false), (Val::Px(20.0), Val::Px(45.0)));
        assert!(cursor_bar(&mut world));
        world.resource_mut::<DeathPromptSelection>().choose(false);
        world.run_system_once(update_death_prompt_system).unwrap();
        assert_eq!(
            help(&world),
            Some(("Revival".into(), "Decline revival.".into()))
        );
        assert!(!cursor_bar(&mut world));

        world.resource_mut::<SceneState>().snapshot.death_menu_offer =
            Some(DeathMenuOffer::Tractor);
        world.run_system_once(update_death_prompt_system).unwrap();
        assert_eq!(help(&world), Some((String::new(), String::new())));
        assert_eq!(box_width(&mut world), Val::Px(252.0));
        assert_eq!(slot(&mut world, true), (Val::Px(57.0), Val::Px(65.0)));
        assert_eq!(slot(&mut world, false), (Val::Px(153.0), Val::Px(65.0)));
        assert!(!cursor_bar(&mut world));
    }

    /// 0x80 is full strength; the cursor bar is the reference's brown and its
    /// label orange.
    #[test]
    fn draw_colours_double_under_modulate_2x() {
        let white = modulate_2x(RESTING_LABEL_ARGB).to_srgba();
        assert_eq!((white.red, white.green, white.blue), (1.0, 1.0, 1.0));
        let orange = modulate_2x(SELECTED_LABEL_ARGB).to_srgba();
        assert_eq!(orange.red, 1.0);
        assert!((orange.green - 160.0 / 255.0).abs() < 1e-6);
        assert!((orange.blue - 64.0 / 255.0).abs() < 1e-6);
        let brown = modulate_2x(SELECTED_BAR_ARGB).to_srgba();
        assert!((brown.red - 194.0 / 255.0).abs() < 1e-6);
        assert_eq!(brown.alpha, 1.0);
    }

    /// The choice bar is one 88x16 pair of quads. The DAT marks them
    /// alpha-blended; the reference draws them additive.
    #[test]
    fn real_dat_choice_bar_resolves() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dat_root = UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let quads = atlas
            .ensure_element_texture(CHOICE_BAR, 0, CHOICE_BAR_TEXTURE, &dat_root, &mut images)
            .expect("choice bar art");
        let bounds = quads.iter().fold(quads[0].rect, |all, q| all.union(q.rect));
        assert_eq!(bounds.size(), CHOICE_SIZE);

        for (region, _) in HOME_POINT_BAR_QUADS {
            assert!(atlas
                .ensure_texture_region(CHOICE_BAR_TEXTURE, region, 1.0, &dat_root, &mut images)
                .is_some());
        }
    }

    #[test]
    fn the_home_point_bar_spans_the_logged_quads() {
        let right_edge = HOME_POINT_BAR_QUADS
            .iter()
            .map(|&([.., w, _], left)| left + f32::from(w))
            .fold(0.0, f32::max);
        assert_eq!(right_edge, HOME_POINT_BAR_SIZE.x);
        for pair in HOME_POINT_BAR_QUADS.windows(2) {
            let ([.., w, _], left) = pair[0];
            assert_eq!(left + f32::from(w), pair[1].1);
        }
    }
}
