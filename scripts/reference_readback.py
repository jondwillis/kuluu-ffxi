#!/usr/bin/env python3
"""Read Config option values, the model-pass counter, the sun screen anchor and the sun box from an owned reference.

Read-only: one `lua` control action built from a fixed template that calls only
xi.memory reads. Guest addresses live in PINS below, keyed by the pinned
reference commit and the game build. A different pin, or code bytes that differ
from the recorded signature, fails closed.

The sun reading (--sun) projects the sun disc anchor with the rule of the
lens-flare draw. See SUN_RULE below and docs/sun-lens-flare-research-20261202.md.

The wind reading (--wind) returns the scene wind pair and the event save slot (WIND_RULE below).
The weather reading (--weather) returns the environment weather list and the server weather (WEATHER_RULE below).
The actor flag reading (--actor-flags) returns the flag words of loaded actor slots (ACTOR_FLAGS_RULE below).
The event 0xAE reading (--event-ae) returns name colour, motion tag, word +0x20C and leader link per slot (EVENT_AE_RULE).
The event look reading (--event-look) returns the look source, listener, look point and weight (EVENT_LOOK_RULE).
The event 0xD8 reading (--event-d8) returns model id and model rotation per slot and the number prompt state (EVENT_D8_RULE).

The moon reading (--moon) returns the moon direction, scene clock and projected anchor (MOON_RULE below).
The moon table (--moon-table) prints the MOON_RULE elevation and screen y per hour without a reference.

The sun box reading (--sun-box) adds the occlusion box rectangle of the last
occlusion query, read from its vertex buffer. See SUN_BOX_RULE below.

Usage:
  python3 scripts/reference_readback.py --port PORT --option 0x3c --option 0x3e --models
  python3 scripts/reference_readback.py --port PORT --sun
  python3 scripts/reference_readback.py --port PORT --sun-box --samples 5 --interval 0.5
  python3 scripts/reference_readback.py --port PORT --wind
  python3 scripts/reference_readback.py --port PORT --moon --samples 3 --interval 1
  python3 scripts/reference_readback.py --moon-table --pitch 0.3128 --focal ref=768.7 --focal kuluu=657
  python3 scripts/reference_readback.py --port PORT --weather
  python3 scripts/reference_readback.py --port PORT --actor-flags --index 0x1a
  python3 scripts/reference_readback.py --port PORT --se-concurrency [--samples 40 --interval 0.25]
  python3 scripts/reference_readback.py --port PORT --event-ae --index 0x1a
  python3 scripts/reference_readback.py --port PORT --event-d8 --index 0x104
  python3 scripts/reference_readback.py --port PORT --event-look --index 0x3a
"""
import argparse
import json
import math
import os
import struct
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import lsof_deadline  # noqa: E402
from reference_packet_tap import Control  # noqa: E402

REPO = Path(__file__).resolve().parent.parent

