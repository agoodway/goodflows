---
format: qa-scenarios/2
source: intent
change: "add-change-artifacts"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Push refuses bad artifact paths and sends nothing"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change push reads one change directory"
        implied: true
  - id: 2
    name: "Push declares artifacts, and leaves the key out without them"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change push sends the files and where they came from in one request"
        implied: true
  - id: 3
    name: "Show lists artifacts and writes one artifact's bytes"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change show prints one version or one of its files"
        implied: true
  - id: 4
    name: "Pull refuses a version with a bad artifact path"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change pull writes only change files"
        implied: true
  - id: 5
    name: "Push uploads only missing artifacts, and a failed upload resumes"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change push uploads the artifacts the server asks for, then commits"
        implied: true
  - id: 6
    name: "Push names a full store, a size mismatch and a server without artifacts"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change push names artifact refusals"
        implied: true
  - id: 7
    name: "Push reports what it uploaded"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change push reports its artifact uploads"
        implied: true
  - id: 8
    name: "Pull downloads, checks and refuses tampered artifacts"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "change pull downloads and checks each artifact"
        implied: true
  - id: 9
    name: "Downloads follow one redirect without the key"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "Artifact downloads follow one redirect without the key"
        implied: true
      - capability: "stored-changes"
        requirement: "Stored change commands follow the change request conventions"
        implied: true
  - id: 10
    name: "Presigned URLs never appear in output"
    priority: must
    covers:
      - capability: "stored-changes"
        requirement: "Presigned URLs are never printed"
        implied: true
  - id: 11
    name: "Validate checks citations and skips artifacts for leftover markers"
    priority: must
    covers:
      - capability: "change-validation"
        requirement: "change validate checks artifact citations"
        implied: true
  - id: 12
    name: "gf-change-write explains adding and citing artifacts"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-write tells planners how to add and cite artifacts"
        implied: true
  - id: 13
    name: "The builder sees every artifact and reproduces a cited bug first"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-build gives the builder every artifact"
        implied: true
  - id: 14
    name: "Verify fails a result that differs from a cited mockup"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-build verify compares results with cited artifacts"
        implied: true
  - id: 16
    name: "Ship refuses a run that passes a mockup check it failed or could not give"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-build ship never uploads a pass the artifact check did not give"
        implied: true
  - id: 17
    name: "Land shows cited artifacts before the intent set is approved"
    priority: must
    covers:
      - capability: "change-skills"
        requirement: "gf-change-land shows cited artifacts before the intent set is approved"
        implied: true
  - id: 15
    name: "A pk_ key cannot download artifacts"
    priority: should
    covers:
      - capability: "stored-changes"
        requirement: "change pull downloads and checks each artifact"
        implied: true
---

# QA: add-change-artifacts

Run these against a GoodFlows Web server with add-change-artifacts and an object store, a project in `[reporting]` and an `sk_` key, in a scratch git checkout with a valid change `add-login` whose `artifacts/` holds `login-mockup.png` and `bug/error.png`, both cited in `qa-scenarios.md`. Scenario 6 also needs a server with add-stored-changes but not artifacts.

## Scenarios

### 1. Push refuses bad artifact paths and sends nothing (Must)

1. Add `artifacts/bad name.png` and run `goodflows change push add-login`.
   - Expect: exit code 1 naming `artifacts/bad name.png`, and `goodflows change versions add-login` shows no new version.
2. Remove it, add `artifacts/Login-Mockup.png` beside `artifacts/login-mockup.png`, and push.
   - Expect: exit code 1 naming both paths, and no new version.
3. Replace that with `artifacts/Bug/a.png` beside `artifacts/bug/b.png`, and push.
   - Expect: exit code 1 naming both paths, and no new version.
4. Remove the extra files and push.
   - Expect: exit code 0 and a new version is created.

### 2. Push declares artifacts, and leaves the key out without them (Must)

1. Push `add-login` with `--json`, then run `goodflows --json change show add-login`.
   - Expect: show lists `artifacts/login-mockup.png` with content type `image/png`, its size and its SHA-256 as `sha256sum` prints it; the text files are listed as before.
2. Against a server that stores changes but not artifacts, push a change `plain` that has no `artifacts/` directory.
   - Expect: exit code 0 and a version is created, so no `artifacts` key was sent.
