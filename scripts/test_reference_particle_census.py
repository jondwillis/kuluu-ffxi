import json, os, shutil, subprocess, sys, tempfile, unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import reference_particle_census as pc
from reference_readback import ReadbackError
from test_reference_packet_tap import serve

PIN = next(iter(pc.PINS.values()))
COMMIT, GAME = next(iter(pc.PINS))
GOOD_SIG = [[w0, w1] for _, w0, w1 in PIN["signatures"]]

# A fake guest: directory pkue holds generator g004, a running clone of g004 with two live
# elements, and an effect routine stopped on an opcode 2 command that names g004.
# Directory wata holds an idle generator wta4 that the pkue filter must skip.
LUA_GUEST = r"""
local mem, names = {}, {}
local MGR, TM, SENT, RT, CMD = 0x100000, 0x200000, 0x210000, 0x220000, 0x230000
local DIR, SRC, CLONE, WATA, WTA4, RNODE = 0x300000, 0x310000, 0x320000, 0x330000, 0x340000, 0x350000
local E1, E2, ACTOR_A, ACTOR_B, REC_B = 0x400000, 0x410000, 0x500000, 0x510000, 0x520000
local function node(n, slot, kind, name, parent_slot)
  mem[MGR + slot] = n
  mem[n + @HANDLE@] = MGR + slot
  mem[n + @KIND@] = kind
  mem[n + @PARENT@] = parent_slot
  names[n + @NAME@] = name
end
mem[@ROOT@] = MGR
node(DIR, 8, 1, "pkue", MGR + 8)
node(SRC, 12, @GEN_KIND@, "g004", MGR + 8)
node(CLONE, 16, 128 + @GEN_KIND@, "clon", MGR + 12)
node(WATA, 20, 1, "wata", MGR + 20)
node(WTA4, 24, @GEN_KIND@, "wta4", MGR + 20)
node(RNODE, 28, 7, "holl", MGR + 8)
mem[CLONE + @FLAGS@] = 5
mem[CLONE + @STATE@] = 0x800
mem[CLONE + @HEAD@] = E1
mem[E1 + @NEXT@] = E2
mem[E1 + @POS@], mem[E1 + @POS@ + 4], mem[E1 + @POS@ + 8] = 0.5, 1.5, -0.25
mem[E1 + @REMAINING@], mem[E1 + @LIFE@] = 30.0, 40.0
mem[E2 + @POS@], mem[E2 + @REMAINING@], mem[E2 + @LIFE@] = 2.0, 10.0, 40.0
mem[CLONE + @GEN_LINKS@ + @LINK_FIRST@] = ACTOR_A
mem[CLONE + @GEN_LINKS@ + @LINK_SECOND@] = ACTOR_B
mem[ACTOR_B + @ACTOR_RECORD@] = REC_B
mem[REC_B + @RECORD_SID@] = 17000
mem[ACTOR_B + @ACTOR_BLOCK@] = 2
mem[@TASKS@] = TM
mem[TM + @TASK_HEAD@] = SENT
mem[SENT + @TASK_NEXT@] = RT
mem[RT] = @ROUTINE_VTABLE@
mem[RT + @R_RES@] = MGR + 28
mem[RT + @R_START@] = CMD - 8
mem[RT + @R_CMD@] = CMD
mem[RT + @R_CTX@] = 1
mem[RT + @R_ELAPSED@], mem[RT + @R_WAIT@] = 12.5, 3.0
mem[RT + @R_LINKS@ + @LINK_FIRST@] = ACTOR_A
mem[CMD] = 2 + 3 * 256
names[CMD + @ARG@] = "g004"
@SIGS@
local function rd(a) return mem[a] or 0 end
xi = {
  memory = { read_uint32 = rd, read_uint8 = function(a) return (mem[a] or 0) % 256 end, read_float = rd,
             read_bytes = function(a, n) return names[a] end },
  game = {
    entity_count = function() return 1 end,
    entity = function(i, f)
      local v = { ActorPointer = ACTOR_A, ServerId = 1001, Name = "Caster",
                  ["Movement.LocalPosition.X"] = 1.0, ["Movement.LocalPosition.Y"] = 2.0,
                  ["Movement.LocalPosition.Z"] = 3.0 }
      return v[f]
    end,
  },
}
local function json(v)
  local t = type(v)
  if t == "table" then
    local parts = {}
    if #v > 0 or next(v) == nil then
      for _, x in ipairs(v) do parts[#parts + 1] = json(x) end
      return "[" .. table.concat(parts, ",") .. "]"
    end
    for k, x in pairs(v) do parts[#parts + 1] = string.format("%q", tostring(k)) .. ":" .. json(x) end
    return "{" .. table.concat(parts, ",") .. "}"
  elseif t == "string" then return string.format("%q", v)
  elseif t == "nil" then return "null"
  else return tostring(v) end
end
local census = function() @CODE@ end
print(json(census()))
"""

