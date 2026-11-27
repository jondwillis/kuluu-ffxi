# HUD visibility observation

The paired trial exercised the idle Hide Windows action on the two baseline profiles.
The reference used Scroll Lock. Kuluu used the virtual controller's Select button.
The [Square Enix Basic Actions guide](https://www.playonline.com/ff11newplayer/tips/en/list.html) documents both bindings.

The reference used pin `4cb22de1`, game `30261102_0`, and the baseline launcher.
The executable SHA-256 was `34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`.
The launch requested 1280×720 at 30 FPS and muted audio.
The host log confirmed zero texture replacements and original nameplate shaping.
The baseline manifest recorded the generated settings. The full effective settings lacked an independent readback.
The untargeted character stood outdoors in South Gustaberg with the chat log visible.

Kuluu used the same game install, the baseline menu profile, and isolated Minimum graphics at 30 FPS.
The executable SHA-256 was `443beed217a26a17c7228eb2faaa06b76296addf28cab78360d8b95d9d01196a`.
Its exact source revision was unavailable.
The untargeted character stood outdoors in Southern San d'Oria.
The trial kept one socket open for the virtual controller and added a local line with `/echo`.
Offscreen capture recovered valid pixels after the ordinary window capture returned black.

In both captures, the first press hid chat, compass and clock, vitals, and the connection indicator.
The world and a visible nameplate remained. The reference showed the player's nameplate. Kuluu showed a nearby NPC nameplate.
The second press restored those HUD groups, including chat while its line was still current.
The result covers idle presentation. Standard Scroll Lock dispatch in Kuluu remains open in `kuluu-next-n2df.10`.

Capture paths below are relative to `artifacts/survey-568a/`.

| Stage | Reference capture | Kuluu capture |
| --- | --- | --- |
| Before | `before-reference.png` | `angle-before-kuluu.png` |
| Hidden | `hide-reference.png` | `angle-hide-kuluu.png` |
| Restored | `restore-reference.png` | `angle-restore-kuluu.png` |
