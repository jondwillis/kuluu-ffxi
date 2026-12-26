"""Check SQL restore boundaries without a running database."""

from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

from fixture_restore_sql import character_update_from_dump


def restore(values="6,1003,'Readability',-1.25,0x00FF,NULL", columns="`charid`, `accid`, `charname`, `pos_x`, `missions`, `last_logout`"):
    source = f"INSERT INTO `chars` ({columns}) VALUES ({values});"
    return character_update_from_dump(source, char_id=6, account_id=1003)


class CharacterRestore(unittest.TestCase):
    def test_update_preserves_literals_and_cannot_move_ownership(self):
        sql = restore()
        self.assertEqual(sql, "UPDATE `chars` SET `charname`=CONVERT(X'526561646162696c697479' USING utf8mb4),`pos_x`=-1.25,"
                         "`missions`=0x00FF,`last_logout`=NULL WHERE `charid`=6 AND `accid`=1003;")

    def test_strings_are_preserved_as_bytes(self):
        values = "6,1003,'a, b; it\\'s\\n\\0\\Z\\\\',-1e-3,X'',NULL"
        sql = restore(values)
        expected = b"a, b; it's\n\0\x1a\\".hex()
        self.assertIn("`charname`=CONVERT(X'" + expected + "' USING utf8mb4)", sql)
        self.assertIn("`pos_x`=-1e-3", sql)
        self.assertNotIn("INSERT", sql)
        self.assertNotIn("DELETE", sql)
        self.assertNotIn("REPLACE", sql)

    def test_doubled_quotes_unicode_and_empty_strings(self):
        self.assertIn("X'" + "Éowyn's".encode().hex() + "'", restore("6,1003,'Éowyn''s',0,0x00,NULL"))
        self.assertIn("`charname`=CONVERT(X'' USING utf8mb4)", restore("6,1003,'',0,0x00,NULL"))

    def test_dump_preamble_is_not_executed(self):
        dump = "SET AUTOCOMMIT=0;\nINSERT INTO `chars` (`charid`,`accid`,`charname`) VALUES (6,1003,'owned');\nCOMMIT;"
        sql = character_update_from_dump(dump, char_id=6, account_id=1003)
        self.assertTrue(sql.startswith("UPDATE `chars` SET"))
        self.assertEqual(sql.count(";"), 1)

    def test_mismatched_or_ambiguous_rows_are_rejected(self):
        for values in ["7,1003,'other',0,0x00,NULL", "6,1004,'other',0,0x00,NULL",
                       "0x06,1003,'hex identity',0,0x00,NULL", "6,1003,'bad\\q',0,0x00,NULL",
                       "6,1003,'unterminated,0,0x00,NULL", "6,1003,NOW(),0,0x00,NULL",
                       "6,1003,'name',0,0x00,NULL); DELETE FROM chars; --", "6,1003,'name',0,0x00,NULL,"]:
            with self.subTest(values=values), self.assertRaises(ValueError):
                restore(values)
        with self.assertRaises(ValueError):
            restore("6,1003,6", "`charid`,`accid`,`charid`")
        with self.assertRaises(ValueError):
            restore("6,1003", "`charid`,`accid`")

    def test_extra_rows_and_unsupported_tables_are_rejected(self):
        for dump in ["", "INSERT INTO `other` (`charid`,`accid`,`x`) VALUES (6,1003,1);",
                     "INSERT INTO `chars` (`charid`,`accid`,`x`) VALUES (6,1003,1),(7,1003,2);",
                     "INSERT INTO `chars` (`charid`,`accid`,`x`) VALUES (6,1003,1);\n"
                     "INSERT INTO `chars` (`charid`,`accid`,`x`) VALUES (7,1003,1);"]:
            with self.subTest(dump=dump), self.assertRaises(ValueError):
                character_update_from_dump(dump, char_id=6, account_id=1003)

    def test_invalid_requested_identifiers_are_rejected(self):
        for value in [0, -1, True, "6", 2**32]:
            with self.subTest(value=value), self.assertRaises(ValueError):
                character_update_from_dump("", char_id=value, account_id=1003)

    def test_gen_restore_writes_the_exact_bytes_of_a_non_utf8_row(self):
        blob = b"\xff\x00'\\\x85\x0b\n\r\x1a\""
        escapes = {0: b"\\0", 10: b"\\n", 13: b"\\r", 26: b"\\Z", 34: b'\\"', 39: b"\\'", 92: b"\\\\"}
        literal = b"".join(escapes.get(byte, bytes([byte])) for byte in blob)
        row = (b"INSERT INTO `chars` (`charid`, `accid`, `charname`, `missions`) VALUES (6,1003,'Ow\xc3\xa9n','"
               + literal + b"');\n")
        script = Path(__file__).with_name("trial-staging") / "gen_restore.py"
        with tempfile.TemporaryDirectory() as directory:
            before = Path(directory) / "before.sql"
            before.write_bytes(b"-- TABLE chars\n" + row)
            out = subprocess.run([sys.executable, str(script), str(before), "6", "1003"], capture_output=True, check=True).stdout
        update = next(line for line in out.decode("ascii").splitlines() if line.startswith("UPDATE `chars`"))
        self.assertEqual(bytes.fromhex(re.search(r"`missions`=X'([0-9a-f]*)'", update)[1]), blob)
        self.assertIn("`charname`=CONVERT(X'" + "Ow\u00e9n".encode().hex() + "' USING utf8mb4)", update)
        self.assertNotIn(b"DELETE FROM `chars`", out)


if __name__ == "__main__":
    unittest.main()