SUBS = {"HANDLE": "node_handle", "KIND": "node_kind", "PARENT": "node_parent", "NAME": "node_name",
        "ROOT": "resource_root", "GEN_KIND": "generator_kind", "FLAGS": "generator_flags",
        "STATE": "generator_state", "HEAD": "element_head", "NEXT": "element_next",
        "POS": "element_position", "REMAINING": "element_remaining", "LIFE": "element_life",
        "GEN_LINKS": "generator_links", "LINK_FIRST": "link_first", "LINK_SECOND": "link_second",
        "ACTOR_RECORD": "actor_record", "RECORD_SID": "record_server_id",
        "ACTOR_BLOCK": "actor_effect_block", "TASKS": "task_manager", "TASK_HEAD": "task_head",
        "TASK_NEXT": "task_next", "ROUTINE_VTABLE": "routine_vtable", "R_RES": "routine_resource",
        "R_START": "routine_start", "R_CMD": "routine_command", "R_CTX": "routine_context",
        "R_ELAPSED": "routine_elapsed", "R_WAIT": "routine_wait", "R_LINKS": "routine_links",
        "ARG": "command_arg"}


def run_fake_guest(filter_id, elements, routines):
    script = LUA_GUEST.replace("@CODE@", pc.build_code(PIN, filter_id, elements, routines))
    sigs = "\n".join(f"mem[{a}], mem[{a + 4}] = {w0}, {w1}" for a, w0, w1 in PIN["signatures"])
    script = script.replace("@SIGS@", sigs)
    for key, field in SUBS.items():
        script = script.replace(f"@{key}@", str(PIN[field]))
    with tempfile.NamedTemporaryFile("w", suffix=".lua", delete=False) as fh:
        fh.write(script)
    try:
        out = subprocess.run(["lua", fh.name], capture_output=True, text=True, timeout=60)
    finally:
        os.unlink(fh.name)
    if out.returncode != 0:
        raise AssertionError(out.stderr)
    return json.loads(out.stdout)


class ElementPlacementTests(unittest.TestCase):
    def test_view_position_and_draw_matrix_return_to_the_world(self):
        # A camera at (10, 20, 30) with its axes a quarter turn about Y; row vectors.
        view = [0, 0, -1, 0, 0, 1, 0, 0, 1, 0, 0, 0, -30, -20, 10, 1]
        element = pc._row_transform([12, 21, 33], view, 1.0)
        draw = [0, 0, -2, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1]
        frame = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1]
        out = pc.element_placement(
            {"view": element, "draw": draw, "frame": frame, "scale": [2, 1, 2]}, view)
        self.assertEqual(out["drawn_world"], [12, 21, 33])
        self.assertEqual(out["world_axes"], [[2, 0, 0], [0, 1, 0], [0, 0, 1]])
        self.assertEqual(out["frame_origin"], [5, 6, 7])
        self.assertEqual(out["position_scale"], [2, 1, 2])

    def test_an_element_without_a_frame_reports_none(self):
        out = pc.element_placement(None, None)
        self.assertIsNone(out["drawn_world"])
        self.assertIsNone(out["frame_axes"])


