"""Normalised scene state for pair_drive: entity list, chat log lines, and config values.

Both sides map into one schema, so one path reads the same on each:

  entities  [{"id", "name", "model", "costume", "pos": {"x","y","z"}, "anim", "anim_set"}]  nearest first on the reference
  chat      [{"mode", "text"}]                                      oldest first, last CHAT_LINES lines, drawn lines only
  config    {"option name": value}                                  selected option values
  menu_stack {"open", "depth", "levels": [{"title","row","label","length"}], "top": level|None}  bottom to top
  cursor    {"title", "row", "label"}  the top level, or the all-None row when no menu is open
  env       {"wind": {"a", "b", "a_f", "b_f", "saved": {"active", "a", "b"}},
             "weather": {"tag", "weather", "weight", "objects", "server": {"weather", "tag", "offset", "pending", "pending_weather"}}}
            reference; Kuluu reads its event_state query: during an event a/b are the 0x97 override,
            saved.active is true and saved.a/b are the rest pair; outside one a/b are the rest pair
            (4, 10) and saved.a/b are "not_modelled". Kuluu weather.weather is the event weather
            (0xAE sub 0, 0x77) while one holds, else the server weather; server.weather and
            server.offset are its last 0x057; tag, weight and objects are "not_modelled" and the
            other server fields "not_exposed"
  actors    [{"index", "flags", "event_bit", "words", "floor_snap_hold", "talk", "blink", "model_variant",
            "event_model_variant"}]  reference, loaded slots; Kuluu rows carry only the bits it models
            (the actor flag opcodes, 0x7B, 0x81, 0x95) in flags, event_bit, words and floor_snap_hold;
            the other bits of each reference word are not reproduced. Kuluu model_variant is
            "not_modelled" outside the 0x95 mode, where only the reference knows the actor's own variant
  actor_pos [{"index", "pos": {"x", "north", "height"}}]  drawn actor positions in yalms, height positive
            up: reference, loaded slots; Kuluu, the rendered Transform of each entity with a mesh
            (model_draws query), indexed by act_index (the low 12 bits of the id from a client that sends none)
  event_actors [{"index", "server_id", "name_colour", "name_colour_default", "motion_tag", "field_20c",
            "drawn", "link_index"}]  the fields event opcode 0xAE subs 1-8 write: reference, loaded slots;
            Kuluu, every entity (key-drive event_actors), or "not_modelled" from a client without that query
  clock_hold {"active", "override_ticks", "hour", "minute"}  held scene clock; override_ticks is 1/60 Vana-second
            since midnight, -1 when the clock runs; Kuluu adds "origin" (cutscene, debug_row, ...)
  recasts   {"spells": [{"id","remaining_seconds"}], "abilities": [...]}  running timers, sorted by id
  particles.<directory>.<id>.running|live  running/emitting generator and live element presence
            request both four-byte tags explicitly, for example particles.m_up.up10.running.
            The Kuluu emitting counter excludes distance-culled instances.

The reference menu_stack comes from reference_menu.py, which owns the window-manager addresses and
reads every focusable window with its cursor row (from 0), row text and row count. That layout is
unchecked live. A reference build with no menu layout falls back to the control port `state` menu
name: one level with row, label and length None.

`model.look` holds bare model ids; the reference adapter removes each PC slot word's tag. `pos.x` and `pos.y`
are the horizontal position. `pos.z` is the height of the drawn actor in game coordinates, positive down: the
reference reads the actor's local position, and Kuluu its rendered Transform (model_draws query). Kuluu's z is
null for an entity with no drawn actor, and "not_modelled" from a client without that query.

The reference adapter names game fields (Race, Look.Head, Animations) only through the control
port `lua` command. No guest address appears here. Kuluu comes from three key-drive queries,
`entities`, `chat_log` and `config` (impl Bead kuluu-next-j48h). `anim` is the base idle motion tag (Animations[0]), not the
playing motion; `anim_set` lists all ten tags (slots 0-4 are fixed names, slots 5-9 the actor's own). Kuluu publishes both under
the same meaning from its render actor. The reference model, animation
and config reads are unchecked live (Bead kuluu-next-0bcz). Option reads go through
reference_readback.py, which owns the guest addresses and the code-signature check.
A query the client lacks raises SceneUnavailable, which pair_drive reports as a drive error.
"""

from dataclasses import dataclass
import re

SECTIONS = ("entities", "chat", "config", "menu_stack", "cursor", "recasts", "effect_draws", "sun_screen", "clock_hold", "env", "actors",
            "event_actors", "actor_pos", "unity_info")
PARTICLE_PATH = re.compile(r"^!?particles\.([A-Za-z0-9_]{4})\.([A-Za-z0-9_]{4})(?=\.|\s|$)")
CHAT_LINES = 50
ENTITY_RADIUS = 50
ENTITY_LIMIT = 200
ANIM_SLOTS = 10
STANDARD_MODEL_TYPE = 2
TAGGED_MODEL_TYPES = (6, 7)
NPC_MODEL_FLAG = 0x9000
LOOK_SLOTS = ("Head", "Body", "Hands", "Legs", "Feet", "Main", "Sub", "Ranged")

