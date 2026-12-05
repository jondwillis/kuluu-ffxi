"""Normalised scene state for pair_drive: entity list, chat log lines, and config values.

Both sides map into one schema, so one path reads the same on each:

  entities  [{"id", "name", "model", "pos": {"x","y","z"}, "anim"}]  nearest first on the reference
  chat      [{"mode", "text"}]                                      oldest first, last CHAT_LINES lines
  config    {"option name": value}                                  selected option values

The reference adapter names game fields (Race, Look.Head, Animations) only through the control
port `lua` command. No guest address appears here. Kuluu comes from three key-drive queries,
`entities`, `chat_log` and `config`, which the client does not serve yet (impl Bead kuluu-next-j48h). The reference model, animation and
config reads are unchecked live (Bead kuluu-next-0bcz).
A query the client lacks raises SceneUnavailable, which pair_drive reports as a drive error.
"""

SECTIONS = ("entities", "chat", "config")
CHAT_LINES = 50
ENTITY_RADIUS = 50
ENTITY_LIMIT = 200
LOOK_SLOTS = ("Head", "Body", "Hands", "Legs", "Feet", "Main", "Sub", "Ranged")

# One round trip for the per-entity fields the control `entities` command omits. Every read is
# guarded, so a field the host does not expose becomes null (a missing value), not a failure.
REF_EXTRAS_LUA = """
local ids, out = %s, {}
local function get(i, f) local ok, v = pcall(xi.game.entity, i, f) if ok then return v end end
for _, i in ipairs(ids) do
  local look = {}
  for n, slot in ipairs(%s) do look[n] = get(i, 'Look.' .. slot) end
  local anim = get(i, 'Animations')
  if type(anim) == 'table' then anim = anim[1] end
  out[#out + 1] = {index = i, race = get(i, 'Race'), look = look, anim = anim}
end
return out
"""


class SceneUnavailable(Exception):
    """The side cannot answer this scene query."""


def sections_for(paths):
    """The scene sections the given dotted paths read, in SECTIONS order."""
    heads = {p.replace("[", ".").split(".", 1)[0].lstrip("!") for p in paths}
    return [s for s in SECTIONS if s in heads]


def _lua_list(items):
    return "{" + ",".join(str(int(i)) if isinstance(i, int) else '"%s"' % i for i in items) + "}"


def _pos(raw):
    if not isinstance(raw, dict):
        return None
    return {k: raw.get(k) for k in ("x", "y", "z")}


# --- reference adapter ----------------------------------------------------------------------------

def ref_entities(call):
    """`call(cmd, args)` is the reference control port call."""
    rows = call("entities", {"radius": ENTITY_RADIUS, "limit": ENTITY_LIMIT}) or []
    extras = call("lua", {"code": REF_EXTRAS_LUA % (_lua_list([r["index"] for r in rows]), _lua_list(LOOK_SLOTS))}) or []
    by_index = {e.get("index"): e for e in extras if isinstance(e, dict)}
    out = []
    for r in rows:
        extra = by_index.get(r.get("index"), {})
        out.append({"id": r.get("id"), "name": r.get("name"),
                    "model": {"race": extra.get("race"), "look": extra.get("look")},
                    "pos": _pos(r.get("position")), "anim": extra.get("anim")})
    return out


def ref_chat(call, limit=CHAT_LINES):
    reply = call("chat_log", {"since": 0, "limit": limit}) or {}
    return [{"mode": line.get("mode"), "text": line.get("text")} for line in reply.get("lines", [])]


def ref_config(call):
    """The reference exposes no option readback through the control port. Config paths read as missing."""
    return {}


REF_READERS = {"entities": ref_entities, "chat": ref_chat, "config": ref_config}


# --- Kuluu adapter --------------------------------------------------------------------------------

def _kuluu_model(raw):
    if isinstance(raw, dict):
        return {"race": raw.get("race"), "look": raw.get("look")}
    return {"race": None, "look": [raw] if raw is not None else None}


def kuluu_entities(query):
    """`query(name, **fields)` returns the key-drive reply dict for one query."""
    reply = query("entities")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu entities query status {reply.get('status')!r}")
    return [{"id": e.get("id"), "name": e.get("name"), "model": _kuluu_model(e.get("model")),
             "pos": _pos(e.get("pos")), "anim": e.get("anim")} for e in reply.get("entities", [])]


def kuluu_chat(query, limit=CHAT_LINES):
    reply = query("chat_log", since=0, limit=limit)
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu chat_log query status {reply.get('status')!r}")
    return [{"mode": line.get("mode"), "text": line.get("text")} for line in reply.get("lines", [])][-limit:]


def kuluu_config(query):
    reply = query("config")
    if reply.get("status", "ok") != "ok":
        raise SceneUnavailable(f"Kuluu config query status {reply.get('status')!r}")
    return dict(reply.get("options") or {})


KULUU_READERS = {"entities": kuluu_entities, "chat": kuluu_chat, "config": kuluu_config}


def read_sections(readers, transport, sections):
    """Read each wanted section with the side's readers. `transport` is the call or query function."""
    return {name: readers[name](transport) for name in sections}