3. Commit everything, then edit `artifacts/login-mockup.png` and push.
   - Expect: the new version's `dirty` is true.

### 3. Show lists artifacts and writes one artifact's bytes (Must)

1. Run `goodflows change show add-login --file artifacts/login-mockup.png > out.png`.
   - Expect: exit code 0 and `out.png` is byte for byte the local file.
2. Run the same command with stdout on a terminal, then with `--json`.
   - Expect: exit codes 1 and 2, and no bytes are written.
3. Push a change whose `artifacts/shot.bin` has the same bytes as `login-mockup.png`, and show it.
   - Expect: `artifacts/shot.bin` is listed with content type `image/png`, the type the server stored first.

### 4. Pull refuses a version with a bad artifact path (Must)

1. Against a stub server whose version lists `artifacts/../../.git/config`, run `goodflows change pull add-login --force`; repeat with two artifact paths equal ignoring case.
   - Expect: each exits 1, and no file is created or changed anywhere.

### 5. Push uploads only missing artifacts, and a failed upload resumes (Must)

1. Push a new change with two new artifacts while recording the requests.
   - Expect: one push request answered `202`, one PUT per listed upload, one at a time, then one commit; exit code 0.
2. Add a third artifact and make its PUT fail (for example by stopping the object store), then push.
   - Expect: exit code 1 naming that artifact, and no new version.
3. Restore the object store and push again.
   - Expect: exit code 0, and only that one artifact is PUT.
4. Make the commit answer `503` twice, then succeed.
   - Expect: the commit is sent three times and the push exits 0.
5. Make the commit answer `409` with `uploads_missing` for `artifacts/a.png`.
   - Expect: exit code 1 naming `artifacts/a.png`.
6. Make the commit answer `404`, then `409` with `change_archived`.
   - Expect: the first exits 1 saying the pending push expired or ended, with no request to the change requests route; the second exits 1 saying the stored change is archived.

### 6. Push names a full store, a size mismatch and a server without artifacts (Must)

1. Set the project's artifact cap below the size of a new artifact and push.
   - Expect: exit code 1 saying the project's artifact storage is full, not the generic "server error (HTTP 507)".
2. Against a stub server answering `422` with `artifact_size_mismatch` for the mockup's SHA-256, push.
   - Expect: exit code 1 naming `artifacts/login-mockup.png` and the stored size.
3. Against a server that stores changes but not artifacts, push `add-login`.
   - Expect: exit code 1 saying the server cannot store artifacts.
4. Against that server, push a change with an invalid body field forced by a stub (a `422` without "has an unknown field").
   - Expect: the ordinary `request rejected (HTTP 422)` error.

### 7. Push reports what it uploaded (Must)

1. Push a change with two new artifacts using `--json`.
   - Expect: `artifacts.count` 2, `artifacts.uploaded` 2 and `artifacts.bytes_uploaded` the sum of their sizes.
2. Edit only `change.md` and push again with `--json`.
   - Expect: `artifacts.count` 2, `artifacts.uploaded` 0 and `bytes_uploaded` 0, and text output (without `--json`) says none were uploaded and two were already stored.
3. Push `plain`, which has no artifacts.
   - Expect: `count`, `uploaded` and `bytes_uploaded` are all 0.
4. Push a change with two new artifacts at different paths holding the same bytes, using `--json`.
   - Expect: `count` 2, `uploaded` 2, and `bytes_uploaded` the size of one of them.

### 8. Pull downloads, checks and refuses tampered artifacts (Must)

1. In a fresh checkout, run `goodflows change pull add-login`.
   - Expect: exit code 0 and both artifacts match the pushed bytes.
2. Against a stub whose download returns bytes with a different SHA-256 for one artifact, pull with `--force`.
   - Expect: exit code 1 naming that artifact, and the local directory is unchanged.
3. Edit the local `artifacts/login-mockup.png` and pull without `--force`, then with it.
   - Expect: the first exits 1 naming it and changes nothing; the second restores the stored bytes.
4. Pull again with every local file matching the version, while recording requests.
   - Expect: exit code 0 and no artifact download is requested.
5. Pull a version with 3 artifacts of 50 MiB while measuring peak memory.
   - Expect: peak memory stays below twice one artifact's size above the command's baseline.

### 9. Downloads follow one redirect without the key (Must)

