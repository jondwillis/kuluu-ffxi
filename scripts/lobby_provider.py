#!/usr/bin/env python3
"""Proxy the trial lobby and rewrite the roster, world list and login flags from a JSON fixture.

  lobby_provider.py run --fixture scripts/lobby-provider/two-worlds.json --listen 54310,54311,54312,54313
  lobby_provider.py show --fixture FIXTURE      print the fixture after validation
  lobby_provider.py validate FIXTURE...         check fixtures and exit

Both clients reach the character list in states the LSB trial server cannot stage.
The provider listens on loopback for the auth, data, view and search ports.
It forwards each connection to the trial relay (default 127.0.0.1:58431,58430,58001,58002).
Auth (TLS) and search pass through byte for byte. Map traffic is UDP and never passes here.
The view stream is framed IXFF packets. The provider rewrites these server packets:
  0x05 login good: expansion and feature bits (+0x20, +0x24).
  0x20 character list: roster entries of 0x8c bytes.
  0x23 world list: entries of 0x14 bytes.
An added character that logs in as an upstream one gets that character's content id and char id in the 0x20,
because each client sends an id from its roster entry in the UDP map login, which never passes here.
It answers some client packets itself (0x26 login, 0x1F/0x24 list errors, 0x07, 0x14, 0x21, 0x22, 0x28, 0x2B)
when the fixture says so. A local 0x22/0x21 pair creates a character in the fixture roster, not in the database.
Each rewritten or local server packet gets a new MD5 identifier at +0x0C, as the game checks it.
The data stream 0x03 list (Kuluu reads it, the reference host ignores it) gets the same additions.
Local answers leave the server's lobby key counter behind the client's. Before the next forwarded request,
the provider sends the server extra 0x24 requests and drops their replies, so the 0x0B map key still matches.
docs/lobby-provider.md lists each field with its provenance in the pinned reference.
"""
import argparse
import asyncio
import copy
import hashlib
import json
import socket
import struct
import sys
import time
from pathlib import Path

# --- IXFF envelope ------------------------------------------------------------------------------------
# f_10116690 checks size in [0x1c, 0xfc0], then MD5 over `size` bytes with +0x0C..+0x1C zeroed.
IXFF = 0x46465849
HEADER = 0x1C
MIN_SIZE = 0x1C
MAX_SIZE = 0xFC0
IDENT = slice(0x0C, 0x1C)

# Server commands (f_10116f30, jump on cmd-3).
S2C_OK = 0x03
S2C_ERROR = 0x04
S2C_LOGIN_GOOD = 0x05
S2C_NEXT_LOGIN = 0x0B
S2C_CHAR_LIST = 0x20
S2C_WORLD_LIST = 0x23

# Client commands (f_10116760, jump on cmd-7).
C2S_SELECT = 0x07
C2S_DELETE = 0x14
C2S_GET_CHARS = 0x1F
C2S_REGISTER = 0x21
C2S_NAME_CHECK = 0x22
C2S_GET_WORLDS = 0x24
C2S_LOGIN = 0x26
C2S_RENAME = 0x28
C2S_WORLD_PICK = 0x2B

ERROR_SIZE = 0x24  # code at +0x20 goes to ctx+0x13c
OK_SIZE = 0x20
LOGIN_EXPANSIONS = 0x20  # -> ctx+0x1a20
LOGIN_FEATURES = 0x24  # -> ctx+0x1a24

# --- roster entry (0x20 list, entries at +0x20, count u32 at +0x1c) ------------------------------------
ROSTER_COUNT = 0x1C
ROSTER_ENTRIES = 0x20
ENTRY_SIZE = 0x8C
ROSTER_MAX = 16  # ctx+0x148 + 16 * 0x8c == ctx+0xa08; the 0x20 copy has no bound check.
E_CONTENT_ID = 0x00
E_CHAR_ID_LO = 0x04
E_WORLD_ID = 0x06
E_STATUS = 0x08
E_FLAGS = 0x0A
E_CHAR_ID_HI = 0x0B
E_NAME = 0x0C
E_WORLD_NAME = 0x1C
NAME_LEN = 16
E_CHARDATA = 0x2C
CHARDATA_LEN = 0x60
E_RACE = 0x2C
E_FACE = 0x30
E_EQUIPMENT = 0x38
EQUIPMENT_SLOTS = 8
E_ZONE_LO = 0x48
E_ZONE_HI = 0x4F
FLAG_RENAME = 0x01  # f_100ef950, consumed by f_10244c00 at 0x10244f70
FLAG_RACE_CHANGE = 0x02  # f_100ef980 -> view +0x94; f_10243020 draws the mark left of the name
EMPTY_NAME = " "  # 0x103502b8: a status 1 slot with this name is an empty, creatable slot

# --- world list (0x23, count u32 at +0x1c, entries at +0x20) -------------------------------------------
WORLD_COUNT = 0x1C
WORLD_ENTRIES = 0x20
WORLD_SIZE = 0x14

# --- rename and world pick requests ------------------------------------------------------------------
REQ_CONTENT_ID = 0x1C
REQ_CHAR_ID = 0x20
REQ_NAME = 0x24
REQ_WORLD_ID = 0x20  # 0x2B: u32 from ctx+0x1a18, set by f_10116650

# --- character creation requests (builder f_10116760) -------------------------------------------------
# The reference fills both from the selected roster slot (index ctx+0x140, entry at ctx+0x148+i*0x8c).
# 0x22 name check, 0x60 bytes (case 0x10116a67): +0x1c slot content id, +0x20 name (entry +0x0c),
#   +0x30 passwd, +0x40 world name (entry +0x1c), +0x50 Gold World Pass (ctx+0xa08).
# 0x21 register, 0x90 bytes (case 0x101169de): +0x1c slot content id, +0x20 passwd,
#   +0x30 0x60 bytes copied from entry +0x2c (the character info block).
# Kuluu sends the same two shapes (lobby_client.rs build_view_name_check, build_view_register_char).
# LSB reads the 0x22 name and pass and the 0x21 info bytes.
CREATE_NAME = 0x20
CREATE_WORLD_NAME = 0x40
CREATE_PASS = 0x50
REGISTER_INFO = 0x30

