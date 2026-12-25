import datetime
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import review_triage as triage


class ClassifyTests(unittest.TestCase):
    def test_protocol_change_gets_a_deep_review(self):
        depth, reasons, _ = triage.classify([("ffxi-proto/src/login.rs", 10)], False)
        self.assertEqual(depth, "deep")
        self.assertIn("ffxi-proto/src/login.rs", reasons[0])

    def test_tests_on_a_high_risk_path_are_not_deep(self):
        depth, _, _ = triage.classify([("kuluu-session/src/session/tests.rs", 200)], False)
        self.assertEqual(depth, "quick")

    def test_large_rust_change_gets_a_deep_review(self):
        depth, _, _ = triage.classify([("kuluu-render/src/hud/mod.rs", triage.DEEP_RUST_LINES + 1)], False)
        self.assertEqual(depth, "deep")

    def test_added_unsafe_gets_a_deep_review(self):
        depth, _, _ = triage.classify([("kuluu/src/main.rs", 4)], True)
        self.assertEqual(depth, "deep")

    def test_records_only_get_no_review(self):
        files = [(".agents/skills/retail-observe/references/x.md", 90), ("Cargo.lock", 40)]
        self.assertEqual(triage.classify(files, False)[0], "none")

    def test_ordinary_rust_change_gets_a_quick_review(self):
        self.assertEqual(triage.classify([("kuluu-render/src/hud/trade.rs", 60)], False)[0], "quick")

    def test_bead_trailer_wins_over_a_bead_in_the_text(self):
        self.assertEqual(triage.bead_of("Fix kuluu-next-aaaa\n\nBead: kuluu-next-bbbb.2\n"), "kuluu-next-bbbb.2")
        self.assertEqual(triage.bead_of("Fix kuluu-next-aaaa.1 drift"), "kuluu-next-aaaa.1")


class DocSplitTests(unittest.TestCase):
    HEAD = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -10,3 +10,4 @@\n"

    def test_code_added_between_a_doc_and_its_item_is_listed(self):
        diff = self.HEAD + " /// Old doc.\n+fn new() {}\n fn old() {}\n"
        self.assertEqual(triage.doc_splits(diff), ["a.rs:11 code added after a doc comment: fn new() {}"])

    def test_code_removed_under_a_kept_doc_is_listed(self):
        diff = self.HEAD + " /// Old doc.\n-fn old() {}\n fn next() {}\n"
        self.assertEqual(triage.doc_splits(diff), ["a.rs:11 code removed after a doc comment: fn old() {}"])

    def test_more_doc_lines_an_attribute_or_an_edited_signature_are_not_listed(self):
        for body in (" /// Doc.\n+/// More doc.\n fn x() {}\n", " /// Doc.\n+#[inline]\n fn x() {}\n",
                     " /// Doc.\n-fn x(a: u8) {}\n+fn x(a: u16) {}\n", " //! Module doc.\n+use y;\n"):
            self.assertEqual(triage.doc_splits(self.HEAD + body), [], body)


