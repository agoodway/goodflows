---
format: goodflows-change/2
id: retry-change-approval-upload
size: small
door: two_way
capabilities: [qa-scenario-sets]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-67fc4b0b-7325-458f-876b-21f23c3b19e7"]
goals:
  - {id: G1, text: "An intent set upload to a server that refuses approval \"change\" still stores the set, and the CLI says the change approval was not recorded because the server does not support it"}
non_goals:
  - {id: N1, text: "Keeping a change approved when a build only adds a scenario that covers an existing requirement; that is planned as a goodflows_web change and a dependent CLI and skills change"}
  - {id: N2, text: "Retrying uploads after network errors or 5xx answers"}
anti_goals:
  - {id: A1, text: "An upload refused for a reason other than the approval field that the CLI reports as stored"}
decisions:
  - id: D1
    question: When a server answers 400 or 422 to an intent set upload carrying approval "change", should the CLI send it once more without the field and report server_unsupported?
    answer: Yes. Send the same upload once more without approval; when that succeeds, report change_approval recorded false with reason server_unsupported and exit 0; when it fails, its failure is the command's error
    by: user
    why: "Accepted recommendation: a server released before approval from a change refuses the unknown key, and failing the upload there blocks every build that talks to it"
    rejected: [fail the upload as main does today]
  - id: D2
    question: Which refusals start the retry?
    answer: Only HTTP 400 and 422 to an upload that carried approval. Every other status, and any refusal of the retry itself, is the command's error with no further attempt
    by: agent
    why: A GoodFlows Web server released before approval from a change validates the upload body with additionalProperties false and answers an unknown key with 422, and 400 covers a proxy or server that refuses the body outright; 401, 403, 404, 409 and 5xx say nothing about the field, and retrying them would hide real refusals
    rejected: [retry on any 4xx, retry on any non-2xx]
  - id: D3
    question: What does upload report when a server accepts an upload carrying approval but its answer has no change_approval?
    answer: change_approval stays null, as the durable spec says today
    by: agent
    why: Only the refusal is in scope (D1); a server that ignores the key is a separate case, and changing what it reports changes the event's contract for current callers
    rejected: [report recorded false with reason server_unsupported for a missing change_approval too]
left_to_builder:
  - The text hint for reason server_unsupported, as long as it says the server cannot record the change's approval and that the set still needs approval with goodflows cr scenarios approve
  - Updating the `goodflows agents` guide's paragraph on approval "change" to mention the retry and server_unsupported
  - Extending the verify-goodflows-cli skill's old-server stub so scenarios 1 and 3 can run, as long as the extension is a mode that is off by default, so the existing old-server recipes keep their empty list and log; in that mode the stub returns its draft change request only for the listing the CLI reads as draft (it lists with state=draft and again with state=open, and one change request in both fails the pick), its answer can change between steps of one run, and its log never records request headers or the set's content
  - Wording of errors a person reads, as long as each names the input or state at fault and what to do next
  - How each requirement is tested, as long as breaking the behavior of any Must scenario fails an automated test
---

## Why

CR #11 retried an upload that a server refused for its `approval` field, and that retry was verified against production; main replaced CR #11's design and dropped the retry. tbrewer asked to keep it.

## Context

The CLI sends the upload once, and the server's error answer becomes the command's error.

The upload is content-addressed: sending the same bytes again answers `200` with the stored version, so a second send cannot store a second copy.

The verify-goodflows-cli skill has an old-server stub, but it lists no change requests and answers every other route with 404. An upload picks its change request before it sends anything, so against that stub it fails before any upload.

## Approaches

- Retry once without the field on 400 or 422 (picked, D1 and D2); it costs one extra request, on older servers only.
- Ask the server's version first and leave the field out for older servers. The server exposes no such version, so this would need a server change.
