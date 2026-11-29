import unittest

import hub_push


# Built at run time so this file does not itself trip the scan in hub_push.py.
PW, KEY = "pass" + "word", "PRIVATE " + "KEY"


def flagged(line):
    return any(p.search(line) for p in hub_push.SECRET_LINES) and not hub_push.PLACEHOLDER.search(line)


class ScanPatternTest(unittest.TestCase):
    def test_credentials_are_flagged(self):
        for line in [
            f"+{PW}=hunter22x",
            f'+  "{PW}": "abcdefgh"',
            f"+export BEADS_DOLT_{PW.upper()}=abcdef123",
            "+key sk-ant-oat01-" + "a" * 40,
            f"+-----BEGIN OPENSSH {KEY}-----",
        ]:
            self.assertTrue(flagged(line), line)

    def test_code_and_placeholders_pass(self):
        for line in [
            '+token = token.replace("\\\\", "/")',
            "+    pub token: String,",
            "+credentials.write_text(json.dumps({'password': 'synthetic-secret'}))",
            '+BEADS_DOLT_PASSWORD=$(awk -F= "/password=/" creds)',
            "+password = <password>",
        ]:
            self.assertFalse(flagged(line), line)

    def test_game_and_build_paths_are_blocked(self):
        for path in ["build/game-installs/x/ROM/0/0.DAT", "reference/xi-on-anything/generated/a.c",
                     "target-perf/debug/kuluu", ".beads/embeddeddolt/x", "local-login.json"]:
            self.assertTrue(hub_push.BLOCKED_PATHS.search(path), path)
        for path in ["scripts/goal", "docs/parity-scorecard.json", "kuluu-render/src/hud/mod.rs"]:
            self.assertFalse(hub_push.BLOCKED_PATHS.search(path), path)



class PushOutcomeTest(unittest.TestCase):
    def test_a_lost_race_is_retried(self):
        self.assertTrue(hub_push.hub_moved(" ! [rejected]        HEAD -> kuluu-main (fetch first)"))
        self.assertTrue(hub_push.hub_moved(" ! [rejected]        HEAD -> kuluu-main (non-fast-forward)"))

    def test_a_server_policy_refusal_stops(self):
        stderr = ("remote: error: GH007: Your push would publish a private email address.\n"
                  " ! [remote rejected]   HEAD -> kuluu-main (push declined due to email privacy restrictions)")
        self.assertFalse(hub_push.hub_moved(stderr))
        self.assertFalse(hub_push.hub_moved("fatal: Could not read from remote repository."))


if __name__ == "__main__":
    unittest.main()
