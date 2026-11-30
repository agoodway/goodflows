---
format: goodflows-change/1
id: add-change-request-webhooks
status: approved
size: project
door: one_way
capabilities: [change-request-webhooks, project-events, amp-plugin]
depends_on: []
goals:
  - {id: G1, text: "When a person answers a change request review on the GoodFlows dashboard, the agent thread shipping that change request wakes up and is told what was answered."}
  - {id: G2, text: "A project's event webhooks can be registered, listed and deleted from the CLI, each filtered by change request number and event type."}
  - {id: G3, text: "An agent without webhooks can read only one change request's events from the feed."}
non_goals:
  - {id: N1, text: "Changing `cr wait`; the paired server change that makes an answered needs_review verdict blocked is what lets `cr wait --until mergeable,blocked` return."}
  - {id: N2, text: "Signing webhook payloads."}
  - {id: N3, text: "Changing the gf-change-build or gs-change-request-ship skills to start the watch; that is a later change once the server ships."}
  - {id: N4, text: "Updating a webhook's types or URL in place; `cr webhooks add` again with the same URL and change request replaces its types on the server."}
anti_goals:
  - {id: A1, text: "A webhook URL, which is a credential, appearing in argv, in CLI output, or in a thread message."}
  - {id: A2, text: "An event for one thread's change request waking a different thread."}
  - {id: A3, text: "The same GoodFlows event appended to a thread twice."}
