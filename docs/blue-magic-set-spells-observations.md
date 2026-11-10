# Blue Magic Set Spells observations

Beads: `kuluu-next-xfr0` / `kuluu-next-xfr0.1`. Native implementation remains open.

## Identity and scope

- Existing October app: `6c85607a5751f46576bcae684415de0b7fd293f555a1da135eb225264c63599a`; private reference commit `2e709ae84868c2ea77c4eebf7b4172d78831e9a3`; game build `30261006_0` / `2026-10-05`.
- Primary reference pin remains `feca21f0ad3393a44d6b87f328949f805cecd60e`. The private app applies the reviewed addon shutdown lifecycle correction.
- Game install: `/Users/jon/src/kuluu/build/game-installs/30261006_0`.
- Original FFXiMain hash: `042884888eea4fadac183e520f2ae9f8c4fa267860e685048e1880efd358e872`.
- Original FFXi hash: `760f8245173c85976ddf2b0828f90a11db6a2987e96982efc58df812dff5b2a4`.
- Owned account 1004 / character 7 Shadecheck; GM 0, main job 16 BLU level 8, subjob 0; on foot in zone 231.
- Public getters confirmed learned spells 517 and 547. The fixture initially selected only its first spell. Selected-slot receipt comes from rendered UI and final server state.
- Root inspected each post-key image before approving the next input. It authorized 33 keys. No casts, movement, GM commands, packet injection or direct guest-memory writes occurred.

## Profile and rendering

- Fresh private HOME/USER and per-launch baseline runtime. Internal captures are 1280×720. Profile manifest SHA: `54caf5b65c978fb003569e89c5a2e0f423a88b97ac447296954b5ae4f19cb892`.
- Baseline requested divisor 2, original nameplates/interface/LOD and unit draw distance. Texture/DAT override directory was empty; no shared provider or texture roots.
- Actual FX readback: fx/filter/scene/scene_hdr/water/bloom/gi/ao/sun/shadow/gameshadows/light=0; draw/aniso/sat=1.
- Exact existing read-only FX query SHA: `fe70e348e61676a738547e071b9ebc4e8cf1259f2f413c4f3591e594c88bed56`. Other generated controls remain requests; this trial does not qualify frame timing.
- `profile-evidence.json` and `effective-fx.json` retain complete settings provenance. Each key has fresh pre/post XIF serial/ok, PNG, state and request/completion bounds.
- These bounds do not identify an exact render instant. This trial used internal readback and makes no OS-window visibility claim.

## Covered UI behavior

- Ordinary root Magic → Blue Magic opens `magic` with Metallic Body and Cocoon rows. The upper-right options contain Auto, Manual and Set Spells.
- Add focuses the options (`blusortw`). Down visits Manual, then Set Spells. The active option uses the selection marker and highlighted pill.
- Enter on Set Spells opens `bluequip`, not an automatic spell edit. The page has left character statistics, numbered set slots, right choices, points and lower detail panes.
- At BLU8, six numbered slots and a 10-point maximum are visible. Slot 01 initially contains Metallic Body; points show 1/10.
- Initial slot 01 detail shows Metallic Body, Aquans/Magical, level 8, MP 19 and one Blue Magic point. Its displayed job trait is Max MP Boost (4).
- Down selects empty slot 02. Enter focuses `bluinven`, initially its Type header. Help then describes monster-family filtering.
- Down traverses Remove All, Metallic Body and Cocoon. Cocoon detail shows Vermin/Magical, level 8, MP 10, one point, VIT +3 and no job trait.
- Enter on Cocoon assigns it to slot 02 and returns to numbered-slot focus. Both rows remain visible; points become 2/10 and VIT displays +3.
- In this state, Right from slot 02 selects slot 06; Up selects slot 05. Enter opens choices with the previous Cocoon highlight retained. This is one observed navigation case, not a general grid formula.
- Up twice selects Remove All. Enter opens `comyn` asking to remove all set spells; No is initially selected. Escape cancels and retains both assignments.
- Escape from choices returns to numbered slots; Escape from the editor returns to `blusortw`, preserving the Set Spells highlight.
- Further Escape returns through `magic`, `mgcmenu`, `menuwind`, then no menu. Closing the editor did not revert the Cocoon assignment.

## Keyframes

All paths below are relative to `artifacts/blue-set-spells-20261110/reference-v4/`. Full ordered decisions, reasons and states remain in `ui-step-NN-approved.json` and `control.jsonl`.