# Addresses observed on the running game (kuluu-next-1tch, survey-485f-w37).
# The generated C tree describes a different layout, so they are not taken from it.
PINS = {
    ("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0"): {
        "config_singleton": 0x10663884,  # pointer to the config object; +4 holds the entry array
        "entry_stride": 44,
        "entry_value": 8,
        "model_counter": 0x1048B500,
        "model_limit": 0x1048B504,
        # Code bytes that must match before any read: address, two little-endian words.
        "signature": (0x10082D70, 0xC73C6A56, 0x48B50005),
        "sun": {
            # From a static reading of the pinned unpacked image; the projection path is unchecked
            # live. The environment and camera fields were read live in
            # docs/sun-direction-observations-20261129.json. Contract: docs/sun-lens-flare-research-20261202.md.
            "environment": 0x1065DCBC,  # pointer to the root environment
            "travel_dir": 0x24,  # 3 f32: light travel direction D; the sun is at -D
            "anchor": 0x34,  # 3 f32: disc anchor, camera eye - 1000 D
            "clock_override": 0x1C8,  # i32 ticks, -1 = none
            "tilt": 0x1CC,  # i16 whole degrees
            "game": 0x10457AAC,  # pointer; +0x50 is the main camera
            "camera_slot": 0x50,
            "eye": 0x44,  # 3 f32 on the camera
            "renderer": 0x1047D158,  # pointer to the scene renderer
            "projection": 0xB10,  # 4x4 f32 projection the flare draw uses
            "half_size": 0xDC0,  # 2 f32: viewport width / 2, height / 2
            "device": 0xDC8,  # pointer; the viewport table below
            "viewport_index": 0x158,  # u8 on the device
            "viewport_table": 0x98,  # 24-byte records; i32 width at +8, height at +0xC
            "viewport_stride": 24,
            "view_holder": 0x1047CD64,  # pointer; +0x10 is the view matrix taken at frame start
            "view": 0x10,
            # Code words that must match before any read: (address, little-endian word).
            "signature": (
                (0x10015251, 0x10457AAC),  # main camera getter: game global
                (0x10015255, 0xC350408B),  # ... camera at +0x50
                (0x10188E6E, 0x1065DCBC),  # celestial update: root environment global
                (0x10188E74, 0x0001CC88),  # ... tilt word at +0x1CC
                (0x10188FE9, 0x00B49ED9),  # ... anchor write at +0xB4
                (0x10189032, 0xD9344689),  # ... anchor copy to +0x34
                (0x10189067, 0x8B244689),  # ... travel direction copy to +0x24
                (0x100549D6, 0x1047D158),  # flare draw: renderer global
                (0x100549E3, 0x0DC480D9),  # ... half height at +0xDC4
                (0x100549ED, 0x0DC080D9),  # ... half width at +0xDC0
                (0x100549F7, 0x00000B10),  # ... projection at +0xB10
                (0x100549FF, 0x1047CD64),  # ... view holder global
                (0x100441D0, 0x5610738D),  # view snapshot at holder +0x10
                (0x10009E04, 0x00000158),  # viewport getter: index byte
                (0x10009E0E, 0x00000098),  # ... table offset
                (0x1006A2C8, 0x0DC09BD9),  # renderer: half width written each frame
                (0x1006A2EB, 0x0DC49BD9),  # ... half height
            ),
            "box": {
                # The occlusion box quad of the last occlusion query, from a static reading of the
                # pinned unpacked image; unchecked live. Contract: SUN_BOX_RULE below.
                # Pre-transformed vertices, 20 bytes each; f32 x and y at +0 and +4.
                "vertices": (0x10355068, 0x1035507C, 0x10355090, 0x103550A4),  # (L,T) (R,T) (L,B) (R,B)
                "clamp_px": 256,  # left and top are clamped to -256, right and bottom to size + 256
                "signature": (
                    (0x10054A48, 0x1032C088),  # flare draw: box half width = viewport width x [0x1032C088]
                    (0x10054A70, 0x1032C088),  # ... box half height = viewport height x [0x1032C088]
                    (0x1032C088, 0x3D000000),  # ... that constant is 1/32
                    (0x10054AE3, 0x00017799),  # ... call to the occlusion query wrapper 0x1006C280
                    (0x1006C34B, 0xFFFFFF00),  # query: the -256 clamp
                    (0x1006C4BB, 0x34244C8D),  # ... passes the unclipped rectangle to the box writer
                    (0x1006C4CF, 0x0000005D),  # ... call to the box writer 0x1006C530
                    (0x1006C53E, 0x10355068),  # box writer: left to vertex 0 x
                    (0x1006C550, 0x1035507C),  # ... right to vertex 1 x
                    (0x1006C56A, 0x10355094),  # ... bottom to vertex 2 y
                    (0x1006C57C, 0x103550A8),  # ... bottom to vertex 3 y
                ),
            },
        },
        "clock": {
            # Scene lighting clock and its auto-sync flag, from a static reading of the pinned
            # unpacked image; unchecked live. Contract: CLOCK_RULE below.
            "sync_flag": 0x10378D34,  # low byte of the word: 1 = follows server time, 0 = held
            "scene_clock": 0x1065DCD0,  # u32 ticks, 1/60 Vana second since the day start
            "logical_clock": 0x1065DCD4,  # u32 ticks; the clock a hold writes
            "environment": 0x1065DCBC,  # pointer to the root environment
            "clock_override": 0x1C8,  # i32 on the environment, -1 = none
        },
        "moon": {
            # Moon direction and generator anchor on the root environment, from a static reading
            # of the pinned unpacked image (celestial update 0x10188CF0); unchecked live. The
            # camera, view, projection and viewport come from the "sun" layout. Contract: MOON_RULE.
            "environment": 0x1065DCBC,  # pointer to the root environment
            "vector": 0xC4,  # 3 f32 v; the moon is at -v
            "anchor": 0xD4,  # 3 f32 camera eye - 900 v; the Moon-attached generator anchor
            "vector_copy": 0x44,  # 3 f32 copy of v made in the same update
            "anchor_copy": 0x54,  # 3 f32 copy of the anchor
            "record": 0x18,  # pointer; bit 0 of its first byte skips the update (preset vectors)
            "clock_override": 0x1C8,  # i32 ticks, -1 = none
            "tilt": 0x1CC,  # i16 whole degrees
            "scene_clock": 0x1065DCD0,  # u32 ticks the update receives
            # Code and constant words that must match before any read: (address, little-endian word).
            "signature": (
                (0x10188CE5, 0x1065DCD0),  # update caller: pushes the scene clock
                (0x10188CFB, 0x01C8808B),  # update: clock override at +0x1C8
                (0x10188D1B, 0xD8184E8B),  # ... environment record at +0x18
                (0x10188D24, 0xD80101F6),  # ... skip when bit 0 of its first byte is set
                (0x10188D20, 0x10337918),  # ... angle = ticks x [0x10337918] x [0x1032AD2C]
                (0x10337918, 0x344F204A),  # ... f32 1 / 5184000
                (0x1032AD2C, 0x40C90E56),  # ... f32 6.283
                (0x10188E72, 0xCC88BF0F),  # ... tilt word at +0x1CC
                (0x10188E9D, 0x00C4AE8D),  # ... moon vector at +0xC4 = (sin a, cos a, 0)
                (0x10188EE1, 0x1032B3D8),  # ... anchor = eye - [0x1032B3D8] v
                (0x1032B3D8, 0x44610000),  # ... f32 900
                (0x10188EE8, 0x00D49ED9),  # ... anchor x to +0xD4
                (0x10188F28, 0x8B545689),  # ... anchor copy to +0x54
                (0x10188F68, 0xD8445689),  # ... vector copy to +0x44
                (0x10188480, 0x00D4818D),  # moon anchor getter: environment + 0xD4
                (0x1003C58A, 0x0014BEF2),  # generator placement calls that getter
            ),
        },
        "wind": {
            # Scene wind pair of the root environment and the event-VM save slot, from a static
            # reading of the pinned unpacked image; unchecked live. Contract: WIND_RULE below.
            "environment": 0x1065DCBC,  # pointer to the root environment
            "wind_a": 0x138,  # u32 on the environment
            "wind_b": 0x13C,  # u32 on the environment
            "saved_a": 0x10489460,  # u32 global: pair saved at the first event write
            "saved_b": 0x1048A99C,
            "saved_flag": 0x10489B28,  # u32 global: 1 while a saved pair awaits restore
            "signature": (
                (0x100BA0D3, 0x1065DCBC),  # event wind write: environment global
                (0x100BA0DB, 0x00000138),  # ... first operand to +0x138
                (0x100BA0EE, 0x0000013C),  # ... second operand to +0x13C
                (0x100BA041, 0x10489B28),  # save helper: saved flag global
                (0x100BA056, 0x10489460),  # ... saves +0x138 here
                (0x100BA062, 0x1048A99C),  # ... saves +0x13C here
                (0x100BA094, 0x10489460),  # restore helper: reads the saved first value
            ),
        },
        "weather": {
            # Environment weather list and the server weather globals, from a static reading of the
            # pinned unpacked image; unchecked live. Contract: WEATHER_RULE below. The list layout
            # agrees with the live trace in docs/weather-generator-transition-observations-20261129.json.
            "environment": 0x1065DCBC,  # pointer to the root environment
            "newest": 0x10,  # environment: pointer to the newest weather object
            "tag_table": 0x1D8,  # environment: pointer to 20 u32 fourcc tags, indexed by weather number
            "tags": 20,
            "older": 0x08,  # object: pointer to the next older object
            "tag": 0x10,  # object: u32 fourcc
            "remaining": 0x14,  # object: i32 units of 1/60 Vana'diel second
            "duration": 0x18,  # object: i32 same units; 0 for an instant change
            "weight": 0x1C,  # object: f32 blend weight of this object
            "max_objects": 4,
            "applied": 0x10487190,  # u16 global: last server weather number applied (packet 0x057)
            "applied_offset": 0x104840D4,  # u16 global: its offset field
            "pending": 0x104819A6,  # u8 global: 1 while a stored 0x057 waits for the frame update
            "pending_weather": 0x104819A0,  # u16 global: the stored weather number
            "signature": (
                (0x10094094, 0x1065DCBC),  # event weather set: environment global
                (0x10094098, 0x0F9043E8),  # ... call to the tag lookup 0x1018D0E0
                (0x100940A4, 0x0F4A17E8),  # ... call to the set-weather 0x10188AC0
                (0x100BB661, 0xFD89DAE8),  # event 0xAE sub 0: call to the event weather set
                (0x1018D0E2, 0x000001D8),  # tag lookup: table pointer at environment +0x1D8
                (0x10189680, 0x8510418B),  # newest tag: object pointer at environment +0x10
                (0x10189687, 0xC310408B),  # ... tag at object +0x10
                (0x1018BF23, 0xE8084689),  # constructor: older link at +0x08
                (0x1018C3C7, 0x85145E8D),  # update: remaining at +0x14
                (0x1018C417, 0x8B18468B),  # ... duration at +0x18
                (0x1018C42E, 0x8B1C5ED9),  # ... weight stored at +0x1C
                (0x1009F33D, 0x10487190),  # 0x057 apply: weather number global
                (0x1009F348, 0x104840D4),  # ... offset global
                (0x1009F306, 0x104819A6),  # ... reads the pending flag
                (0x1009F3D4, 0x104819A0),  # 0x057 store: pending weather number
                (0x1009F3E5, 0x104819A6),  # ... sets the pending flag
            ),
        },
        "actors": {
            # Actor slot table and the flag words the event actor-flag opcodes edit, from a static
            # reading of the pinned unpacked image; unchecked live. Contract: ACTOR_FLAGS_RULE below.
            "table": 0x10481CA0,  # array of actor record pointers, 4 bytes per slot index
            "slots": 0x900,
            "flags": 0x120,  # u32 on the actor record
            "event_bit": 0x200000,
            "words": (0x120, 0x124, 0x128, 0x12C, 0x148),  # every u32 flag word the event opcodes edit
            "talk": 0x148,  # word whose low u16 opcode 0x7B sets to 0xFFFF
            "model": 0xA0,  # actor record: pointer to the built model, 0 before one exists
            "blink": 0x8B4,  # model: u8, 1 lets the eyes blink, 0 holds them (opcode 0x81)
            # Effective model variant: +0x12C bits 20-21 while +0x12C bit 0x80000 holds, else +0x124 bits 13-14.
            "event_model": (0x12C, 0x80000, 20),
            "natural_variant": (0x124, 13),
            # Bits whose union stops event placement from snapping the actor to the floor: (word, bit).
            "floor_snap_hold": ((0x120, 0x200000), (0x120, 0x100000), (0x128, 0x4000)),
            # Drawn position on the record that xi.game.entity(i, 'ActorPointer') returns, not on the
            # table record above: f32 x, height (positive down) and north. Event walks move it.
            # Evidence: docs/event-npc-walk-height-paired-w-impl-g-20261213.json.
            "position": 0x34,
            "signature": (
                (0x100B5A49, 0x10481CA0),  # event render-flag opcode: actor table
                (0x100B5A67, 0x00000120),  # ... reads the flag word at +0x120
                (0x100B5A73, 0x00200000),  # ... changes bit 0x200000 only
                (0x100B5A7C, 0x00000120),  # ... writes the word back at +0x120
                (0x100B362F, 0x00000120),  # opcode 0x2F: word +0x120
                (0x100B363A, 0x00080000),  # ... bit 0x80000
                (0x100B74B5, 0x00000124),  # opcode 0x74: word +0x124
                (0x100B74C0, 0x7FFFFFFF),  # ... bit 0x80000000
                (0x100B7504, 0x00000128),  # opcode 0x61: word +0x128
                (0x100B9BEF, 0x0000012C),  # opcode 0x92: word +0x12C
                (0x100B9BFA, 0x00010000),  # ... bit 0x10000
                (0x100BA8F7, 0x0000012C),  # opcode 0xA4: word +0x12C
                (0x100BA903, 0x04000000),  # ... bit 0x4000000
                (0x10084649, 0x00000120),  # floor-snap hold predicate: word +0x120
                (0x1008464F, 0x00000128),  # ... word +0x128
                (0x10084658, 0x0B15EAC1),  # ... bit 21 of +0x120
                (0x1008465D, 0x0B14E9C1),  # ... bit 20 of +0x120
                (0x100B8FFA, 0x000000A0),  # opcode 0x81: model pointer at +0xA0
                (0x100B901A, 0x000008B4),  # ... writes the blink byte at model +0x8B4
                (0x100B8A63, 0x00000148),  # opcode 0x7B: writes 0xFFFF to the u16 at +0x148
                (0x100AE6DC, 0x000008B4),  # event end: sets the blink byte back to 1
            ),
        },
        "se_concurrency": {
            # One global byte the event sound-concurrency opcode (0xD9) sets and the sound mixer
            # reads to raise its voice limit, from a static reading of the pinned unpacked image;
            # unchecked live. Contract: SE_CONCURRENCY_RULE below.
            "flag": 0x10464AD4,
            "raised_limit": 20,
            # The unraised limit: config entry 0x1D (registry value 0029), default 12.
            "cap": 0x10457C44,
            # Pointer to the 20-slot voice pool; a slot with a nonzero word at +0x3C counts as busy.
            "pool": 0x1066A280,
            "pool_slots": 20,
            "slot_stride": 0xF4,
            "slot_busy": 0x3C,
            "signature": (
                (0x100B7BF7, 0x10464AD4),  # event opcode 0xD9 handler: stores the flag byte
                (0x10038365, 0x10464AD4),  # mixer: reads the flag byte
                (0x1003836E, 0x00000014),  # ... and takes the raised limit of 20 when it is set
                (0x100356DA, 0x10464AD4),  # init: writes the flag byte
                (0x10038357, 0x10457C44),  # mixer: reads the unraised limit word
                (0x10017998, 0x0000000C),  # config defaults: that word starts at 12
                (0x10247792, 0x1066A280),  # busy-voice count: reads the pool pointer
                (0x102478E8, 0x00001310),  # ... and walks 20 slots of 0xF4 bytes
                (0x102478EC, 0x853C718B),  # ... testing the word at +0x3C of each slot
            ),
        },
        "event_tasks": {
            # Event script tasks and the model state that opcode 0x80 tests, from a static reading of
            # the pinned image: the VM step (0x100BCCD0), the 0x80 handler (0x100B8E90) and the model
            # test it calls (0x100D12D0).
            "table": 0x10481CA0,  # array of entity record pointers, 4 bytes per slot index
            "slots": 0x900,
            "server_id": 0x78,  # u32 on the record
            "flags": 0x120,  # record: bit 7 marks an event actor, bit 9 a complete spawn
            "task": 0xD4,  # record: pointer to the event task, 0 when none
            "task_code": 0x20,  # task: pointer to the script of the block
            "task_pc": 0x256,  # u16 script offset of the selected thread
            "task_thread": 0x258,  # u16 index of the selected thread
            "actor": 0xA0,  # record: pointer to the actor object
            "kind": 0xEE,  # record: i8 actor kind; 3, 4 and 5 never hold
            "request": 0x8A4,  # actor: u8 look request that has not started its file loads
            "ready_mask": 0x8B0,  # actor: the low 9 bits must be set before a request starts
            "files": 0x7E4,  # actor: head of the list of requested files
            "file_next": 4,
            "file_id": 0x14,
            "file_handle": 0x1C,
            "skeleton": 0xB4,  # actor: resource handle of the skeleton
            "motion": 0x864,  # actor: resource handle of the motion file, 0 when none
            "loader": 0x1047E2D8,  # the resident test reads a handle through this resource table
            "node_parent": 0x28,  # resource node: handle of the parent; a file root names itself
            "node_state": 0x1C,  # file root: 0 when the file is resident
            "signature": (
                (0x100B8EC2, 0x10481CA0),  # opcode 0x80: entity table
                (0x100B8ECC, 0x00000120),  # ... flag word
                (0x100B8EF0, 0x000000A0),  # ... actor object
                (0x100B8EFB, 0x000000EE),  # ... actor kind
                (0x100B8F19, 0x0000025A),  # ... the hold sets the yield flag
                (0x100B8F26, 0x00000256),  # ... the release moves the script offset
                (0x100BCCDA, 0x8520468B),  # VM step: script pointer at task +0x20
                (0x100BCCE6, 0x00000256),  # ... script offset
                (0x1008CDF4, 0x000000D4),  # record update: event task
                (0x1008E9A8, 0x8578468B),  # ... server id
                (0x100D1099, 0x000008B0),  # look request update: ready mask
                (0x100D12D9, 0x000008A4),  # model test: look request
                (0x100D12EB, 0x000007E4),  # ... file list
                (0x100D12FA, 0x851C468B),  # ... file handle at +0x1C
                (0x1002C7C6, 0x8504488B),  # ... list link at +4
                (0x10082206, 0x000000B4),  # ... skeleton handle
                (0x100A47F6, 0x00000864),  # ... motion handle
                (0x10071065, 0x1047E2D8),  # resident test: resource table
                (0x10072242, 0x8528488B),  # ... parent handle at +0x28
                (0x10071F85, 0x8B04C083),  # ... state at +4 ...
                (0x10071F88, 0xC318408B),  # ... + 0x18
            ),
        },
        "event_ae": {
            # Per-actor fields that event opcode 0xAE subs 1 to 8 write, from a static reading of the
            # 0xAE handler (0x100BB620) in the pinned November tree. Static-read-only: unchecked live.
            # Contract: EVENT_AE_RULE below.
            "table": 0x10481CA0,  # array of entity record pointers, 4 bytes per slot index
            "slots": 0x900,
            "server_id": 0x78,  # u32 on the record; the handler checks it against the operand
            "name_colour": 0x1D8,  # u16 on the record: subs 1 (operand) and 2 (default)
            "name_colour_default": 0x17,
            "motion_tag": 0x168,  # u32 fourcc on the record: subs 3 and 4
            "field_20c": 0x20C,  # u32 on the record: subs 7 (operand) and 8 (zero)
            "actor": 0xA0,  # record: pointer to the actor object, zero while not drawn
            "link": 0x798,  # actor object: pointer to the leader's actor object, subs 5 and 6
            "signature": (
                (0x100BCC18, 0x100BC7FF),  # event dispatcher table slot 0xAE
                (0x100BC800, 0xFFFFEE1C),  # ... its stub calls the 0xAE handler 0x100BB620
                (0x100BB647, 0x100BB990),  # handler: sub-selector jump table
                (0x100BB994, 0x100BB677),  # ... sub 1 entry (name colour)
                (0x100BB9A4, 0x100BB79D),  # ... sub 5 entry (link)
                (0x100BB9B0, 0x100BB92F),  # ... sub 8 entry (clear +0x20C)
                (0x100BB6A3, 0x10481CA0),  # sub 1: entity table
                (0x100BB6BF, 0x75CA3B78),  # ... checks the server id at +0x78
                (0x100BB6E6, 0x000001D8),  # ... writes the name colour at +0x1D8
                (0x100BB6FA, 0x000001D8),  # sub 2: writes +0x1D8 ...
                (0x100BB6FE, 0x83660017),  # ... with 0x17
                (0x100BB785, 0x1035E000),  # sub 3/4: motion tag table
                (0x100BB78B, 0x00000168),  # ... writes the tag at +0x168
                (0x100BB82E, 0x000000A0),  # sub 5: actor object at record +0xA0
                (0x100BB842, 0x00000798),  # ... writes the leader at actor +0x798
                (0x100BB8B6, 0x00000798),  # sub 6: clears actor +0x798
                (0x100BB91D, 0x0000020C),  # sub 7: writes the operand at +0x20C
                (0x100BB977, 0x0000020C),  # sub 8: clears +0x20C
            ),
        },
        "event_look": {
            # Look state of event actors, from a static reading of the talk writer (0x10087F00) and the
            # look reader (0x100D5B10) in the pinned November image. Contract: EVENT_LOOK_RULE below.
            "table": 0x10481CA0,  # array of actor record pointers, 4 bytes per slot index
            "slots": 0x900,
            "flags": 0x120,  # u32 on the record
            "built": 0x200,  # flag bit: the model is built. The talk writer requires it of the actor and its listener
            "mode_word": 0x12C,  # u32 on the record; bits 8-9 select the look source
            "listener": 0x146,  # u16 on the record: slot index of the listener
            "attach": 0x148,  # u16 on the record: listener attach point, 0xFFFF asks for the end of the look
            "model": 0xA0,  # record: pointer to the drawn actor, 0 before one exists
            "look_flags": 0x840,  # u32 on the drawn actor: bit 0 event look, bit 1 no look
            "look_point": 0x848,  # four f32 on the drawn actor: x, height, north, state
            "instance": 0x6B8,  # drawn actor: pointer to the model instance (+0x674 list, +0x44 head)
            "bend_point": 0xB0,  # four f32 on the instance: actor-local x, height, north, weight
            "signature": (
                (0x10087F18, 0x000000A0),  # talk writer: drawn actor pointer
                (0x10087F30, 0x0000012C),  # ... look source word
                (0x10087F47, 0x00000148),  # ... attach point
                (0x1008810E, 0x00000146),  # ... listener index
                (0x10088115, 0x10481CA0),  # ... actor table
                (0x1008811F, 0x00000120),  # ... listener flag word
                (0x100D5B1A, 0x00000674),  # look reader: instance list
                (0x1002B5A0, 0xC344418D),  # ... list head at +0x44
                (0x100D5B4B, 0x00000840),  # ... look flags
                (0x100D5C94, 0x0000084C),  # ... look point height
                (0x100D5E62, 0x000000B0),  # ... bend point
                (0x100D5E04, 0x000000BC),  # ... weight
            ),
        },
        "event_d8": {
            # Per-actor rotation fields that event opcode 0xD8 writes, and the number prompt that
            # feeds its operands, from a static reading of the 0xD8 handler (0x100BC060) and the
            # opcode 0x71 subs 0x12 and 0x13 in the pinned November tree. Static-read-only: unchecked
            # live. Contract: EVENT_D8_RULE below.
            "table": 0x10481CA0,  # array of entity record pointers, 4 bytes per slot index
            "slots": 0x900,
            "server_id": 0x78,  # u32 on the record
            "model_id": 0xFC,  # u16 on the record, set by the 0x00E model update
            "source": 0x34,  # four u32 words on the record that sub 0 copies
            "actor": 0xD4,  # record: pointer to the object that 0xD8 edits, zero while absent
            "model": 0x260,  # that object: pointer to the sub-object that holds the rotation
            "rotation": 0x150,  # four float words on the sub-object: subs 1 to 3 write the first three
            "turn": 0x40C90E56,  # float bits of the full-turn constant (6.283)
            "units": 4096,  # operand units per full turn
            "prompt_pending": 0x1048AAE0,  # u8: set while the number prompt waits for its answer
            "prompt_text": 0x10489890,  # 16 bytes: the text the prompt returned; 0x71 sub 0x13 reads it
            "prompt_text_size": 16,
            "signature": (
                (0x100BCCC0, 0x100BC93F),  # event dispatcher table slot 0xD8
                (0x100BC940, 0xFFFFF71C),  # ... its stub calls the 0xD8 handler 0x100BC060
                (0x100BC09D, 0x10481CA0),  # handler: entity table
                (0x100BC0AB, 0x000000D4),  # ... object pointer at record +0xD4
                (0x100BC0DF, 0x100BC24C),  # ... sub-selector jump table
                (0x100BC24C, 0x100BC0E3),  # ... sub 0 entry (copy)
                (0x100BC250, 0x100BC12D),  # ... sub 1 entry
                (0x100BC254, 0x100BC169),  # ... sub 2 entry
                (0x100BC258, 0x100BC1A5),  # ... sub 3 entry
                (0x100BC25C, 0x100BC1BD),  # ... sub 4 entry (all three)
                (0x100BC0E5, 0x00000260),  # sub 0: sub-object at object +0x260
                (0x100BC0E9, 0x8934508B),  # ... reads record +0x34
                (0x100BC0EE, 0x00000150),  # ... writes sub-object +0x150
                (0x100BC11C, 0x0000015C),  # ... through +0x15C
                (0x100BC14C, 0x1032AD2C),  # sub 1: operand times the full-turn constant
                (0x100BC152, 0x10331250),  # ... times 1/4096
                (0x100BC158, 0x00000150),  # ... stored at +0x150
                (0x100BC194, 0x00000154),  # sub 2: stored at +0x154
                (0x100BC239, 0x00000158),  # sub 3: stored at +0x158
                (0x1032AD2C, 0x40C90E56),  # the full-turn constant, 6.283
                (0x10331250, 0x39800000),  # 1/4096
                (0x10098183, 0x000000FC),  # model-id predicate: reads record +0xFC
                (0x1009CA38, 0x000000FC),  # 0x00E model update: writes record +0xFC
                (0x100BCB24, 0x100BC617),  # event dispatcher table slot 0x71
                (0x100B7E45, 0x100B8320),  # 0x71 handler: sub jump table
                (0x100B8338, 0x100B7F69),  # ... sub 0x12 entry (open the prompt)
                (0x100B8334, 0x100B7F90),  # ... sub 0x13 entry (read the answer)
                (0x100B7F91, 0x1048AAE0),  # sub 0x13: waits on the pending byte
                (0x100B7F9E, 0x10489890),  # ... converts the text buffer to a number
                (0x100B83DE, 0x10489890),  # prompt callback: copies the answer to the buffer
                (0x100B83FE, 0x1048AAE0),  # ... and clears the pending byte
            ),
        },
    },
}
# The december candidate (cee185c, upstream v0.4.28 with the fork patches) maps the same game DLL at the
# same base. A live probe on 2026-12-19 matched every signature above and read sane values (kuluu-next-kva4.2).
PINS[("cee185c448bb2f2b0b2b3991d84532d819d8b327", "30261102_0")] = PINS[("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")]
# The draw-log clone xi-ref-fog changes only the host's runtime/portable/d3d8.c, so the game DLL and its
# addresses are those of the plain pin (scripts/reference-patches/fog-light-drawlog.json).
DRAWLOG_COMMITS = (
    "c99668e86582bf24cc076e8a42fbabf72325cb6b",
    "ec890205b415749ed21c7d4b33122db136d54e26",
    "1a0bd9af3b95ceb4a30ac2df143cd7fd58cf2d2f",
)


