//! Settled original preparation presentation; action admission and clock publication have separate owners.

use super::item_dat_root::ItemDatRoot;
use super::preparation_gauge::{
    PreparationGauge, PreparationGaugePlugin, PreparationGaugeSet, PreparationSample,
    PreparationScope,
};
use crate::hud::style::pt;
use bevy::{app::PluginGroupBuilder, picking::Pickable, prelude::*};
use ffxi_dat::DatRoot;
use kuluu_render_ui::byte_space_ui::{
    ByteSpaceUiAlphaTest, ByteSpaceUiAvailable, ByteSpaceUiBlend, ByteSpaceUiQuad,
};
use kuluu_render_ui::catalogue_art::{
    CatalogueArt, CatalogueArtSet, CatalogueBody, CatalogueBodyProfile, CatalogueBodyStyle,
};
use kuluu_render_ui::original_numeric_art::{OriginalNumericArt, OriginalNumericArtSet};
use kuluu_render_ui::ui_element_atlas::{PreparedUiQuad, UiElementAtlas, UiElementDatRoot};
use std::sync::Arc;

/// The Casting Time gauge: scope and admission from the source receipts, the
/// receipt and local item publishers, the motion clock adapter, the gauge
/// state and one presentation.
///
/// The owned [`CastingTimePanePlugin`](super::casting_time_pane::CastingTimePanePlugin)
/// presents by default. [`CastingTimePresentationPlugin`] draws the original
/// art from the client DAT for comparison; enable it only with the owned pane
/// disabled, so one presentation owns the gauge.
pub struct CastingTimePlugins;
impl PluginGroup for CastingTimePlugins {
    fn build(self) -> PluginGroupBuilder {
        let group = PluginGroupBuilder::start::<Self>()
            .add(PreparationGaugePlugin)
            .add(super::preparation_admission::PreparationAdmissionPlugin)
            .add(super::preparation_lifecycle::PreparationLifecyclePlugin)
            .add(super::item_preparation::LocalItemPreparationPlugin);
        // The motion clock that feeds the gauge exists only off the browser.
        #[cfg(not(target_arch = "wasm32"))]
        let group = group.add(super::preparation_clock::PreparationClockPlugin);
        group
            .add(super::casting_time_pane::CastingTimePanePlugin)
            .add(CastingTimePresentationPlugin)
            .disable::<CastingTimePresentationPlugin>()
    }
}

pub struct CastingTimePresentationPlugin;
impl Plugin for CastingTimePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Art>().add_systems(
            Update,
            (load_art, update_surface)
                .chain()
                .in_set(PreparationGaugeSet::Present)
                .after(CatalogueArtSet)
                .after(OriginalNumericArtSet),
        );
    }
}

#[derive(Resource, Default)]
struct Art {
    source: Option<Arc<DatRoot>>,
    gauge: Option<Vec<PreparedUiQuad>>,
    fill: Option<PreparedUiQuad>,
    percent: Option<PreparedUiQuad>,
}

fn load_art(
    root: Option<Res<UiElementDatRoot>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    images: Option<ResMut<Assets<Image>>>,
    mut art: ResMut<Art>,
) {
    let source = root.as_ref().and_then(|root| root.0.clone());
    let unchanged = match (&art.source, &source) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if !unchanged {
        *art = Art {
            source,
            ..default()
        };
    }
    let (Some(root), Some(mut atlas), Some(mut images)) = (root, atlas, images) else {
        art.gauge = None;
        art.fill = None;
        art.percent = None;
        return;
    };
    if art.gauge.is_none() {
        art.gauge = atlas
            .ensure_prepared_element("menu    windowps", 38, &root, &mut images)
            .filter(|quads| quads.len() == 3);
    }
    if art.fill.is_none() {
        art.fill = atlas
            .ensure_prepared_element("menu    windowps", 97, &root, &mut images)
            .filter(|quads| quads.len() == 1)
            .and_then(|mut quads| quads.pop());
    }
    if art.percent.is_none() {
        art.percent = atlas
            .ensure_prepared_element("font    fontshp", 5, &root, &mut images)
            .filter(|quads| quads.len() == 1)
            .and_then(|mut quads| quads.pop());
    }
}

#[derive(Clone)]
struct Draw {
    rect: Rect,
    quad: ByteSpaceUiQuad,
}

fn draw(
    prepared: &PreparedUiQuad,
    origin: Vec2,
    scale: Vec2,
    tint_argb: u32,
    blend: ByteSpaceUiBlend,
) -> Draw {
    Draw {
        rect: Rect::from_corners(
            origin + prepared.rect.min * scale,
            origin + prepared.rect.max * scale,
        ),
        quad: ByteSpaceUiQuad {
            prepared: prepared.clone(),
            tint_argb,
            blend,
        },
    }
}

