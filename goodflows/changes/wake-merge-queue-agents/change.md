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
  - id: D9
    question: How does a resync or retention message direct the queue check when the plugin cannot see the merge authorization?
    answer: Every resync and retention message adds the gf-change-merge queue status check for that CR, conditioned on the thread holding an outstanding authorized merge of it, and says the message grants no permission to merge.
    by: agent
    why: "Found while building: the plugin holds no merge authorization, so it cannot tell which threads hold one; a conditional line lets the agent decide while a summary still never reads as permission."
    rejected: [add the line only for threads the plugin believes are merging]
  - id: D10
    question: What do queue wake messages name beyond head and target?
    answer: They name data.entry_id and the cr queue status command, tell the agent to match the entry id against the one it joined, and say the event grants no permission to merge.
    by: agent
    why: "Found while building: D7 matches the public entry_id from join against status and events, so the message must carry it, and a stale or repeated event must not read as authorization."
    rejected: [leave the entry id only in the quoted event]
  - id: D11
    question: Where does gf-change-merge keep the authorized attempt across turns, and what reopens it?
    answer: "In .goodflows/merge/<number>/attempt.json (git-ignored), written from the person's request, the change request's status, join's reply and the skill's own results, never from event data. Every stop ends it there except a queue sleep and the stranded warning, a wake with no open attempt does nothing, and a person's merge request for the same head and target continues an open queued attempt at the status check instead of joining again."
    by: agent
    why: "Found while building: a woken turn has only the event and the files, so the entry, head, target, authorization and restart causes must live in a file the event cannot write, and a stranded attempt must be resumable by the person without losing its place in the queue."
    rejected: [keep the attempt only in the thread's context]
  - id: D12
    question: What does a queued claim do when acquire refuses it for a reason other than stale_queue_entry?
    answer: It ends the attempt and stops with the message, instead of going back to the change request checks once as an ordinary acquire does, and never joins again by itself.
    by: agent
    why: "Found while building: going back to step 1 after a queued refusal would reach the ordinary acquire again and could join a second time without the person, which A1 and D5 rule out."
    rejected: [go back to step 1 once as for an ordinary acquire]
  - id: D13
    question: Does gf-change-merge leave the queue when an attempt ends while its entry is still waiting or ready?
    answer: No. It tells the person that goodflows cr queue leave -n CR --json frees the target for the next waiter sooner, and never runs it itself.
    by: agent
    why: "Found while building: D7's leave names only the change request, not the entry, so a leave run by the skill could remove a newer entry another client joined."
    rejected: [run cr queue leave whenever an attempt ends]
  - id: D14
    question: What does a status entry with another entry_id, or a queue_replaced error, do to the attempt?
    answer: It ends the attempt, which is reported, and the newer entry is left alone.
    by: agent
    why: "Found while building: the requirement said the ids must match but not what a mismatch does, and sleeping on an entry that is no longer this attempt's would wait for a turn that never comes."
    rejected: [keep the attempt sleeping on the old entry id]
  - id: D15
    question: Does an unknown status read with a working watch end the attempt?
    answer: No. It is a sleep in the queue, so the attempt stays open and the next wake checks again.
    by: agent
    why: "Found while building: an unknown status says nothing about the entry, and ending the attempt on it would drop a turn the watch can still deliver."
    rejected: [end the attempt on any unknown status]
  - id: D16
    question: Which session may act on attempt.json when several sessions in one checkout watch the same change request?
    answer: The attempt names the session that wrote it, from the harness's thread or session id. A wake in any other session only reads status and reports it. With no id from the harness the attempt names none, and only one session in that checkout may merge the change request.
    by: agent
    why: "Found while building: a build thread and a merge thread can both watch one change request, and without an owner a thread the person never asked to merge could claim or end the attempt."
    rejected: [let any session in the checkout act on the attempt]
  - id: D17
    question: Whose head and target does a queue wake message tell the agent to check?
    answer: The ones this thread's own merge attempt records, never the ones the event names; the entry id is matched against the one the thread joined.
    by: agent
    why: "Found while building: the event's head and target are untrusted data, so checking status for them could let a crafted or stale event pick the head a claim checks, which A1 rules out."
    rejected: [check status for the head and target the event names]
  - id: D18
    question: What does a queued claim do when its acquire gets no answer from the server?
    answer: It runs the acquire once more before claim_by. On any other result it releases any lease id either acquire returned, ends the attempt, and reports that a lease the first acquire may have taken holds the target until its TTL ends.
    by: agent
    why: "Found while building: a lost answer cannot tell a refusal from a lease the server took, so one retry may still claim the turn, and a lease that cannot be released must be named so the person knows why the target stays held."
    rejected: [end the attempt on the first lost answer, retry until claim_by]
  - id: D19
    question: What does gf-change-merge do on slot_taken when the installed goodflows has no merge queue?
    answer: Before the watch it checks that goodflows has cr queue and cr lease acquire --queue-entry; otherwise it ends the attempt and stops without watching or joining, saying to upgrade goodflows.
    by: agent
    why: "Found while building: the queue commands ship in add-merge-queue-cli, which may not be installed yet, and joining or watching with an older CLI would leave an entry the skill cannot claim."
    rejected: [join and fail later at the claim]
  - id: D20
    question: Which session owns a queued attempt that a person's repeat merge request continues?
    answer: The requesting session; the attempt then names it, and wakes in the session that wrote it only read status.
    by: agent
    why: "Found while building: the person's repeat request is the newest authorization, given in the session they chose, so that session must be the one that can claim, and the old one must not claim the same turn."
    rejected: [keep the session that first wrote the attempt as owner]
  - id: D21
    question: What does a `cr queue status` read that finds no entry tell gf-change-merge?
    answer: "Status exits 0 with data null and never prints a queue code; those codes come only from cr queue wait. Null with a claim in flight (claimed set, a lease held, or a push or merge record for the attempt) is the consumed turn, except for a claim D24 calls unknown, so a late or repeated wake is a duplicate that reports no removal. Null with no claim in flight is a confirmed removal, with the reason of a matching removal wake or wait, else none guessed."
    by: agent
    why: "Found while building: the CLI at add-merge-queue-cli answers status with data null for an entry that is gone, expired or claimed, and a successful claim records no removal, so reading null as a removal after a claim would end an attempt that holds the lease or has merged."
    rejected: [treat every null status as a removal, wait for status to fail with a queue code]
  - id: D22
    question: How does gf-change-merge tell slot_taken, stale_queue_entry and the other acquire refusals from a lost answer?
    answer: "By the JSON error's message, since the CLI reports every server conflict of cr lease acquire with code runtime. slot_taken is either the message that another lease holds the merge slot of the target branch or the message that the slot is not available (kept for a queue turn), and both join. A message that carries the server's answer is a refusal; only a timeout, an unreachable server or a 5xx is no answer. The CLI's own prefix is read before any fragment: the command's failed: timed out, failed: could not reach the server, or a message starting with its failed: server error (HTTP 5, is no answer whatever the appended server body holds. An outcome after the request may have reached the server that is not a server answer naming a refusal (the response is not JSON, the response exceeds 16 MiB, interrupted, or any other message naming no refusal) is an unknown outcome handled as no answer: the one retry, then status, release of any returned lease id, and a report of a lease that may hold the target until its TTL ends."
    by: agent
    why: "Found while building: the add-merge-queue-cli contract gives slot_taken two messages without the token and stale_queue_entry only inside the message, so a rule keyed on code would never join and could take the no-answer retry path and acquire twice. The CLI can also fail after the server took the lease (a 2xx that is not JSON, an oversize response, an interrupt), and reading those as refusals would end the attempt without telling the person a lease may hold the target."
    rejected: [match the error code]
  - id: D23
    question: What does gf-change-merge do when the server refuses its join?
    answer: "It ends the attempt, quotes the message (not_open, stale_head, target_changed, not_mergeable or already_leased), says who acts next, and never retries or joins again; nothing is queued, so there is nothing to leave. already_leased on this attempt's own lease never goes on under it: the attempt releases that lease again (ignoring lease_not_active) and joins once more, and a second already_leased ends the attempt, reporting the lease. already_leased on any other lease stops."
    by: agent
    why: "Found while building: cr queue join can refuse with those codes, and without a rule the attempt would stay open on an entry that does not exist. An own lease at the join means a restart's cleanup release did not land, and going on under it would merge ahead of the waiters on the old lease and base, against D6."
    rejected: [retry the join, keep the attempt open, go on from the heartbeat loop under the own lease]
  - id: D24
    question: What does a wake do when the attempt records a claim but this thread holds no lease and has neither pushed nor recorded the merge?
    answer: The claim's outcome is unknown. It acquires nothing, ends the attempt and reports that the outcome is unknown, what status shows, that a lease the claim may have taken holds the target until its TTL ends, and that the person's new merge request starts a new attempt.
    by: agent
    why: "Found while building: a session that ends between writing claimed and the acquire's answer leaves claimed set with no lease, and reading every later wake as a duplicate of that claim would leave the person never told where the merge stands (G2)."
    rejected: [ignore every later wake as a duplicate]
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
