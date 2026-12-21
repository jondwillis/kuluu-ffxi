//! The HP, MP and TP panel that shows at the upper left while the character
//! is engaged.
//!
//! The panel sits in the status-icon region, before the icons, so the icons
//! start to its right while it shows and return to the left edge when it
//! goes. It is a flex column of three rows: label, gauge, value. Labels and
//! values are HUD text and the bars are the shared [`Gauge`], so the panel
//! stays sharp at every UI Scale and reads no client bitmap.
//!
//! The presenter only paints. [`CombatVitalsFrame`] decides whether the panel
//! shows and what it holds, and [`CombatVitalsPulseFrame`] supplies the TP
//! pulse. Values and the pulse change the existing nodes in place; a new
//! character or zone builds a new panel.

use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::ui::BackgroundGradient;

use super::chrome;
use super::combat_vitals::{CombatTp, CombatVitals, CombatVitalsFrame, TpTier};
use super::combat_vitals_driver::{CombatVitalsPulseDriverSet, CombatVitalsPulseFrame};
use super::gauge::{tinted_fill_bands, Gauge, GaugeKind, GaugeOverlay, GaugePaint};
use super::layout::{HudPlace, HudRegion};
use super::style::{
    self,
    bar::{rgb, vitals},
    text_size, Length,
};
use super::typography::{CatalogueItalic, MenuLabelFace};

pub struct CombatVitalsPresentationPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CombatVitalsPresentationSet;

impl Plugin for CombatVitalsPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (update_surface, passive_descendants)
                .chain()
                .in_set(CombatVitalsPresentationSet)
                .after(CombatVitalsPulseDriverSet)
                .before(chrome::apply_panel_chrome),
        );
    }
}

/// Panel span. The reference panel is a little wider than the right-column
/// panels, which leaves the gauges about as long as the Solo HP gauge.
pub(super) const PANEL_WIDTH: Length = Length::points(128.0);
const PANEL_PADDING: UiRect = UiRect::axes(Length::points(4.0).val(), Length::points(5.0).val());
/// Row pitch. Glyphs are taller than the gauges, so rows have a fixed height
/// and the text centres on its gauge.
const ROW_HEIGHT: Length = Length::points(10.0);
const ROW_GAP: Length = Length::points(1.0);
const COLUMN_GAP: Length = Length::points(3.0);
const LABEL_WIDTH: Length = Length::points(18.0);
/// Room for four digits, the widest TP value, so the gauges of the three rows
/// share their right edge. A longer HP value widens only its own row.
const VALUE_WIDTH: Length = text_size::VALUE.times(4.0 * style::MONO_ADVANCE_EM);

/// Opacity of the growing TP layer over the pulsing one. The reference adds
/// the two layers, so the pulse stays visible under the upper layer; a
/// translucent upper layer keeps that without an additive blend.
const TP_OVERLAY_OPACITY: f32 = 0.6;

/// All three rows use the HP gauge shape; the reference draws one track and
/// cap art for the three resources.
const KIND: GaugeKind = GaugeKind::Hp;

const ROWS: [(&str, [u8; 3]); 3] = [
    ("HP", vitals::HP_LABEL),
    ("MP", vitals::MP_LABEL),
    ("TP", vitals::TP_LABEL),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SurfaceKey {
    self_id: u32,
    zone_generation: u64,
}

/// What the panel shows. A target switch is not part of it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    hp_percent: f32,
    mp_percent: f32,
    /// In the order of [`ROWS`].
    values: [u32; 3],
    tp: TpBar,
}

impl Shown {
    fn new(frame: CombatVitals, pulse_alpha: u8) -> Self {
        Self {
            hp_percent: f32::from(frame.hp.percentage),
            mp_percent: f32::from(frame.mp.percentage),
            values: [
                frame.hp.current,
                frame.mp.current,
                u32::from(frame.tp.value()),
            ],
            tp: TpBar::new(frame.tp, pulse_alpha),
        }
    }
}

/// The TP gauge: a base layer, and from 1000 TP a second layer of the next
/// tier that grows with the remainder.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TpBar {
    base: TpFill,
    overlay: Option<TpFill>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TpFill {
    tier: TpTier,
    percent: f32,
    opacity: f32,
}

