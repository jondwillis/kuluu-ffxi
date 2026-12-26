# Source comments

A comment should remain useful when the tracker is unavailable.
Use model judgment to decide whether each comment helps its reader.

- Explain non-obvious contracts, rationale, ownership, timing, cleanup, algorithms, errors, and safety obligations.
- Remove comments that only repeat obvious names or narrate completed work.
- Avoid routine task-ID suffixes on module, type, field, and function documentation.
- Allow supplemental issue references for concrete limitations, workarounds, actionable TODOs, or valuable bug rationale.
- Explain the current reason locally. An issue reference supplies further context; it does not replace the explanation.
- Give temporary workarounds a meaningful removal condition when one is known.
- Preserve licenses, safety arguments, build provenance, and unresolved verification caveats.
- Document API use and behavior where callers need it. Rustdoc can require several sentences, examples, and error sections.
- Prefer stable symbols or immutable permalinks over mutable line numbers.
- Cite only files tracked in Git. Most of `artifacts/` is ignored; put durable observations in `docs/` and trial paths in Beads.
  `scripts/check-source-shape.py` ratchets comment lines that cite `artifacts/`, `build/` or a `kuluu-next-` id.
- Keep durable observable specifications in repository documentation. Keep work status and investigation history in Beads.
- Treat issue closure as a review opportunity, not an automatic reason to delete a comment.
- Apply this policy to new and edited comments. Improve existing comments when their code is touched.

## Evidence classes

Name the class when a comment says "retail", "LSB" or a private server. Do not use the word "retail" as a bare authority.

- Reference observation: the pinned executable showed it. Cite the tracked `docs/` record.
- Identified binary: a named build (for example `retail-2026-09`) and a symbol or RVA.
- Server contract: a wire rule a custom LSB server enforces. It holds for packet encoding, not for client behaviour.
- Unverified lead: anything else, including private-server observations, video, and community sources. State the open question.

Do not upgrade a claim by rewording it. An unverified "retail does X" becomes an unverified lead until a tracked observation exists.

## Model review

Review only comments and documentation you authored or changed during this turn.
A dirty file can contain another session's work. Establish ownership from your actual edits, not Git status alone.
Check the surrounding code when evaluating accuracy, redundancy, and useful context.
Preserve useful explanations before removing issue references.
Do not infer reference fidelity from a task ID or from passing native tests.
Keep uncertain behavior explicitly uncertain until the relevant evidence resolves it.

Use no banned-word lists, comment quotas, automatic stripping, or categorical WHY-only rules.
Choose whether to keep, improve, or remove each comment from its meaning and context.
Perform this review before committing or declaring source changes complete.
Routine review needs no separate user-facing report. Report material uncertainty or a blocker when it affects the task.

The [hook adapters](comment-review-hooks.md) schedule this review automatically. They do not issue quality verdicts.
The [research snapshot](../artifacts/comment-policy-20261101/sources.json) records the supporting sources and their limitations.
