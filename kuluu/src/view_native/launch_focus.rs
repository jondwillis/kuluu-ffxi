//! Keeps a `play --unfocused` launch from taking keyboard focus on macOS.

/// winit asks AppKit to activate the app when it finishes launching, even for a window
/// created inactive, and macOS grants that request. Replace the request with a no-op so the
/// user's frontmost app keeps focus. A click on the window still activates the app.
#[cfg(target_os = "macos")]
pub(super) fn suppress_launch_activation() {
    use objc2::runtime::{AnyObject, Bool, Imp, Sel};
    use objc2::{class, sel};

    unsafe extern "C-unwind" fn ignore(_this: &AnyObject, _cmd: Sel, _ignore_other_apps: Bool) {}

    let Some(method) = class!(NSApplication).instance_method(sel!(activateIgnoringOtherApps:))
    else {
        return;
    };
    // SAFETY: `ignore` has the replaced method's signature (receiver, selector, one BOOL,
    // no return value), so every caller's arguments match.
    unsafe {
        let imp = std::mem::transmute::<
            unsafe extern "C-unwind" fn(&AnyObject, Sel, Bool),
            Imp,
        >(ignore);
        method.set_implementation(imp);
    }
}

#[cfg(not(target_os = "macos"))]
pub(super) fn suppress_launch_activation() {}
