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

### Requirement: Change request skills ask for intent set approval only when the verdict lists it
The gf-change-build and gf-change-land skills SHALL ask a person to approve an intent set only when the change request's verdict lists a `scenario_set_approval` reason, and SHALL report the upload's `change_approval` answer instead. The gf-change-write skill SHALL tell the person that approving the change also approves its intent set when the uploaded set matches the approved change's `qa-scenarios.md`, and that gf-change-land asks for set approval only when the verdict still lists it.

### Requirement: A build that only adds a covering scenario keeps the change approved
The gf-change-build skill SHALL allow a build to add a scenario to `qa-scenarios.md` that covers a requirement already in the delta, when no existing scenario is removed, demoted or reworded. The change SHALL stay `approved`, the edit SHALL be recorded as a `by: agent` decision whose `why` starts with "Found while building:", and the ship step SHALL upload the new set with `goodflows cr scenarios upload`, which pushes the change and asks for approval from it. The gf-change-write skill's rule for later edits to an approved change SHALL state the same exception, and the `goodflows agents` guide SHALL describe it where it describes build edits.
