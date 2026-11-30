# Pointer hover and click observations

## Identity

Observed on 2026-11-30 on MacBookPro.lan by `implement-3cb8-ref4`.
The reference pin was `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, runtime 0.2.40, from `build/reference-november`.
The executable SHA256 was `34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`.
The game was `30261102_0`. `FFXiMain.dll` SHA256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
Both clients used the launcher baseline profile at 1280x720 against the shared trial server.
Evidence, manifests, and fixture dumps are under `artifacts/ref-3cb8/pointer/`, which Git does not track.

## Input route

The host screen was locked, so the app could not become active or receive OS pointer events.
The driver pushed SDL3 mouse motion and left-button events into the game window through the control addon's Lua host.
It also warped the OS cursor, so the guest cursor query agreed with the events.
These events take the host path that physical events take, to window messages and DirectInput.
No guest memory or game code was touched. The driver is `artifacts/ref-3cb8/pointer/driver/mouse.py`.
The game cursor sprite drew about 10 to 20 pixels below the injected point. Hit tests followed the injected point.

## Game cursor sprite

The game draws its own cursor into the frame. Internal backbuffer captures contain it.
Over the world, ground, and walls, it is a small brown arrow.
Over an actor or an interactive UI element, a white ring surrounds the pointer and the arrow stays.
Keyboard navigation hides the sprite until the pointer moves again.
After a pointer click closes a window, the sprite appears on the menu item that gets focus.
This contradicts the earlier static finding that the port shows only the OS arrow. See `kuluu-next-lg9`.

## Menus and the Trade window

Pointer hover moves menu focus. It has no separate hover style.
The hovered element shows the same orange focus face and small focus hand as keyboard focus.
This applies to the Commands menu, Trade OK, Trade Cancel, and the Trade slots.
Focus stays on the last hovered element after the pointer leaves the window.
Keyboard input continues from the hovered element. For example, hover on OK and then Down focuses Cancel.
A left press on Cancel keeps the trade open. The release cancels the trade for both players.
The Commands menu then returns with Trade focused. No item or gil moves.
The reference Trade window has only OK and Cancel buttons.

## Actor hover

Pointer hover over an actor shows no card, name change, outline, or target change.
This was observed for two stationary NPCs, another player, and the own character. The ring cursor sprite is the only response.
One left click on an NPC targets it. The target arrow and target panel appear.
Mob hover was not observed.
