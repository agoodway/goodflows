---
format: qa-scenarios/2
source: intent
change: "add-change-request-webhooks"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Add reads the URL from stdin for the branch's change request"
    priority: must
    covers:
      - capability: "change-request-webhooks"
        requirement: "cr webhooks add registers the URL read from stdin"
        implied: true
  - id: 2
    name: "Add without a URL sends nothing"
    priority: must
    covers:
      - capability: "change-request-webhooks"
        requirement: "cr webhooks add registers the URL read from stdin"
        implied: true
  - id: 3
    name: "List filters by change request and shows no URL"
    priority: must
    covers:
      - capability: "change-request-webhooks"
        requirement: "cr webhooks list shows a change request's webhooks"
        implied: true
      - capability: "change-request-webhooks"
        requirement: "Webhook output never shows a URL"
        implied: true
  - id: 4
    name: "Delete removes one webhook"
    priority: must
    covers:
      - capability: "change-request-webhooks"
        requirement: "cr webhooks delete removes one webhook"
        implied: true
  - id: 5
    name: "Filtered follow moves past other change requests"
    priority: must
    covers:
      - capability: "project-events"
        requirement: "--number reads one change request's events"
        implied: true
      - capability: "project-events"
        requirement: "goodflows events reads one page of the event feed"
        implied: true
  - id: 6
    name: "Watch tool registers the thread's webhook"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "The watch tool registers a thread's webhook with GoodFlows"
        implied: true
  - id: 7
    name: "An answer wakes the owning thread once"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "A delivery wakes the owning thread once per event"
        implied: true
  - id: 9
    name: "A reload re-registers an open change request's webhook"
    priority: must
    covers:
      - capability: "amp-plugin"
        requirement: "The plugin registers watched webhooks again when it loads"
        implied: true
  - id: 10
    name: "Two change requests in one thread are both restored"
    priority: should
    covers:
      - capability: "amp-plugin"
        requirement: "The plugin registers watched webhooks again when it loads"
        implied: true
  - id: 11
    name: "An unfiltered server's events are refused"
    priority: should
    covers:
      - capability: "project-events"
        requirement: "--number reads one change request's events"
        implied: true
  - id: 8
    name: "Server refusal is shown as is"
    priority: should
    covers:
      - capability: "change-request-webhooks"
        requirement: "cr webhooks add registers the URL read from stdin"
        implied: true
---

# QA: add-change-request-webhooks

Run these against a GoodFlows server with add-project-event-webhooks (or the stub in the tests), on project goodcases with change request 42 on branch feat/login, and in an Amp Orb thread for scenarios 6, 7, 9 and 10.

## Scenarios

### 1. Add reads the URL from stdin for the branch's change request (Must)

1. On branch feat/login, run `printf 'https://hooks.example/abc\n' | goodflows cr webhooks add --type answer_recorded --type verdict_changed --json`.
   - Expect: exit 0; the server got one POST to `/api/v1/projects/goodcases/webhooks` with `change_request` 42, `url` `https://hooks.example/abc` and `types` `["answer_recorded","verdict_changed"]`.
   - Expect: the printed `webhook` event and the process arguments do not contain `hooks.example/abc`.

### 2. Add without a URL sends nothing (Must)

1. Run `goodflows cr webhooks add -n 42 < /dev/null`.
   - Expect: exit 2 and no request reaches the server.

### 3. List filters by change request and shows no URL (Must)

1. Run `goodflows cr webhooks list -n 42` against a server whose list also sends a `url` field.
   - Expect: the request is `GET .../webhooks?change_request=42`; the output shows each webhook's id, url host and state, and not the URL.
2. Run `goodflows cr webhooks list --all --json`.
   - Expect: the request has no query and the event's `type` is `webhooks`.

### 4. Delete removes one webhook (Must)

1. Run `goodflows cr webhooks delete 7c0e --json`.
   - Expect: exit 0 after one `DELETE .../webhooks/7c0e`, with no change request lookup; the event is a `webhook` with `action` `delete`.

### 5. Filtered follow moves past other change requests (Must)

1. Run `goodflows events -n 42 --after 3 --follow --json` against a server that answers an empty page with `next_cursor` 9.
   - Expect: both requests carry `change_request=42`; the first has `after=3` and the second `after=9`.

### 6. Watch tool registers the thread's webhook (Must)

1. In an Orb thread on branch feat/login, have the agent call the watch tool with no input.
   - Expect: the server stores a webhook for change request 42 with types `answer_recorded`, `task_created` and `verdict_changed`, and the tool result does not contain the URL.

### 7. An answer wakes the owning thread once (Must)

1. Let the thread go idle, then answer an item of change request 42 with request_change and a note on the dashboard.
   - Expect: the thread gets one message naming change request 42, `answer_recorded`, the answer `request_change` and the note. While other items are still unanswered, the agent ends its turn without pushing; once all are answered, it starts working.
2. Deliver the same event again.
   - Expect: no second message.

### 9. A reload re-registers an open change request's webhook (Must)

1. After scenario 6, revoke the `sk_` key that registered the webhook, set a new `sk_` key in the project's secrets, and reload plugins (for example with `amp orb restart-processes`).
   - Expect: `goodflows cr webhooks list -n 42` shows the webhook `active` again, and an answer on the dashboard wakes the thread.
2. Narrow the webhook to `verdict_changed` with `goodflows cr webhooks add -n 42 --type verdict_changed` and the same URL, then reload plugins.
   - Expect: the webhook still has only `verdict_changed`.
3. Delete the webhook with `goodflows cr webhooks delete <id>`, then reload plugins twice.
   - Expect: no new `POST .../webhooks` reaches the server, and `cr webhooks list -n 42` stays empty.
4. In another thread watching change request 43, merge 43 and reload plugins.
   - Expect: no new `POST .../webhooks` for 43 reaches the server.

### 10. Two change requests in one thread are both restored (Should)

1. In one thread, call the watch tool for change request 42, then for 43, then revoke the key, set a new one and reload plugins.
   - Expect: `goodflows cr webhooks list --all` shows the webhooks of both 42 and 43 `active`.

### 11. An unfiltered server's events are refused (Should)

1. Run `goodflows events -n 42` against a server without add-project-event-webhooks whose feed holds an event of change request 43.
   - Expect: exit 1 with a message that the server does not support the change request filter, and no event of 43 printed.

### 8. Server refusal is shown as is (Should)

1. Run `printf 'http://10.0.0.1/x\n' | goodflows cr webhooks add -n 42` against a production server.
   - Expect: exit 1 with the server's `422` error body; the CLI did not refuse the URL itself, and if the body quotes the URL, the output shows a placeholder instead.
