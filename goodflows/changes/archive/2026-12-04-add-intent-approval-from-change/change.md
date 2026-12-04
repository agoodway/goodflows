---
format: goodflows-change/1
id: add-intent-approval-from-change
status: archived
size: small
door: one_way
capabilities: [qa-scenario-sets, goodflows-changes]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-67fc4b0b-7325-458f-876b-21f23c3b19e7"]
goals:
  - {id: G1, text: "A person who approved a change in gf-change-write does not approve the same qa-scenarios.md again as the change request's intent set"}
  - {id: G2, text: "Agents ask a person for intent set approval only when the verdict lists scenario_set_approval"}
  - {id: G3, text: "A build that only adds a scenario covering an existing requirement does not send the change back to proposed"}
non_goals:
  - {id: N1, text: "The server side of the approval: matching the stored change version and recording the decision is goodflows_web's work"}
  - {id: N2, text: "Changing this repository's review policy; require_approved_intent is turned off in a change request of its own"}
anti_goals:
  - {id: A1, text: "An intent set recorded as approved from a change whose qa-scenarios.md differs from the uploaded bytes, or from a change nobody approved"}
  - {id: A2, text: "An upload that fails because the server is older than the CLI"}
decisions:
  - id: D1
    question: When does an intent set upload ask the server to approve the set from the change?
    answer: "When the set's change names a change in the checkout (active or archived) whose change.md status is approved or archived, and whose qa-scenarios.md has exactly the uploaded bytes. The upload body then carries \"approval\": \"change\""
    by: user
    why: "tbrewer's request (relayed by thread T-01a2405e-f262-74f6-8428-43f0035a4509): the person already approved qa-scenarios.md when they approved the change"
    rejected: [approve every intent set upload, a person approves every set as today]
  - id: D2
    question: How does the server find the approved change version to match?
    answer: "The CLI pushes the change with the same request change push sends, before the upload, so the server's newest approved or archived version holds the bytes being uploaded"
    by: user
    why: "tbrewer's request: make sure the approved change version is pushed before the upload; the server matches against stored change versions"
    rejected: []
  - id: D3
    question: What does the upload tell the user about the approval?
    answer: "The server's change_approval answer: recorded, or the reason it was not (no_approved_change_version, content_differs, approver_forbidden, digest_rejected, or any other reason, shown as the server sends it). When the CLI did not ask, it says why"
    by: user
    why: "tbrewer's request: report the server's answer to the user, approved from the change or why not; a reason the CLI does not know is shown and the upload goes on"
    rejected: []
  - id: D4
    question: What happens with a server that does not know the approval field?
    answer: "When it refuses the body with HTTP 400 or 422, the CLI sends the upload once more without the field. When it accepts but sends no change_approval, the upload succeeds. Both report that the server does not approve sets from a change"
    by: user
    why: "tbrewer's request: handle older servers that reject or ignore the field gracefully (A2)"
    rejected: [fail the upload]
  - id: D5
    question: Which command carries the approval, since cr open uploads no scenario set?
    answer: "goodflows cr scenarios upload, the command gf-change-build's ship step and gf-change-write's next steps use to upload the intent set; it pushes the change itself"
    by: agent
    why: "cr open only creates the change request; every intent set reaches the server through cr scenarios upload, so putting the push and the field there covers every path and an agent cannot forget the push"
    rejected: [a --approval flag the skills must pass, a separate change push step in the skills]
  - id: D9
    question: What does the scenario_set event call the approval answer, and what reasons does the CLI add?
    answer: "A change_approval object, null for a diff set or an intent set without a change, else requested, recorded, reason, change and change_version. The CLI's own reasons are change_not_found, change_not_approved, content_differs and server_unsupported; any other reason is the server's. A failed push adds change_push_error"
    by: agent
    why: "It mirrors the server's change_approval field, so an agent reads one shape whether the CLI or the server decided"
    rejected: [a top-level approved flag]
  - id: D6
    question: What happens when the change push fails, such as on a server without stored changes or a change whose stored version is already archived?
    answer: "The upload still sends the approval field and reports the push error next to the server's answer; the server decides from the versions it already stores"
    by: agent
    why: "The server compares the uploaded bytes with its stored approved versions, so asking is safe without a fresh push (A1 holds on the server), and an archived change whose stored version already matches is still approved"
    rejected: [fail the upload, upload without the approval field]
  - id: D7
    question: Which skills stop asking for intent set approval?
    answer: "gf-change-build, gf-change-land and gf-change-write: they ask for set approval only when the verdict lists a scenario_set_approval reason, and gf-change-write tells the person that approving the change covers the intent set when the uploaded set matches"
    by: user
    why: "tbrewer's request: on goodflows_web CRs #24 and #28 agents asked for set approval although that policy does not require it"
    rejected: []
  - id: D8
    question: May a build add a scenario to qa-scenarios.md?
    answer: "Yes, when it only adds a scenario covering an existing requirement and removes, demotes or rewords no existing scenario. The change stays approved, the edit is a by: agent decision whose why starts with \"Found while building:\", and the build re-pushes the change and uploads the new set with the approval from the change"
    by: user
    why: "tbrewer's request: on goodflows_web CR #11 one added covering scenario sent the change back to proposed for 3 h 23 m, then the new set needed approval for another hour; the build edit is part of the approved change"
    rejected: [every qa-scenarios.md edit goes back to the person]
left_to_builder:
  - "Wording of the upload's text output about the approval, as long as it says whether the set was approved from the change and, when not, why and that a person approves it with gf-change-land"
  - "Wording of errors, with the bar that each names the input or state at fault and what to do next"
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test"
  - "Wording of the skill edits, as long as each rule in D7 and D8 is stated where the skill acts on it"
---

## Why

A person approves `qa-scenarios.md` when they approve the change in gf-change-write, then has to approve the same scenarios again as the intent set on the server. That second approval was the longest wait on goodflows_web CR #2 (24 h 42 m), cost goodflows_web CR #11 a trip back to `proposed` and a second approval for one added scenario, and held CLI CRs #5 and #9 on `scenario_set_approval`. Agents also asked for it where the policy does not require it.

## Context

`goodflows cr scenarios upload` sends `{content, sections}` and never asks for approval; `goodflows cr scenarios approve` records a person's approval. `goodflows change push` stores a change directory as a version on the server with its status. goodflows_web is adding an optional `"approval": "change"` upload field: it looks for any stored version of the set's change with status approved or archived whose `qa-scenarios.md` is byte-identical, even when a newer proposed version exists, and records an approve decision with channel `change`, attributed to that version's pusher. The response gains `change_approval`: `{recorded: true}`, or `{recorded: false, reason}` with `digest_rejected`, `no_approved_change_version`, `content_differs` or `approver_forbidden`.

gf-change-write says intent set approval happens later in gf-change-land; gf-change-build sends every `qa-scenarios.md` edit back to the person.

## Approaches

The CLI could upload every intent set as approved, but then nothing ties the approval to what the person approved. A flag or a separate `change push` step in the skills would work but relies on each agent remembering it. The picked approach makes `cr scenarios upload` push the approved change and ask the server to approve from it, and lets the server decide by comparing bytes against the stored approved version, so the approval always traces to a stored change version.
