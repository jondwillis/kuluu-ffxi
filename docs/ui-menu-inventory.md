# UI and menu inventory

Inventory date: 2026-10-28, America/Los_Angeles. Work: `kuluu-next-zdd.1`.
Beads owns task status. This document records coverage and architecture, not a completion checklist.

## Evidence and limits

The earlier executable audit is `artifacts/ui-menu-audit-20261028/report.md`, with ordered inputs in `actions.jsonl`.
Its images establish visible menu rows and selected opening transitions. They do not establish complete feature behavior.

This pass inspected the two root-page images and current native source.
`artifacts/ui-inventory-20261028/identity.json` compares executable, game-library, and capture hashes with that audit.
All five comparisons matched. No new reference client or account session was acquired.

The current reference gitlink and checkout are `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Earlier evidence labels upstream base `4dfbba806872dbc1c87c5064cef7af30fef5f014` as its pin.
That label must not be confused with the observed checkout or a proven executable build recipe.
Existing reference modifications remain recorded by the earlier audit; current audio/control edits were preserved.

The earlier launch manifest has `live_verified: false`.
Separate q7y.7 captures visually checked Advanced graphics/interface settings; see `docs/hud-reference-baseline.md`.
The menu audit records baseline environment, isolated settings, empty overrides, no automatic addons, and 1280x720 captures.
Its server image identity is unknown. These limits prevent broad appearance, timing, or retail-fidelity claims.

Coverage terms:

- **Observed**: a specific executable frame or transition exists.
- **Implemented**: native source has a presentation and action path. This does not establish runtime parity.
- **Partial**: native behavior or evidence covers only part of the surface.
- **Missing**: no native screen or supported activation path exists for the listed entry.
- **Host/enhanced**: an explicit native capability, without an assumed original reference counterpart.

## Commands: complete observed root layout

The reference draws Commands at the upper right, below Network and beside the Help bar.
Each page has twelve rows. Reference rows have rounded button backgrounds and an arrow cursor.
Native uses a generic text list and `>` cursor. Row order alone does not close this visual difference.

Native sources below are relative to `kuluu-render/src/hud/`, unless another crate is named.
All command actions still route through `kuluu/src/view_native/text_input/menu.rs`.

| Page / row | Reference label | Native surface and gap | Tracking / owner |
| --- | --- | --- | --- |
| 1 / 1 | Status | Partial: Profile panel, observed Job Levels panel and row help, Play Time line; other pages are placeholders | `status_panel.rs`; `zdd.9` |
| 1 / 2 | Equipment | Implemented equipment grid, slot selection, equippable list | `equipment_screen.rs`, `item_ui.rs`; `7m8.26` |
| 1 / 3 | Magic | Implemented dynamic spell lists and subtarget dispatch; full reference coverage unverified | `menu.rs`, `action_model.rs`; `7m8.13`, `7m8.26` |
| 1 / 4 | Items | Implemented inventory, item context, quantity, use, move, and drop surfaces | `item_screen.rs`, `item_detail.rs`; `7m8.26` |
| 1 / 5 | Synthesis | Missing; visible inert root row | `zdd.2` |
| 1 / 6 | Abilities | Implemented dynamic job, weapon, pet, ranged, and mount actions; coverage depends on state | `action_model.rs`, `menu.rs`; `7m8.13` |
| 1 / 7 | Party | Partial: observed submenu rows and help; rows are inert | `menu.rs`; `zdd.6`, `5te`, `5te.2` |
| 1 / 8 | Trade | Inert root row; separate target Trade pane has incomplete submission | `trade.rs`; `2lr`, `17f` |
| 1 / 9 | Search | Partial: observed criteria rows, help, and row memory; queries are inert | `menu.rs`; `zdd.7` |
| 1 / 10 | Linkshell | Missing; visible inert root row | `zdd.2` |
| 1 / 11 | Region Info | Missing; visible inert root row | `zdd.2` |
| 1 / 12 | Map | Implemented bespoke map with commands, markers, Wide Scan, and Change Map | `map_screen.rs`; `7m8.20` |
| 2 / 1 | Missions | Missing; visible inert root row | `zdd.2` |
| 2 / 2 | Quests | Missing; visible inert root row | `zdd.2` |
| 2 / 3 | Key Items | Implemented category page, retail names, examine confirm, detail pane, and seen-on-examine | `menu.rs`, `key_item_detail.rs`, `key_items.rs`; `7m8.6`, `7m8.9` |
| 2 / 4 | View House | Missing; visible inert root row; house-context variants unobserved | `zdd.2` |
| 2 / 5 | Bazaar | Missing own-bazaar management; browsing another player exists separately | `bazaar_view.rs`; `zdd.2` |
| 2 / 6 | Macros | Partial: observed shell, book and set lists, Options rows, help, paging, and memory; options are inert | `macro_menu.rs`; `zdd.8` |
| 2 / 7 | Config | Partial: custom section list replaces original categories | graphics settings module; `rmo`, `7m8.14`, `7m8.16` |
| 2 / 8 | Help Desk | Missing; visible inert root row | `zdd.2` |
| 2 / 9 | Current Time | Implemented local time lines and clock toggle; matched activation trial remains open | `vana_clock.rs`, native dispatch |
| 2 / 10 | Communication | Partial: Emote List only; remaining reference branches unobserved | `menu.rs`, `action_model.rs` |
| 2 / 11 | Shut Down | Implemented session request and optional enhanced countdown | `logout_countdown.rs`; `7m8.29` |
| 2 / 12 | Log Out | Implemented session request and optional enhanced countdown | session bridge; `7m8.29` |

Issue identifiers in tables omit the common `kuluu-next-` prefix.
Nine absent root screens are deliberately inert. Party, Search, and Macros option rows produce unsupported responses.
Do not count a visible row as a working capability.

## Submenus and editors

| Surface | Executable evidence | Native coverage / remaining gap |
| --- | --- | --- |
| Status categories | `03-status.png`, `05-job-levels.png`, `artifacts/vgn-status-20261030` | Profile implemented. Job Levels matches the observed panel, help, navigation, and panel-first Escape. Play Time prints a line. Combat/Magic/Craft Skill, Currencies, Currencies 2, Unity, and Job Points print placeholders. Master Levels and Merit Points are unavailable. Alter Ego Points and abbreviated labels are absent (`zdd.9`). |
| Party | `09-party.png`, `artifacts/yxy-party-20261030` | Native submenu matches rows, help, initial row, wrap, and cancel. Row activation is unobserved and inert (`zdd.6`). |
| Player Search | `12-search.png`, `artifacts/cfv-search-20261030` | Native menu matches the 17 rows, help, dimmed rows, row memory, wrap, and cancel. Editors, queries, results, and failures are unobserved and inert (`zdd.7`). |
| Macros | `16-macros.png`, `17-macro-books.png`, `artifacts/awa-macros-20261030` | Native matches Edit Macro/Edit Equip. Set, Book01–Book40, Set001–Set200, both Options lists, help, paging, wrap, memory, and cancel. Options draw in the list column, not beside it. Option activation, editor, bars, saving, and execution are unobserved and inert (`zdd.8`). |
| Original Config | `21-config.png` | Gameplay, Chat Filters, Font Colors, Windows, Log, Misc., Misc. 2, Misc. 3, Misc. 4, Effects, House Cam., Global, and Gamepad observed. Native custom settings are not their functional replacements. Category controls and persistence need individual specifications. |
| Advanced Config | Earlier q7y.7 settings readback | Reference-port addition. Exclude from original behavior claims. Native Graphics/Debug are separately selected extensions. |
| Native Controls | Native source only for this inventory | Standard, Compact 1, Compact 2, reset, and binding display. Launcher/gamepad hardware coverage remains separate. |
| Native Graphics / DLSS | Host/enhanced | Section-derived rows, graphics application, DLSS availability, persistence. Not an observed original Config replacement. |
| Native Debug / UI Settings | Host/enhanced; Debug build-gated | Diagnostics, panels, weather/fog, capture, UI layout, and conditional enhancement toggles. Omission must preserve providers. |
| Item context and drop confirmation | Native implementation; prior bounded item work | Use/move/drop, quantity selectors, inventory navigation, and rejection need scenario-level comparisons. |
| Equipment slot picker | Native implementation | Shared item metadata and authoritative inventory; compare empty slots, unavailable gear, cancellation, and long labels. |
| Emote List | Native implementation | Dynamic rows and commands; exhaustive reference category/language/availability coverage is unverified. |

## Modal and contextual surfaces

| Surface | Native owner | Coverage and architecture tracking |
| --- | --- | --- |
| Untargeted quick actions | `quick_action.rs` | Magic, Abilities, Items, Macros. The Macros quick action is unsupported. Presentation remains centrally installed. |
| Target action menu | `target_action_menu.rs`, `action_model.rs` | Context-dependent actions and submenus, dismount confirmation, scrolling. `7m8.13` owns targeting extraction. |
| Passive/subtarget cursor | `input_mode.rs`, native targeting input | Owns pending action and return context; cancellation and target loss require matched cases. `7m8.12/.13`. |
| NPC dialog and choice grids | `dialog.rs`, native dialog input | Text, choices, grid cells, quantity, modal suppression. `7m8.4`, `8ig`; cutscene coordination in `7m8.25`. |
| Vendor shop | `shop.rs`, native shop input | Buy/sell and quantities exist. Queue rejection and session invalidation remain tracked in `v41`, `7m7`, `7m8.5`. |
| Delivery box | `delivery.rs`, session delivery flow | Incoming/outgoing grid, recipient lookup, quantities, notices. `2b4`, `nsz`, `jkv`, `7m8.1`. Existing implementation does not close remaining sequencing comparisons. |
| Auction House | `auction.rs`, session auction flow | Categories/search, bids, sales, fees, history. Sell/Cancel and Sales Status submenu gaps: `7c0`, `dy6`. Quote identity and endpoint work: `ed7`, `xho`. Plugin owner: `7m8.2`. |
| Trade offer | `trade.rs`, native `handle_trade_key` | Gil editor and slot grid exist. No outbound Confirm consumer. It falsely reports sent and closes. Native safety correction is separable from future reference trade implementation: `2lr`, `17f`. |
| Check target | `check_view.rs` | Target equipment and View Wares entry. Complete unavailable/privacy/target-loss behavior unverified. |
| Browse bazaar | `bazaar_view.rs` | Wares, quantities, and exit path exist. This is distinct from own Bazaar management. |
| Full-screen map | `map_screen.rs`, minimap providers | Map commands, markers/editor, Wide Scan, Change Map, zoom, alternate floors. Optional enhanced radar/markers need explicit composition: `7m8.20`. |
| Death prompt | `death_prompt.rs`, optional `death_countdown.rs` | Decision and countdown presentation need independent owners: `7m8.28`. |
| Fishing interaction | `self_fishing.rs`, native fishing input | Modal controls and result presentation; lifecycle and optional omission: `7m8.10`, `rdi`. |
| Logout/shutdown | session bridge, optional `logout_countdown.rs` | Decisions, authoritative countdown chat, and optional banner: `7m8.29`. Delivery-open shutdown remains `2yb`. |

## Persistent HUD and overlays

| Surface / position | Native owner | Reference coverage / configurable boundary |
| --- | --- | --- |
| Help, upper left | `menu_help_bar.rs` | Root captures show label and action-specific hint. Nested hints need coverage. |
| Network, upper right | `network_status.rs` | Framed during menus; unframed otherwise. q7y baseline has matched frames. |
| Commands, below Network | `menu.rs`, `command_menu.rs` | Two pages observed; row/button shape, font, cursor, and unavailable-state fidelity remain open. |
| Chat log/input, lower left | `chat_panel.rs`, `chat_input.rs` | Caret editing and HUD captures exist. Space/log visibility and local echo gaps remain `7ns`, `55j`. Plugin ownership: `7m8.7/.9`. |
| Solo/party, lower right | `party_frame.rs`, `panel_column.rs` | Reference Solo and real-party evidence exist. Readability/scaling/live-party acceptance remains `q7y.2`. Alternate layout/settings are enhancements. |
| Target/status stack | `target_panel.rs`, `status_ribbon.rs` | HUD captures cover selected target/Solo cases; effects, pet, long-name, and target-loss coverage remains partial. |
| Compass, clock, weather | `compass.rs`, `vana_clock.rs`, `weather_icon.rs` | Reference frames show compact lower-left widgets. Native minimap/clock composition differs. `7m8.20/.22`. |
| Nameplates and indicators | nameplate modules; target indicators | Shared data and selectable presentation: `7m8.18`, `7m8.12`. Font/texture provenance matters. |
| Cast bar | optional `cast_bar.rs` | Explicit enhancement; preserve spell/session authority when omitted. |
| Treasure pool | `treasure_pool.rs` | Native lot/pass surface exists; full reference interaction coverage is unverified here. |
| Zone flash and event stage | `zone_flash.rs`, `stage_bar.rs`, cutscene modules | Native presentation exists; lifecycle and suppression ownership: `7m8.25`. |
| Hover cards and diagnostics | `entity_hover_card.rs`, `diagnostics.rs`, debug panels | Explicit native extensions. `7m8.19` separates diagnostics from shared providers. |
| Performance/entity/target lists | native HUD modules | Host diagnostics; optional omission must preserve session, targeting, and rendering. `7m8.19`. |

Shared chrome and layout belong to `7m8.9` and appearance acceptance to `q7y`.
Current font, button treatment, and spacing differences remain visible in captures.
No whole-client fidelity percentage is claimed by this inventory.

## Launcher and host workflows

Native launcher sources are under `kuluu/src/view_native/launcher_ui/`.
These are host workflows; compare only concrete reference lobby counterparts.

| Surface | Native modules | Boundary / remaining work |
| --- | --- | --- |
| Installation selection and DAT setup | `dat_setup.rs` | Host setup; retain metadata and install validation independently of presentation. |
| Server list/editor | `server_select.rs`, `server_edit.rs` | Host configuration; explicit endpoint/certificate ownership. |
| Sign in and account creation | `login.rs`, `account_create.rs` | Host auth; preserve private credential boundaries. |
| Password change | `change_password.rs` | Host auth operation; no assumed original menu counterpart. |
| Character list/preview | `char_list.rs`, `char_preview.rs` | Reference lobby observations exist in skill/evidence. Exact-name launch and error cases have separate tests. |
| Character creation/preview | `char_create.rs`, `char_create_preview.rs` | Native flow; exhaustive reference race/job/name/failure coverage is unverified here. |
| Settings and graphics | `settings.rs`, `graphics.rs` | Host configuration, distinct from original in-game Config. |
| Updates/version checks | `updater.rs`, version-check modules | Host release/server compatibility workflows. |
| Background work and client handoff | `async_work.rs`, `client_job.rs` | Single session/auth owner; launcher extraction `7m8.27`. |
| Agreement and transition | Reference agreement/lobby captures | Native has no agreement screen. Authorized auto-accept is a reference harness feature. |

Text-entry modernization remains `3g6`. Launcher composition remains `7m8.27`.
Hardware input recovery remains `3kw`; no connected-device verification is implied.

## First implementation slice

`CommandMenuPlugins` exposes `CommandMenuModelPlugin` through Bevy group composition.
It configures an immutable root model in `DynamicMenu` before startup.
Dynamic feature rows remain intact. Shared input, rendering, and feature extraction remain open under `7m8.30`.

The baseline model contains exactly the two observed twelve-row pages.
The enhanced model appends Graphics and build-gated Debug after the original rows.
This preserves original page-two indices and separates host settings from the observed menu structure.

The native launcher retains enhanced selection by default for existing settings access.
Select the baseline explicitly with:

```sh
python3 scripts/run-client.py --menu-profile baseline
```

Direct launches accept `KULUU_MENU_PROFILE=baseline|enhanced`.
The browser viewer and default model use baseline. Selection occurs at startup; runtime switching is unsupported.
This profile selects command rows only. It does not certify baseline behavior across all client features.

Keyboard, mouse viewport mapping, labels, and help read the same selected model.
Search at row nine switches to Current Time at row nine, as observed in `14-page2.png`.
Reverse switching, per-page wrap, the minus flip, and reopen row restoration match `artifacts/dif-root-20261030`.
Enhanced extension rows return to the last row on page one. This is an intentional bounded native policy.

Per-scenario checks require exact row order, label identity, and Search-to-Current-Time mapping.
Appearance acceptance remains separate; synthetic GPU captures prove native rendering, not server interactions.
Missing screens remain missing. No packets, feature actions, reference files, or legacy files change in this slice.

## Validation from this pass

The HUD suite passed 393 tests; three GPU tests were excluded from that suite.
All 20 native menu tests passed. Three separate GPU capture runs passed and their menu frames were inspected.
Captures and source identities are under `artifacts/ui-inventory-20261028/`.

Baseline pages each render twelve rows. Enhanced adds Graphics after the original rows.
The current build omitted the `debug-menu` Cargo feature, so the Debug-enabled composition was not rendered.
Communication clipping and unsupported page-marker glyphs are tracked in `kuluu-next-q7y.12`.

Existing native and reference clients were left untouched.
The executable rebuild was stopped before replacement; validation used the native library and offscreen rendering.
Paired live page acceptance closed under `dif` (2026-10-30). Broader routing extraction remains `7m8.30`.
