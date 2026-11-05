# Party membership and breakup

## Evidence identity

The paired trial used Cleanup, character 3 on account 1001, in native Kuluu.
Readability, character 6 on account 1003, used the executable reference.
Both started solo in Northern San d'Oria, with their existing positions, inventory, and GM0 state.

The reference pin was `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its executable SHA256 was `f864fbad908dc802aaafe1e501cce6a03b2ea14c912572684037002520606434`.
The game DLL SHA256 was `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
The muted baseline used retail install data, empty overrides, and 1280x720 output.
The 36 effective host graphics settings matched the preceding recorded baseline.
This identifies observed port behavior; it does not establish every feature's retail provenance.

The native executable SHA256 was `8412a66532f8dc0c77f858b8734228014eceac69a2b714e28e147d607cbf85bb`.
Its affected party sources match commit `23b9975`.
Native used 1280x720 logical output, UI scale 1, and private Low graphics settings.
Evidence, ordered native input, reference input order, inspected frames, and cleanup records remain under `artifacts/input-acceptance-20261105/party/`.

## Observed transitions

Reference invited Cleanup twice, using `/pcmd add Cleanup`.
Native declined the first invitation through typed `/decline`, then accepted the second through typed `/join`.
Both clients displayed the two-member party.
Native `/pcmd leave` returned Cleanup to Solo; the reference retained a leader-only Party.
Reference `/pcmd breakup` then changed its own header to Solo.

Native invited Readability twice, using typed `/pcmd add Readability`.
Reference declined the first invitation with `/decline`, then accepted the second with `/join`.
Native `/pcmd breakup` removed Readability and returned the reference to Solo.
Native received an empty authoritative roster, but its retained self row still held membership and leadership flags.
The native frame therefore continued to show Party.

## State contract

An empty authoritative roster ends party membership while preserving the local player's name and vitals.
It clears party and alliance leadership on the retained self row.
Later anonymous self-stat updates must preserve that cleared membership.
Repeated empty rosters cause no further state change.
A nonempty leader-only roster retains Party, matching the observed reference transition after a member leaves.
Nonempty roster handling and the existing title policy remain separate from this correction.

## Verification limits

The native command path exercised the installed PartyInteractionPlugin through actual slash input.
Reference commands used the control adapter's chat submission.
Native state events establish resulting invitations and membership; they do not establish raw outgoing packet counts.
No exact response timing, alliance behavior, out-of-zone presentation, or forced-disconnect acceptance follows from this trial.
The clients used different characters and camera poses; these captures do not establish pixel-level HUD or scene fidelity.
Both processes exited normally, and their tracked original character state was restored.

## Corrected native verification

The corrected native executable SHA256 was `92cb276b3aaf5bbf4c476a30c4cf3160558134807690d7575026ddcc31c46f2d`.
It used commit `23b9975` plus the recorded empty-roster state correction.
A second trial used the same characters, original fixture, and reference effective settings.
Readability joined Cleanup's party, then left.
Native retained Party for the listed leader-only roster.
Native `/pcmd breakup` then produced an empty roster and Solo, with Cleanup's HP still displayed as 34.
The reference remained Solo after leaving.
Both processes exited normally, and their tracked original state was restored.
Existing input, presentation, and scheduling owners remain unchanged.