# One round trip for the per-entity fields the control `entities` command omits. Every read is
# guarded, so a field the host does not expose becomes null (a missing value), not a failure.
REF_EXTRAS_LUA = """
local ids, out = %s, {}
local function get(i, f, sub) local ok, v = pcall(xi.game.entity, i, f, sub) if ok then return v end end
for _, i in ipairs(ids) do
  local actor_type = get(i, 'Type')
  local race, look, standard_model, npc_model
  if actor_type == 2 then
    standard_model = get(i, 'Look.Hair')
  elseif actor_type == 6 or actor_type == 7 then
    local lo = get(i, 'Look.unknown0012', 0)
    local hi = get(i, 'Look.unknown0012', 1)
    if lo and hi then npc_model = lo + hi * 256 end
  else
    race, look = get(i, 'Race'), {}
    for n, slot in ipairs(%s) do look[n] = get(i, 'Look.' .. slot) end
  end
  local costume = get(i, 'CostumeId')
  local set = {}
  local anim = get(i, 'Animations')
  if type(anim) == 'table' then for n = 1, 10 do set[n] = anim[n] end end
  out[#out + 1] = {index = i, type = actor_type, race = race, look = look, anim_set = set,
                   standard_model = standard_model, npc_model = npc_model, costume = costume}
end
return out
"""


class SceneUnavailable(Exception):
    """The side cannot answer this scene query."""


@dataclass(frozen=True)
class ParticleSection:
    directory: str
    ids: tuple[str, ...]


def sections_for(paths):
    """Request only the scene sections and particle IDs named by the paths."""
    heads = set()
    particle_ids = {}
    for path in paths:
        path = path.lstrip()
        heads.add(path.replace("[", ".").split(".", 1)[0].lstrip("!"))
        if match := PARTICLE_PATH.match(path):
            directory, generator = match.groups()
            particle_ids.setdefault(directory, set()).add(generator)
    return [s for s in SECTIONS if s in heads] + [
        ParticleSection(directory, tuple(sorted(ids))) for directory, ids in particle_ids.items()
    ]


def _lua_list(items):
    return "{" + ",".join(str(int(i)) if isinstance(i, int) else '"%s"' % i for i in items) + "}"


def decode_tag(word):
    """A motion tag word (four ASCII bytes, little-endian, space padded) as text; other values pass through."""
    if not isinstance(word, int) or isinstance(word, bool) or word <= 0:
        return word
    raw = (word & 0xFFFFFFFF).to_bytes(4, "little")
    if all(32 <= b < 127 for b in raw):
        return raw.decode("ascii").rstrip()
    return word


def npc_model(raw):
    """Strip the tagged model word's flags after a successful read."""
    if type(raw) is not int or not 0 <= raw <= 0xFFFF or raw & NPC_MODEL_FLAG != NPC_MODEL_FLAG:
        return None
    return raw & ~NPC_MODEL_FLAG


def _pos(raw):
    if not isinstance(raw, dict):
        return None
    return {k: raw.get(k) for k in ("x", "y", "z")}


# --- reference adapter ----------------------------------------------------------------------------

def bare_look(words):
    """PC slot model ids from the reference's look words, which tag slot n (from 0) with (n + 1) * 0x1000.

    A word without its slot's tag passes through, so an unexpected word shows as a difference.
    """
    if not isinstance(words, list):
        return words
    return [w - (n + 1) * 0x1000 if type(w) is int and w >> 12 == n + 1 else w for n, w in enumerate(words)]


def ref_entities(call):
    """`call(cmd, args)` is the reference control port call."""
    rows = call("entities", {"radius": ENTITY_RADIUS, "limit": ENTITY_LIMIT}) or []
    extras = call("lua", {"code": REF_EXTRAS_LUA % (_lua_list([r["index"] for r in rows]), _lua_list(LOOK_SLOTS))}) or []
    by_index = {e.get("index"): e for e in extras if isinstance(e, dict)}
    out = []
    for r in rows:
        extra = by_index.get(r.get("index"), {})
        tags = [decode_tag(t) for t in (extra.get("anim_set") or [])]
        actor_type = extra.get("type")
        # The pinned CHAR_NPC look dispatch stores Type 2 in Look.Hair and Types 6/7 in the tagged word.
        if actor_type == STANDARD_MODEL_TYPE:
            model = {"race": None, "look": [extra.get("standard_model")]}
        elif actor_type in TAGGED_MODEL_TYPES:
            model = {"race": None, "look": [npc_model(extra.get("npc_model"))]}
        else:
            model = {"race": extra.get("race"), "look": bare_look(extra.get("look"))}
        out.append({"id": r.get("id"), "name": r.get("name"), "model": model, "costume": extra.get("costume"),
                    "pos": _pos(r.get("position")), "anim": tags[0] if tags else None,
                    "anim_set": tags or None})
    return out


def chat_lines(reply, side):
    """The drawn lines of a chat_log reply.

    A Kuluu line with `hidden` true is not drawn: a Chat Filters drop, or a battle-log entry held
    for its caster's damage callback. The held entry prints later as a separate line, so keeping
    the hidden copy made one use read twice (kuluu-next-50j3).
    """
    lines = reply.get("lines") if isinstance(reply, dict) else None
    if not isinstance(lines, list) or any(not isinstance(line, dict) for line in lines):
        raise SceneUnavailable(f"{side} chat_log reply has no valid lines array")
    return [{"mode": line.get("mode"), "text": line.get("text")} for line in lines if line.get("hidden") is not True]