# --- lobby key counter (LSB 73e01519 src/login/view_session.cpp) ------------------------------------------
# Both clients step a counter once per request below and once per reply below. LSB counts the same
# requests and replies it sees and seeds the map key with it (data_session.cpp, 0x0B). A 0x04 error
# steps it only when it answers one of KEY_ERROR_REQUESTS. A 0x05 resets both sides to its key + 1.
KEY_REQUESTS = frozenset({0x07, 0x14, 0x1F, 0x21, 0x22, 0x24, 0x28, 0x2B})
KEY_REPLIES = frozenset({0x03, 0x0B, 0x20, 0x23})
KEY_ERROR_REQUESTS = frozenset({0x22, 0x24, 0x28, 0x2B})
PAD_SIZE = 0x2C  # a 0x24 request; LSB reads only the command and the session hash
PAD_TIMEOUT = 5.0

# --- data port (LSB/Kuluu interoperability, not derived from the recomp) -------------------------------
DATA_CHAR_LIST_REQ = 0xA1
DATA_CHAR_LIST = 0x03
DATA_LIST_SIZE = 0x148
DATA_ACCOUNT = slice(1, 5)
DATA_HASH = slice(12, 28)

DEFAULT_UPSTREAM = (58431, 58430, 58001, 58002)
PORT_NAMES = ("auth", "data", "view", "search")
SCHEMA = "kuluu-lobby-provider/1"


# --- packet helpers --------------------------------------------------------------------------------------
def seal(packet):
    """Write the MD5 identifier at +0x0C: MD5 over the packet with the field zeroed."""
    packet = bytearray(packet)
    packet[IDENT] = bytes(16)
    packet[IDENT] = hashlib.md5(bytes(packet)).digest()
    return packet


def sealed(packet):
    """True when +0x0C holds the MD5 that f_10116690 expects."""
    blank = bytearray(packet)
    blank[IDENT] = bytes(16)
    return hashlib.md5(bytes(blank)).digest() == bytes(packet[IDENT])


def header(packet):
    """Return (size, command) or None when the packet is not IXFF."""
    if len(packet) < HEADER:
        return None
    size, magic, command = struct.unpack_from("<III", packet, 0)
    if magic != IXFF:
        return None
    return size, command & 0x7FFFFFFF


def build(command, size):
    packet = bytearray(size)
    struct.pack_into("<III", packet, 0, size, IXFF, command)
    return packet


def encode_error(code):
    packet = build(S2C_ERROR, ERROR_SIZE)
    struct.pack_into("<I", packet, 0x20, code)
    return seal(packet)


def encode_ok():
    return seal(build(S2C_OK, OK_SIZE))


def text(raw):
    raw = bytes(raw).split(b"\0", 1)[0]
    return raw.decode("ascii", "replace")


def put_text(buf, offset, value, length=NAME_LEN):
    data = value.encode("ascii")[: length - 1]
    buf[offset:offset + length] = data + bytes(length - len(data))


# --- roster -------------------------------------------------------------------------------------------
def decode_entry(raw):
    raw = bytes(raw)
    content_id, char_lo, world_id, status, flags, char_hi = struct.unpack_from("<IHHHBB", raw, 0)
    zone = raw[E_ZONE_LO] | ((raw[E_ZONE_HI] & 1) << 8)
    return {
        "content_id": content_id,
        "char_id": char_lo | (char_hi << 16),
        "world_id": world_id,
        "status": status,
        "rename_required": bool(flags & FLAG_RENAME),
        "race_change": bool(flags & FLAG_RACE_CHANGE),
        "flags": flags,
        "name": text(raw[E_NAME:E_NAME + NAME_LEN]),
        "world_name": text(raw[E_WORLD_NAME:E_WORLD_NAME + NAME_LEN]),
        "race": struct.unpack_from("<H", raw, E_RACE)[0],
        "face": struct.unpack_from("<H", raw, E_FACE)[0],
        "equipment": list(struct.unpack_from("<8H", raw, E_EQUIPMENT)),
        "zone": zone,
        "raw": raw,
    }


def encode_entry(fields, template=None):
    """Encode one 0x8c entry. Unknown bytes come from `template` (or zero)."""
    raw = bytearray(template if template is not None else bytes(ENTRY_SIZE))
    if len(raw) != ENTRY_SIZE:
        raise ValueError("roster template must be 0x8c bytes")
    if "content_id" in fields:
        struct.pack_into("<I", raw, E_CONTENT_ID, fields["content_id"])
    if "char_id" in fields:
        struct.pack_into("<H", raw, E_CHAR_ID_LO, fields["char_id"] & 0xFFFF)
        raw[E_CHAR_ID_HI] = (fields["char_id"] >> 16) & 0xFF
    if "world_id" in fields:
        struct.pack_into("<H", raw, E_WORLD_ID, fields["world_id"])
    if "status" in fields:
        struct.pack_into("<H", raw, E_STATUS, fields["status"])
    flags = raw[E_FLAGS]
    if "flags" in fields:
        flags = fields["flags"]
    for key, bit in (("rename_required", FLAG_RENAME), ("race_change", FLAG_RACE_CHANGE)):
        if key in fields:
            flags = (flags | bit) if fields[key] else (flags & ~bit)
    raw[E_FLAGS] = flags & 0xFF
    if "name" in fields:
        put_text(raw, E_NAME, fields["name"])
    if "world_name" in fields:
        put_text(raw, E_WORLD_NAME, fields["world_name"])
    if "race" in fields:
        struct.pack_into("<H", raw, E_RACE, fields["race"])
    if "face" in fields:
        struct.pack_into("<H", raw, E_FACE, fields["face"])
    if "equipment" in fields:
        models = list(fields["equipment"])[:EQUIPMENT_SLOTS]
        models += [0] * (EQUIPMENT_SLOTS - len(models))
        struct.pack_into("<8H", raw, E_EQUIPMENT, *models)
    if "zone" in fields:
        raw[E_ZONE_LO] = fields["zone"] & 0xFF
        raw[E_ZONE_HI] = (raw[E_ZONE_HI] & 0xFE) | ((fields["zone"] >> 8) & 1)
    return bytes(raw)


def decode_roster(packet):
    count = struct.unpack_from("<I", packet, ROSTER_COUNT)[0]
    avail = (len(packet) - ROSTER_ENTRIES) // ENTRY_SIZE
    entries = []
    for i in range(min(count, avail)):
        off = ROSTER_ENTRIES + i * ENTRY_SIZE
        entries.append(decode_entry(packet[off:off + ENTRY_SIZE]))
    return entries


def encode_roster(raws, command_word=S2C_CHAR_LIST):
    if len(raws) > ROSTER_MAX:
        raise ValueError(f"roster holds at most {ROSTER_MAX} entries, got {len(raws)}")
    packet = build(command_word, ROSTER_ENTRIES + ENTRY_SIZE * len(raws))
    struct.pack_into("<I", packet, ROSTER_COUNT, len(raws))
    for i, raw in enumerate(raws):
        off = ROSTER_ENTRIES + i * ENTRY_SIZE
        packet[off:off + ENTRY_SIZE] = raw
    return seal(packet)


