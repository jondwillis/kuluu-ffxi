import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("deck", Path(__file__).with_name("deck.py"))
deck = importlib.util.module_from_spec(spec)
spec.loader.exec_module(deck)


class ShortcutGameIdTest(unittest.TestCase):
    def test_matches_the_app_id_steam_stored_for_the_deck_shortcut(self):
        # shortcuts.vdf on the Deck holds appid 3889738066 for "/home/deck/ffxi-client/kuluu" + "Kuluu".
        game_id = deck.shortcut_game_id("/home/deck/ffxi-client/kuluu")
        self.assertEqual(game_id >> 32, 3889738066)
        self.assertEqual(game_id & 0xFFFF_FFFF, 0x0200_0000)


if __name__ == "__main__":
    unittest.main()
