# goodflows-changes Specification

## Requirements

### Requirement: change validate accepts links under the run links rules
`goodflows change validate` SHALL accept `links` as an optional key of `change.md`'s front matter, and SHALL report an error, exiting 1, unless `links` is absent or is a mapping with only the keys `tickets` and `threads`, at least one of them, where each present key is a list of 1 to 32 strings; each ticket is 1 to 64 bytes of printable ASCII other than a space or `,` and no two tickets are equal ignoring ASCII case; each thread is an `https` URL that the run links rules accept and that is already in their normalized form, and no thread is listed twice. A `links` key with no value SHALL be an error, and so SHALL a ticket that goodflows's YAML 1.2 parser reads as a number, such as `291` or `0x1F`, and a ticket made only of digits with an optional `+` or `-` and a leading zero, such as `007` or `-01`, whether quoted or not. Every `links` that validate accepts SHALL pass the upload check for a workflow run record's `links`, and every `links` that check refuses SHALL be an error.

### Requirement: Thread URL errors give the fix and never the rejected URL
An error about a thread in `links` SHALL name it by its position, such as `links.threads[1]`, and SHALL NOT include the rejected text in text or `--json` output except as part of its normalized form. No error about `links` SHALL include a key or value written inside `links`, other than that normalized form. When the rejected URL has a normalized form under the run links rules, the error SHALL include that form.

### Requirement: The agents guide documents links
The `goodflows-change/1` section of `goodflows agents` SHALL describe `links` as the one optional front matter key of `change.md` and SHALL state the rules validate applies to it.

### Requirement: gf-change-write records its planning thread in links
When the gf-change-write skill writes or revises a change and can tell the current Amp thread's URL, it SHALL add that URL to `links.threads` after any URLs already there, unless it is already listed or the list has 32 entries, and SHALL NOT remove or reorder existing entries. When it cannot tell the URL it SHALL write no thread for the current thread and SHALL NOT ask the user for one. It SHALL add a ticket to `links.tickets` only when the user named one, and the `links` it writes SHALL pass `goodflows change validate`. When the installed goodflows does not accept `links` in change.md, the skill SHALL add no `links` entries, SHALL keep any `links` already in the file unchanged, and SHALL tell the user to upgrade goodflows to record them. It SHALL NOT drop an existing entry that fails validate; it MAY replace an existing thread URL with that URL's normalized form, and SHALL report any other failing entry to the user.

### Requirement: gf-change-build pushes nothing while a question is held
While `.goodflows/build/<id>/held.md` has a `question` line, the gf-change-build skill SHALL NOT run ship, neither the first ship nor any ship in the verdict loop, so it pushes and uploads nothing. It SHALL end the run with the final report, which SHALL ask each held question and say that nothing was pushed because they are open, and that close's commit and the build's reports exist only in this checkout until the answers ship. It SHALL NOT offer to record review answers while a question is held. `not_verified` lines SHALL NOT hold a push, and neither SHALL a `question` line raised from a scenario that fails on the server but passes locally.

### Requirement: gf-change-build applies held answers in one push
When a person answers held questions after a run that held its push, the gf-change-build skill SHALL apply every answer given, remove those `question` lines, run verify, fix and close again, archiving when nothing is held, and SHALL then push the answers in one head. A question still unanswered SHALL hold again. Once the change is archived, an answer that changes a requirement or a `by: user` decision SHALL edit `goodflows/specs/` directly, with the person's answer as the approval. Before archiving, an answer that changes a `by: user` decision, a requirement or `qa-scenarios.md` SHALL still send the change back to `status: proposed` before any push, and SHALL discard the saved approved text so that the next approval is what the bars check compares against. That run SHALL end without verify, close or a push and say that the change waits on the person's approval; the run after the approval SHALL verify, close and push what changed since close's last commit.

### Requirement: A person can ship with questions held
When the person tells gf-change-build to ship with questions held, the skill SHALL ship as it would with no question held, keeping each open question in `held.md` and in `verification.md`'s `open` list. The instruction SHALL come from the request's prose and SHALL cover only the run that request starts, including its verdict loop, and only the questions open when it was given; a later question or a later run SHALL hold again.

### Requirement: gf-change-land shows a held build's questions
When gf-change-land runs gf-change-build and the build returns held, gf-change-land SHALL show the person the held questions and SHALL NOT run gf-change-build again until the person answers them or says to ship anyway.
