//! `change-trace` builds: log the source lines that mark hot data changed.
//!
//! Bevy's `track_location` records the caller of each mutable access. Every
//! 5 s this plugin logs, under target `perf`, which lines changed
//! `Assets<Image>`, `Assets<Mesh>`, collision geometry and UI layout inputs. Unwanted per-frame
//! changes rerun change-keyed consumers and the UI layout pass.

use std::collections::HashMap;
use std::panic::Location;

use bevy::ecs::change_detection::Tick;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::ui::widget::{ImageNode, Text};
use kuluu_render::dat_mzb::MzbCollisionGeometry;

const REPORT_SECONDS: f32 = 5.0;
const REPORT_TOP: usize = 24;
const HIDDEN_TOP: usize = 20;

/// Registers the change counters in `First`, `PreUpdate`, `Update`,
/// `PostUpdate` and `Last`, so most mutators fall between two samples.
pub struct ChangeTracePlugin;

impl Plugin for ChangeTracePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ChangeTrace>();
        add_resource_counters(app, First);
        add_resource_counters(app, PreUpdate);
        add_resource_counters(app, Update);
        add_resource_counters(app, PostUpdate);
        app.add_systems(
            Last,
            (
                count_resource_change::<Assets<Image>>,
                count_resource_change::<Assets<Mesh>>,
                count_resource_change::<MzbCollisionGeometry>,
                count_component_changes::<Node>,
                count_component_changes::<Text>,
                count_component_changes::<ImageNode>,
                count_ui_nodes,
                count_text_relayouts,
                report_changes,
                report_schedule_sizes,
                report_hidden_subtrees,
            )
                .chain(),
        );
    }
}

fn add_resource_counters(app: &mut App, schedule: impl ScheduleLabel) {
    app.add_systems(
        schedule,
        (
            count_resource_change::<Assets<Image>>,
            count_resource_change::<Assets<Mesh>>,
        ),
    );
}

/// Change counts by data type name and the caller that changed it.
#[derive(Resource, Default)]
struct ChangeTrace {
    counts: HashMap<(&'static str, &'static Location<'static>), u32>,
    seen: HashMap<&'static str, Tick>,
    frames: u32,
    elapsed: f32,
    /// UI nodes, UI roots, and nodes inside a `Display::None` subtree, from
    /// the latest frame.
    nodes: (usize, usize, usize),
    /// Text nodes whose computed layout changed, by their first characters.
    /// Bevy relays out such text and marks `Assets<Image>` changed.
    relayouts: HashMap<String, u32>,
}

impl ChangeTrace {
    fn record(&mut self, kind: &'static str, location: Option<&'static Location<'static>>) {
        if let Some(location) = location {
            *self.counts.entry((kind, location)).or_default() += 1;
        }
    }
}

fn count_resource_change<T: Resource>(resource: Res<T>, mut trace: ResMut<ChangeTrace>) {
    let kind = std::any::type_name::<T>();
    let changed = resource.last_changed();
    if trace.seen.insert(kind, changed) != Some(changed) {
        trace.record(kind, resource.changed_by().into_option());
    }
}

fn count_component_changes<T: Component>(
    changed: Query<Ref<T>, Changed<T>>,
    mut trace: ResMut<ChangeTrace>,
) {
    let kind = std::any::type_name::<T>();
    for item in &changed {
        trace.record(kind, item.changed_by().into_option());
    }
}

/// Counts all UI nodes and those that a hidden ancestor removes from view.
/// The layout pass still visits both.
fn count_ui_nodes(
    roots: Query<Entity, (With<Node>, Without<ChildOf>)>,
    nodes: Query<(&Node, Option<&Children>)>,
    mut trace: ResMut<ChangeTrace>,
) {
    fn walk(
        entity: Entity,
        hidden: bool,
        nodes: &Query<(&Node, Option<&Children>)>,
    ) -> (usize, usize) {
        let Ok((node, children)) = nodes.get(entity) else {
            return (0, 0);
        };
        let hidden = hidden || node.display == Display::None;
        let mut counts = (1, usize::from(hidden));
        for child in children.into_iter().flatten() {
            let (all, under) = walk(*child, hidden, nodes);
            counts.0 += all;
            counts.1 += under;
        }
        counts
    }
    let (mut all, mut hidden) = (0, 0);
    for root in &roots {
        let counts = walk(root, false, &nodes);
        all += counts.0;
        hidden += counts.1;
    }
    trace.nodes = (all, roots.iter().len(), hidden);
}

fn count_text_relayouts(
    texts: Query<&Text, Changed<bevy::ui::ComputedNode>>,
    mut trace: ResMut<ChangeTrace>,
) {
    for text in &texts {
        let label: String = text.0.chars().take(24).collect();
        *trace.relayouts.entry(label).or_default() += 1;
    }
}

fn report_changes(time: Res<Time>, mut trace: ResMut<ChangeTrace>) {
    trace.frames += 1;
    trace.elapsed += time.delta_secs();
    if trace.elapsed < REPORT_SECONDS {
        return;
    }
    let mut rows: Vec<_> = trace.counts.drain().collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.1));
    let frames = trace.frames;
    let (nodes, roots, hidden) = trace.nodes;
    info!(target: "perf", "change trace over {frames} frames: {nodes} UI nodes, {roots} roots, {hidden} hidden");
    for ((kind, location), count) in rows.into_iter().take(REPORT_TOP) {
        let short = kind.rsplit("::").next().unwrap_or(kind);
        info!(target: "perf", "  {count:>6} {short:<24} {location}");
    }
    let mut relayouts: Vec<_> = trace.relayouts.drain().collect();
    relayouts.sort_by_key(|row| std::cmp::Reverse(row.1));
    for (label, count) in relayouts.into_iter().take(8) {
        info!(target: "perf", "  {count:>6} text relayout {label:?}");
    }
    trace.frames = 0;
    trace.elapsed = 0.0;
}

