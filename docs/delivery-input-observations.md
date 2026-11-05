# Delivery input observations

## Evidence identity

These observations concern Cleanup, character 3 on local trial account 1001.
Both fixtures used the character's own Mog House, model 289, zone 231, origin position, rotation 6, and GM level 0.
Both incoming delivery boxes were empty.
The original tracked pose and inventory snapshots matched before setup.

The reference pin is `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its executable SHA256 is `f864fbad908dc802aaafe1e501cce6a03b2ea14c912572684037002520606434`.
The game DLL SHA256 is `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
The reference used verified effective baseline settings, retail DATs, empty overrides, muted audio, and 1280x720 output.
The recorded reference specification is `artifacts/input-acceptance-20261105/delivery/reference/observable-spec.json`.

The later native executable SHA256 is `3d197b4f9ce0ea557d23746a0bd35c699055a5ee996539e672ab74c2e9540f51`.
Native used muted 1280x720 logical output, private Low graphics, UI scale 1, baseline menus, and Compact 2 bindings.
Its captures contain 2560x1440 physical pixels.
Exact owner source hashes are in `artifacts/input-acceptance-20261105/delivery/route-native/provenance.json`.
The trial changed no production source or build output.

## Actual opening route

The earlier native trial opened Receive through the host PostOpen command.
Its Escape-to-world outcome could not establish parent restoration against the reference's actual Moogle route.
The later trial removes that setup ambiguity.

Native `/target Moogle` selected entity 17723530, also identified in the reference observation.
Enter opened the Mog Menu with Storage selected.
Down and Enter opened the delivery picker with Receive selected.
Enter then opened the empty incoming delivery box.
No host PostOpen command bypassed those menus.

The native Moogle picker uses a host-generated EventDialog, with identity 4294967042.
That integration detail does not establish the original game's internal menu implementation.
Actual server delivery updates reported opening, pending count zero, and closure.
The comparison covers observable functional outcomes.

## Dismissal and reopening

Slash input kept Receive open without entering chat.
Escape closed Receive and restored its actual delivery picker, with Receive selected.
Enter reopened the empty box.
Three Escape presses left Receive and its two parent menus; Minus opened the root menu.
These functional outcomes match the recorded reference scenario.
The native event stream contained exactly two opening and two closure updates.
Those state-event counts are not raw packet counts.

Native menus, grid layout, skin, adjacent inventory, detail presentation, and help text still differ from the reference.
The native root displayed Map where the reference displayed the contextual Mog House command.
That contextual command has separate acceptance; it does not invalidate the observed delivery dismissal behavior.
Parcel transfers, other delivery operations, exact timing, raw packets, and complete zone/disconnect lifecycle coverage remain unverified here.

## Cleanup and limits

The native client exited normally, and its exact wrapper and driver processes were confirmed absent.
The original pose and Mog House fields were restored byte-for-byte.
Inventory remained unchanged, no delivery rows remained, and all trial accounts were offline.
The temporary private keybind file was removed after checking its contents.
No server startup, time, or GM setting changed.

Validation is in `artifacts/input-acceptance-20261105/delivery/route-native/validation.json`.
The broader post-extraction acceptance remains open.
These observations establish behavior in identified builds, without claiming whole-feature fidelity or original-game provenance.
