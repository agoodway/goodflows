---
format: goodflows-change/1
id: add-plugin-event-backfill
status: archived
size: small
door: two_way
capabilities: [amp-plugin]
depends_on: []
goals:
  - {id: G1, text: "An event on a watched change request that GoodFlows could not deliver while the webhook was down still wakes the shipping thread, at the next plugin load."}
non_goals:
  - {id: N1, text: "Having the GoodFlows server re-send missed events when a webhook is re-enabled; that would be a goodflows_web change."}
  - {id: N2, text: "Catching up between loads; a gap is filled at the next load, not when delivery resumes."}
  - {id: N3, text: "Backfilling events from before the thread's webhook was created."}
  - {id: N4, text: "Using the webhook's last_delivery to decide what was missed."}
  - {id: N5, text: "Live delivery skipping events a resync message already covered; deferred to a follow-up change."}
  - {id: N6, text: "Removing or stating in a requirement the 2000-run bound on a watch's appended ids; deferred to a follow-up change."}
  - {id: N7, text: "A verify-skill feature for the plugin's restore and backfill; deferred to the separate feature-map change."}
anti_goals:
  - {id: A1, text: "A missed event lost without a trace, including one the feed has already deleted."}
  - {id: A2, text: "The same GoodFlows event appended to a thread twice, by a backfill and a live delivery or by two loads."}
  - {id: A3, text: "A long gap flooding the thread with dozens of wake-ups about an old review."}
  - {id: A4, text: "The webhook URL appearing in a log line or a thread message."}
