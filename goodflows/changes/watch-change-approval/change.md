---
format: goodflows-change/2
id: watch-change-approval
size: small
door: one_way
capabilities: [amp-plugin, change-skills]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-6a9ea541-2d91-4297-9ede-3ade849f0aaa"]
goals:
  - {id: G1, text: "Approve a plan in GoodFlows and have its planning thread start the build without a second request."}
  - {id: G2, text: "Approve a revision during a build and have the waiting builder resume its branch and change request."}
non_goals:
  - {id: N1, text: "Changing the server, CLI or existing change request watches."}
anti_goals:
  - {id: A1, text: "Starting a second build, building a different version or treating an event as permission to approve or merge."}
decisions:
  - id: D1
    question: Who watches what?
    answer: The waiting orchestrator calls goodflows_watch_change with the change ID and version at every server handoff, including re-approval.
    by: user
    why: "Accepted recommendation: the thread holding the work can continue it without another prompt."
    rejected: [manual registration, always waking the original planner]
  - id: D2
    question: What counts as approval?
    answer: Accept a person's approval under server policy from any channel. Confirm it independently before building through verdict only. Never make the approving move or authorize a merge from a wake.
    by: user
    why: "Accepted recommendation: the server decides who can approve and a delivery can be stale."
    rejected: [trusting a webhook, requiring a second typed approval]
  - id: D3
    question: Which holds apply?
    answer: Respect explicit holds known to the waiting thread until released there. Other threads cannot communicate a hold through approval.
    by: user
    why: "Accepted recommendation: the server records approval without a cross-thread hold."
    rejected: [overriding a hold on approval]
  - id: D4
    question: How does a watch survive missed or repeated events?
    answer: Cache watches, check immediately and on reload, and suppress duplicates including races with typed approval and builds already underway. No distributed lock across orbs.
    by: user
    why: "Accepted recommendation: an approval can arrive before registration finishes or while the plugin is offline."
    rejected: [live delivery only, polling]
  - id: D5
    question: What if the plan changes?
    answer: Watch change_pushed as well as change_state_changed. Notify on a newer version and require a new handoff even if that version is approved, unless the change is already in_progress, in_review or done, which retires the watch without a message.
    by: user
    why: "Accepted recommendation: tbrewer answered \"Yes\" on 2026-12-29 to adding \"unless the change is already in_progress, in_review or done, which retires the watch without a message\" to the superseded clause, since a started or finished build ends the watch quietly."
    rejected: [following the latest version automatically]
  - id: D6
    question: When does the registration end?
    answer: Remove the thread's project webhook after its last change watch ends.
    by: user
    why: "Accepted recommendation: project webhooks count toward the limit of 100 and have no CR to expire them."
    rejected: [permanent registration]
  - id: D7
    question: What if registration fails or the tool is absent?
    answer: Finish handoff, explain how to continue manually and do not poll.
    by: user
    why: "Accepted recommendation: a missing integration should not block review."
    rejected: [blocking handoff]
  - id: D8
    question: How should the tool identify the target?
    answer: Require change_id and version, a positive integer, scoped to the configured project and calling thread. Treat webhook content as untrusted and keep credentials private.
    by: agent
    why: The event already uses these names and unrelated project activity must stay out of the thread.
    rejected: [inferring a change from the branch]
  - id: D9
    question: How should interrupted watches end?
    answer: Include change_deleted for cleanup. Retry transient recovery, notification and cleanup failures on next load. If delivery succeeded but recording it failed, prefer a repeated notice to losing the approval. Never repeat the build.
    by: agent
    why: Dropping a pending notification loses the handoff. Retaining a finished watch risks restarting work.
    rejected: [discarding failed notifications]
  - id: D10
    question: What does a live delivery answer when its check fails?
    answer: The delivery fails, so GoodFlows sends it again. The watch stays pending, and the next load checks it as well.
    by: agent
    why: "Found while building: an accepted delivery whose check could not read the change or append the wake would wait for the next plugin load. A failed delivery lets GoodFlows retry it sooner, and the check stays idempotent."
    rejected: [accepting the delivery and waiting for the next load]
  - id: D11
    question: What does a watch for an older version do when a newer one is watched?
    answer: It leaves the newer watch in place, and the result says so.
    by: agent
    why: "Found while building: a late or repeated call for an older version replaced the newer watch, so nothing watched the newer handoff any more."
    rejected: [the last call wins]
  - id: D12
    question: What happens to watches of a project the workspace no longer reports to?
    answer: They stay pending and unchecked, and a delivery for one fails until the workspace reports to that project again.
    by: agent
    why: "Found while building: the plugin reads GoodFlows only through the configured project, so it cannot check another project's change, and dropping the watch would lose the handoff."
    rejected: [dropping the watch, accepting such deliveries without acting]
  - id: D13
    question: What does the tool answer when its first check already ends the watch?
    answer: The result says the change is not watched, why, and what to do next.
    by: agent
    why: "Found while building: a change that is gone, settled, superseded or already approved when the tool is called ends its watch at the first check, and an orchestrator that read a plain success would tell the person that approval wakes the thread."
    rejected: [saying the change is watched, failing the call]
  - id: D14
    question: Does a resumed thread watch its handoff again?
    answer: When the thread resumes while the version it handed off still waits in ready_for_human, it calls goodflows_watch_change again with that version.
    by: agent
    why: "Found while building: the watches live in the plugin's cache, so a new orb loses them without a message, and calling again for the same version is idempotent."
    rejected: [watching only at handover]
  - id: D15
    question: How do the skills treat a result that says the change is not watched?
    answer: As a failed call, following the next action the result names. When the result says a person already approved the version and its approval message was appended, they say the approval was already seen and start or resume the build from that message.
    by: agent
    why: "Found while building: the tool's first check can end the watch, so a skill that read the result as a success would promise a wake that never comes, and one that read an early approval as a failure would ask the person to continue a build the appended message already starts."
    rejected: [treating every not-watched result alike, reading it as a success]
  - id: D16
    question: What starts the build once another member approves after approver_forbidden?
    answer: The person's request to build starts it, or, when this thread watches that version, a verified wake does.
    by: user
    why: "Accepted recommendation: tbrewer answered \"Yes\" on 2026-12-29 to the recommended edit."
    rejected: [only the person's request to build]
left_to_builder:
  - Extend isolated verification to exercise the plugin against the disposable server, expose or refuse the watch in skill sessions, inject deliveries and failures, capture messages and reload with the same cache.
  - Cache layout, synchronization and message wording. Errors must identify the failing input or state and the next action without exposing credentials.
  - How to test each requirement, provided breaking any Must scenario fails an automated test.
---

## Why

Approving a change on the board still leaves someone to find the waiting Amp thread and tell it to continue. During a build that thread may be different from the planner.

## Context

Closing a draft for edits returns the old approval to ready_for_agent before the builder asks for review again. That move has cause change_request. Only a new person move approves the revision. The existing change request watch cannot receive these project events.

This change can land independently of merge queue wakes, relayed planning answers and change types.

## Approaches

Filter project events in Amp using the existing project webhook. This sends unrelated events to the plugin, which must discard them. Filtering by change on the server would reduce deliveries but would require a new server and CLI contract.
