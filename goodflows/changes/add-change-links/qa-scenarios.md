---
format: qa-scenarios/2
source: intent
change: "add-change-links"
specs: 7b4233ccddfb16e37c75074a638b64899b939fd4
review: null
scenarios:
  - id: 1
    name: "Well-formed links validate, push and show"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "change validate accepts links under the run links rules"
        implied: true
      - capability: "stored-changes"
        requirement: "change show prints one version or one of its files"
        implied: true
  - id: 2
    name: "Malformed links fail validate and push sends nothing"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "change validate accepts links under the run links rules"
        implied: true
  - id: 3
    name: "Validate and the run upload check agree on the shared links fixture"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "change validate accepts links under the run links rules"
        implied: true
  - id: 4
    name: "A fixable thread URL gets its normalized form, a token URL is never echoed"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "Thread URL errors give the fix and never the rejected URL"
        implied: true
  - id: 5
    name: "Push checks links in an archived change"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change push reads one change directory"
        implied: true
  - id: 6
    name: "change show says nothing about links for a version without them"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change show prints one version or one of its files"
        implied: true
  - id: 7
    name: "The agents guide documents links"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "The agents guide documents links"
        implied: true
  - id: 8
    name: "gf-change-write records the planning thread"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-write records its planning thread in links"
        implied: true
  - id: 9
    name: "gf-change-write outside Amp writes no thread and asks for none"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-write records its planning thread in links"
        implied: true
  - id: 10
    name: "A revision from a second thread adds it after the first"
    priority: should
    covers:
      - capability: "goodflows-changes"
        requirement: "gf-change-write records its planning thread in links"
        implied: true
---

# QA: add-change-links

Run these with a goodflows build from the branch, in a scratch git checkout with a `goodflows.toml` whose project points at a goodflows_web server that has `add-stored-change-links` deployed. Except where a scenario says otherwise, start from a change `try-links` under `goodflows/changes/` that passes `goodflows change validate try-links` without `links`.

## Scenarios

### 1. Well-formed links validate, push and show (Must)

1. Add `links: {tickets: ["GOO-291", "eng-7"], threads: ["https://ampcode.com/threads/T-3bb6cad7-8c04-413a-b23c-5fca67cd4f7b"]}` to `try-links/change.md` and run `goodflows change validate try-links`.
   - Expect: exit 0 and no error about links.
2. Run `goodflows change push try-links`, then `goodflows change show try-links --json`.
   - Expect: the push exits 0 and the show event's `links` holds the two tickets and the thread URL exactly as written, not null.
3. Run `goodflows change show try-links`.
   - Expect: the text output lists `GOO-291`, `eng-7` and the thread URL.

### 2. Malformed links fail validate and push sends nothing (Must)

1. Set `links: {tickets: [291]}` and run `goodflows change validate try-links`.
   - Expect: exit 1 with an error at `links.tickets[0]` that says to quote the ticket.
2. Set `links: {tickets: [007]}` and run validate, then set `links: {tickets: ["007"]}` and run it again.
   - Expect: both runs exit 1 with an error at `links.tickets[0]`.
3. Set `links: {tickets: ["291"]}` and run validate.
   - Expect: exit 0.
4. In turn, set `links:` with no value, `links: {}`, `links: {tickets: ["GOO-1"], prs: [4]}`, `links: {tickets: []}`, `links: {tickets: ["GOO-1", "goo-1"]}`, `links: {tickets: ["GOO,2"]}` and 33 distinct tickets, and run validate after each.
   - Expect: exit 1 every time, each with an error naming `links` or the entry at fault.
5. With `links: {tickets: ["GOO,2"]}` still set, run `goodflows change push try-links` and then `goodflows change versions try-links`.
   - Expect: the push exits 1 and the versions list has no new version.

### 3. Validate and the run upload check agree on the shared links fixture (Must)

1. For the valid record's `links` and each case under `invalid` in `tests/fixtures/workflow-runs/links.json`, put that `links` value in `try-links/change.md` and run `goodflows change validate try-links`.
   - Expect: exit 0 for the valid record's `links` and exit 1 for every invalid case, the same verdicts the run upload check gives.

### 4. A fixable thread URL gets its normalized form, a token URL is never echoed (Must)

1. Set `links: {threads: ["https://AmpCode.com:443/threads/T-x"]}` and run `goodflows change validate try-links`.
   - Expect: exit 1; the error is at `links.threads[0]`, includes `https://ampcode.com/threads/T-x`, and does not include `AmpCode.com:443`.
2. Set `links: {threads: ["https://ampcode.com/threads/T-x?token=s3cret#m"]}` and run `goodflows change validate try-links` and then `goodflows change validate try-links --json`.
   - Expect: both exit 1 at `links.threads[0]`, and neither output contains `s3cret`.

### 5. Push checks links in an archived change (Must)

1. Write a separate change directly as `goodflows/changes/archive/2026-12-02-try-archived/` with `status: archived`, `id: try-archived` and `links: {threads: ["https://ampcode.com/threads/T-x/"], tickets: ["GOO 1"]}`, then run `goodflows change push try-archived`.
   - Expect: exit 1 with an error about `links.tickets[0]`, and `goodflows change show try-archived` exits 1 because the server has no such change.
2. Change the ticket to `GOO-1` and run `goodflows change push try-archived` again.
   - Expect: exit 0, and `goodflows change show try-archived --json` has `links` with ticket `GOO-1`.

### 6. change show says nothing about links for a version without them (Must)

1. Push `try-links` without `links`, then run `goodflows change show try-links` and `goodflows change show try-links --json`.
   - Expect: both exit 0; the text output has no links section or empty links line, and the JSON event's `links` is null.

### 7. The agents guide documents links (Must)

1. Run `goodflows agents` and read the `goodflows-change/1` section.
   - Expect: it names `links` as an optional front matter key with `tickets` and `threads`, the 1 to 32 entry limit, the ticket rule, and that thread URLs must already be in normalized form.

### 8. gf-change-write records the planning thread (Must)

1. In an Amp thread, have gf-change-write plan and write a small change, naming ticket `GOO-500` during planning.
   - Expect: the written `change.md` has `links.threads` holding this thread's URL and `links.tickets` holding `GOO-500`, and `goodflows change validate <id>` exits 0.
2. Plan a second change in an Amp thread without naming a ticket.
   - Expect: its `change.md` has the thread's URL and no `tickets` key.

### 9. gf-change-write outside Amp writes no thread and asks for none (Must)

1. In an agent session that is not an Amp thread, have gf-change-write plan and write a small change without naming a ticket.
   - Expect: the skill never asks for a thread URL, the written `change.md` has no `links` key, and `goodflows change validate <id>` exits 0.

### 10. A revision from a second thread adds it after the first (Should)

1. In a second Amp thread, have gf-change-write revise the change from scenario 8.
   - Expect: `links.threads` lists the first thread's URL and then the second's, with `GOO-500` still in `links.tickets`.
2. Revise it again from the second thread.
   - Expect: `links.threads` is unchanged.
