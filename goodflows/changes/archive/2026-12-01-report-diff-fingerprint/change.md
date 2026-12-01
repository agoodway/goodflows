---
format: goodflows-change/1
id: report-diff-fingerprint
status: archived
size: small
door: two_way
capabilities: [change-requests, change-request-review]
depends_on: []
goals:
  - {id: G1, text: "Every git facts report carries a fingerprint of the branch's diff that a laptop and CI compute the same way for one head, so goodflows_web can carry review answers to a head whose diff did not change"}
  - {id: G2, text: "cr review says which answers were carried, from which head and when they were first given"}
non_goals:
  - {id: N1, text: "Deciding which answers carry; goodflows_web owns that (carry-review-answers-on-identical-diff)"}
  - {id: N2, text: "Reading /api/v1/openapi to detect whether a server accepts the field"}
anti_goals:
  - {id: A1, text: "A user's git config or worktree attributes changing the fingerprint of a head"}
  - {id: A2, text: "A command failing because the fingerprint cannot be computed or the server does not know the field yet"}
decisions:
  - id: D1
    question: How is the fingerprint computed?
    answer: "git diff --binary <merge base> <head> | git patch-id --verbatim, with attributes read from the head (--attr-source, core.attributesFile=/dev/null), core.quotePath=true, diff.suppressBlankEmpty=false, --no-color, --no-ext-diff, --no-textconv, --no-renames, --diff-algorithm=myers, --indent-heuristic, --unified=3, --inter-hunk-context=0, a/ and b/ prefixes, --no-relative, --submodule=short and --ignore-submodules=none, sent as diff.patch_id."
    by: user
    why: "The command is D1 of goodflows_web's carry-review-answers-on-identical-diff. patch-id hashes the diff --git lines and binary blob ids, so prefixes, path quoting and binary detection are pinned as well as the options D1 names. tbrewer approved renames off on CR #6: a rename hashes as a delete plus an add, the same on every machine."
    rejected: [rename detection with a pinned -M and rename limit]
  - id: D2
    question: What does the CLI do when the fingerprint cannot be computed?
    answer: "It reports the git facts without diff.patch_id and prints one warning on stderr, naming git 2.41 or later and that no review answers carry to or from the head. A diff without patch text leaves the field out with no warning."
    by: user
    why: "tbrewer answered CR #6 question 1, Print a warning on stderr: silently dropping the fingerprint left users on older git with no idea why answers never carry. stderr keeps --json stdout one JSON event per line."
    rejected: [leave it out silently, fail the command]
  - id: D3
    question: How does the CLI work with a server that does not accept diff.patch_id yet?
    answer: "It sends the field first. When the server answers 422 with \"has an unknown field\" on diff, it sends the same report once more without the field; any other failure stays as it is."
    by: agent
    why: "One extra request per report until the server ships is cheaper than reading the OpenAPI document on every report, and the match is the exact error today's server renders for an unknown key, so no other 422 is retried."
    rejected: [read /api/v1/openapi first, wait to send the field until every server accepts it]
  - id: D4
    question: How does cr review show a carried answer?
    answer: "The answered line adds ; carried from head `<12-char head>`, first answered <answered_at> from the answer's carried_from."
    by: agent
    why: "goodflows_web's D5 asks that a carried answer not read as given at the new head; the short head and the original time are what a reviewer needs to judge it."
    rejected: [show push_key_id or answer_id]
left_to_builder:
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test."
---

## Why

goodflows_web's carry-review-answers-on-identical-diff carries review answers to a new head when its diff fingerprint equals the previous head's, but only clients compute the fingerprint. This change makes the CLI send it in every git facts report and show carried answers in cr review.

## Context

The CLI already reports git-facts/1 from cr open, cr claims and cr push, and cr review prints `- answered: <answer>` for an item answered at the head. goodflows_web accepts the optional diff.patch_id once that change is deployed; until then it refuses unknown keys with 422.
