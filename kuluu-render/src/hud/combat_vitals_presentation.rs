//! Passive combat-vitals painting consumes admitted pulse state and source-qualified original UI art.

use std::sync::Arc;

use bevy::picking::Pickable;
use bevy::prelude::*;
use bevy::ui::LayoutConfig;
use ffxi_dat::DatRoot;

use super::combat_vitals::{CombatVitals, CombatVitalsFrame};
use super::combat_vitals_driver::{CombatVitalsPulseDriverSet, CombatVitalsPulseFrame};
use super::{chrome, style};
use crate::byte_space_ui::{ByteSpaceUiAvailable, ByteSpaceUiBlend, ByteSpaceUiQuad};
use crate::combat_vitals_panel_gate::{CombatVitalsPanelGateAvailable, CombatVitalsPanelRequest};
use crate::original_numeric_art::{NumericArtDraw, OriginalNumericArt, OriginalNumericArtSet};
use crate::ui_element_atlas::{
    PreparedUiQuad, UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot, UiElementQuad,
};

pub struct CombatVitalsPresentationPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CombatVitalsPresentationSet;

impl Plugin for CombatVitalsPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Art>()
            .init_resource::<SurfaceSerial>()
            .add_systems(
                Update,
                (load_art, update_surface)
                    .chain()
                    .in_set(CombatVitalsPresentationSet)
                    .after(CombatVitalsPulseDriverSet)
                    .after(OriginalNumericArtSet)
                    .before(chrome::apply_panel_chrome),
            )
            .add_systems(
                Update,
                passive_descendants.after(chrome::apply_panel_chrome),
            );
    }
}

#[derive(Resource, Default)]
struct Art {
    source: Option<Arc<DatRoot>>,
    epoch: u64,
    gauge: Option<PreparedUiQuad>,
    labels: Option<Vec<UiElementQuad>>,
}

impl Art {
    fn sync_source(&mut self, source: Option<&Arc<DatRoot>>) {
        let unchanged = match (self.source.as_ref(), source) {
            (None, None) => true,
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            _ => false,
        };
        if !unchanged {
            self.source = source.cloned();
            self.gauge = None;
            self.labels = None;
            self.epoch = self
                .epoch
                .checked_add(1)
                .expect("combat art epoch exhausted");
        }
    }
}

fn drawable_gauge(quad: &PreparedUiQuad) -> bool {
    quad.rect.min.is_finite()
        && quad.rect.max.is_finite()
        && quad.rect.size().cmpgt(Vec2::ZERO).all()
        && quad.rotation == Rot2::IDENTITY
        && quad.uvs.iter().all(|uv| uv.is_finite())
}

