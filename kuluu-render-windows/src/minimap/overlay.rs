use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use bevy::ui::UiTransform;
use kuluu_snapshot::EntityKind;

use kuluu_render_core::components::{InGameEntity, IsSelf, WorldEntity};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::hud_settings::MinimapRadar;
use kuluu_render_core::live_dead::LiveDead;
use kuluu_render_core::lock_on::LockOn;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::Target;
use kuluu_render_ui::nameplate_color::{name_color_choice, NameColorTable, SelfContext};

use super::{MinimapAabb, MinimapOverlayLayer, MinimapView};

const DOT_DIAMETER_PX: f32 = 9.0;

const SELF_MARKER_PX: f32 = 13.0;

/// Fills mirror the retail `ncol` nameplate rows (`kuluu_render_ui::nameplate_color`), so
/// a dot and the plate over the same actor always agree. These stand in only
/// for the frames before that table is read out of the DAT, and for a run whose
/// DAT root never resolves.
const PC_FALLBACK_COLOR: Color = Color::srgb(1.00, 1.00, 1.00);
const PARTY_FALLBACK_COLOR: Color = Color::srgb(0.45, 0.75, 1.00);
const NPC_FALLBACK_COLOR: Color = Color::srgb(0.35, 0.95, 0.45);
const MOB_FALLBACK_COLOR: Color = Color::srgb(1.00, 0.95, 0.35);
const OTHER_FALLBACK_COLOR: Color = Color::srgb(0.70, 0.70, 0.70);

const SELF_MARKER_COLOR: Color = Color::srgb(0.20, 1.00, 1.00);

/// Role rings. Target and lock-on ride the marker's *edge*, never its fill: the
/// fill carries the retail name colour, and an unclaimed mob is already yellow.
const TARGET_RING_COLOR: Color = Color::srgb(1.00, 0.95, 0.20);
const LOCKED_RING_COLOR: Color = Color::srgb(1.00, 0.40, 0.80);
const SELF_RING_COLOR: Color = Color::WHITE;

/// Every dot carries a dark hairline so a pale marker still reads against the
/// parchment of a retail map image.
const MARKER_EDGE_COLOR: Color = Color::srgba(0.0, 0.0, 0.0, 0.65);
const MARKER_EDGE_PX: f32 = 1.0;
const MARKER_RING_PX: f32 = 2.0;

/// The marker silhouette is a square with three rounded corners and one sharp
/// one — a map pin, which points without needing a second node. The sharp
/// corner sits on the node's top-right diagonal, so the node is rotated back by
/// this much before being turned to the bearing it should indicate.
pub(crate) const PIN_TIP_BEARING: f32 = std::f32::consts::FRAC_PI_4;

/// Marker categories. `SelfMarker` and `Target` are role overlays that win
/// over kind; `Party` is snapshot party-list membership; the rest are per
/// `EntityKind`. The `MarkerFilters` bitset and the legend both key off this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarkerCategory {
    SelfMarker,
    Party,
    Pc,
    Npc,
    Mob,
    Pet,
    Target,
}

impl MarkerCategory {
    pub const ALL: [MarkerCategory; 7] = [
        MarkerCategory::SelfMarker,
        MarkerCategory::Party,
        MarkerCategory::Pc,
        MarkerCategory::Npc,
        MarkerCategory::Mob,
        MarkerCategory::Pet,
        MarkerCategory::Target,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MarkerCategory::SelfMarker => "Self",
            MarkerCategory::Party => "Party",
            MarkerCategory::Pc => "PC",
            MarkerCategory::Npc => "NPC",
            MarkerCategory::Mob => "Mob",
            MarkerCategory::Pet => "Pet",
            MarkerCategory::Target => "Target",
        }
    }

    const fn bit(self) -> u8 {
        let idx = match self {
            MarkerCategory::SelfMarker => 0,
            MarkerCategory::Party => 1,
            MarkerCategory::Pc => 2,
            MarkerCategory::Npc => 3,
            MarkerCategory::Mob => 4,
            MarkerCategory::Pet => 5,
            MarkerCategory::Target => 6,
        };
        1 << idx
    }

    /// Legend swatch drawn from the same palette the dots use, so the key reads
    /// as the map itself. `Target` shows its ring rather than a fill, which is
    /// how that role is drawn.
    pub fn swatch_color(self) -> Color {
        match self {
            MarkerCategory::SelfMarker => SELF_MARKER_COLOR,
            MarkerCategory::Target => TARGET_RING_COLOR,
            MarkerCategory::Party => PARTY_FALLBACK_COLOR,
            MarkerCategory::Pc => fill_fallback(EntityKind::Pc),
            MarkerCategory::Npc => fill_fallback(EntityKind::Npc),
            MarkerCategory::Mob => fill_fallback(EntityKind::Mob),
            MarkerCategory::Pet => fill_fallback(EntityKind::Pet),
        }
    }
}