class BudgetTests(unittest.TestCase):
    def units(self):
        return [{"depth": "quick", "rust_lines": 10}, {"depth": "deep", "rust_lines": 5},
                {"depth": "quick", "rust_lines": 90}, {"depth": "none", "rust_lines": 0}]

    def test_deep_units_take_the_budget_first(self):
        found = self.units()
        triage.budget(found, triage.COST["deep"] + triage.COST["quick"], 500)
        self.assertEqual([u["depth"] for u in found], ["deferred", "deep", "quick", "none"])

    def test_week_cap_limits_a_day_with_room(self):
        found = self.units()
        triage.budget(found, 75, 0)
        self.assertEqual([u["depth"] for u in found], ["deferred", "deferred", "deferred", "none"])

    def test_ledger_spend_counts_today_and_the_last_week(self):
        now = datetime.datetime(2026, 12, 12, 20, tzinfo=datetime.timezone.utc)
        rows = [(now, 2.0), (now - datetime.timedelta(days=2), 5.0), (now - datetime.timedelta(days=9), 50.0)]
        text = "".join(json.dumps({"time": t.isoformat(), "cost_usd": c}) + "\n" for t, c in rows)
        self.assertEqual(triage.spent(text, now), (2.0, 7.0))

    def test_last_head_is_the_newest_row_with_a_head(self):
        text = '{"time":"2026-12-12T20:00:00+00:00","cost_usd":0,"head":"aaa"}\n' \
               '{"time":"2026-12-12T21:00:00+00:00","cost_usd":0.45,"unit":"x"}\n'
        self.assertEqual(triage.review_ledger.last_head(text), "aaa")

    def test_ledger_rows_are_checked_before_a_push(self):
        self.assertEqual(triage.review_ledger.validate('{"time": "2026-12-12T21:00:00+00:00", "cost_usd": 1}'),
                         '{"time":"2026-12-12T21:00:00+00:00","cost_usd":1}')
        with self.assertRaises(KeyError):
            triage.review_ledger.validate('{"cost_usd": 1}')
        with self.assertRaises(ValueError):
            triage.review_ledger.validate('{"time": "2026-12-12T21:00:00", "cost_usd": 1}')

    def test_only_quick_and_deep_rows_count_as_reviewed(self):
        text = '{"time":"2026-12-12T20:00:00+00:00","cost_usd":3.5,"unit":"a","depth":"deep"}\n' \
               '{"time":"2026-12-12T20:00:00+00:00","cost_usd":0.45,"unit":"b","depth":"quick"}\n' \
               '{"time":"2026-12-12T20:00:00+00:00","cost_usd":0,"unit":"c","depth":"deferred"}\n' \
               '{"time":"2026-12-12T20:00:00+00:00","cost_usd":0,"unit":"run","depth":"none"}\n'
        self.assertEqual(triage.reviewed(text), {"a", "b"})

    def test_a_commit_reviewed_under_an_older_key_counts_as_reviewed(self):
        unit = {"key": "impl-w3", "names": [["bead-a", "impl-w3", "s1"], ["impl-w3", "s2"]]}
        self.assertFalse(triage.is_reviewed(unit, {"bead-a"}))
        self.assertTrue(triage.is_reviewed(unit, {"bead-a", "s2"}))
        self.assertTrue(triage.is_reviewed(unit, {"impl-w3"}))

    def test_reviewed_rows_add_their_commits(self):
        text = '{"time":"2026-12-12T20:00:00+00:00","cost_usd":3.5,"unit":"a","depth":"deep","commits":["s1"]}\n'
        self.assertEqual(triage.reviewed(text), {"a", "s1"})

    def test_a_ledger_time_without_an_offset_counts_as_utc(self):
        now = datetime.datetime(2026, 12, 12, 20, tzinfo=datetime.timezone.utc)
        self.assertEqual(triage.spent('{"time":"2026-12-12T19:00:00","cost_usd":3}\n', now), (3.0, 3.0))

    def test_the_budget_day_is_the_pacific_day(self):
        # 03:00 UTC on Dec 13 is 19:00 on Dec 12 in Pacific time.
        now = datetime.datetime(2026, 12, 13, 3, tzinfo=datetime.timezone.utc)
        text = '{"time":"2026-12-12T18:00:00+00:00","cost_usd":4}\n{"time":"2026-12-12T07:00:00+00:00","cost_usd":9}\n'
        self.assertEqual(triage.spent(text, now), (4.0, 13.0))

    def test_each_run_gets_a_share_of_the_day_left(self):
        pacific = triage.BUDGET_ZONE
        morning = datetime.datetime(2026, 12, 17, 9, 43, tzinfo=pacific)
        afternoon = datetime.datetime(2026, 12, 17, 14, 43, tzinfo=pacific)
        evening = datetime.datetime(2026, 12, 17, 20, 43, tzinfo=pacific)
        self.assertEqual([triage.runs_left(t) for t in (morning, afternoon, evening)], [3, 2, 1])
        found = [{"depth": "deep", "rust_lines": 900} for _ in range(10)]
        left = triage.budget(found, 75, 500, 3)
        self.assertEqual(sum(u["depth"] == "deep" for u in found), 7)
        self.assertAlmostEqual(left, 25 - 7 * triage.COST["deep"])


if __name__ == "__main__":
    unittest.main()