def alias_drawlog_pins(pins):
    """Give each draw-log build the address table that `pins` holds for the plain pin."""
    for commit in DRAWLOG_COMMITS:
        pins[(commit, "30261102_0")] = pins[("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", "30261102_0")]


alias_drawlog_pins(PINS)

FORBIDDEN = ("write_", "alloc", "ffi.cast", "ffi.", "os.", "io.", "require", "load")

TEMPLATE = """
local m = xi.memory
local out = { sig = { m.read_uint32(@SIG_ADDR@), m.read_uint32(@SIG_ADDR@ + 4) }, options = {} }
local base = m.read_uint32(m.read_uint32(@SINGLETON@) + 4)
for _, n in ipairs({ @OPTIONS@ }) do
  out.options[tostring(n)] = m.read_int32(base + @STRIDE@ * n + @VALUE@)
end
out.counter = m.read_int32(@COUNTER@)
out.limit = m.read_int32(@LIMIT@)
return out
"""


class ReadbackError(Exception):
    pass


def guard(code):
    """Refuse templates that could write or reach outside xi.memory reads."""
    for word in FORBIDDEN:
        if word in code:
            raise ReadbackError(f"template contains forbidden text {word!r}")
    return code


def lookup_pin(commit, game):
    pin = PINS.get((commit, game))
    if pin is None:
        known = ", ".join(f"{c[:7]}/{g}" for c, g in PINS)
        raise ReadbackError(f"no address table for reference {commit[:7]} game {game}; known: {known}")
    return pin


def build_code(pin, options):
    for n in options:
        if not isinstance(n, int) or not 0 <= n < 0x400:
            raise ReadbackError(f"option number out of range: {n!r}")
    sig_addr, _, _ = pin["signature"]
    subs = {
        "@SIG_ADDR@": str(sig_addr),
        "@SINGLETON@": str(pin["config_singleton"]),
        "@OPTIONS@": ", ".join(str(n) for n in options),
        "@STRIDE@": str(pin["entry_stride"]),
        "@VALUE@": str(pin["entry_value"]),
        "@COUNTER@": str(pin["model_counter"]),
        "@LIMIT@": str(pin["model_limit"]),
    }
    code = TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, value)
    return guard(code)


def check_signature(pin, sig):
    _, w0, w1 = pin["signature"]
    got = [int(x) & 0xFFFFFFFF for x in sig]
    if got != [w0, w1]:
        raise ReadbackError(
            f"code signature mismatch at {pin['signature'][0]:#x}: got {got[0]:#x} {got[1]:#x}; "
            "this is not the recorded build"
        )


SUN_TEMPLATE = """
local m = xi.memory
local out = { sig = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
@BOXSIG@
local function floats(a, n)
  local t = {}
  for i = 0, n - 1 do t[i + 1] = m.read_float(a + 4 * i) end
  return t
end
local ok, err = pcall(function()
  local env = m.read_uint32(@ENV@)
  local rnd = m.read_uint32(@RENDERER@)
  local holder = m.read_uint32(@HOLDER@)
  if env == 0 or rnd == 0 or holder == 0 then error('scene objects not created') end
  out.travel = floats(env + @TRAVEL@, 3)
  out.anchor = floats(env + @ANCHOR@, 3)
  out.override = m.read_int32(env + @OVERRIDE@)
  out.tilt = m.read_int16(env + @TILT@)
  local cam = m.read_uint32(m.read_uint32(@GAME@) + @CAMSLOT@)
  if cam ~= 0 then out.eye = floats(cam + @EYE@, 3) end
  out.view = floats(holder + @VIEW@, 16)
  out.proj = floats(rnd + @PROJ@, 16)
  out.half = floats(rnd + @HALF@, 2)
  local dev = m.read_uint32(rnd + @DEVICE@)
  local rec = dev + @VPTABLE@ + @VPSTRIDE@ * m.read_uint8(dev + @VPINDEX@)
  out.viewport = { m.read_int32(rec + 8), m.read_int32(rec + 12) }
@BOXREAD@
end)
if not ok then out.error = tostring(err) end
return out
"""

# SUN_RULE, in our words, from the lens-flare draw (0x100548D0) and its projection helper:
# - A point p goes through the view matrix as a row vector (affine part), then through the
#   projection. Only clip x, clip y and clip w are used.
# - The point is in front when clip w >= 0; the flare and glare are skipped when w < 0.
# - Screen x = (x / |w| + 1) * width / 2 and screen y = (1 - y / |w|) * height / 2, in viewport
#   pixels with y down. A w of exactly 0 counts as 1. The viewport origin is not added.
# - The disc sits at eye + 1000 S, where S is the unit direction to the sun, so the eye cancels in
#   view space. The primary reading projects 1000 S through the view rotation; the anchor reading
#   projects the stored world anchor through the full view as a cross-check of the same frame.
SUN_DISTANCE = 1000.0


BOX_SIG_LUA = """out.boxsig = {}
for _, a in ipairs({ @BOXSIGADDRS@ }) do out.boxsig[#out.boxsig + 1] = m.read_uint32(a) end"""

BOX_READ_LUA = """  out.box = {}
  for _, a in ipairs({ @BOXVERTS@ }) do out.box[#out.box + 1] = { m.read_float(a), m.read_float(a + 4) } end"""

# SUN_BOX_RULE, in our words, from the flare draw (0x100548D0) and the occlusion query
# (0x1006C280, 0x1006C300, 0x1006C530):
# - The flare draw builds a rectangle centred on the projected sun. Its half-size is the viewport
#   width / 32 by the viewport height / 32, so the box is W/16 by H/16.
# - The query converts each edge to an integer, truncating toward zero, and sorts the edges.
#   Left and top are clamped to no less than -256; right and bottom to less than size + 256.
# - The box writer stores that rectangle, not yet clipped to the viewport, as the corners of a
#   pre-transformed quad in a static vertex buffer. The values stay there until the next query.
# - The writer runs only when part of the box is on screen. Other occlusion-query callers write
#   the same buffer, so a reading is the sun box only when its centre is on the projected sun.


def build_sun_code(pin, box=False):
    sun = pin.get("sun")
    if not sun:
        raise ReadbackError("this reference pin has no sun layout")
    if box and not sun.get("box"):
        raise ReadbackError("this reference pin has no sun box layout")
    boxsig = BOX_SIG_LUA.replace("@BOXSIGADDRS@", ", ".join(str(a) for a, _ in sun["box"]["signature"])) if box else ""
    boxread = BOX_READ_LUA.replace("@BOXVERTS@", ", ".join(str(a) for a in sun["box"]["vertices"])) if box else ""
    subs = {
        "@BOXSIG@": boxsig, "@BOXREAD@": boxread,
        "@SIGADDRS@": ", ".join(str(a) for a, _ in sun["signature"]),
        "@ENV@": sun["environment"], "@RENDERER@": sun["renderer"], "@HOLDER@": sun["view_holder"],
        "@TRAVEL@": sun["travel_dir"], "@ANCHOR@": sun["anchor"],
        "@OVERRIDE@": sun["clock_override"], "@TILT@": sun["tilt"],
        "@GAME@": sun["game"], "@CAMSLOT@": sun["camera_slot"], "@EYE@": sun["eye"],
        "@VIEW@": sun["view"], "@PROJ@": sun["projection"], "@HALF@": sun["half_size"],
        "@DEVICE@": sun["device"], "@VPTABLE@": sun["viewport_table"],
        "@VPSTRIDE@": sun["viewport_stride"], "@VPINDEX@": sun["viewport_index"],
    }
    code = SUN_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def check_sun_signature(pin, sig):
    expected = [word for _, word in pin["sun"]["signature"]]
    got = [int(x) & 0xFFFFFFFF for x in sig or []]
    if got != expected:
        bad = next((i for i, (g, e) in enumerate(zip(got, expected)) if g != e), min(len(got), len(expected)))
        where = pin["sun"]["signature"][bad][0] if bad < len(expected) else pin["sun"]["signature"][-1][0]
        raise ReadbackError(f"sun code signature mismatch at {where:#x}; this is not the recorded build")


def project(point, view, proj, half, translate=True):
    """Screen (x, y) in viewport pixels, y down, and clip w, by SUN_RULE."""
    v = [sum(point[i] * view[4 * i + j] for i in range(3)) + (view[12 + j] if translate else 0.0)
         for j in range(3)]
    x, y, w = (sum(v[i] * proj[4 * i + j] for i in range(3)) + proj[12 + j] for j in (0, 1, 3))
    d = abs(w) if w != 0 else 1.0
    return (x / d + 1.0) * half[0], (1.0 - y / d) * half[1], w


def _finite(values, n, name):
    if not isinstance(values, list) or len(values) != n:
        raise ReadbackError(f"sun reply field {name} is not {n} numbers")
    out = [float(v) for v in values]
    if not all(math.isfinite(v) for v in out):
        raise ReadbackError(f"sun reply field {name} is not finite")
    return out


