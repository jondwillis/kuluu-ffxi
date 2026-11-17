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
The reference packet order is recorded in "Price control keys" and "Packet order" below.

## Price control keys

Trials r1 and r2 of session implement-c9e1-bzprice used pin `4cb22de`, game `30261102_0`, the launcher baseline profile (`effective-settings.json` matched) and 1280x720.
The reference had Shadecheck at S. San d'Oria with a stack of 12 Potions (slot 9).
Frames, the packet list and the driver are in `artifacts/implement-c9e1-bzprice/`.

The price control works on one digit at a time.
A digit cursor, drawn in orange, starts on the ones digit each time the control opens.
- Up adds 10^p gil and Down subtracts 10^p, where p is the cursor digit. The value stays within 0 to 99,999,999.
  Up past the maximum and Down below zero change nothing; a step that would go below zero does not floor to zero (5 gil with the cursor on tens stays 5).
- Left moves the cursor one digit up. Right moves it one digit down.
  The box shows leading zeros up to the cursor digit: "05" with the cursor on tens, "00,000,000" with it on the highest of eight digits.
- Left on the highest digit sets the value to 99,999,999 (the "All" label) and keeps the cursor there.
- Right on the ones digit sets the value to 0 (the label beside the right arrow) and keeps the cursor on ones.
- Typed digits, numpad digits, Backspace and Delete do nothing, as text input events or as key events.
- Escape returns to the list, drops the value, and sends nothing.
- Enter on a priced row opens the control at its current price, and the row's price shows in the cursor colour while the control is open.
- Enter at a value above 0 shows Sell and Cancel (cursor on Cancel). The gil box is hidden then, and the item card stays.
  Escape in that menu returns to the list and sends nothing.
- Enter at a value of 0 sets no price and removes the row's price at once, with no Sell and Cancel menu. The row's price disappears.
- A stack is priced per unit: Potion x12 at 3 G shows "3 G" on its row, with no total or quantity, and the server row holds bazaar = 3.
- Enter on a dim row (equipped gear, New Linkshell) does nothing: no control, no packet.
- The list cursor starts on the first row each time Set Prices opens.
  The group "All < N G > 0" starts at the left of the box with "/99,999,999 G" under it.

## Packet order

Observed with a passive packet_out listener (`packets.txt`). Header bytes are id and size words.
- Entering Set Prices sends 0x10B once, with AllListClearFlg 0, before any row is chosen. Entering the Bazaar side menu sends nothing.
- Sell sends 0x10A: slot 9, price 3 for the stack. Opening the control or Cancel sends nothing.
- Removing a price sends 0x10A with the slot and price 0, in place of 0x10A with a price.
- Leaving Set Prices with Escape sends 0x109 once when at least one row still has a price, and nothing when none has.
- Entering Set Prices again sends 0x10B again.
- Closing Edit Comment with Escape sends one 0x0DE of 128 bytes. Enter between lines sends nothing.
  Each of the three lines is padded with spaces to 40 characters, and the server stored these 120 bytes.
- One removal run sent the 0x10A with price 0 twice, 0.41 s apart. Another run sent it once. The cause is unknown and the repeat is not copied.

## Edit Comment keys

- The box starts empty when no message is stored. Reopened, it shows the stored lines with the caret at the end of line 1.
- Enter on line 3 does nothing: the caret stays at the end of line 3.
- Backspace deletes the letter before the caret. At the start of a line it does nothing and does not join lines.

## Not observed

- Up or Down on the side menu.
- The seller's log line after a purchase.
- The reason for the doubled removal packet.