const ALL_CATEGORIES_MASK: u8 = (1 << MarkerCategory::ALL.len()) - 1;

/// The grounded retail fact is a negative: the summoned map is not a live
/// entity radar, so every kind-keyed dot and the current-target/lock-on
/// highlight are Enhanced. `Party` is an unverified inference pending a retail
/// map-screen observation; `SelfMarker` is the floor. The 0x0F5
/// tracked marker and the 0x0F4 wide-scan hits are separate nodes in
/// `hud::map_screen` that this mask does not gate.
/// Unverified: the negative; open the reference's map next to a moving NPC and look for a dot.
const VANILLA_CATEGORIES_MASK: u8 = MarkerCategory::SelfMarker.bit() | MarkerCategory::Party.bit();

/// Session-persistent per-category visibility bitset; a cleared bit hides that
/// category on BOTH the minimap and the Map screen through the shared
/// `sync_marker_layer`. Which categories start set is the [`MinimapRadar`]
/// mode's call, and until a per-category UI exists that is the only writer:
/// `set`/`toggle` are the surface such a UI would use.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkerFilters {
    bits: u8,
}

impl Default for MarkerFilters {
    fn default() -> Self {
        Self::for_radar(MinimapRadar::default())
    }
}

impl MarkerFilters {
    pub const fn for_radar(radar: MinimapRadar) -> Self {
        Self {
            bits: if radar.entity_radar() {
                ALL_CATEGORIES_MASK
            } else {
                VANILLA_CATEGORIES_MASK
            },
        }
    }

    pub fn is_visible(&self, category: MarkerCategory) -> bool {
        self.bits & category.bit() != 0
    }

    pub fn toggle(&mut self, category: MarkerCategory) {
        self.bits ^= category.bit();
    }

    pub fn set(&mut self, category: MarkerCategory, visible: bool) {
        if visible {
            self.bits |= category.bit();
        } else {
            self.bits &= !category.bit();
        }
    }
}

/// Which filter bucket a world dot belongs to. Role overlays win over kind so a
/// locked party mob colors as Target.
fn marker_category(kind: EntityKind, is_party: bool, is_role_target: bool) -> MarkerCategory {
    if is_role_target {
        return MarkerCategory::Target;
    }
    if is_party {
        return MarkerCategory::Party;
    }
    match kind {
        EntityKind::Pc => MarkerCategory::Pc,
        EntityKind::Npc | EntityKind::Other => MarkerCategory::Npc,
        EntityKind::Mob => MarkerCategory::Mob,
        EntityKind::Pet => MarkerCategory::Pet,
    }
}

/// Whether a world dot is drawn at all. The `Target` role is an additive
/// highlight, not a reclassification: selecting or locking on an actor only
/// adds its dot, so a party member keeps hers under the vanilla mask the
/// moment she is targeted.
fn marker_visible(
    filters: &MarkerFilters,
    kind: EntityKind,
    is_party: bool,
    is_role_target: bool,
) -> bool {
    filters.is_visible(marker_category(kind, is_party, false))
        || (is_role_target && filters.is_visible(MarkerCategory::Target))
}

#[derive(Resource, Default)]
pub struct MinimapDots {
    pub by_id: HashMap<u32, Entity>,
}

impl MinimapDots {
    pub fn clear_for_logout(&mut self) {
        self.by_id.clear();
    }
}

#[derive(Component)]
pub struct MinimapDot {
    pub entity_id: u32,
}

pub const SELF_MARKER_ID: u32 = u32::MAX;

/// Placed user markers drawn on the live minimap (same source as the Map
/// screen), so a dropped marker shows on both surfaces (kuluu-qfmx).
const MINIMAP_PLACED_PX: f32 = 6.0;
const MINIMAP_PLACED_POOL: usize = 32;
const MINIMAP_PLACED_COLOR: Color = Color::srgb(1.0, 0.55, 0.10);

#[derive(Component, Clone, Copy)]
pub struct MinimapPlacedMarker {
    pub slot: usize,
}

pub fn spawn_minimap_placed_markers(layer: &mut ChildSpawnerCommands) {
    let half = MINIMAP_PLACED_PX * 0.5;
    for slot in 0..MINIMAP_PLACED_POOL {
        layer.spawn((
            MinimapPlacedMarker { slot },
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(MINIMAP_PLACED_PX),
                height: Val::Px(MINIMAP_PLACED_PX),
                margin: UiRect {
                    left: Val::Px(-half),
                    top: Val::Px(-half),
                    ..default()
                },
                display: Display::None,
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(MINIMAP_PLACED_COLOR),
        ));
    }
}