fn load_art(
    root: Option<Res<UiElementDatRoot>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    images: Option<ResMut<Assets<Image>>>,
    mut art: ResMut<Art>,
) {
    art.sync_source(root.as_ref().and_then(|root| root.0.as_ref()));
    let (Some(root), Some(mut atlas), Some(mut images)) = (root, atlas, images) else {
        art.gauge = None;
        art.labels = None;
        return;
    };
    if art
        .gauge
        .as_ref()
        .is_some_and(|quad| !images.contains(quad.image.id()))
    {
        art.gauge = None;
    }
    if art.gauge.is_none() {
        art.gauge = atlas
            .ensure_prepared_element("menu    windowps", 97, &root, &mut images)
            .filter(|quads| quads.len() == 1)
            .and_then(|mut quads| quads.pop())
            .filter(|quad| drawable_gauge(quad) && images.contains(quad.image.id()));
    }
    if art.labels.is_none() {
        art.labels = atlas
            .ensure_element("menu    framesus", 8, &root, &mut images)
            .filter(|quads| !quads.is_empty());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SurfaceKey {
    self_id: u32,
    zone_generation: u64,
    art_epoch: u64,
    numeric_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaintKey {
    hp: super::combat_vitals::CombatResource,
    mp: super::combat_vitals::CombatResource,
    tp: super::combat_vitals::CombatTp,
    alpha: u8,
    labels: bool,
}

#[derive(Component)]
struct Surface {
    key: SurfaceKey,
    paint: PaintKey,
    content: Entity,
    instance: u64,
}

#[derive(Resource, Default)]
struct SurfaceSerial(u64);

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Hp,
    Mp,
    Labels,
    HpNumber,
    MpNumber,
    TpNumber,
    TpBase,
    TpOverlay,
}

#[derive(Clone)]
enum Draw {
    Byte {
        role: Role,
        rect: Rect,
        quad: ByteSpaceUiQuad,
    },
    Ordinary(UiElementQuad),
}

fn paint_plan(
    frame: CombatVitals,
    alpha: u8,
    gauge: &PreparedUiQuad,
    labels: &[UiElementQuad],
    mut numerals: impl FnMut(u32, Vec2) -> Option<Vec<NumericArtDraw>>,
) -> Option<Vec<Draw>> {
    let mut draws = Vec::new();
    let mut fill = |role, y, fraction, tint_argb, blend| {
        let origin = Vec2::new(25.0, y);
        let scale = Vec2::new(fraction, 1.0);
        let rect = Rect::from_corners(
            origin + gauge.rect.min * scale,
            origin + gauge.rect.max * scale,
        );
        if rect.size().cmpgt(Vec2::ZERO).all() {
            draws.push(Draw::Byte {
                role,
                rect,
                quad: ByteSpaceUiQuad {
                    prepared: gauge.clone(),
                    tint_argb,
                    blend,
                },
            });
        }
    };
    fill(
        Role::Hp,
        8.0,
        frame.hp.fraction(),
        0x8080_8080,
        ByteSpaceUiBlend::Opaque,
    );
    fill(
        Role::Mp,
        18.0,
        frame.mp.fraction(),
        0x8080_e080,
        ByteSpaceUiBlend::Opaque,
    );
    for label in labels {
        let mut label = label.clone();
        label.rect.min += Vec2::new(4.0, 8.0);
        label.rect.max += Vec2::new(4.0, 8.0);
        draws.push(Draw::Ordinary(label));
    }
    for (role, value, top) in [
        (Role::HpNumber, frame.hp.current, 7.0),
        (Role::MpNumber, frame.mp.current, 17.0),
        (Role::TpNumber, u32::from(frame.tp.value()), 27.0),
    ] {
        for number in numerals(value, Vec2::new(123.0, top))? {
            draws.push(Draw::Byte {
                role,
                rect: number.rect,
                quad: number.quad,
            });
        }
    }
    for (index, layer) in frame.tp.layers(alpha).into_iter().enumerate() {
        let scale = Vec2::new(layer.fraction(), 1.0);
        let origin = Vec2::new(25.0, 28.0);
        let rect = Rect::from_corners(
            origin + gauge.rect.min * scale,
            origin + gauge.rect.max * scale,
        );
        if rect.size().cmpgt(Vec2::ZERO).all() {
            draws.push(Draw::Byte {
                role: if index == 0 {
                    Role::TpBase
                } else {
                    Role::TpOverlay
                },
                rect,
                quad: ByteSpaceUiQuad {
                    prepared: gauge.clone(),
                    tint_argb: layer.modulation_argb,
                    blend: ByteSpaceUiBlend::SourceAlphaAdditive,
                },
            });
        }
    }
    Some(draws)
}

fn absolute(rect: Rect) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(rect.min.x),
        top: Val::Px(rect.min.y),
        width: Val::Px(rect.width()),
        height: Val::Px(rect.height()),
        padding: UiRect::ZERO,
        ..default()
    }
}

fn fractional() -> LayoutConfig {
    LayoutConfig {
        use_rounding: false,
    }
}

fn spawn_content(
    commands: &mut Commands,
    root: Entity,
    draws: Vec<Draw>,
    additive: &mut Option<ResMut<Assets<UiAdditiveMaterial>>>,
) -> (Entity, Vec<Entity>) {
    // Absolute children start inside the shared frame's one-pixel border; compensate only this content plane.
    let content = commands
        .spawn((
            absolute(Rect::new(-1.0, -1.0, 127.0, 43.0)),
            fractional(),
            Pickable::IGNORE,
            Visibility::Inherited,
            ChildOf(root),
        ))
        .id();
    let mut required = Vec::new();
    for draw in draws {
        match draw {
            Draw::Byte { role, rect, quad } => {
                let entity = commands
                    .spawn((
                        absolute(rect),
                        fractional(),
                        Pickable::IGNORE,
                        Visibility::Inherited,
                        role,
                        quad,
                        ChildOf(content),
                    ))
                    .id();
                required.push(entity);
            }
            Draw::Ordinary(quad) => {
                let mut entity = commands.spawn((
                    absolute(quad.rect),
                    fractional(),
                    Pickable::IGNORE,
                    Visibility::Inherited,
                    Role::Labels,
                    quad.transform(),
                    ChildOf(content),
                ));
                if quad.additive {
                    if let Some(materials) = additive.as_deref_mut() {
                        entity.insert(MaterialNode(
                            materials.add(UiAdditiveMaterial::for_quad(&quad)),
                        ));
                    }
                } else {
                    entity.insert(ImageNode {
                        color: quad.color,
                        image_mode: bevy::ui::widget::NodeImageMode::Stretch,
                        ..ImageNode::new(quad.image)
                    });
                }
            }
        }
    }
    (content, required)
}

