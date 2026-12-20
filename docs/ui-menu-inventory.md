# UI and menu inventory

Initial inventory: 2026-10-28, America/Los_Angeles; `kuluu-next-zdd.1`.
Coverage reconciliation: 2026-11-04; `kuluu-next-zdd.24`.
Beads owns task status. This document records coverage and architecture, not a completion checklist.

## Evidence and limits

The earlier executable audit is `artifacts/ui-menu-audit-20261028/report.md`, with ordered inputs in `actions.jsonl`.
Its images establish visible menu rows and selected opening transitions. They do not establish complete feature behavior.

The initial pass inspected the two root-page images and its native source.
`artifacts/ui-inventory-20261028/identity.json` compares executable, game-library, and capture hashes with that audit.
All five comparisons matched. No new reference client or account session was acquired.

The November 4 reconciliation checked later Beads, evidence reports, and current feature integration.
Fresh root-family, Search, help, storage, and presentation observations are under `artifacts/fidelity-survey-20261104/`.
Their identity files record executable hashes, settings, scenarios, and comparison limits.
The resource ledger is `kuluu-next-kie1`; Readability is character 6 on account 1003.
The survey's initial native captures prove functional gaps; their Custom graphics settings do not establish appearance parity.
Historical reports retain their original source and settings scope. Closed tasks alone do not prove current runtime fidelity.

