---
format: goodflows-change/1
id: add-change-artifacts
status: archived
size: project
door: one_way
capabilities: [stored-changes, change-validation, change-skills]
depends_on: [add-stored-changes]
goals:
  - {id: G1, text: "A planner attaches mockups and bug screenshots to a goodflows change, and they travel with change push and change pull."}
  - {id: G2, text: "The builder sees each artifact before changing code, to match a mockup or reproduce a bug screenshot, and verify checks the result against it."}
  - {id: G3, text: "A cited artifact cannot change without the intent scenario set being approved again."}
non_goals:
  - {id: N1, text: "The build attaching its own proof screenshots or videos to the change."}
  - {id: N2, text: "Git LFS, or keeping artifacts out of git."}
  - {id: N3, text: "A command that writes citations, such as change cite."}
  - {id: N4, text: "CLI-side size, count or storage limits on artifacts."}
  - {id: N5, text: "Pixel-by-pixel comparison of a capture with a mockup."}
anti_goals:
  - {id: A1, text: "A builder or verify step working from an artifact that differs from the one the scenarios cite."}
  - {id: A2, text: "Pull writing an artifact whose bytes were not checked against the version's SHA-256."}
decisions:
  - id: D1
    question: Where do artifacts live?
    answer: "Under goodflows/changes/<id>/artifacts/, in nested folders if wanted. The repository is the source of truth and push uploads them."
    by: user
    why: Decided in the goodflows_web add-change-artifacts change; artifacts belong to the change like its other files.
    rejected: []
  - id: D2
    question: Which artifact types and sizes are allowed?
    answer: "Any content type. The server's limits apply: 1 to 52,428,800 bytes per artifact, at most 200 per version, counted apart from the text files."
    by: user
    why: Decided in the goodflows_web add-change-artifacts change; mockups, screenshots and short videos all fit.
    rejected: []
  - id: D3
    question: Are artifacts versioned on their own?
    answer: "No. They are versioned with the change: each stored version lists its own artifacts, and bytes the project already stores are not uploaded again."
    by: user
    why: Decided in the goodflows_web add-change-artifacts change; a version must show the artifacts its scenarios cite.
    rejected: ["Version each artifact on its own"]
  - id: D4
    question: Can a pk_ key download artifacts?
    answer: "No. The server answers 403, which the CLI shows as the ordinary server error."
    by: user
    why: Decided in the goodflows_web add-change-artifacts change, matching how pk_ keys cannot read file contents.
    rejected: []
  - id: D5
    question: How do scenarios refer to artifacts, and what does replacing one cost?
    answer: "A scenario cites an artifact in the body of qa-scenarios.md as artifacts/<path>#sha256=<64 lowercase hex>. Because the citation is part of the intent set's bytes, replacing a cited artifact needs the intent set approved again."
    by: user
    why: Decided in the goodflows_web add-change-artifacts change; the approved scenarios pin exactly what the build matches.
    rejected: []
  - id: D6
    question: Who adds artifacts, and what are they for?
    answer: "The planner adds mockups and bug screenshots so the builder knows what to match or reproduce. The build adds none."
    by: user
    why: The user's answer to why artifacts are needed.
    rejected: ["Both planners and the build add artifacts"]
  - id: D7
    question: Which files count as artifacts, and which paths does push refuse?
    answer: "Every file under artifacts/, nested folders included. push refuses locally, sending nothing, a path with a segment not matching [A-Za-z0-9][A-Za-z0-9._-]*, a path over 512 bytes, and two paths equal ignoring ASCII case, naming each."
    by: user
    why: "Accepted recommendation (Q1): the server refuses the same paths, and two paths differing only by case cannot both be written to a macOS or Windows checkout."
    rejected: []
  - id: D8
    question: Which content type does push declare?
    answer: "One chosen from the file extension with the table verify run uploads use, application/octet-stream otherwise. show and pull report the type the server stored, which can differ when the same bytes were declared first under another type."
    by: user
    why: "Accepted recommendation (Q2): the server keeps the first type declared for a digest and accepts a different one later."
    rejected: []
  - id: D9
    question: Does the CLI enforce the artifact limits?
    answer: "No. The server's per-artifact, per-version and project limits stay the server's. A 507 says the project's artifact storage is full instead of the generic server error (HTTP 507)."
    by: user
    why: "Accepted recommendation (Q3): the server refuses at declare time, before bytes are uploaded, and repeating limits makes the CLI drift."
    rejected: ["Check the limits locally"]
  - id: D10
    question: What happens when an upload fails?
    answer: "A failed upload PUT is not retried: push exits 1 naming the artifacts not uploaded. A commit answered 503 is retried as runs upload retries its commit. Running push again resumes, uploading only what the server still lists. No local state is kept between runs."
    by: user
    why: "The user chose the commit retry only, like verify runs (Q4 as corrected); the server hands back fresh URLs for the missing digests while the pending push is alive."
    rejected: ["Also retry failed upload PUTs"]
  - id: D11
    question: May an artifact be uncited?
    answer: Yes, as background for the builder, with no error or warning.
    by: user
    why: "Accepted recommendation (Q5): a planner may want to show context no single scenario checks."
    rejected: ["Warn about uncited artifacts"]
  - id: D12
    question: Does change validate check citations?
    answer: "Yes. A malformed citation, a citation naming a file the change does not have, and a citation whose SHA-256 is not the file's are errors. The mismatch error prints the citation with the file's current SHA-256. push refuses them because it runs the validate checks."
    by: user
    why: "Accepted recommendation (Q6): the server checks citations only on push, and a swapped mockup must not go unnoticed (G3)."
    rejected: []
  - id: D13
    question: Is there a command that writes citations?
    answer: No. The skill tells the agent to write the citation, and validate's error prints the correct one.
    by: user
    why: "Accepted recommendation (Q7): a new public command for something validate already prints is not worth its cost."
    rejected: ["goodflows change cite"]
  - id: D14
    question: How are artifact downloads redirected?
    answer: "The CLI follows exactly one redirect, only from the artifact download route, without sending the API key. Any other redirect stays the redirect not followed error."
    by: user
    why: "Accepted recommendation (Q8): the server answers a download with a redirect to a presigned URL, and the key must never reach the object store."
    rejected: ["Follow redirects everywhere", "Send the key along"]
  - id: D15
    question: How are downloads checked?
    answer: "pull refuses the whole version, writing nothing, when any downloaded artifact's size or SHA-256 differs from the version's listing."
    by: user
    why: "Accepted recommendation (Q9): pull stays all or nothing, and unchecked bytes must never land (A2)."
    rejected: ["Skip the bad artifact and write the rest"]
  - id: D16
    question: How does pull treat local artifacts?
    answer: "Like the change's other files: a local artifact that differs from the version or that the version lacks makes pull refuse without --force; with --force it is replaced or deleted."
    by: user
    why: "Accepted recommendation (Q10): one rule for every file of the change."
    rejected: []
  - id: D17
    question: What does push report about artifacts?
    answer: "The change_push event gains an artifacts object with count, uploaded (artifacts sent in this run) and bytes_uploaded. Text output says how many were uploaded and how many the server already stored."
    by: user
    why: "Accepted recommendation (Q11): a person or script can see whether a push moved any bytes."
    rejected: []
  - id: D18
    question: How does push behave with servers that cannot store artifacts?
    answer: "push leaves out the artifacts key when the change has no artifacts, so it keeps working with servers that store changes but not artifacts. With artifacts, such a server's refusal, or the server's 503 to the push, says the server cannot store artifacts."
    by: user
    why: "Accepted recommendation (Q12): the CLI ships before or after the server's artifact support."
    rejected: ["Always send the artifacts key"]
  - id: D19
    question: How does show handle artifacts?
    answer: "show lists each artifact's path, size, stored content type and SHA-256. show --file artifacts/<path> writes the artifact's bytes to stdout, and refuses when stdout is a terminal (exit 1) or with --json (exit 2)."
    by: user
    why: "Accepted recommendation (Q13): an agent can look at a mockup without pulling the change."
    rejected: []
  - id: D20
    question: What does the builder get?
    answer: "The gf-change-build build step gives the builder every file under artifacts/, each with the scenarios that cite it, and tells it to look at each before changing code."
    by: user
    why: "Accepted recommendation (Q14): the builder cannot match a mockup it never saw."
    rejected: ["Only cited artifacts"]
  - id: D21
    question: How does an artifact say whether it is a mockup or a bug screenshot?
    answer: "No metadata. The citing scenario's step says whether to match it or reproduce it; an uncited artifact is background only."
    by: user
    why: "Accepted recommendation (Q15): the scenario already says what to do with it, and a second place would drift."
    rejected: ["A manifest or naming rule for artifact kinds"]
  - id: D22
    question: How does verify compare a capture with a mockup?
    answer: "By judgement: the QA check looks at its capture beside the cited artifact and fails the scenario when they differ in layout, text, controls or state the artifact shows. Differences an image cannot settle, such as exact pixels or font rendering, do not fail it."
    by: user
    why: "Accepted recommendation (Q16): mockups are not pixel-exact, so a pixel diff would fail every build."
    rejected: ["Pixel diff"]
  - id: D23
    question: What does the builder do with a bug screenshot?
    answer: "Reproduce the bug on the unchanged code and capture it first. When it cannot reproduce it, set that scenario aside as a question in held.md instead of guessing at a fix."
    by: user
    why: "Accepted recommendation (Q17): a fix for a bug nobody reproduced is a guess."
    rejected: []
  - id: D24
    question: How are large artifacts kept manageable?
    answer: "gf-change-write tells planners to crop screenshots and keep clips short."
    by: user
    why: "Accepted recommendation (Q18): artifacts are committed with the change, so small files keep the repository small."
    rejected: ["Git LFS", "Keep artifacts out of git"]
  - id: D25
    question: How much memory may push and pull use for artifacts?
    answer: At most one artifact's bytes at a time, so memory does not grow with the size of the version.
    by: user
    why: "Accepted recommendation (Q19): a version can hold 200 artifacts of 50 MiB."
    rejected: []
  - id: D26
    question: How are artifacts transferred?
    answer: "One at a time, each with the 600-second timeout verify run uploads use."
    by: user
    why: "Accepted recommendation (Q20): the same as verify runs, with no new tuning."
    rejected: ["Parallel transfers"]
  - id: D27
    question: May presigned URLs be printed?
    answer: "No. Upload and download URLs and upload headers never appear in text output, --json events or error messages."
    by: user
    why: "Accepted recommendation (Q21): until they expire, anyone holding them can read or write the file."
    rejected: []
  - id: D29
    question: How does the CLI recognise a server that stores changes but not artifacts?
    answer: "When a push that declared artifacts gets a 422 whose errors.body contains has an unknown field. push only sends files, source and artifacts, and every server with stored changes knows the first two. Any other 422 stays an ordinary server error."
    by: agent
    why: "The server thread checked deployed add-stored-changes (goodflows_web main 3aee6c4): its strict-keys 422 is exactly {\"errors\": {\"body\": [\"has an unknown field\"]}} and never names the key."
    rejected: ["Match errors.artifacts, which never appears"]
  - id: D30
    question: How is a size mismatch with a stored digest shown, and what if two local paths share a digest?
    answer: "A 422 with errors.error artifact_size_mismatch exits 1 naming each local artifact with that SHA-256 and the size the server holds. Paths with the same bytes share one digest and push declares one content type for it, the type of the first such path in path order."
    by: agent
    why: The server refuses one push declaring a digest with two sizes or types; equal bytes always have one size, so only the type needs a rule.
    rejected: []
  - id: D31
    question: Where may a download redirect go?
    answer: "To an https URL, or http to a loopback host, the same rule as GOODFLOWS_URL."
    by: agent
    why: "Q8 said https only; local GoodFlows Web setups, such as the one verify-goodflows-cli drives, serve their object store over http on loopback, and the URL rule already allows that."
    rejected: ["https only, which breaks local servers"]
  - id: D32
    question: Does change validate's check for leftover markers read artifacts?
    answer: No. It skips files under artifacts/.
    by: agent
    why: "A text log or Markdown artifact holding a leftover marker word would otherwise fail validate and, through D12, push."
    rejected: []
  - id: D34
    question: How are archived directories with artifacts pushed?
    answer: "Like active ones; the UTF-8 check for archived directories applies only to files outside artifacts/."
    by: agent
    why: "An archived change keeps its artifacts, and they are binary by nature."
    rejected: []
  - id: D35
    question: Which server contract does this change assume?
    answer: "The goodflows_web change add-change-artifacts (approved and built, 2026-11-30). POST .../changes takes {files, source, artifacts}, artifacts being [{path, size, content_type, sha256}] with path starting artifacts/. When every digest is stored it answers 201, or 200 with duplicate true. Otherwise 202 with data.push_id, data.expires_at and data.uploads [{sha256, paths, url, headers}]; PUT the bytes to url with headers, then POST .../changes/pushes/:push_id/commit, which answers like a push. Commit errors: 409 errors.error uploads_missing with paths (still committable), 409 change_archived (ends the push), 503 with retry-after (still committable), 404 for an unknown, expired or ended push or another key. Resending the push while pending gives fresh URLs for missing digests. Refusals in order: 413, 422, 422 for qa-scenarios.md, 503, 507, 409. A known digest declared with another size is 422 artifact_size_mismatch with the stored size; another type is accepted and the first type kept. Paths equal ignoring ASCII case are 422. The change read and GET .../versions/:n list artifacts as {path, size, content_type, sha256}; GET .../versions/:n/artifacts/*path (path without artifacts/) redirects an sk_ key to a presigned download, 404 for an unknown path, 403 for a pk_ key, 503 without an object store."
    by: agent
    why: The server change owns the HTTP contract and reported it to this thread; the builder follows the contract the server ships and records each difference as a Found while building decision.
    rejected: []
  - id: D36
    question: How does push handle a commit answered 404 or 409 change_archived?
    answer: "A commit 404 never sends the older-server probe; push exits 1 saying the pending push expired or ended and to run push again, which uploads only what is still missing (D10). A commit 409 with errors.error change_archived exits 1 as a push refused because the stored change is archived."
    by: agent
    why: "A server that just answered 202 stores changes, so the probe's message would be wrong; the archived refusal should read the same whether it comes at push or at commit."
    rejected: ["Treat a commit 404 like a push 404"]
  - id: D37
    question: Do the artifact counts in change_push count paths or digests?
    answer: "Paths: count, uploaded and the already-stored number count each path, an uploaded digest counting once for every path that holds it; bytes_uploaded counts the bytes actually PUT, once per digest."
    by: agent
    why: "Paths are what a person sees in the change; mixing units would make count minus uploaded wrong in a schema_version 1 event."
    rejected: ["Count digests"]
  - id: D38
    question: Does change validate check artifact paths?
    answer: "Yes. It reports an error for each path under artifacts/ that push refuses under D7."
    by: agent
    why: "Files such as .DS_Store, which Finder writes beside dropped mockups, would otherwise pass validate and the build's preflight and fail only at push; push already runs validate's checks, so the rule lives in one place."
    rejected: ["Check paths only at push"]
  - id: D39
    question: How is a citation followed by punctuation read?
    answer: "By the server's token grammar unchanged, so trailing punctuation makes the citation malformed. gf-change-write tells planners to put each citation in backticks, which end the token."
    by: agent
    why: "The server checks citations with that grammar on push; a CLI that stripped punctuation would pass a citation the server then refuses."
    rejected: ["Strip trailing punctuation before checking"]
  - id: D40
    question: Does pull download artifacts that already match locally?
    answer: "No. It downloads only artifacts whose local file is missing or differs in size or SHA-256 from the listing, and keeps a matching local file as it is."
    by: agent
    why: "A version can hold 200 artifacts of 50 MiB; re-downloading a matching checkout changes nothing. The all-or-nothing and --force rules are unchanged."
    rejected: ["Download every artifact on every pull"]
  - id: D41
    question: What does push do when upload URLs or the pending push expire mid-push, or one upload fails?
    answer: "Before each PUT, when data.expires_at has passed, push sends the same push body again for fresh URLs, as the server allows while a push is pending; a 201 or 200 then ends the push. A failed PUT does not stop the others: push tries every listed upload, then exits 1 naming the ones that failed."
    by: agent
    why: "Found by the builder check: up to 200 uploads of 600 s each outlast a 2-hour pending push, so a large push could never finish; resending is a new request the contract provides, not a retry of a failed one (D10)."
    rejected: ["Stop at the first failed upload", "Ignore expiry"]
  - id: D42
    question: In a project change built in slices, when is a cited bug reproduced?
    answer: "Once, before any slice changes code, using the project's verify skill when preflight found one."
    by: agent
    why: "Found by the builder check: from the second slice on the code has already changed, so a later slice could fail to reproduce a bug an earlier slice fixed and hold the scenario for no reason."
    rejected: ["Reproduce in each slice"]
  - id: D43
    question: Does the ignore-case path rule compare folder names?
    answer: "Yes. Push and pull refuse two artifact paths when any of their leading folders are equal ignoring ASCII case but not equal, as well as two whole paths equal ignoring ASCII case."
    by: agent
    why: "Found by the builder check: artifacts/Bug/a.png and artifacts/bug/b.png land in one folder on macOS, and the citations of one no longer match; that is the failure D7 prevents. The server accepts them, so the CLI is the guard."
    rejected: ["Compare whole paths only"]
  - id: D44
    question: Which bytes are hashed for citations and the push?
    answer: "The bytes on disk in the working tree, the same bytes push sends and pull writes. A Git LFS pointer file or an end-of-line conversion therefore fails the citation check, and the error names the file."
    by: agent
    why: "Found by the builder check: hashing the git blob instead would let push send bytes that differ from the cited ones (A1)."
    rejected: ["Hash the git blob"]
  - id: D45
    question: How are object store failures shown?
    answer: "A non-2xx answer from an upload or download URL exits 1 naming the artifact and saying the object store refused the transfer or its link expired, and to run the command again. Its body is never quoted, and transfers use their own timeouts (D26), not the change-requests 120-second exchange."
    by: agent
    why: "Found by the builder check: an expired presigned URL answers 403, which as forbidden (HTTP 403) reads as a key problem, and object store bodies can echo the signed request that D27 keeps secret."
    rejected: ["Show the ordinary server error"]
  - id: D46
    question: What if an artifact changes while push runs?
    answer: "Push hashes each artifact again as it uploads it, and exits 1 naming the file when its bytes no longer match what it declared, as runs upload does."
    by: agent
    why: "Found by the builder check: otherwise a version could list a SHA-256 its bytes do not have, and D15 would make it unpullable for everyone."
    rejected: []
  - id: D47
    question: Do add-stored-changes and add-change-artifacts ship in the same CLI release?
    answer: "Yes. No released CLI pushes or pulls stored changes without knowing artifacts."
    by: user
    why: "Accepted recommendation (Q22): a CLI without artifact support would delete local artifacts on pull --force and leave citations naming missing files."
    rejected: ["Ship add-stored-changes first and rely on the server's citation check"]
  - id: D48
    question: What happens when the builder or QA check cannot view an artifact?
    answer: "A scenario that cites an artifact to match or reproduce, which the agent cannot view, is held in held.md as not_verified instead of being built or passed. An uncited artifact the agent cannot view is only noted."
    by: user
    why: "Accepted recommendation (Q23): skipping would let a build pass against a mockup nobody looked at (A1); the cost is that such a change cannot be built fully unattended on that harness."
    rejected: ["Skip the artifact"]
  - id: D49
    question: Can the build ship a run that passes a scenario the local check failed against its artifact?
    answer: "No. The gf-change-build ship step refuses to upload a run that marks passed a scenario the local QA check failed against a cited artifact, and leaves the held question as the way forward."
    by: user
    why: "Accepted recommendation (Q24): otherwise the server could report mergeable for a build that does not match its mockup."
    rejected: ["Let the held line be the only guard"]
  - id: D50
    question: Which presigned links may artifact transfers use?
    answer: "Only https URLs, or http URLs on a loopback host, for uploads and downloads alike; any other link exits 1 naming the artifact without printing the link."
    by: user
    why: "Accepted recommendation (Q25): the links and the mockups must not travel unencrypted; a local store on a non-loopback http host is refused."
    rejected: ["Accept whatever link the server gives, as verify runs do"]
  - id: D51
    question: How does qa-scenarios.md show a malformed citation without being one?
    answer: "Scenario 11 step 2 describes the malformed citations in words, with the path and the #sha256= suffix in separate backticks, so the change passes its own citation check."
    by: user
    why: "Found while building: quoted whole, the examples were citations under this change's rule and the server's, so validate failed and the server would refuse the change with 422. tbrewer accepted the rewording."
    rejected: ["Loosen the citation rule for examples"]
  - id: D52
    question: How is a version read without an artifacts field treated?
    answer: "As having no artifacts."
    by: user
    why: "Found while building: versions stored before the server knew artifacts have no artifacts field. tbrewer accepted the recommendation."
    rejected: []
  - id: D53
    question: What does push say to a 503 with retry-after?
    answer: "When the push declared artifacts, a 503 with retry-after says the server's object store is unavailable for a moment and to push again; a 503 without retry-after still says the server cannot store artifacts (D18)."
    by: user
    why: "Found while building: the live server answers 503 with retry-after 1 when its object store is briefly unreachable, which D35 did not list; calling that a server without artifact support sends the user to upgrade a server that works. tbrewer accepted the recommendation."
    rejected: ["Report every 503 as a server that cannot store artifacts"]
  - id: D54
    question: When does push ask for fresh upload links?
    answer: "Before a PUT that starts 10 minutes or more after the server's last 202 answer, and when the pending push's expires_at has passed. Either way it sends the same push body again, as D41 does."
    by: agent
    why: "Found while building: the server signs each upload link for 900 seconds (goodflows_web cache_upload_url_ttl_seconds) while a pending push lives 7,200 seconds. Refreshing only at expires_at made every PUT after the first 15 minutes fail with 403, so a large push needed several runs."
    rejected: ["Refresh only when expires_at passes"]
  - id: D55
    question: What does push do when the local clock is ahead of the server's?
    answer: "When the answer to a resend already has an expires_at the local clock puts in the past, push stops reading expires_at for the rest of the run. It goes on with the PUTs and asks for fresh links again only when 10 more minutes have passed. A link that really expired fails its PUT with 403, and push reports that upload as failed."
    by: agent
    why: "Found while building: with the local clock ahead of the server's by more than a pending push's lifetime, every answer looked expired, so push sent the push body again without end and never uploaded anything."
    rejected: ["Exit 1 saying the local clock may be ahead", "Trust expires_at on every answer"]
  - id: D56
    question: What does push do when a resend for fresh links is answered 201 or 200?
    answer: "It reports that answer as the push's result and sends no commit, because the server already holds every digest and has stored the version or found it unchanged."
    by: agent
    why: "Found while building: the code ends the push on that answer, as D41 says, but the requirement's text did not say so."
    rejected: []
  - id: D57
    question: Does pull check each artifact's listing before it downloads?
    answer: "Yes. pull, and show --file for an artifact, refuse the whole version and write nothing when the version's artifacts field is present but not a list, or when an artifact's listing has no whole-number size or no sha256 of 64 lowercase hex characters. show --file runs the same listing checks as pull over every artifact of the version, not only the one asked for."
    by: agent
    why: "Found while building: pull cannot check a download against a listing that has no size or SHA-256 (D15), and the requirement listed only the path refusals. An artifacts field that is not a list cannot be read as no artifacts (D52), because pull --force would then delete local artifacts the version may hold (D16)."
    rejected: []
  - id: D58
    question: What do pull and show --file do when the artifact download route answers 2xx instead of a redirect?
    answer: "They exit 1 and write nothing, naming the artifact, its version and the change, and saying to check that GOODFLOWS_URL points at a GoodFlows server."
    by: agent
    why: "Found while building: the download route of a GoodFlows server answers with a redirect to the object store (D14), so a 2xx answer comes from something else, such as a proxy or a server that is not GoodFlows, and its body is not the artifact's bytes."
    rejected: ["Read the 2xx body as the artifact's bytes"]
  - id: D59
    question: Does ship also refuse a run that passes a scenario the local QA check could not check against its artifact?
    answer: "Yes. The ship step uploads no verify run that marks passed a scenario the local QA check held as not_verified because it could not view the cited artifact or its capture, as it already refuses one the check failed (D49)."
    by: user
    why: "Found while building: D49 covered only a failed check, so a run could still report a pass for a mockup nobody compared, the risk D48 names. tbrewer accepted the recommendation."
    rejected: ["Refuse only a run the check failed"]
  - id: D60
    question: How does gf-change-land show the artifacts an intent set cites when a person approves it?
    answer: "In the intent set's item: each cited file from the change directory at the packet head, checked against its citation's SHA-256, images shown inline with the scenarios that cite them. It recommends nothing for the set when a cited file does not match its citation, was replaced since gf-change-write, or cannot be viewed."
    by: user
    why: "Found while building: a citation pins the artifact's bytes (D5), so approving the set approves the mockups it cites, and the approval step showed only the scenario text. tbrewer asked for the step."
    rejected: ["Show only the scenario text and its digest"]
  - id: D61
    question: Does scenario 16 drive the case where the QA check could not view the cited artifact?
    answer: "Yes. Step 2 gives the ship step a run that passes a scenario the local QA check held as not_verified, and expects no upload and the scenario's question in held.md."
    by: user
    why: "Found while building: D59 added the not_verified case to the ship requirement, but scenario 16 drove only the failed case. tbrewer accepted the recommendation."
    rejected: ["Leave the not_verified case to the skill-text test"]
  - id: D62
    question: What is the ship requirement called now that it covers checks that could not run?
    answer: "gf-change-build ship never uploads a pass the artifact check did not give; scenario 16 is renamed to match."
    by: user
    why: "Found while building: the name said only failed while the text, after D59, also covers a check that could not view the artifact or its capture. tbrewer accepted the recommendation."
    rejected: ["Keep the old name"]