pub fn update_minimap_placed_markers(
    view: Res<MinimapView>,
    scene_state: Res<SceneState>,
    markers: Res<crate::hud::map_screen::MapMarkers>,
    mut q: Query<(&MinimapPlacedMarker, &mut Node)>,
) {
    let zone = scene_state.snapshot.zone_id.unwrap_or(0);
    let placed = markers.for_zone(zone);
    let aabb = view.visible_aabb;
    for (marker, mut node) in q.iter_mut() {
        let world = placed.get(marker.slot).and_then(|m| m.world);
        let uv = world
            .zip(aabb)
            .and_then(|(w, a)| a.world_to_uv_or_offscreen(bevy::math::Vec3::new(w.x, w.y, w.z)));
        match uv {
            Some(uv) => {
                node.left = Val::Percent(uv.x * 100.0);
                node.top = Val::Percent(uv.y * 100.0);
                if node.display != Display::Flex {
                    node.display = Display::Flex;
                }
            }
            None => {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
        }
    }
}

/// Every marker query a repaint needs, gathered once: the role resources, the
/// filter bitset, the retail name-colour table, and the snapshot rows the fill
/// colour is derived from. Built per frame by each surface and handed to
/// [`sync_marker_layer`].
pub struct MarkerContext<'a> {
    self_char_id: u32,
    target: &'a Target,
    lock_on: &'a LockOn,
    filters: &'a MarkerFilters,
    name_colors: &'a NameColorTable,
    party_ids: HashSet<u32>,
    entities: HashMap<u32, &'a kuluu_snapshot::Entity>,
    color_ctx: SelfContext<'a>,
}

impl<'a> MarkerContext<'a> {
    pub fn new(
        scene_state: &'a SceneState,
        table: &'a EntityTable,
        target: &'a Target,
        lock_on: &'a LockOn,
        filters: &'a MarkerFilters,
        name_colors: &'a NameColorTable,
        live_dead: Option<&'a LiveDead>,
    ) -> Self {
        let snapshot = &scene_state.snapshot;
        Self {
            self_char_id: table.self_id().unwrap_or(0),
            target,
            lock_on,
            filters,
            name_colors,
            party_ids: snapshot
                .party
                .iter()
                .map(|m| m.id)
                .filter(|id| *id != 0)
                .collect(),
            entities: snapshot.entities.iter().map(|e| (e.id, e)).collect(),
            color_ctx: SelfContext {
                self_id: snapshot.self_char_id,
                party: &snapshot.party,
                self_server_status: snapshot.self_server_status,
                live_dead,
            },
        }
    }

    /// The fill for one world dot: the same `ncol` colour its nameplate draws
    /// in (retail row once loaded, built-in stand-in until then), or the
    /// per-kind fallback when there is no live record at all.
    fn fill(&self, entity_id: u32, kind: EntityKind) -> Color {
        use kuluu_render_ui::nameplate_color::NameColorResolve;
        self.entities
            .get(&entity_id)
            .map(|e| name_color_choice(e, self.color_ctx).resolve(self.name_colors))
            .unwrap_or_else(|| fill_fallback(kind))
    }
}

/// Stand-in fill for an actor the retail colour table can't speak for yet.
fn fill_fallback(kind: EntityKind) -> Color {
    match kind {
        EntityKind::Pc => PC_FALLBACK_COLOR,
        EntityKind::Npc => NPC_FALLBACK_COLOR,
        EntityKind::Mob => MOB_FALLBACK_COLOR,
        // A player's pet takes the party row in retail (nameplate_color.rs).
        EntityKind::Pet => PARTY_FALLBACK_COLOR,
        EntityKind::Other => OTHER_FALLBACK_COLOR,
    }
}

// The Wide Scan dots let the map show through and carry one brighter spot. The
// reference blends in sRGB space and Bevy UI in linear light, so these are the values that give
// the measured pixels over the map's grounds
// (docs/wide-scan-dot-colour-implement-2d89-w8-20261228.json; the player dot:
// docs/wide-scan-short-list-paired-implement-2d89-20261229.json).
const WIDESCAN_PC_COLOR: Color = Color::srgba_u8(47, 35, 155, 217);
const WIDESCAN_PC_HIGHLIGHT: Color = Color::srgba_u8(117, 95, 158, 77);
const WIDESCAN_NPC_COLOR: Color = Color::srgba_u8(43, 142, 59, 217);
const WIDESCAN_NPC_HIGHLIGHT: Color = Color::srgba_u8(121, 222, 125, 77);
const WIDESCAN_MOB_COLOR: Color = Color::srgba_u8(165, 42, 33, 217);
const WIDESCAN_MOB_HIGHLIGHT: Color = Color::srgba_u8(212, 119, 83, 77);

