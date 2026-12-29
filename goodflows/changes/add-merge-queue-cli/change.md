---
format: goodflows-change/2
id: add-merge-queue-cli
size: small
door: one_way
capabilities: [merge-coordination]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-582c90f5-1710-4e77-85d9-a7b0cdccd634"]
goals:
  - {id: G1, text: "A caller can join, inspect, list and leave merge queues from the CLI."}
  - {id: G2, text: "A caller can wait for a turn and tell who has priority when a lease fails."}
non_goals:
  - {id: N1, text: "Implementing server scheduling or waking an agent through the plugin."}
anti_goals:
  - {id: A1, text: "The CLI silently rejoins a removed change request or bypasses another caller's turn."}
decisions:
  - id: D1
    question: How does a caller use the queue?
    answer: "Use goodflows cr queue join|leave|status|wait with -n N and queue list for the project. Support --json on all five. Use a merge_queue event with action and the server's data on success."
    by: agent
    why: "The verbs distinguish reading from changing membership. The event follows the lease commands' action convention."
    rejected: ["Overload cr wait, which already waits for verdicts"]
  - id: D2
    question: Which revision and queue does the CLI address?
    answer: "Join with the reported head and target_branch at change-requests/:number/merge-queue. Read and leave there. Read the project's FIFO queues at merge-queue."
    by: agent
    why: "A caller can manage a different branch's change request without checking it out. The server can refuse a concurrent edit."
    rejected: ["Join with the checkout's HEAD"]
  - id: D3
    question: What establishes a turn?
    answer: "Use the project event feed to wake the waiter, then check current queue status. Never rejoin automatically."
    by: user
    why: "Accepted recommendation: a delayed promotion notice can arrive after the turn has gone."
    rejected: ["Trust a ready event alone"]
  - id: D4
    question: How does wait terminate?
    answer: "Bind wait to entry_id. Exit 0 only for unexpired ready status. On exit 1 distinguish queue_absent, queue_removed, queue_replaced and queue_expired from runtime errors. Recheck after quiet polls and retention gaps too."
    by: agent
    why: "A script must not act on a different head or wait forever for a missed event."
    rejected: ["Follow a replacement onto its new target"]
  - id: D5
    question: What does promotion reserve?
    answer: "Only the promoted change request may claim the slot for five minutes from promotion. Show the server's claim_by. The caller still has to acquire a lease."
    by: user
    why: "Accepted recommendation: a bounded turn prevents bypass without letting an absent caller block the branch indefinitely."
    rejected: ["Allow a direct lease to jump the queue"]
  - id: D6
    question: How does acquire explain slot_taken?
    answer: "Keep the holder retry guidance. Without a holder, exit 1 and show next_change_request and position when supplied."
    by: user
    why: "Accepted recommendation: a reservation has no lease expiry for the caller to retry against."
    rejected: ["Treat a reservation as an active lease"]
  - id: D7
    question: How does a waiter avoid claiming a different turn after its last read?
    answer: "Forward optional --queue-entry ID on cr lease acquire as queue_entry, without falling back to unconditional acquire."
    by: agent
    why: Only the server can check the turn atomically with the lease grant.
    rejected: ["Read status once more"]
  - id: D8
    question: Which events make wait read status again, and what does join do without a reported head?
    answer: "Only a merge_queue_ready or merge_queue_removed event of the change request whose entry_id is the bound entry. The first long-poll starts at the oldest kept event. Join exits 1 and posts nothing when the change request has no reported head."
    by: agent
    why: "Found while building: events of an earlier entry of the same change request must not end or redirect the wait, and reading from the oldest kept event means a promotion just after the first status read is not missed. Join has no revision to send without a reported head."
    rejected: ["Read status after every event of the change request", "Start the feed at its newest event"]
  - id: D9
    question: When else does join refuse, and how often may wait poll a server that does not long-poll?
    answer: "Join also exits 1 and posts nothing when the change request has no target_branch. When an empty events page returns in under one second, wait pauses one second before the next poll."
    by: agent
    why: "Found while building: join has no queue to name without a target branch, and a server that answers an empty page at once would otherwise be polled in a tight loop."
    rejected: ["Join the project's default branch", "Poll again at once"]
  - id: D10
    question: Which change request do queue commands use without -n, how does wait treat its bound entry coming back at another revision, and what does queue_removed carry when the removal event has no reason?
    answer: "Without -n, join, leave, status and wait use the current branch's one draft or open change request. A status entry with the bound entry_id but a different head or target_branch ends the wait as queue_replaced. queue_removed includes the removal event's reason and leaves reason out when that event has none."
    by: user
    why: "The user accepted all three recommended clarifications: \"accept all three CLI clarifications\"."
    rejected: ["Require -n on every queue command", "Treat a changed revision under the same entry_id as queue_absent", "Report a missing reason as null or unknown"]
left_to_builder:
  - "Choose the text layout and error wording. Name the input or state at fault and what to do next."
  - "Choose how to test each requirement. Breaking any Must scenario must fail an automated test."
---

## Why

Several agents can finish changes for the same branch at once. Retrying a lease tells each agent when the holder might finish, but not whose turn comes next.

## Context

Today `cr lease acquire` reports a holder and `events` can follow one change request. The web, CLI and plugin changes can build independently against the same contract. Deploy web's `add-merge-queue` before shipping this change and `wake-merge-queue-agents` in one CLI and plugin release.

## Approaches

Retrying acquire requires no new commands but keeps callers racing for the slot. An explicit queue lets callers see their place and wait without attempting a merge. We chose the queue.