def sun_screen_of(reply, pin):
    """The sun screen anchor from one SUN_TEMPLATE reply, in the pair_state sun_screen schema.

    x, y and screen_px are viewport pixels with y down; u and v divide them by the viewport size.
    sun_direction uses Kuluu's Bevy axes (x, -y, -z); sun_direction_ffxi keeps FFXI axes (Y down).
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected sun reply: {reply!r}"[:200])
    check_sun_signature(pin, reply["sig"])
    if reply.get("error"):
        raise ReadbackError(f"sun readback failed: {reply['error']}")
    travel = _finite(reply.get("travel"), 3, "travel")
    anchor = _finite(reply.get("anchor"), 3, "anchor")
    view = _finite(reply.get("view"), 16, "view")
    proj = _finite(reply.get("proj"), 16, "proj")
    half = _finite(reply.get("half"), 2, "half")
    width, height = (int(v) for v in _finite(reply.get("viewport"), 2, "viewport"))
    length = math.sqrt(sum(t * t for t in travel))
    if length < 1e-6 or half[0] <= 0 or half[1] <= 0:
        raise ReadbackError("sun direction or viewport is empty")
    to_sun = [-t / length for t in travel]
    x, y, w = project([SUN_DISTANCE * s for s in to_sun], view, proj, half, translate=False)
    ax, ay, aw = project(anchor, view, proj, half)
    in_front = w >= 0
    on_screen = in_front and 0 <= x <= width and 0 <= y <= height
    eye = reply.get("eye")
    return {
        "x": round(x, 2) if in_front else None,
        "y": round(y, 2) if in_front else None,
        "u": round(x / width, 5) if in_front and width else None,
        "v": round(y / height, 5) if in_front and height else None,
        "screen_px": [round(x, 2), round(y, 2)] if in_front else None,
        "in_front": in_front,
        "on_screen": on_screen,
        "target_size_px": [width, height],
        "sun_direction": [round(to_sun[0], 5), round(-to_sun[1], 5), round(-to_sun[2], 5)],
        "sun_direction_ffxi": [round(s, 5) for s in to_sun],
        "sun_above_horizon": to_sun[1] < 0,
        "anchor_px": [round(ax, 2), round(ay, 2)] if aw >= 0 else None,
        "tilt_deg": reply.get("tilt"),
        "clock_override_ticks": reply.get("override"),
        "eye": [round(float(e), 3) for e in eye] if isinstance(eye, list) else None,
    }


def read_sun_screen(ctl, pin):
    return sun_screen_of(ctl.lua(build_sun_code(pin)), pin)


def check_box_signature(pin, sig):
    expected = [word for _, word in pin["sun"]["box"]["signature"]]
    got = [int(x) & 0xFFFFFFFF for x in sig or []]
    if got != expected:
        bad = next((i for i, (g, e) in enumerate(zip(got, expected)) if g != e), min(len(got), len(expected)))
        table = pin["sun"]["box"]["signature"]
        where = table[bad][0] if bad < len(expected) else table[-1][0]
        raise ReadbackError(f"sun box code signature mismatch at {where:#x}; this is not the recorded build")


def box_of(corners, size, clamp_px):
    """One box rectangle from the four (x, y) quad corners in SUN_BOX_RULE order.

    `consistent` is False when the corners do not form one axis-aligned rectangle, for example
    a read torn by a concurrent write. `clamped` is True when an edge sits on the -256 or
    size + 256 clamp, so the extent is not the box size.
    """
    if not isinstance(corners, list) or len(corners) != 4:
        raise ReadbackError("sun box reply is not four corners")
    pts = [_finite(c, 2, "box corner") for c in corners]
    (l0, t0), (r0, t1), (l1, b0), (r1, b1) = pts
    left, top, right, bottom = l0, t0, r0, b0
    consistent = l0 == l1 and r0 == r1 and t0 == t1 and b0 == b1 and right > left and bottom > top
    width, height = size
    clamped = left <= -clamp_px or top <= -clamp_px or right >= width + clamp_px or bottom >= height + clamp_px
    return {
        "left": left, "top": top, "right": right, "bottom": bottom,
        "width": right - left, "height": bottom - top,
        "centre": [(left + right) / 2, (top + bottom) / 2],
        "consistent": consistent, "clamped": clamped,
    }


def sun_box_of(reply, pin, centre_tol_px=4.0):
    """The sun screen anchor and the occlusion box from one reply of build_sun_code(pin, box=True).

    The box is in viewport pixels, y down. `matches_sun` holds when the box is consistent,
    not clamped, and its centre lies within `centre_tol_px` of the projected sun on both axes.
    Only a matching box is the sun box (SUN_BOX_RULE).
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "boxsig" not in reply:
        raise ReadbackError(f"unexpected sun box reply: {reply!r}"[:200])
    check_box_signature(pin, reply["boxsig"])
    sun = sun_screen_of(reply, pin)
    box = box_of(reply.get("box"), sun["target_size_px"], pin["sun"]["box"]["clamp_px"])
    if sun["in_front"]:
        dx, dy = box["centre"][0] - sun["x"], box["centre"][1] - sun["y"]
        box["centre_error_px"] = [round(dx, 2), round(dy, 2)]
        near = abs(dx) <= centre_tol_px and abs(dy) <= centre_tol_px
    else:
        box["centre_error_px"], near = None, False
    box["matches_sun"] = bool(near and box["consistent"] and not box["clamped"])
    return {"sun": sun, "box": box}


def read_sun_box(ctl, pin, samples=1, interval=0.5, centre_tol_px=4.0, sleep=time.sleep):
    """`samples` readings `interval` seconds apart. Each is {"t", "sun", "box"}."""
    code = build_sun_code(pin, box=True)
    out = []
    for i in range(max(1, int(samples))):
        if i:
            sleep(interval)
        reading = sun_box_of(ctl.lua(code), pin, centre_tol_px)
        reading["t"] = round(time.time(), 3)
        out.append(reading)
    return out


CLOCK_TEMPLATE = """
local m = xi.memory
local out = { sig = { m.read_uint32(@SIG_ADDR@), m.read_uint32(@SIG_ADDR@ + 4) } }
out.sync = m.read_uint32(@SYNC@) % 256
out.scene = m.read_uint32(@SCENE@)
out.logical = m.read_uint32(@LOGICAL@)
local env = m.read_uint32(@ENV@)
if env ~= 0 then out.override = m.read_int32(env + @OVERRIDE@) end
return out
"""

# CLOCK_RULE, in our words, from the event opcode that holds the scene hour and the per-frame clock update:
# - The auto-sync flag is 1 while the logical clock follows server Vana time and 0 while an event holds it.
# - The scene clock is a copy of the logical clock made every frame. Lighting reads it.
# - Ticks are 1/60 Vana second: 3600 per minute, 216000 per hour, 5184000 per day.
# - The environment override slot is a separate path set only by one zone effect stage. An event hold
#   leaves it at -1, so it is reported apart and never decides the hold.
CLOCK_TICKS_PER_DAY = 5184000


