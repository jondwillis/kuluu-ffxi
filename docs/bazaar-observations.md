# Own bazaar: Set Prices and Edit Comment

## Recorded baseline

These observations come from survey trials on Beads `kuluu-next-rutj`.
Trials ref-sh3 and ref-sh21 used reference pin `4cb22de`, game `30261102_0`, and the launcher baseline profile at 1280x720.
Trial w9 of session survey-61fc repeated Set Prices on a fresh character with the same identities.
Frames and notes stay under `artifacts/parity-survey-20261111/` and `artifacts/parity-survey-61fc/w9/`.

## Side menu

Root menu page 2 has a Bazaar row.
Its help bar title is "Set Bazaar" and its line is "Select merchandise from your inventory to place on sale in your bazaar."
Enter replaces the Commands list with a side menu titled "Bazaar".
The side menu holds "Set Prices" and "Edit Comment".
Their help lines are "Select merchandise to put on sale and set its unit price." and "Edit the message in your comment box."
The help bar title stays "Set Bazaar" on every Bazaar page.

## Set Prices

Set Prices lists the whole inventory in bag order at the upper left.
Equipped gear and New Linkshell are dim; other items are bright.
A Current Gil box and the item card stand below the list.
The help line is "Set the going price of merchandise in your bazaar."

Enter on a bright row shows the price control in place of the item card.
The control reads `All < 0 G > 0`, with plus and minus arrows on the number and `/99,999,999 G` below it.
Up adds 1 gil.
Enter then shows a vertical Sell and Cancel menu above the log, with the cursor on Cancel.
Cancel leaves the price unset.
After Sell, the row shows the price at its right, such as "3 G".
The server row then has `char_inventory.bazaar` set to that price.
The Bazaar side menu stays drawn at the upper right while Set Prices is open, with the cursor colour on Set Prices and no pointer.
The party panel draws no bag icon beside the seller's name; see "Seller markers" below.
When another player opens the wares, the seller's log shows "Name begins to browse the merchandise in your bazaar."

## Seller markers

Trial ref-a of session implement-c9e1-bazaar2 used the same pin and game as above, at 1280x720 with matching baseline settings.
Surveytwor set Apple Pie to 3 G and left the menus, and the server row had bazaar = 3.
A Kuluu observer in the same party then reached View Wares on that seller, so the open-bazaar flag was set.
The reference Solo panel and the two-member Party panel show no bag icon beside the seller's name (frames in `artifacts/implement-c9e1-bazaar2/s5.png` and `inv2.png`).
An earlier note that the panel shows a bag icon had no frame behind it; frames sh3-90 and w9 bz9, bz12 and bz13 show none.
The nameplate keeps the red "?" marker; its priority is tracked on `kuluu-next-fk50.10`.

## Edit Comment

Edit Comment opens a three-line box above the log, at the lower left, with a bar caret.
The help line is "Edit the message in your comment box. Three lines of up to 40 letters per line are available."
Typed letters show at once. Enter moves the caret to the next line.
Escape closes the box, keeps the text, and returns to the Bazaar side menu.
The server stored "Survey goods" padded with spaces to 120 characters in `char_stats.bazaar_message`.

## Wire contract

The packet layouts follow the LandSandBoat server structures, which cite atom0s XiPackets.
Kuluu encodes them directly as an interoperability contract.

- c2s 0x10B `GP_CLI_COMMAND_BAZAAR_CLOSE`: `AllListClearFlg` u32, always 0. Sent on entry to Set Prices.
- c2s 0x10A `GP_CLI_COMMAND_BAZAAR_ITEMSET`: slot u8, padding u8[3], price u32. Price 0 takes the item off sale.
- c2s 0x109 `GP_CLI_COMMAND_BAZAAR_OPEN`: header only. Sent on exit from Set Prices with at least one priced item.
- c2s 0x0DE `GP_CLI_COMMAND_INSPECT_MESSAGE`: message u8[123], padding u8. The server keeps 120 bytes.
- s2c 0x020 `GP_SERV_COMMAND_ITEM_ATTR` carries the slot's price.

The server rejects 0x10A unless 0x10B came first.
The reference packet order was not captured; the entry and exit packets follow the server contract.

## Not observed

- Down, Left, and Right in the price control, and typed digits.
- The price of a stack, removal of a price, and Enter on a priced row.
- Enter on a dim row, and Up or Down on the side menu.
- Enter on the third comment line, Backspace in the comment box, and the box's starting text.
- The seller's log line after a purchase.