impl TpBar {
    fn new(tp: CombatTp, pulse_alpha: u8) -> Self {
        let layers = tp.layers(pulse_alpha);
        let base = layers[0];
        Self {
            base: TpFill {
                tier: base.tier,
                percent: base.fraction() * 100.0,
                // The layer carries a tint alpha in which 128 is opaque.
                opacity: ((base.modulation_argb >> 24) as f32 / 128.0).min(1.0),
            },
            overlay: layers.get(1).map(|layer| TpFill {
                tier: layer.tier,
                percent: layer.fraction() * 100.0,
                opacity: TP_OVERLAY_OPACITY,
            }),
        }
    }

    /// The second layer always exists so it can grow in place; it is empty
    /// below 1000 TP and at 3000.
    fn overlay(self) -> TpFill {
        self.overlay.unwrap_or(TpFill {
            tier: self.base.tier,
            percent: 0.0,
            opacity: TP_OVERLAY_OPACITY,
        })
    }
}

fn tier_color(tier: TpTier) -> Color {
    rgb(match tier {
        TpTier::Low => vitals::TP_LOW,
        TpTier::Middle => vitals::TP_MIDDLE,
        TpTier::High => vitals::TP_HIGH,
        TpTier::FullAt1000 => vitals::TP_FULL_1000,
        TpTier::FullAt2000 => vitals::TP_FULL_2000,
    })
}

fn tp_bands(fill: TpFill) -> BackgroundGradient {
    tinted_fill_bands(KIND, tier_color(fill.tier), fill.opacity)
}

/// The panel root, with the nodes that value and pulse changes rewrite.
#[derive(Component)]
struct Surface {
    key: SurfaceKey,
    shown: Shown,
    hp_fill: Entity,
    mp_fill: Entity,
    /// Fill and row shading of each TP layer.
    tp_base: [Entity; 2],
    tp_overlay: [Entity; 2],
}

/// Value text of one row, by its index in [`ROWS`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct VitalsValue(usize);

/// Label text of one row.
#[derive(Component)]
struct VitalsLabel;

fn row_gauge(index: usize, shown: Shown) -> Gauge {
    match index {
        0 => Gauge::new(KIND, 1.0, shown.hp_percent),
        1 => Gauge::new(KIND, 1.0, shown.mp_percent).paint(GaugePaint::Tinted {
            fill: rgb(vitals::MP_FILL),
        }),
        _ => {
            let overlay = shown.tp.overlay();
            Gauge::new(KIND, 1.0, shown.tp.base.percent)
                .paint(GaugePaint::Tinted {
                    fill: tier_color(shown.tp.base.tier),
                })
                .overlay(GaugeOverlay {
                    percent: overlay.percent,
                    fill: tier_color(overlay.tier),
                    opacity: overlay.opacity,
                })
        }
    }
}

fn spawn_surface(commands: &mut Commands, key: SurfaceKey, shown: Shown) {
    let (mut node, fill, border) = style::window_frame();
    node.width = PANEL_WIDTH.val();
    node.flex_shrink = 0.0;
    node.padding = PANEL_PADDING;
    node.row_gap = ROW_GAP.val();
    let mut fills = [[Entity::PLACEHOLDER; 2]; 3];
    let mut tp_overlay = [Entity::PLACEHOLDER; 2];
    let root = commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            HudPlace::at(HudRegion::StatusIcons).order(HudRegion::VITALS_ORDER),
            node,
            fill,
            border,
            chrome::PanelChrome::PLAIN,
            Pickable::IGNORE,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|panel| {
            for (index, (label, label_color)) in ROWS.into_iter().enumerate() {
                panel
                    .spawn(Node {
                        height: ROW_HEIGHT.val(),
                        align_items: AlignItems::Center,
                        column_gap: COLUMN_GAP.val(),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn(Node {
                            width: LABEL_WIDTH.val(),
                            flex_shrink: 0.0,
                            ..default()
                        })
                        .with_children(|cell| {
                            style::spawn_outlined(
                                cell,
                                Node::default(),
                                (VitalsLabel, MenuLabelFace),
                                label,
                                text_size::VALUE,
                                rgb(label_color),
                            );
                        });
                        let parts = row_gauge(index, shown).stretch().spawn(row);
                        fills[index] = [parts.fill, parts.bands[1]];
                        if let Some(layer) = parts.overlay {
                            tp_overlay = layer;
                        }
                        row.spawn(Node {
                            min_width: VALUE_WIDTH.val(),
                            flex_shrink: 0.0,
                            justify_content: JustifyContent::FlexEnd,
                            ..default()
                        })
                        .with_children(|cell| {
                            style::spawn_outlined(
                                cell,
                                Node::default(),
                                (VitalsValue(index), CatalogueItalic),
                                &shown.values[index].to_string(),
                                text_size::VALUE,
                                style::bar::VALUE_WHITE,
                            );
                        });
                    });
            }
        })
        .id();
    commands.entity(root).insert(Surface {
        key,
        shown,
        hp_fill: fills[0][0],
        mp_fill: fills[1][0],
        tp_base: fills[2],
        tp_overlay,
    });
}

