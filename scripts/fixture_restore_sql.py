"""Build an UPDATE-only character restore from a complete SQL dump row."""

import re


_NUMBER = re.compile(r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?\Z")
_COLUMNS = re.compile(r"`[A-Za-z_][A-Za-z0-9_]*`(?:\s*,\s*`[A-Za-z_][A-Za-z0-9_]*`)*\Z")
_ESCAPES = {"0": b"\0", "b": b"\b", "n": b"\n", "r": b"\r", "t": b"\t",
            "Z": b"\x1a", "'": b"'", '"': b'"', "\\": b"\\"}


def _string_literal(value):
    """CONVERT turns bytes that are not UTF-8 into NULL, so those stay a binary literal."""
    hexadecimal = "X'" + value.hex() + "'"
    try:
        value.decode("utf-8")
    except UnicodeDecodeError:
        return hexadecimal
    return f"CONVERT({hexadecimal} USING utf8mb4)"


def _values(source, encoding):
    result = []
    position = 0
    while position < len(source):
        while position < len(source) and source[position].isspace():
            position += 1
        if position == len(source):
            raise ValueError("Missing dump literal")
        if source[position] == "'":
            position += 1
            value = bytearray()
            while position < len(source):
                char = source[position]
                position += 1
                if char == "'":
                    if position < len(source) and source[position] == "'":
                        value.extend(b"'")
                        position += 1
                    else:
                        break
                elif char == "\\":
                    if position >= len(source) or source[position] not in _ESCAPES:
                        raise ValueError("Unsupported dump string escape")
                    value.extend(_ESCAPES[source[position]])
                    position += 1
                else:
                    value.extend(char.encode(encoding))
            else:
                raise ValueError("Unterminated dump string")
            result.append(_string_literal(bytes(value)))
            while position < len(source) and source[position].isspace():
                position += 1
            if position < len(source) and source[position] != ",":
                raise ValueError("Unexpected text after dump string")
        else:
            end = source.find(",", position)
            end = len(source) if end < 0 else end
            token = source[position:end].strip()
            if not (_NUMBER.fullmatch(token) or token.upper() == "NULL"
                    or re.fullmatch(r"0[xX][0-9a-fA-F]+|[xX]'(?:[0-9a-fA-F]{2})*'", token)):
                raise ValueError("Expected a literal dump value")
            result.append(token)
            position = end
        if position < len(source):
            position += 1
            if position == len(source):
                raise ValueError("Trailing dump separator")
    return result


def character_update_from_dump(dump, *, char_id, account_id):
    """Restore one existing character without activating INSERT or DELETE triggers.

    Only column-listed, single-row mysqldump INSERT records are supported. Pass the dump as `bytes`
    to keep bytes that are not UTF-8; a `str` dump is encoded as UTF-8.
    Hexadecimal UTF-8 expressions preserve strings across session quoting modes and character sets.
    Callers own offline checks, transactional row locks, trigger audits and exact readback.
    Missing rows are never recreated. The caller must detect them during readback.
    """
    if any(type(value) is not int or not 0 < value <= 0xffffffff for value in (char_id, account_id)):
        raise ValueError("Expected positive character and account identifiers")
    # Latin-1 maps each byte to one character. `str.splitlines` would also break at bytes such as 0x85.
    encoding, lines = (("latin-1", dump.decode("latin-1").split("\n")) if isinstance(dump, bytes)
                       else ("utf-8", dump.splitlines()))
    inserts = [line.strip(" \t\r") for line in lines if re.match(r"\s*INSERT\b", line, re.I)]
    if len(inserts) != 1:
        raise ValueError("Expected exactly one complete INSERT row")
    row = re.fullmatch(r"INSERT INTO `chars` \((.+)\) VALUES \((.+)\);", inserts[0])
    if row is None or not _COLUMNS.fullmatch(row[1]):
        raise ValueError("Expected a complete chars INSERT row")
    names = re.findall(r"`([^`]+)`", row[1])
    values = _values(row[2], encoding)
    if len(names) != len(set(names)) or len(names) != len(values):
        raise ValueError("Duplicate columns or mismatched value count")
    fields = dict(zip(names, values))
    for name, expected in (("charid", char_id), ("accid", account_id)):
        literal = fields.get(name, "")
        if not re.fullmatch(r"[0-9]+", literal) or int(literal) != expected:
            raise ValueError("Dump character or account does not match the owned scope")
    assignments = [f"`{name}`={value}" for name, value in fields.items() if name not in {"charid", "accid"}]
    if not assignments:
        raise ValueError("No character fields to restore")
    return ("UPDATE `chars` SET " + ",".join(assignments)
            + f" WHERE `charid`={char_id} AND `accid`={account_id};")