def populated(entry):
    return entry["status"] != 0 and entry["content_id"] != 0 and entry["name"].strip() != ""


# --- world list ---------------------------------------------------------------------------------------
def decode_worlds(packet):
    count = struct.unpack_from("<I", packet, WORLD_COUNT)[0]
    avail = (len(packet) - WORLD_ENTRIES) // WORLD_SIZE
    worlds = []
    for i in range(min(count, avail)):
        off = WORLD_ENTRIES + i * WORLD_SIZE
        worlds.append({"id": struct.unpack_from("<I", packet, off)[0], "name": text(packet[off + 4:off + 20])})
    return worlds


def encode_worlds(worlds, command_word=S2C_WORLD_LIST):
    packet = build(command_word, WORLD_ENTRIES + WORLD_SIZE * len(worlds))
    if len(packet) > MAX_SIZE:
        raise ValueError("world list too long for one packet")
    struct.pack_into("<I", packet, WORLD_COUNT, len(worlds))
    for i, world in enumerate(worlds):
        off = WORLD_ENTRIES + i * WORLD_SIZE
        struct.pack_into("<I", packet, off, world["id"])
        put_text(packet, off + 4, world["name"])
    return seal(packet)


def rewrite_login_good(packet, expansions=None, features=None):
    packet = bytearray(packet)
    if expansions is not None:
        struct.pack_into("<I", packet, LOGIN_EXPANSIONS, expansions)
    if features is not None:
        struct.pack_into("<I", packet, LOGIN_FEATURES, features)
    return seal(packet)


# --- data port list (LSB format as Kuluu reads it; labelled LSB, not recomp-derived) --------------------
def decode_data_list(buf):
    count = buf[1]
    entries = []
    for i in range(min(count, ROSTER_MAX)):
        off = 16 * (i + 1)
        content_id, char_lo, world_id, char_hi = struct.unpack_from("<IHBB", buf, off)
        entries.append({"content_id": content_id, "char_id": char_lo | (char_hi << 16), "world_id": world_id})
    return entries


def encode_data_list(entries, template=None):
    buf = bytearray(template if template is not None else bytes(DATA_LIST_SIZE))
    buf[0] = DATA_CHAR_LIST
    buf[1] = len(entries)
    for i in range(ROSTER_MAX):
        off = 16 * (i + 1)
        buf[off:off + 8] = bytes(8)
    for i, entry in enumerate(entries[:ROSTER_MAX]):
        off = 16 * (i + 1)
        struct.pack_into("<IHBB", buf, off, entry["content_id"], entry["char_id"] & 0xFFFF,
                         entry.get("world_id", 0) & 0xFF, (entry["char_id"] >> 16) & 0xFF)
    return bytes(buf)


# --- fixtures -----------------------------------------------------------------------------------------
ENTRY_KEYS = {"content_id", "char_id", "world_id", "status", "flags", "rename_required", "race_change",
              "name", "world_name", "race", "face", "equipment", "zone"}
ADD_KEYS = ENTRY_KEYS | {"appearance_from", "select_as", "alias_ids", "note"}
EDIT_KEYS = ENTRY_KEYS - {"content_id"} | {"match", "remove", "note"}
REPLY_KEYS = {"select", "delete", "rename", "world_pick", "name_check", "register"}
CREATE_KEYS = {"world_id", "select_as", "alias_ids", "content_id", "char_id", "zone", "note"}


def reply_value(value, where):
    if value in (None, "forward", "ok") or (isinstance(value, int) and value >= 0):
        return value
    raise ValueError(f"{where}: reply must be 'forward', 'ok' or an error code, got {value!r}")


def rename_reply_value(value, where):
    """A rename reply is one reply, or {"default": reply, "by_name": {new name: reply}}."""
    if not isinstance(value, dict):
        return reply_value(value, where)
    if set(value) - {"default", "by_name"} or not value.get("by_name"):
        raise ValueError(f"{where}: a reply table needs 'by_name' and takes only 'default' besides it")
    return {"default": reply_value(value.get("default", "forward"), f"{where}.default"),
            "by_name": {name: reply_value(reply, f"{where}.by_name.{name}")
                        for name, reply in value["by_name"].items()}}


def validate(fixture):
    """Check a fixture and fill defaults. Return a normalized copy."""
    fixture = copy.deepcopy(fixture)
    if fixture.get("schema") != SCHEMA:
        raise ValueError(f"schema must be {SCHEMA!r}")
    worlds = fixture.get("worlds")
    if worlds is not None:
        ids = [w["id"] for w in worlds]
        if len(set(ids)) != len(ids) or any(not 0 < i < 0x100 for i in ids):
            raise ValueError("world ids must be unique and in 1..255")
        for w in worlds:
            put_text(bytearray(NAME_LEN), 0, w["name"])
    accounts = fixture.get("accounts")
    if not isinstance(accounts, dict) or not accounts:
        raise ValueError("accounts must map an account id or '*' to a profile")
    for key, profile in accounts.items():
        if key != "*" and not key.isdigit():
            raise ValueError(f"account key {key!r} must be '*' or a decimal account id")
        where = f"accounts[{key}]"
        login = profile.setdefault("login", {})
        unknown = set(login) - {"expansions", "features", "error", "list_error"}
        if unknown:
            raise ValueError(f"{where}.login: unknown keys {sorted(unknown)}")
        roster = profile.setdefault("roster", {})
        roster.setdefault("keep_upstream", True)
        roster.setdefault("edit", [])
        roster.setdefault("add", [])
        unknown = set(roster) - {"keep_upstream", "edit", "add", "keep_empty"}
        if unknown:
            raise ValueError(f"{where}.roster: unknown keys {sorted(unknown)}")
        for edit in roster["edit"]:
            if set(edit) - EDIT_KEYS:
                raise ValueError(f"{where}.edit: unknown keys {sorted(set(edit) - EDIT_KEYS)}")
            if not isinstance(edit.get("match"), (str, int)):
                raise ValueError(f"{where}.edit: 'match' must be a name or a content id")
        seen = set()
        for add in roster["add"]:
            if set(add) - ADD_KEYS:
                raise ValueError(f"{where}.add: unknown keys {sorted(set(add) - ADD_KEYS)}")
            for need in ("content_id", "char_id", "name"):
                if need not in add:
                    raise ValueError(f"{where}.add: missing {need!r}")
            if add["content_id"] in seen:
                raise ValueError(f"{where}.add: duplicate content id {add['content_id']}")
            if not isinstance(add.get("alias_ids", True), bool):
                raise ValueError(f"{where}.add {add['name']}: alias_ids must be true or false")
            seen.add(add["content_id"])
            put_text(bytearray(NAME_LEN), 0, add["name"])
            if worlds is not None and "world_id" in add and add["world_id"] not in {w["id"] for w in worlds}:
                raise ValueError(f"{where}.add {add['name']}: world_id {add['world_id']} not in worlds")
        replies = profile.setdefault("replies", {})
        if set(replies) - REPLY_KEYS:
            raise ValueError(f"{where}.replies: unknown keys {sorted(set(replies) - REPLY_KEYS)}")
        for name in REPLY_KEYS:
            check = rename_reply_value if name == "rename" else reply_value
            replies[name] = check(replies.get(name, "forward"), f"{where}.replies.{name}")
        if replies["name_check"] != "forward" and replies["register"] == "forward":
            # LSB's 0x21 needs the name its own 0x22 reserved; without it, it closes the connection.
            raise ValueError(f"{where}.replies: a local name_check needs a local register")
        create = profile.setdefault("create", {})
        if set(create) - CREATE_KEYS:
            raise ValueError(f"{where}.create: unknown keys {sorted(set(create) - CREATE_KEYS)}")
        create.setdefault("content_id", 900901)
        create.setdefault("char_id", 0xF00901)
        create.setdefault("select_as", "@first")
        if not isinstance(create.get("alias_ids", True), bool):
            raise ValueError(f"{where}.create: alias_ids must be true or false")
        if worlds is not None and "world_id" in create and create["world_id"] not in {w["id"] for w in worlds}:
            raise ValueError(f"{where}.create: world_id {create['world_id']} not in worlds")
    return fixture


