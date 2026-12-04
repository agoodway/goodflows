## ADDED Requirements

### Requirement: change validate accepts links under the run links rules
Refs: D1, D2, D10, D15, D16, G2, A1
`goodflows change validate` SHALL accept `links` as an optional key of `change.md`'s front matter, and SHALL report an error, exiting 1, unless `links` is absent or is a mapping with only the keys `tickets` and `threads`, at least one of them, where each present key is a list of 1 to 32 strings; each ticket is 1 to 64 bytes of printable ASCII other than a space or `,` and no two tickets are equal ignoring ASCII case; each thread is an `https` URL that the run links rules accept and that is already in their normalized form, and no thread is listed twice. A `links` key with no value SHALL be an error, and so SHALL a ticket that goodflows's YAML 1.2 parser reads as a number, such as `291` or `0x1F`, and a ticket made only of digits with an optional `+` or `-` and a leading zero, such as `007` or `-01`, whether quoted or not. Every `links` that validate accepts SHALL pass the upload check for a workflow run record's `links`, and every `links` that check refuses SHALL be an error.

### Requirement: Thread URL errors give the fix and never the rejected URL
Refs: D6, D13, G2, A2
An error about a thread in `links` SHALL name it by its position, such as `links.threads[1]`, and SHALL NOT include the rejected text in text or `--json` output except as part of its normalized form. No error about `links` SHALL include a key or value written inside `links`, other than that normalized form. When the rejected URL has a normalized form under the run links rules, the error SHALL include that form.

### Requirement: The agents guide documents links
Refs: D9
The `goodflows-change/1` section of `goodflows agents` SHALL describe `links` as the one optional front matter key of `change.md` and SHALL state the rules validate applies to it.

### Requirement: gf-change-write records its planning thread in links
Refs: D5, D7, D8, D11, D12, D14, G1
When the gf-change-write skill writes or revises a change and can tell the current Amp thread's URL, it SHALL add that URL to `links.threads` after any URLs already there, unless it is already listed or the list has 32 entries, and SHALL NOT remove or reorder existing entries. When it cannot tell the URL it SHALL write no thread for the current thread and SHALL NOT ask the user for one. It SHALL add a ticket to `links.tickets` only when the user named one, and the `links` it writes SHALL pass `goodflows change validate`. When the installed goodflows does not accept `links` in change.md, the skill SHALL add no `links` entries, SHALL keep any `links` already in the file unchanged, and SHALL tell the user to upgrade goodflows to record them. It SHALL NOT drop an existing entry that fails validate; it MAY replace an existing thread URL with that URL's normalized form, and SHALL report any other failing entry to the user.