/// Wide Scan dot colour for the packed `Type` byte of the tracking list
/// (0 = char, 1 = npc, 2 = mob). The reference draws player hits blue, NPC hits green and mob hits red,
/// not in the live map palette. Other kinds keep the map palette until observed.
pub fn widescan_color(kind: u8) -> Color {
    match kind {
        1 => WIDESCAN_NPC_COLOR,
        2 => WIDESCAN_MOB_COLOR,
        0 => WIDESCAN_PC_COLOR,
        _ => fill_fallback(EntityKind::Other),
    }
}

/// The bright spot drawn over the upper left of a Wide Scan dot, for the kinds that have one.
pub fn widescan_highlight(kind: u8) -> Option<Color> {
    match kind {
        0 => Some(WIDESCAN_PC_HIGHLIGHT),
        1 => Some(WIDESCAN_NPC_HIGHLIGHT),
        2 => Some(WIDESCAN_MOB_HIGHLIGHT),
        _ => None,
    }
}

pub fn update_minimap_overlay(
    view: Res<MinimapView>,
    scene_state: Res<SceneState>,
    table: Res<EntityTable>,
    target: Res<Target>,
    lock_on: Res<LockOn>,
    filters: Res<MarkerFilters>,
    name_colors: Res<NameColorTable>,
    live_dead: Option<Res<LiveDead>>,
    q_overlay_layer: Query<Entity, With<MinimapOverlayLayer>>,
    q_self: Query<&Transform, With<IsSelf>>,
    q_transform: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    mut dots: ResMut<MinimapDots>,
    mut commands: Commands,
    mut q_dot: Query<MarkerNode, With<MinimapDot>>,
) {
    let Some(aabb) = view.visible_aabb else {
        return;
    };
    let Ok(overlay_layer) = q_overlay_layer.single() else {
        return;
    };
    let ctx = MarkerContext::new(
        &scene_state,
        &table,
        &target,
        &lock_on,
        &filters,
        &name_colors,
        live_dead.as_deref(),
    );
    sync_marker_layer(
        aabb,
        overlay_layer,
        &ctx,
        &q_self,
        &q_transform,
        &mut dots.by_id,
        &mut commands,
        &mut q_dot,
    );
}

/// The mutable pieces of one marker node. Both surfaces query it under their
/// own disjointness filters, so it is spelled once here.
pub type MarkerNode = (
    &'static mut Node,
    &'static mut BackgroundColor,
    &'static mut Outline,
    &'static mut UiTransform,
);

/// Repaint one marker layer (the minimap widget or the full Map screen) from the
/// live world: per-entity dots coloured and pointed like their nameplates, the
/// self marker, and stale-dot cleanup — the single marker code path both
/// surfaces share. `by_id` is the caller's own dot store (disjoint entity sets);
/// `aabb` is whatever world→UV window that surface renders.
pub fn sync_marker_layer<F>(
    aabb: MinimapAabb,
    overlay_layer: Entity,
    ctx: &MarkerContext<'_>,
    q_self: &Query<&Transform, With<IsSelf>>,
    q_transform: &Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    by_id: &mut HashMap<u32, Entity>,
    commands: &mut Commands,
    q_dot: &mut Query<MarkerNode, F>,
) where
    F: bevy::ecs::query::QueryFilter,
{
    let mut seen: HashSet<u32> = HashSet::with_capacity(by_id.len() + 1);

    for (transform, world_entity) in q_transform.iter() {
        if ctx.self_char_id != 0 && world_entity.id == ctx.self_char_id {
            continue;
        }

        let Some(uv) = aabb.world_to_uv_or_offscreen(transform.translation) else {
            continue;
        };
        let is_target = ctx.target.id == Some(world_entity.id);
        let is_locked = ctx.lock_on.target_id == Some(world_entity.id);
        let is_party = ctx.party_ids.contains(&world_entity.id);
        if !marker_visible(
            ctx.filters,
            world_entity.kind,
            is_party,
            is_target || is_locked,
        ) {
            continue;
        }
        let (ring, ring_px) = ring_for(false, is_target, is_locked);
        upsert_dot(
            by_id,
            commands,
            overlay_layer,
            world_entity.id,
            DotStyle {
                uv,
                diameter_px: DOT_DIAMETER_PX,
                fill: ctx.fill(world_entity.id, world_entity.kind),
                ring,
                ring_px,
                rotation: marker_rotation(facing_xz(transform.rotation)),
            },
            q_dot,
        );
        seen.insert(world_entity.id);
    }

    if ctx.filters.is_visible(MarkerCategory::SelfMarker) {
        if let Ok(self_t) = q_self.single() {
            let uv = aabb
                .world_to_uv_or_offscreen(self_t.translation)
                .unwrap_or_else(|| aabb.world_to_uv(self_t.translation));
            let (ring, ring_px) = ring_for(true, false, false);
            upsert_dot(
                by_id,
                commands,
                overlay_layer,
                SELF_MARKER_ID,
                DotStyle {
                    uv,
                    diameter_px: SELF_MARKER_PX,
                    fill: SELF_MARKER_COLOR,
                    ring,
                    ring_px,
                    rotation: marker_rotation(facing_xz(self_t.rotation)),
                },
                q_dot,
            );
            seen.insert(SELF_MARKER_ID);
        }
    }

    let stale: Vec<u32> = by_id
        .keys()
        .copied()
        .filter(|id| !seen.contains(id))
        .collect();
    for id in stale {
        if let Some(dot_entity) = by_id.remove(&id) {
            if let Ok(mut ec) = commands.get_entity(dot_entity) {
                ec.try_despawn();
            }
        }
    }
}