def load_fixture(path):
    return validate(json.loads(Path(path).read_text()))


def world_name(worlds, world_id):
    for world in worlds or ():
        if world["id"] == world_id:
            return world["name"]
    return None


def world_id_named(worlds, name):
    for world in worlds or ():
        if world["name"] == name:
            return world["id"]
    return None


def key_steps(request, reply_command=None):
    """Key counter steps for one request and its reply, as LSB counts them."""
    steps = 1 if request in KEY_REQUESTS else 0
    if reply_command in KEY_REPLIES or (reply_command == S2C_ERROR and request in KEY_ERROR_REQUESTS):
        steps += 1
    return steps


class Profile:
    """The roster state of one account profile. Local renames and deletes change it."""

    def __init__(self, profile, worlds):
        self.spec = profile
        self.worlds = worlds
        self.login = profile["login"]
        self.replies = profile["replies"]
        self.adds = [dict(a) for a in profile["roster"]["add"]]
        self.edits = profile["roster"]["edit"]
        self.keep_upstream = profile["roster"]["keep_upstream"]
        self.keep_empty = profile["roster"].get("keep_empty", True)
        self.create = profile["create"]
        self.upstream = {}  # content id -> decoded upstream entry, from the last 0x20
        self.removed = set()  # content ids removed by a local delete
        self.overrides = {}  # content id -> fields set by a local rename or world pick
        self.pending = None  # the last 0x22 name check: name and world name
        self.created = 0

    def edit_for(self, entry):
        """Return the first edit whose `match` is this content id, this name, or "*"."""
        for edit in self.edits:
            match = edit["match"]
            if match == "*" or (isinstance(match, int) and match == entry["content_id"]) or match == entry["name"]:
                return edit
        return None

    def find_upstream(self, ref):
        """Find an upstream character by content id, name, or "@first" (the first populated one)."""
        for entry in self.upstream.values():
            if not populated(entry):
                continue
            if ref == "@first" or (isinstance(ref, int) and entry["content_id"] == ref) or entry["name"] == ref:
                return entry
        return None

    def synthetic_ids(self):
        return {a["content_id"] for a in self.adds}

    def wire_ids(self, add):
        """Return the (content id, char id) that the clients get for an added character.

        A forwarded select logs in as the `select_as` character, so the server prepares a map session for
        that character id. The clients do not send the 0x0B id to the map; each one sends an id from its
        own roster entry. The reference sends the entry char id (+0x04, +0x0B) in the map 0x00A (w38 map log:
        0xF00101 for Otherworld). Kuluu sends the entry content id (+0x00) and checks the 0x0B +0x1C against it.
        The map login is UDP and never passes here, so the entry itself carries the real ids.
        The fixture content id stays the row key inside the provider.
        """
        if add.get("alias_ids", True) and self.replies["select"] == "forward":
            target = add.get("select_as")
            source = self.find_upstream(target) if target is not None else None
            if source is not None:
                return source["content_id"], source["char_id"]
        return add["content_id"], add["char_id"]

    def rows(self):
        """Return the listed rows in roster order as (row key, wire content id, name, rename_required)."""
        rows = []
        if self.keep_upstream:
            for key, entry in self.upstream.items():
                if not populated(entry) or key in self.removed:
                    continue
                edit = self.edit_for(entry)
                if edit is not None and edit.get("remove"):
                    continue
                fields = {"name": entry["name"], "rename_required": entry["rename_required"]}
                fields.update({k: v for k, v in (edit or {}).items() if k in fields})
                fields.update(self.overrides.get(key, {}))
                rows.append((key, key, fields["name"], fields["rename_required"]))
        for add in self.adds:
            key = add["content_id"]
            if key in self.removed:
                continue
            fields = {"name": add["name"], "rename_required": add.get("rename_required", False)}
            fields.update(self.overrides.get(key, {}))
            rows.append((key, self.wire_ids(add)[0], fields["name"], fields["rename_required"]))
        return rows

    def resolve(self, content_id, command, packet):
        """Return (row key, ambiguous candidate names or None) for the content id of a client request.

        An aliased row shares its content id with the real character. A 0x07 carries the name at +0x24,
        so the name picks the row. A 0x28 renames the row that still has the rename bit. A 0x14 or 0x2B
        carries no name; the provider takes the first such row and reports the candidates.
        """
        if content_id in self.synthetic_ids():
            return content_id, None  # an unaliased row, or a roster sent before the alias applied
        rows = [row for row in self.rows() if row[1] == content_id]
        if len(rows) <= 1:
            return (rows[0][0] if rows else content_id), None
        pick = []
        if command == C2S_SELECT and len(packet) >= REQ_NAME + NAME_LEN - 1:
            name = text(packet[REQ_NAME:REQ_NAME + NAME_LEN - 1])
            pick = [row for row in rows if row[2][:NAME_LEN - 1] == name]
        elif command == C2S_RENAME:
            pick = [row for row in rows if row[3]]
        if len(pick) == 1:
            return pick[0][0], None
        return rows[0][0], [row[2] for row in rows]

    def fixture_entry(self, content_id):
        """Return ('add', spec) or ('edit', spec) for a content id the fixture owns, else None."""
        for add in self.adds:
            if add["content_id"] == content_id:
                return "add", add
        entry = self.upstream.get(content_id)
        if entry is not None:
            edit = self.edit_for(entry)
            if edit is not None:
                return "edit", edit
        return None

    def roster(self, upstream_entries):
        """Return the list of 0x8c entries to send in place of the upstream list."""
        self.upstream = {e["content_id"]: e for e in upstream_entries if e["content_id"]}
        live, empty = [], []
        template = None
        for entry in upstream_entries:
            if template is None and populated(entry):
                template = entry["raw"]
            if not populated(entry):
                # A local 0x21 fills the reference's selected empty slot, so that slot is no longer empty.
                if self.keep_empty and entry["content_id"] not in self.synthetic_ids():
                    empty.append(entry["raw"])
                continue
            if not self.keep_upstream or entry["content_id"] in self.removed:
                continue
            edit = self.edit_for(entry)
            fields = {}
            if edit is not None:
                if edit.get("remove"):
                    continue
                fields = {k: v for k, v in edit.items() if k in ENTRY_KEYS}
                if "world_id" in fields and "world_name" not in fields:
                    name = world_name(self.worlds, fields["world_id"])
                    if name:
                        fields["world_name"] = name
            fields.update(self.overrides.get(entry["content_id"], {}))
            live.append(encode_entry(fields, entry["raw"]))
        for add in self.adds:
            if add["content_id"] in self.removed:
                continue
            base = template
            if "appearance_from" in add:
                source = self.find_upstream(add["appearance_from"])
                base = source["raw"] if source else template
            fields = {"status": 1}
            fields.update({k: v for k, v in add.items() if k in ENTRY_KEYS})
            fields["content_id"], fields["char_id"] = self.wire_ids(add)
            if "world_id" in fields and "world_name" not in fields:
                name = world_name(self.worlds, fields["world_id"])
                if name:
                    fields["world_name"] = name
            fields.setdefault("rename_required", False)
            fields.setdefault("race_change", False)
            fields.update(self.overrides.get(add["content_id"], {}))
            raw = bytearray(base) if base is not None else bytearray(ENTRY_SIZE)
            info = add.get("info")
            if info is not None:
                raw[E_CHARDATA:E_CHARDATA + len(info)] = info
            elif base is None:
                fields.setdefault("race", 1)
                fields.setdefault("face", 1)
            live.append(encode_entry(fields, bytes(raw)))
        out = live + empty
        return out[:ROSTER_MAX]

    def data_list(self, upstream):
        """Mirror the roster changes on the data port 0x03 list (content id, char id, world id)."""
        def is_live(entry):
            # Kuluu reads this list before the view roster, so an unseen entry counts as live when its
            # char id is set (an unused content id arrives with char id 0).
            known = self.upstream.get(entry["content_id"])
            return populated(known) if known is not None else entry["char_id"] != 0

        live, rest = [], []
        synthetic = self.synthetic_ids()
        for entry in upstream:
            if entry["content_id"] in synthetic:
                continue
            known = self.upstream.get(entry["content_id"])
            edit = self.edit_for(known) if known is not None else None
            if entry["content_id"] in self.removed or (edit is not None and edit.get("remove")):
                continue
            if not is_live(entry):
                if self.keep_empty:
                    rest.append(entry)
            elif self.keep_upstream:
                live.append(entry)
        for add in self.adds:
            if add["content_id"] not in self.removed:
                live.append({"content_id": add["content_id"], "char_id": add["char_id"],
                             "world_id": add.get("world_id", 0)})
        return (live + rest)[:ROSTER_MAX]

    def note_name_check(self, packet):
        """Remember the 0x22 name, world name and pass for the 0x21 that follows."""
        name = text(packet[CREATE_NAME:CREATE_NAME + 15]) if len(packet) >= CREATE_NAME + 15 else ""
        world = text(packet[CREATE_WORLD_NAME:CREATE_WORLD_NAME + 15]) if len(packet) >= CREATE_PASS else None
        gold_pass = text(packet[CREATE_PASS:CREATE_PASS + 15]) if len(packet) >= CREATE_PASS + 15 else ""
        self.pending = {"name": name, "world_name": world, "gold_world_pass": gold_pass}
        return self.pending

    def register(self, packet):
        """Add the character that a local 0x21 creates. Return its roster spec."""
        pending = self.pending or {"name": "", "world_name": None}
        self.pending = None
        content_id = struct.unpack_from("<I", packet, REQ_CONTENT_ID)[0] if len(packet) >= REQ_CONTENT_ID + 4 else 0
        if content_id == 0 or content_id in self.synthetic_ids() or populated(self.upstream.get(content_id, {
                "status": 0, "content_id": 0, "name": ""})):
            content_id = self.create["content_id"] + self.created
        world = world_id_named(self.worlds, pending["world_name"]) if pending["world_name"] else None
        if world is None:
            world = self.create.get("world_id")
        spec = {"content_id": content_id, "char_id": self.create["char_id"] + self.created,
                "name": pending["name"] or f"Created{self.created + 1}", "appearance_from": "@first",
                "select_as": self.create["select_as"], "alias_ids": self.create.get("alias_ids", True),
                "info": bytes(packet[REGISTER_INFO:REGISTER_INFO + CHARDATA_LEN])}
        if world is not None:
            spec["world_id"] = world
        if pending["world_name"] and world_name(self.worlds, world) is None:
            spec["world_name"] = pending["world_name"]
        if "zone" in self.create:
            spec["zone"] = self.create["zone"]
        self.created += 1
        self.adds.append(spec)
        return spec


