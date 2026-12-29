import json, math, os, shutil, socket, subprocess, sys, tempfile, threading, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import motion_trace as mt
from reference_readback import ReadbackError
from test_reference_packet_tap import serve

PIN = next(iter(mt.PINS.values()))
COMMIT, GAME = next(iter(mt.PINS))
GOOD_SIG = [[w0, w1] for _, w0, w1 in PIN["signatures"]]

# A fake guest for the install template: one actor, one slot-1 node with a clip of 20 frames.
LUA_PRELUDE = r"""
local mem, names, handlers = {}, {}, {}
local ACTOR, SKEL, NODE, HANDLE, CLIP = 4096, 8192, 12288, 16384, 20480
mem[ACTOR + @SKELETON@] = SKEL
mem[SKEL + @SLOT_BASE@ + 1 * @SLOT_STRIDE@ + @LIST_HEAD@] = NODE
mem[NODE + @NODE_ACTIVE@] = 1
mem[NODE + @NODE_SPEED@] = 1.0
mem[NODE + @NODE_RATE@] = 1.0
mem[NODE + @NODE_CLIP@] = HANDLE
mem[HANDLE] = CLIP
mem[CLIP + @CLIP_FRAMES@] = 20
names[NODE + @NODE_NAME@] = 'aa01'
-- Three joints; joint 2's parent is joint 1. Matrix floats are their byte offsets in the table.
local RES_HANDLE, RES, MATS = 24576, 28672, 32768
mem[SKEL + @SKEL_RESOURCE@] = RES_HANDLE
mem[RES_HANDLE] = RES
mem[SKEL + @SKEL_MATRICES@] = MATS
mem[RES + @BONE_COUNT@] = 3
mem[RES + @BONE_TABLE@ + 2 * @BONE_STRIDE@] = 1
for i = 0, 3 * 16 - 1 do mem[MATS + i * 4] = i * 4 end
local function rd(a) return mem[a] or 0 end
xi = {
  memory = { read_uint32 = rd, read_int32 = rd, read_int16 = rd, read_uint16 = rd, read_uint8 = rd, read_float = rd,
             read_bytes = function(a, n) return names[a] end },
  game = {
    player_index = function() return 3 end,
    entity_by_server_id = function(id) if id == 17 then return 3 end end,
    entity = function(i, f) if f == 'ServerId' then return 17 elseif f == 'ActorPointer' then return ACTOR end end,
  },
  events = { on = function(e, fn, tag) handlers[tag] = fn end, off = function(e, tag) handlers[tag] = nil end },
  clock = function() return 100.5 end,
}
local function json(v)
  local t = type(v)
  if t == 'table' then
    local parts = {}
    if #v > 0 or next(v) == nil then
      for _, x in ipairs(v) do parts[#parts + 1] = json(x) end
      return '[' .. table.concat(parts, ',') .. ']'
    end
    for k, x in pairs(v) do parts[#parts + 1] = string.format('%q', tostring(k)) .. ':' .. json(x) end
    return '{' .. table.concat(parts, ',') .. '}'
  elseif t == 'string' then return string.format('%q', v)
  elseif t == 'nil' then return 'null'
  else return tostring(v) end
end
local function frame() for _, fn in pairs(handlers) do fn() end end
"""

LUA_BODY = r"""
local install = function() @INSTALL@ end
local read = function() @READ@ end
install()
mem[NODE + @NODE_LOOPS@] = 2
mem[NODE + @NODE_FRAME@] = 0.5
frame()
mem[NODE + @NODE_LOOPS@] = 1
mem[NODE + @NODE_FRAME@] = 1.5
frame()
mem[NODE + @NODE_LOOPS@] = -1
mem[NODE + @NODE_RATE@] = 0.0
frame()
print(json(read()))
"""


def pin_subs(text):
    for key in ("skeleton", "slot_base", "slot_stride", "list_head", "node_active", "node_speed", "node_rate",
                "node_clip", "clip_frames", "node_name", "node_loops", "node_frame", "skel_resource",
                "skel_matrices", "bone_count", "bone_table", "bone_stride"):
        text = text.replace(f"@{key.upper()}@", str(PIN[key]))
    return text


def ref_row(**over):
    row = {"slot": 1, "depth": 0, "node": 12288, "clip": "aa01", "active": 1, "frame": "0.5000",
           "rate": "1.0000", "speed": "1.0000", "end_override": "0.0000", "frames": 20,
           "loops_left": 2, "loops_start": 2, "first_frame": "0.5000", "first_sample": 2}
    row.update(over)
    return row


