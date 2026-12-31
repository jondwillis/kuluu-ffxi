//! Game text drawn in more than one colour: element icons in their own
//! element colour, everything else in the text colour.
//!
//! A consumer writes the game text into [`TintedText`] where it wrote into
//! `Text`, and keeps its own compare-before-write and layout.
//! [`sync_tinted_text`] owns the `Text` root and the [`TintedSpan`] children.

use bevy::prelude::*;

use bevy::text::{LetterSpacing, LineHeight};

use crate::hud::icon_cell::{
    add_icon_cells, fit_icon_cells, sync_line_runs, LineRun, RunChild, RunStyle,
};
use crate::hud::style::theme;
use kuluu_render_ui::ui_font::{drawable_text, tint_runs, TextRun};

/// The game text of one text entity, as decoded or as
/// [`kuluu_render_ui::ui_font::drawable_text`] returns it. It derefs to the string, so
/// a consumer compares and assigns it like `Text`.
#[derive(Component, Default, Clone, Debug, PartialEq, Eq)]
#[require(Text)]
pub struct TintedText(pub String);

impl std::ops::Deref for TintedText {
    type Target = String;

    fn deref(&self) -> &String {
        &self.0
    }
}

impl std::ops::DerefMut for TintedText {
    fn deref_mut(&mut self) -> &mut String {
        &mut self.0
    }
}

/// A span or icon that [`sync_tinted_text`] spawned under a [`TintedText`] root.
#[derive(Component, Clone)]
pub struct TintedSpan;

/// Adds [`sync_tinted_text`]. Each consumer plugin adds it through
/// [`add_tinted_text`].
pub struct TintedTextPlugin;

impl Plugin for TintedTextPlugin {
    fn build(&self, app: &mut App) {
        add_icon_cells(app);
        app.add_systems(
            PostUpdate,
            sync_tinted_text
                .before(bevy::ui::UiSystems::Content)
                .before(fit_icon_cells),
        );
    }
}

/// Adds [`TintedTextPlugin`] unless a consumer already did.
pub fn add_tinted_text(app: &mut App) {
    if !app.is_plugin_added::<TintedTextPlugin>() {
        app.add_plugins(TintedTextPlugin);
    }
}

/// Writes `want` into the entity's [`TintedText`] when it has one, else into
/// its `Text`. It writes only on a change, so a plain `Text` takes the form that
/// [`kuluu_render_ui::ui_font::GameTextFoldPlugin`] leaves there. Use it where
/// one loop fills many roles and only some of them carry element icons.
pub fn write_game_text(text: &mut Mut<Text>, tinted: Option<&mut Mut<TintedText>>, want: String) {
    match tinted {
        Some(tinted) if tinted.0 != want => tinted.0 = want,
        Some(_) => {}
        None => {
            let want = drawable_text(&want);
            if text.0 != *want {
                text.0 = want.into_owned();
            }
        }
    }
}

type TintedRoot = (
    Entity,
    &'static TintedText,
    Option<&'static TextColor>,
    Option<&'static TextFont>,
    Option<&'static LineHeight>,
    Option<&'static LetterSpacing>,
    Option<&'static Children>,
);

/// Sets each changed root to its leading text run, and its children to the
/// later runs through [`sync_line_runs`]. A text without an element icon
/// stays whole in the root. The children take the root's font, line height
/// and letter spacing, so an icon line matches the other lines.
pub fn sync_tinted_text(
    mut commands: Commands,
    roots: Query<
        TintedRoot,
        (
            Or<(Changed<TintedText>, Changed<TextColor>)>,
            Without<TintedSpan>,
        ),
    >,
    mut texts: Query<&mut Text>,
    mut spans: Query<RunChild, With<TintedSpan>>,
) {
    for (entity, source, color, font, line_height, letter_spacing, children) in &roots {
        let base = color.map_or(theme::TEXT, |color| color.0);
        let mut runs = tint_runs(source);
        let root = match runs.first() {
            Some(TextRun::Text(_)) => match runs.remove(0) {
                TextRun::Text(text) => text,
                _ => String::new(),
            },
            _ => String::new(),
        };
        if let Ok(mut text) = texts.get_mut(entity) {
            if text.0 != root {
                text.0 = root;
            }
        }
        let runs: Vec<LineRun> = runs
            .into_iter()
            .map(|run| match run {
                TextRun::Text(text) => LineRun::Text(text, base),
                TextRun::Element(icon) => LineRun::Icon(icon),
                TextRun::Mark(mark) => LineRun::Mark(mark),
                TextRun::Rank(rank) => LineRun::Rank(rank),
            })
            .collect();
        let style = RunStyle {
            font: font.cloned().unwrap_or_default(),
            line_height: line_height.copied().unwrap_or_default(),
            letter_spacing: letter_spacing.copied().unwrap_or_default(),
        };
        sync_line_runs(
            &mut commands,
            entity,
            children,
            &runs,
            false,
            TintedSpan,
            &style,
            &mut spans,
        );
    }
}