#[allow(clippy::too_many_arguments)]
fn update_surface(
    mut commands: Commands,
    frame: Option<Res<CombatVitalsFrame>>,
    pulse: Option<Res<CombatVitalsPulseFrame>>,
    root: Option<Res<UiElementDatRoot>>,
    art: Res<Art>,
    numeric: Option<Res<OriginalNumericArt>>,
    available: Option<Res<ByteSpaceUiAvailable>>,
    gate: Option<Res<CombatVitalsPanelGateAvailable>>,
    images: Option<Res<Assets<Image>>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    mut serial: ResMut<SurfaceSerial>,
    mut surfaces: Query<(Entity, &mut Surface)>,
    mut quads: Query<(Entity, &Role, &ChildOf, &mut ByteSpaceUiQuad)>,
) {
    let ready = (|| {
        let frame = frame.as_ref()?.0?;
        let pulse = pulse.as_ref()?;
        let root = root.as_ref()?;
        let source = root.0.as_ref()?;
        let numeric = numeric.as_ref()?;
        let available = available.as_ref()?;
        gate.as_ref()?;
        let images = images.as_ref()?;
        if !(available.core_2d || available.core_3d)
            || !numeric.is_ready()
            || !numeric.matches_source(root)
            || !art
                .source
                .as_ref()
                .is_some_and(|previous| Arc::ptr_eq(previous, source))
        {
            return None;
        }
        let gauge = art
            .gauge
            .as_ref()
            .filter(|quad| images.contains(quad.image.id()))?;
        let labels = art
            .labels
            .as_deref()
            .filter(|labels| {
                labels.iter().all(|quad| {
                    images.contains(quad.image.id()) && (!quad.additive || additive.is_some())
                })
            })
            .unwrap_or(&[]);
        let key = SurfaceKey {
            self_id: frame.self_id,
            zone_generation: frame.zone_generation,
            art_epoch: art.epoch,
            numeric_revision: numeric.revision(),
        };
        let paint = PaintKey {
            hp: frame.hp,
            mp: frame.mp,
            tp: frame.tp,
            alpha: pulse.alpha,
            labels: !labels.is_empty(),
        };
        let draws = paint_plan(frame, pulse.alpha, gauge, labels, |value, anchor| {
            numeric.emit(value, anchor)
        })?;
        Some((key, paint, draws))
    })();
    let Some((key, paint, draws)) = ready else {
        for (entity, _) in &mut surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    reconcile_surface(
        &mut commands,
        &mut surfaces,
        &mut serial,
        key,
        paint,
        draws,
        &mut additive,
        &mut quads,
    );
}

#[allow(clippy::too_many_arguments)]
fn reconcile_surface(
    commands: &mut Commands,
    surfaces: &mut Query<(Entity, &mut Surface)>,
    serial: &mut SurfaceSerial,
    key: SurfaceKey,
    paint: PaintKey,
    draws: Vec<Draw>,
    additive: &mut Option<ResMut<Assets<UiAdditiveMaterial>>>,
    quads: &mut Query<(Entity, &Role, &ChildOf, &mut ByteSpaceUiQuad)>,
) {
    let mut existing = None;
    for (entity, surface) in surfaces.iter_mut() {
        if existing.is_none() && surface.key == key {
            existing = Some(entity);
        } else {
            commands.entity(entity).despawn();
        }
    }
    let entity = if let Some(entity) = existing {
        if surfaces
            .get(entity)
            .is_ok_and(|(_, surface)| surface.paint == paint)
        {
            return;
        }
        let (_, surface) = surfaces.get(entity).unwrap();
        let alpha_only = PaintKey {
            alpha: paint.alpha,
            ..surface.paint
        } == paint;
        if alpha_only {
            let content = surface.content;
            let next_tint = draws.iter().find_map(|draw| match draw {
                Draw::Byte {
                    role: Role::TpBase,
                    quad,
                    ..
                } => Some(quad.tint_argb),
                _ => None,
            });
            let bases: Vec<_> = quads
                .iter()
                .filter_map(|(entity, role, parent, _)| {
                    (*role == Role::TpBase && parent.parent() == content).then_some(entity)
                })
                .collect();
            // Pulse-only changes preserve glyphs, tracks and the gate's required entity membership.
            let updated = match (next_tint, bases.as_slice()) {
                (None, []) => true,
                (Some(tint), [base]) => {
                    let (_, _, _, mut quad) = quads.get_mut(*base).unwrap();
                    if quad.tint_argb != tint {
                        quad.tint_argb = tint;
                    }
                    true
                }
                _ => false,
            };
            if updated {
                surfaces.get_mut(entity).unwrap().1.paint = paint;
                return;
            }
        }
        let (_, surface) = surfaces.get(entity).unwrap();
        commands.entity(surface.content).despawn();
        entity
    } else {
        serial.0 = serial
            .0
            .checked_add(1)
            .expect("combat surface instance exhausted");
        let (mut node, fill, border) = style::window_frame();
        node.position_type = PositionType::Absolute;
        node.left = Val::Px(16.0);
        node.top = Val::Px(48.0);
        node.width = Val::Px(128.0);
        node.height = Val::Px(44.0);
        node.padding = UiRect::ZERO;
        commands
            .spawn((
                crate::components::InGameEntity,
                node,
                fractional(),
                fill,
                border,
                chrome::PanelChrome::PLAIN,
                Pickable::IGNORE,
                GlobalZIndex(style::WINDOW_Z),
            ))
            .id()
    };
    let instance = existing
        .map(|entity| surfaces.get(entity).unwrap().1.instance)
        .unwrap_or(serial.0);
    let (content, required_quads) = spawn_content(commands, entity, draws, additive);
    commands.entity(entity).insert((
        Surface {
            key,
            paint,
            content,
            instance,
        },
        CombatVitalsPanelRequest {
            instance,
            source_revision: key.art_epoch,
            required_quads,
        },
    ));
}

fn passive_descendants(
    mut commands: Commands,
    roots: Query<Entity, With<Surface>>,
    children: Query<&Children>,
    properties: Query<(
        Option<&Pickable>,
        Option<&Visibility>,
        Option<&LayoutConfig>,
    )>,
) {
    for root in &roots {
        let mut pending = children
            .get(root)
            .map(|children| children.to_vec())
            .unwrap_or_default();
        while let Some(entity) = pending.pop() {
            let passive = properties
                .get(entity)
                .is_ok_and(|(pickable, visibility, layout)| {
                    pickable == Some(&Pickable::IGNORE)
                        && visibility == Some(&Visibility::Inherited)
                        && layout.is_some_and(|layout| !layout.use_rounding)
                });
            if !passive {
                commands.entity(entity).insert((
                    Pickable::IGNORE,
                    Visibility::Inherited,
                    fractional(),
                ));
            }
            if let Ok(children) = children.get(entity) {
                pending.extend(children.iter());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::combat_vitals::{CombatResource, CombatTp};
    use crate::original_numeric_art::{numeric_placements, NUMERIC_TINT};
    use crate::ui_element_atlas::PreparedUiMaterial;
    use ffxi_dat::ui_element::BlendFactor;

    fn gauge() -> PreparedUiQuad {
        PreparedUiQuad {
            image: Handle::default(),
            rect: Rect::new(0.0, 0.0, 64.0, 6.0),
            rotation: Rot2::IDENTITY,
            uvs: [
                Vec2::new(0.0, 1.0 / 64.0),
                Vec2::new(1.0, 1.0 / 64.0),
                Vec2::new(0.0, 7.0 / 64.0),
                Vec2::new(1.0, 7.0 / 64.0),
            ],
            loaded_colors: [
                [97, 33, 33, 169],
                [97, 33, 33, 169],
                [97, 25, 25, 145],
                [97, 25, 25, 145],
            ],
            material: Some(PreparedUiMaterial {
                alpha_blend_enabled: true,
                source_blend_factor: BlendFactor::Texture,
                dest_blend_factor: BlendFactor::Zero,
                blend_operation: BlendFactor::Frame,
            }),
        }
    }

    fn frame(tp: u32) -> CombatVitals {
        CombatVitals {
            self_id: 7,
            zone_generation: 3,
            target_id: 99,
            hp: CombatResource {
                current: 30,
                percentage: 100,
            },
            mp: CombatResource {
                current: 12,
                percentage: 46,
            },
            tp: CombatTp::new(tp),
        }
    }

    fn numbers(value: u32, anchor: Vec2) -> Option<Vec<NumericArtDraw>> {
        Some(
            numeric_placements(value)
                .into_iter()
                .map(|placement| {
                    let space = placement.element == 0;
                    let mut prepared = gauge();
                    prepared.rect = Rect::from_corners(
                        Vec2::ZERO,
                        if space {
                            Vec2::new(4.0, 8.0)
                        } else {
                            Vec2::new(9.0, 11.0)
                        },
                    );
                    let origin = anchor + placement.offset;
                    NumericArtDraw {
                        element: placement.element,
                        rect: Rect::from_corners(origin, origin + prepared.rect.size()),
                        quad: ByteSpaceUiQuad {
                            prepared,
                            tint_argb: NUMERIC_TINT,
                            blend: if space {
                                ByteSpaceUiBlend::SourceAlphaAdditive
                            } else {
                                ByteSpaceUiBlend::SourceAlphaOver
                            },
                        },
                    }
                })
                .collect(),
        )
    }

    fn labels() -> Vec<UiElementQuad> {
        vec![UiElementQuad {
            image: Handle::default(),
            rect: Rect::new(0.0, 0.0, 4.0, 8.0),
            color: Color::WHITE,
            additive: false,
            rotation: Rot2::IDENTITY,
        }]
    }

    fn key() -> SurfaceKey {
        SurfaceKey {
            self_id: 7,
            zone_generation: 3,
            art_epoch: 1,
            numeric_revision: 1,
        }
    }

    fn paint(frame: CombatVitals) -> PaintKey {
        PaintKey {
            hp: frame.hp,
            mp: frame.mp,
            tp: frame.tp,
            alpha: 128,
            labels: false,
        }
    }

    #[test]
    fn painter_order_geometry_uvs_and_zero_values_follow_the_original_contract() {
        let gauge = gauge();
        let draws = paint_plan(frame(134), 31, &gauge, &labels(), numbers).unwrap();
        let roles: Vec<_> = draws
            .iter()
            .map(|draw| match draw {
                Draw::Byte { role, .. } => *role,
                Draw::Ordinary(_) => Role::Labels,
            })
            .collect();
        assert_eq!(
            roles,
            [
                vec![Role::Hp, Role::Mp, Role::Labels],
                vec![Role::HpNumber; 4],
                vec![Role::MpNumber; 4],
                vec![Role::TpNumber; 4],
                vec![Role::TpBase]
            ]
            .concat()
        );
        let Draw::Byte { rect: hp, quad, .. } = &draws[0] else {
            unreachable!()
        };
        assert_eq!(*hp, Rect::new(25.0, 8.0, 89.0, 14.0));
        assert_eq!(quad.blend, ByteSpaceUiBlend::Opaque);
        assert_eq!(quad.tint_argb, 0x8080_8080);
        let Draw::Byte { rect: mp, quad, .. } = &draws[1] else {
            unreachable!()
        };
        assert!((mp.width() - 29.44).abs() < 0.00001);
        assert_eq!(mp.min, Vec2::new(25.0, 18.0));
        assert_eq!(quad.tint_argb, 0x8080_e080);
        assert_eq!(quad.prepared.uvs, gauge.uvs);
        let Draw::Ordinary(label) = &draws[2] else {
            unreachable!()
        };
        assert_eq!(label.rect.min, Vec2::new(4.0, 8.0));
        let Draw::Byte { rect: units, .. } = &draws[3] else {
            unreachable!()
        };
        assert_eq!(units.min, Vec2::new(115.0, 7.0));
        let Draw::Byte { rect: tp, quad, .. } = draws.last().unwrap() else {
            unreachable!()
        };
        assert!((tp.width() - 8.576).abs() < 0.00001);
        assert_eq!(tp.min, Vec2::new(25.0, 28.0));
        assert_eq!(quad.prepared.uvs, gauge.uvs);
        assert_eq!(quad.tint_argb, 0x8000_60b0);
        assert_eq!(quad.blend, ByteSpaceUiBlend::SourceAlphaAdditive);
        let mut zero = frame(0);
        zero.hp = CombatResource {
            current: 0,
            percentage: 0,
        };
        zero.mp = zero.hp;
        let draws = paint_plan(zero, 227, &gauge, &[], numbers).unwrap();
        assert_eq!(draws.len(), 12);
        assert!(draws.iter().all(|draw| matches!(
            draw,
            Draw::Byte {
                role: Role::HpNumber | Role::MpNumber | Role::TpNumber,
                ..
            }
        )));
        assert!(paint_plan(frame(0), 128, &gauge, &[], |_, _| None).is_none());
    }

    #[test]
    fn tp_base_precedes_overlay_with_exact_layer_tint_and_unrounded_fraction() {
        let draws = paint_plan(frame(1999), 227, &gauge(), &[], numbers).unwrap();
        let last = &draws[draws.len() - 2..];
        for (draw, role, tint, width) in [
            (&last[0], Role::TpBase, 0xe300_60b0, 64.0),
            (&last[1], Role::TpOverlay, 0x8000_b060, 63.872),
        ] {
            let Draw::Byte {
                role: actual,
                rect,
                quad,
            } = draw
            else {
                unreachable!()
            };
            assert_eq!(*actual, role);
            assert_eq!(quad.tint_argb, tint);
            assert!((rect.width() - width).abs() < 0.00001);
        }
    }

    #[derive(Resource)]
    struct Fixture(Option<(SurfaceKey, PaintKey, Vec<Draw>)>);

    fn fixture_present(
        mut commands: Commands,
        fixture: Res<Fixture>,
        mut serial: ResMut<SurfaceSerial>,
        mut surfaces: Query<(Entity, &mut Surface)>,
        mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
        mut quads: Query<(Entity, &Role, &ChildOf, &mut ByteSpaceUiQuad)>,
    ) {
        if let Some((key, paint, draws)) = &fixture.0 {
            reconcile_surface(
                &mut commands,
                &mut surfaces,
                &mut serial,
                *key,
                *paint,
                draws.clone(),
                &mut additive,
                &mut quads,
            );
        } else {
            for (entity, _) in &mut surfaces {
                commands.entity(entity).despawn();
            }
        }
    }

    fn fixture() -> App {
        let mut app = App::new();
        app.init_resource::<SurfaceSerial>()
            .insert_resource(Fixture(Some((
                key(),
                paint(frame(0)),
                paint_plan(frame(0), 128, &gauge(), &[], numbers).unwrap(),
            ))))
            .add_systems(Update, (fixture_present, passive_descendants).chain());
        app
    }

    fn root(app: &mut App) -> Entity {
        let mut query = app.world_mut().query_filtered::<Entity, With<Surface>>();
        query.single(app.world()).unwrap()
    }

    #[test]
    fn headless_surface_keeps_root_on_values_and_target_changes_and_rebuilds_source_identity() {
        let mut app = fixture();
        app.update();
        let first = root(&mut app);
        let node = app.world().get::<Node>(first).unwrap();
        assert_eq!(
            (node.left, node.top, node.width, node.height),
            (Val::Px(16.0), Val::Px(48.0), Val::Px(128.0), Val::Px(44.0))
        );
        assert_eq!(node.padding, UiRect::ZERO);
        assert_eq!(
            app.world().get::<Visibility>(first),
            Some(&Visibility::Hidden)
        );
        let surface = app.world().get::<Surface>(first).unwrap();
        let content = surface.content;
        assert_eq!(
            app.world().get::<Node>(content).unwrap().left,
            Val::Px(-1.0)
        );
        let request = app.world().get::<CombatVitalsPanelRequest>(first).unwrap();
        assert_eq!(request.required_quads.len(), 14);
        for entity in &request.required_quads {
            assert!(app.world().get::<ByteSpaceUiQuad>(*entity).is_some());
            assert_eq!(
                app.world().get::<Visibility>(*entity),
                Some(&Visibility::Inherited)
            );
            assert!(
                !app.world()
                    .get::<LayoutConfig>(*entity)
                    .unwrap()
                    .use_rounding
            );
            assert_eq!(
                app.world().get::<Pickable>(*entity),
                Some(&Pickable::IGNORE)
            );
        }
        let mut target_only = frame(0);
        target_only.target_id = 101;
        app.world_mut().resource_mut::<Fixture>().0 = Some((
            key(),
            paint(target_only),
            paint_plan(target_only, 128, &gauge(), &[], numbers).unwrap(),
        ));
        app.update();
        assert_eq!(root(&mut app), first);
        assert_eq!(app.world().get::<Surface>(first).unwrap().content, content);
        let mut changed = frame(390);
        changed.target_id = 101;
        changed.hp.current = 25;
        app.world_mut().resource_mut::<Fixture>().0 = Some((
            key(),
            paint(changed),
            paint_plan(changed, 128, &gauge(), &[], numbers).unwrap(),
        ));
        app.update();
        assert_eq!(root(&mut app), first);
        assert!(app.world().get_entity(content).is_err());
        let mut key = key();
        key.numeric_revision += 1;
        app.world_mut()
            .resource_mut::<Fixture>()
            .0
            .as_mut()
            .unwrap()
            .0 = key;
        app.update();
        let replacement = root(&mut app);
        assert_ne!(replacement, first);
        assert!(app.world().get_entity(first).is_err());
        app.world_mut().resource_mut::<Fixture>().0 = None;
        app.update();
        assert!(app.world().get_entity(replacement).is_err());
    }

    #[test]
    fn pulse_only_updates_keep_every_entity_and_requirement_while_only_base_tint_changes() {
        for tp in [0, 1999] {
            let mut app = fixture();
            let frame = frame(tp);
            let mut initial = paint(frame);
            initial.labels = true;
            app.world_mut().resource_mut::<Fixture>().0 = Some((
                key(),
                initial,
                paint_plan(frame, initial.alpha, &gauge(), &labels(), numbers).unwrap(),
            ));
            app.update();
            let owner = root(&mut app);
            let foreign_content = app.world_mut().spawn(Node::default()).id();
            let foreign_base = app
                .world_mut()
                .spawn((
                    Role::TpBase,
                    ChildOf(foreign_content),
                    ByteSpaceUiQuad {
                        prepared: gauge(),
                        tint_argb: 0x1280_8080,
                        blend: ByteSpaceUiBlend::SourceAlphaAdditive,
                    },
                ))
                .id();
            let surface = app.world().get::<Surface>(owner).unwrap();
            let content = surface.content;
            let instance = surface.instance;
            let children = app.world().get::<Children>(content).unwrap().to_vec();
            let request = app
                .world()
                .get::<CombatVitalsPanelRequest>(owner)
                .unwrap()
                .clone();
            let before: Vec<_> = children
                .iter()
                .map(|entity| {
                    (
                        *entity,
                        *app.world().get::<Role>(*entity).unwrap(),
                        app.world().get::<ByteSpaceUiQuad>(*entity).map(|quad| {
                            (
                                quad.tint_argb,
                                quad.prepared.image.clone(),
                                quad.prepared.uvs,
                            )
                        }),
                        app.world().get::<Node>(*entity).unwrap().clone(),
                    )
                })
                .collect();
            let mut next = initial;
            next.alpha = 31;
            app.world_mut().resource_mut::<Fixture>().0 = Some((
                key(),
                next,
                paint_plan(frame, next.alpha, &gauge(), &labels(), numbers).unwrap(),
            ));
            app.update();
            assert_eq!(root(&mut app), owner);
            let surface = app.world().get::<Surface>(owner).unwrap();
            assert_eq!(surface.content, content);
            assert_eq!(surface.instance, instance);
            assert_eq!(surface.paint, next);
            assert_eq!(
                app.world().get::<Children>(content).unwrap().to_vec(),
                children
            );
            let after_request = app.world().get::<CombatVitalsPanelRequest>(owner).unwrap();
            assert_eq!(after_request.instance, request.instance);
            assert_eq!(after_request.source_revision, request.source_revision);
            assert_eq!(after_request.required_quads, request.required_quads);
            let mut base_count = 0;
            for (entity, role, previous, node) in before {
                assert_eq!(app.world().get::<Node>(entity).unwrap(), &node);
                if let Some((tint, image, uvs)) = previous {
                    let quad = app.world().get::<ByteSpaceUiQuad>(entity).unwrap();
                    assert_eq!(quad.prepared.image, image);
                    assert_eq!(quad.prepared.uvs, uvs);
                    if role == Role::TpBase {
                        base_count += 1;
                        assert_eq!(tint, 0x8000_60b0);
                        assert_eq!(quad.tint_argb, 0x1f00_60b0);
                    } else {
                        assert_eq!(quad.tint_argb, tint);
                        if role == Role::TpOverlay {
                            assert_eq!(quad.tint_argb, 0x8000_b060);
                        }
                    }
                }
            }
            assert_eq!(base_count, usize::from(tp != 0));
            assert_eq!(
                app.world()
                    .get::<ByteSpaceUiQuad>(foreign_base)
                    .unwrap()
                    .tint_argb,
                0x1280_8080
            );
            app.update();
            assert_eq!(app.world().get::<Surface>(owner).unwrap().content, content);
        }
    }

    #[test]
    fn missing_mandatory_providers_remove_an_existing_surface_and_omission_creates_nothing() {
        let mut omitted = App::new();
        omitted.insert_resource(CombatVitalsFrame(Some(frame(0))));
        omitted.update();
        assert_eq!(
            omitted
                .world_mut()
                .query_filtered::<Entity, With<Surface>>()
                .iter(omitted.world())
                .count(),
            0
        );
        let mut app = fixture();
        app.update();
        let existing = root(&mut app);
        app.world_mut().init_resource::<Art>();
        // A separate schedule exercises the production provider guard without the synthetic painter.
        app.init_schedule(FixedUpdate);
        app.add_systems(FixedUpdate, (load_art, update_surface).chain());
        app.world_mut().run_schedule(FixedUpdate);
        assert!(app.world().get_entity(existing).is_err());
    }

    #[test]
    fn replacing_the_same_path_source_invalidates_gauge_and_optional_labels_atomically() {
        let path = std::env::temp_dir().join(format!(
            "kuluu-combat-art-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
        let source = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        let replacement = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        let mut art = Art::default();
        art.sync_source(Some(&source));
        art.gauge = Some(gauge());
        art.labels = Some(labels());
        let epoch = art.epoch;
        art.sync_source(Some(&source));
        assert!(art.gauge.is_some() && art.labels.is_some());
        assert_eq!(art.epoch, epoch);
        art.sync_source(Some(&replacement));
        assert!(art.gauge.is_none() && art.labels.is_none());
        assert_eq!(art.epoch, epoch + 1);
        art.gauge = Some(gauge());
        art.labels = Some(labels());
        art.sync_source(None);
        assert!(art.gauge.is_none() && art.labels.is_none());
        assert_eq!(art.epoch, epoch + 2);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn source_epoch_invalidates_art_and_passive_scoping_preserves_gate_visibility() {
        let mut app = fixture();
        app.update();
        let root = root(&mut app);
        let content = app.world().get::<Surface>(root).unwrap().content;
        let foreign = app
            .world_mut()
            .spawn((Node::default(), Visibility::Visible))
            .id();
        let child = app
            .world_mut()
            .spawn((Node::default(), Visibility::Visible, ChildOf(content)))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(root),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<Visibility>(child),
            Some(&Visibility::Inherited)
        );
        assert_eq!(
            app.world().get::<Visibility>(foreign),
            Some(&Visibility::Visible)
        );
        let art = Art {
            gauge: Some(gauge()),
            labels: Some(labels()),
            epoch: 2,
            ..Default::default()
        };
        // Missing providers clear cached art even when no source change has occurred.
        app.insert_resource(art).add_systems(FixedUpdate, load_art);
        app.world_mut().run_schedule(FixedUpdate);
        assert!(app.world().resource::<Art>().gauge.is_none());
        assert!(app.world().resource::<Art>().labels.is_none());
    }

    #[derive(Resource)]
    struct LateSourceReplacement(Option<Arc<DatRoot>>);

    fn replace_source_after_numeric_preparation(
        mut replacement: ResMut<LateSourceReplacement>,
        mut root: ResMut<UiElementDatRoot>,
    ) {
        if let Some(source) = replacement.0.take() {
            root.0 = Some(source);
        }
    }

    #[test]
    #[ignore = "Requires explicit FFXI_DAT_PATH to the original observed UI assets"]
    fn original_assets_build_complete_ordered_candidate_and_reject_a_source_race() {
        let path = std::env::var_os("FFXI_DAT_PATH").expect("original UI asset path required");
        let source = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        let mut app = App::new();
        app.add_plugins((
            crate::original_numeric_art::OriginalNumericArtPlugin,
            CombatVitalsPresentationPlugin,
        ))
        .insert_resource(UiElementDatRoot(Some(source)))
        .init_resource::<UiElementAtlas>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<UiAdditiveMaterial>>()
        .insert_resource(CombatVitalsFrame(Some(frame(134))))
        .insert_resource(CombatVitalsPulseFrame::default());
        // These markers qualify only a headless candidate. The render-world gate retains actual GPU readiness ownership.
        app.insert_resource(ByteSpaceUiAvailable {
            core_2d: true,
            core_3d: true,
        })
        .insert_resource(CombatVitalsPanelGateAvailable);
        app.update();
        let first = root(&mut app);
        let request = app.world().get::<CombatVitalsPanelRequest>(first).unwrap();
        assert_eq!(request.required_quads.len(), 15);
        let art = app.world().resource::<Art>();
        assert_eq!(
            art.gauge.as_ref().unwrap().rect.size(),
            Vec2::new(64.0, 6.0)
        );
        assert_eq!(art.labels.as_ref().unwrap().len(), 15);
        let content = app.world().get::<Surface>(first).unwrap().content;
        let roles: Vec<_> = app
            .world()
            .get::<Children>(content)
            .unwrap()
            .iter()
            .map(|entity| *app.world().get::<Role>(entity).unwrap())
            .collect();
        assert_eq!(
            roles,
            [
                vec![Role::Hp, Role::Mp],
                vec![Role::Labels; 15],
                vec![Role::HpNumber; 4],
                vec![Role::MpNumber; 4],
                vec![Role::TpNumber; 4],
                vec![Role::TpBase]
            ]
            .concat()
        );
        assert_eq!(
            app.world().get::<Visibility>(first),
            Some(&Visibility::Hidden)
        );
        let replacement = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
        app.insert_resource(LateSourceReplacement(Some(replacement)))
            .add_systems(
                Update,
                replace_source_after_numeric_preparation
                    .after(OriginalNumericArtSet)
                    .before(CombatVitalsPresentationSet),
            );
        app.update();
        assert!(app.world().get_entity(first).is_err());
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<Surface>>()
                .iter(app.world())
                .count(),
            0
        );
        app.update();
        let coherent = root(&mut app);
        assert_ne!(coherent, first);
        app.world_mut()
            .remove_resource::<CombatVitalsPanelGateAvailable>();
        app.update();
        assert!(app.world().get_entity(coherent).is_err());
        app.insert_resource(CombatVitalsPanelGateAvailable);
        app.update();
        let restored = root(&mut app);
        app.world_mut().resource_mut::<CombatVitalsFrame>().0 = None;
        app.update();
        assert!(app.world().get_entity(restored).is_err());
    }
}