left_to_builder:
  - "Wording of errors a person reads, with the bar that each names the input or state at fault (the change id, the artifact path, the version) and what to do next."
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test."
  - "Wording and layout of text output for push's artifact summary and show's artifact list, as long as they show the fields D17 and D19 name."
  - "How the gf-change-write, build and verify prompts word the artifact guidance, as long as the change-skills requirements hold."
  - "Where pull stages downloads, which may need disk for a second copy of the version, with the constraint that nothing temporary is ever left where change validate or discovery under goodflows/changes/ would read it as a change."
  - "The order in which push hashes, declares and uploads artifacts, within D25, D26 and D41."
  - "Whether the verify step checks citation hashes again; preflight's change validate already refuses a stale citation (D12)."
  - "The connect timeout for artifact transfers."
---

## Why

tbrewer wants a planner to attach mockups and bug screenshots to a goodflows change, so whoever builds it knows what to match or reproduce. The change is shared through the server before any branch exists (add-stored-changes), so the artifacts have to travel with it, and the build skill has to put them in front of the builder.

## Context

This change depends on add-stored-changes, which adds `goodflows change push`, `list`, `show`, `pull`, `versions` and `delete`. That change allows only four kinds of text file in a change directory, sends files as text in one JSON body, and pull writes only those kinds. This change modifies those requirements, so it is written on top of that change's version of them and lands after it.

