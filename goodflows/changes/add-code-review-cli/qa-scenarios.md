---
format: qa-scenarios/2
source: intent
change: "add-code-review-cli"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Validate preferences without a provider"
    priority: must
    covers:
      - {capability: "config-layers", requirement: "Projects declare reviewer preferences offline", implied: true}
  - id: 2
    name: "Layer project and role preferences"
    priority: must
    covers:
      - {capability: "config-layers", requirement: "Roles override only the preferences they specify", implied: true}
  - id: 3
    name: "Prepare a review offline"
    priority: must
    covers:
      - {capability: "file-schemas", requirement: "schema list names every format", implied: true}
      - {capability: "file-schemas", requirement: "schema show prints what an agent needs to write the file", implied: true}
      - {capability: "file-schemas", requirement: "Each template passes its validator once filled", implied: true}
      - {capability: "change-requests", requirement: "cr validate checks files without a server or config", implied: true}
  - id: 4
    name: "Reject invalid evidence before lookup"
    priority: must
    covers:
      - {capability: "change-requests", requirement: "cr validate picks each file's kind", implied: true}
      - {capability: "code-reviews", requirement: "Validate the complete code-review/1 document", implied: true}
  - id: 5
    name: "Send a maximum size historical review"
    priority: must
    covers:
      - {capability: "code-reviews", requirement: "Upload the supplied review without changing attribution", implied: true}
  - id: 6
    name: "Distinguish dirty and clean reviews"
    priority: must
    covers:
      - {capability: "code-reviews", requirement: "List code reviews with current coverage", implied: true}
      - {capability: "code-reviews", requirement: "Read one stored review by ID", implied: true}
  - id: 7
    name: "Race identical uploads and refuse a conflicting document"
    priority: must
    covers:
      - {capability: "code-reviews", requirement: "Explain permanent refusals without leaking evidence", implied: true}
      - {capability: "change-requests", requirement: "Quoted server bodies are escaped and bounded", implied: true}
  - id: 8
    name: "Recover a lost reply without replacing evidence"
    priority: must
    covers:
      - {capability: "change-requests", requirement: "Server errors name the command, status and bounded body", implied: true}
      - {capability: "code-reviews", requirement: "Recover an uncertain upload without duplicating evidence", implied: true}
      - {capability: "change-requests", requirement: "Transport failures have fixed messages", implied: true}
  - id: 9
    name: "Keep failures bounded and respect redactions"
    priority: must
    covers:
      - {capability: "code-reviews", requirement: "Explain permanent refusals without leaking evidence", implied: true}
      - {capability: "code-reviews", requirement: "Read one stored review by ID", implied: true}
      - {capability: "code-reviews", requirement: "Recover an uncertain upload without duplicating evidence", implied: true}
---

# QA: add-code-review-cli

Use a scratch checkout, disposable key and isolated Web with code-review/1. Use a draft with a reported head H, a fresh UUID per new review and only synthetic text. For transport faults and restricted responses use a loopback proxy in the isolated run, recording methods, paths and status without headers or document text. Run the real CLI throughout.

## Scenarios

### 1. Validate preferences without a provider (Must)

1. Run `goodflows validate` on a valid job with no review settings, then with `[code_review]` naming providers `thread`, `codex` and `host`, an unavailable model, `fallback = "configured"`, `effort = "xhigh"`, `prefer_cross_vendor = false`, `timeout_secs = 1` and `max_parallel = 2`.
   - Expect: Both exit 0 without resolving any provider.
2. Try each invalid variant separately: zero timeout, duplicate providers, empty models, unknown role, an `api_key` field with a fake value and configured fallback with neither list.
   - Expect: Each exits 2 and identifies the invalid setting.

### 2. Layer project and role preferences (Must)

1. Set global effort high and `roles.refutation.models` to two IDs in the base. Replace that array with one other ID in the repo layer and set only refutation effort to max locally. Run `goodflows config show --sources --json` outside CI.
   - Expect: Only the repo ID remains. Local effort applies to refutation and global effort stays high. Sources identify all three layers.
2. Repeat with `CI=true` in text mode and restore the scratch config afterwards.
   - Expect: Repo selection remains, local effort disappears and no role-level effort masks the global preference.

### 3. Prepare a review offline (Must)

