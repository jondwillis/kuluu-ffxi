# Reference controller trial registry

`scripts/run-reference.py --controller-trial-seed` opts into two bundled controller entries.
The launcher reads `ffxi.reg` from the selected reference app bundle.
It verifies the identified section and exact values, then writes them to the launch-local registry.
A missing, duplicate, malformed, or changed entry stops the launch.
The profile manifest records the source path and hash, selected values, and private registry path.
It marks the request as not live-verified. Omission leaves the normal registry unchanged.

The selected `padsin000` value is:

```text
8,9,13,12,10,0,1,3,2,15,-1,-1,14,-33,-33,32,32,-36,-36,35,35,6,7,5,4,11,-1
```

The selected `padmode000` value is `1,1,0,0,0,1`.
These are values from an identified bundled file. They do not establish retail defaults.
The reference host's Config page fallback is a separate source and does not establish original settings.

The 2026-11-15 Nat11 trial used host commit `128034859f2465bf0c1cd0873df624cb9d85e738` above pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
Its executable SHA-256 was `d18fd7a22fba11af3bc9cebb53d6f61dfad0eedc402a1d8757f60f774e4a72ab`.
Its `FFXiMain.dll` SHA-256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The bundled source SHA-256 was `beea8ea0db6377ed5eb992d356393fc598664b04db5ff6069692d4cde9994e34`.
The observer injected the two values into a fresh private launch registry through a temporary wrapper.
With that seed, a virtual left-stick Y input produced movement in each tested direction.
Earlier unseeded observations did not show movement in the tested scenario.
The seed receipt SHA-256 is `1ac4a2fd6d1ec3706af6ff7c390bcd551e8b4b796044350fe5a74a56f1b6d110`.
The negative and positive movement records have SHA-256 values `aea8e6a91c51b87a6364929ebda064e8743073369e814420fe31d91f3e40b2bb` and `b0bf76aaed6482f94fecf81c46b8e90670e94d970204a61cf985062603b8f73b`.
See `kuluu-next-lg9.13` for trial paths and source-qualified captures.

This observation supports the trial setup only. It does not verify all controller functions, default mapping, or swapping.
Those paired acceptance checks remain open in `kuluu-next-lg9.13` and `kuluu-next-g7j8.8`.

## Force feedback override and rumble log

`--padmode-force-feedback 0|1` needs `--controller-trial-seed`. It replaces only field 2 of the seeded `padmode000` value.
The manifest records it as `controller_trial_seed.force_feedback_override`. Omitting it keeps the identified seed.
The patched build at `build/reference-vpad-p3ap` (branch `codex/virtual-gamepad-lg9-13` plus a local rumble-log commit) writes `FFXI_RUMBLELOG=<file>`.
Each line is `<monotonic ns> <pad index> <low> <high>` per host rumble call. Launch it with `--reference-root build/reference-vpad-p3ap`.

## XInput override and the idle timer

`--padmode-xinput 0|1` needs `--controller-trial-seed`. It replaces only field 6 of the seeded `padmode000` value (`0x10456de8`, XInput).
The manifest records it as `controller_trial_seed.xinput_override`.
The Auto-Disconnect idle check reads a per-frame buffered DirectInput joystick event count in the guest (`+0xc94` of the input object).
Only the DirectInput `GetDeviceData` poll fills it. With the seed's field 6 at 1 the game polls `XInputGetState_` instead, so pad input never counts as idle activity.
`--padmode-xinput 0` makes the game poll the DirectInput joystick, where the host turns state changes into buffered events (kuluu-next-vxne.48).
Live verification is pending.
