---
format: goodflows-change/1
id: add-stale-key-hint
status: archived
size: small
door: two_way
capabilities: [change-requests]
depends_on: []
goals:
  - {id: G1, text: "An agent whose shell holds a rotated API key learns from the 401 itself that ~/.env has a newer key and how to load it"}
non_goals:
  - {id: N1, text: "Hints for goodflows run report uploads, run history and the remote cache, which use their own clients, and for object store responses, which never see the key"}
anti_goals:
  - {id: A1, text: "Either key, or any part of one, in the output"}
decisions:
  - id: D1
    question: What does the CLI compare after a 401?
    answer: The key the command sent against the value ~/.env assigns the token_env variable
    by: user
    why: Stated in tbrewer's request, relayed by the parent thread; Amp writes the rotated key to ~/.env while running processes keep the old one
    rejected: []
  - id: D2
    question: What does the hint tell the agent to do?
    answer: Run amp orb restart-processes, or source ~/.env in the current shell, then try again
    by: user
    why: Stated in tbrewer's request; the six stale-key incidents were each fixed one of these two ways
    rejected: []
  - id: D3
    question: Where does the hint appear?
    answer: In the error event's existing hint field with --json, and on a Hint line after the error in text output; the error message itself stays as it is
    by: agent
    why: Config errors already report a hint this way, so readers of the error event need nothing new, and programs matching the message keep working
    rejected: [append the hint to message]
  - id: D5
    question: How is ~/.env read?
    answer: "Parsed, never run: the last NAME= or export NAME= line counts; single quotes (with '\\'' escapes), double quotes and bare words lose their quoting, a bare word ends at whitespace, and a value with $ or a backtick outside single quotes counts as no assignment. Only a regular file of at most 1 MiB that is valid UTF-8 is read"
    by: agent
    why: Accepted from the review check. Amp writes NAME='value' lines; a value the CLI cannot read exactly must not produce a false hint, and an odd file must not hang or fail the command
    rejected: [source the file in a shell]
  - id: D4
    question: When is there no hint?
    answer: For any status but 401, when ~/.env assigns the variable the same key or nothing, and when HOME is unset or empty or the file cannot be read under D5; none of these change the message, the exit code or the error event's code
    by: agent
    why: The hint is advice; reading ~/.env must never be a new way for a command to fail
    rejected: []
left_to_builder:
  - "The hint's wording, as long as it names the variable, says ~/.env holds a different key, and names both amp orb restart-processes and source ~/.env"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test"
---

## Why

Rotating the shared GOODFLOWS_API_KEY while driving scenarios left other orbs' shells sending the old key. At least 6 incidents of 401s followed between 12-01 and 12-02; one left CLI change request #5 failing for about 23 hours. Each was fixed by `amp orb restart-processes` or by sourcing `~/.env`, but only once a person noticed. The link to the rotation is inferred from timestamps, not confirmed.

## Context

The change request API client (`cr`, `policy`, `features`, `events` and `change push|list|show|pull|versions|delete`) fails a 401 with `<command> failed: unauthorized (HTTP 401)` and the server's body. Amp writes project and personal secrets to `~/.env` as `NAME='value'` lines; processes started before a change keep the value they loaded.

## Approaches

1. Compare with `~/.env` after a 401 (picked): local, no extra request, and it names the exact cause seen in every incident.
2. Ask the server whether the key is revoked: needs a new route and still cannot tell where the new key is.
3. Re-read `~/.env` and retry with the new key: hides the stale shell, so later commands and child processes keep failing.