1. In a directory without config or credentials, run `goodflows schema list` and `goodflows schema show code-review/1 --json`.
   - Expect: The list includes version 1 and the result has JSON syntax, a fillable template, field limits, permanent storage guidance and the offline validator.
2. Fill the template with a clean `ship` review, a 64-character lowercase hex commit and no findings. Run `goodflows cr validate review.json --json`.
   - Expect: Exit 0, kind `code_review`, no errors and no requests.

### 4. Reject invalid evidence before lookup (Must)

1. Check separate `.json` variants with malformed JSON, duplicate keys, a private marker as an unknown key, null model, short commit, a line without a path, 201 findings, a 301-byte multibyte title and a report one byte above 1 MiB. Run `cr validate --json` on those paths and `cr code-reviews upload` for each against the request recorder without a number.
   - Expect: Exit 1, each readable input has kind `code_review` in validation, no private marker appears in diagnostics and no lookup or POST occurs.

### 5. Send a maximum size historical review (Must)

1. Prepare a dirty `fix_first` review of H's parent with a 1,048,576-byte report, 200 valid findings including escaped quotes and a 300-byte title. Pad with JSON whitespace to 2,097,152 bytes. Run `goodflows cr code-reviews upload review.json --json` by branch.
   - Expect: Exit 0, one `code_review_uploaded` event for the draft with no report or findings. A separate API GET returns the original fields and all findings, dirty true and covers_head false.
2. Append one space and repeat.
   - Expect: Exit 1 before any request, with the file unchanged.

### 6. Distinguish dirty and clean reviews (Must)

1. Upload two reviews on H with different IDs, first dirty then clean, both `dont_ship` with a confirmed blocker. Run `cr code-reviews list -n <N> --json` and compare with the API and the verdict before upload.
   - Expect: The `code_reviews` event lists the clean review first, with covers_head true only for that review. Each has one blocker. The verdict is unchanged.
2. Run `cr code-reviews show <clean-id>` in text and JSON. Push a non-ignored source change with `cr push` and read the same ID again.
   - Expect: The reviewer and poster are distinct fields. The `code_review` event retains H, findings and report while covers_head changes to false.

### 7. Race identical uploads and refuse a conflicting document (Must)

1. Start two uploads of the same new review to the same draft at once.
   - Expect: Both exit 0. The API lists exactly one record with that ID.
2. Change only the report to a synthetic private marker and retry the ID. Repeat against a proxy returning 409 with `review_id_conflict` and the marker in an extra response field.
   - Expect: Each exits 1 with a conflict and no marker in text or JSON errors. No automatic retry occurs. The stored report stays unchanged.

### 8. Recover a lost reply without replacing evidence (Must)

1. Forward a new upload by number, discard the successful reply and close the connection. Let the subsequent GET reach Web.
   - Expect: One POST and a GET for the same ID. Exit 0 with the original summary and one stored record.
2. Repeat with another ID, returning 503 with `Retry-After: 1` instead of forwarding the first POST. Change the local file during the wait and let Web answer the lookup and next POST.
   - Expect: Recovery waits at least one second. The member GET returns 404 and the collection confirms absence. The next POST stores the original snapshot under the original ID and the caller's edited file stays intact.
3. Simulate a lost reply for an existing ID whose stored report differs from the submission.
   - Expect: The CLI reports a conflict after the GET and sends no second POST.
4. Return 429 with `Retry-After: 11` for a new upload by number.
   - Expect: Exit 1 with the ID and a later retry instruction, without a GET or second POST.

### 9. Keep failures bounded and respect redactions (Must)

1. Return 503 for every POST, 404 for each member GET and a valid empty collection for every list request by number.
   - Expect: Exit 1 after three POSTs and three reconciliation rounds with the same ID. The file remains available for retry.
2. Return a public outline for `show` with null reviewer, poster, findings and report, then return a missing route for `list` and a 403 for upload.
   - Expect: JSON preserves nulls and text distinguishes restricted evidence. Both refusals exit 1 without retries or a false empty result.
3. Close the draft, then show an existing review by number, replay its original file and upload a new ID.
   - Expect: Read and identical replay succeed. The new upload fails with an inactive change request and stores nothing.
4. Simulate a lost reply with 404 for both member and collection. Separately return 201 with another review's full record.
   - Expect: Each exits 1 after a single POST without claiming success.