fn set_percent(nodes: &mut Query<&mut Node>, entity: Entity, percent: f32) {
    let width = Val::Percent(percent.clamp(0.0, 100.0));
    if let Ok(mut node) = nodes.get_mut(entity) {
        if node.width != width {
            node.width = width;
        }
    }
}

fn set_bands(
    gradients: &mut Query<&mut BackgroundGradient>,
    entity: Entity,
    bands: BackgroundGradient,
) {
    if let Ok(mut gradient) = gradients.get_mut(entity) {
        if *gradient != bands {
            *gradient = bands;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_surface(
    mut commands: Commands,
    frame: Option<Res<CombatVitalsFrame>>,
    pulse: Option<Res<CombatVitalsPulseFrame>>,
    mut surfaces: Query<(Entity, &mut Surface)>,
    children: Query<&Children>,
    mut nodes: Query<&mut Node>,
    mut gradients: Query<&mut BackgroundGradient>,
    mut texts: Query<(&VitalsValue, &mut Text)>,
) {
    let ready = frame
        .as_ref()
        .and_then(|frame| frame.0)
        .zip(pulse.as_ref().map(|pulse| pulse.alpha));
    let Some((frame, alpha)) = ready else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let key = SurfaceKey {
        self_id: frame.self_id,
        zone_generation: frame.zone_generation,
    };
    let shown = Shown::new(frame, alpha);
    let mut current = None;
    for (entity, surface) in &mut surfaces {
        if current.is_none() && surface.key == key {
            current = Some((entity, surface));
        } else {
            commands.entity(entity).despawn();
        }
    }
    let Some((root, mut surface)) = current else {
        spawn_surface(&mut commands, key, shown);
        return;
    };
    if surface.shown == shown {
        return;
    }
    set_percent(&mut nodes, surface.hp_fill, shown.hp_percent);
    set_percent(&mut nodes, surface.mp_fill, shown.mp_percent);
    for (layer, fill) in [
        (surface.tp_base, shown.tp.base),
        (surface.tp_overlay, shown.tp.overlay()),
    ] {
        set_percent(&mut nodes, layer[0], fill.percent);
        set_bands(&mut gradients, layer[1], tp_bands(fill));
    }
    if surface.shown.values != shown.values {
        for entity in children.iter_descendants(root) {
            if let Ok((value, mut text)) = texts.get_mut(entity) {
                let want = shown.values[value.0].to_string();
                if text.0 != want {
                    text.0 = want;
                }
            }
        }
    }
    surface.shown = shown;
}

/// The panel takes no pointer input, so clicks reach the world under it.
fn passive_descendants(
    mut commands: Commands,
    roots: Query<Entity, With<Surface>>,
    children: Query<&Children>,
    pickable: Query<&Pickable>,
) {
    for root in &roots {
        for entity in children.iter_descendants(root) {
            if pickable.get(entity).ok() != Some(&Pickable::IGNORE) {
                commands.entity(entity).insert(Pickable::IGNORE);
            }
        }
    }
}

#[cfg(test)]
mod tests;