The current reference gitlink and checkout are `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Earlier evidence labels upstream base `4dfbba806872dbc1c87c5064cef7af30fef5f014` as its pin.
That label must not be confused with the observed checkout or a proven executable build recipe.
Historical local reference modifications remain recorded in the earlier audit.
Fresh survey identities record a clean pinned checkout and the actual executable hash, without establishing its complete build recipe.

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

## Commands: observed world root layout

The reference draws Commands at the upper right, below Network and beside the Help bar.
Each page has twelve rows. Reference rows have rounded button backgrounds and an arrow cursor.
Native uses a generic text list and `>` cursor. Row order alone does not close this visual difference.

Inside the recorded own-Mog-House fixture, reference row twelve changes from Map to Mog House; the November 4 native capture still showed Map. Later contextual routing is tracked under `7m8.30`.
The paired captures are under `artifacts/fidelity-survey-20261104/moghouse-root-context/`.
The later `viewhouse-inside-reference/` captures show root activation opening `myroom` at Storage; Escape restores the same Commands row.
This contextual model gap belongs to `7m8.30`; the world layout below does not cover every context.

Native sources below are relative to `kuluu-render-windows/src/hud/`, unless another crate is named.
Shared navigation still uses `kuluu/src/view_native/text_input/menu.rs`.
Feature input also has dedicated owners, including `TradeUiPlugin` and `MacroPlugins` (`MacroExecutionPlugin`, `MacroEditingPlugin`).

| Page / row | Reference label | Native surface and gap | Tracking / owner |
| --- | --- | --- | --- |
| 1 / 1 | Status | Partial: Profile, Job Levels, Combat/Craft Skills, Currencies, and Play Time paths exist; advanced cases remain open | `status_panel.rs`; `zdd.9` |
| 1 / 2 | Equipment | Implemented equipment grid, slot selection, equippable list | `equipment_screen.rs`, `item_ui.rs`; `7m8.26` |
| 1 / 3 | Magic | Flat spell list and dispatch exist; fresh paired evidence shows the eight-category reference selector is missing | `menu.rs`; `zdd.29`, `7m8.13` |
| 1 / 4 | Items | Implemented inventory, item context, quantity, use, move, and drop surfaces | `item_screen.rs`, `item_detail.rs`; `7m8.26` |
| 1 / 5 | Synthesis | Verified inert; reference opens empty crystal selector and History | `zdd.23.3` |
| 1 / 6 | Abilities | Action paths exist; native root combines actions instead of the six reference categories, including Job Traits | `menu.rs`; `zdd.29`, `7m8.13` |
| 1 / 7 | Party | Partial: observed submenu rows and help; rows are inert | `menu.rs`; `zdd.6`, `5te`, `5te.2` |
| 1 / 8 | Trade | NPC and player trade paths exist; recorded player exchanges matched bounded reference scenarios | `trade.rs`, native `TradeUiPlugin`; `zdd.21`, `1s7` |
| 1 / 9 | Search | Criteria shell exists; editors/queries are missing. Reference Name/Job/Level contracts include retained forms, empty results, and direct Job submission | `menu.rs`; `zdd.7` |
| 1 / 10 | Linkshell | Verified inert; reference opens empty equipment and inventory panes | `zdd.23.3` |
| 1 / 11 | Region Info | Verified inert; reference opens four map pages; Campaign populated data remains unverified | `zdd.23.4` |
| 1 / 12 | Map | Implemented bespoke map with commands, markers, Wide Scan, and Change Map | `map_screen.rs`; `7m8.20` |
| 2 / 1 | Missions | Live native activation remains inert; fresh reference covers seven category openings and one Add-ons arrow transition; mission details remain unobserved | `zdd.23`; shared routing `7m8.30` |
| 2 / 2 | Quests | Live native activation remains inert; fresh reference covers empty Completed lists and nested RoE browsing; objective activation remains unobserved | `zdd.23`; shared routing `7m8.30` |
| 2 / 3 | Key Items | Examine and seen-state match the recorded fixture; pane placement, retained Commands, category caption, and marker art differ | `menu.rs`, `key_item_detail.rs`, `key_items.rs`; `7m8.30.4` |
| 2 / 4 | View House | November 5 native storage trials open the provider-backed selector. Reference covers populated outside browsing and one inside-house coupon transfer. See [housing](feature-census-housing.json) | `zdd.23`; `zdd.2` historical observations |
| 2 / 5 | Bazaar | Verified inert own management; reference price-list and comment cancellation observed; other-player browsing exists separately | `bazaar_view.rs`; `zdd.23.4` |
| 2 / 6 | Macros | Partial: editor, field saving, button/line clipboard, and keyboard bar execution paths exist; remaining branches are scoped separately | `macro_menu.rs`, `macro_editor.rs`, native `MacroPlugins`; `zdd.20` |
| 2 / 7 | Config | Original category shell exists; Advanced opens native settings; enhanced composition adds Graphics inside Config | `menu.rs`, `command_menu.rs`; `rmo`, `7m8.14`, `7m8.16` |
| 2 / 8 | Help Desk | Verified inert; reference opens Q&A and informational Primer | `zdd.23.3` |
| 2 / 9 | Current Time | Implemented local time lines and clock toggle; matched activation trial remains open | `vana_clock.rs`, native dispatch |
| 2 / 10 | Communication | Partial: Emote List only; remaining reference branches unobserved | `menu.rs` |
| 2 / 11 | Shut Down | Implemented session request and optional enhanced countdown | `logout_countdown.rs`; `7m8.29` |
| 2 / 12 | Log Out | Implemented session request and optional enhanced countdown | session bridge; `7m8.29` |

Issue identifiers in tables omit the common `kuluu-next-` prefix.
Eight labels use a disabled fallback. Runtime routing checks the active provider before applying that fallback, including for View House.
Party actions and Search criteria remain unavailable. Some macro options remain unavailable; the editor and bar are implemented.
Do not count a visible row as a working capability.

## Submenus and editors

| Surface | Executable evidence | Native coverage / remaining gap |
| --- | --- | --- |
| Status categories | `artifacts/zdd9-status-20261030`, `artifacts/zdd92-currencies-20261030/findings.md`; paired native directories with matching prefixes | Profile and Job Levels exist. Combat/Craft Skills and zero-valued currency lists have paired evidence (`zdd.9.1/.2`). Magic Skill and Unity retain placeholders. Advanced dim rows, non-zero/capped skills, non-zero currencies, and the adjacent Status sidebar remain open (`zdd.9`). |
| Party | `09-party.png`, `artifacts/yxy-party-20261030` | Native submenu matches rows, help, initial row, wrap, and cancel. Row activation is unobserved and inert (`zdd.6`). |
| Player Search | `artifacts/cfv-search-20261030`; survey directories `search-reference`, `search-level`, `search-query-reference`, and `search-native` | The shell has 17 rows; native editors remain missing. Reference Name/Job queries, Level coupling, sampled bounds, and empty results are observed. Retained forms differ from submitted criteria. Other criteria, numeric variants, failures, result actions, and lifecycle remain open (`zdd.7`). |
| Macros | `artifacts/zdd8-macros-20261031/findings.md`, `artifacts/zdd84-ref-20261031/findings.md`; paired evidence in `zdd.8.1–.4` | Book Confirm opens the editor. Field editing/saving, button/line Copy/Paste/Delete, and keyboard bar execution have bounded evidence. Book management, set options, multi-line timing, substitutions, gamepad triggers, and lifecycle remain open (`zdd.20`). Quick-action Macros remains a separate unsupported route. |
| Original Config | `artifacts/rmo-config-20261030`, `artifacts/rmo1-native-20261030/config-sheet.png` | Original category ordering and help were implemented and compared under `rmo.1`. Current labels include Mouse/Cam. Native Advanced and Graphics settings do not establish original field behavior. Category controls and persistence retain separate acceptance (`rmo`, `lg9`). |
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
| Quick Commands list | `quick_commands.rs`, `world_commands.rs`, `commands_context.rs`; native `WorldCommandsPlugin`, `EngagedActionMenuPlugin` | One list for no target, a selected target, a fight, and a mount, with the Dismount confirmation. Rows per context are in `docs/quick-commands-observations.json`. `zdd.32.25`. |
| Passive/subtarget cursor | `input_mode.rs`, native targeting input | Owns pending action and return context; cancellation and target loss require matched cases. `7m8.12/.13`. |
| NPC dialog and choice grids | `dialog.rs`, native dialog input | Text, choices, grid cells, quantity, modal suppression. `7m8.4`, `8ig`; cutscene coordination in `7m8.25`. |
| Vendor shop | `shop.rs`, native `ShopUiPlugin` | Buy/sell and quantities exist. The prompt labels and Cancel defaults were corrected and paired-verified in `zdd.25`. Appraisal stages, picker retention, row visibility, layout, and broader acceptance remain open in `7m8.33` and `7m8.9.10`. |
| Delivery box | `delivery.rs`, session delivery flow | Modal/dismiss/reopen observed; adjacent panes, controls, and help differ (`7m8.9.8`). Moogle opening/parent parity and remaining sequencing stay unverified (`7m8.33`, `bls`). |
| Auction House | `auction.rs`, session auction flow | Categories/search, bids, sales, fees, history. Sell/Cancel and Sales Status submenu gaps: `7c0`, `dy6`. Quote identity and endpoint work: `ed7`, `xho`. Plugin owner: `7m8.2`. |
| Trade offer | `trade.rs`, native `TradeUiPlugin` | The former unconsumed-confirm defect was corrected. NPC interaction and player request/accept, gil/item offers, locking, completion, cancellation, and partner logout have scoped evidence. Stack counts, target-action variants, zone transitions, and packet timing remain limited; see `artifacts/zdd21-player-trade-20261031/findings.md` and `1s7`. |
| Check target | `check_view.rs` | Target equipment and View Wares entry. Complete unavailable/privacy/target-loss behavior unverified. |
| Browse bazaar | `bazaar_view.rs` | Wares, quantities, and exit path exist. This is distinct from own Bazaar management. |
| Full-screen map | `map_screen.rs`, minimap providers | Map commands, markers/editor, Wide Scan, Change Map, zoom, alternate floors. Optional enhanced radar/markers need explicit composition: `7m8.20`. |
| Death prompt | `death_prompt.rs` | Decision and countdown presentation need independent owners: `7m8.28`. |
| Fishing interaction | `self_fishing.rs`, native fishing input | Modal controls and result presentation; lifecycle and optional omission: `7m8.10`, `rdi`. |
| Logout/shutdown | session bridge, optional `logout_countdown.rs` | Decisions, authoritative countdown chat, and optional banner: `7m8.29`. Delivery-open shutdown remains `2yb`. |

## Persistent HUD and overlays

| Surface / position | Native owner | Reference coverage / configurable boundary |
| --- | --- | --- |
| Help, upper left | `MenuHelpBarPlugin`, `menu_help_bar.rs` | Caption placement and stable marquee have evidence. Six fresh/warmed reference traces account for extra delay through visible downloading frames. Native fresh-use and the earlier pointer branch remain open (`sfv4.3`); inline page help differs (`hspn`). |
| Network, upper right | `network_status.rs` | Framed during menus; unframed otherwise. q7y baseline has matched frames. |
| Commands, below Network | `menu.rs`, `command_menu.rs` | Two pages observed; row/button shape, font, cursor, and unavailable-state fidelity remain open. |
| Chat log/input, lower left | `chat_panel.rs`, `chat_input.rs` | Caret editing and HUD captures exist. Space/log visibility and local echo gaps remain `7ns`, `55j`. Plugin ownership: `7m8.7/.9`. |
| Solo/party, lower right | `party_frame.rs`, `panel_column.rs` | Reference Solo and real-party evidence exist. Readability/scaling/live-party acceptance remains `q7y.2`. Alternate layout/settings are enhancements. |
| Target/status stack | `target_panel.rs`, `status_ribbon.rs` | HUD captures cover selected target/Solo cases; effects, pet, long-name, and target-loss coverage remains partial. |
| Compass, clock, weather | `compass.rs`, `vana_clock.rs`, `weather_icon.rs` | Reference frames show compact lower-left widgets. Native minimap/clock composition differs. `7m8.20/.22`. |
| Nameplates and indicators | nameplate modules; target indicators | Shared data and selectable presentation: `7m8.18`, `7m8.12`. Font/texture provenance matters. |
| Casting Time | Optional native `cast_bar.rs` | The October baseline displays a compact upper-left gauge during Cure. Native baseline appearance and lifecycle need paired verification. See [Cure observations](feature-census-october-cure.json). |
| Treasure pool | `treasure_pool.rs` | Panel displays lot/pass state. Session commands exist. Player input and paired party behavior still require verification. |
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
| Agreement and transition | Reference agreement/lobby captures | Kuluu shows Accept and Decline only when `KULUU_SHOW_AGREEMENT=1`; Decline exits. It is off by default. |

Text-entry modernization remains `3g6`. Launcher composition remains `7m8.27`.
Hardware input recovery remains `3kw`; no connected-device verification is implied.

## Current command-menu composition

`CommandMenuPlugins` exposes `CommandMenuModelPlugin` through Bevy group composition.
It configures an immutable root model in `DynamicMenu` before startup.
Dynamic feature rows remain intact. Shared input, rendering, and feature extraction remain open under `7m8.30`.

The baseline model contains exactly the two observed twelve-row pages.
The enhanced model adds Graphics inside Config and build-gated Debug after the original root rows.
This preserves original root indices and separates the added Graphics entry from the observed command pages.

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
Composition and row-order checks do not establish missing feature behavior or transport fidelity.

## Historical validation

The October 28 HUD suite passed 393 tests; three GPU tests were excluded from that suite.
All 20 native menu tests passed. Three separate GPU capture runs passed and their menu frames were inspected.
Captures and source identities are under `artifacts/ui-inventory-20261028/`.

Those captures show twelve baseline rows per page and the earlier enhanced root Graphics entry.
That build omitted the `debug-menu` Cargo feature, so the Debug-enabled composition was not rendered.
They do not verify the current enhanced Config placement or later source changes.
Communication clipping and unsupported page-marker glyphs were corrected under `kuluu-next-q7y.12`.
Its closure records five inspected GPU menu variants. Reference font and title styling remain separate fidelity differences.

Existing native and reference clients were left untouched.
The executable rebuild was stopped before replacement; validation used the native library and offscreen rendering.
Paired live page acceptance closed under `dif` (2026-10-30). Broader routing extraction remains `7m8.30`.