decisions:
  - id: U1
    question: Where do the webhook commands live?
    answer: "`goodflows cr webhooks add|list|delete`, defaulting to the current branch's draft or open change request like other cr commands."
    by: user
    why: "Accepted recommendation: the watch is always for the change request being shipped, and cr commands already pick it from the branch."
    rejected: ["a top-level `goodflows webhooks` command"]
  - id: U2
    question: What does a delivery carry?
    answer: "The full feed event as a write key reads it, `{id, type, number, data, actor, inserted_at}`, including answer notes."
    by: user
    why: "Accepted recommendation: the agent can act on the answer without another read."
    rejected: ["a thin event with only id, type and number"]
  - id: D1
    question: What is the wire contract?
    answer: "Under `/api/v1/projects/<project>/`: `POST webhooks` with `{url, change_request, types}` upserts on (url, change_request) and returns `{data: WEBHOOK}` with 200 or 201; `GET webhooks[?change_request=N]` returns `{data: [WEBHOOK]}`; `DELETE webhooks/<id>` returns 204. WEBHOOK is `{id, change_request, types, url_host, url_sha256, state, disabled_reason, inserted_at, last_delivery}` and never carries the URL; `types: []` means every event type, and `last_delivery` is null or `{event_id, at, status, error}` describing the latest attempt. `POST webhooks` answers 404 for an unknown project or one in another account, and 422 with errors keyed `change_request` (unknown change request), `types` (unknown type) or `url` (malformed, not https, or a refused IP literal), or a 422 when the project already holds 100 webhooks. `GET events` takes `change_request` and then returns only that change request's events. A delivery is a POST of `{format: \"goodflows-webhook/1\", project, webhook_id, event}` with `Idempotency-Key` set to the event id."
    by: agent
    why: "Agreed with the goodflows_web planning thread for add-project-event-webhooks, which owns the server side; tbrewer answered the open questions there. Builder check, confirmed by the planning thread: the 404 and 422 meanings and the filtered feed holding only change request N's events, including no project-wide events, are what D8 and D11 rely on."
    rejected: ["a project-wide route outside the project path", "a signed payload"]
  - id: D2
    question: How does the URL reach the CLI?
    answer: "`cr webhooks add` reads it from stdin, one line, surrounding whitespace trimmed. Empty stdin, several non-empty lines, or stdin that is a terminal is a usage error with exit 2 and nothing sent; a terminal is refused before anything is read."
    by: agent
    why: "A command-line argument is visible to every process on the machine through the process list (A1). Review check: a terminal stdin would wait silently for EOF, and a typed URL lands in scrollback."
    rejected: ["a --url argument", "an environment variable"]
  - id: D3
    question: Does the CLI check the URL or the event types?
    answer: "No. It sends them as given and shows the server's 422."
    by: agent
    why: "The server refuses http outside dev and private hosts and owns the list of types; a second copy in the CLI would drift."
    rejected: ["check https and the known types locally"]
  - id: D4
    question: How is a project-wide webhook registered and listed?
    answer: "`--all` on add sends `change_request: null`, and on list sends no filter. `--all` conflicts with `--number`."
    by: agent
    why: "The contract allows null; without a flag the default would always pick the branch's change request."
    rejected: ["no project-wide webhooks from the CLI"]
  - id: D5
    question: Which events does the plugin watch by default?
    answer: "`answer_recorded`, `task_created` and `verdict_changed`, unless the tool call names other types."
    by: agent
    why: "These are the events a person's review produces; other events would spend Amp's rate limit of 10 a minute."
    rejected: ["every event type"]
  - id: D6
    question: How is a webhook bound to one thread?
    answer: "The plugin registers it with a key unique to the calling thread and the same on every load, and its handler appends to the thread recorded for that key, by its id, not to whichever thread Amp reports as the registration's owner."
    by: agent
    why: "Amp shares one registration per plugin and key across a user's project threads (A2). Builder check: Amp's docs do not say which thread owns a registration made again at plugin load, outside any tool call, so the handler does not rely on it."
    rejected: ["one key per change request", "one key per plugin"]
  - id: D7
    question: What is the idempotency key, and how long is it kept?
    answer: "The GoodFlows event id from the body, per thread, kept in the plugin's cache directory with the newest 1000 ids per thread. A thread's entry is dropped with its last change request record (D8). One plugin process per machine is assumed; the plugin installed twice on one machine is not supported."
    by: agent
    why: "GoodFlows can redeliver an event after Amp accepted it, and Amp then gives it a new webhook event id, so only the GoodFlows id is stable (A3)."
    rejected: ["Amp's webhook event id", "a file lock shared across plugin processes: no documented case runs two"]
  - id: D8
    question: What happens to a watch when the plugin loads again?
    answer: "The plugin records each watching thread with its change request and types in its cache directory. On load it registers each thread's Amp webhook again and, unless the change request is merged or closed, runs `cr webhooks add` again with the same change request and types. A 404, or a 422 whose errors name `change_request`, `types` or `url`, from that registration ends the watch of that change request with GoodFlows; a `cr status` read that fails counts as not merged or closed, so the registration is still tried; any other failure of the registration is logged and retried on the next load. A thread's record of a change request is dropped once that change request has been merged or closed for more than 7 days, when the server has deleted its webhooks. When the cache directory is lost, as in a new orb, the watches are lost with it: the agent calls the watch tool again, and the docs and the tool's description say so."
    by: user
    why: "Accepted recommendation: a handler exists only while the plugin process registered it, and GoodFlows disables a webhook when the key that registered it is revoked or expires, so re-registering on load is what recovers a webhook after a key rotation. Re-registering does not extend the server's 7-day deletion clock."
    rejected: ["re-register only the Amp handler and leave recovery after a key rotation to a person"]
  - id: U3
    question: What does the agent do when it wakes before the review is finished?
    answer: "The default types stay `answer_recorded`, `task_created` and `verdict_changed`. Every wake-up message tells the agent to check `cr review`, and while it still has unanswered items, to end its turn and wait for the next event."
    by: user
    why: "Accepted recommendation: per-item events wake the agent on the first answer of a review; acting on half a review wastes a push, while waiting costs nothing because later answers wake it again."
    rejected: ["watch only `verdict_changed`, losing the answer notes U2 asked for"]
  - id: U4
    question: Does the plugin's re-registration on load undo a person's `cr webhooks delete` or type change?
    answer: "No. On load the plugin first lists the change request's webhooks and re-registers only when one whose `url_sha256` is the SHA-256 of the thread's URL still exists, active or disabled, sending the types that webhook has on the server now. When none exists, the watch of that change request ends. A failed list is logged and tried again on the next load."
    by: user
    why: "Accepted recommendation: a person must be able to stop a watch from the CLI; a key rotation disables a webhook without deleting it, so it is still recovered."
    rejected: ["re-register the recorded types whatever the server holds"]
  - id: U5
    question: Does a 422 because the project already holds 100 webhooks end a watch?
    answer: "No. It is logged and tried again on the next load, like any failure that does not name `change_request`, `types` or `url`."
    by: user
    why: "Accepted recommendation: the limit clears on its own as merged and closed change requests' webhooks are deleted after 7 days."
  - id: D9
    question: What does the appended message say?
    answer: "The change request number, the event type, who acted, the answer, option and note or the verdict move, then the commands to read the review and tasks, with the event quoted as untrusted JSON of at most 8000 characters."
    by: agent
    why: "The agent must know which change request and what to do next without trusting reviewer text as instructions."
  - id: D10
    question: Which requests carry the change request filter?
    answer: "`--number N` sends `change_request=N` on every request, including each request of `--follow`; requests without `--number` are unchanged."
    by: agent
    why: "A follow that dropped the filter after its first page would return every change request's events."
  - id: D11
    question: What does `events --number` do against a server without the change request filter?
    answer: "It fails with exit 1 when a page holds an event whose `number` is not N, saying the server does not support the filter."
    by: agent
    why: "Review check: an older server ignores the unknown parameter and returns every change request's events, and an agent relying on G3 would act on the wrong change request without knowing. A page with no events, or only N's, cannot tell the servers apart and passes; that is safe, since nothing wrong is printed."
    rejected: ["drop the other events on the client: hides that the server ignored the filter", "pass them through"]
  - id: D12
    question: Can a server error echo the webhook URL into CLI output?
    answer: "No. `cr webhooks add` replaces every occurrence of the URL it read from stdin with a fixed placeholder in any error it prints, as text or JSON, before the error is truncated or escaped, matching the URL as sent and as JSON escapes it. The plugin does the same before it bounds an error."
    by: agent
    why: "Review check: D3 shows the server's error body, which may quote the submitted URL, and A1 forbids it in CLI output and, through the plugin, in a thread."
    rejected: ["trust the server never to echo it"]
  - id: D13
    question: How many change requests can one thread watch?
    answer: "Several. The plugin records each change request a thread watches with its types, and registers each again on load. All of them use the thread's one webhook URL."
    by: agent
    why: "Review check: stacked change requests are a real case; recording only the newest would leave the first webhook unrecovered after a key rotation while it still wakes the thread."
    rejected: ["one change request per thread, replacing the earlier watch: would need a delete on the server too"]
  - id: D14
    question: If the plugin stops between appending a message and recording the event id, which way does it fail?
    answer: "A duplicate message is preferred over a lost one: the id is recorded after the append succeeds. A3 covers redelivery, not a plugin crash in the middle of one event."
    by: agent
    why: "Review check: a lost answer leaves the thread asleep; a duplicate costs one extra turn."
  - id: D15
    question: How does the plugin know how long a change request has been merged or closed?
    answer: "It records the time a load first finds the change request merged or closed and drops the record on the first load more than 7 days after that; a load that finds it in another state again clears that time. The record of a change request whose watch with GoodFlows ended is kept under the same rule, so the thread's Amp webhook is still registered until then."
    by: agent
    why: "Found while building: the change request `cr status --json` returns carries its state but no merge or close time, so the plugin can only count from when it saw the state, which is never earlier than the server's clock and so never drops a record whose webhooks the server still holds."
    rejected: ["read a merged_at or closed_at field: the contract has none", "drop the record as soon as it is merged or closed: the server keeps delivering for 7 days"]
  - id: D16
    question: Does the delivery requirement state the dedupe window and the bound on the quoted event?
    answer: "Yes: it appends nothing for an event id among the newest 1000 it appended for the thread, and quotes the event as untrusted JSON of at most 8000 characters, its truncation marker included."
    by: agent
    why: "Found while building: the plugin keeps only the newest 1000 ids per thread (D7) and cuts the quoted event at 8000 characters (D9), and the requirement said neither, so it promised more than the code does."
  - id: D17
    question: Does the reload requirement say that a change request read in another state clears its merged or closed time?
    answer: "Yes: a load that reads the change request in a state other than merged or closed clears the time it recorded, as D15 decided; a failed read leaves the time as it is."
    by: agent
    why: "Found while building: the code clears the recorded time on a reopened change request (D15), and the requirement text did not say so."
  - id: D18
    question: Does the list requirement state that `--all` conflicts with `--number`?
    answer: "Yes: `cr webhooks list --all --number N` exits 2 and sends nothing, as for add."
    by: agent
    why: "Found while building: D4 makes `--all` conflict with `--number` on both commands, and the list requirement did not state it."
  - id: D19
    question: Does the delivery requirement name what a `task_created` wake-up message says?
    answer: "Yes: for a task it names the task, the item and the note, as it does an answer's answer, option and note and a verdict's move."
    by: agent
    why: "Found while building: the plugin writes a `task_created` event's task id, item id and note into the wake-up message (D9), and the requirement named message content only for an answer and a verdict."
  - id: U6
    question: Does a `verdict_changed` event whose state did not move wake the thread, and what does the message say happened?
    answer: "A `verdict_changed` event whose `data.from` equals `data.to` appends nothing. Every wake-up message says the change request changed, not that a person acted."
    by: user
    why: "Accepted recommendation: the server sends `verdict_changed` on any verdict change, including the agent's own pushes and CI runs, and each one woke the thread claiming a person acted."
    rejected: ["drop `verdict_changed` from the default types (U3 keeps it)"]
  - id: U7
    question: What does `cr webhooks add` do with stdin that is not UTF-8 or too long?
    answer: "Stdin that is not UTF-8 or longer than 64 KiB exits 2 and sends nothing; longer input is refused, never cut off and sent."
    by: user
    why: "Accepted recommendation: the build cut stdin off at 64 KiB and sent what was left, which the spec never said."