def build_clock_code(pin):
    clock = pin.get("clock")
    if not clock:
        raise ReadbackError("this reference pin has no clock layout")
    subs = {
        "@SIG_ADDR@": pin["signature"][0], "@SYNC@": clock["sync_flag"], "@SCENE@": clock["scene_clock"],
        "@LOGICAL@": clock["logical_clock"], "@ENV@": clock["environment"], "@OVERRIDE@": clock["clock_override"],
    }
    code = CLOCK_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def clock_of(reply, pin):
    """The scene clock hold from one CLOCK_TEMPLATE reply, in the pair_state clock_hold schema.

    `active` follows the sync flag; hour, minute and ticks come from the scene clock. The env
    override slot is returned as `env_override_ticks` (-1 = none, None when no environment).
    Fails closed on a code-signature mismatch.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected clock reply: {reply!r}"[:200])
    check_signature(pin, reply["sig"])
    values = {k: reply.get(k) for k in ("sync", "scene", "logical")}
    if any(not isinstance(v, int) or isinstance(v, bool) for v in values.values()):
        raise ReadbackError(f"clock reply fields unreadable: {values!r}")
    if values["sync"] not in (0, 1):
        raise ReadbackError(f"clock sync flag is not 0 or 1: {values['sync']!r}")
    scene = values["scene"] & 0xFFFFFFFF
    if scene >= CLOCK_TICKS_PER_DAY:
        raise ReadbackError(f"scene clock ticks out of range: {scene}")
    minutes = scene // 3600
    override = reply.get("override")
    return {"active": values["sync"] == 0, "ticks": scene, "hour": minutes // 60, "minute": minutes % 60,
            "env_override_ticks": override if isinstance(override, int) and not isinstance(override, bool) else None}


def read_clock(ctl, pin):
    return clock_of(ctl.lua(build_clock_code(pin)), pin)


MOON_TEMPLATE = """
local m = xi.memory
local out = { sig = {}, moonsig = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
for _, a in ipairs({ @MOONSIGADDRS@ }) do out.moonsig[#out.moonsig + 1] = m.read_uint32(a) end
local function floats(a, n)
  local t = {}
  for i = 0, n - 1 do t[i + 1] = m.read_float(a + 4 * i) end
  return t
end
local ok, err = pcall(function()
  out.scene = m.read_uint32(@SCENE@)
  local env = m.read_uint32(@ENV@)
  local rnd = m.read_uint32(@RENDERER@)
  local holder = m.read_uint32(@HOLDER@)
  if env == 0 or rnd == 0 or holder == 0 then error('scene objects not created') end
  out.vector = floats(env + @VECTOR@, 3)
  out.anchor = floats(env + @ANCHOR@, 3)
  out.vector_copy = floats(env + @VCOPY@, 3)
  out.anchor_copy = floats(env + @ACOPY@, 3)
  out.override = m.read_int32(env + @OVERRIDE@)
  out.tilt = m.read_int16(env + @TILT@)
  local rec = m.read_uint32(env + @RECORD@)
  if rec ~= 0 then out.record_flag = m.read_uint8(rec) % 2 end
  local cam = m.read_uint32(m.read_uint32(@GAME@) + @CAMSLOT@)
  if cam ~= 0 then out.eye = floats(cam + @EYE@, 3) end
  out.view = floats(holder + @VIEW@, 16)
  out.proj = floats(rnd + @PROJ@, 16)
  out.half = floats(rnd + @HALF@, 2)
  local dev = m.read_uint32(rnd + @DEVICE@)
  local vp = dev + @VPTABLE@ + @VPSTRIDE@ * m.read_uint8(dev + @VPINDEX@)
  out.viewport = { m.read_int32(vp + 8), m.read_int32(vp + 12) }
end)
if not ok then out.error = tostring(err) end
return out
"""

# MOON_RULE, in our words, from the celestial update (0x10188CF0), its caller (0x10188CE4), the
# moon anchor getter (0x10188480) and the attached-generator placement (0x1003BE10):
# - Each frame the update receives the scene clock in ticks of 1/60 Vana second. A clock override
#   of 0 or more on the environment replaces it.
# - The angle a = ticks x (1 / 5184000) x 6.283, stored as f32. 6.283 stands for 2 pi, so a is 0 at
#   00:00 and about pi at 12:00.
# - The moon vector v = (sin a, cos a, 0), in FFXI axes with Y down. A non-zero tilt word rotates
#   it about the world X axis by tilt x 0.0174528 radians, as for the sun.
# - The moon is at -v: overhead at 00:00, toward -X at 06:00 on the horizon, below 06:00 to 18:00.
#   Its elevation is asin(cos a) with no tilt, so 03:00 gives 45 degrees.
# - The anchor = camera eye - 900 v. The Moon-attached generators take the anchor through the view
#   matrix and draw in view space, so the eye cancels and only the view rotation moves the moon.
# - The sun is computed after the moon from a + 3.1415, so the moon is opposite the sun.
# - When bit 0 of the first byte of the environment record is set, the update keeps preset vectors
#   and writes no moon fields. The reading reports that flag; the vectors are then stale.
# - The generator's own DAT offsets are not part of the anchor. A drawn disc centre that differs
#   from the projected anchor points to such an offset.
MOON_DISTANCE = 900.0
MOON_TICK_SCALE = struct.unpack("<f", struct.pack("<I", 0x344F204A))[0]
MOON_TWO_PI = struct.unpack("<f", struct.pack("<I", 0x40C90E56))[0]
MOON_DEG_TO_RAD = 0.017452778294682503


def _f32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def predicted_moon_ffxi(ticks, tilt_deg=0):
    """The unit direction to the moon in FFXI axes (Y down) for `ticks` and a tilt, by MOON_RULE."""
    angle = _f32(ticks * MOON_TICK_SCALE * MOON_TWO_PI)
    phi = _f32(tilt_deg * MOON_DEG_TO_RAD)
    s, c = _f32(math.sin(angle)), _f32(math.cos(angle))
    return [-s, -c * math.cos(phi), -c * math.sin(phi)]


def elevation_deg(to_body_ffxi):
    """Degrees above the horizon of an FFXI-axis direction (Y down)."""
    return math.degrees(math.asin(max(-1.0, min(1.0, -to_body_ffxi[1]))))


def azimuth_deg(to_body_ffxi):
    """Horizontal bearing in degrees: 0 toward +X, 90 toward +Z, 180 toward -X (Selbina 'due west')."""
    return math.degrees(math.atan2(to_body_ffxi[2], to_body_ffxi[0])) % 360.0


def build_moon_code(pin):
    sun, moon = pin.get("sun"), pin.get("moon")
    if not sun or not moon:
        raise ReadbackError("this reference pin has no moon layout")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in sun["signature"]),
        "@MOONSIGADDRS@": ", ".join(str(a) for a, _ in moon["signature"]),
        "@SCENE@": moon["scene_clock"], "@ENV@": moon["environment"],
        "@RENDERER@": sun["renderer"], "@HOLDER@": sun["view_holder"],
        "@VECTOR@": moon["vector"], "@ANCHOR@": moon["anchor"],
        "@VCOPY@": moon["vector_copy"], "@ACOPY@": moon["anchor_copy"],
        "@OVERRIDE@": moon["clock_override"], "@TILT@": moon["tilt"], "@RECORD@": moon["record"],
        "@GAME@": sun["game"], "@CAMSLOT@": sun["camera_slot"], "@EYE@": sun["eye"],
        "@VIEW@": sun["view"], "@PROJ@": sun["projection"], "@HALF@": sun["half_size"],
        "@DEVICE@": sun["device"], "@VPTABLE@": sun["viewport_table"],
        "@VPSTRIDE@": sun["viewport_stride"], "@VPINDEX@": sun["viewport_index"],
    }
    code = MOON_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def check_moon_signature(pin, sig):
    expected = [word for _, word in pin["moon"]["signature"]]
    got = [int(x) & 0xFFFFFFFF for x in sig or []]
    if got != expected:
        bad = next((i for i, (g, e) in enumerate(zip(got, expected)) if g != e), min(len(got), len(expected)))
        table = pin["moon"]["signature"]
        where = table[bad][0] if bad < len(expected) else table[-1][0]
        raise ReadbackError(f"moon code signature mismatch at {where:#x}; this is not the recorded build")


def _angle_deg(a, b):
    """Angle between two directions; atan2 keeps precision for near-equal vectors."""
    cross = (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
    return math.degrees(math.atan2(math.hypot(*cross), sum(x * y for x, y in zip(a, b))))


def moon_screen_of(reply, pin):
    """The moon direction, clock and screen anchor from one MOON_TEMPLATE reply.

    Screen fields are viewport pixels with y down, as in sun_screen_of. `screen_px` projects
    900 x the moon direction through the view rotation; `anchor_px` projects the stored anchor
    through the full view as a cross-check. `focal_px` is the vertical focal length in pixels,
    projection m22 x height / 2. `predicted_*` apply MOON_RULE to the effective clock and tilt;
    `direction_error_deg` compares that with the stored vector. Fails closed on any signature
    mismatch, a reported error, or malformed fields.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply or "moonsig" not in reply:
        raise ReadbackError(f"unexpected moon reply: {reply!r}"[:200])
    check_sun_signature(pin, reply["sig"])
    check_moon_signature(pin, reply["moonsig"])
    if reply.get("error"):
        raise ReadbackError(f"moon readback failed: {reply['error']}")
    scene = reply.get("scene")
    if not isinstance(scene, int) or isinstance(scene, bool) or not 0 <= scene < CLOCK_TICKS_PER_DAY:
        raise ReadbackError(f"moon reply scene clock unreadable: {scene!r}")
    vector = _finite(reply.get("vector"), 3, "vector")
    anchor = _finite(reply.get("anchor"), 3, "anchor")
    view = _finite(reply.get("view"), 16, "view")
    proj = _finite(reply.get("proj"), 16, "proj")
    half = _finite(reply.get("half"), 2, "half")
    width, height = (int(v) for v in _finite(reply.get("viewport"), 2, "viewport"))
    length = math.sqrt(sum(v * v for v in vector))
    if length < 1e-6 or half[0] <= 0 or half[1] <= 0:
        raise ReadbackError("moon vector or viewport is empty")
    to_moon = [-v / length for v in vector]
    override = reply.get("override")
    override = override if isinstance(override, int) and not isinstance(override, bool) else None
    tilt = reply.get("tilt")
    tilt = tilt if isinstance(tilt, int) and not isinstance(tilt, bool) else 0
    ticks = override if override is not None and override >= 0 else scene
    predicted = predicted_moon_ffxi(ticks, tilt)
    x, y, w = project([MOON_DISTANCE * c for c in to_moon], view, proj, half, translate=False)
    ax, ay, aw = project(anchor, view, proj, half)
    in_front = w >= 0
    eye = reply.get("eye")
    eye = _finite(eye, 3, "eye") if eye is not None else None
    copies = (reply.get("vector_copy"), reply.get("anchor_copy"))
    minutes = scene // 3600
    record_flag = reply.get("record_flag")
    return {
        "hour": minutes // 60, "minute": minutes % 60, "ticks": scene, "effective_ticks": ticks,
        "x": round(x, 2) if in_front else None,
        "y": round(y, 2) if in_front else None,
        "u": round(x / width, 5) if in_front and width else None,
        "v": round(y / height, 5) if in_front and height else None,
        "screen_px": [round(x, 2), round(y, 2)] if in_front else None,
        "in_front": in_front,
        "on_screen": in_front and 0 <= x <= width and 0 <= y <= height,
        "target_size_px": [width, height],
        "focal_px": round(proj[5] * half[1], 2),
        "moon_direction": [round(to_moon[0], 5), round(-to_moon[1], 5), round(-to_moon[2], 5)],
        "moon_direction_ffxi": [round(c, 5) for c in to_moon],
        "elevation_deg": round(elevation_deg(to_moon), 3),
        "azimuth_deg": round(azimuth_deg(to_moon), 3),
        "moon_above_horizon": to_moon[1] < 0,
        "predicted_direction_ffxi": [round(c, 5) for c in predicted],
        "predicted_elevation_deg": round(elevation_deg(predicted), 3),
        "direction_error_deg": round(_angle_deg(to_moon, predicted), 4),
        "anchor_px": [round(ax, 2), round(ay, 2)] if aw >= 0 else None,
        "anchor_distance": round(math.dist(anchor, eye), 3) if eye else None,
        "copies_match": copies == (reply.get("vector"), reply.get("anchor")),
        "update_skipped": bool(record_flag) if record_flag is not None else None,
        "tilt_deg": tilt,
        "clock_override_ticks": override,
        "eye": [round(e, 3) for e in eye] if eye else None,
    }


def read_moon_screen(ctl, pin, samples=1, interval=0.5, sleep=time.sleep):
    """`samples` moon readings `interval` seconds apart, each with a host time `t`."""
    code = build_moon_code(pin)
    out = []
    for i in range(max(1, int(samples))):
        if i:
            sleep(interval)
        reading = moon_screen_of(ctl.lua(code), pin)
        reading["t"] = round(time.time(), 3)
        out.append(reading)
    return out


def moon_hour_table(hours, pitch_rad, focals_px, height=720, tilt_deg=0):
    """Predicted moon elevation and screen y per hour, from MOON_RULE alone (unobserved).

    The camera is assumed to face the moon's bearing with no roll, pitched up by `pitch_rad`.
    Screen y is height / 2 - focal x tan(elevation - pitch), y down; None when the moon is
    90 degrees or more from the view axis. `focals_px` maps a label to a vertical focal in pixels.
    """
    rows = []
    for hour in hours:
        ticks = int(round(float(hour) * 216000)) % CLOCK_TICKS_PER_DAY
        to_moon = predicted_moon_ffxi(ticks, tilt_deg)
        elev = elevation_deg(to_moon)
        off = math.radians(elev) - pitch_rad
        minute = round(ticks / 3600) % 1440
        row = {"hour": float(hour), "hhmm": f"{minute // 60:02d}:{minute % 60:02d}",
               "elevation_deg": round(elev, 2), "azimuth_deg": round(azimuth_deg(to_moon), 1),
               "above_horizon": elev > 0, "y_px": {}}
        for label, focal in focals_px.items():
            row["y_px"][label] = round(height / 2 - focal * math.tan(off), 1) if abs(off) < math.pi / 2 else None
        rows.append(row)
    return rows


WIND_TEMPLATE = """
local m = xi.memory
local out = { sig = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
local env = m.read_uint32(@ENV@)
if env ~= 0 then
  out.a = m.read_uint32(env + @WA@)
  out.b = m.read_uint32(env + @WB@)
  out.a_f = m.read_float(env + @WA@)
  out.b_f = m.read_float(env + @WB@)
end
out.saved_flag = m.read_uint32(@SFLAG@)
out.saved_a = m.read_uint32(@SA@)
out.saved_b = m.read_uint32(@SB@)
return out
"""

# WIND_RULE, in our words, from the event opcode that sets the wind and its save and restore helpers:
# - The root environment holds two 32-bit values at +0x138 and +0x13C. They are the scene wind pair.
# - The first event wind write copies the current pair to two globals and sets a flag. Later
#   writes in the same event overwrite the pair and leave the saved copy alone.
# - The restore helper writes the saved pair back and clears the flag when the event ends.
# - So during the event `saved_flag` is 1 and the saved pair equals the rest values; after it,
#   the flag is 0 and the pair equals the rest values again. The values are read as raw words;
#   `a_f` and `b_f` give the same bits as f32. Their unit is not established.

WEATHER_TEMPLATE = """
local m = xi.memory
local out = { sig = {}, objects = {}, tags = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
out.server = { m.read_uint16(@APPLIED@), m.read_uint16(@OFFSET@), m.read_uint8(@PENDING@), m.read_uint16(@PENDW@) }
local env = m.read_uint32(@ENV@)
if env ~= 0 then
  out.env = 1
  local t = m.read_uint32(env + @TAGTABLE@)
  if t ~= 0 then for i = 0, @TAGS@ - 1 do out.tags[i + 1] = m.read_uint32(t + 4 * i) end end
  local o = m.read_uint32(env + @NEWEST@)
  while o ~= 0 and #out.objects < @MAXOBJ@ do
    out.objects[#out.objects + 1] = { m.read_uint32(o + @TAG@), m.read_int32(o + @REMAIN@),
                                      m.read_int32(o + @DUR@), m.read_float(o + @WEIGHT@) }
    o = m.read_uint32(o + @OLDER@)
  end
end
return out
"""

# WEATHER_RULE, in our words, from the event weather set, the 0x057 store and apply, and the
# environment weather list:
# - The root environment keeps a list of weather objects, newest first. Each object holds a fourcc
#   tag, a remaining and a total transition time, and a blend weight. The newest object is the
#   weather the scene moves toward; its weight reaches 1.0 when its remaining time reaches 0.
# - A 20-entry table on the environment maps a weather number to its tag. A weather whose tag has
#   no data falls back to the "suny" tag or leaves the list unchanged, so the newest tag can differ
#   from the requested number.
# - Event opcode 0xAE sub 0 calls the environment set-weather directly with a weather operand and an
#   offset operand. It does not touch the server weather globals. Packet 0x057 stores a number and an
#   offset, sets a pending flag, and the next frame update applies them and records the number.
# - So after an event weather change the newest tag can differ from the tag of `server.weather`.
#   The event itself restores it only through event opcode 0x78, which sets the environment back to
#   `server.weather` with no transition. A later 0x057 or a zone change also replaces it.
# - Time units are 1/60 Vana'diel second; real seconds are about units / 1500.
WEATHER_UNITS_PER_SECOND = 1500.0

ACTOR_FLAGS_TEMPLATE = """
local m = xi.memory
local out = { sig = {}, slots = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
for _, i in ipairs({ @INDEXES@ }) do
  local p = m.read_uint32(@TABLE@ + 4 * i)
  if p ~= 0 then
    local row = { i }
    for _, w in ipairs({ @WORDS@ }) do row[#row + 1] = m.read_uint32(p + w) end
    local model = m.read_uint32(p + @MODEL@)
    if model ~= 0 then row[#row + 1] = m.read_uint8(model + @BLINK@) else row[#row + 1] = -1 end
    out.slots[#out.slots + 1] = row
  end
end
return out
"""

# ACTOR_FLAGS_RULE, in our words, from the event opcodes that set or clear actor flags:
# - The event object names an actor slot index. The actor table maps the index to a record, or to
#   zero when the slot is empty. Some opcodes act on the event actor, others on an actor that an
#   operand names.
# - Opcode 0x33 sets bit 0x200000 of the u32 at record +0x120 when its operand byte is odd and
#   clears it when even. No other bit changes. The sibling opcodes edit one bit each of the words
#   at +0x120, +0x124, +0x128 and +0x12C, so the reading returns all four words.
# - Bit 0x200000 has no reader of its own. A predicate reads the union of +0x120 bits 0x200000 and
#   0x100000 and +0x128 bit 0x4000. While it holds, the event placement opcodes leave the actor's
#   height alone instead of snapping it to the collision floor. `floor_snap_hold` is that union.
#   The visible effect is inferred from the readers and is not yet confirmed live.
# - Opcode 0x7B sets the u16 at +0x148 to 0xFFFF; `talk` is that low half.
# - Opcode 0x81 writes a byte on the built model: 1 lets the eyes blink, 0 holds them. Event end
#   sets it back to 1. `blink` is that byte, or None before the model exists.
# - Opcodes 0x95 and 0x96 rebuild the model. The rebuild uses +0x12C bits 20-21 while +0x12C bit
#   0x80000 holds, else +0x124 bits 13-14. `model_variant` is that value; `event_model_variant` is
#   the first one, or None outside the 0x95 mode.
# - A reading lists only slots that hold a record. An empty slot has no entry.
MAX_ACTOR_READ = 0x900


def _check_words(table, sig, what):
    expected = [word for _, word in table]
    got = [int(x) & 0xFFFFFFFF for x in sig or []]
    if got != expected:
        bad = next((i for i, (g, e) in enumerate(zip(got, expected)) if g != e), min(len(got), len(expected)))
        where = table[bad][0] if bad < len(table) else table[-1][0]
        raise ReadbackError(f"{what} code signature mismatch at {where:#x}; this is not the recorded build")


def build_wind_code(pin):
    wind = pin.get("wind")
    if not wind:
        raise ReadbackError("this reference pin has no wind layout")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in wind["signature"]),
        "@ENV@": wind["environment"], "@WA@": wind["wind_a"], "@WB@": wind["wind_b"],
        "@SFLAG@": wind["saved_flag"], "@SA@": wind["saved_a"], "@SB@": wind["saved_b"],
    }
    code = WIND_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def wind_of(reply, pin):
    """The scene wind pair from one WIND_TEMPLATE reply.

    Returns {"a", "b"} raw u32 words, {"a_f", "b_f"} as f32, and {"saved": {"active", "a", "b"}}
    for the event-VM save slot. Fails closed on a code-signature mismatch.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected wind reply: {reply!r}"[:200])
    _check_words(pin["wind"]["signature"], reply["sig"], "wind")
    if "a" not in reply or "b" not in reply:
        raise ReadbackError("scene objects not created")
    out = {"a": int(reply["a"]) & 0xFFFFFFFF, "b": int(reply["b"]) & 0xFFFFFFFF,
           "saved": {"active": int(reply.get("saved_flag", 0)) == 1,
                     "a": int(reply.get("saved_a", 0)) & 0xFFFFFFFF, "b": int(reply.get("saved_b", 0)) & 0xFFFFFFFF}}
    for key in ("a_f", "b_f"):
        value = reply.get(key)
        out[key] = float(value) if isinstance(value, (int, float)) and math.isfinite(value) else None
    return out


def read_wind(ctl, pin):
    return wind_of(ctl.lua(build_wind_code(pin)), pin)


def build_weather_code(pin):
    weather = pin.get("weather")
    if not weather:
        raise ReadbackError("this reference pin has no weather layout")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in weather["signature"]),
        "@APPLIED@": weather["applied"], "@OFFSET@": weather["applied_offset"],
        "@PENDING@": weather["pending"], "@PENDW@": weather["pending_weather"],
        "@ENV@": weather["environment"], "@TAGTABLE@": weather["tag_table"], "@TAGS@": weather["tags"],
        "@NEWEST@": weather["newest"], "@MAXOBJ@": weather["max_objects"], "@TAG@": weather["tag"],
        "@REMAIN@": weather["remaining"], "@DUR@": weather["duration"], "@WEIGHT@": weather["weight"],
        "@OLDER@": weather["older"],
    }
    code = WEATHER_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def fourcc(word):
    """The four-character tag stored little-endian in a u32, or None for zero."""
    word = int(word) & 0xFFFFFFFF
    if word == 0:
        return None
    return word.to_bytes(4, "little").decode("ascii", "replace")


def _lua_list(value):
    """A Lua array as decoded from JSON: a list, or a dict keyed "1".."n" (an empty table is {})."""
    if isinstance(value, list):
        return value
    if isinstance(value, dict):
        return [value[k] for k in sorted(value, key=int)]
    raise ReadbackError(f"expected a list, got {value!r}"[:200])


def weather_of(reply, pin):
    """The environment weather and the server weather globals from one WEATHER_TEMPLATE reply.

    Returns {"tag", "weather", "weight", "objects", "server"}. `tag`, `weather` and `weight` describe
    the newest object; `weather` is the first number whose table tag equals that tag. `objects` lists
    every object newest first as {"tag", "weather", "remaining", "duration", "weight"}. `server` holds
    the last applied 0x057 number and offset and the pending store. Fails closed on a code-signature
    mismatch or when the environment does not exist yet.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply or not isinstance(reply.get("server"), (list, dict)):
        raise ReadbackError(f"unexpected weather reply: {reply!r}"[:200])
    _check_words(pin["weather"]["signature"], reply["sig"], "weather")
    if not reply.get("env"):
        raise ReadbackError("scene objects not created")
    tags = [int(t) & 0xFFFFFFFF for t in _lua_list(reply.get("tags", []))]

    def number(tag_word):
        return tags.index(tag_word) if tag_word in tags else None

    objects = []
    for obj in _lua_list(reply.get("objects", [])):
        obj = _lua_list(obj)
        if len(obj) != 4:
            raise ReadbackError("weather reply holds a malformed object")
        word = int(obj[0]) & 0xFFFFFFFF
        weight = float(obj[3])
        objects.append({"tag": fourcc(word), "weather": number(word), "remaining": int(obj[1]),
                        "duration": int(obj[2]), "weight": round(weight, 5) if math.isfinite(weight) else None})
    server = _lua_list(reply["server"])
    if len(server) != 4:
        raise ReadbackError("weather reply holds a malformed server block")
    applied = int(server[0]) & 0xFFFF
    newest = objects[0] if objects else {"tag": None, "weather": None, "weight": None}
    return {
        "tag": newest["tag"], "weather": newest["weather"], "weight": newest["weight"],
        "objects": objects,
        "server": {"weather": applied, "tag": fourcc(tags[applied]) if applied < len(tags) else None,
                   "offset": int(server[1]) & 0xFFFF, "pending": (int(server[2]) & 0xFF) != 0,
                   "pending_weather": int(server[3]) & 0xFFFF},
    }


