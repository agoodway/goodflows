---
format: goodflows-change/2
id: wake-merge-queue-agents
size: project
door: one_way
capabilities: [amp-plugin, change-skills, change-merge]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-582c90f5-1710-4e77-85d9-a7b0cdccd634"]
goals:
  - {id: G1, text: "Let the agent that has permission to merge sleep until its turn and finish without another prompt"}
  - {id: G2, text: "Tell the person where the change stands and when they need to act"}
non_goals:
  - {id: N1, text: "Implement the queue server or queue commands, or change local merges"}
anti_goals:
  - {id: A1, text: "A wake merges an unauthorized head or target, or restarts a merge that stopped for a person"}
decisions:
  - id: D1
    question: When does the agent join?
    answer: Try the existing lease first. On slot_taken, set up the watch before joining automatically, check status immediately, report position and sleep without a heartbeat while waiting. Keep local mode out of the queue.
    by: user
    why: "Accepted recommendation: Keep the free slot fast and catch promotion even during join."
    rejected: [retry at lease expiry]
  - id: D2
    question: Which messages reach the merge skill?
    answer: Add merge_queue_ready and merge_queue_removed to the default review watch. Give each its own wake instructions on delivery and backfill. Both build and land route them to gf-change-merge.
    by: user
    why: "Accepted recommendation: A review prompt cannot tell the agent when to claim a turn or why it lost one."
    rejected: [replace the review watch]
  - id: D3
    question: What if the watch cannot wake the agent?
    answer: Use the CLI wait command instead. Warn explicitly when neither works.
    by: user
    why: "Accepted recommendation: The person needs to know if no agent will claim the turn."
    rejected: [sleep unwatched]
  - id: D4
    question: What lets the agent claim a turn?
    answer: Recheck current queue and CR status, authorized head and target and all existing acquire conditions including kept resolutions. Acquire within five minutes of promotion. Ignore duplicate and stale notifications.
    by: user
    why: "Accepted recommendation: A late message cannot grant permission or extend the deadline."
    rejected: [trust the event alone]
  - id: D5
    question: What ends automatic waiting?
    answer: Report a removal's reason and require an explicit request to rejoin. Release any active lease before stopping for a person and never silently resume that stop.
    by: user
    why: "Accepted recommendation: The person controls whether a stopped merge continues."
    rejected: [automatically rejoin after removal]
  - id: D6
    question: What happens on an automatic restart of an active merge?
    answer: After cleanup rejoin at the back on the same authorization only for the same head and target. Report the new position and carry the three-restart limit across turns.
    by: user
    why: "Accepted recommendation: Other waiters keep their place and a failing merge cannot restart forever."
    rejected: [retry ahead of waiters]
  - id: D7
    question: Which queue contract do the skills consume?
    answer: "Use goodflows cr queue join|leave|status|wait -n CR --json and goodflows cr queue list --json. Wait exits 0 for ready, 1 for removal or error. Match the public entry_id from join against status and events, even when a CR rejoins at the same head. Ready adds claim_by and removal adds reason."
    by: agent
    why: The retained entry ID lets the agent condition acquisition with --queue-entry even if another client rejoins between status and acquire.
    rejected: [parse human output]
  - id: D8
    question: What if the plugin summarizes or loses missed events?
    answer: Preserve review resync instructions and also check current queue status through gf-change-merge for an outstanding authorized merge on that CR.
    by: agent
    why: A summary can replace the only notification that a turn is ready.
    rejected: [assume a later notification will arrive]
left_to_builder:
  - Provide isolated verification support for scripted queue replies, deadlines and simulated Amp delivery and reload, recording commands, thread messages, queue state and disposable Git refs without real credentials.
  - How to retain the authorized attempt and restart count across turns without treating event data as authorization.
  - Wording of messages and errors. Each error must name the input or state at fault and what to do next.
  - How to test each requirement. Breaking any Must scenario must fail an automated test.
---

## Why

When another merge holds the target, the agent can exhaust its retries before the slot opens. The person who already asked for the merge has to come back and ask again.

## Context

Today gf-change-merge retries at the holder's expiry. Amp watches review activity and catches up on reload. CR #4, add-change-request-webhooks, has merged. This change, add-merge-queue-cli and the web change add-merge-queue can build independently in parallel. Deploy the web change first, then ship the two CLI changes in one release.

## Approaches

Keeping a CLI wait running everywhere would tie the merge to a live process. We chose Amp delivery for sleeping threads and CLI wait for sessions without a working watch. Both paths return to the same lease checks.