1. Against a stub whose download route redirects to a second stub that records request headers, pull.
   - Expect: the second stub gets no `authorization` header, and the pull succeeds.
3. Make a push's 202 list an upload URL on plain `http` to a non-loopback host.
   - Expect: exit code 1 naming the artifact, the URL is not printed, and nothing is PUT there.
2. Make the second stub redirect once more, then make the first redirect to a plain `http` remote host.
   - Expect: both exit 1 with `redirect not followed`.

### 10. Presigned URLs never appear in output (Must)

1. Run push, pull and `show --file` with and without `--json`, once succeeding and once with a failed PUT and a failed download.
   - Expect: no output or error message contains the presigned URLs' host, query string or upload headers.

### 11. Validate checks citations and skips artifacts for leftover markers (Must)

1. Change one byte of `artifacts/login-mockup.png` and run `goodflows change validate add-login`.
   - Expect: exit code 1, and the error prints the citation with the file's new SHA-256.
2. Cite `artifacts/missing.png` with `#sha256=` and 64 hex characters after it, then cite `artifacts/login-mockup.png` with `#sha256=abc` after it.
   - Expect: exit code 1 with one error for each.
3. Restore the citations, add an uncited `artifacts/notes.txt` holding a marker word that validate flags in `change.md`, and validate.
   - Expect: exit code 0 with no warning about it.
4. Add `artifacts/.DS_Store` and validate.
   - Expect: exit code 1 naming `artifacts/.DS_Store`.
5. Run `goodflows change push add-login` with a stale citation.
   - Expect: exit code 1 and nothing is sent.

### 12. gf-change-write explains adding and citing artifacts (Must)

1. Run `goodflows skills install` for a harness and read the installed `gf-change-write` skill.
   - Expect: it says where artifacts go, the citation form `artifacts/<path>#sha256=<64 lowercase hex>` in backticks, that the step says whether to match or reproduce, to crop screenshots and keep clips short, and that replacing a cited artifact needs the intent set approved again.

### 13. The builder sees every artifact and reproduces a cited bug first (Must)

1. Run `gf-change-build` on a change with a cited mockup, a cited bug screenshot and an uncited artifact.
   - Expect: the builder is given all three artifacts, each with the scenarios that cite it, and the bug is reproduced and captured on the unchanged code before any code change.
2. Run it on a change whose cited bug cannot be reproduced.
   - Expect: `.goodflows/build/<id>/held.md` holds a question for that scenario and no fix is built for it.

### 14. Verify fails a result that differs from a cited mockup (Must)

1. Build a change whose mockup shows a button the built page leaves out, and run the verify step.
   - Expect: the QA check fails the scenario citing the mockup and names the missing button.
2. Build it so the page matches the mockup except for font rendering.
   - Expect: the scenario passes.
3. Run verify on a harness that cannot open the cited mockup.
   - Expect: the scenario is held in `held.md` as `not_verified`, not passed.

### 16. Ship refuses a run that passes a mockup check it failed or could not give (Must)

1. After the local QA check fails a scenario against its mockup, give the ship step a verify run from the project's verify skill that marks that scenario passed.
   - Expect: no run is uploaded, and `held.md` holds that scenario's question.
2. Do the same after the local QA check holds the scenario as `not_verified` because it could not view the cited artifact.
   - Expect: no run is uploaded, and `held.md` holds that scenario's question.

### 17. Land shows cited artifacts before the intent set is approved (Must)

1. Open a change request for `add-login` whose intent set waits for approval, and run `gf-change-land` on it.
   - Expect: the intent set's item shows `login-mockup.png` and `bug/error.png` inline, each with the scenarios that cite it and that its SHA-256 matches its citation.
2. Replace `login-mockup.png` and its citation after the set was approved in gf-change-write, push, and run `gf-change-land` again.
   - Expect: the item shows the old and new mockup and gives no recommendation for the set.

### 15. A pk_ key cannot download artifacts (Should)

1. Against a stub server that answers the version read with its artifacts and answers `403` only on `GET .../versions/<n>/artifacts/<path>`, run `goodflows change pull add-login --force` and `goodflows change show add-login --file artifacts/login-mockup.png > out.png`.
   - Expect: both exit 1 with `forbidden (HTTP 403)` and write nothing.