def ref_sample(t, frame, rows):
    return {"t": f"{t:.6f}", "frame": frame, "actors": [{"id": 17, "layers": rows}]}


class Templates(unittest.TestCase):
    def test_install_reads_only_and_resolves_every_token(self):
        code = mt.install_code(PIN, [0, 17])
        self.assertNotIn("@", code)
        self.assertIn("ids = { 0, 17 }", code)
        for word in ("write_", "alloc", "ffi.", "os.", "io.", "load", "require"):
            self.assertNotIn(word, code)
        self.assertNotIn("@", mt.signature_code(PIN))

    def test_install_needs_ids_in_range(self):
        for ids in ([], [-1], [1 << 32]):
            with self.assertRaises(ReadbackError):
                mt.install_code(PIN, ids)
        with self.assertRaises(ReadbackError):
            mt.install_code(PIN, [0], max_samples=0)

    def test_drawlog_build_uses_the_plain_pin_table(self):
        self.assertIs(mt.lookup_pin("c99668e86582bf24cc076e8a42fbabf72325cb6b", GAME),
                      mt.lookup_pin("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", GAME))

    def test_pin_and_signature_mismatch_refused(self):
        with self.assertRaises(ReadbackError):
            mt.lookup_pin("0" * 40, GAME)
        with self.assertRaises(ReadbackError):
            mt.check_signatures(PIN, [[0, 0]] * len(GOOD_SIG))
        with self.assertRaises(ReadbackError):
            mt.check_signatures(PIN, GOOD_SIG[:2])
        mt.check_signatures(PIN, {str(i + 1): w for i, w in enumerate(GOOD_SIG)})

    @unittest.skipUnless(shutil.which("lua"), "needs a lua interpreter")
    def test_install_template_runs_against_a_fake_guest(self):
        read = mt.READ.replace("@TAP@", mt.TAP).replace("@CLEAR@", "false")
        body = LUA_BODY.replace("@INSTALL@", mt.install_code(PIN, [17], joints=[2, 9])).replace("@READ@", read)
        script = pin_subs(LUA_PRELUDE + body)
        with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as fh:
            fh.write(script)
        try:
            out = subprocess.run(["lua", fh.name], capture_output=True, text=True, timeout=10)
        finally:
            os.unlink(fh.name)
        self.assertEqual(out.returncode, 0, out.stderr)
        raw = json.loads(out.stdout)
        self.assertEqual(raw["errors"], 0, raw.get("last_error"))
        samples = mt.normalize_reference(raw, offset=100.0)
        self.assertEqual(len(samples), 3)
        layer = samples[0]["actors"][0]["layers"][0]
        self.assertEqual((layer["clip"], layer["slot"], layer["loop_limit"]), ("aa01", 1, 2))
        self.assertEqual([s["actors"][0]["layers"][0]["loops_completed"] for s in samples], [0, 1, 2])
        self.assertTrue(samples[2]["actors"][0]["layers"][0]["finished"])
        self.assertAlmostEqual(samples[0]["t_mono"], 0.5)
        # Joint 9 is past the bone count and is skipped; joint 2 carries its own and its parent's matrix.
        raw_bone = raw["samples"][0]["actors"][0]["bones"][0]
        self.assertEqual((raw_bone["joint"], raw_bone["parent"], len(raw["samples"][0]["actors"][0]["bones"])),
                         (2, 1, 1))
        self.assertEqual([float(x) for x in raw_bone["world"]], [128.0 + 4 * i for i in range(16)])
        self.assertEqual([float(x) for x in raw_bone["parent_world"]], [64.0 + 4 * i for i in range(16)])

    def test_install_refuses_bad_joints(self):
        for joints in ([-1], [256], list(range(mt.MAX_JOINTS + 1))):
            with self.assertRaises(ReadbackError):
                mt.install_code(PIN, [0], joints=joints)