decisions:
  - id: U1
    question: Where does the backfill window start?
    answer: "Each watch keeps one number, and a load reads the change request's events after it. The number moves only as a backfill reads: past each event it handled (appended, skipped, or covered by a resync or retention message), and to a page's next_cursor, which the server guarantees never passes an event of that change request it did not return. Live deliveries do not move it. A watch without the number reads from the change request's oldest kept event, and events inserted before the thread's webhook was created are only passed over."
    by: user
    why: "Accepted recommendation (Q10, replacing the first answer, which started at last_delivery): last_delivery records the latest delivery attempt, not where delivery stopped, and GoodFlows drops an event after 24 hours of failed retries, so a window starting there loses events. A number moved only by what the backfill read cannot pass an event it has not handled."
    rejected: ["start after the webhook's last_delivery", "the server re-sending missed events itself"]
  - id: U2
    question: What does a missed event append?
    answer: "The same wake-up message a live delivery appends, with one line saying the event arrived late, at a plugin load, and may be stale. Only the webhook's current types count, and a verdict_changed whose verdict did not move appends nothing."
    by: user
    why: "Accepted recommendation: the agent should know the event may be stale, so it reads cr review before acting."
    rejected: []
  - id: U3
    question: What happens when a gap holds many events?
    answer: "Up to 20 events to append for one change request in one load, each gets its own message. Past 20, the plugin appends one message instead, giving the count and telling the agent to resync from cr review, cr tasks and cr verdict."
    by: user
    why: "Accepted recommendation: each message wakes the agent, and dozens of wake-ups about an old review waste its turns."
    rejected: ["one message per event however many", "always one summary message"]
  - id: U4
    question: What happens when the feed has deleted events in the window?
    answer: "When reading after the stored number is refused because events were deleted by retention, the plugin appends one message saying events on that change request were lost to retention and the agent should resync from cr review and cr verdict, then reads the change request's oldest kept events and handles them as the rest of the window. The number then moves past them, so the notice is not repeated."
    by: user
    why: "Accepted recommendation, revised with Q10: losing events silently is the failure this change exists to fix, and the latest_cursor the server names is the project's newest event id, so reading after it would skip the kept events."
    rejected: ["skip the backfill silently", "read after latest_cursor"]
  - id: U5
    question: What happens when a backfill fails partway?
    answer: "Messages already appended stay, the failure is logged without the URL, and the next load continues from the stored number; event ids already appended are skipped."
    by: user
    why: "Accepted recommendation, revised with Q10: the number never passes an event the backfill has not handled, and the existing dedupe prevents repeats."
    rejected: []
  - id: U6
    question: Which watches get a backfill?
    answer: "Only a watch that is not ended, on a change request that cr status does not report as merged or closed."
    by: user
    why: "Accepted recommendation: a deleted webhook means a person stopped the watch, and a merged change request has nothing left to ship."
    rejected: []
  - id: U7
    question: Does the backfill run before or after the webhook is registered again?
    answer: "After cr webhooks add succeeds for that change request, so every event reaches the thread by the live path, the backfill, or both, and the shared dedupe appends it once."
    by: user
    why: "Accepted recommendation: running it first leaves a window where an event reaches neither path."
    rejected: ["before registering again"]
  - id: U8
    question: How much does one load read?
    answer: "At most 1000 events after the stored number per change request per load; the next load reads on from there. Only events that still need appending count toward U3: a capped read with 20 or fewer of them appends each, one with none appends nothing, and the resync message says there were more only when it is sent for a capped read."
    by: user
    why: "Accepted recommendation (Q11, revising the answer revised with Q10): the cap bounds how long a load takes, and a busy change request whose events all arrived live must not get a false missed-events wake-up."
    rejected: ["read the whole window"]
  - id: D1
    question: Does the backfill share dedupe with live delivery?
    answer: "Yes: the same newest-1000 event ids per thread and the same in-flight claim, so a backfill and a live delivery of one event append it once. An event whose claim a live delivery holds is skipped by the backfill."
    by: agent
    why: "Two dedupe paths could disagree, which is how an event gets appended twice (A2). The live path either records the event or fails, and GoodFlows retries a failed delivery."
    rejected: ["a separate backfill path with its own record", "stop the backfill when a claim is held"]
  - id: D2
    question: What happens with a server or CLI that cannot backfill?
    answer: "When a watch has no stored number and the thread's webhook has no inserted_at, or the filtered events read returns another change request's event, the plugin logs that without the URL, skips the backfill, and the watch stays restored."
    by: agent
    why: "The backfill is a catch-up; it must never cost the watch itself."
    rejected: ["end the watch"]
  - id: D4
    question: How does the plugin learn that events were deleted by retention?
    answer: "From the exit 1 and the message `goodflows events` prints for a single read of deleted events, whose text the project-events spec fixes (`were deleted by retention`). No CLI field is added. The latest cursor it names is used only when the change request has no kept events, so the number moves past the loss."
    by: agent
    why: "Adding a field to the CLI's JSON error would be a public field and a one-way door for a two-way change; the message text is already pinned by a durable requirement."
    rejected: ["add latest_cursor to the JSON error event"]
  - id: D6
    question: What does calling the watch tool again do to the stored number?
    answer: "It keeps it. A new watch, or one whose record was dropped, starts without one."
    by: agent
    why: "Found by the builder check: the tool rewrote the watch record, so calling it again to change types would restart the window at the webhook's creation and repeat resync and retention messages (A2, A3)."
    rejected: ["reset the number on every call"]
  - id: D7
    question: When is the number written relative to a resync or retention message?
    answer: "After the message is appended. When writing it fails, the next load may send that message again."
    by: agent
    why: "Writing first and then failing to append would lose the message with no trace (A1), which is worse than a repeated message (A3)."
    rejected: ["write the number first"]
  - id: D8
    question: How do loads and reloads stay apart, and how long may a backfill take?
    answer: "Backfills start only after every recorded thread's Amp webhook is registered again. Each feed read that takes more than 60 seconds counts as a failed read (U5). When the plugin is disposed, its backfills stop before their next append, so a reload never has two loads appending for one thread."
    by: agent
    why: "Found by the builder check: a hung read would otherwise delay other threads' re-registration, and an old and a new plugin instance could both append the same window (A2)."
    rejected: ["no time limit", "register and backfill thread by thread"]
  - id: D9
    question: Which types does a backfill use?
    answer: "The types cr webhooks add returned for that change request in the same load. An empty list means every event type, as it does for the webhook."
    by: agent
    why: "Found by the builder check: the server treats [] as every type, so reading it as none would drop events a person registered for."
    rejected: ["the types recorded before the load"]
  - id: D10
    question: How does the resync message know whether events remain after the 1000?
    answer: "It does not read past the 1000th event to find out. A read that stopped at 1000 says more may follow, and the next load reads them. When exactly 1000 were left, the next load finds none."
    by: agent
    why: "Found while building: a full last page does not tell whether the server holds more, and reading a 1001st event would break the 1000-event cap (U8). The message says more may follow instead of claiming that more do."
    rejected: ["read one more event to check", "never say that more may follow"]
  - id: D11
    question: Do events passed over because they predate the webhook count toward the 1000-event cap?
    answer: "No. A load counts at most 1000 events per change request. Events inserted before the webhook's inserted_at are passed over and not counted, so a first load without a stored number can read more than 1000."
    by: agent
    why: "Found while building: left_to_builder already says passed-over events do not count toward the cap, but the requirement said at most 1000 with no exception, so a reader of the spec alone would expect a hard limit on the events read."
    rejected: ["count passed-over events toward the cap"]
  - id: D12
    question: What does a live delivery do when a backfill holds the claim of its event?
    answer: "It fails, so GoodFlows delivers the event again. If the backfill's append then fails, the retry still appends the event."
    by: agent
    why: "Found while building: the requirement said only that a backfill skips an event whose claim a live delivery holds. The other direction shows on the server as a failed delivery, and D1 relies on it, but no requirement stated it."
    rejected: ["answer the delivery as done while the backfill appends the event"]
  - id: D13
    question: How does a backfill know that every event of a 1000-event read was already appended?
    answer: "Each watch also keeps every id the thread appended for that change request above the stored number, as runs of consecutive ids, at most 2000 runs, keeping the oldest. When the number moves, it drops the ids at or below it. A backfill skips an event in those runs, among the thread's newest 1000, or whose append a live delivery has under way. A live delivery still checks only the thread's newest 1000. The backfill reads these after its feed reads, so an event delivered live meanwhile is not counted as missed. The number only moves forward."
    by: agent
    why: "Found while building: when every event of a busy change request arrived live in id order, the oldest ones dropped out of the thread's newest 1000, so a load counted them as missed and sent a false resync message, which U8 rules out. A first fix kept only the oldest 1000 ids per watch, which left the ids between those and the thread's newest 1000 uncovered after more than 2000 live events or a second busy period. Runs keep a change request's live events in a few entries, and one watch's runs never push out another's ids."
    rejected: ["raise the per-thread limit", "keep the newest 1000 ids per watch", "keep the oldest 1000 ids per watch"]
  - id: D14
    question: What does a watch without a number store when retention deletes events after a page its first backfill read?
    answer: "A number just below the first event that load counted. The read fails, and the next load's read after that number is refused as deleted by retention, so it appends the retention message once."
    by: agent
    why: "Found while building: without a stored number the next load reads from the oldest kept event again, is never refused, and the deleted events would be lost without a trace (A1)."
    rejected: ["keep no number and read from the oldest kept event again"]
  - id: D15
    question: How do a reload's backfills and the instance it replaced keep one event from being appended twice?
    answer: "Every plugin instance in a process shares the in-flight claims of one state file. A backfill that meets a claim another backfill holds, which only the instance a reload replaced can hold, stops for this load as a failed append, so the next load reads the event again if that append failed and skips it if it was recorded. A backfill's claim held longer than 60 seconds, the read limit, counts as released, and the next delivery or backfill of the event takes it over. If the old append settles after that, the event reaches the thread twice. A live delivery's claim held by the instance a reload replaced is treated the same way: a backfill that meets it stops for this load without moving the number past the event, a live retry fails, and after 60 seconds it counts as released. A live delivery whose append is under way in an instance that was not disposed counts as appended for the resync count; one a backfill or a disposed instance has under way does not."
    by: agent
    why: "Found while building: claims were kept per instance, so an append in flight in a disposed instance was appended again by the new instance's backfill at reload (A2). Skipping a claim the old backfill holds would lose the event when that append fails (A1). An append in a disposed instance that never settles would otherwise stop every later backfill of that change request at that event, and fail every live retry of it, for the life of the process. A disposed instance's live append that never settled was worse: the backfill skipped the event as live-held and moved the number past it, and every live retry failed until GoodFlows dropped it, so the event was lost with no message (A1). No one can tell whether a stuck append will still land, so after 60 seconds a rare duplicate (A2) is preferred to a permanent stall or a silent loss."
    rejected: ["keep claims per instance", "skip an event whose claim another backfill holds", "wait for the other backfill's append", "keep another backfill's claim until its append settles"]
  - id: U9
    question: Should a backfill take over a stuck claim after 60 seconds, at the cost of a rare duplicate append?
    answer: "Yes. A rare duplicate, when a replaced instance's stuck append lands after the takeover, is accepted over a watch that stalls until the process restarts (D15)."
    by: user
    why: "Accepted recommendation: no design was found that avoids both a lost or stalled event and the duplicate; this narrows anti-goal A2 for that case."
    rejected: ["keep another instance's claim until its append settles"]
