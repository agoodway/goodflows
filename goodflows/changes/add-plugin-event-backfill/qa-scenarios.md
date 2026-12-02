---
format: qa-scenarios/2
source: intent
change: "add-plugin-event-backfill"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "An answer made while delivery was down wakes the thread at the next load"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "A missed event wakes the thread as a delivery would, marked late"
        implied: true
  - id: 2
    name: "Reloading again appends nothing new"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "A missed event wakes the thread as a delivery would, marked late"
        implied: true
  - id: 3
    name: "The window starts at the webhook's creation, then follows what the backfill handled"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "A load backfills the events a watched change request missed"
        implied: true
  - id: 4
    name: "Ended watches and merged change requests are not backfilled"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "A load backfills the events a watched change request missed"
        implied: true
  - id: 5
    name: "A long gap appends one resync message, once"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "A long gap appends one resync message"
        implied: true
  - id: 6
    name: "Events lost to retention are reported once"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "Events deleted by retention are reported once"
        implied: true
  - id: 7
    name: "Failures and older servers leave the watch restored"
    priority: should
    covers:
      - capability: "amp-plugin"
        requirement: "A load backfills the events a watched change request missed"
        implied: true
---

# QA: add-plugin-event-backfill

Run these in an Amp Orb thread with the goodflows plugin loaded, against a GoodFlows server with webhooks and the events change_request filter, or against the fake server in tests/amp-plugin.test.mjs where a step needs a state the real server cannot be forced into. Change request 42 is open and watched by the thread with the default types.

## Scenarios

### 1. An answer made while delivery was down wakes the thread at the next load (Must)

1. Revoke the `sk_` key that registered the webhook for change request 42, so deliveries stop.
2. Answer an item on change request 42 on the dashboard, and wait a minute.
   - Expect: the thread gets no message for it.
3. Set a new `sk_` key in the project's secrets and reload plugins.
   - Expect: the thread gets exactly one message for the answer_recorded event, naming the answer, with a line saying it arrived late at a plugin load and may be stale.
   - Expect: a task_created event from that answer, if any, gets its own message; an answer_withdrawn event gets none, since it is not a watched type.

### 2. Reloading again appends nothing new (Must)

1. After scenario 1, reload plugins twice without any new event.
   - Expect: no new message in the thread.
2. Answer an item on the dashboard while delivery works, so the thread wakes live, then reload plugins.
   - Expect: no second message for that answer.
3. In the test host, deliver an event live while the backfill of the same event is in flight.
   - Expect: the thread gets that event once.
4. After a resync message (scenario 5), call the watch tool again for change request 42 with other types, then reload plugins.
   - Expect: no second resync message.

### 3. The window starts at the webhook's creation, then follows what the backfill handled (Must)

1. In the test host, record a watch of change request 42 with no stored number, give its webhook an inserted_at after event 9 and before event 10, put events 9, 10 and 11 on change request 42 in the feed, and load the plugin.
   - Expect: events 10 and 11 are appended, and 9 is not.
2. Give the webhook a last_delivery of event 11 with status 500, add events 12 and 13, and load the plugin.
   - Expect: events 12 and 13 are appended, whatever last_delivery says.
3. Put a verdict_changed event whose from equals its to after them and load the plugin.
   - Expect: nothing is appended for it, and the next load does not read it again.
4. Let 100 events of other change requests of the project pass with none on change request 42, load the plugin, then mark everything up to them deleted by retention and load again.
   - Expect: no retention message for change request 42, because the first load moved its number past them.

### 4. Ended watches and merged change requests are not backfilled (Must)

1. Delete the webhook of change request 42 with `goodflows cr webhooks delete <id>`, answer an item, and reload plugins.
   - Expect: no message, and no `GET .../events` with `change_request=42` reaches the server.
2. In the test host, mark change request 43 merged with missed events in its window and load the plugin.
   - Expect: no message for change request 43 and no events read for it.

### 5. A long gap appends one resync message, once (Must)

1. In the test host, put 25 watched events on change request 42 after the stored number and load the plugin.
   - Expect: the thread gets one message giving 25 missed events and naming `cr review`, `cr tasks` and `cr verdict`, and no per-event messages.
2. Load the plugin again.
   - Expect: no new message.
3. With a second watched change request 43 whose events the thread appended earlier, put 1200 watched events on change request 42 after the stored number and load the plugin.
   - Expect: at most 1000 events are read for change request 42, and the one message says there were more.
4. With a fresh record, put 1200 events on change request 42 that the thread already appended live, plus 3 new ones among the first 1000, and load the plugin.
   - Expect: the 3 events get one message each, and no resync message.
5. Load the plugin again after step 3.
   - Expect: the remaining 200 events are read and covered without repeating the first 1000, and no event of change request 43 is appended again.

### 6. Events lost to retention are reported once (Must)

1. In the test host, make the events read after the stored number fail as deleted by retention, keep event 95 on change request 42 as its oldest kept event, and load the plugin.
   - Expect: one message saying events on change request 42 were lost to retention and to resync from `cr review` and `cr verdict`, then one message for event 95.
2. Load the plugin again, with the project's newest event id now higher.
   - Expect: no new message.
3. With a fresh record, make the read fail the same way with no kept events on change request 42, and load the plugin twice.
   - Expect: one retention message in total.

### 7. Failures and older servers leave the watch restored (Should)

1. In the test host, put 5 watched events after the stored number and make the events read fail with 503, then load the plugin.
   - Expect: the failure is logged without the webhook URL, `cr webhooks add` was still sent, and the watch stays recorded.
2. Clear the failure and make appending the third event to the thread fail, then load the plugin.
   - Expect: the first two events are appended and stay; the failure is logged without the URL.
3. Clear that failure and load the plugin again.
   - Expect: events 3 to 5 are appended, and the first two are not appended again.
4. Make the events read hang, and load the plugin.
   - Expect: after about 60 seconds the read is logged as failed, and the other watched threads' webhooks were registered again without waiting for it.
5. Record a watch with no stored number, return its webhook without inserted_at, and load the plugin.
   - Expect: the plugin logs that it skipped the backfill, and `cr webhooks add` was still sent.
6. Make the events read return an event of another change request, as a server without the filter does, and load the plugin.
   - Expect: nothing is appended, the skip is logged, and the watch is still recorded.
