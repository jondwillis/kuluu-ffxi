# HUD absolute nodes in kuluu-render-windows (kuluu-next-eww3.11)

Static reading of source at 43b68aa97, test modules excluded. Line numbers are of that commit.
No build or client launch was run.

Classes:

- **decoration**: over a panel or inside one component (frame layers, rules, title straddle, cursor, pointer, badge, count, gauge fill, art layer, map or world marker, cover).
- **screen anchor**: the place of a window, prompt or debug overlay on the screen or beside its parent window.
- **content placement**: rows, columns, labels or values placed by offsets. These move to flex or grid.

Totals: 251 nodes; 193 decoration, 49 screen anchor, 9 content placement.
The count of 251 includes minimap and debug nodes that the Bead's figure of about 141 did not.

## The Items list over the detail title

The overlap of the epic's 2026-11-27 comment is not from any node below.
`HudRegion::LeftStack` grows down and `HudRegion::LowerLeft` grows up in the same grid cell
(kuluu-render-ui/src/ui_layout.rs), so neither moves the other. At UI Scale 2 and 1280x720 the
layout is 640x360 points, which is too short for the list, the card and the chat log. It needs a
region rule, not a node conversion, and is filed as its own child Bead.

A node built by a helper function counts once, at the helper.

## Table

Paths are relative to kuluu-render-windows/src.