left_to_builder:
  - "The order and paging of the feed reads (`--limit`, `--wait 0`), as long as a load reads at most 1000 events after the number per change request; events before the webhook's creation are passed over without counting toward the cap or any message."
  - "How covered events are kept from being read or appended again, as long as covering them never pushes out the appended event ids of the thread's other change requests."
  - "What a load logs about each backfill, as long as an operator can tell a quiet window from a skipped or failed backfill."
  - "Wording of the late line, the resync message and the retention notice, as long as each says the event was missed or lost and may be stale, and tells the agent which cr commands to read."
  - "Wording of log lines and errors, with the bar that each names the change request and thread at fault and never the URL."
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test, wherever the plugin's test host can reproduce it; steps that need a revoked key or a person on the dashboard are driven by hand."
---

## Why

On 2026-12-01 a person answered change request #4 on the dashboard after the project's API key was revoked and before the plugin reloaded with the new one. GoodFlows recorded the answer (events 1208 to 1211) but never delivered it, and the reload that re-enabled the webhook did not deliver it either. The thread that was shipping #4 never woke. Any gap in delivery (a revoked key, an orb that stayed down past the server's retries, a webhook the server disabled after failures) loses the events in it today.

## Context

The plugin in `.amp/plugins/goodflows.ts` restores each recorded watch when it loads (`restoreOne`): it reads `cr status`, lists the change request's webhooks with `cr webhooks list -n N`, finds the thread's own webhook by `url_sha256`, and runs `cr webhooks add` again with its current types. That webhook object carries `inserted_at` and `last_delivery`, which goodflows_web sets on every attempt, failed or not; a failed event is retried for 24 hours and then dropped. Live deliveries go through the webhook handler, which skips an event id among the newest 1000 the thread appended, holds an in-flight claim per thread and event, and appends nothing for a `verdict_changed` whose verdict did not move.

`goodflows events -n N --after X --json` reads one change request's events in pages of up to 200. The feed keeps 90 days; a single read whose cursor fell out of retention fails with exit 1 and a message naming `latest_cursor`, which is the project's newest event id.

On 2026-12-02 tbrewer chose to drive every acceptance scenario in the plugin test host: driving scenarios 1, 2 and 4 by hand needed revoking real API keys.

## Approaches

- **Read after the webhook's `last_delivery`.** Stores nothing, but loses events that failed before a later attempt.
- **Keep one number per watch that only the backfill moves (picked).** One stored integer, and the first load after upgrading pages the change request's kept events once.
- **The server re-sends missed events on re-enable.** Helps every consumer, but misses a webhook the server disabled and nobody re-enabled, and lives in goodflows_web.