/// Logs each schedule's system count once, after the first report. The
/// multi-threaded executor starts a task for each system whose conditions
/// pass, so the counts bound per-frame executor work. `Last` is absent
/// because it is running.
fn report_schedule_sizes(world: &mut World, mut done: Local<bool>) {
    if *done || world.resource::<ChangeTrace>().elapsed != 0.0 {
        return;
    }
    *done = true;
    let mut sizes: Vec<_> = world
        .resource::<Schedules>()
        .iter()
        .map(|(label, schedule)| (format!("{label:?}"), schedule.systems_len()))
        .collect();
    sizes.sort_by_key(|size| std::cmp::Reverse(size.1));
    for (label, systems) in sizes {
        info!(target: "perf", "  schedule {label} has {systems} systems");
    }
}

/// Logs the largest hidden UI subtrees once, after the first report: node
/// count, depth below its UI root, and the Kuluu components on its top node.
fn report_hidden_subtrees(world: &mut World, mut done: Local<bool>) {
    if *done || world.resource::<ChangeTrace>().frames != 0 {
        return;
    }
    *done = true;
    fn size(world: &World, entity: Entity) -> usize {
        1 + world
            .get::<Children>(entity)
            .map_or(0, |children| children.iter().map(|c| size(world, c)).sum())
    }
    fn walk(world: &World, entity: Entity, depth: usize, out: &mut Vec<(usize, usize, Entity)>) {
        let Some(node) = world.get::<Node>(entity) else {
            return;
        };
        if node.display == Display::None {
            out.push((size(world, entity), depth, entity));
            return;
        }
        for child in world.get::<Children>(entity).into_iter().flatten() {
            walk(world, *child, depth + 1, out);
        }
    }
    let roots: Vec<Entity> = world
        .query_filtered::<Entity, (With<Node>, Without<ChildOf>)>()
        .iter(world)
        .collect();
    let mut hidden = Vec::new();
    for root in roots {
        walk(world, root, 0, &mut hidden);
    }
    hidden.sort_by_key(|subtree| std::cmp::Reverse(subtree.0));
    let at_root: usize = hidden.iter().filter(|h| h.1 == 0).map(|h| h.0).sum();
    let below: usize = hidden.iter().filter(|h| h.1 > 0).map(|h| h.0).sum();
    info!(target: "perf", "hidden UI subtrees: {} ({at_root} nodes under hidden roots, {below} below shown roots)", hidden.len());
    for (nodes, depth, entity) in hidden.into_iter().take(HIDDEN_TOP) {
        let names: Vec<String> = world
            .inspect_entity(entity)
            .map(|components| {
                components
                    .map(|(_, info)| info.name().to_string())
                    .filter(|name| name.starts_with("kuluu"))
                    .map(|name| name.rsplit("::").next().unwrap_or_default().to_string())
                    .collect()
            })
            .unwrap_or_default();
        info!(target: "perf", "  {nodes:>5} nodes, depth {depth}: {}", names.join(" "));
    }
}