class Normalize(unittest.TestCase):
    def test_reference_finite_loops_count_down(self):
        doc = {"samples": [ref_sample(10.0, 1, [ref_row()]),
                           ref_sample(10.5, 2, [ref_row(frame="1.0000", loops_left=1)]),
                           ref_sample(11.0, 3, [ref_row(frame="1.0000", loops_left=-1, rate="0.0000")]),
                           ref_sample(11.5, 4, [])]}
        samples = mt.normalize_reference(doc, 9.0)
        self.assertEqual(samples[1]["t_mono"], 1.5)
        self.assertEqual(samples[1]["actors"][0]["layers"][0]["loops_completed"], 1)
        events = [e["event"] for e in mt.transitions(samples)]
        self.assertEqual(events, ["start", "loop", "loop", "finish", "end"])

    def test_reference_unlimited_loops_count_wraps(self):
        rows = [ref_row(loops_left=0, loops_start=0, frame=f) for f in ("15.0000", "19.0000", "3.0000", "18.0000", "1.0000")]
        samples = mt.normalize_reference({"samples": [ref_sample(i, i, [r]) for i, r in enumerate(rows)]}, 0.0)
        layers = [s["actors"][0]["layers"][0] for s in samples]
        self.assertEqual([l["loops_completed"] for l in layers], [0, 0, 1, 1, 2])
        self.assertIsNone(layers[0]["loop_limit"])

    def test_reference_clip_modes(self):
        self.assertEqual(mt.reference_clip_mode(9.5, 20, 0.0, False), "first_half")
        self.assertEqual(mt.reference_clip_mode(0.0, 20, 10.5, False), "second_half")
        self.assertEqual(mt.reference_clip_mode(0.0, 20, 10.5, True), "unknown")
        self.assertEqual(mt.reference_clip_mode(0.0, 20, 0.5, False), "whole")
        self.assertEqual(mt.reference_clip_mode(4.0, 20, 0.0, False), "custom_end")

    def test_two_nodes_in_one_slot_are_blending(self):
        doc = {"samples": [ref_sample(1.0, 1, [ref_row(), ref_row(node=99, depth=1, clip="aa11")])]}
        layers = mt.normalize_reference(doc, 0.0)[0]["actors"][0]["layers"]
        self.assertTrue(all(l["blending"] for l in layers))
        self.assertEqual(layers[1]["motion_id"], "aa1?")

    def test_kuluu_rows_keep_their_counts(self):
        row = {"slot": 1, "clip": "aa01", "frame": 4.0, "extent": 8.0, "custom_extent": False,
               "loops_completed": 3, "loop_limit": None, "finished": False, "blending": False}
        doc = {"samples": [{"host_s": 5.0, "frame": 60, "actors": [{"id": 17, "stage": None, "layers": [row]}]}]}
        layer = mt.normalize_kuluu(doc, 2.0)[0]["actors"][0]["layers"][0]
        self.assertEqual((layer["loops_completed"], layer["phase"], layer["clip_mode"]), (3, 0.5, "whole"))
        self.assertEqual(mt.normalize_kuluu(doc, 2.0)[0]["t_mono"], 3.0)


def row_matrix(q, scale, origin):
    """Row-major D3DX-style world matrix: rows are the rotated, scaled basis vectors, then the origin."""
    x, y, z, w = q
    rows = [[1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w)],
            [2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)],
            [2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)]]
    out = []
    for r, s in zip(rows, scale):
        out += [c * s for c in r] + [0.0]
    return out + list(origin) + [1.0]


def qmul(a, b):
    """Row-vector composition: rotating by `a` then by `b`, as D3DXQuaternionMultiply(a, b)."""
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return [bw * ax + bx * aw + (by * az - bz * ay), bw * ay + by * aw + (bz * ax - bx * az),
            bw * az + bz * aw + (bx * ay - by * ax), bw * aw - (bx * ax + by * ay + bz * az)]


class Bones(unittest.TestCase):
    def test_local_rotation_and_offset_from_world_pair(self):
        h = math.sqrt(0.5)
        parent_q, local_q = [0.0, h, 0.0, h], [0.2, -0.4, 0.3, 0.8]
        n = math.sqrt(sum(x * x for x in local_q))
        local_q = [x / n for x in local_q]
        parent = row_matrix(parent_q, [0.85] * 3, [1.0, 2.0, 3.0])
        # The child origin sits at local offset (0.5, 0, 0) under the parent's scaled frame.
        child_origin = [1.0 + 0.5 * parent[0], 2.0 + 0.5 * parent[1], 3.0 + 0.5 * parent[2]]
        child = row_matrix(qmul(local_q, parent_q), [0.85] * 3, child_origin)
        pose = mt.local_pose(child, parent)
        for got, want in zip(pose["local_rotation"], local_q):
            self.assertAlmostEqual(got, want, places=6)
        for got, want in zip(pose["local_offset"], [0.5, 0.0, 0.0]):
            self.assertAlmostEqual(got, want, places=6)
        self.assertAlmostEqual(pose["basis_lengths"][0], 0.85, places=6)

    def test_half_turn_keeps_a_unit_quaternion(self):
        q = mt.quat_from_rows([[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]])
        self.assertEqual([round(x, 6) for x in q], [1.0, 0.0, 0.0, 0.0])


