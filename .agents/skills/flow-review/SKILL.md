---
name: flow-review
description: Review how the Kuluu goal sessions are performing, from measured rows fixed, tokens, slot waits, and flags. Use when the user asks how the run is going, where tokens or time go, what is inefficient, or how the topology trial stands.
disable-model-invocation: true
---

# Review the session flow

Use only on explicit user invocation. The numbers come from scripts; do not estimate them.

## Collect

1. Run `python3 scripts/flow_report.py --update` to refresh this host, then print the FLOW lines.
2. Run `python3 scripts/flow_report.py --flags` and `python3 scripts/flow_report.py --since <7 days ago>`.
3. When a trial file exists, run `python3 scripts/flow_report.py --verdict`.
4. Run `python3 scripts/friction.py list`. It prints the friction notes that sessions recorded since the last review.

The report states the age of each host's data. Say so when a host is missing or stale; its tokens are then absent from the totals.

## Report

Lead with the answer to the user's question. Then give, in this order:

- Unsettled rows left, and rows settled per day. A settled row is matched, or different by decision.
  Settled rows include the rows that a bug Bead added with its fix. Do not report matched rows divided by recorded rows.
- Beads closed per day. When closures rise and settled rows fall, the work has moved to Beads that own no row.
- Weighted tokens per settled row and per closed Bead, and the share that workers used. Name the largest model, effort, and thread entry.
- Slot wait: the share of scripted trial time that clients spent waiting for capacity.
- Each flag, with its measured value and threshold, and the session or host it names.
- The trial day, each rule's value, and the running verdict.
- The friction notes, grouped by cause, with their count and stated cost.

## File the friction

1. Group the notes by cause. A cause that two or more notes share, or that costs over 30 minutes, needs a Bead.
2. Search for an existing Bead first: `bd list --label workflow`. Append the new notes to it with `--append-notes`.
3. Otherwise create a Bead with the label `workflow`. Put the notes, their costs, and the proposed fix in it.
4. Run `python3 scripts/friction.py reviewed`. The next list then starts after this review.

## Recommend

Propose at most one change. State the metric that would confirm it and the value to expect.
Change one thing at a time, so the next days of data can show its effect.
During a trial window, record the proposal on a Bead and apply it after the verdict.
The session rules are in `.agents/goals/trial.json`. A change to them is the user's decision.