def ref_server_status(call, index):
    """The server status of the entity at `index`, or None. Read through the control `lua` command.

    The control `state` status is the client's own copy, which can return to 0 while the server status
    holds (docs/nameplate-overlap-and-event-10098-status-observation-implement-084c-w278-20261225.json).
    """
    value = call("lua", {"code": "return xi.game.entity(%d, 'StatusServer')" % index})
    return value if type(value) is int else None


def ref_chat(call, limit=CHAT_LINES):
    return chat_lines(call("chat_log", {"since": 0, "limit": limit}), "reference")


def _level(title, row=None, label=None, length=None):
    return {"title": title, "row": row, "label": label, "length": length}


def menu_stack_of(levels):
    """The normalised menu_stack section for a list of levels, bottom to top."""
    return {"open": bool(levels), "depth": len(levels), "levels": levels, "top": levels[-1] if levels else None}


def cursor_of(stack):
    top = stack["top"] or _level(None)
    return {"title": top["title"], "row": top["row"], "label": top["label"]}


def _control_port(call):
    """The control port of a `Reference.call` bound method; None for any other callable."""
    return getattr(getattr(call, "__self__", None), "port", None)


def _default_menu_pin(call=None):
    """The menu pin of the running reference's stamp: its commit and the game version of its build."""
    import reference_menu as rm
    import reference_readback as rb
    port = _control_port(call)
    commit = rm.read_stamp_commit(None, port)
    return rm.lookup_pin(commit, rb.read_stamp_game(None, port))


