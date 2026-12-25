import importlib.util
import io
import tarfile
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("deck", Path(__file__).with_name("deck.py"))
deck = importlib.util.module_from_spec(spec)
spec.loader.exec_module(deck)

pad_spec = importlib.util.spec_from_file_location("virtual_pad", Path(__file__).with_name("deck") / "virtual_pad.py")
virtual_pad = importlib.util.module_from_spec(pad_spec)
pad_spec.loader.exec_module(virtual_pad)


class ShortcutGameIdTest(unittest.TestCase):
    def test_matches_the_app_id_steam_stored_for_the_deck_shortcut(self):
        # shortcuts.vdf on the Deck holds appid 3889738066 for "/home/deck/ffxi-client/kuluu" + "Kuluu".
        game_id = deck.shortcut_game_id("/home/deck/ffxi-client/kuluu")
        self.assertEqual(game_id >> 32, 3889738066)
        self.assertEqual(game_id & 0xFFFF_FFFF, 0x0200_0000)


class SettingsTest(unittest.TestCase):
    def test_environment_overrides_the_config_file(self):
        with tempfile.TemporaryDirectory() as work:
            config = Path(work) / "deck.json"
            config.write_text('{"host": "someone@somewhere", "dir": "/srv/kuluu"}')
            self.assertEqual(deck.settings({}, config), ("someone@somewhere", "/srv/kuluu"))
            self.assertEqual(deck.settings({"KULUU_DECK_HOST": "other"}, config), ("other", "/srv/kuluu"))

    def test_no_destination_stops_the_command(self):
        with self.assertRaises(SystemExit):
            deck.settings({}, Path("/nonexistent/deck.json"))


class ExtractBinaryTest(unittest.TestCase):
    def test_takes_only_the_kuluu_member(self):
        with tempfile.TemporaryDirectory() as work:
            archive = Path(work) / "release.tar.gz"
            with tarfile.open(archive, "w:gz") as bundle:
                for name, data in (("kuluu", b"binary"), ("../escape", b"other")):
                    info = tarfile.TarInfo(name)
                    info.size = len(data)
                    bundle.addfile(info, io.BytesIO(data))
            out = Path(work) / "out"
            out.mkdir()
            self.assertEqual(deck.extract_binary(archive, out).read_bytes(), b"binary")
            self.assertFalse((Path(work) / "escape").exists())


class FakePad:
    def __init__(self):
        self.events = []

    def write(self, *event):
        self.events.append(event)

    def syn(self):
        pass


class VirtualPadTest(unittest.TestCase):
    def test_each_token_presses_and_releases(self):
        pad = FakePad()
        virtual_pad.play(pad, virtual_pad.parse(["a", "up", "wait:2"]), sleep=lambda _: None, say=lambda _: None)
        self.assertEqual(pad.events, [(1, 0x130, 1), (1, 0x130, 0), (3, 17, -1), (3, 17, 0)])

    def test_hold_sets_the_press_length(self):
        self.assertEqual(virtual_pad.parse(["hold:down:1.5"]), [("abs", 17, 1, 1.5)])

    def test_unknown_token_is_refused_before_any_press(self):
        with self.assertRaises(ValueError):
            virtual_pad.parse(["a", "north"])


if __name__ == "__main__":
    unittest.main()
