# PlayOnline message window: live stub observation

Serves `kuluu-next-7m8.27.24`, `.25` and `.26`. No Kuluu client was run, so no scorecard row moves.

## Evidence identity

- Reference: `build/reference-pol-stub` (`4cb22de1` plus `scripts/pol-stub/host64-pol-status-server.patch`), game 30261102_0, baseline, 1280x720, 15 FPS.
- Local server slot 1, character Surveythrr (ID and content ID 13, world 0). `pol_stub.py` was the only PlayOnline endpoint.
- Fixture: `artifacts/implement-ae58-w8/msg.json`, one type 1 message. Logs: `messages.jsonl` and `ref.log` in the same folder.
- The launch used a copy of the game folder with an empty `PlayOnlineViewer` folder beside it. The client writes message files there.
  With the default `--game`, those files go into the shared `build/game-installs/PlayOnlineViewer`.

## Request order (observed)

| Stub time | Request |
| --- | --- |
| 11.237 s | status, lobby |
| 11.640 s | msglist, cap 16 |
| 11.774 s | msgread, the listed header |
| 12.042 s | msgdelete, the same header |
| 32.644 s | status, character select |

- The order is msglist, msgread, msgdelete. All three run in the lobby, before the character select.
- The saved file is `pub/home00/msg/r/b/<96-character name>`. Its content is the 29 body bytes only.
- `contentlist` was not requested.

## Window (observed)

1. Main menu, second page, Communication ("Display the Friend List and the Emote List.").
2. Friend List ("Use the PlayOnline viewer's Friend List functions.").
3. The Friend List menu has three rows, each with an icon: To List ("Edit Friend List."), Messages ("View PlayOnline messages."), Online Stat. ("Change your online status.").
4. Messages opens the list at the top left, below the help bar. The Friend List menu stays open at the right with Messages lit.
   - The title box of the help bar becomes a box named Handle, with the handle name and `ID:00-0` on two lines.
   - The list has one red header row: From, To, Type, Date. The cursor is on the header row.
   - The help text is empty.
5. Enter on the header row of the empty list opened no other window.

In one frame, `friendlist_ref.png`, the Network window showed the PlayOnline logo, an envelope and a chat bubble. Later frames showed the Network values.
The rule is unknown: it can alternate, or it can end when a list opens.

## Not observed

Later result: `playonline-message-rows-implement-ae58-w19-20270102.md` gives the cause and the rows.

- Message rows. The list stayed empty, although the message file was present. The cause is unknown.
  The game code lists the received folder and has no receiver filter on this path, so a receiver ID mismatch is not the likely cause.
- Row order, type text, date form, the action menu, and the help text with rows.
- The chat lines. The reference port stubs slot 271, so it prints no Title or Message text (`docs/message-viewer-source-research-20261203.md`).

## Next check

Find why the directory job gives the list no entry: trace the results of slots 931, 930 and 291 when Messages opens.
Then repeat with three messages of different types, dates and senders, and equal body sizes.