def ref_menu_stack(call, pin=None):
    """The reference menu levels read through reference_menu (the adapter that owns guest addresses).

    A build with no runtime stamp or no menu layout gives one level named by the control `state`
    menu field, with no row. A known build whose code bytes differ raises SceneUnavailable.
    """
    import reference_menu as rm
    try:
        pin = pin or _default_menu_pin(call)
    except (OSError, KeyError, ValueError, rm.ReadbackError):
        name = (call("state", {}) or {}).get("menu")
        return menu_stack_of([_level(name)] if name else [])
    try:
        levels = rm.menu_levels(call("lua", {"code": rm.build_code(pin)}), pin)
    except (rm.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference menu readback failed: {err}") from err
    return menu_stack_of([_level(lv["title"], lv["row"], lv["label"], lv["length"]) for lv in levels])


def ref_color_editor(call, pin=None):
    """The reference Font Colors editor as {"focus", "rgb"}. Raises SceneUnavailable when unreadable."""
    import reference_menu as rm
    try:
        pin = pin or _default_menu_pin(call)
        return rm.read_editor(lambda code: call("lua", {"code": code}), pin)
    except (rm.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference colour editor readback failed: {err}") from err


def ref_cursor(call):
    return cursor_of(ref_menu_stack(call))


# Reference raw option value to Kuluu config value. Kuluu key: (option id, converter).
def _same(v):
    return v


def _on_zero(v):
    return 1 if v == 0 else 0


def _on_one(v):
    return 1 if v == 1 else 0


def _table(mapping):
    return lambda v: mapping.get(v)


CONFIG_OPTIONS = {
    "damage_display": (0x13, _same),                       # Log 0, Both 1, Screen 2 on both sides
    "clipping_plane": (0x3E, _same),                       # slider position 0 to 25 on both sides
    "shadows": (0x3A, _table({2: 0, 0: 1, 1: 2})),         # reference High 2, Normal 0, Off 1; Kuluu High 0, Normal 1, Off 2
    "weapon_effect": (0xBE, _on_zero),
    "area_display": (0xC0, _on_one),
    "party_icon_display": (0xC2, _on_one),
    "timer_display": (0xC3, _on_one),
}

# Bit fields of option 0x99: Kuluu key, bit, Kuluu value when the bit is set.
CONFIG_BITS_99 = {
    "icon_type": (2, 0),                   # "1" (0) is the set state
    "furniture_camera_collision": (6, 0),  # ON (1) is the clear state
    "target_expressions": (7, 0),          # ON (1) is the clear state
}
EFFECT_ROWS = 18
# Kuluu's name for each Config > Effects row, in bit order of option 0x92
# (docs/config-effects-toggles-research-20261202.md).
_EFFECT_SIDES = ("you", "monster", "party", "non_party_pc")
KULUU_EFFECT_KEYS = (
    ("effect_all_effects_during_battle",)
    + tuple(f"effect_{source}_to_{target}" for source in _EFFECT_SIDES for target in _EFFECT_SIDES)
    + ("effect_screen_shaking",)
)

# Chat filter rows 1..55: (server word, bit) and the local Hold bit of option 0x34.
CHAT_ROW_BITS = {
    1: ("B", 0), 6: ("C", 19), 7: ("C", 20), 9: ("B", 3), 10: ("B", 1), 11: ("C", 16), 12: ("B", 4),
    13: ("B", 5), 14: ("B", 6), 15: ("B", 7), 16: ("B", 8), 17: ("B", 9), 18: ("B", 23), 19: ("B", 13),
    20: ("B", 14), 21: ("B", 15), 22: ("B", 16), 23: ("B", 17), 24: ("B", 24), 25: ("B", 18),
    26: ("B", 19), 27: ("B", 20), 28: ("B", 21), 29: ("B", 22), 30: ("C", 9), 31: ("C", 8),
    32: ("C", 4), 33: ("C", 5), 34: ("C", 6), 35: ("C", 7), 36: ("C", 3), 37: ("C", 2), 38: ("B", 28),
    39: ("B", 29), 40: ("C", 0), 41: ("C", 1), 42: ("B", 25), 43: ("B", 10), 44: ("B", 11),
    45: ("B", 12), 46: ("B", 26), 47: ("B", 27), 48: ("C", 10), 49: ("C", 11), 50: ("C", 12),
    51: ("C", 15), 52: ("C", 17),
}
CHAT_HOLD_BITS = {1: 0, 10: 1, 2: 2, 3: 3, 4: 4, 9: 5, 52: 6, 8: 7, 5: 8, 6: 9, 7: 10}
CHAT_SYSTEM_ROWS = {53: 1, 54: 2, 55: 3}
CHAT_OFF, CHAT_ON, CHAT_HOLD = 0, 1, 2

CONFIG_IDS = sorted({o for o, _ in CONFIG_OPTIONS.values()} | {0x99, 0x92, 0x32, 0x33, 0x34, 0x35})


def chat_filter_rows(words):
    """Rows 1..55 as 0 OFF, 1 ON, 2 Hold from the raw options 0x32..0x35 (Hold wins, then ON, then OFF)."""
    server = {"B": words[0x32] & 0xFFFFFFFF, "C": words[0x33] & 0xFFFFFFFF}
    hold, level = words[0x34], words[0x35]
    rows = {}
    for row in range(1, 56):
        if row in CHAT_HOLD_BITS and hold >> CHAT_HOLD_BITS[row] & 1:
            value = CHAT_HOLD
        elif row in CHAT_SYSTEM_ROWS:
            value = CHAT_ON if level >= CHAT_SYSTEM_ROWS[row] else CHAT_OFF
        elif row in CHAT_ROW_BITS:
            word, bit = CHAT_ROW_BITS[row]
            value = CHAT_ON if server[word] >> bit & 1 else CHAT_OFF
        else:
            value = CHAT_OFF
        rows[f"chat_filter_{row}"] = value
    return rows


def config_from_raw(raw):
    """Convert raw option values {id: int} to Kuluu config values. Pure; the tests drive it directly."""
    out = {}
    for key, (option, convert) in CONFIG_OPTIONS.items():
        if option in raw:
            out[key] = convert(raw[option])
    if 0x99 in raw:
        for key, (bit, set_value) in CONFIG_BITS_99.items():
            out[key] = set_value if raw[0x99] >> bit & 1 else 1 - set_value
    if 0x92 in raw:
        for n in range(EFFECT_ROWS):
            out[f"effects_{n}"] = raw[0x92] >> n & 1
    if all(o in raw for o in (0x32, 0x33, 0x34, 0x35)):
        out.update(chat_filter_rows(raw))
    return out


def config_from_kuluu(options):
    """Kuluu option values with each effect row also under `effects_N`, the reference reader's name."""
    out = dict(options)
    for n, key in enumerate(KULUU_EFFECT_KEYS):
        if key in out:
            out[f"effects_{n}"] = out[key]
    return out


def _default_pin(call=None):
    import reference_readback as rb
    commit = rb.read_stamp_commit(None, _control_port(call))
    return rb.lookup_pin(commit, "30261102_0")


def ref_config(call, pin=None):
    """Option values read through reference_readback (the adapter that owns guest addresses).

    Fails closed: an unknown pin or a code-signature mismatch raises SceneUnavailable. A reference
    build with no readable runtime stamp gives no pin identity, so its options read as missing.
    """
    import json
    import reference_readback as rb
    try:
        try:
            pin = pin or _default_pin(call)
        except (rb.ReadbackError, OSError, KeyError, ValueError):
            return {}
        reply = call("lua", {"code": rb.build_code(pin, CONFIG_IDS)})
        if isinstance(reply, str):
            reply = json.loads(reply)
        rb.check_signature(pin, reply["sig"])
        raw = {int(k): v for k, v in reply["options"].items()}
    except (rb.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference option readback failed: {err}") from err
    return config_from_raw(raw)


def _default_recast_pin(call=None):
    import reference_recast as rc
    commit = rc.read_stamp_commit(None, _control_port(call))
    return rc.lookup_pin(commit, "30261102_0")


def ref_recasts(call, pin=None):
    """Running spell and ability timers read through reference_recast (the adapter that owns guest addresses).

    Fails closed: an unknown pin, a missing runtime stamp or a code-signature mismatch raises
    SceneUnavailable. Timers are whole seconds, rounded up from the reference 1/60 s ticks.
    """
    import reference_recast as rc
    try:
        pin = pin or _default_recast_pin(call)
        return rc.recasts_of(call("lua", {"code": rc.build_code(pin)}), pin)
    except (rc.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference recast readback failed: {err}") from err


def ref_effect_draws(call):
    """The reference draw log is read through its own trace, not a control command."""
    raise SceneUnavailable("effect_draws has no reference scene reader; read the reference draw log")


def particle_presence(rows, section, running_field, include_unlabelled_routines=False):
    """Fold census groups by ID. A requested ID with no qualifying rows is quiet."""
    if not isinstance(rows, list):
        raise SceneUnavailable("particle census has no generator array")
    out = {generator: {"running": False, "live": False} for generator in section.ids}
    for row in rows:
        if not isinstance(row, dict) or not isinstance(row.get("id"), str) or "directory" not in row:
            raise SceneUnavailable("malformed particle census row")
        generator, directory = row["id"], row["directory"]
        if directory is not None and not isinstance(directory, str):
            raise SceneUnavailable("invalid particle census directory")
        if generator not in out:
            continue
        if include_unlabelled_routines and directory is None and not isinstance(row.get("kind"), str):
            raise SceneUnavailable(f"missing particle census kind for {generator}")
        same_directory = directory == section.directory
        # Kuluu's routine rows have no directory. The paired fixture must start quiet.
        unlabelled_routine = include_unlabelled_routines and directory is None and row.get("kind") == "routine"
        if not (same_directory or unlabelled_routine):
            continue
        running, live = row.get(running_field), row.get("live_particles")
        if any(type(count) not in (int, float) or count < 0 or count % 1 for count in (running, live)):
            raise SceneUnavailable(f"invalid particle census counts for {generator}")
        out[generator]["running"] |= running > 0
        out[generator]["live"] |= live > 0
    return out


def _default_particle_pin(call=None):
    import reference_particle_census as pc
    return pc.lookup_pin(pc.read_stamp_commit(None, _control_port(call)), "30261102_0")


def ref_particles(call, section, pin=None):
    import reference_particle_census as pc
    try:
        pin = pin or _default_particle_pin(call)
        reply = call("lua", {"code": pc.build_code(pin, section.directory)})
        rows = pc.census_of(reply, pin)["generators"]
    except (pc.ReadbackError, OSError, KeyError, ValueError, TypeError, AttributeError, IndexError) as err:
        raise SceneUnavailable(f"reference particle census failed: {err}") from err
    return particle_presence(rows, section, "running")


def ref_sun_screen(call, pin=None):
    """The sun disc screen anchor read through reference_readback (the adapter that owns guest addresses).

    It projects the disc anchor with the lens-flare draw's rule, in viewport pixels with y down.
    Fails closed: an unknown pin, a missing runtime stamp or a code-signature mismatch raises
    SceneUnavailable. Kuluu reports physical pixels, so compare u and v when the sizes differ.
    """
    import reference_readback as rb
    try:
        pin = pin or _default_pin(call)
        return rb.sun_screen_of(call("lua", {"code": rb.build_sun_code(pin)}), pin)
    except (rb.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference sun readback failed: {err}") from err


def ref_clock_hold(call, pin=None):
    """The scene clock hold read through reference_readback (the adapter that owns guest addresses).

    `active` is the clock auto-sync flag being off. hour, minute and override_ticks come from the scene
    clock that lighting reads, and are None when no hold is active. The env override slot is reported
    apart as env_override_ticks. Fails closed like ref_sun_screen.
    """
    import reference_readback as rb
    try:
        pin = pin or _default_pin(call)
        clock = rb.clock_of(call("lua", {"code": rb.build_clock_code(pin)}), pin)
    except (rb.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference clock readback failed: {err}") from err
    held = clock["active"]
    return {"active": held, "override_ticks": clock["ticks"] if held else None,
            "hour": clock["hour"] if held else None, "minute": clock["minute"] if held else None,
            "env_override_ticks": clock["env_override_ticks"]}


def ref_env(call, pin=None):
    """The scene wind pair, its event save slot and the weather, read through reference_readback.

    Two `lua` calls: wind, then weather. Fails closed: an unknown pin, a missing runtime stamp or a
    code-signature mismatch in either reading raises SceneUnavailable.
    """
    import reference_readback as rb
    try:
        pin = pin or _default_pin(call)
        wind = rb.wind_of(call("lua", {"code": rb.build_wind_code(pin)}), pin)
        weather = rb.weather_of(call("lua", {"code": rb.build_weather_code(pin)}), pin)
        return {"wind": wind, "weather": weather}
    except (rb.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference env readback failed: {err}") from err


def ref_actors(call, pin=None):
    """Flag words of every loaded actor slot read through reference_readback.

    Select a slot with actors[index=N].flags. Same fail-closed rules as ref_env.
    """
    import reference_readback as rb
    try:
        pin = pin or _default_pin(call)
        return rb.actor_flags_of(call("lua", {"code": rb.build_actor_flags_code(pin)}), pin)
    except (rb.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference actor flags readback failed: {err}") from err


def ref_actor_pos(call, pin=None):
    """Drawn position of every loaded actor slot read through reference_readback.

    Select a slot with actor_pos[index=N].pos.height. Same fail-closed rules as ref_env.
    """
    import reference_readback as rb
    try:
        pin = pin or _default_pin(call)
        return rb.actor_pos_of(call("lua", {"code": rb.build_actor_pos_code(pin)}), pin)
    except (rb.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference actor position readback failed: {err}") from err


def ref_event_actors(call, pin=None):
    """The event 0xAE sub-effect fields of every loaded actor slot, read through reference_readback.

    Select a slot with event_actors[index=N].name_colour, .field_20c or .link_index. Same fail-closed
    rules as ref_env.
    """
    import reference_readback as rb
    try:
        pin = pin or _default_pin(call)
        return rb.event_ae_of(call("lua", {"code": rb.build_event_ae_code(pin)}), pin)
    except (rb.ReadbackError, OSError, KeyError, ValueError, TypeError) as err:
        raise SceneUnavailable(f"reference event 0xAE readback failed: {err}") from err


def ref_unity_info(call):
    """The reference Unity Info values have no control-port reader; read them from frames."""
    raise SceneUnavailable("unity_info has no reference scene reader; compare the reference frame")


REF_READERS = {"unity_info": ref_unity_info, "entities": ref_entities, "chat": ref_chat, "config": ref_config,
               "menu_stack": ref_menu_stack, "cursor": ref_cursor, "recasts": ref_recasts,
               "effect_draws": ref_effect_draws, "sun_screen": ref_sun_screen, "clock_hold": ref_clock_hold,
               "env": ref_env, "actors": ref_actors, "actor_pos": ref_actor_pos,
               "event_actors": ref_event_actors, "particles": ref_particles}


# --- Kuluu adapter --------------------------------------------------------------------------------

def _kuluu_model(raw):
    if isinstance(raw, dict):
        return {"race": raw.get("race"), "look": raw.get("look")}
    return {"race": None, "look": [raw] if raw is not None else None}


def _kuluu_entity_rows(query):
    reply = query("entities")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu entities query status {reply.get('status')!r}")
    return reply.get("entities", [])


def _drawn_z(query):
    """{id: drawn height in game coordinates} from model_draws, or None when the client cannot report it."""
    reply = query("model_draws")
    if reply.get("status", "ok") != "ok":
        return None
    return {a.get("id"): round(-a["pos"]["y"], 3) + 0.0
            for a in reply.get("actors") or [] if isinstance(a.get("pos"), dict)}


def kuluu_entities(query):
    """`query(name, **fields)` returns the key-drive reply dict for one query."""
    entities = _kuluu_entity_rows(query)
    drawn = _drawn_z(query)
    out = []
    for e in entities:
        pos = _pos(e.get("pos"))
        if pos:
            pos["z"] = NOT_MODELLED if drawn is None else drawn.get(e.get("id"))
        # Kuluu reports no costume as null; the reference's CostumeId word reads 0.
        out.append({"id": e.get("id"), "name": e.get("name"), "model": _kuluu_model(e.get("model")),
                    "costume": e.get("costume") or 0, "pos": pos, "anim": e.get("anim"), "anim_set": e.get("anim_set")})
    return out


def kuluu_chat(query, limit=CHAT_LINES):
    reply = query("chat_log", since=0, limit=limit)
    if isinstance(reply, dict) and reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu chat_log query status {reply.get('status')!r}")
    return chat_lines(reply, "Kuluu")[-limit:]


def kuluu_config(query):
    reply = query("config")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu config query status {reply.get('status')!r}")
    return config_from_kuluu(reply.get("options") or {})


def kuluu_menu_stack(query):
    """The key-drive menu_stack reply. `no_menu` is an empty stack; any other non-ok status is unavailable."""
    reply = query("menu_stack")
    status = reply.get("status", "ok")
    if status == "no_menu":
        return menu_stack_of([])
    if status != "ok":
        raise SceneUnavailable(f"Kuluu menu_stack query status {status!r}")
    return menu_stack_of([_level(lv.get("title"), lv.get("cursor"), lv.get("label"), lv.get("length"))
                          for lv in reply.get("levels", [])])


def kuluu_color_editor(query):
    """The Kuluu Font Colors editor as {"focus", "rgb", "grabbed"}. Raises SceneUnavailable when closed."""
    reply = query("menu_stack")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu menu_stack query status {reply.get('status')!r}")
    editor = reply.get("editor")
    if not editor:
        raise SceneUnavailable("no Kuluu Font Colors editor is open")
    return {"focus": editor["focus"], "rgb": list(editor["rgb"]), "grabbed": bool(editor["grabbed"])}


def kuluu_cursor(query):
    return cursor_of(kuluu_menu_stack(query))


def kuluu_recasts(query):
    """The key-drive recasts reply as running timers sorted by id.

    A table the session has not received yet (`not_received`, `unavailable`) has no running
    timers, so it reads empty. A missing scene is unavailable.
    """
    reply = query("recasts")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu recasts query status {reply.get('status')!r}")

    def rows(table):
        entries = (reply.get(table) or {}).get("entries") or []
        return sorted(({"id": e.get("id"), "remaining_seconds": e.get("remaining_seconds")} for e in entries),
                      key=lambda e: e["id"])
    return {"spells": rows("spells"), "abilities": rows("abilities")}


def kuluu_effect_draws(query):
    """The harness-only key-drive effect_draws reply: live elements sorted by class, id, then age."""
    reply = query("effect_draws")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu effect_draws query status {reply.get('status')!r}")
    elements = sorted(reply.get("elements") or [],
                      key=lambda e: (e.get("class") or "", e.get("effect_id") or "", e.get("age_secs") or 0))
    return {"screen_copy_draw_seq": reply.get("screen_copy_draw_seq"), "screen_copy_view_seq": reply.get("screen_copy_view_seq"),
            "view_seq": reply.get("view_seq"), "elements": elements}


def kuluu_unity_info(query):
    """The key-drive unity_info reply: cursor, its label and the label/value rows of the open page."""
    reply = query("unity_info")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu unity_info query status {reply.get('status')!r}")
    return {"cursor": reply.get("cursor"), "cursor_label": reply.get("cursor_label"),
            "rows": list(reply.get("rows") or [])}


def kuluu_particles(query, section):
    rows = []
    for generator in section.ids:
        reply = query("particle_census", id=generator)
        if not isinstance(reply, dict) or reply.get("status") != "ok":
            raise SceneUnavailable(f"Kuluu particle census unavailable for {generator}")
        generators = reply.get("generators")
        if not isinstance(generators, list):
            raise SceneUnavailable(f"Kuluu particle census has no generator array for {generator}")
        rows.extend(generators)
    return particle_presence(rows, section, "emitting", include_unlabelled_routines=True)


def kuluu_sun_screen(query):
    """The harness-only key-drive sun_screen reply: direction, altitude and projected pixel position."""
    reply = query("sun_screen")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu sun_screen query status {reply.get('status')!r}")
    keys = ("hour", "sun_altitude", "sun_above_horizon", "sun_direction", "target_size_px",
            "screen_px", "box_px", "in_front", "on_screen")
    out = {k: reply.get(k) for k in keys}
    px = reply.get("screen_px")
    out["x"], out["y"] = (px[0], px[1]) if px else (None, None)
    size = reply.get("target_size_px")
    out["u"], out["v"] = (px[0] / size[0], px[1] / size[1]) if px and size and all(size) else (None, None)
    return out


def kuluu_clock_hold(query):
    """The harness-only clock_hold reply: active, origin, hour, minute and override_ticks (-1 = none)."""
    reply = query("clock_hold")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu clock_hold query status {reply.get('status')!r}")
    return {k: reply.get(k) for k in ("active", "origin", "hour", "minute", "override_ticks")}


NOT_MODELLED = "not_modelled"
# Kuluu holds the state, but no key-drive query reports it, so a pair cannot read it yet.
NOT_EXPOSED = "not_exposed"
TARGET_INDEX_MASK = 0xFFF


def kuluu_event_state(query):
    """The event_state reply: the 0x97 wind override, the event weather and the actor flag bits."""
    reply = query("event_state")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu event_state query status {reply.get('status')!r}")
    return reply


def _f32_of_word(word):
    """The f32 with the same bits as a raw u32 word, matching the reference a_f/b_f fields."""
    import struct
    return struct.unpack("<f", struct.pack("<I", word & 0xFFFFFFFF))[0]


def kuluu_wind(query):
    """The scene wind pair: the 0x97 override during an event, else the rest pair (4, 10).

    During an override the save slot is active and holds the rest pair. Outside one, saved.a/b
    read not_modelled: the reference keeps its last saved pair there, and Kuluu does not.
    """
    wind = kuluu_event_state(query).get("wind") or {}
    saved = wind.get("saved")
    if wind.get("active") and saved:
        slot = {"active": True, "a": saved["base"] & 0xFFFFFFFF, "b": saved["width"] & 0xFFFFFFFF}
    else:
        slot = {"active": bool(wind.get("active")), "a": NOT_MODELLED, "b": NOT_MODELLED}
    if wind.get("base") is None or wind.get("width") is None:
        # A build older than the rest pair reports no pair outside an event.
        return {"a": NOT_MODELLED, "b": NOT_MODELLED, "a_f": NOT_MODELLED, "b_f": NOT_MODELLED,
                "saved": slot}
    a, b = wind["base"] & 0xFFFFFFFF, wind["width"] & 0xFFFFFFFF
    return {"a": a, "b": b, "a_f": _f32_of_word(a), "b_f": _f32_of_word(b), "saved": slot}


def kuluu_env(query):
    """The scene wind pair and the scene weather.

    `weather` is the event weather (0xAE sub 0, 0x77) while one holds, else the last 0x057 weather.
    tag, weight and objects read the render sky blend in the reference schema, and not_modelled
    when Kuluu reports no blend. Kuluu applies a 0x057 at once, so the reference pending store and
    its tag read not_exposed.
    """
    weather = kuluu_event_state(query).get("weather") or {}
    server = weather.get("server")
    scene = weather.get("weather") if weather.get("active") else server
    objects = weather.get("objects")
    sky = (lambda key: weather.get(key)) if objects is not None else (lambda key: NOT_MODELLED)
    return {"wind": kuluu_wind(query),
            "weather": {"tag": sky("tag"), "weather": scene, "weight": sky("weight"),
                        "objects": sky("objects"),
                        "server": {"weather": server, "tag": NOT_EXPOSED,
                                   "offset": weather.get("server_offset"),
                                   "pending": NOT_EXPOSED, "pending_weather": NOT_EXPOSED}}}


def _slot_index(eid, act_index):
    """The reported act_index, the reference slot index; the id mask only when the client sends none.

    A PC id is its character id, so its low 12 bits can equal an NPC's index.
    """
    if type(act_index) is int:
        return act_index
    return eid & TARGET_INDEX_MASK if type(eid) is int else None


def kuluu_actors(query):
    """One row per Kuluu entity, indexed by its act_index.

    Kuluu keeps only the bits that the event actor flag opcodes edit, so each row's words hold those
    bits at the reference word offsets and no others. A reference word with other bits set differs
    by those bits alone. An entity with no event_state entry takes the reply's rest_words, the words
    of an actor no event touched (+0x128 bits 0x1 and 0x20000 are set from actor init). `blink` is 0
    while 0x81 holds the eyes, else 1, so an actor without a built model reads 1 here and None on
    the reference.
    """
    state = kuluu_event_state(query)
    flags = {a["id"]: a for a in state.get("actors", [])}
    rest = state.get("rest_words") or {}
    rows = []
    for e in _kuluu_entity_rows(query):
        eid = e.get("id")
        f = flags.get(eid, {})
        words = f.get("words", rest)
        word_120 = words.get("0x120", 0)
        variant = f.get("model_variant")
        rows.append({"index": _slot_index(eid, e.get("act_index")), "flags": word_120,
                     "event_bit": bool(word_120),
                     "words": {"0x120": word_120, "0x128": words.get("0x128", 0),
                               "0x12c": words.get("0x12c", 0), "0x148": words.get("0x148", 0)},
                     "floor_snap_hold": bool(f.get("floor_snap_hold")),
                     "talk": words.get("0x148", 0) & 0xFFFF,
                     "blink": 0 if f.get("blink_held") else 1,
                     "model_variant": NOT_MODELLED if variant is None else variant,
                     "event_model_variant": variant})
    return sorted(rows, key=lambda r: (r["index"] is None, r["index"] or 0))


def kuluu_actor_pos(query):
    """One row per Kuluu actor with a mesh: its rendered Transform from the model_draws query.

    Bevy y is height up and Bevy -z is north, so the rows share the reference schema.
    Rows are keyed by act_index as _slot_index gives it.
    """
    reply = query("model_draws")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu model_draws query status {reply.get('status')!r}")
    rows = []
    for actor in reply.get("actors") or []:
        eid, pos, act_index = actor.get("id"), actor.get("pos"), actor.get("act_index")
        if not isinstance(eid, int) or isinstance(eid, bool) or not isinstance(pos, dict):
            continue
        rows.append({"index": _slot_index(eid, act_index),
                     "pos": {"x": round(pos["x"], 3), "north": round(-pos["z"], 3) + 0.0,
                             "height": round(pos["y"], 3) + 0.0}})
    return sorted(rows, key=lambda r: r["index"])


EVENT_AE_FIELDS = ("name_colour", "name_colour_default", "motion_tag", "field_20c", "drawn", "link_index")


def kuluu_event_actors(query):
    """One row per Kuluu entity from the key-drive event_actors query.

    A client without that query leaves every 0xAE field not_modelled.
    """
    reply = query("event_actors")
    if reply.get("status") != "ok":
        rows = []
        for e in _kuluu_entity_rows(query):
            eid = e.get("id")
            known = type(eid) is int
            row = {"index": _slot_index(eid, e.get("act_index")), "server_id": eid if known else None}
            row.update({field: NOT_MODELLED for field in EVENT_AE_FIELDS})
            rows.append(row)
        return sorted(rows, key=lambda r: (r["index"] is None, r["index"] or 0))
    rows = []
    for a in reply.get("actors", []):
        row = {"index": a.get("index"), "server_id": a.get("id")}
        row.update({field: a.get(field) for field in EVENT_AE_FIELDS})
        rows.append(row)
    return sorted(rows, key=lambda r: r["index"])


KULUU_READERS = {"unity_info": kuluu_unity_info, "entities": kuluu_entities, "chat": kuluu_chat, "config": kuluu_config,
                 "menu_stack": kuluu_menu_stack, "cursor": kuluu_cursor, "recasts": kuluu_recasts,
                 "effect_draws": kuluu_effect_draws, "sun_screen": kuluu_sun_screen, "clock_hold": kuluu_clock_hold,
                 "env": kuluu_env, "actors": kuluu_actors, "actor_pos": kuluu_actor_pos,
                 "event_actors": kuluu_event_actors, "particles": kuluu_particles}


def read_sections(readers, transport, sections, degrade=False):
    """Read each wanted section with the side's readers. `transport` is the call or query function.

    With `degrade`, a section whose reader fails reads {"unavailable": reason} so one missing
    reader does not hide the others. Without it the failure propagates.
    """
    out = {}
    for section in sections:
        if isinstance(section, ParticleSection):
            target, name = out.setdefault("particles", {}), section.directory
            reader, args = "particles", (transport, section)
        else:
            target, name = out, section
            reader, args = name, (transport,)
        try:
            target[name] = readers[reader](*args)
        except Exception as err:
            if not degrade:
                raise
            target[name] = {"unavailable": f"{type(err).__name__}: {err}"}
    return out
