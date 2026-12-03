import unittest

import handoff_audit as audit

GOOD = {'id': 'b1', 'status': 'open', 'design': 'Owner: X', 'acceptance_criteria': 'ok',
        'description': 'see docs/x.json', 'parent': 'e1'}


def row(bead, status='different', reason='needs-fix'):
    return {'status': status, 'reason_class': reason, 'bead': bead}


class HandoffAudit(unittest.TestCase):
    def run_audit(self, rows, beads):
        return audit.audit(rows, {bead['id']: bead for bead in beads})

    def test_pass(self):
        report = self.run_audit([row('b1')], [GOOD])
        self.assertEqual((report['rows_pass'], report['rows_fail']), (1, 0))

    def test_settled_and_other_rows_ignored(self):
        report = self.run_audit([row('b1', 'matched'), row(None, 'different', 'intentional')], [])
        self.assertEqual(report['rows_checked'], 0)

    def test_missing_and_unknown_bead(self):
        report = self.run_audit([row(None), row('zz')], [])
        self.assertEqual(report['fail_by_reason'], {'no-bead': 1, 'unknown-bead': 1})

    def test_closed_is_retrial(self):
        report = self.run_audit([row('b1', 'missing')], [dict(GOOD, status='closed')])
        self.assertEqual((report['closed_retrial_rows'], report['rows_fail']), (1, 0))

    def test_missing_fields(self):
        bead = {'id': 'b1', 'status': 'open', 'description': 'nothing'}
        report = self.run_audit([row('b1'), row('b1')], [bead])
        self.assertEqual(report['failing_beads']['b1']['rows'], 2)
        self.assertEqual(set(report['failing_beads']['b1']['problems']),
                         {'design', 'acceptance', 'evidence-locator', 'parent-or-dependency'})

    def test_acceptance_heading_in_description(self):
        bead = dict(GOOD, acceptance_criteria='', description='docs/a.json\n## Acceptance\n- x')
        self.assertEqual(audit.missing_fields(bead), [])


if __name__ == '__main__':
    unittest.main()