def read_weather(ctl, pin):
    return weather_of(ctl.lua(build_weather_code(pin)), pin)


def build_actor_flags_code(pin, indexes=None):
    actors = pin.get("actors")
    if not actors:
        raise ReadbackError("this reference pin has no actor flag layout")
    indexes = list(range(actors["slots"])) if indexes is None else list(indexes)
    for i in indexes:
        if not isinstance(i, int) or isinstance(i, bool) or not 0 <= i < actors["slots"]:
            raise ReadbackError(f"actor slot index out of range: {i!r}")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in actors["signature"]),
        "@INDEXES@": ", ".join(str(i) for i in indexes),
        "@TABLE@": actors["table"], "@WORDS@": ", ".join(str(w) for w in actors["words"]),
        "@MODEL@": actors["model"], "@BLINK@": actors["blink"],
    }
    code = ACTOR_FLAGS_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def actor_flags_of(reply, pin):
    """Flag words of the loaded actor slots from one ACTOR_FLAGS_TEMPLATE reply.

    Returns [{"index", "flags", "event_bit", "words", "floor_snap_hold", "talk", "blink",
    "model_variant", "event_model_variant"}] sorted by index. `flags` is the word at +0x120 and
    `event_bit` is its bit that opcode 0x33 edits. `words` maps each flag word offset ("0x120" ...
    "0x148") to its value. ACTOR_FLAGS_RULE defines the rest. Fails closed on a code-signature
    mismatch.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply or not isinstance(reply.get("slots"), list):
        raise ReadbackError(f"unexpected actor flags reply: {reply!r}"[:200])
    actors = pin["actors"]
    _check_words(actors["signature"], reply["sig"], "actor flags")
    offsets = actors["words"]
    rows = []
    for slot in reply["slots"]:
        if not isinstance(slot, list) or len(slot) != 2 + len(offsets):
            raise ReadbackError("actor flags reply holds a malformed slot")
        words = {off: int(v) & 0xFFFFFFFF for off, v in zip(offsets, slot[1:])}
        flags = words[actors["flags"]]
        blink = int(slot[-1])
        mode_word, mode_bit, event_shift = actors["event_model"]
        natural_word, natural_shift = actors["natural_variant"]
        event_variant = (words[mode_word] >> event_shift) & 3 if words[mode_word] & mode_bit else None
        natural = (words[natural_word] >> natural_shift) & 3
        rows.append({"index": int(slot[0]), "flags": flags, "event_bit": bool(flags & actors["event_bit"]),
                     "words": {f"{off:#x}": v for off, v in words.items()},
                     "floor_snap_hold": any(words[off] & bit for off, bit in actors["floor_snap_hold"]),
                     "talk": words[actors["talk"]] & 0xFFFF,
                     "blink": None if blink < 0 else blink,
                     "model_variant": natural if event_variant is None else event_variant,
                     "event_model_variant": event_variant})
    return sorted(rows, key=lambda r: r["index"])


def read_actor_flags(ctl, pin, indexes=None):
    return actor_flags_of(ctl.lua(build_actor_flags_code(pin, indexes)), pin)


ACTOR_POS_TEMPLATE = """
local m, g = xi.memory, xi.game
local out = { sig = {}, slots = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
for _, i in ipairs({ @INDEXES@ }) do
  local p = g.entity(i, 'ActorPointer')
  if p ~= nil and p ~= 0 then
    out.slots[#out.slots + 1] = { i, m.read_float(p + @POS@), m.read_float(p + @POS@ + 4), m.read_float(p + @POS@ + 8) }
  end
end
return out
"""


def build_actor_pos_code(pin, indexes=None):
    actors = pin.get("actors")
    if not actors or "position" not in actors:
        raise ReadbackError("this reference pin has no actor position layout")
    indexes = list(range(actors["slots"])) if indexes is None else list(indexes)
    for i in indexes:
        if not isinstance(i, int) or isinstance(i, bool) or not 0 <= i < actors["slots"]:
            raise ReadbackError(f"actor slot index out of range: {i!r}")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in actors["signature"]),
        "@INDEXES@": ", ".join(str(i) for i in indexes),
        "@POS@": actors["position"],
    }
    code = ACTOR_POS_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def actor_pos_of(reply, pin):
    """Drawn positions of the loaded actor slots from one ACTOR_POS_TEMPLATE reply.

    Returns [{"index", "pos": {"x", "north", "height"}}] sorted by index, in yalms. `height` is
    positive up: the negated record word. Fails closed on a code-signature mismatch.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply or not isinstance(reply.get("slots"), list):
        raise ReadbackError(f"unexpected actor position reply: {reply!r}"[:200])
    _check_words(pin["actors"]["signature"], reply["sig"], "actor position")
    rows = []
    for slot in reply["slots"]:
        if not isinstance(slot, list) or len(slot) != 4:
            raise ReadbackError("actor position reply holds a malformed slot")
        x, down, north = (float(v) for v in slot[1:])
        rows.append({"index": int(slot[0]),
                     "pos": {"x": round(x, 3), "north": round(north, 3), "height": round(-down, 3) + 0.0}})
    return sorted(rows, key=lambda r: r["index"])


def read_actor_pos(ctl, pin, indexes=None):
    return actor_pos_of(ctl.lua(build_actor_pos_code(pin, indexes)), pin)


SE_CONCURRENCY_TEMPLATE = """
local m = xi.memory
local out = { sig = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
out.flag = m.read_uint8(@FLAG@)
out.cap = m.read_uint32(@CAP@)
local pool = m.read_uint32(@POOL@)
if pool ~= 0 then
  out.busy = 0
  for i = 0, @SLOTS@ - 1 do
    if m.read_uint32(pool + i * @STRIDE@ + @BUSY@) ~= 0 then out.busy = out.busy + 1 end
  end
end
return out
"""

# SE_CONCURRENCY_RULE, in our words, from the event opcode 0xD9 handler and the sound-effect start
# routine of the pinned build (docs/se-mixer-reference-observations-20261201.md, Voice limit):
# - The 0xD9 handler reads one operand byte and stores 1 in a global byte when the operand is zero,
#   else 0. So `d9 00` raises and `d9 01` restores.
# - Before each sound-effect start the mixer counts busy slots of its 20-slot pool. It refuses the
#   start when that count is at or over the limit. The limit is the config word `cap` (default 12),
#   or 20 while the flag is set and a second state test passes. That test is not yet understood.
# - The reading returns the flag, the cap word and the busy-slot count at the moment of the read.


def build_se_concurrency_code(pin):
    se = pin.get("se_concurrency")
    if not se:
        raise ReadbackError("this reference pin has no sound concurrency layout")
    code = SE_CONCURRENCY_TEMPLATE
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in se["signature"]), "@FLAG@": se["flag"], "@CAP@": se["cap"],
        "@POOL@": se["pool"], "@SLOTS@": se["pool_slots"], "@STRIDE@": se["slot_stride"], "@BUSY@": se["slot_busy"],
    }
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def se_concurrency_of(reply, pin):
    """The sound-effect concurrency flag from one SE_CONCURRENCY_TEMPLATE reply.

    Returns {"flag", "raised", "raised_limit", "cap", "busy_voices"}. `busy_voices` is None while the
    pool is not allocated. Fails closed on a code-signature mismatch.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply or "flag" not in reply or "cap" not in reply:
        raise ReadbackError(f"unexpected sound concurrency reply: {reply!r}"[:200])
    _check_words(pin["se_concurrency"]["signature"], reply["sig"], "sound concurrency")
    flag = int(reply["flag"]) & 0xFF
    busy = reply.get("busy")
    return {"flag": flag, "raised": flag != 0, "raised_limit": pin["se_concurrency"]["raised_limit"],
            "cap": int(reply["cap"]) & 0xFFFFFFFF, "busy_voices": None if busy is None else int(busy)}


def read_se_concurrency(ctl, pin, samples=1, interval=0.5, sleep=time.sleep):
    """One reading, or with `samples` > 1 a list of readings `interval` seconds apart, each with "t"."""
    code = build_se_concurrency_code(pin)
    if samples <= 1:
        return se_concurrency_of(ctl.lua(code), pin)
    out = []
    for i in range(int(samples)):
        if i:
            sleep(interval)
        reading = se_concurrency_of(ctl.lua(code), pin)
        reading["t"] = round(time.time(), 3)
        out.append(reading)
    return {"samples": out, "peak_busy": max((r["busy_voices"] or 0) for r in out)}


EVENT_AE_TEMPLATE = """
local m = xi.memory
local out = { sig = {}, slots = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
local ok, err = pcall(function()
  local linked = false
  for _, i in ipairs({ @INDEXES@ }) do
    local e = m.read_uint32(@TABLE@ + 4 * i)
    if e ~= 0 then
      local a = m.read_uint32(e + @ACTOR@)
      local link = 0
      if a ~= 0 then link = m.read_uint32(a + @LINK@) end
      if link ~= 0 then linked = true end
      out.slots[#out.slots + 1] = { i, m.read_uint32(e + @SID@), m.read_uint16(e + @COLOUR@),
                                    m.read_uint32(e + @TAG@), m.read_uint32(e + @F20C@),
                                    a ~= 0 and 1 or 0, link }
    end
  end
  local owner = {}
  if linked then
    for i = 0, @SLOTS@ - 1 do
      local e = m.read_uint32(@TABLE@ + 4 * i)
      if e ~= 0 then
        local a = m.read_uint32(e + @ACTOR@)
        if a ~= 0 then owner[a] = i end
      end
    end
  end
  for _, row in ipairs(out.slots) do
    if row[7] == 0 then row[7] = -2 else row[7] = owner[row[7]] or -1 end
  end
end)
if not ok then out.error = tostring(err) end
return out
"""

# EVENT_AE_RULE, in our words, from the event opcode 0xAE handler and its sub cases:
# - A sub byte follows the opcode. Subs 1 to 8 name an actor by a 32-bit operand at +2. The handler
#   resolves it to a slot index and a server id, and acts only when the slot holds a record whose
#   server id matches. Otherwise it only advances.
# - Sub 1 stores a 16-bit operand at +6 as the name colour; sub 2 restores the default 0x17 (23).
# - Sub 3 sets the motion tag to entry 0 or 1 of a two-entry table ("mou4", "kut4") from an operand
#   at +6, and ignores larger values. Sub 4 sets entry 0.
# - Sub 5 names a second actor at +6. When both have an actor object, the second actor's object
#   points to the first one's. Sub 6 clears that pointer on the actor at +2. The actor update reads
#   the pointer and copies the leader's motion frame onto the follower's motion layers. That effect
#   is inferred from the reader and is not confirmed live.
# - Sub 7 stores the raw 32-bit operand at +6 in the record word at +0x20C; sub 8 stores zero. No
#   reader of that word is named yet.
# - The reading reports the leader as a slot index (`link_index`). A follower whose leader is not in
#   the table reads -1. The pointers stay inside the template.
EVENT_AE_LINK_NONE, EVENT_AE_LINK_UNRESOLVED = -2, -1


def build_event_ae_code(pin, indexes=None):
    ae = pin.get("event_ae")
    if not ae:
        raise ReadbackError("this reference pin has no event 0xAE layout")
    indexes = list(range(ae["slots"])) if indexes is None else list(indexes)
    for i in indexes:
        if not isinstance(i, int) or isinstance(i, bool) or not 0 <= i < ae["slots"]:
            raise ReadbackError(f"actor slot index out of range: {i!r}")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in ae["signature"]),
        "@INDEXES@": ", ".join(str(i) for i in indexes),
        "@TABLE@": ae["table"], "@SLOTS@": ae["slots"], "@ACTOR@": ae["actor"], "@LINK@": ae["link"],
        "@SID@": ae["server_id"], "@COLOUR@": ae["name_colour"], "@TAG@": ae["motion_tag"],
        "@F20C@": ae["field_20c"],
    }
    code = EVENT_AE_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def event_ae_of(reply, pin):
    """Per-actor 0xAE sub-effect fields from one EVENT_AE_TEMPLATE reply.

    Returns [{"index", "server_id", "name_colour", "name_colour_default", "motion_tag", "field_20c",
    "drawn", "link_index"}] sorted by index. `link_index` is None when the actor follows no leader,
    else the leader's slot index, or -1 when the leader is not in the table. Fails closed on a
    code-signature mismatch or a read error.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected event 0xAE reply: {reply!r}"[:200])
    ae = pin["event_ae"]
    _check_words(ae["signature"], reply["sig"], "event 0xAE")
    if reply.get("error"):
        raise ReadbackError(f"event 0xAE readback failed: {reply['error']}")
    rows = []
    for slot in _lua_list(reply.get("slots", [])):
        slot = _lua_list(slot)
        if len(slot) != 7:
            raise ReadbackError("event 0xAE reply holds a malformed slot")
        index, sid, colour, tag, word, drawn, link = (int(v) for v in slot)
        colour &= 0xFFFF
        rows.append({"index": index, "server_id": sid & 0xFFFFFFFF, "name_colour": colour,
                     "name_colour_default": colour == ae["name_colour_default"],
                     "motion_tag": fourcc(tag), "field_20c": word & 0xFFFFFFFF, "drawn": drawn == 1,
                     "link_index": None if link == EVENT_AE_LINK_NONE else link})
    return sorted(rows, key=lambda r: r["index"])


def read_event_ae(ctl, pin, indexes=None):
    return event_ae_of(ctl.lua(build_event_ae_code(pin, indexes)), pin)


EVENT_D8_TEMPLATE = """
local m = xi.memory
local out = { sig = {}, slots = {}, prompt = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
local ok, err = pcall(function()
  out.prompt[1] = m.read_uint8(@PENDING@)
  for k = 0, @TEXTSIZE@ - 1 do out.prompt[k + 2] = m.read_uint8(@TEXT@ + k) end
  for _, i in ipairs({ @INDEXES@ }) do
    local e = m.read_uint32(@TABLE@ + 4 * i)
    if e ~= 0 then
      local row = { i, m.read_uint32(e + @SID@), m.read_uint16(e + @MODELID@), 0, 0 }
      for k = 0, 3 do row[#row + 1] = m.read_uint32(e + @SOURCE@ + 4 * k) end
      local a = m.read_uint32(e + @ACTOR@)
      if a ~= 0 then
        row[4] = 1
        local s = m.read_uint32(a + @MODEL@)
        if s ~= 0 then
          row[5] = 1
          for k = 0, 3 do row[#row + 1] = m.read_uint32(s + @ROTATION@ + 4 * k) end
        end
      end
      out.slots[#out.slots + 1] = row
    end
  end
end)
if not ok then out.error = tostring(err) end
return out
"""

# EVENT_D8_RULE, in our words, from the event opcode 0xD8 handler and the opcode 0x71 number prompt:
# - A sub byte follows the opcode, then a 32-bit actor operand at +2. The handler acts only when the
#   slot holds a record with an object at record +0xD4 and a sub-object at object +0x260.
# - Subs 1, 2 and 3 resolve a 16-bit operand at +6 and store operand * 6.283 / 4096 as a float at
#   sub-object +0x150, +0x154 and +0x158. So 4096 units are one turn and 1024 is about 1.5707.
#   Sub 4 takes three operands at +6, +8 and +10 and stores all three. Sub 0 copies the four words
#   at record +0x34 to sub-object +0x150 ... +0x15C. No sub writes the entity heading.
# - The model id (record +0xFC) identifies the target, for example model 2477 at slot 260.
# - The event 10235 prompt is opcode 0x71 sub 0x12. It opens the "passinpu" menu, a text field, and
#   sets the pending byte. When the field closes, a callback copies its text (16 bytes) to the
#   prompt buffer and clears the byte. An empty or cancelled answer leaves the buffer empty.
# - Sub 0x13 waits for the byte to clear, then converts the buffer text to a number into the
#   operand variable. Empty or non-digit text gives 0, and event 10235 keeps the old value for 0.
# - The reading returns the floats as exact bits and as radians, and `operand`, the nearest whole
#   operand that gives each of the first three floats.


def build_event_d8_code(pin, indexes=None):
    d8 = pin.get("event_d8")
    if not d8:
        raise ReadbackError("this reference pin has no event 0xD8 layout")
    indexes = list(range(d8["slots"])) if indexes is None else list(indexes)
    for i in indexes:
        if not isinstance(i, int) or isinstance(i, bool) or not 0 <= i < d8["slots"]:
            raise ReadbackError(f"actor slot index out of range: {i!r}")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in d8["signature"]),
        "@INDEXES@": ", ".join(str(i) for i in indexes),
        "@TABLE@": d8["table"], "@SID@": d8["server_id"], "@MODELID@": d8["model_id"],
        "@SOURCE@": d8["source"], "@ACTOR@": d8["actor"], "@MODEL@": d8["model"],
        "@ROTATION@": d8["rotation"], "@PENDING@": d8["prompt_pending"], "@TEXT@": d8["prompt_text"],
        "@TEXTSIZE@": d8["prompt_text_size"],
    }
    code = EVENT_D8_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def _float_of(bits):
    return struct.unpack("<f", struct.pack("<I", int(bits) & 0xFFFFFFFF))[0]


