use bevy::prelude::*;

/// Tags the client window sRGB on macOS, as the reference window is.
///
/// wgpu clears the Metal layer's colour space on every surface configure, so the compositor
/// would show sRGB values raw on a wide-gamut display. The window's colour space covers an
/// untagged layer and survives resize, full screen and a display move. A layer that a surface
/// format tags itself (HDR) keeps its own space. Other platforms need no tag.
pub struct WindowColourPlugin;

impl Plugin for WindowColourPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_os = "macos")]
        app.add_systems(Update, imp::tag_windows_srgb);
        #[cfg(not(target_os = "macos"))]
        let _ = app;
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use bevy::ecs::system::NonSendMarker;
    use bevy::prelude::{Added, Query};
    use bevy::window::RawHandleWrapper;
    use objc2_app_kit::{NSColorSpace, NSView};
    use winit::raw_window_handle::RawWindowHandle;

    /// `NonSendMarker` keeps this on the main thread, which AppKit requires.
    pub fn tag_windows_srgb(
        _main_thread: NonSendMarker,
        windows: Query<&RawHandleWrapper, Added<RawHandleWrapper>>,
    ) {
        for handle in &windows {
            let RawWindowHandle::AppKit(appkit) = handle.get_window_handle() else {
                continue;
            };
            // SAFETY: The wrapper keeps the NSView alive, and this system runs on the main thread.
            let view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
            if let Some(window) = view.window() {
                window.setColorSpace(Some(&NSColorSpace::sRGBColorSpace()));
            } else {
                tracing::warn!("window colour space not set: the view has no window");
            }
        }
    }
}