# --- provider -----------------------------------------------------------------------------------------
class Provider:
    def __init__(self, fixture, upstream_host="127.0.0.1", upstream_ports=DEFAULT_UPSTREAM, log=None):
        self.fixture = fixture
        self.upstream_host = upstream_host
        self.upstream_ports = tuple(upstream_ports)
        self.log_file = log
        self.worlds = fixture.get("worlds")
        self.profiles = {}
        self.sessions = {}  # session hash (data 0xA1 +12) -> account id
        self.key_drift = {}  # session hash -> client key steps the server has not seen
        self.pad_templates = {}  # session hash -> the client's last 0x24, reused as padding
        self.servers = []

    def log(self, event, **fields):
        record = {"ev": event, "mono": round(time.monotonic(), 6), "wall": round(time.time(), 6), **fields}
        if self.log_file:
            self.log_file.write(json.dumps(record) + "\n")
            self.log_file.flush()
        return record

    def slot(self, account_id, conn=None):
        """Return (fixture key, profile slot) for an account, or (None, None) when no profile applies.

        The "*" fixture is a template. Each account gets its own Profile, so one client's upstream
        roster never answers another client's select. A view connection whose account is not known yet
        gets a slot for its session hash. resolve_account moves that slot to the account.
        """
        accounts = self.fixture["accounts"]
        key = str(account_id) if account_id is not None and str(account_id) in accounts else "*"
        if key not in accounts:
            return None, None
        if account_id is not None:
            return key, str(account_id)
        ident = (conn or {}).get("hash")
        return key, f"hash:{ident.hex()}" if ident else "*"

    def profile(self, account_id, conn=None, via=None):
        key, slot = self.slot(account_id, conn)
        ident = (conn or {}).get("hash")
        if self.log_file:
            self.log("profile", via=via, account=account_id, key=key, slot=slot,
                     hash=ident.hex()[:8] if ident else None,
                     upstream=len(self.profiles[slot].upstream) if slot in self.profiles else 0)
        if slot is None:
            return None
        if slot not in self.profiles:
            self.profiles[slot] = Profile(self.fixture["accounts"][key], self.worlds)
        return self.profiles[slot]

    def resolve_account(self, conn, via=None):
        """Give a view connection the account of its session hash once the data port 0xA1 names it.

        LSB sends the data 0x01 that asks for the 0xA1 only after the view 0x1F. So the 0x26, its 0x05
        and the 0x1F pass before the account is known, and the 0x20 reply is the first packet after it.
        """
        if conn.get("account") is not None:
            return conn["account"]
        ident = conn.get("hash")
        account = self.sessions.get(ident)
        if account is None:
            return None
        conn["account"] = account
        self.log("account", via=via, account=account, hash=ident.hex()[:8])
        self.adopt(ident, account)
        return account

    def adopt(self, ident, account):
        """Move the roster state kept under a session hash to the account slot, if that slot holds none."""
        early = self.profiles.pop(f"hash:{ident.hex()}", None)
        if early is None or not early.upstream:
            return
        _, slot = self.slot(account)
        if slot is None:
            return
        current = self.profiles.get(slot)
        if current is None or not (current.upstream or current.removed or current.overrides or current.created):
            self.profiles[slot] = early
            self.log("adopt", account=account, slot=slot, upstream=len(early.upstream))
        else:
            self.log("adopt", account=account, slot=slot, kept="account", dropped=len(early.upstream))

    # view stream -----------------------------------------------------------------------------------
    def rewrite_s2c(self, packet, conn):
        """Return the packet to send to the client in place of one upstream view packet."""
        head = header(packet)
        if head is None:
            return packet
        command = head[1]
        if command == S2C_LOGIN_GOOD:
            self.key_drift[conn.get("hash")] = 0
        via = f"s2c {command:#04x}"
        profile = self.profile(self.resolve_account(conn, via), conn, via)
        if profile is None:
            return packet
        if command == S2C_LOGIN_GOOD and len(packet) >= 0x28:
            exp, feat = profile.login.get("expansions"), profile.login.get("features")
            if exp is not None or feat is not None:
                self.log("rewrite", cmd="0x05", expansions=exp, features=feat)
                return rewrite_login_good(packet, exp, feat)
        elif command == S2C_CHAR_LIST:
            before = decode_roster(packet)
            raws = profile.roster(before)
            self.log("rewrite", cmd="0x20", upstream=len(before), sent=len(raws),
                     names=[text(r[E_NAME:E_NAME + NAME_LEN]) for r in raws],
                     ids=[struct.unpack_from("<I", r, E_CONTENT_ID)[0] for r in raws])
            return encode_roster(raws, struct.unpack_from("<I", packet, 8)[0])
        elif command == S2C_NEXT_LOGIN and len(packet) >= 0x34:
            # Passed unchanged. The id is the one each client must send to the map (see Profile.wire_ids).
            self.log("handoff", char_id=struct.unpack_from("<I", packet, 0x1C)[0], name=text(packet[0x24:0x34]))
        elif command == S2C_WORLD_LIST and self.worlds is not None:
            self.log("rewrite", cmd="0x23", upstream=len(decode_worlds(packet)), sent=len(self.worlds))
            return encode_worlds(self.worlds, struct.unpack_from("<I", packet, 8)[0])
        return packet

    def answer_c2s(self, packet, conn):
        """Return (packet to forward or None, local reply or None) for one client view packet.

        A local reply is counted as key drift: the client stepped its key counter, the server did not.
        """
        forward, reply = self.answer_view(packet, conn)
        if forward is None and reply is not None:
            request = header(packet)[1]
            steps = key_steps(request, header(reply)[1])
            if steps:
                ident = conn.get("hash")
                self.key_drift[ident] = self.key_drift.get(ident, 0) + steps
        return forward, reply

    def answer_view(self, packet, conn):
        head = header(packet)
        if head is None:
            return packet, None
        command = head[1]
        ident = bytes(packet[IDENT])
        conn["hash"] = ident
        via = f"c2s {command:#04x}"
        profile = self.profile(self.resolve_account(conn, via), conn, via)
        if profile is None:
            return packet, None
        if command == C2S_LOGIN and profile.login.get("error") is not None:
            code = profile.login["error"]
            self.log("local", cmd="0x26", reply="error", code=code)
            return None, encode_error(code)
        if command in (C2S_GET_CHARS, C2S_GET_WORLDS) and profile.login.get("list_error") is not None:
            code = profile.login["list_error"]
            self.log("local", cmd=f"{command:#04x}", reply="error", code=code)
            return None, encode_error(code)
        if command == C2S_GET_WORLDS:
            # Forwarded so that the server counts it; rewrite_s2c replaces the 0x23 it returns.
            self.pad_templates[ident] = bytes(packet)
            return packet, None
        if command == C2S_NAME_CHECK:
            pending = profile.note_name_check(packet)
            reply = profile.replies["name_check"]
            if reply == "forward":
                return packet, None
            if reply == "ok":
                self.log("local", cmd="0x22", reply="ok", **pending)
                return None, encode_ok()
            profile.pending = None
            self.log("local", cmd="0x22", reply="error", code=reply, **pending)
            return None, encode_error(reply)
        if command == C2S_REGISTER:
            reply = profile.replies["register"]
            if reply == "forward":
                profile.pending = None
                return packet, None
            if reply == "ok":
                spec = profile.register(packet)
                self.log("local", cmd="0x21", reply="ok", content_id=spec["content_id"], name=spec["name"],
                         world_id=spec.get("world_id"), info_bytes=len(spec["info"]))
                return None, encode_ok()
            profile.pending = None
            self.log("local", cmd="0x21", reply="error", code=reply)
            return None, encode_error(reply)
        if len(packet) < REQ_NAME:
            return packet, None
        sent_id = struct.unpack_from("<I", packet, REQ_CONTENT_ID)[0]
        content_id, candidates = profile.resolve(sent_id, command, packet)
        if candidates is not None:
            self.log("alias_ambiguous", cmd=f"{command:#04x}", content_id=sent_id, candidates=candidates,
                     chose=content_id)
        owned = profile.fixture_entry(content_id)
        if owned is None:
            return packet, None
        kind, spec = owned
        reply_key = {C2S_SELECT: "select", C2S_DELETE: "delete", C2S_RENAME: "rename",
                     C2S_WORLD_PICK: "world_pick"}.get(command)
        if command == C2S_SELECT and kind == "add" and profile.replies["select"] == "forward":
            target = spec.get("select_as")
            source = profile.find_upstream(target) if target is not None else None
            if source is None:
                self.log("select_unresolved", synthetic=spec["name"], select_as=target,
                         account=conn.get("account"), upstream=len(profile.upstream))
                return packet, None
            out = bytearray(packet)
            struct.pack_into("<I", out, REQ_CONTENT_ID, source["content_id"])
            struct.pack_into("<H", out, REQ_CHAR_ID, source["char_id"] & 0xFFFF)
            if len(out) >= REQ_NAME + NAME_LEN:
                put_text(out, REQ_NAME, source["name"])
            self.log("rewrite", cmd="0x07", synthetic=spec["name"], select_as=source["name"], sent_id=sent_id,
                     char_id=source["char_id"])
            return bytes(out), None
        if reply_key is None:
            return packet, None
        reply = profile.replies[reply_key]
        new_name = None
        if command == C2S_RENAME and len(packet) >= REQ_NAME + 15:
            new_name = text(packet[REQ_NAME:REQ_NAME + 15])
        if isinstance(reply, dict):
            reply = reply["by_name"].get(new_name, reply["default"])
        if reply == "forward":
            return packet, None
        if reply == "ok":
            if new_name is not None:
                profile.overrides.setdefault(content_id, {}).update(name=new_name, rename_required=False)
                self.log("local", cmd="0x28", reply="ok", content_id=content_id, name=new_name)
            elif command == C2S_DELETE:
                profile.removed.add(content_id)
                self.log("local", cmd="0x14", reply="ok", content_id=content_id)
            elif command == C2S_WORLD_PICK:
                world = struct.unpack_from("<I", packet, REQ_WORLD_ID)[0]
                moved = {"world_id": world}
                if world_name(self.worlds, world):
                    moved["world_name"] = world_name(self.worlds, world)
                profile.overrides.setdefault(content_id, {}).update(moved)
                self.log("local", cmd="0x2b", reply="ok", content_id=content_id, world_id=world)
            else:
                self.log("local", cmd=f"{command:#04x}", reply="ok", content_id=content_id)
            return None, encode_ok()
        named = {} if new_name is None else {"name": new_name}
        self.log("local", cmd=f"{command:#04x}", reply="error", code=reply, content_id=content_id, **named)
        return None, encode_error(reply)

    # data stream -----------------------------------------------------------------------------------
    def note_data_c2s(self, chunk, conn):
        if chunk and chunk[0] == DATA_CHAR_LIST_REQ and len(chunk) >= 28:
            account = struct.unpack_from("<I", chunk, 1)[0]
            ident = bytes(chunk[DATA_HASH])
            self.sessions[ident] = account
            conn["account"] = account
            conn["hash"] = ident
            conn["expect_list"] = True
            self.log("session", account=account, hash=ident.hex()[:8])

    def rewrite_data_list(self, buf, conn):
        profile = self.profile(conn.get("account"), conn, "data 0x03")
        if profile is None or buf[0] != DATA_CHAR_LIST:
            return bytes(buf)
        upstream = decode_data_list(buf)
        entries = profile.data_list(upstream)
        self.log("rewrite", cmd="data-0x03", upstream=len(upstream), sent=len(entries))
        return encode_data_list(entries, buf)

    # plumbing --------------------------------------------------------------------------------------
    async def open_upstream(self, port):
        reader, writer = await asyncio.wait_for(asyncio.open_connection(self.upstream_host, port), 10)
        writer.get_extra_info("socket").setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        return reader, writer

    async def handle(self, kind, client_reader, client_writer):
        index = PORT_NAMES.index(kind)
        port = self.upstream_ports[index]
        try:
            server_reader, server_writer = await self.open_upstream(port)
        except (OSError, asyncio.TimeoutError) as error:
            self.log("upstream_error", port=kind, error=str(error))
            client_writer.close()
            return
        client_writer.get_extra_info("socket").setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.log("conn", port=kind)
        conn = {}
        if kind == "view":
            pumps = (self.view_c2s(client_reader, server_writer, client_writer, conn),
                     self.view_s2c(server_reader, client_writer, conn))
        elif kind == "data":
            pumps = (self.data_c2s(client_reader, server_writer, conn),
                     self.data_s2c(server_reader, client_writer, conn))
        else:
            pumps = (pipe(client_reader, server_writer), pipe(server_reader, client_writer))
        await asyncio.gather(*pumps)

    async def view_c2s(self, reader, server_writer, client_writer, conn):
        try:
            async for packet in frames(reader):
                if packet is None:
                    break
                forward, reply = self.answer_c2s(packet, conn)
                if forward is not None:
                    head = header(forward)
                    if head is not None and head[1] != C2S_LOGIN:
                        await self.settle_key(conn, server_writer)
                    server_writer.write(forward)
                    await server_writer.drain()
                if reply is not None:
                    client_writer.write(bytes(reply))
                    await client_writer.drain()
        except (ConnectionError, OSError):
            pass
        finally:
            server_writer.close()

    def pad_packet(self, ident):
        template = self.pad_templates.get(ident)
        packet = bytearray(template) if template is not None else build(C2S_GET_WORLDS, PAD_SIZE)
        packet[IDENT] = ident or bytes(16)
        return bytes(packet)

    async def settle_key(self, conn, server_writer):
        """Send padding 0x24 requests until the server's key counter matches the client's.

        Each 0x24 and its 0x23 (or 0x04) reply step the server twice; view_s2c drops the reply.
        An odd drift cannot be repaired: LSB has no request that steps once and still replies.
        """
        ident = conn.get("hash")
        drift = self.key_drift.get(ident, 0)
        while drift >= 2:
            waiter = asyncio.get_running_loop().create_future()
            conn.setdefault("pad", []).append(waiter)
            server_writer.write(self.pad_packet(ident))
            await server_writer.drain()
            try:
                reply = await asyncio.wait_for(waiter, PAD_TIMEOUT)
            except asyncio.TimeoutError:
                conn["pad"].remove(waiter)
                self.log("key_pad_timeout", drift=drift)
                break
            drift -= key_steps(C2S_GET_WORLDS, reply)
            self.key_drift[ident] = drift
            self.log("key_pad", reply=f"{reply:#04x}", drift=drift)
        if drift:
            self.log("key_drift", drift=drift, note="map key will not match the server")

    async def view_s2c(self, reader, writer, conn):
        try:
            async for packet in frames(reader):
                if packet is None:
                    break
                head = header(packet)
                if conn.get("pad") and head is not None and head[1] in (S2C_WORLD_LIST, S2C_ERROR):
                    waiter = conn["pad"].pop(0)
                    if not waiter.done():
                        waiter.set_result(head[1])
                    continue
                writer.write(bytes(self.rewrite_s2c(packet, conn)))
                await writer.drain()
        except (ConnectionError, OSError):
            pass
        finally:
            writer.close()

    async def data_c2s(self, reader, writer, conn):
        try:
            while data := await reader.read(65536):
                self.note_data_c2s(data, conn)
                writer.write(data)
                await writer.drain()
        except (ConnectionError, OSError):
            pass
        finally:
            writer.close()

    async def data_s2c(self, reader, writer, conn):
        pending = bytearray()
        try:
            while data := await reader.read(65536):
                if conn.get("expect_list") or pending:
                    pending += data
                    if pending[0] != DATA_CHAR_LIST:
                        conn["expect_list"] = False
                        data, pending = bytes(pending), bytearray()
                    elif len(pending) < DATA_LIST_SIZE:
                        continue
                    else:
                        conn["expect_list"] = False
                        head, tail = pending[:DATA_LIST_SIZE], pending[DATA_LIST_SIZE:]
                        data, pending = self.rewrite_data_list(head, conn) + bytes(tail), bytearray()
                writer.write(data)
                await writer.drain()
        except (ConnectionError, OSError):
            pass
        finally:
            if pending:
                try:
                    writer.write(bytes(pending))
                except (ConnectionError, OSError):
                    pass
            writer.close()

    async def start(self, listen_ports, bind="127.0.0.1"):
        for kind, port in zip(PORT_NAMES, listen_ports):
            server = await asyncio.start_server(
                lambda r, w, kind=kind: self.handle(kind, r, w), bind, port)
            self.servers.append(server)
        self.log("start", listen=list(self.ports()), upstream=[self.upstream_host, *self.upstream_ports])
        return self

    def ports(self):
        return [server.sockets[0].getsockname()[1] for server in self.servers]

    async def close(self):
        for server in self.servers:
            server.close()
            await server.wait_closed()
        self.log("stop")