| Step/frame | Observed result | PNG SHA256 |
| --- | --- | --- |
| `ui-key-09-after.png` | Ordinary Blue browse: two learned rows; Auto/Manual/Set Spells visible | `6d532dc44c68d913986d93de7bdad8d5da848ec488bb62b8455218f4150a3e19` |
| `ui-key-10-after.png` | Add focuses options: blusortw | `56eeaab11e5e2cf88086b288d7d4ebeb2bffd03638c0e64eec933658e090478c` |
| `ui-key-12-after.png` | Set Spells highlighted; help describes setting Blue spells | `f657e9d41cef025e51e824df80c2902e05c97b3e0ea217d22714f0ce5ab5ee04` |
| `ui-key-13-after.png` | Enter opens bluequip; slot 01 and spell detail | `a604761ce57ac20e76c0572e01db8e56afe5b026238a12ccbd105fee8f30c87e` |
| `ui-key-15-after.png` | Enter on empty slot 02 opens bluinven, initially Type | `8b398839d1e33ed9f49c9d0fd4a23970ac41de526faad5dec55160bb70c6fc08` |
| `ui-key-18-after.png` | Cocoon highlighted in choice pane | `ff6422634674ecd0bf302f30a1037b7192a06b6912d1b2c91e67211f6e3a1a02` |
| `ui-key-19-after.png` | Enter assigns Cocoon to slot 02; points become 2/10 | `97233dba63c5b2ed82791dd5b39a26e2c64e9193e15bd50501859e4fed8d2f11` |
| `ui-key-20-after.png` | Right from slot 02 selects numbered slot 06 | `63d84e85967f3b8914aef8e8a21702fb1e1b1243f59bf6e82f915e3987d58007` |
| `ui-key-22-after.png` | Up to slot 05 then Enter reopens choices, preserving Cocoon highlight | `9af0a28aaad8980b633fbbcf08696a22a223cc2ec75f042cc09198d96a830df1` |
| `ui-key-25-after.png` | Remove All opens confirmation: No selected | `05b8a6b225cbcbc5305bd686975aa5815ae2345caefdb9a5f8656e53b0810298` |
| `ui-key-26-after.png` | Escape cancels confirmation | `1e9a29cdadb0eefff519c1fca8328e9a76dfab031771b4902f8a4d098bcd3cbb` |
| `ui-key-28-after.png` | Editor Escape returns to highlighted Set Spells options | `41f1a4fee7ce2ca3f6effcd6b21c0000cc4e847aeedae1ac3bd6aff5c069c309` |
| `ui-key-29-after.png` | Escape returns to ordinary Blue browse | `f340756ec95f475ec935c87619dd7085e3caae37fc7fdfd9703670731b5aded1` |
| `ui-key-32-after.png` | Final Escape returns to world | `45834c7363e6bc70a8ce2b237fb89fad2f6adeace5ff3f4f6171ace4e1ce1205` |

## Outgoing observation and its limits

- Initial passive observer installed before manual navigation. Its final saved segment contains 256 events and 307 dropped events. It overflowed before selection editing.
- Preserve `root-packet-observer-v1-final.json`; derive no absence claim for initial activation traffic from this capped segment.
- Root replaced that observer before selection editing. Source: `root-packet-observer-v2.lua`, SHA `e1cc29a81dac178713420031a9e92bab12c00a7a30eb840d7bdd95e3c1695c74`.
- Replacement receipt: `root-packet-observer-replacement.json`, SHA `dd6e7271158139a1533782e972786ce312f6a660abbaa3334efa9ca949e9fa59`. The replacement only excludes opcode 0x15 and counts exclusions; it does not modify event fields or block packets.
- Filtered final trace reports zero drops, 740 excluded 0x15 reports and one observed request with opcode 0x102(decimal 258), length 164 bytes.
- That request first appears in `packet-out-ui-19.json`, after assigning Cocoon. `packet-out-ui-18.json` contains no retained request in this filtered segment.
- This associates one request with the covered assignment. Its layout, field meanings, acceptance semantics and complete activation/cancel traffic contract remain UNKNOWN.
- Excluded0x15 traffic is not absent. Raw payloads remain private; this candidate publishes no payload bytes or guest layouts.

## Cleanup, persistence and remaining work

- Root shutdown completed normally: app 97529 exit 0; worker 97531 absent; account offline; listener absent; controller errors empty.
- Actual 31-scope AFTER SHA: `685b7ca09d67e395f18bb4ba9676627c8b86c1ff53b8dbc8705aad3f95425f0c`. The server selected fixture changed from05… to0523…; no wire schema is inferred from that storage.
- Final guarded restoration completed under root/fixture ownership. Original 31-scope hash 2520f00d9ae0376e6914613a7126912135291cf056e82350b08761acd3d21f8b was restored exactly.
- `restore-review/verified.json` and independent `root-final-all31.json` record the final restoration. Account 1004 is released; no live game remains.
- Remove All Yes was NOT observed. Individual removal/replacement, duplicates, capacity/level rejection, filtering activation, subjob cases, other levels and timing remain unqualified.
- No original track, selected-array or other purpose-specific raw getter was used. The old ce467 Blue trace was diagnostic; on/off UI equivalence was unverified and is not assumed here.
- Native Set Spells remains absent. Implement independently from reviewed observations later; require matched native renders, lifecycle/composition checks and qualified outgoing semantics before full acceptance.

## Sealed receipts

- `identity.json`: `df10ff837daceb1a50a9d9542ad9a2e7b2f7307ad71ba3b3dedec61416d61426`
- `profile-evidence.json`: `9914cb6f7f29578edd17dc55103b8b73dd1d099c53f8520b81faa8b5b6298108`
- `effective-fx.json`: `762fd20dc8c2af5e251318424d5b89f456618d481911089d091b24d6abafb96f`
- `learned-receipt.json`: `4d3265c769ed2e3acfb8370f9261bd6e87324a5d796455356101e4f27078f1f6`
- `packet-out-final.json`: `1a8de51b9b0e880b68489e3708278331ecc7518ae15153898226b1901e5d55bf`
- `root-packet-observer-v1-final.json`: `5a9d797ce2b44abc8b275ab21c380d50dba752df4c3d5d91550766b789f78222`
- `cleanup.json`: `158634322c4657fcae37fd5655cf122ea7068d0104711187c165c47ff39f1e1d`
- `restore-review/verified.json`: `3e47520420bd3c028fa67566e9cd0594e7e121cff3d4a243de7e1ed627591f0a`
- `root-final-all31.json`: `2520f00d9ae0376e6914613a7126912135291cf056e82350b08761acd3d21f8b`
- Controller: `79cc101c2e93bc78bd0fd4b9570796f1a58d457b24885ce12f0b50859f0ed392`. Initial observer source: `2fcf2fb75acae2fada4dad9ec903f4cc481962c8fc92f274a771b95df754edd9`.
- Complete dependency hashes remain in `identity.json`; no raw payload, original asset or binary dump belongs in a tracked proposal.
