# HUD art register

This register records source consumers and replacement decisions for `kuluu-next-zqlo.2`.
It changes no client behavior and establishes no reference-fidelity acceptance.

The source audit used Kuluu commit `b80707e2ca45f7e5a6aeb425e5868e579cc36261` on 2026-11-14.
The shared checkout contained unrelated edits; none changed the render consumers listed here during inspection.
The reference pin was `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
No game files, reference settings, credentials, screenshots, or binary payloads were loaded for this documentation task.
Existing source comments identify some historical research sources; those comments do not establish canonical behavior evidence.

## Decision and provider contract

Interface glyphs and chrome require replacement (`needs-fix`).
Owned artwork may differ intentionally while preserving information, grouping, order, emphasis, and behavior.
Item, status, command, elemental, and map pictures remain game content (`intentional` exceptions).
The elemental-content exception and family boundaries are implementation judgments within the epic's direction.
Retaining content does not establish its licence for redistribution; this register imports no assets.

At the time of the audit, provider plugins and semantic art roles were design targets.
The baseline should select owned providers; DAT chrome remains an explicit comparison selection.
Consumers should request semantic roles, with exactly one provider for each exclusive role.
Art preparation must precede presentation, and profile/source teardown must invalidate owned entities and cached generations.
Existing feature owners keep input, timing, visibility, and state ownership.
The replacement Beads retain reference observation and paired-render acceptance.

## Changes since the audit

The baseline `HudArtPlugins` group selects `OwnedVectorArtPlugin` for shared side pointers, compact item-slot plates, exchange slots, exchange and Delivery buttons, gil coins, and network arrows.
For comparison, disable that constituent and add `ClientDatArtPlugin` to the group.
Both providers set `HudCursorArt`. Menu and item-list presenters retain focus, animation, and cleanup ownership.
The owned plate uses Bevy fill and borders. The comparison provider loads the client plate behind the item icon.

Trade and Delivery slots use a scalable bevel. Their presenters keep the focus, pointer, item, and count.
The exchange grid draws its OK and Cancel marks above captions in the licensed menu face.
Delivery action buttons use the same face with owned marks and captions.
Each fallback caption remains visible until its own art resolves.

The shared Current Gil and exchange headers use one rem-sized coin with a round Bevy border and a gold gradient.
The comparison provider replaces that face when the installed coin image resolves.

Network arrows use scalable geometry and the existing network status animation clock.
The comparison provider loads the installed arrow sprites. The presenter replaces its art on provider changes.

The engaged HP, MP and TP panel (`hud/combat_vitals_presentation.rs`) no longer reads client art.
It draws HUD text and the shared `hud::gauge` widget, so it left the lettering and gauge rows below.

## Baseline chrome audit (`kuluu-next-zqlo.3.14`)

`hud/chrome_audit.rs` runs the composed HUD under `HudArtPlugins` with a DAT root present.
It opens Commands, Status, Equipment, Items and Mog House, and records every `UiElementAtlas` lookup.
The only allowed lookups are retained content: the `menu    frames  ` day and element icons.
The audit found one leftover chrome consumer: the gil field cell (`MenuCellArt::GilField`, `numctrl`) in Trade and Delivery.
`load_menu_cell_art` now skips roles the owned provider does not draw unless `ClientDatArtPlugin` is selected.
Those cells keep their Bevy fill and border. The register rows above name `kuluu-next-zqlo.3` for the remaining chrome work.
Lettering lookups belong to `kuluu-next-zqlo.4`; none occurred in these windows.

## Size and source notation

`U` means static UI DAT IDs `13`, `39542`, `39551`, and `39560`, resolved through the selected `DatRoot`.
`UiElementAtlas::read_ui_dats` defines this set.
Historical paths include `ROM/0/13.DAT`, `ROM/119/51.DAT`, `ROM/280/15.DAT`, and `ROM/324/95.DAT`.
File IDs are the lookup contract; physical paths can change with an installation.
Catalogue art also qualifies static ID `1` and skin IDs `14..21`.
Its `SOURCES` and `SKINS` constants record accepted payload hashes.

For a composite, native size means each component's `uv_width × uv_height` texel crop.
Its authored draw size comes from component positions, not the crop or destination widget size.
These families have multiple sizes; a single fixed size would misdescribe them.
`ensure_texture_region` uses its explicit `[x, y, width, height]` crop.
Prepared paths can retain a whole texture and UVs instead of uploading cropped images.
The dimensions below describe the source contract, without claiming an unmeasured installation's actual dimensions.

## Interface replacement families

Paths in these tables are relative to `kuluu-render/src/`.
One replacement Bead can own several consumers of the same family.

| Family | Consumers and display location | DAT source and native size | Decision, role, and Bead |
| --- | --- | --- | --- |
| Actor lettering | `nameplate_icons.rs`, `nameplate_billboard.rs`; world name billboards | U, `font    fontshp`; per-glyph crop and component span minus one | Open-licence font; `FontRole::Name`; `kuluu-next-zqlo.1` |
| Actor and target identity markers | `nameplate_marker.rs`, `nameplate_icons.rs`, `nameplate_billboard.rs`, `hud/target_panel.rs`; overhead and target labels | U, `font    fontshp`, marker codes `0x8e..0xb1`; per-marker crop and span | Vector or higher-resolution redraw; `ArtRole::Marker`; `kuluu-next-zqlo.3` as the marker follow-up permitted by `kuluu-next-zqlo.1` |
| Ordinary catalogue text | `catalogue_art.rs`, `hud/catalogue_menu.rs`; magic/ability lists | ID 39542, qualified 1024×2048 `font    moji` payload; per-glyph UV cell and `ORDINARY_ADVANCES` | Open-licence font; `FontRole::Body`; `kuluu-next-zqlo.4` |
| Catalogue counters, status text, and captions | `catalogue_art.rs`, `hud/catalogue_menu.rs`; counters, categories, chat status/modes, context commands | `font    fontshp`, `font    font`, `menu    keytops3`, `windowps`, `comwin`; `font    font` sheet is validated as 256×256; variable crops | Open-licence fonts; `FontRole::{Body,Title,Number}`; `kuluu-next-zqlo.4` |
| Numeric HUD lettering | `original_numeric_art.rs`, `hud/casting_time.rs`, `hud/item_grid/count_art.rs`, `hud/equipment_screen/wardrobe_badges.rs`; countdowns, item stacks, wardrobe numbers | U, `font    fontshp`; numeric cells 16..25 and space 0; variable component crops; numeric advances 8 and space 3 | Open-licence font; `FontRole::Number`; `kuluu-next-zqlo.4` |
| Equipment and target raster captions | `hud/equipment_screen/captions.rs`, `hud/equipment_screen.rs`, `hud/target_panel.rs`; equipment titles and Locked label | U, `framesus`, `windowps`, `menu2fon`, `font`, `keytop`; variable cropped quads | Open-licence font; `FontRole::Title`; `kuluu-next-zqlo.4` |
| Window bodies and borders | `catalogue_art.rs`, `hud/catalogue_menu.rs`; list/category/confirmation/casting/quick/chat surfaces | Static IDs 1/39542, selected skins 14..21; `win00`, `frames`, `framesus`, `windowps`, `comwin`; `newtex`, `hfr1`, `corner`, `vfr1` textures; variable crops | Vector redraw; `ArtRole::PanelFrame`; `kuluu-next-zqlo.3` |
| Buttons, menu cells, quantity fields, and gil plate | `hud/menu_cell_art.rs`, `hud/trade.rs`, `hud/delivery.rs`, `hud/list_view/plates.rs`, `hud/gil_panel.rs`, `hud/item_grid/count_art.rs`; lists and transaction windows | U, `keytops3`, `numctrl`, `framesus`, `itemslot`; variable crops | Vector redraw; `ArtRole::{Button,PanelFrame}`; `kuluu-next-zqlo.3` |
| Help, event, and death prompt chrome | `hud/help_desk.rs`, `hud/event_query.rs`, `hud/death_prompt.rs`; choices, rules, bars, prompt pointers | U and catalogue preparation; `comwin`/`buttonto` and shared prepared components; variable crops | Vector redraw; `ArtRole::{Button,PanelFrame,ListCursor}`; `kuluu-next-zqlo.3` |
| List and equipment pointers | `hud/list_view.rs`, `hud/menu_cell_art.rs`, `hud/equipment_screen/reticle.rs`; cursor, scroll/quantity controls, equipment highlight | U, `anc_s`, `anc_equi`, `anc`, `gauge`, `keytops3`, `numctrl`; variable crops and rotated quads | Vector redraw; `ArtRole::{ListCursor,ScrollBar}`; `kuluu-next-zqlo.3`. The equipment reticle and grid plates (`keytops3` 51) draw owned nodes under `HudCursorArt::Owned`; wardrobe badges still load `framesus` (`kuluu-next-zqlo.3.9`) |
| Party pointers and invitation sign | `hud/party_frame.rs`; party rows and invitation state | U, `anc` cells 32×20; `keytops3` element 69, invitation cell 12×12 | Vector redraw under `HudCursorArt::Owned` in `hud/party_frame/owned_art.rs`; the sprites load only under `ClientDat`; `ArtRole::{ListCursor,MenuBadge}`; `kuluu-next-zqlo.3.7` |
| Detail and wardrobe badges | `hud/detail_badges.rs`, `hud/equipment_screen/wardrobe_badges.rs`; Rare/Ex/Alt and wardrobe frames | U, `windowps`, `framesus`/`itemslot`; variable crops; digits belong to typography | Vector redraw; `ArtRole::MenuBadge`; `kuluu-next-zqlo.3` |
| Vitals, target, and casting gauges | `hud/party_frame.rs`, `hud/target_panel.rs`, `hud/casting_time.rs`; HP/MP/TP, target, cast bar | U and catalogue preparations; `windowps`, `framesus`, `gauge`, `colorbal`; variable crops | Vector redraw; `ArtRole::Gauge`; `kuluu-next-zqlo.3` |
| World target arrow | `target_cursor.rs`; animated overhead target/subtarget cursor | U, `anc     anc_l`; per-frame component crops and authored bounds | Vector redraw; `ArtRole::TargetArrow`; `kuluu-next-zqlo.3`; behavior remains with `kuluu-next-5gx` |
| Network arrows | `hud/network_status.rs`; help-bar network readout | U, `menu    netmeter`, four phases; per-component crops | Baseline uses owned geometry; comparison uses client art. Healthy reference scope: `docs/network-arrows-november-observations.json`. |
| Compass rose and cardinal labels | `hud/compass.rs`; compass | U, `menu    compass`; rose element 0 and four cardinal elements; variable crops; cardinal widget size is 16 | Baseline draws an owned vector rose (ring, lens spikes, hub, north tinted) and `Text` cardinals; `menu    compass` loads only under `ClientDatArtPlugin`; `kuluu-next-zqlo.5` |

`OwnedVectorArtPlugin` is the target provider for every replacement row.
`ClientDatArtPlugin` is the explicit comparison provider.
Nameplate marker state selection stays separate from drawing its replacement artwork.
Raster text within a chrome composite belongs to typography, even when chrome and glyphs share one texture.

## Retained game-content families

| Family | Consumers and display location | DAT source and native size | Decision and reason |
| --- | --- | --- | --- |
| Item pictures | `hud/item_dat_root.rs`, `hud/item_ui.rs`; Items, equipment, auction, bazaar, check, shops, dialogs, delivery, trade, housing | `ItemTable`, IDs 73..77, 91, 55667..55671; graphic at item block offset `0x280`; decoded `GraphicImage.width × height` | Keep as game content; diverse item identity pictures make a vector redraw impractical. Higher-resolution originals need separate provenance and coverage. |
| Status pictures | `hud/status_ribbon.rs`; status ribbon and tooltip | ID 87, 640 blocks, stride `0x1800`, graphic offset `0x284`; decoded dimensions; HUD icon size 20 | Keep as game content; each picture identifies a status. Higher-resolution redraw is possible but requires a separate complete content decision. |
| Command, spell, and ability pictures | `catalogue_art.rs`, `hud/catalogue_menu.rs`; catalogue rows | Metadata ID 81 selects `magiconw` ID 39551 or `magico2w` ID 39560; per-element crops | Keep as game content; semantic command pictures remain distinct from surrounding text and chrome. A complete higher-resolution collection is separate work. |
| Day and elemental pictures | `hud/vana_clock.rs`, `hud/weather_icon.rs`, `hud/equipment_screen.rs`; day, weather, resistance indicators | U, `frames` elements 106+, `font    usgaiji` elements 0..7; per-element crops; day/weather widgets 14 | Keep as game content; shared elemental identities. Vector redraw is practical, but the epic retains these content symbols pending a separate decision. |
| Zone maps and route charts | `minimap/retail.rs`, `minimap/mod.rs`, `hud/map_screen.rs`, `hud/event_map_preview.rs`; minimap, full map, event preview | `MainDll::ZoneMapRecord.file_id`, resolved DAT's largest graphic; decoded dimensions; calibration uses a 512-unit texture basis | Keep as game content; maps encode authored terrain and routes. Higher-resolution maps need source, calibration, and coverage decisions. |

The retained content providers are existing caches and feature plugins, rather than the proposed chrome provider.
Job emblems have no separate HUD image loader in this audit; adding one requires an explicit content row and decision.
Name-color tables (`nameplate_color.rs`, `menu    ncol`) contain semantic colors, not bitmap artwork; retain their data contract.

## Existing owned and generated paths

`ui_font.rs`, `entity_typography.rs`, and `hud/typography.rs` use bundled DejaVu fonts.
Their asset sources are recorded in `kuluu-render/assets/fonts/SOURCES.md`.
These are reusable typography providers, not client font extraction paths.
`hud/chrome.rs` generates fill/scanline images; `hud/chat_input.rs` generates selection art.
`hud/item_ui.rs` generates a missing-icon checker, and `hud/status_ribbon.rs` generates a fallback pixel.
`minimap/topdown.rs` and `minimap/mod.rs` generate map targets and markers.
Those generated paths contain no additional client bitmap family.
`byte_space_ui.rs` and its oracle render prepared quads; they do not discover an additional artwork source.
Capture harness images and test render targets are verification surfaces, not game artwork.
The application icon and launcher brand/footer images are bundled application assets outside the in-game HUD.

## Grep coverage and acceptance

Run these searches from the repository root:

```sh
rg -l 'ffxi_dat::ui_element|UiElementAtlas|ItemIconCache|StatusIconCache|load_zone_map_image|decode_image|Image::from_buffer|image::load' kuluu-render/src kuluu/src --glob '*.rs'
rg -n 'ffxi_dat::(map_image|texture|item_dat)|scan_graphics|parse_graphic|Texture::|Image::new|include_bytes!' kuluu-render-windows/src/hud kuluu-render-windows/src/minimap kuluu-render-ui/src/ui_element_atlas.rs kuluu-render-ui/src/catalogue_art.rs kuluu-render-world/src/nameplate_icons.rs kuluu-render-world/src/nameplate_billboard.rs kuluu-render-ui/src/original_numeric_art.rs --glob '*.rs'
rg -n 'ensure_(element|texture|prepared|additive)|font    |menu    |anc     ' kuluu-render-windows/src/hud kuluu-render-ui/src/catalogue_art.rs kuluu-render-world/src/target_cursor.rs kuluu-render-world/src/nameplate_icons.rs kuluu-render-ui/src/original_numeric_art.rs --glob '*.rs'
```

The first search returned 61 files. The second returned 35 lines.
The third reconciles named groups and prepared/composite loads against the family rows.
Source reads followed aliases, cache uploads, prepared bindings, and catalogue publications; grep alone does not prove runtime reachability.

The following file list reconciles every first-search hit.
Files under `kuluu-render/src/` are shown relative to that directory:

```text
byte_space_ui.rs
byte_space_ui/bevy_phase_oracle.rs
catalogue_art.rs
lib.rs
minimap/retail.rs
nameplate_billboard.rs
nameplate_color.rs
nameplate_icons.rs
original_numeric_art.rs
target_cursor.rs
ui_element_atlas.rs
ui_element_atlas/layered.rs
ui_element_atlas/prepared.rs
ui_element_atlas/prepared/context.rs
hud/auction.rs
hud/bazaar_view.rs
hud/casting_time.rs
hud/casting_time/tests.rs
hud/catalogue_menu.rs
hud/check_view.rs
hud/compass.rs
hud/compass/tests.rs
hud/death_prompt.rs
hud/delivery.rs
hud/detail_badges.rs
hud/dialog.rs
hud/equipment_screen.rs
hud/equipment_screen/captions.rs
hud/equipment_screen/ordering.rs
hud/equipment_screen/reticle.rs
hud/equipment_screen/wardrobe_badges.rs
hud/event_map_preview.rs
hud/event_query.rs
hud/gil_panel.rs
hud/help_desk.rs
hud/item_dat_root.rs
hud/item_grid/count_art.rs
hud/item_screen.rs
hud/item_ui.rs
hud/list_view.rs
hud/list_view/plates.rs
hud/map_screen.rs
hud/menu_cell_art.rs
hud/mod.rs
hud/network_status.rs
hud/party_frame.rs
hud/quantity_capture.rs
hud/shop.rs
hud/status_ribbon.rs
hud/target_panel.rs
hud/trade.rs
hud/vana_clock.rs
hud/view_house.rs
hud/weather_icon.rs
```

The remaining six hits are outside that directory:

```text
kuluu/src/view_native/app_icon.rs
kuluu/src/view_native/launcher_ui/brand.rs
kuluu/src/view_native/launcher_ui/footer.rs
kuluu/src/view_native/text_input/catalogue_menu.rs
kuluu/src/view_native/text_input/mod.rs
kuluu/src/view_native/text_input/world_commands.rs
```

The last three are catalogue test registration or shared item-cache access, covered by the catalogue and item rows.
The first three are the application/launcher exclusions above.
Registration modules, cache adapters, and test-only hits introduce no additional artwork family.

Documentation acceptance requires complete search reconciliation, replacement Beads under `kuluu-next-zqlo`, and an explicit decision for each family.
It does not close any replacement, composition, licence-review, or paired-fidelity criterion.
