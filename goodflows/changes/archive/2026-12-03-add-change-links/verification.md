---
format: goodflows-verification/1
change: add-change-links
base: 38ce918ee10b87dc8f1c46b032446f03bdf7a3d6
deltas:
  "goodflows-changes": e66b5d11335da07e133b1074889d03bd9d1448eb9a626c4a07cebce495d0d78b
  "stored-changes": 6e6db8f762e27318a183e13389753a23837327c129e83017dec437582cc56128
files:
  "skills/gf-change-write/SKILL.md": 292a45ea76854cbeccd5d29111b0aa5aad6578d1f3892b8c2846c903d561d54d
  "src/agents_guide.md": c41038b445ad30ff2b01bcddf2f92eb13521a85c67452226537f4fffa807f954
  "src/change_requests/changes.rs": c14b5bb29d23838934d70000b5b137779547ad5d0bc8da2f2fb01c9994f35899
  "src/change_requests/markdown.rs": 14cd071b816fea9af6e1fc46652fbe3a39e275d1178fca8e99f5f8fc9255958e
  "src/change_requests/stored.rs": 7c2d61685aba86f2f60cf030447db9ea22356957882e7bcd46aae5ad817919e4
  "src/output/change_requests.rs": 4831d615bb6ff075da2d86f9e662717242bcdefb6c3c7f4f0afcd0d52109c0a3
  "src/reporting/run_contract.rs": 54609f5ac0409c0559824d6c786f62fed4bcd2d97c1e468116cf5f4b2dc7e042
  "tests/schema.rs": 3a07aae4fb0dfef654d469f09b1352283bd17fc1c0739c1820235d3eead529f0
  "tests/stored_changes.rs": 1fb1369d1ff3cc7fb1ddeb0491c0e664f3021f3b06fa6f71c09600554b334f7b
open: []
---

# Verification: add-change-links

Base 38ce918. The full check gate (fmt, clippy, test, doc) passed locally with `goodflows run --no-history` before this file was written.

## What each verifier checked

- **Spec to code (spec-1, spec-2).** Every requirement in the goodflows-changes and stored-changes deltas maps to code and tests. Round 1 found that a duplicate key inside `links` failed in the YAML parse with serde's text, which echoed the key, so a token URL could reach the output. Round 2 confirmed the fix in fix-1: errors at or under `links` keep only the path and position. It probed 23 inputs through validate and push, on active and archived changes, in text and `--json`.
- **Code to spec (drift-1 to drift-3).** Every behavior in the diff is stated by a requirement or left to the builder. Round 1 asked for the spec to say which YAML parser decides that a ticket is a number (D15). Round 2 found that the spec allowed a space in a ticket while the code refused it (D16). Round 3 confirmed both spec edits and checked that no `by: user` decision changed.
- **Bars (bars-1 to bars-4).** Checked the decisions, goals, non-goals, anti-goals and left_to_builder items against the code. It probed malformed links in scratch checkouts and confirmed that no output echoes a value written inside `links` (A2). Rounds 2 and 3 found that an oversized unquoted integer ticket got a generic error, and that a nested oversized integer got the "quote it" advice. Fix-2 and fix-3 corrected both. Round 4 found one case left: an oversized integer used as a mapping key inside a ticket still gets the "quote it" wording. The error and exit code are right and nothing is echoed. Fix-4 reworded that message (see below).
- **QA (qa-1).** Ran the Must scenarios through verify-goodflows-cli against a real goodflows_web (b8151a8). Scenarios 1 to 7 passed. The run folder is `.verify/goodflows-cli/20261202T211357Z-f9a61bb/`. Scenarios 8 and 9 were run by hand later (see below).
- **Production-risk review (review-1, review-2).** The second opinion came from a generic subagent, because no reviewer from another vendor was available. Round 1 found two problems. The skill told an agent on an older CLI both to keep existing links and to fix every validate error. The guide and the skill said a ticket may contain a space. Fix-1 fixed both. Round 2 reviewed the fix for correctness and security, read serde_yaml_ng to see which of its messages can carry input text, and found nothing.

## Fixes

- **fix-1:** YAML errors under `links` no longer echo keys. Bool and null tickets are refused with advice to quote them. The skill's advice for older CLIs and the ticket wording were corrected. D15 was added.
- **fix-2:** the spec now says a ticket cannot contain a space (D16). An oversized integer ticket is reported as a number to quote.
- **fix-3:** that advice now applies only when the ticket itself is the integer.

## After the review

A person answered the review. They approved the scenario set, will run QA scenarios 8 and 9 by hand, asked for the oversized-ticket wording to be fixed now, and accepted that goodflows 0.12.0 and older refuse links. Fix-4 reworded the error in `src/change_requests/markdown.rs` to `links.tickets[N] holds a number too large to read at line L column C; a ticket is a quoted string, such as "291"`, which is true both when the ticket is the integer and when the integer is a mapping key inside the ticket. It added the mapping-key case to `malformed_links_are_errors_at_the_entry_at_fault`. Verify-bars-5 found no rows: it probed top-level, mapping-key and nested oversized tickets and threads in text and `--json`, confirmed that nothing is echoed (A2), and showed by mutation that the test fails on the old wording and without the ticket-only guard. The full check gate passed again after fix-4.

## QA scenarios 8, 9 and 10

tbrewer ran Must scenarios 8 and 9 by hand at b4c7c98 and reported that both passed. That report is recorded as their evidence in run 56e630b7 (`.verify/goodflows-cli/20261203T000932Z-b4c7c98/hand-run-report.md`). The same run carries the results of scenarios 1 to 7 from the verify-goodflows-cli run at b4c7c98. No agent capture exists for 8 and 9; the person's report is the evidence.

Scenario 10 (Should) was not run. tbrewer accepted that on change request #9 and answered every other review item there, so nothing is left open.
