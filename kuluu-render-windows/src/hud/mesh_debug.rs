use crate::hud::style::pt;
use bevy::picking::events::{PointerMove, PointerOut, PointerOver};
use bevy::picking::pointer::PointerId;
use bevy::prelude::*;

use crate::hud::style::{self, theme};
use kuluu_render_core::components::MmbDebugInfo;

#[derive(Resource, Default, Debug, Clone)]
pub struct MeshHoverDebug {
    pub current: Option<MmbDebugInfo>,

    pub hit_position: Option<Vec3>,
}

#[derive(Component)]
pub struct MeshDebugHud;

#[derive(Component)]
pub struct MeshDebugHudText;

pub fn spawn_mesh_debug_hud(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            MeshDebugHud,
            Node {
                position_type: PositionType::Absolute,
                top: pt(60.0),

                left: Val::Percent(30.0),
                right: Val::Percent(30.0),
                padding: UiRect::axes(pt(8.0), pt(4.0)),
                border: UiRect::all(pt(1.0)),
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::CURSOR),
            Visibility::Hidden,
        ))
        .with_children(|p| {
            p.spawn((
                MeshDebugHudText,
                Text::new(""),
                style::text_font(13.0),
                TextColor(theme::TEXT),
            ));
        });
}

pub fn update_hover_state(
    mut over_events: MessageReader<PointerOver>,
    mut out_events: MessageReader<PointerOut>,
    mut move_events: MessageReader<PointerMove>,
    debug_info_q: Query<&MmbDebugInfo>,
    mut hover: ResMut<MeshHoverDebug>,
) {
    for ev in out_events.read() {
        if ev.pointer.id != PointerId::Mouse {
            continue;
        }

        if let Ok(info) = debug_info_q.get(ev.entity) {
            if hover.current.as_ref().is_some_and(|cur| {
                cur.file_id == info.file_id
                    && cur.chunk_idx == info.chunk_idx
                    && cur.sub_index == info.sub_index
            }) {
                hover.current = None;
                hover.hit_position = None;
            }
        }
    }
    for ev in over_events.read() {
        if ev.pointer.id != PointerId::Mouse {
            continue;
        }
        if let Ok(info) = debug_info_q.get(ev.entity) {
            hover.current = Some(info.clone());
            hover.hit_position = ev.hit.position;
        }
    }

    for ev in move_events.read() {
        if ev.pointer.id != PointerId::Mouse {
            continue;
        }
        if debug_info_q.contains(ev.entity) {
            hover.hit_position = ev.hit.position;
        }
    }
}

pub fn update_mesh_debug_hud(
    hover: Res<MeshHoverDebug>,
    panels: Res<crate::hud::HudPanels>,
    mut hud_q: Query<&mut Visibility, With<MeshDebugHud>>,
    mut text_q: Query<&mut Text, With<MeshDebugHudText>>,
) {
    let Ok(mut vis) = hud_q.single_mut() else {
        return;
    };
    let Ok(mut text) = text_q.single_mut() else {
        return;
    };

    if !panels.mesh_debug {
        if *vis != Visibility::Hidden {
            *vis = Visibility::Hidden;
        }
        return;
    }
    if *vis != Visibility::Inherited {
        *vis = Visibility::Inherited;
    }
    let want = match &hover.current {
        Some(info) => {
            let pos = match hover.hit_position {
                Some(p) => format!("  pos=({:.1}, {:.1}, {:.1})", p.x, p.y, p.z),
                None => String::new(),
            };
            format!(
                "MMB  file={}  chunk={}  sub={}  asset={}  variant={}{pos}",
                info.file_id, info.chunk_idx, info.sub_index, info.asset_name, info.variant_name,
            )
        }
        None => "MESH DEBUG — hover zone geometry for MMB details".to_string(),
    };
    if **text != want {
        **text = want;
    }
}