left_to_builder:
  - "The wording and layout of the text output of `cr webhooks add|list|delete`, as long as it meets the 'Webhook output never shows a URL' requirement."
  - "The wording of errors a person reads, with the bar that each names the input or state at fault and what to do next."
  - "The plugin tool's name, description, input schema field names and the result text it returns, as long as the result names the webhook id and change request and never contains the URL."
  - "The Amp webhook key's format, as long as it is unique per thread and the same on every plugin load."
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test; the server is a stub until goodflows_web ships add-project-event-webhooks. Scenarios that need a real Orb thread (7, 9 and 10) are also driven by hand in an Orb and recorded in a verify run."
  - "Where the commands and the plugin tool are documented: README's change request section, `src/agents_guide.md`, the commands' --help examples and docs/ampcode.md."
---

## Why

Once a change request's verdict is `needs_review`, the shipping agent hands off and stops. `cr wait` polls only the verdict state, so nothing reaches the agent when a person answers the review on the dashboard. Harnesses like Amp can wake a sleeping thread on a webhook; GoodFlows needs to send one and the CLI and Amp plugin need to set it up.

## Context

The server side is the goodflows_web change add-project-event-webhooks, planned in parallel. Today the project event feed is `GET /api/v1/projects/<project>/events` with `after`, `limit` and `wait`, read by `goodflows events`. The CLI talks to the server through the `[reporting]` project, URL and key, with writes needing an `sk_` key.

Amp's `amp.createWebhook({key, handler})` returns a capability URL, wakes the owning Orb thread on a request, and delivers at least once with a stable `event.id`. It works only in Orb threads. The goodflows Amp plugin in `.amp/plugins/goodflows.ts` today only runs workflows from the palette.

The server deletes a merged or closed change request's webhooks 7 days after the later of the merge or close and the first registration. It delivers one event at a time per webhook, oldest first, pauses that webhook until `Retry-After` on a 429, and retries for up to 24 hours, so Amp's limit of 10 events a minute delays a burst of answers rather than dropping them.

## Approaches

Polling the feed from the agent (`events --follow`) keeps a thread busy and cannot wake a sleeping one. A webhook per change request, registered by the CLI with a URL from the plugin, wakes only the thread that asked. The plugin registers a tool the agent calls when it reaches a review hand-off, because the agent knows which change request it ships and the plugin has the thread; a palette command would need a person to remember it.
