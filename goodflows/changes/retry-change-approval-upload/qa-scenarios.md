---
format: qa-scenarios/2
source: intent
change: "retry-change-approval-upload"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "An older server's refusal of approval is retried without it"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload retries without approval when the server refuses it"
        implied: true
      - capability: "qa-scenario-sets"
        requirement: "Upload reports the version or that it was already stored"
        implied: true
      - capability: "qa-scenario-sets"
        requirement: "Upload sends the set file byte for byte"
        implied: true
  - id: 2
    name: "A current server's own change approval answer is reported"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload retries without approval when the server refuses it"
        implied: true
      - capability: "qa-scenario-sets"
        requirement: "Upload reports the version or that it was already stored"
        implied: true
  - id: 3
    name: "Other refusals and a failed retry fail the upload"
    priority: must
    covers:
      - capability: "qa-scenario-sets"
        requirement: "Upload retries without approval when the server refuses it"
        implied: true
---

# QA: retry-change-approval-upload

Run these with the verify-goodflows-cli skill: scenario 2 against its isolated server, where change request 1 links the stored change `add-login`, and scenarios 1 and 3 against its old-server stub, in the mode that lists a draft change request linking a change and answers intent set uploads as each step says.

## Scenarios

### 1. An older server's refusal of approval is retried without it (Must)

1. Set the stub to answer 422 to an intent set upload whose body carries `approval` and 201 to one without it, then run `goodflows cr scenarios upload qa.md --json` with an intent set.
   - Expect: exit 0. The stub's log shows two uploads to the same change request: the first carried `approval`, the second did not, and the logged SHA-256 of `content` and of `sections` is the same for both.
   - Expect: the JSON event's `change_approval` is `{"recorded": false, "reason": "server_unsupported"}`, and `version` is the version the stub answered.
2. Set the stub to answer 400 in place of 422 and run the same upload without `--json`.
   - Expect: exit 0 after two uploads, and the text output names `server_unsupported` on a second line with a next step that says the set still needs approval with `goodflows cr scenarios approve`.

### 2. A current server's own change approval answer is reported (Must)

1. Against the isolated server, run `goodflows cr scenarios upload qa.md --json` with an intent set on change request 1, whose bytes differ from `add-login`'s `qa-scenarios.md`.
   - Expect: exit 0, and `change_approval` reads `recorded` false with `reason` `content_differs`, the server's own answer, not `server_unsupported`.

### 3. Other refusals and a failed retry fail the upload (Must)

1. Set the stub to answer 403 to an intent set upload whose body carries `approval`, and run the upload.
   - Expect: exit 1 with the 403 refusal as the error, and the stub's log shows one upload only.
2. Set the stub to answer 422 to every intent set upload, with or without `approval`, and run the upload.
   - Expect: exit 1 with the second refusal as the error, no `server_unsupported` anywhere in the output, and the stub's log shows exactly two uploads.