async def pipe(reader, writer):
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
    except (ConnectionError, OSError):
        pass
    finally:
        writer.close()


async def frames(reader):
    """Yield whole IXFF packets. After a non-IXFF header, yield raw chunks unchanged."""
    raw_mode = False
    while True:
        if raw_mode:
            data = await reader.read(65536)
            if not data:
                return
            yield data
            continue
        try:
            first = await reader.readexactly(HEADER)
        except asyncio.IncompleteReadError as error:
            if error.partial:
                yield error.partial
            return
        head = header(first)
        if head is None or not MIN_SIZE <= head[0] <= 0x10000:
            raw_mode = True
            yield first
            continue
        try:
            rest = await reader.readexactly(head[0] - HEADER)
        except asyncio.IncompleteReadError as error:
            yield first + error.partial
            return
        yield first + rest


def parse_ports(text_value, count=4):
    ports = tuple(int(p) for p in text_value.split(","))
    if len(ports) != count:
        raise argparse.ArgumentTypeError(f"give {count} ports: auth,data,view,search")
    return ports


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    run = sub.add_parser("run", help="proxy the lobby with a fixture")
    run.add_argument("--fixture", required=True)
    run.add_argument("--listen", type=parse_ports, required=True, help="auth,data,view,search loopback ports")
    run.add_argument("--upstream-host", default="127.0.0.1", help="default: the trial relay on loopback")
    run.add_argument("--upstream", type=parse_ports, default=DEFAULT_UPSTREAM, help="auth,data,view,search")
    run.add_argument("--log", help="append JSON lines here (default stderr)")
    run.add_argument("--login-error", type=lambda v: int(v, 0), help="answer every 0x26 login with this 0x04 code")
    run.add_argument("--select-error", type=lambda v: int(v, 0),
                     help="answer 0x07 for fixture characters with this 0x04 code")
    show = sub.add_parser("show", help="print a validated fixture")
    show.add_argument("--fixture", required=True)
    check = sub.add_parser("validate", help="check fixtures")
    check.add_argument("fixtures", nargs="+")
    args = parser.parse_args(argv)

    if args.cmd == "validate":
        failed = False
        for path in args.fixtures:
            try:
                load_fixture(path)
                print(f"{path}: ok")
            except (ValueError, KeyError, TypeError, json.JSONDecodeError, UnicodeEncodeError) as error:
                failed = True
                print(f"{path}: {error}")
        return 1 if failed else 0
    if args.cmd == "show":
        print(json.dumps(load_fixture(args.fixture), indent=2))
        return 0

    fixture = load_fixture(args.fixture)
    for profile in fixture["accounts"].values():
        if args.login_error is not None:
            profile["login"]["error"] = args.login_error
        if args.select_error is not None:
            profile["replies"]["select"] = args.select_error
    log = open(args.log, "a") if args.log else sys.stderr

    async def serve():
        provider = Provider(fixture, args.upstream_host, args.upstream, log)
        await provider.start(args.listen)
        print(f"lobby provider: 127.0.0.1:{','.join(map(str, provider.ports()))} -> "
              f"{args.upstream_host}:{','.join(map(str, args.upstream))}", file=sys.stderr, flush=True)
        try:
            await asyncio.Event().wait()
        finally:
            await provider.close()

    try:
        asyncio.run(serve())
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    sys.exit(main())
