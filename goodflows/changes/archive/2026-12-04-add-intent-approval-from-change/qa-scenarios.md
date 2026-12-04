---
format: qa-scenarios/2
source: intent
change: "add-intent-approval-from-change"
specs: c245a80ace4b58e43549678afe420dd96589481a
review: null
scenarios:
  - id: 1
    name: "An approved change's set is pushed and approved from the change"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload of an approved change's intent set asks for approval from the change"
        implied: true
      - capability: "qa-scenario-sets"
        requirement: "Upload reports whether the set was approved from the change"
        implied: true
  - id: 2
    name: "A proposed change or edited set uploads without asking"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload of an approved change's intent set asks for approval from the change"
        implied: true
      - capability: "qa-scenario-sets"
        requirement: "The front matter's source names the set"
        implied: true
  - id: 3
    name: "The server's refusal reason is shown, unknown ones too"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload reports whether the set was approved from the change"
        implied: true
  - id: 4
    name: "An older server that rejects or ignores the field"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload works with servers that do not approve from a change"
        implied: true
  - id: 5
    name: "A failed change push still uploads the set"
    priority: should
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload of an approved change's intent set asks for approval from the change"
        implied: true
  - id: 6
    name: "The skills ask for set approval only when the verdict lists it"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "Change request skills ask for intent set approval only when the verdict lists it"
        implied: true
  - id: 7
    name: "An added covering scenario keeps the change approved"
    priority: must
    covers:
      - capability: "goodflows-changes"
        requirement: "A build that only adds a covering scenario keeps the change approved"
        implied: true
---

# QA: add-intent-approval-from-change

Run scenarios 1 to 5 with the CLI built from the branch, in a scratch checkout with a change `add-login`, against a goodflows_web that has the `approval: "change"` field (scenario 4 uses a server or stub without it). Scenarios 6 and 7 read the bundled skills.

## Scenarios

### 1. An approved change's set is pushed and approved from the change (Must)

1. Commit `goodflows/changes/add-login/` with `status: approved`, open change request 1 for the branch, and run `goodflows cr scenarios upload goodflows/changes/add-login/qa-scenarios.md --json`.
   - Expect: exit 0; the server stores a new version of change `add-login` before the scenario set request, and the set request's body has `approval` `change`.
   - Expect: the event's `change_approval` has `requested` true, `recorded` true, `reason` null and `change_version` equal to the stored version; the intent set shows as approved in `goodflows cr scenarios list`.
2. Run the same upload without `--json`.
   - Expect: the text says the set was approved from the change.

### 2. A proposed change or edited set uploads without asking (Must)

1. Set `status: proposed` in `change.md` and upload the set.
   - Expect: exit 0; the body has only `content` and `sections`, no change is pushed, and `change_approval.reason` is `change_not_approved`.
2. Set `status: approved` again, upload a copy of the set with one step reworded from a file outside the change directory.
   - Expect: no `approval` is sent and `reason` is `content_differs`.
3. Upload an intent set whose `change` names no change in the checkout.
   - Expect: no `approval` is sent and `reason` is `change_not_found`.

### 3. The server's refusal reason is shown, unknown ones too (Must)

1. Have the server answer `change_approval: {recorded: false, reason: "digest_rejected"}` (a person rejected that digest), then upload the approved change's set.
   - Expect: exit 0; `reason` is `digest_rejected` and the text names it and says a person approves the set with gf-change-land.
2. Repeat with the reason `some_new_reason`.
   - Expect: exit 0 and `reason` `some_new_reason`, shown as sent.

### 4. An older server that rejects or ignores the field (Must)

1. Against a server that answers HTTP 422 to a body with `approval`, upload the approved change's set.
   - Expect: exit 0; exactly two set requests are sent, the second without `approval`, and `reason` is `server_unsupported`.
2. Against a server that stores the set and sends no `change_approval`, upload it again.
   - Expect: exit 0, `recorded` false and `reason` `server_unsupported`.

### 5. A failed change push still uploads the set (Should)

1. Against a server without stored changes (the change push answers 404), upload the approved change's set.
   - Expect: exit 0; the set is stored, the event's `change_approval.change_push_error` holds the push error, and the text names it.

### 6. The skills ask for set approval only when the verdict lists it (Must)

1. Read gf-change-build, gf-change-land and gf-change-write as `goodflows skills install` writes them.
   - Expect: each asks a person to approve an intent set only when the verdict lists `scenario_set_approval`, and gf-change-write no longer says set approval always happens in gf-change-land; it says approving the change covers the set when the uploaded set matches.

### 7. An added covering scenario keeps the change approved (Must)

1. Read gf-change-build's "Who owns the spec" and gf-change-write's rule for later edits, and the build edits section of `goodflows agents`.
   - Expect: each allows a build to add a scenario covering an existing requirement, with no removal, demotion or rewording, keeping `status: approved` with a `by: agent` "Found while building:" decision, and says the set is uploaded again with approval from the re-pushed change.
