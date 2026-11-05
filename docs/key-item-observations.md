# Key-item examination and session ownership

## Recorded interaction

Cleanup, character 3 on account 1001, opened Permanent Key Items with six unseen job gestures.
Native source `18dcc493ce26821e7769f92eeff827c0fc5ba470` supplied the recorded native trial.
The later shop and party corrections changed no key-item runtime owner.

The reference pin was `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its executable SHA256 was `f864fbad908dc802aaafe1e501cce6a03b2ea14c912572684037002520606434`.
The game DLL SHA256 was `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
The muted baseline used retail install data, empty overrides, and 1280x720 output.
The 36 effective host graphics settings matched the preceding recorded baseline.
These identities establish observations from this port configuration, rather than universal retail provenance.

The native and reference trials started with byte-identical character state.
Both examine prompts showed Yes followed by No, selecting Yes initially.
Declining warrior retained its unseen state.
Opening warrior's detail showed its DAT description, then Escape returned to the same list row.
The list then showed warrior as seen.
Hovering and declining monk retained its unseen state.
Both clients persisted exactly one changed bit: byte 473 changed from 0 to 4 in the 1024-byte key-item blob.
Both processes exited normally, and each trial restored the original opaque blob and tracked position exactly.

Evidence and comparison limits remain under `artifacts/input-acceptance-20261105/keyitems/`.
The reference uses a large or small marker; native uses a `(new)` suffix.
The native right-side pane also differs from the reference upper-left pane in geometry, typography, category placement, and colour.
Exact packet counts, publication timing, and long descriptions were not compared.

## Native session contract

KeyItemsUiPlugin owns viewed IDs, mark-seen submission, retry, and application-phase cleanup.
The session layer owns authoritative character state and packet encoding.
Viewed IDs from one character must never enter the next character's command channel.

The installed-plugin integration check opens character A's detail, leaving its viewed ID pending.
It closes A's command receiver and performs the actual InGame-to-Launcher state transition.
The plugin drains pending IDs and removes examine/detail panes.
The check replaces the snapshot identity and command channel, then re-enters InGame for character B.
No old ID is sent; examining and closing B's detail sends only B's ID.
This checks the native host session contract without inventing an equivalent reference login mechanism.
It supplements the live interaction trial; it does not establish a rendered account-switch or forced-disconnect comparison.

## Zone interruption

Fresh sequential native and reference trials reused Cleanup's original fixture and the identities recorded above.
The native executable SHA256 was `92cb276b3aaf5bbf4c476a30c4cf3160558134807690d7575026ddcc31c46f2d`, built from source `a1997618c57a56b2cc053eca3c92f658400211bb`.
The reference effective settings again matched all 36 recorded baseline values.
Temporary GM5 enabled the LSB setup command `!pos -12.922 -0.199 79.869 231`.
This command forced a real zone reload from an open examine confirmation, then from an open warrior detail.
It supplies server setup evidence, rather than original-game command provenance.

After each transition settled, the reference showed the world with all menus closed.
Native removed the confirmation or detail but retained the parent Key Items list.
Reopening the reference root selected Status; broader cursor retention remains untested.
Confirmation interruption left warrior unseen in both clients.
Detail interruption left warrior seen in the reference and unseen in native.
The reference persisted exactly the same single seen bit as the ordinary detail-close case.
Native persisted no key-item changes in this interruption case.
These results do not establish the reference's exact publication time or packet count.

Both clients exited normally; each trial restored the original key-items, GM level, and pose exactly.
Inventory remained unchanged.
Ordered inputs, settled frames, hashes, and comparison limits are in `artifacts/input-acceptance-20261105/keyitems/lifecycle-reference/observable-spec.json`.
The transient Downloading Data frame is excluded from settled-result comparisons.

The scoped cleanup correction now clears the entire menu stack when zoning interrupts confirmation or detail.
An explicit schedule dependency samples viewed IDs before closing the stack.
The corrected executable SHA256 is `e19e0d945185a8b9df159b74184030956223740ad291d2184fbe6888a8dd7568`.
A matched native replay returned to the world after both actual zone reloads; confirmation alone retained warrior's unseen state.
All 898 native library tests and strict Clippy passed.
Plugin omission and unrelated-menu checks also passed.
The trial exited normally and restored the original fixture exactly.

Interrupted-detail persistence remains incorrect.
The diagnostic log records mark-seen being skipped because the new session's key-item table had not arrived.
The UI had already retired the queued request.
Root cursor retention also differs and remains outside this pane-cleanup correction.
Corrected trial evidence is in `artifacts/input-acceptance-20261105/keyitems/corrected-zone-native/validation.json`.
