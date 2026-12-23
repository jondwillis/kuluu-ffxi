//! The reference's full-screen title dressing (`menu    hnbackwi`): a tint over
//! the 3D title scene and the game logo at the upper left. The logo is decoded
//! from the player's install at run time.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ffxi_dat::ui_element::{crop_sprite, find_texture, find_ui_element_group, UiSprite};
use kuluu_render::hud::style::theme;

use crate::view_native::DatRootRes;

/// The title menu's UI DAT (`ROM/119/50.DAT` on game 30261102_0).
const TITLE_UI_FILE_ID: u32 = 39541;
const LOBBY_WINDOW_GROUP: &str = "menu    lobbywin";
/// The `lobbywin` element `menu    hnbackwi` draws, and the component of it
/// that holds the logo.
const BACKDROP_ELEMENT: usize = 0x55;
const LOGO_COMPONENT: usize = 2;

/// The logo's place on the reference's 640x480 canvas, as screen fractions.
const LOGO_LEFT: f32 = 32.0 / 640.0;
const LOGO_TOP: f32 = 32.0 / 480.0;
const LOGO_WIDTH: f32 = 204.0 / 640.0;

const TINT_ALPHA: f32 = 0.45;

/// The UI stage doubles stored texture alpha, so 0x80 is opaque.
fn logo_sprite(dat: &[u8]) -> Option<UiSprite> {
    let group = find_ui_element_group(dat, LOBBY_WINDOW_GROUP)?;
    let component = group
        .elements
        .get(BACKDROP_ELEMENT)?
        .components
        .get(LOGO_COMPONENT)?;
    let texture = find_texture(dat, &component.texture_ref)?.into_stored();
    let mut sprite = crop_sprite(
        &texture,
        component.uv_offset_x,
        component.uv_offset_y,
        component.uv_width,
        component.uv_height,
        component.flip_mode,
    )?;
    for pixel in sprite.rgba.as_chunks_mut::<4>().0 {
        pixel[3] = pixel[3].saturating_mul(2);
    }
    Some(sprite)
}

/// The logo of the install, decoded once per process. `None` before an install
/// is set up or when the install holds no such element.
#[derive(Resource, Default)]
pub(super) struct TitleLogo {
    image: Option<Handle<Image>>,
    tried: bool,
}

impl TitleLogo {
    pub(super) fn load(
        &mut self,
        dat: Option<&DatRootRes>,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if !self.tried {
            if let Some(root) = dat.and_then(DatRootRes::get) {
                self.tried = true;
                self.image = root
                    .resolve(TITLE_UI_FILE_ID)
                    .ok()
                    .and_then(|location| std::fs::read(location.path_under(root)).ok())
                    .and_then(|bytes| logo_sprite(&bytes))
                    .map(|sprite| {
                        images.add(Image::new(
                            Extent3d {
                                width: sprite.width,
                                height: sprite.height,
                                depth_or_array_layers: 1,
                            },
                            TextureDimension::D2,
                            sprite.rgba,
                            TextureFormat::Rgba8UnormSrgb,
                            RenderAssetUsages::default(),
                        ))
                    });
                if self.image.is_none() {
                    tracing::warn!("title logo is unreadable in this install");
                }
            }
        }
        self.image.clone()
    }
}

/// Spawns the tint and, when the install has one, the logo, filling `parent`.
pub(super) fn spawn_title_art(parent: &mut ChildSpawnerCommands, logo: Option<Handle<Image>>) {
    parent.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(theme::FRAME_BG.with_alpha(TINT_ALPHA)),
        Pickable::IGNORE,
    ));
    let Some(logo) = logo else {
        return;
    };
    parent.spawn((
        ImageNode::new(logo),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(LOGO_LEFT * 100.0),
            top: Val::Percent(LOGO_TOP * 100.0),
            width: Val::Percent(LOGO_WIDTH * 100.0),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_install_holds_the_logo_of_the_title_backdrop() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let location = root.resolve(TITLE_UI_FILE_ID).unwrap();
        let bytes = std::fs::read(location.path_under(&root)).unwrap();
        let sprite = logo_sprite(&bytes).expect("logo element");
        assert!(sprite.width > sprite.height);
        assert!(sprite.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 0xFF));
    }
}