class ParticleCensus(unittest.TestCase):
    def test_template_reads_only(self):
        code = pc.build_code(PIN, "wata")
        self.assertIn('local filter = "wata"', code)
        self.assertIn(str(PIN["resource_root"]), code)
        self.assertNotIn("@", code)
        for word in ("write_", "alloc", "ffi.", "os.", "io.", "load"):
            self.assertNotIn(word, code)

    def test_no_filter_is_nil(self):
        self.assertIn("local filter = nil", pc.build_code(PIN))

    def test_filter_must_be_a_four_character_id(self):
        for bad in ("wat", "wata5", 'a"..', "w ta"):
            with self.assertRaises(ReadbackError):
                pc.build_code(PIN, bad)

    def test_pin_mismatch_refused(self):
        with self.assertRaises(ReadbackError):
            pc.lookup_pin("0" * 40, GAME)
        with self.assertRaises(ReadbackError):
            pc.lookup_pin(COMMIT, "other_build")

    def test_drawlog_build_uses_the_plain_pin_table(self):
        self.assertIs(pc.lookup_pin("c99668e86582bf24cc076e8a42fbabf72325cb6b", GAME),
                      pc.lookup_pin("4cb22de1a9997df324e0b25e77bd2eda1dac0ef2", GAME))

    def test_signature_mismatch_refused(self):
        with self.assertRaises(ReadbackError):
            pc.check_signatures(PIN, [[0, 0]] * len(GOOD_SIG))
        with self.assertRaises(ReadbackError):
            pc.check_signatures(PIN, GOOD_SIG[:1])

    def test_census_over_control_port(self):
        row = {"id": "wta4", "directory": "wata", "nodes": 2, "clones": 0, "instances": 2,
               "running": 2, "live_particles": 16, "first_particle_local": [0.5, -1.0, 0.25]}
        reply = {"sig": GOOD_SIG, "root": 1234, "generators": 40, "rows": [row]}
        port, seen = serve(lambda code: json.dumps(reply))
        out = pc.census(pc.Control(port), PIN, "wata")
        self.assertEqual(out["type"], "particle_census")
        self.assertEqual(out["generator_nodes"], 40)
        self.assertEqual(out["generators"][0]["live_particles"], 16)
        self.assertEqual(out["generators"][0]["directory"], "wata")
        self.assertEqual(len(seen), 1)

    def test_empty_rows_arrive_as_an_object(self):
        reply = {"sig": GOOD_SIG, "root": 1234, "generators": 0, "rows": {}}
        port, _ = serve(lambda code: reply)
        self.assertEqual(pc.census(pc.Control(port), PIN)["generators"], [])

    def test_census_fails_on_wrong_code_bytes(self):
        reply = {"sig": [[0, 0]] * len(GOOD_SIG), "root": 1234, "generators": 0, "rows": []}
        port, _ = serve(lambda code: reply)
        with self.assertRaises(ReadbackError):
            pc.census(pc.Control(port), PIN)

    def test_unallocated_resource_manager_is_an_error(self):
        reply = {"sig": GOOD_SIG, "root": 0, "generators": 0, "rows": []}
        port, _ = serve(lambda code: reply)
        with self.assertRaises(ReadbackError):
            pc.census(pc.Control(port), PIN)

    def test_template_switches(self):
        self.assertIn("local want_elements = false", pc.build_code(PIN))
        self.assertIn("if false then", pc.build_code(PIN))
        code = pc.build_code(PIN, "pkue", True, True)
        self.assertIn("local want_elements = true", code)
        self.assertIn("if true then", code)
        self.assertNotIn("@", code)

    def test_volume_words_come_only_on_request(self):
        element = [1.0, 2.0, 3.0, 30.0, 40.0, 1, 1.0, 1.0, 1.0, 0x80808080]
        row = {"id": "se06", "directory": "owl_", "nodes": 1, "clones": 0, "instances": 1,
               "running": 1, "live_particles": 1, "elements": [element],
               "volume": [{"base": 127, "placed": 82, "playing": True}]}
        reply = {"sig": GOOD_SIG, "root": 1234, "generators": 1, "rows": [row]}
        out = pc.census_of(reply, PIN, want_elements=True, want_volume=True)
        elements = out["generators"][0]["elements"]
        self.assertEqual(elements[0]["volume"], {"base": 127, "placed": 82, "playing": True})
        self.assertNotIn("volume", pc.census_of(reply, PIN, want_elements=True)["generators"][0]["elements"][0])
        self.assertIn("local want_volume = false", pc.build_code(PIN))
        self.assertIn("local want_volume = true", pc.build_code(PIN, None, True, False, False, True))

    def test_scroll_adds_offsets_and_view_only_on_request(self):
        element = [1.0, 2.0, 3.0, 30.0, 40.0, 1, 1.0, 1.0, 1.0, 0x80808080, 0.25, -0.5]
        row = {"id": "wta4", "directory": "wata", "nodes": 1, "clones": 0, "instances": 1,
               "running": 1, "live_particles": 1, "elements": [element]}
        view = [float(i % 5 == 0) for i in range(16)]
        reply = {"sig": GOOD_SIG, "root": 1234, "generators": 1, "rows": [row], "view": view}
        plain = pc.census_of(reply, PIN, want_elements=True)
        self.assertNotIn("view", plain)
        self.assertNotIn("uv", plain["generators"][0]["elements"][0])
        out = pc.census_of(reply, PIN, want_elements=True, want_scroll=True)
        self.assertEqual(out["view"], view)
        self.assertEqual(out["generators"][0]["elements"][0]["uv"], [0.25, -0.5])
        self.assertIn("local want_scroll = false", pc.build_code(PIN))
        self.assertIn("local want_scroll = true", pc.build_code(PIN, None, True, False, True))

    def test_effect_filter_decode(self):
        out = pc.decode_effect_filter(0x20005)
        self.assertEqual(out["value"], "0x20005")
        self.assertTrue(out["only_in_state_1_or_3"])
        self.assertEqual(out["hidden"], ["self->flag13"])
        self.assertEqual(out["other_bits"], "0x20000")
        self.assertEqual(len(pc.decode_effect_filter(0x1FFFE)["hidden"]), 16)
        self.assertEqual(pc.decode_effect_filter(1 << 16)["hidden"], ["other->other"])
        self.assertEqual(pc.decode_effect_filter(0)["hidden"], [])

    def test_routines_and_effect_filter_over_control_port(self):
        actor = {"id": 1001, "resolved": True, "name": "Caster", "index": 0, "position": [1.0, 2.0, 3.0],
                 "blocked": False}
        routine = {"id": "holl", "directory": "pkue", "opcode": 2, "length": 3, "step": 2.0, "arg": "g004",
                   "context": True, "elapsed": 12.5, "wait": 3.0, "caster": actor}
        census_reply = {"sig": GOOD_SIG, "root": 1234, "generators": 3, "rows": {}, "task_manager": True,
                        "routines": [routine]}
        config_reply = {"sig": [0xC73C6A56, 0x48B50005], "options": {"146": 0x20005}}
        port, seen = serve(lambda code: config_reply if "options" in code else census_reply)
        config_pin = pc.reference_readback.lookup_pin(COMMIT, GAME)
        out = pc.census(pc.Control(port), PIN, "pkue", want_routines=True, config_pin=config_pin)
        self.assertEqual(len(seen), 2)
        r = out["routines"][0]
        self.assertEqual((r["id"], r["directory"], r["opcode"], r["arg"], r["context"]),
                         ("holl", "pkue", 2, "g004", True))
        self.assertEqual(r["caster"]["local_position"], [1.0, 2.0, 3.0])
        self.assertIsNone(r["target"])
        self.assertEqual(out["effect_filter"]["hidden"], ["self->flag13"])

    def test_routines_need_the_task_manager(self):
        reply = {"sig": GOOD_SIG, "root": 1234, "generators": 0, "rows": [], "task_manager": False}
        port, _ = serve(lambda code: reply)
        with self.assertRaises(ReadbackError):
            pc.census(pc.Control(port), PIN, want_routines=True)

    @unittest.skipUnless(shutil.which("lua"), "needs a lua interpreter")
    def test_template_folds_clones_and_lists_routines_on_a_fake_guest(self):
        raw = run_fake_guest("pkue", True, True)
        port, _ = serve(lambda code: raw)
        out = pc.census(pc.Control(port), PIN, "pkue", True, True)
        self.assertEqual(out["generator_nodes"], 3)
        rows = {(g["directory"], g["id"]): g for g in out["generators"]}
        self.assertEqual(sorted(rows), [("pkue", "g004")])
        row = rows[("pkue", "g004")]
        self.assertEqual((row["nodes"], row["clones"], row["instances"], row["running"], row["live_particles"]),
                         (2, 1, 1, 1, 2))
        self.assertEqual([e["instance"] for e in row["elements"]], [2, 2])
        self.assertEqual(row["elements"][0]["world"], [0.5, 1.5, -0.25])
        self.assertEqual(row["elements"][0]["age_frames"], 10.0)
        clone = row["instance_list"][1]
        self.assertTrue(clone["clone"] and clone["running"])
        self.assertEqual(clone["caster"]["server_id"], 1001)
        self.assertEqual(clone["caster"]["local_position"], [1.0, 2.0, 3.0])
        self.assertEqual(clone["target"], {"server_id": 17000, "resolved": False, "effect_block": True})
        self.assertIsNone(row["instance_list"][0]["caster"])
        (r,) = out["routines"]
        self.assertEqual((r["id"], r["directory"], r["opcode"], r["length"], r["step"], r["arg"]),
                         ("holl", "pkue", 2, 3, 2, "g004"))
        self.assertTrue(r["context"])
        self.assertEqual((r["elapsed"], r["wait"]), (12.5, 3.0))
        self.assertEqual(r["caster"]["name"], "Caster")

    @unittest.skipUnless(shutil.which("lua"), "needs a lua interpreter")
    def test_clone_matches_the_source_id_filter(self):
        raw = run_fake_guest("g004", False, False)
        self.assertEqual(len(raw["rows"]), 1)
        self.assertEqual(raw["rows"][0]["nodes"], 2)
        self.assertNotIn("routines", raw)
        raw = run_fake_guest("wata", False, True)
        self.assertEqual([r["id"] for r in raw["rows"]], ["wta4"])
        self.assertEqual(raw["routines"], [])


if __name__ == "__main__":
    unittest.main()
