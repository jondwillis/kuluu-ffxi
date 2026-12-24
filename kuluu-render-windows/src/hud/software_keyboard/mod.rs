//! The Full software keyboard pad R1 opens over a text line (menu `keypadus`).
//! The key grid and cursor links come from the client install; the legends
//! are Kuluu's own text, in the order the reference draws them
//! (artifacts/survey-f8a8-w14/ref/sk1.png, pin 4cb22de, game 30261102_0).

mod model;
mod plugin;
mod view;

#[cfg(test)]
mod tests;

pub use model::{
    KeyAction, KeyboardDirection, KeyboardLayout, KeyboardOwner, SoftwareKey,
    SoftwareKeyboardLayout, SoftwareKeyboardPress, SoftwareKeyboardState, TextEntryAction,
    MENU_NAME,
};
pub use plugin::{SoftwareKeyboardViewPlugin, SoftwareKeyboardViewSet};
