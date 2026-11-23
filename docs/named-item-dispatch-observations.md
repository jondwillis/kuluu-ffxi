# Named item dispatch

The November comparison uses game 30261102_0 and reference pin `4cb22de`.
The packed `FFXiMain.dll` SHA-256 is
`d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.

## Self-use

The November reference accepts the name of a held item followed by `<me>`.
Kuluu used a held Potion once and displayed recovery of 50 HP.
The owned stack was consumed, and the missing Sickle gave a command error.

For a held New Linkshell, both clients displayed the yellow line “Unable to use item.”
The Kuluu relay still showed one New Linkshell in Main slot 21 after the refusal.
The West Ronfaure reference image is from trial ref-sh11.
Kuluu used source `c9d4b4c0` and executable SHA-256
`4650804754d728441052b8d4b5425b388e9a5346c19819b2e944a809dfc7249c`.
The Kuluu trial used the baseline menu profile and Minimum graphics at 30 FPS.

## Field offers

The original November descriptor table assigns IDs 0 through 4095 to the general item constructor.
This constructor leaves ordinary activation disabled.
With a loaded field NPC, the original dispatch can offer one occupied Main slot.
The request contains its slot, count one, and the selected actor ID and index.
The offer gate checks the actor’s monster flag, its state, and a six-yalm three-dimensional distance limit.
The original NPC update reads the monster flag from wire Flags1 bit 0.
Kuluu exposes that value as `CharFlags::monster`.

The November reference offered one Pickaxe to a Mining Point and obtained copper ore.
The October reference offered one Hatchet to Rolandienne through the same request type.
The original named dispatcher, item route, and distance-check spans agree after accounting for relocated addresses.
The inventory-name and slot evidence covers exact English names and one occupied stack.
Other item descriptor families and duplicate stack selection require separate comparisons.

Kuluu used the active Mining Point at actor ID 17481850 and index 122.
The slash handler submitted one trade command with Main slot 21 and count one.
The full-bag run displayed the inventory-full line and reduced the Pickaxe stack from five to four.
With one empty slot, Kuluu displayed the mining result and published tin ore in Main slot 31.
Both successful comparisons displayed the ore name in green and retained the five-Pickaxe stack.
The reference found copper ore. The reward depends on the server roll.
The Kuluu source is `e99b6cff` and the executable SHA-256 is
`3fc94686817a4f57f29c3a0286a82c38a260ddfe956ff2f4ec0535d2f4ca960c`.
Kuluu used the baseline menu profile and Minimum graphics at 30 FPS.
Animation timing and the exact out-of-range feedback remain unverified.

See [November field observations](november-field-survey-20261120.json) and
[October town observations](named-item-town-observations.json) for the paired scenarios and stored evidence.