fn paint_plan(
    sample: PreparationSample,
    art: &Art,
    catalogue: &CatalogueArt,
    numeric: &OriginalNumericArt,
) -> Option<Vec<Draw>> {
    sample.action?;
    let body = catalogue
        .body(
            CatalogueBody::CastingTime,
            Some(CatalogueBodyStyle::Standard),
            Some(CatalogueBodyProfile::NormalFramed),
        )
        .ok()?;
    let mut draws = body
        .parts()
        .iter()
        .map(|part| {
            draw(
                &part.prepared,
                Vec2::ZERO,
                Vec2::ONE,
                0x8080_8080,
                part.blend,
            )
        })
        .collect::<Vec<_>>();
    let fraction = sample.fraction;
    // The paint call overrides fill blending; preserve its authored material metadata.
    if (f64::from(fraction) * 100.0 + 0.5).trunc() > 0.0 {
        draws.push(draw(
            art.fill.as_ref()?,
            Vec2::new(12.0, 10.0),
            Vec2::new(fraction, 1.0),
            0x8080_8080,
            ByteSpaceUiBlend::Opaque,
        ));
    }
    let gauge = art.gauge.as_ref()?;
    for (index, part) in gauge.iter().enumerate() {
        draws.push(draw(
            part,
            Vec2::new(8.0, 9.0),
            Vec2::ONE,
            if fraction == 0.0 {
                0x3050_5050
            } else {
                0x8080_8080
            },
            if index < 2 {
                ByteSpaceUiBlend::Opaque
            } else {
                ByteSpaceUiBlend::SourceAlphaAdditive
            },
        ));
    }
    for numeral in numeric.emit_unpadded(sample.percent(), Vec2::new(106.0, 7.0), 0x8080_8080)? {
        draws.push(Draw {
            rect: numeral.rect,
            quad: numeral.quad,
        });
    }
    draws.push(draw(
        art.percent.as_ref()?,
        Vec2::new(112.0, 7.0),
        Vec2::ONE,
        0x8080_8080,
        ByteSpaceUiBlend::SourceAlphaOver,
    ));
    Some(draws)
}

#[derive(Component)]
struct Surface {
    scope: u64,
    action: u64,
    catalogue_generation: u64,
    numeric_revision: u64,
    fraction: f32,
}

fn node(rect: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: pt(rect.min.x),
        top: pt(rect.min.y),
        width: pt(rect.width()),
        height: pt(rect.height()),
        ..default()
    }
}

fn update_surface(
    mut commands: Commands,
    gauge: Option<Res<PreparationGauge>>,
    scope: Option<Res<PreparationScope>>,
    ui: Option<Res<UiElementDatRoot>>,
    item: Option<Res<ItemDatRoot>>,
    catalogue: Option<Res<CatalogueArt>>,
    numeric: Option<Res<OriginalNumericArt>>,
    available: Option<Res<ByteSpaceUiAvailable>>,
    images: Option<Res<Assets<Image>>>,
    art: Res<Art>,
    surfaces: Query<(Entity, &Surface)>,
) {
    let ready = (|| {
        let scope = scope.as_ref()?.0?;
        let sample = gauge.as_ref()?.sample();
        let action = sample.action?;
        let ui = ui.as_ref()?;
        let catalogue = catalogue.as_ref()?;
        let numeric = numeric.as_ref()?;
        let available = available.as_ref()?;
        if !(available.core_2d || available.core_3d)
            || !catalogue.matches_sources(item.as_ref()?, ui)
            || !numeric.matches_source(ui)
        {
            return None;
        }
        let draws = paint_plan(sample, &art, catalogue, numeric)?;
        let images = images.as_ref()?;
        if draws
            .iter()
            .any(|draw| !images.contains(draw.quad.prepared.image.id()))
        {
            return None;
        }
        Some((
            Surface {
                scope,
                action,
                catalogue_generation: catalogue.generation(),
                numeric_revision: numeric.revision(),
                fraction: sample.fraction,
            },
            draws,
        ))
    })();
    let Some((next, draws)) = ready else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    if let Ok((_, old)) = surfaces.single() {
        if old.scope == next.scope
            && old.action == next.action
            && old.catalogue_generation == next.catalogue_generation
            && old.numeric_revision == next.numeric_revision
            && old.fraction == next.fraction
        {
            return;
        }
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            next,
            node(Rect::new(16.0, 47.0, 144.0, 71.0)),
            Pickable::IGNORE,
        ))
        .with_children(|parent| {
            for draw in draws {
                if draw.rect.width() <= 0.0 || draw.rect.height() <= 0.0 {
                    continue;
                }
                parent.spawn((
                    node(draw.rect),
                    draw.quad,
                    ByteSpaceUiAlphaTest::GreaterZeroRoundedByte,
                    Pickable::IGNORE,
                ));
            }
        });
}

#[cfg(test)]
mod tests;