def kuluu_sample(frame, clip, clip_frame, loops):
    layer = {"slot": 0, "depth": 0, "clip": clip, "frame": clip_frame, "extent": 64.0, "loops_completed": loops,
             "loop_limit": 19, "finished": False, "clip_mode": "whole"}
    return {"t_mono": frame / 30.0, "frame": frame, "actors": [{"id": 29, "layers": [layer]}]}


def loop_sample(frame, clip, clip_frame, loops, node=77):
    layer = {"slot": 0, "depth": 0, "clip": clip, "frame": clip_frame, "extent": 26.0,
             "loops_completed": loops, "loop_limit": None, "finished": False, "clip_mode": "whole",
             "node": node}
    return {"t_mono": frame / 30.0, "frame": frame, "actors": [{"id": 9, "layers": [layer]}]}


class Transitions(unittest.TestCase):
    def test_a_clip_playing_at_a_read_boundary_is_seen_at_start(self):
        # A drained read that begins 26 frames into fh10's first loop. Merged naively, this looked
        # like a second fh10 start 0.87 s after the first in the fishing re-trials w513 and w515.
        first = [kuluu_sample(9020 + i, "fh10", 0.9 * i, 0) for i in range(25)]
        second = [kuluu_sample(9045 + i, "fh10", 0.9 * (25 + i), 0) for i in range(3)]
        events = mt.transitions(first) + mt.transitions(second)
        starts = [(e["frame"], e["seen_at_start"], e["restart"]) for e in events if e["event"] == "start"]
        self.assertEqual(starts, [(9020, True, False), (9045, True, False)])
        self.assertEqual([e["event"] for e in mt.transitions(first + second)], ["start"])

    def test_merge_reads_rebases_loops_so_a_read_boundary_is_not_a_restart(self):
        # A reference read counts loops from its own first sample. Event 36 read twice while idl0
        # played across the boundary: naive concatenation reported a restart on every playing actor.
        first = [loop_sample(6740 + i, "idl0", 13.5 + 0.45 * i, 96) for i in range(3)]
        second = [loop_sample(6743, "idl0", 15.26, 0), loop_sample(6744, "idl0", 19.74, 0),
                  loop_sample(6745, "idl0", 2.71, 1), loop_sample(6746, "idl0", 7.19, 1)]
        naive = mt.transitions(first + second)
        self.assertEqual([e["restart"] for e in naive if e["event"] == "start"], [False, True])
        merged, read_starts = mt.merge_reads([{"samples": first}, {"samples": second}])
        self.assertEqual(read_starts, [3])
        self.assertEqual(merged[3]["actors"][0]["layers"][0]["loops_completed"], 96)
        self.assertEqual(second[0]["actors"][0]["layers"][0]["loops_completed"], 0)
        events = mt.transitions(merged, read_starts)
        starts = [(e["frame"], e["seen_at_start"], e["restart"]) for e in events if e["event"] == "start"]
        self.assertEqual(starts, [(6740, True, False), (6743, True, False)])
        self.assertEqual([(e["event"], e["frame"]) for e in events if e["event"] == "loop"], [("loop", 6745)])

    def test_merge_reads_keeps_a_replacement_clip_at_a_boundary_as_a_start(self):
        first = [loop_sample(10, "idl0", 14.8, 4, node=77)]
        second = [loop_sample(11, "idl0", 0.5, 0, node=78)]
        third = [loop_sample(12, "ab60", 0.0, 0, node=78)]
        merged, read_starts = mt.merge_reads([{"samples": first}, {"samples": second}, {"samples": third}])
        self.assertEqual(read_starts, [1, 2])
        self.assertEqual(merged[1]["actors"][0]["layers"][0]["loops_completed"], 0)
        starts = [(e["clip"], e["seen_at_start"], e["restart"])
                  for e in mt.transitions(merged, read_starts) if e["event"] == "start"]
        self.assertEqual(starts, [("idl0", True, False), ("idl0", True, False), ("ab60", True, False)])

    def test_merge_cli_writes_one_merged_document(self):
        import contextlib, io
        tmp = tempfile.mkdtemp()
        paths = []
        for index, samples in enumerate(([loop_sample(1, "idl0", 1.0, 2)], [loop_sample(2, "idl0", 1.45, 0)])):
            path = os.path.join(tmp, f"read{index}.json")
            Path(path).write_text(json.dumps({"samples": samples, "transitions": []}))
            paths.append(path)
        out = os.path.join(tmp, "merged.json")
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(mt.main(["merge", "--out", out, *paths]), 0)
        doc = json.loads(Path(out).read_text())
        self.assertEqual(doc["read_starts"], [1])
        self.assertEqual([(e["event"], e["seen_at_start"], e["restart"])
                          for e in doc["transitions"] if e["event"] == "start"],
                         [("start", True, False), ("start", True, False)])
        self.assertEqual(doc["samples"][1]["actors"][0]["layers"][0]["loops_completed"], 2)

    def test_a_replay_in_the_same_layer_is_a_restart(self):
        frames = [(0, 10.0, 0), (1, 11.0, 0), (2, 0.5, 0), (3, 1.5, 0), (4, 60.0, 0), (5, 2.0, 1), (6, 3.0, 0)]
        events = mt.transitions([kuluu_sample(f, "fhb0", x, n) for f, x, n in frames])
        self.assertEqual([(e["event"], e["frame"]) for e in events],
                         [("start", 0), ("start", 2), ("loop", 5), ("start", 6)])
        self.assertEqual([e["restart"] for e in events if e["event"] == "start"], [False, True, True])
        self.assertEqual([e["seen_at_start"] for e in events if e["event"] == "start"], [True, False, False])

    def test_an_unlimited_loop_wrap_is_a_loop_not_a_restart(self):
        def sample(f, x):
            smp = kuluu_sample(f, "tl10", x, 0)
            smp["actors"][0]["layers"][0]["extent"] = 21.0
            return smp
        frames = [(0, 18.5), (1, 19.5), (2, 20.5), (3, 1.0), (4, 2.0), (5, 3.0), (6, 4.0), (7, 10.0), (8, 0.5)]
        events = mt.transitions([sample(f, x) for f, x in frames])
        self.assertEqual([(e["event"], e["frame"], e["restart"] if e["event"] == "start" else e.get("wrap"))
                          for e in events], [("start", 0, False), ("loop", 3, True), ("start", 8, True)])


