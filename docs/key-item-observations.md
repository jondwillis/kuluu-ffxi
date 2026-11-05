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