/// Everything that varies per marker per frame.
#[derive(Debug, Clone, Copy)]
struct DotStyle {
    uv: Vec2,
    diameter_px: f32,
    fill: Color,
    ring: Color,
    ring_px: f32,
    rotation: Rot2,
}

/// Lock-on outranks target, and the self marker always wears its own ring so it
/// reads at a glance in a crowd. Everything else gets the legibility hairline.
fn ring_for(is_self: bool, is_target: bool, is_locked: bool) -> (Color, f32) {
    if is_self {
        return (SELF_RING_COLOR, MARKER_EDGE_PX);
    }
    if is_locked {
        return (LOCKED_RING_COLOR, MARKER_RING_PX);
    }
    if is_target {
        return (TARGET_RING_COLOR, MARKER_RING_PX);
    }
    (MARKER_EDGE_COLOR, MARKER_EDGE_PX)
}

fn upsert_dot<F>(
    by_id: &mut HashMap<u32, Entity>,
    commands: &mut Commands,
    overlay_layer: Entity,
    entity_id: u32,
    style: DotStyle,
    q_dot: &mut Query<MarkerNode, F>,
) where
    F: bevy::ecs::query::QueryFilter,
{
    let left = Val::Percent(style.uv.x * 100.0);
    let top = Val::Percent(style.uv.y * 100.0);

    if let Some(&dot_entity) = by_id.get(&entity_id) {
        if let Ok((mut node, mut bg, mut outline, mut transform)) = q_dot.get_mut(dot_entity) {
            if node.left != left {
                node.left = left;
            }
            if node.top != top {
                node.top = top;
            }
            if bg.0 != style.fill {
                bg.0 = style.fill;
            }
            if outline.color != style.ring {
                outline.color = style.ring;
            }
            let ring_width = Val::Px(style.ring_px);
            if outline.width != ring_width {
                outline.width = ring_width;
            }
            if transform.rotation != style.rotation {
                transform.rotation = style.rotation;
            }
        }
        return;
    }

    let half = style.diameter_px * 0.5;
    let dot_entity = commands
        .spawn((
            InGameEntity,
            MinimapDot { entity_id },
            Node {
                position_type: PositionType::Absolute,
                left,
                top,
                width: Val::Px(style.diameter_px),
                height: Val::Px(style.diameter_px),
                margin: UiRect {
                    left: Val::Px(-half),
                    top: Val::Px(-half),
                    ..default()
                },
                border_radius: pin_border_radius(style.diameter_px),
                ..default()
            },
            BackgroundColor(style.fill),
            Outline::new(Val::Px(style.ring_px), Val::ZERO, style.ring),
            UiTransform::from_rotation(style.rotation),
            ChildOf(overlay_layer),
        ))
        .id();
    by_id.insert(entity_id, dot_entity);
}

/// Three rounded corners and one sharp one: a map pin whose tip is the heading
/// indicator.
pub(crate) fn pin_border_radius(diameter_px: f32) -> BorderRadius {
    let round = Val::Px(diameter_px * 0.5);
    BorderRadius::new(round, Val::ZERO, round, round)
}

/// The map-plane direction an entity faces. Entity transforms are yaw-only
/// `rotY(-heading)` (`scene::heading_to_quat`, and the smoothed equivalent in
/// `combat_stance::predict_entities_system`), which sends local +X to the world
/// direction of that heading.
pub fn facing_xz(rotation: Quat) -> Vec2 {
    let forward = rotation * Vec3::X;
    Vec2::new(forward.x, forward.z)
}