class Transport(unittest.TestCase):
    def test_reference_read_over_control_port(self):
        raw = {"installed": True, "total": 1, "errors": 0, "samples": [ref_sample(50.0, 1, [ref_row()])]}

        def reply(code):
            return "50.000000" if code.startswith("return string.format") else raw
        port, seen = serve(reply)
        ctl = mt.Control(port)
        offset, _ = mt.clock_offset(ctl, rounds=1)
        doc = ctl.lua(mt.READ.replace("@TAP@", mt.TAP).replace("@CLEAR@", "false"))
        samples = mt.normalize_reference(doc, offset)
        self.assertEqual(len(samples), 1)
        self.assertLess(abs(samples[0]["t_mono"] - (50.0 - offset)), 1e-9)
        ctl.sock.close()

    def test_kuluu_socket_skips_other_events(self):
        tmp = tempfile.mkdtemp()
        path = os.path.join(tmp, "a.sock")
        srv = socket.socket(socket.AF_UNIX)
        srv.bind(path)
        srv.listen(1)

        def run():
            c, _ = srv.accept()
            f = c.makefile("rwb")
            for line in f:
                cmd = json.loads(line)
                f.write(b'{"type":"snapshot"}\n')
                f.write((json.dumps({"type": "motion_trace", "op": cmd["op"], "host_s": 7.0, "samples": []}) + "\n").encode())
                f.flush()
        threading.Thread(target=run, daemon=True).start()
        try:
            ks = mt.KuluuSocket(path)
            self.assertEqual(ks.call(op="clock")["host_s"], 7.0)
            offset, err = mt.kuluu_clock_offset(ks, rounds=2)
            self.assertGreaterEqual(err, 0.0)
            ks.sock.close()
        finally:
            srv.close()
            shutil.rmtree(tmp)


if __name__ == "__main__":
    unittest.main()