`goodflows change validate` does not refuse files it does not recognise, but its scan for leftover markers reads every file that is UTF-8 text. `change archive` moves the whole directory, artifacts included. `change verified` hashes the spec deltas and the changed files outside `goodflows/changes/`, so it never hashes artifacts.

`goodflows cr runs upload` already declares artifacts, PUTs them to presigned URLs, and commits, retrying the commit on `503` (`src/change_requests/mod.rs`, `src/change_requests/verify_run.rs`), and picks a content type from the file extension. The CLI's HTTP client never follows redirects.

`change validate` has no capability spec, so the citation check goes in a new `change-validation` capability holding only that requirement, and what the skills do with artifacts goes in a new `change-skills` capability.

`gf-change-build` gives its subagents `change.md`, the spec deltas and `qa-scenarios.md`, and nothing else, so no builder sees an artifact today. The skills ship with the CLI through `goodflows skills install` and `skills update`.

## Approaches

- **A. One change for the CLI and the skills (picked).** push and pull move artifacts, validate checks citations, and the build and write skills use them. Bigger, but the goal holds once it lands: the builder sees the mockup.
- **B. CLI transport first, skills second.** Smaller reviews, but between the two, artifacts travel while no builder looks at them, and the citation format must be kept in step across two changes. Worth it only if A outgrew a project; it did not.
- **C. Skills only, artifacts stay in git.** Cheapest, but push refuses unknown files, so a change with artifacts could not be shared before a branch exists, and the approved server contract expects the CLI to upload them. Dropped.