def event_d8_of(reply, pin):
    """Per-actor 0xD8 rotation fields and the number prompt state from one EVENT_D8_TEMPLATE reply.

    Returns {"prompt": {"pending", "text"}, "actors": [...]}. Each actor row has "index",
    "server_id", "model_id", "source" (the four record floats sub 0 copies), "object" and
    "model" (whether the pointers are present), and when "model" is true, "rotation" (four floats in
    radians), "rotation_bits" and "operand" (three whole operands). Rows are sorted by index. Fails
    closed on a code-signature mismatch or a read error.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected event 0xD8 reply: {reply!r}"[:200])
    d8 = pin["event_d8"]
    _check_words(d8["signature"], reply["sig"], "event 0xD8")
    if reply.get("error"):
        raise ReadbackError(f"event 0xD8 readback failed: {reply['error']}")
    prompt = [int(v) & 0xFF for v in _lua_list(reply.get("prompt", []))]
    if len(prompt) != 1 + d8["prompt_text_size"]:
        raise ReadbackError("event 0xD8 reply holds a malformed prompt")
    raw = bytes(prompt[1:]).split(b"\0", 1)[0]
    per_unit = _float_of(d8["turn"]) / d8["units"]
    rows = []
    for slot in _lua_list(reply.get("slots", [])):
        slot = [int(v) for v in _lua_list(slot)]
        if len(slot) not in (9, 13):
            raise ReadbackError("event 0xD8 reply holds a malformed slot")
        index, sid, model_id, has_object, has_model = slot[:5]
        row = {"index": index, "server_id": sid & 0xFFFFFFFF, "model_id": model_id & 0xFFFF,
               "source": [_float_of(b) for b in slot[5:9]], "object": has_object == 1, "model": has_model == 1}
        if (len(slot) == 13) != row["model"]:
            raise ReadbackError("event 0xD8 reply holds a malformed slot")
        if row["model"]:
            bits = [b & 0xFFFFFFFF for b in slot[9:13]]
            row["rotation"] = [_float_of(b) for b in bits]
            row["rotation_bits"] = [f"{b:#010x}" for b in bits]
            row["operand"] = [round(v / per_unit) if math.isfinite(v) else None for v in row["rotation"][:3]]
        rows.append(row)
    return {"prompt": {"pending": prompt[0] != 0, "text": raw.decode("latin-1")},
            "actors": sorted(rows, key=lambda r: r["index"])}


def read_event_d8(ctl, pin, indexes=None):
    return event_d8_of(ctl.lua(build_event_d8_code(pin, indexes)), pin)


EVENT_LOOK_TEMPLATE = """
local m = xi.memory
local out = { sig = {}, slots = {} }
for _, a in ipairs({ @SIGADDRS@ }) do out.sig[#out.sig + 1] = m.read_uint32(a) end
local ok, err = pcall(function()
  for _, i in ipairs({ @INDEXES@ }) do
    local e = m.read_uint32(@TABLE@ + 4 * i)
    if e ~= 0 then
      local other = m.read_uint16(e + @LISTENER@)
      local row = { i, m.read_uint32(e + @FLAGS@), m.read_uint32(e + @MODEWORD@), other,
                    m.read_uint16(e + @ATTACH@), 0, 0, 0, 0, 0 }
      if other < @SLOTS@ then
        local l = m.read_uint32(@TABLE@ + 4 * other)
        if l ~= 0 then
          row[6] = 1
          row[7] = m.read_uint32(l + @FLAGS@)
          if m.read_uint32(l + @MODEL@) ~= 0 then row[8] = 1 end
        end
      end
      local a = m.read_uint32(e + @MODEL@)
      if a ~= 0 then
        row[9] = 1
        row[#row + 1] = m.read_uint32(a + @LOOKFLAGS@)
        for k = 0, 3 do row[#row + 1] = m.read_uint32(a + @LOOKPOINT@ + 4 * k) end
        local s = m.read_uint32(a + @INSTANCE@)
        if s ~= 0 then
          row[10] = 1
          for k = 0, 3 do row[#row + 1] = m.read_uint32(s + @BENDPOINT@ + 4 * k) end
        end
      end
      out.slots[#out.slots + 1] = row
    end
  end
end)
if not ok then out.error = tostring(err) end
return out
"""

# EVENT_LOOK_RULE, in our words, from the talk writer and the look reader:
# - The talk writer runs only while the record's model-built bit holds and a drawn actor exists.
#   Source 1 looks at a listener slot, source 2 at a fixed direction.
# - Source 1 needs a listener record with the model-built bit and a drawn actor. When one is missing, the
#   writer sets the source and the attach point to 0 and leaves the look flags as they are.
# - Otherwise it writes the listener's point to the look point and sets look flag bit 0.
# - The look reader raises the weight only while look flag bit 0 (or an ordinary target) gives a point
#   that passes its angle and distance tests. Else it lowers the weight to 0.


def build_event_look_code(pin, indexes=None):
    look = pin.get("event_look")
    if not look:
        raise ReadbackError("this reference pin has no event look layout")
    indexes = list(range(look["slots"])) if indexes is None else list(indexes)
    for i in indexes:
        if not isinstance(i, int) or isinstance(i, bool) or not 0 <= i < look["slots"]:
            raise ReadbackError(f"actor slot index out of range: {i!r}")
    subs = {
        "@SIGADDRS@": ", ".join(str(a) for a, _ in look["signature"]),
        "@INDEXES@": ", ".join(str(i) for i in indexes),
        "@TABLE@": look["table"], "@SLOTS@": look["slots"], "@FLAGS@": look["flags"],
        "@MODEWORD@": look["mode_word"], "@LISTENER@": look["listener"], "@ATTACH@": look["attach"],
        "@MODEL@": look["model"], "@LOOKFLAGS@": look["look_flags"], "@LOOKPOINT@": look["look_point"],
        "@INSTANCE@": look["instance"], "@BENDPOINT@": look["bend_point"],
    }
    code = EVENT_LOOK_TEMPLATE
    for key, value in subs.items():
        code = code.replace(key, str(value))
    return guard(code)


def event_look_of(reply, pin):
    """Look state per actor slot from one EVENT_LOOK_TEMPLATE reply.

    Returns [{"index", "flags", "built", "source", "attach", "listener"}] sorted by index.
    `listener` is {"index", "present", "flags", "built", "model"}. A slot with a drawn actor adds
    "look_flags" and "look_point" (x, height, north, state); one with a model instance adds
    "bend_point" (actor-local x, height, north) and "weight". Fails closed on a code-signature
    mismatch or a read error.
    """
    if isinstance(reply, str):
        reply = json.loads(reply)
    if not isinstance(reply, dict) or "sig" not in reply:
        raise ReadbackError(f"unexpected event look reply: {reply!r}"[:200])
    look = pin["event_look"]
    _check_words(look["signature"], reply["sig"], "event look")
    if reply.get("error"):
        raise ReadbackError(f"event look readback failed: {reply['error']}")
    rows = []
    for slot in _lua_list(reply.get("slots", [])):
        slot = [int(v) & 0xFFFFFFFF for v in _lua_list(slot)]
        if len(slot) < 10 or len(slot) != 10 + 5 * slot[8] + 4 * slot[9]:
            raise ReadbackError("event look reply holds a malformed slot")
        index, flags, mode, other, attach, present, other_flags, other_model, drawn, instance = slot[:10]
        row = {"index": index, "flags": flags, "built": bool(flags & look["built"]),
               "source": (mode >> 8) & 3, "attach": attach,
               "listener": {"index": other, "present": present == 1, "flags": other_flags,
                            "built": bool(other_flags & look["built"]), "model": other_model == 1}}
        if drawn:
            row["look_flags"] = slot[10]
            row["look_point"] = [_float_of(b) for b in slot[11:15]]
        if instance:
            row["bend_point"] = [_float_of(b) for b in slot[15:18]]
            row["weight"] = _float_of(slot[18])
        rows.append(row)
    return sorted(rows, key=lambda r: r["index"])


def read_event_look(ctl, pin, indexes=None):
    return event_look_of(ctl.lua(build_event_look_code(pin, indexes)), pin)


def default_reference_root(environment=os.environ):
    """The tree run-reference.py launches by default, so readings use the running build's addresses."""
    if environment.get("XI_REFERENCE_ROOT"):
        return environment["XI_REFERENCE_ROOT"]
    from checkout_root import resolve
    baseline = resolve(json.loads((REPO / "reference/baseline.json").read_text())["reference_root"], REPO)
    return str(baseline if baseline.is_dir() else resolve("reference/xi-on-anything", REPO))


APP_MARK = "/build/Final Fantasy XI.app/"


def _run_text(argv):
    """Standard output of `argv`. A call to `lsof` that gets no answer raises lsof_deadline.NoAnswer."""
    if argv[0] == "lsof":
        return lsof_deadline.lsof(*argv[1:], wait=20.0).stdout
    try:
        return subprocess.run(argv, capture_output=True, text=True, timeout=10).stdout
    except (OSError, subprocess.SubprocessError):
        return ""


def _recorded_reference(port):
    """The reference PID the launcher recorded for `port`, the fallback when `lsof` gives no answer."""
    import stop_client
    return stop_client.recorded_client(port)


def listening_pid(port, run=_run_text, record=_recorded_reference):
    """The PID that listens on TCP `port`, or None. Without an `lsof` answer it is the recorded client."""
    try:
        words = run(["lsof", "-nP", f"-iTCP:{port}", "-sTCP:LISTEN", "-t"]).split()
    except lsof_deadline.NoAnswer:
        return record(port)
    for word in words:
        if word.isdigit():
            return int(word)
    return None


def _reference_processes(run):
    """Map pid -> command line for processes that run a reference app bundle, from one `ps` call."""
    found = {}
    for line in run(["ps", "-axo", "pid=,args="]).splitlines():
        pid, _, args = line.strip().partition(" ")
        if pid.isdigit() and APP_MARK + "Contents/MacOS/" in args:
            found[int(pid)] = args
    return found


def _tree_of(args):
    """The tree of a reference app path inside `args`, or None."""
    at = args.find(APP_MARK)
    return None if at < 0 else args[args.rfind(" /", 0, at) + 1:at]


def running_reference_root(port, run=_run_text, record=_recorded_reference):
    """The tree whose app listens on control `port`, read from the process; None when unknown.

    A port lookup over every process takes seconds on a busy host, so lsof first checks only reference apps.
    """
    candidates = _reference_processes(run)
    if candidates:
        listed = ",".join(str(pid) for pid in candidates)
        try:
            words = run(["lsof", "-nP", "-a", "-p", listed, f"-iTCP:{port}", "-sTCP:LISTEN", "-t"]).split()
        except lsof_deadline.NoAnswer:
            # A second lookup would leave a second stuck process.
            pid = record(port)
            return _tree_of(candidates[pid]) if pid in candidates else None
        for word in words:
            if word.isdigit() and int(word) in candidates:
                return _tree_of(candidates[int(word)])
    pid = listening_pid(port, run, record)
    if pid is None:
        return None
    lines = run(["ps", "-o", "command=", "-p", str(pid)]).splitlines()
    try:
        files = run(["lsof", "-a", "-p", str(pid), "-d", "txt,cwd", "-Fn"]).splitlines()
    except lsof_deadline.NoAnswer:
        files = []  # the command line from `ps` is the other source of the path
    lines += [line[1:] for line in files if line.startswith("n")]
    return next((tree for tree in map(_tree_of, lines) if tree is not None), None)


def resolve_reference_root(explicit=None, port=None, run=_run_text, environment=os.environ):
    """Explicit root, else the running reference's tree on `port`, else XI_REFERENCE_ROOT or baseline."""
    if explicit:
        return str(explicit)
    running = running_reference_root(port, run) if port else None
    if running:
        return running
    fallback = default_reference_root(environment)
    if port:
        print(f"reference_readback: no reference process found on port {port}; using tree {fallback}",
              file=sys.stderr)
    return fallback


def read_stamp_commit(reference_root, port=None):
    """Commit stamped in the tree. With no root, use the tree of the reference running on `port`."""
    root = resolve_reference_root(reference_root, port)
    stamp = Path(root) / "build/Final Fantasy XI.app/Contents/Resources/runtime.json"
    try:
        return json.loads(stamp.read_text())["commit"]
    except OSError as err:
        raise ReadbackError(
            f"no runtime stamp in reference tree {root} ({err}); pass --reference-root "
            "with the tree the reference on this port runs from") from err


# Build metadata of the pinned layout, then of the upstream layout from v0.4.28.
BUILDS_METADATA = ("meta/builds.json", "recomp/meta/builds.json")
DEFAULT_GAME = "30261102_0"


def read_stamp_game(reference_root, port=None, default=DEFAULT_GAME):
    """Game version of the build stamped in the tree, from its build metadata; `default` when unreadable."""
    root = Path(resolve_reference_root(reference_root, port))
    try:
        build = json.loads((root / "build/Final Fantasy XI.app/Contents/Resources/runtime.json").read_text())["build"]
        for name in BUILDS_METADATA:
            if (root / name).is_file():
                return json.loads((root / name).read_text())["builds"][build]["version"]
    except (OSError, ValueError, KeyError, TypeError):
        pass
    return default


def readback(ctl, pin, options, models=True):
    code = build_code(pin, options)
    res = ctl.lua(code)
    if isinstance(res, str):
        res = json.loads(res)
    check_signature(pin, res["sig"])
    out = {"options": {f"{int(k):#x}": v for k, v in res["options"].items()}}
    if models:
        out["models"] = {"counter": res["counter"], "limit": res["limit"]}
    return out


def parse_focals(items):
    """{label: pixels} from LABEL=PIXELS strings; the default compares the recorded focals."""
    if not items:
        return {"reference_768.7": 768.7, "kuluu_657": 657.0}
    out = {}
    for item in items:
        label, sep, value = item.partition("=")
        if not sep or not label:
            raise ValueError(f"focal {item!r} is not LABEL=PIXELS")
        focal = float(value)
        if not math.isfinite(focal) or focal <= 0:
            raise ValueError(f"focal {item!r} is not a positive number")
        out[label] = focal
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--port", type=int, help="control port of a reference you own; not needed for --moon-table")
    ap.add_argument("--option", action="append", default=[], help="option number, for example 0x3c")
    ap.add_argument("--models", action="store_true", help="also print the model-pass counter and limit")
    ap.add_argument("--sun", action="store_true", help="print the sun screen anchor instead of options")
    ap.add_argument("--sun-box", action="store_true", help="print sun anchor and occlusion box readings")
    ap.add_argument("--moon", action="store_true", help="print moon direction, scene clock and screen anchor readings")
    ap.add_argument("--moon-table", action="store_true",
                    help="print the predicted moon elevation and screen y per hour; reads no reference")
    ap.add_argument("--hours", default="0,1,2,3,3.3333,4,5,6", help="comma-separated hours for --moon-table")
    ap.add_argument("--pitch", type=float, default=0.3128, help="camera pitch up in radians for --moon-table")
    ap.add_argument("--focal", action="append", default=[],
                    help="LABEL=PIXELS vertical focal for --moon-table, for example ref=768.7")
    ap.add_argument("--height", type=int, default=720, help="viewport height for --moon-table")
    ap.add_argument("--wind", action="store_true", help="print the scene wind pair and the event save slot")
    ap.add_argument("--weather", action="store_true", help="print the environment weather list and server weather")
    ap.add_argument("--actor-flags", action="store_true", help="print the flag words of loaded actor slots")
    ap.add_argument("--se-concurrency", action="store_true",
                    help="print the sound-effect concurrency flag, unraised cap and busy voice slots")
    ap.add_argument("--event-ae", action="store_true", help="print the event 0xAE sub-effect fields of loaded actor slots")
    ap.add_argument("--event-d8", action="store_true",
                    help="print the event 0xD8 model rotation of loaded actor slots and the number prompt state")
    ap.add_argument("--event-look", action="store_true",
                    help="print the look source, listener, look point and weight of loaded actor slots")
    ap.add_argument("--index", action="append", default=[],
                    help="actor slot index for --actor-flags, --event-ae, --event-d8 or --event-look, for example 0x1a")
    ap.add_argument("--samples", type=int, default=1, help="--sun-box, --moon or --se-concurrency readings to take")
    ap.add_argument("--interval", type=float, default=0.5, help="seconds between those readings")
    ap.add_argument("--centre-tol", type=float, default=4.0, help="box centre tolerance to the sun, px")
    ap.add_argument("--reference-root", default=None,
                    help="checkout whose build/ app runs (default: the tree of the process listening on --port, "
                         "else XI_REFERENCE_ROOT, else reference/baseline.json when that tree exists)")
    ap.add_argument("--game-build", default="30261102_0", help="game build name of the launch")
    args = ap.parse_args(argv)
    if args.moon_table:
        try:
            focals = parse_focals(args.focal)
            hours = [float(h) for h in args.hours.split(",") if h.strip()]
        except ValueError as err:
            ap.error(str(err))
        rows = moon_hour_table(hours, args.pitch, focals, args.height)
        print(json.dumps({"observed": False, "pitch_rad": args.pitch, "focal_px": focals, "rows": rows}))
        return 0
    if args.port is None:
        ap.error("--port is required for live readings")
    try:
        commit = read_stamp_commit(args.reference_root, args.port)
        pin = lookup_pin(commit, args.game_build)
        if args.wind:
            result = read_wind(Control(args.port), pin)
        elif args.weather:
            result = read_weather(Control(args.port), pin)
        elif args.moon:
            result = {"samples": read_moon_screen(Control(args.port), pin, args.samples, args.interval)}
        elif args.se_concurrency:
            result = read_se_concurrency(Control(args.port), pin, args.samples, args.interval)
        elif args.event_d8:
            indexes = [int(x, 0) for x in args.index] or None
            result = read_event_d8(Control(args.port), pin, indexes)
        elif args.event_look:
            indexes = [int(x, 0) for x in args.index] or None
            result = {"actors": read_event_look(Control(args.port), pin, indexes)}
        elif args.event_ae:
            indexes = [int(x, 0) for x in args.index] or None
            result = {"actors": read_event_ae(Control(args.port), pin, indexes)}
        elif args.actor_flags:
            indexes = [int(x, 0) for x in args.index] or None
            result = {"actors": read_actor_flags(Control(args.port), pin, indexes)}
        elif args.sun_box:
            result = {"samples": read_sun_box(Control(args.port), pin, args.samples, args.interval, args.centre_tol)}
        elif args.sun:
            result = read_sun_screen(Control(args.port), pin)
        else:
            options = [int(x, 0) for x in args.option]
            result = readback(Control(args.port), pin, options, models=args.models)
    except (ReadbackError, OSError, KeyError, ValueError) as err:
        print(f"reference_readback: {err}", file=sys.stderr)
        return 2
    result["identity"] = {"reference": commit, "game": args.game_build}
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