/// Clockwise UI rotation putting the pin's tip on `facing_xz`. `world_to_uv`
/// maps world +X to screen-right and world +Z to screen-down, so the facing
/// vector is already in the screen basis the rotation applies in.
fn marker_rotation(facing_xz: Vec2) -> Rot2 {
    Rot2::radians(facing_xz.x.atan2(-facing_xz.y) - PIN_TIP_BEARING)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_core::coords::heading_to_quat;

    /// Where the pin's tip sits before any rotation, as a unit vector.
    fn pin_tip_local() -> Vec2 {
        Rot2::radians(PIN_TIP_BEARING) * Vec2::NEG_Y
    }

    #[test]
    fn fill_fallback_kinds_carry_retail_hues() {
        let mob = fill_fallback(EntityKind::Mob).to_srgba();
        assert!(
            mob.red > 0.9 && mob.green > 0.9 && mob.blue < 0.5,
            "an unclaimed mob is yellow"
        );
        let npc = fill_fallback(EntityKind::Npc).to_srgba();
        assert!(
            npc.green > npc.red && npc.green > npc.blue,
            "an NPC is green"
        );
        let party = fill_fallback(EntityKind::Pet).to_srgba();
        assert!(
            party.blue > party.red,
            "a pet takes the blue party row, like its plate"
        );
        assert_eq!(fill_fallback(EntityKind::Pc), PC_FALLBACK_COLOR);
    }

    #[test]
    fn widescan_dots_use_the_reference_blue_green_and_red() {
        let npc = widescan_color(1).to_srgba();
        let mob = widescan_color(2).to_srgba();
        assert!(npc.green > npc.red && npc.green > npc.blue);
        assert!(mob.red > mob.green && mob.red > mob.blue);
        let pc = widescan_color(0).to_srgba();
        assert!(pc.blue > pc.red && pc.blue > pc.green);
        assert_eq!(widescan_highlight(3), None);
    }

    /// The sRGB pixel Bevy UI leaves when `top` is blended over `under` in linear light.
    fn over(top: Color, under: Color) -> Color {
        let (top, under) = (top.to_linear(), under.to_linear());
        let mix = |a: f32, b: f32| top.alpha * a + (1.0 - top.alpha) * b;
        Color::linear_rgb(
            mix(top.red, under.red),
            mix(top.green, under.green),
            mix(top.blue, under.blue),
        )
    }

    /// The brightest pixel of a reference dot over the ground around it.
    #[test]
    fn a_wide_scan_dot_lands_on_the_reference_pixels_over_light_and_dark_ground() {
        for (kind, ground, want) in [
            (1, [90, 82, 49], [78_u8, 164, 84]),
            (1, [117, 109, 89], [85, 173, 95]),
            (2, [106, 89, 51], [178, 80, 55]),
            (0, [111, 98, 64], [84, 68, 151]),
            (0, [104, 88, 52], [82, 66, 148]),
        ] {
            let [r, g, b] = ground;
            let body = over(widescan_color(kind), Color::srgb_u8(r, g, b));
            let highlight = widescan_highlight(kind).expect("a highlight");
            let pixel = over(highlight, body).to_srgba();
            for (got, want) in [pixel.red, pixel.green, pixel.blue].into_iter().zip(want) {
                let want = f32::from(want);
                assert!(
                    (got * 255.0 - want).abs() <= want * 0.1,
                    "kind {kind} over {ground:?}: {pixel:?}"
                );
            }
        }
    }

    #[test]
    fn role_rides_the_ring_and_never_the_fill() {
        let (plain, plain_px) = ring_for(false, false, false);
        let (target, target_px) = ring_for(false, true, false);
        let (locked, _) = ring_for(false, true, true);

        assert_eq!(plain, MARKER_EDGE_COLOR);
        assert_eq!(target, TARGET_RING_COLOR);
        assert_eq!(locked, LOCKED_RING_COLOR, "lock-on outranks target");
        assert!(
            target_px > plain_px,
            "a role ring is thicker than the legibility hairline"
        );
        assert_eq!(ring_for(true, false, false).0, SELF_RING_COLOR);
    }

    #[test]
    fn marker_category_role_beats_party_beats_kind() {
        assert_eq!(
            marker_category(EntityKind::Mob, true, true),
            MarkerCategory::Target
        );
        assert_eq!(
            marker_category(EntityKind::Pc, true, false),
            MarkerCategory::Party
        );
        assert_eq!(
            marker_category(EntityKind::Mob, false, false),
            MarkerCategory::Mob
        );
        assert_eq!(
            marker_category(EntityKind::Other, false, false),
            MarkerCategory::Npc
        );
    }

    #[test]
    fn marker_filters_enhanced_all_visible_and_toggle_hides_one() {
        let mut filters = MarkerFilters::for_radar(MinimapRadar::Enhanced);
        for category in MarkerCategory::ALL {
            assert!(filters.is_visible(category), "{category:?} starts visible");
        }
        filters.toggle(MarkerCategory::Mob);
        assert!(!filters.is_visible(MarkerCategory::Mob));
        // Toggling one category leaves the rest untouched.
        for category in MarkerCategory::ALL {
            if category != MarkerCategory::Mob {
                assert!(filters.is_visible(category));
            }
        }
        filters.toggle(MarkerCategory::Mob);
        assert!(filters.is_visible(MarkerCategory::Mob));
    }

    /// The live NPC/mob/PC radar and the current-target highlight are the
    /// Enhanced opt-in; `Target` here is whatever the player has selected or
    /// locked on, not the map-screen tracked marker, so it is not a vanilla mark.
    #[test]
    fn vanilla_radar_marks_only_self_and_party() {
        let vanilla = MarkerFilters::for_radar(MinimapRadar::Vanilla);
        for category in MarkerCategory::ALL {
            let retail_marked =
                matches!(category, MarkerCategory::SelfMarker | MarkerCategory::Party);
            assert_eq!(
                vanilla.is_visible(category),
                retail_marked,
                "{category:?} under MinimapRadar::Vanilla"
            );
        }
        assert_eq!(
            MarkerFilters::default(),
            vanilla,
            "the default mode is the vanilla one"
        );
    }

    /// The heading an actor's `Transform` encodes and the heading the camera
    /// resolves are the same angle in two conventions; a marker reading the
    /// transform must land where the camera's forward would.
    #[test]
    fn facing_from_a_transform_matches_the_camera_heading_convention() {
        for heading in [0u8, 32, 64, 96, 128, 160, 192, 224] {
            let yaw = kuluu_render_core::coords::yaw_for_heading(heading);
            let from_camera = Vec2::new(-yaw.sin(), -yaw.cos());
            let from_transform = facing_xz(heading_to_quat(heading));
            assert!(
                (from_transform - from_camera).length() < 1e-5,
                "heading {heading}: transform {from_transform:?} vs camera {from_camera:?}"
            );
        }
    }

    #[test]
    fn marker_tip_points_along_the_entity_facing() {
        // Screen space is +x right / +y down (Node left/top from world_to_uv);
        // `UiTransform.rotation` applies its Rot2 matrix in that space.
        for heading in [0u8, 32, 64, 96, 128, 160, 192, 224] {
            let facing = facing_xz(heading_to_quat(heading));
            let tip = marker_rotation(facing) * pin_tip_local();
            assert!(
                (tip - facing).length() < 1e-5,
                "heading {heading}: tip {tip:?} vs facing {facing:?}"
            );
        }
    }

    #[test]
    fn marker_tip_at_heading_zero_points_screen_right() {
        // FFXI heading 0 faces world +X (camera::yaw_for_heading), and
        // world_to_uv maps +X to screen-right.
        let tip = marker_rotation(facing_xz(heading_to_quat(0))) * pin_tip_local();
        assert!((tip - Vec2::X).length() < 1e-5, "tip {tip:?}");
    }

    /// The regression the marker rotation exists to prevent: swivelling the
    /// camera must not move a marker that stands still (kuluu-2d2c).
    #[test]
    fn marker_rotation_ignores_the_camera() {
        let facing = facing_xz(heading_to_quat(96));
        let before = marker_rotation(facing);
        // Same actor, camera swung a quarter turn — nothing the rotation reads.
        assert_eq!(marker_rotation(facing), before);
    }

    #[test]
    fn sync_marker_layer_skips_filtered_category() {
        use bevy::ecs::system::RunSystemOnce;

        #[derive(Component)]
        struct TestLayer;

        #[derive(Resource, Default)]
        struct TestStore(HashMap<u32, Entity>);

        fn run_layer(
            scene_state: Res<SceneState>,
            table: Res<EntityTable>,
            filters: Res<MarkerFilters>,
            name_colors: Res<NameColorTable>,
            target: Res<Target>,
            lock_on: Res<LockOn>,
            q_layer: Query<Entity, With<TestLayer>>,
            q_self: Query<&Transform, With<IsSelf>>,
            q_transform: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
            mut store: ResMut<TestStore>,
            mut commands: Commands,
            mut q_dot: Query<MarkerNode, With<MinimapDot>>,
        ) {
            let layer = q_layer.single().unwrap();
            let aabb = MinimapAabb {
                min: Vec2::splat(-100.0),
                max: Vec2::splat(100.0),
            };
            let ctx = MarkerContext::new(
                &scene_state,
                &table,
                &target,
                &lock_on,
                &filters,
                &name_colors,
                None,
            );
            sync_marker_layer(
                aabb,
                layer,
                &ctx,
                &q_self,
                &q_transform,
                &mut store.0,
                &mut commands,
                &mut q_dot,
            );
        }

        let mut world = World::new();
        world.init_resource::<SceneState>();
        world.init_resource::<EntityTable>();
        world.insert_resource(MarkerFilters::for_radar(MinimapRadar::Enhanced));
        world.init_resource::<NameColorTable>();
        world.init_resource::<Target>();
        world.init_resource::<LockOn>();
        world.init_resource::<TestStore>();
        world.spawn(TestLayer);
        world.spawn((
            Transform::from_xyz(10.0, 0.0, 10.0),
            WorldEntity {
                id: 42,
                act_index: 1,
                kind: EntityKind::Mob,
            },
        ));

        world.run_system_once(run_layer).unwrap();
        assert_eq!(
            world.resource::<TestStore>().0.len(),
            1,
            "the mob dot exists while its category is visible"
        );

        world
            .resource_mut::<MarkerFilters>()
            .set(MarkerCategory::Mob, false);
        world.run_system_once(run_layer).unwrap();
        assert!(
            world.resource::<TestStore>().0.is_empty(),
            "filtering Mob off skips the dot in the shared helper (stale-cleaned)"
        );

        world.insert_resource(MarkerFilters::for_radar(MinimapRadar::Enhanced));
        world.run_system_once(run_layer).unwrap();
        assert_eq!(world.resource::<TestStore>().0.len(), 1, "radar back on");

        world.insert_resource(MarkerFilters::for_radar(MinimapRadar::Vanilla));
        world.run_system_once(run_layer).unwrap();
        assert!(
            world.resource::<TestStore>().0.is_empty(),
            "the vanilla mode plots no mob dot on either map surface"
        );

        world.resource_mut::<Target>().id = Some(42);
        world.run_system_once(run_layer).unwrap();
        assert!(
            world.resource::<TestStore>().0.is_empty(),
            "selecting the mob must not re-plot it as a Target dot"
        );

        world.resource_mut::<Target>().id = None;
        world.resource_mut::<LockOn>().target_id = Some(42);
        world.run_system_once(run_layer).unwrap();
        assert!(
            world.resource::<TestStore>().0.is_empty(),
            "nor must locking on to it"
        );

        world.resource_mut::<LockOn>().target_id = None;
        world.spawn((
            Transform::from_xyz(-10.0, 0.0, -10.0),
            WorldEntity {
                id: PARTY_ID,
                act_index: 2,
                kind: EntityKind::Pc,
            },
        ));
        world
            .resource_mut::<SceneState>()
            .snapshot
            .party
            .push(party_member(PARTY_ID));
        world.run_system_once(run_layer).unwrap();
        assert!(
            world.resource::<TestStore>().0.contains_key(&PARTY_ID),
            "the vanilla mask still plots a party member"
        );

        world.resource_mut::<Target>().id = Some(PARTY_ID);
        world.run_system_once(run_layer).unwrap();
        assert!(
            world.resource::<TestStore>().0.contains_key(&PARTY_ID),
            "targeting her must not despawn her dot (the healer flow)"
        );

        world.resource_mut::<Target>().id = None;
        world.resource_mut::<LockOn>().target_id = Some(PARTY_ID);
        world.run_system_once(run_layer).unwrap();
        assert!(
            world.resource::<TestStore>().0.contains_key(&PARTY_ID),
            "nor must locking on to her"
        );
    }

    const PARTY_ID: u32 = 7;

    fn party_member(id: u32) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index: 2,
            name: Some("Mate".into()),
            hp: 1,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    /// Role overlays are additive, so no selection can subtract a dot the
    /// player's own category filter already shows (kuluu-7cqw).
    #[test]
    fn targeting_never_hides_a_dot_its_own_category_shows() {
        let vanilla = MarkerFilters::for_radar(MinimapRadar::Vanilla);
        assert!(marker_visible(&vanilla, EntityKind::Pc, true, false));
        assert!(
            marker_visible(&vanilla, EntityKind::Pc, true, true),
            "a targeted party member stays plotted under the vanilla mask"
        );
        assert!(!marker_visible(&vanilla, EntityKind::Mob, false, true));

        let mut enhanced = MarkerFilters::for_radar(MinimapRadar::Enhanced);
        enhanced.set(MarkerCategory::Mob, false);
        assert!(
            marker_visible(&enhanced, EntityKind::Mob, false, true),
            "Target still adds a dot the kind filter hides"
        );
        assert!(!marker_visible(&enhanced, EntityKind::Mob, false, false));
    }
}