/// The whole text drawn for `root`: its own text, its spans, and each icon
/// as its [`kuluu_render_ui::ui_font::ElementIcon::cell`].
#[cfg(test)]
pub(crate) fn drawn_text(world: &World, root: Entity) -> String {
    let mut out = world
        .get::<Text>(root)
        .map(|t| t.0.clone())
        .unwrap_or_default();
    for child in world.get::<Children>(root).into_iter().flatten() {
        if let Some(span) = world.get::<TextSpan>(*child) {
            out.push_str(&span.0);
        } else if let Some(icon) = world.get::<crate::hud::icon_cell::IconCell>(*child) {
            out.push_str(&icon.0.cell());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::ui_font::ElementIcon;

    fn app() -> App {
        let mut app = App::new();
        add_tinted_text(&mut app);
        app
    }

    fn span_colours(app: &App, root: Entity) -> Vec<(String, Color)> {
        crate::hud::icon_cell::drawn_runs(app.world(), root)
    }

    #[test]
    fn element_icons_become_tinted_spans_and_the_rest_keeps_the_text_colour() {
        let mut app = app();
        let water = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + 5).unwrap();
        let base = theme::MUTED;
        let root = app
            .world_mut()
            .spawn((
                TintedText(format!("Feed which? {water}12 left")),
                TextColor(base),
            ))
            .id();
        app.update();
        assert_eq!(app.world().get::<Text>(root).unwrap().0, "Feed which? ");
        assert_eq!(
            span_colours(&app, root),
            vec![
                (
                    ElementIcon::Water.cell(),
                    theme::element_icon(ElementIcon::Water)
                ),
                ("12 left".to_string(), base),
            ]
        );
    }

    /// The detail-row consumers share one write path: a role spawned with
    /// `TintedText` gets spans for its icons, and a role without it keeps a
    /// plain `Text`.
    #[test]
    fn write_game_text_routes_icon_text_through_the_tinted_roots() {
        fn fill(mut roles: Query<(&mut Text, Option<&mut TintedText>)>) {
            let ice = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + 1).unwrap();
            for (mut text, mut tinted) in &mut roles {
                write_game_text(&mut text, tinted.as_mut(), format!("Ice {ice}3"));
            }
        }
        let mut app = app();
        app.add_systems(Update, fill);
        let tinted = app.world_mut().spawn(TintedText::default()).id();
        let plain = app.world_mut().spawn(Text::new("")).id();
        app.update();
        assert_eq!(app.world().get::<Text>(tinted).unwrap().0, "Ice ");
        assert_eq!(
            span_colours(&app, tinted)[0],
            (
                ElementIcon::Ice.cell(),
                theme::element_icon(ElementIcon::Ice)
            )
        );
        assert!(span_colours(&app, plain).is_empty());
        assert!(app
            .world()
            .get::<Text>(plain)
            .unwrap()
            .0
            .starts_with("Ice "));
    }

    /// A text that needs folding settles after one write, so an open window does not lay it out
    /// on every frame.
    #[test]
    fn write_game_text_leaves_a_folded_plain_text_alone() {
        #[derive(Resource, Default)]
        struct Writes(usize);
        fn fill(mut texts: Query<&mut Text>) {
            let ice = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + 1).unwrap();
            for mut text in &mut texts {
                write_game_text(&mut text, None, format!("Ice {ice}3"));
            }
        }
        fn count(mut writes: ResMut<Writes>, changed: Query<(), Changed<Text>>) {
            writes.0 += changed.iter().count();
        }
        let mut app = App::new();
        app.add_plugins(kuluu_render_ui::ui_font::GameTextFoldPlugin)
            .init_resource::<Writes>()
            .add_systems(Update, fill)
            .add_systems(Last, count);
        app.world_mut().spawn(Text::new(""));
        app.update();
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Writes>().0, 1);
    }

    /// Layout reads letter spacing from each span, so a split line keeps the
    /// root's tracking only when its spans carry it.
    #[test]
    fn the_spans_keep_the_roots_letter_spacing() {
        let mut app = app();
        let water = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + 5).unwrap();
        let tracking = bevy::text::LetterSpacing::Px(0.5);
        let root = app
            .world_mut()
            .spawn((TintedText(format!("<{water} STG:1>")), tracking))
            .id();
        app.update();
        let children = app.world().get::<Children>(root).unwrap();
        assert_eq!(children.len(), 2);
        for child in children.iter() {
            assert_eq!(
                app.world().get::<bevy::text::LetterSpacing>(child),
                Some(&tracking)
            );
        }
    }

    #[test]
    fn a_rewrite_replaces_the_spans_and_a_plain_text_stays_in_the_root() {
        let mut app = app();
        let fire = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32).unwrap();
        let root = app.world_mut().spawn(TintedText(format!("{fire}1"))).id();
        app.update();
        assert_eq!(app.world().get::<Text>(root).unwrap().0, "");
        assert_eq!(span_colours(&app, root).len(), 2);
        app.world_mut().get_mut::<TintedText>(root).unwrap().0 = "plain".into();
        app.update();
        assert_eq!(app.world().get::<Text>(root).unwrap().0, "plain");
        assert!(span_colours(&app, root).is_empty());
        assert_eq!(drawn_text(app.world(), root), "plain");
    }
}