| file | line | class | replacement |
|---|---|---|---|
| hud/alter_ego_panel.rs | 130 | screen anchor |  |
| hud/auction.rs | 1642 | decoration | reclassified: the empty-list line covers the drawn slot rows; in flow it would push them down |
| hud/automaton_equipment.rs | 791 | content placement | CONVERTED (kuluu-next-eww3.16): a title line with the icons at its end |
| hud/blacklist.rs | 78 | screen anchor |  |
| hud/blacklist.rs | 109 | screen anchor |  |
| hud/cast_bar.rs | 109 | screen anchor |  |
| hud/casting_time.rs | 221 | decoration |  |
| hud/catalogue_menu.rs | 529 | decoration |  |
| hud/catalogue_menu.rs | 570 | decoration |  |
| hud/catalogue_menu.rs | 594 | decoration |  |
| hud/chat_input.rs | 234 | decoration |  |
| hud/chat_mode_label.rs | 77 | screen anchor |  |
| hud/chat_panel.rs | 2684 | screen anchor |  |
| hud/check_view.rs | 442 | decoration |  |
| hud/chocobet.rs | 203 | decoration |  |
| hud/chocobet.rs | 218 | decoration |  |
| hud/chrome.rs | 382 | decoration |  |
| hud/chrome.rs | 815 | decoration |  |
| hud/chrome.rs | 835 | decoration |  |
| hud/chrome.rs | 1036 | decoration |  |
| hud/chrome.rs | 1146 | decoration |  |
| hud/chrome.rs | 1168 | decoration |  |
| hud/chrome.rs | 1213 | decoration |  |
| hud/chrome.rs | 1228 | decoration |  |
| hud/chrome.rs | 1300 | decoration |  |
| hud/compass.rs | 103 | decoration |  |
| hud/compass.rs | 189 | decoration |  |
| hud/compass.rs | 343 | decoration |  |
| hud/config_page/keyboard_preview.rs | 98 | screen anchor |  |
| hud/config_page/keyboard_preview.rs | 118 | decoration |  |
| hud/config_page/list_presenter.rs | 334 | decoration |  |
| hud/config_submenu/presenter.rs | 418 | decoration |  |
| hud/conquest_presenter.rs | 459 | decoration |  |
| hud/conquest_presenter.rs | 479 | decoration |  |
| hud/conquest_presenter.rs | 967 | decoration |  |
| hud/currencies.rs | 149 | screen anchor |  |
| hud/death_prompt.rs | 158 | screen anchor |  |
| hud/delivery.rs | 1116 | decoration |  |
| hud/delivery.rs | 1143 | decoration |  |
| hud/delivery.rs | 1259 | decoration |  |
| hud/detail_badges.rs | 204 | content placement | badges over the title, with manual title-width subtraction: a flex title row, title `flex_grow`, fixed badge slot |
| hud/diagnostics.rs | 117 | screen anchor |  |
| hud/emote_list.rs | 252 | decoration |  |
| hud/entity_hover_card.rs | 70 | screen anchor |  |
| hud/equip_set/view.rs | 197 | screen anchor |  |
| hud/equip_set/view.rs | 203 | screen anchor |  |
| hud/equip_set/view.rs | 315 | decoration |  |
| hud/equip_set/view.rs | 334 | screen anchor |  |
| hud/equip_set/view.rs | 349 | decoration |  |
| hud/equipment_screen.rs | 446 | decoration |  |
| hud/equipment_screen.rs | 464 | decoration | reclassified: a badge on the header slot plate, stacked over it; in flow it would move the title |
| hud/equipment_screen.rs | 528 | decoration |  |
| hud/equipment_screen.rs | 628 | decoration |  |
| hud/equipment_screen.rs | 730 | decoration |  |
| hud/equipment_screen/captions.rs | 145 | decoration |  |
| hud/equipment_screen/captions.rs | 159 | decoration |  |
| hud/equipment_screen/cell_plates.rs | 59 | decoration |  |
| hud/equipment_screen/reticle.rs | 64 | decoration |  |
| hud/equipment_screen/reticle.rs | 133 | decoration |  |
| hud/equipment_screen/reticle/owned.rs | 25 | decoration |  |
| hud/equipment_screen/reticle/owned.rs | 37 | decoration |  |
| hud/equipment_screen/wardrobe_badges.rs | 97 | decoration |  |
| hud/equipment_screen/wardrobe_badges.rs | 112 | decoration |  |
| hud/event_item_help.rs | 164 | decoration |  |
| hud/event_map_preview.rs | 422 | decoration |  |
| hud/event_map_preview.rs | 460 | decoration |  |
| hud/event_map_preview.rs | 503 | decoration |  |
| hud/event_map_preview.rs | 550 | decoration |  |
| hud/event_map_preview.rs | 580 | decoration |  |
| hud/event_picture.rs | 276 | decoration |  |
| hud/event_picture.rs | 293 | decoration |  |
| hud/event_query.rs | 390 | content placement | CONVERTED (kuluu-next-eww3.13): a flex column of title and rows; the `at` helper now places only the pointer (decoration) |
| hud/event_query.rs | 581 | decoration |  |
| hud/event_subtitle.rs | 77 | screen anchor |  |
| hud/exchange_panes.rs | 62 | screen anchor |  |
| hud/exchange_panes.rs | 145 | decoration |  |
| hud/fish_ranking.rs | 225 | content placement | CONVERTED (kuluu-next-eww3.11): grid columns per row |
| hud/fish_ranking.rs | 256 | content placement | CONVERTED (kuluu-next-eww3.11): grid column behind the rank |
| hud/friend_list.rs | 250 | screen anchor |  |
| hud/friend_list.rs | 278 | screen anchor |  |
| hud/friend_list.rs | 348 | decoration |  |
| hud/friend_list.rs | 580 | decoration |  |
| hud/gauge.rs | 338 | decoration |  |
| hud/gauge.rs | 375 | decoration |  |
| hud/graphics_debug.rs | 43 | screen anchor |  |
| hud/graphics_debug.rs | 259 | screen anchor |  |
| hud/help_desk.rs | 73 | decoration |  |
| hud/help_desk.rs | 329 | decoration |  |
| hud/help_desk.rs | 355 | decoration |  |
| hud/help_desk_list.rs | 574 | decoration |  |
| hud/help_desk_list.rs | 585 | decoration |  |
| hud/help_desk_list.rs | 706 | decoration |  |
| hud/help_desk_list.rs | 729 | decoration |  |
| hud/help_desk_page.rs | 352 | decoration | reclassified: a zoomed art layer in a clipped full screen, placed by the view; there is no heading sibling |
| hud/item_grid.rs | 180 | decoration |  |
| hud/item_grid/count_art.rs | 136 | decoration |  |
| hud/item_grid/count_art.rs | 153 | decoration |  |
| hud/item_screen.rs | 1005 | decoration |  |
| hud/link_menu.rs | 323 | screen anchor |  |
| hud/linkshell.rs | 561 | screen anchor |  |
| hud/linkshell.rs | 620 | decoration |  |
| hud/linkshell.rs | 663 | decoration |  |
| hud/linkshell.rs | 689 | decoration |  |
| hud/linkshell.rs | 727 | decoration | reclassified: it shares the row icon slot with the held-item icons, which are overlays in the row leading inset |
| hud/linkshell.rs | 1108 | screen anchor |  |
| hud/linkshell_concierge.rs | 109 | screen anchor |  |
| hud/linkshell_concierge.rs | 143 | screen anchor |  |
| hud/list_view.rs | 193 | decoration |  |
| hud/list_view.rs | 261 | decoration |  |
| hud/list_view.rs | 275 | decoration |  |
| hud/list_view.rs | 305 | decoration |  |
| hud/list_view.rs | 444 | decoration |  |
| hud/list_view.rs | 623 | decoration |  |
| hud/list_view.rs | 705 | decoration |  |
| hud/list_view.rs | 769 | decoration |  |
| hud/list_view/plates.rs | 58 | decoration |  |
| hud/list_view/plates.rs | 69 | decoration |  |
| hud/list_view/plates.rs | 268 | decoration |  |
| hud/log_view.rs | 309 | decoration |  |
| hud/log_view.rs | 325 | decoration |  |
| hud/logout_countdown.rs | 175 | screen anchor |  |
| hud/macro_bar.rs | 474 | screen anchor |  |
| hud/macro_editor.rs | 338 | screen anchor |  |
| hud/map_party_markers.rs | 349 | decoration |  |
| hud/map_screen.rs | 1178 | decoration |  |
| hud/map_screen.rs | 1191 | decoration |  |
| hud/map_screen.rs | 1204 | decoration |  |
| hud/map_screen.rs | 1226 | decoration |  |
| hud/map_screen.rs | 1241 | decoration |  |
| hud/map_screen.rs | 1256 | decoration |  |
| hud/map_screen/marker_menu.rs | 66 | decoration |  |
| hud/map_screen/marker_menu.rs | 95 | screen anchor |  |
| hud/map_screen/no_map_stamp.rs | 27 | decoration |  |
| hud/map_screen/placed_marker.rs | 43 | decoration |  |
| hud/map_screen/placed_marker.rs | 68 | decoration |  |
| hud/map_screen/placed_marker.rs | 89 | decoration |  |
| hud/map_screen/placed_marker.rs | 112 | decoration |  |
| hud/map_screen/self_marker.rs | 72 | decoration |  |
| hud/map_screen/self_marker.rs | 89 | decoration |  |
| hud/map_screen/self_marker.rs | 99 | decoration |  |
| hud/map_screen/self_marker.rs | 120 | decoration |  |
| hud/map_screen/self_marker.rs | 133 | decoration |  |
| hud/map_screen/widescan_dots.rs | 147 | decoration |  |
| hud/map_teleport_markers.rs | 205 | decoration |  |
| hud/map_teleport_markers.rs | 469 | decoration |  |
| hud/menu_cell_art.rs | 196 | decoration |  |
| hud/menu_cell_art.rs | 286 | decoration |  |
| hud/menu_cell_art.rs | 379 | decoration |  |
| hud/menu_cell_art.rs | 393 | decoration |  |
| hud/menu_cell_art.rs | 530 | decoration |  |
| hud/menu_cell_art.rs | 632 | decoration |  |
| hud/menu_cell_art.rs | 657 | decoration |  |
| hud/menu_cell_art.rs | 676 | decoration |  |
| hud/menu_cell_art.rs | 708 | decoration |  |
| hud/menu_cell_art/button.rs | 143 | decoration |  |
| hud/menu_cell_art/button.rs | 169 | decoration |  |
| hud/menu_cell_art/owned.rs | 92 | decoration |  |
| hud/menu_field.rs | 180 | decoration |  |
| hud/menu_help_bar.rs | 305 | decoration |  |
| hud/menu_list.rs | 114 | decoration |  |
| hud/menu_list.rs | 1859 | decoration |  |
| hud/menu_list/row_badge.rs | 30 | decoration |  |
| hud/menu_list/slot_pill.rs | 183 | decoration |  |
| hud/menu_list/slot_pill.rs | 201 | decoration |  |
| hud/mesh_debug.rs | 28 | screen anchor |  |
| hud/mog_mannequin.rs | 175 | decoration |  |
| hud/mog_mannequin.rs | 197 | decoration |  |
| hud/mog_mannequin.rs | 251 | decoration |  |
| hud/network_status.rs | 158 | decoration |  |
| hud/network_status.rs | 318 | decoration |  |
| hud/network_status.rs | 368 | decoration |  |
| hud/network_status.rs | 405 | decoration |  |
| hud/network_status.rs | 422 | decoration |  |
| hud/network_status.rs | 434 | decoration |  |
| hud/network_status.rs | 641 | decoration |  |
| hud/party_frame.rs | 353 | decoration |  |
| hud/party_frame.rs | 400 | decoration |  |
| hud/party_frame.rs | 1195 | content placement | CONVERTED (kuluu-next-eww3.15): a grid line shared with the MP gauge (MP, not HP) |
| hud/party_frame.rs | 1209 | content placement | CONVERTED (kuluu-next-eww3.15): the same grid line |
| hud/party_frame/owned_art.rs | 37 | decoration |  |
| hud/party_frame/owned_art.rs | 83 | decoration |  |
| hud/party_frame/pick_columns.rs | 28 | decoration |  |
| hud/party_frame/pick_columns.rs | 44 | decoration |  |
| hud/pet_gauge.rs | 47 | screen anchor |  |
| hud/phrase_picker.rs | 59 | screen anchor |  |
| hud/pixel_shape.rs | 30 | decoration |  |
| hud/player_search.rs | 671 | screen anchor |  |
| hud/pool_marker.rs | 58 | decoration |  |
| hud/pool_marker.rs | 69 | decoration |  |
| hud/progression_panel.rs | 404 | screen anchor |  |
| hud/progression_panel.rs | 492 | decoration |  |
| hud/quest_journal.rs | 410 | screen anchor |  |
| hud/quest_journal.rs | 614 | decoration |  |
| hud/quest_journal.rs | 774 | decoration |  |
| hud/quick_commands.rs | 110 | screen anchor |  |
| hud/region_maps.rs | 465 | decoration |  |
| hud/region_maps.rs | 477 | decoration |  |
| hud/row_options.rs | 231 | screen anchor |  |
| hud/search_comment.rs | 340 | decoration |  |
| hud/self_fishing.rs | 182 | screen anchor |  |
| hud/self_fishing.rs | 230 | screen anchor |  |
| hud/software_keyboard/view.rs | 122 | screen anchor |  |
| hud/speaker_panel.rs | 193 | decoration |  |
| hud/stack_count.rs | 230 | decoration |  |
| hud/stair_debug.rs | 18 | screen anchor |  |
| hud/status_ribbon.rs | 328 | decoration |  |
| hud/synthesis.rs | 795 | decoration |  |
| hud/synthesis.rs | 805 | decoration |  |
| hud/synthesis.rs | 814 | decoration |  |
| hud/synthesis.rs | 825 | decoration |  |
| hud/synthesis.rs | 895 | decoration |  |
| hud/target_panel.rs | 178 | decoration |  |
| hud/target_panel.rs | 530 | decoration |  |
| hud/target_panel.rs | 546 | decoration |  |
| hud/target_panel.rs | 567 | decoration |  |
| hud/target_panel.rs | 594 | decoration |  |
| hud/target_panel.rs | 623 | decoration | reclassified: the lock tag lies over the frame foot and HP row by intent; in flow it would grow the panel on lock and move the party frames |
| hud/trade.rs | 887 | content placement | CONVERTED (kuluu-next-eww3.15): a flex column of three lines |
| hud/trade.rs | 914 | decoration |  |
| hud/trade.rs | 1003 | decoration |  |
| hud/trade.rs | 1070 | decoration |  |
| hud/trade.rs | 1098 | decoration |  |
| hud/trade.rs | 1128 | decoration | reclassified: the owned counter chrome (well and arrows), the art layer that stands in for the moneyctr sprites behind the text |
| hud/trade.rs | 1140 | decoration |  |
| hud/trade.rs | 1267 | decoration |  |
| hud/treasure_pool.rs | 69 | screen anchor |  |
| hud/treasure_roll.rs | 59 | decoration |  |
| hud/treasure_roll.rs | 73 | decoration |  |
| hud/treasure_window.rs | 180 | screen anchor |  |
| hud/trust_ascension_panel.rs | 171 | screen anchor |  |
| hud/unity_info.rs | 328 | screen anchor |  |
| hud/unity_info.rs | 550 | decoration |  |
| hud/unity_info.rs | 574 | content placement | CONVERTED (kuluu-next-eww3.16): a leading flex column in each setting row |
| hud/vanabout_detail.rs | 350 | screen anchor |  |
| hud/vanabout_list.rs | 476 | screen anchor |  |
| hud/vanabout_list.rs | 639 | decoration |  |
| hud/vanabout_list.rs | 664 | decoration |  |
| hud/vanabout_list.rs | 748 | decoration | reclassified: the gauge straddles the row lower edge under the name; a column would narrow the name |
| hud/vanabout_list.rs | 763 | decoration |  |
| hud/view_house.rs | 364 | screen anchor |  |
| hud/weather_icon.rs | 140 | decoration |  |
| hud/weather_icon.rs | 165 | decoration | reclassified: icons over the compass art upper edge, outside the panel box |
| hud/weather_icon.rs | 269 | decoration |  |
| hud/window_effect.rs | 271 | decoration |  |
| hud/window_effect.rs | 284 | decoration |  |
| hud/yes_no_prompt.rs | 75 | screen anchor |  |
| minimap/mod.rs | 251 | decoration |  |
| minimap/mod.rs | 263 | decoration |  |
| minimap/mod.rs | 278 | decoration |  |
| minimap/overlay.rs | 239 | decoration |  |
| minimap/overlay.rs | 607 | decoration |  |
