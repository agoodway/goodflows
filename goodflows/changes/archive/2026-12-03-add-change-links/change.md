---
format: goodflows-change/1
id: add-change-links
status: archived
size: small
door: one_way
capabilities: [goodflows-changes, stored-changes]
depends_on: []
goals:
  - {id: G1, text: "A change's page in goodflows web links back to the threads that planned it and its ticket, because change.md carries links the server stores"}
  - {id: G2, text: "An author finds out that a change's links are malformed from goodflows change validate, before anything is sent to the server"}
non_goals:
  - {id: N1, text: "Making goodflows 0.12.0 and older accept links; a teammate on an older CLI fails validate on a change with links until they upgrade"}
  - {id: N2, text: "gf-change-build adding its build threads to a change's links; each workflow run's links already records them from Amp-Thread-ID trailers"}
  - {id: N3, text: "Any change to goodflows_web, which already stores links (add-stored-change-links)"}
anti_goals:
  - {id: A1, text: "A change.md whose links pass goodflows change validate but that the server stores as null"}
  - {id: A2, text: "A rejected thread URL, which may carry a token in its query or fragment, printed in any output"}
decisions:
  - id: D1
    question: Which links does change validate accept?
    answer: "Exactly the links a workflow run's upload check accepts: a mapping with only tickets and/or threads and at least one of them, each a list of 1 to 32 strings; tickets 1 to 64 bytes of printable ASCII other than a comma, unique ignoring ASCII case; threads https URLs already in normalized form, unique"
    by: user
    why: "Accepted recommendation: the server stores links only when they pass these rules and drops them silently otherwise, and the CLI already has the rule functions run uploads use, so the two cannot drift apart"
    rejected: [rules looser than the server's, rules stricter than the server's]
  - id: D2
    question: What does validate do with a links key that has no value?
    answer: Refuses it as an error, although the server treats it as absent
    by: user
    why: "Accepted recommendation: an empty key almost always means the author meant to fill it in, and deleting the line fixes it"
    rejected: [treat an empty links as absent]
  - id: D3
    question: Does change push check links in an archived change directory?
    answer: "Yes; push exits 1 and sends nothing when an archived change.md has links that validate would refuse"
    by: user
    why: "Accepted recommendation: push checks little else in an archived directory, and adding links to an archived change by hand is a likely way to link old changes, so without it that path drops bad links silently"
    rejected: [check archived directories only as today]
  - id: D4
    question: Does change show print a version's links?
    answer: "Yes; text output lists the tickets and thread URLs when the version has links and says nothing about links when it has none; --json already passes the server's links through"
    by: user
    why: "Accepted recommendation: it is the only way to confirm from the CLI what the server stored"
    rejected: [leave links to --json]
  - id: D5
    question: Does gf-change-write fill in links?
    answer: "Yes; when it writes a change it puts the current Amp thread's URL in links.threads, and adds a ticket to links.tickets only when the user named one"
    by: user
    why: "Accepted recommendation: the thread that runs gf-change-write is the planning thread the user wants to get back to, and links an author must remember to type are mostly missing"
    rejected: [leave links to the author]
  - id: D6
    question: How do errors refer to a rejected thread URL?
    answer: "By its position, such as links.threads[1], never by its text except as part of the suggested normalized form, which is printed since it never has a query, fragment or userinfo"
    by: user
    why: "Accepted recommendation: a URL is usually rejected for a query or fragment, where tokens live, and CI logs are shared; run links already warn about bad environment entries by position for the same reason"
    rejected: [echo the rejected URL in the error]
  - id: D7
    question: What does gf-change-write do with links when it revises an existing change from a new thread?
    answer: "Adds the new thread's URL after the URLs already listed, unless it is already listed or the list has 32 entries; it never removes or reorders entries"
    by: user
    why: "Accepted recommendation: every thread that shaped the change is worth getting back to"
    rejected: [replace the list with the current thread]
  - id: D8
    question: What does gf-change-write write when it cannot tell the current thread's URL, such as outside Amp?
    answer: No threads entry, and it does not ask the user for a URL
    by: user
    why: "Accepted recommendation: a guessed or pasted URL is the malformed input D1 exists to catch"
    rejected: [ask the user for the thread URL]
  - id: D9
    question: Does the goodflows agents guide document links?
    answer: "Yes; its goodflows-change/1 section lists links as the one optional front matter key, with D1's rules"
    by: agent
    why: "Agents learn the format from that guide, and it says today that change.md has exactly the twelve required keys"
    rejected: []
  - id: D10
    question: What does validate do with a ticket like 007, which the CLI's YAML reads as a string but the server's reads as an integer when unquoted?
    answer: "Refuses every ticket made only of digits with an optional sign and a leading zero, such as 007 or -01, quoted or not; a ticket the CLI's YAML reads as a number is refused too"
    by: user
    why: "The CLI's parser cannot tell a quoted value from an unquoted one, and goodflows_web reads unquoted 007 as the integer 7 and stores null (A1). A rule on the parsed value cannot miss a YAML form, and such tickets are rare"
    rejected: [scan the raw YAML so a quoted "007" stays valid, accept it and let the server drop it]
  - id: D11
    question: How is the gf-change-write requirement proven, when no harness runs a skill?
    answer: "A test checks that the shipped gf-change-write skill states each rule from D5, D7, D8 and D12, and one QA run of the skill scenarios is recorded in verification.md"
    by: agent
    why: "The repository's only skill tests check installed skill text; a check of the text plus a recorded run is what can be done without building a skill harness"
    rejected: [build a harness that runs the skill, leave the skill unproven]
  - id: D12
    question: What does gf-change-write do when the installed goodflows does not accept links yet?
    answer: "It adds no links, keeps any links already in change.md unchanged, and tells the user to upgrade goodflows to record them"
    by: agent
    why: "Repositories commit the skill, so a teammate on 0.12.0 can run it; writing links there makes the skill's own validate step fail with unknown field links, and the agent might stall or strip other fields"
    rejected: [write links anyway and let validate fail, strip existing links so validate passes]
  - id: D13
    question: May an error about links echo a key or a non-string value written inside links?
    answer: "No; errors name the position or the enclosing field, and the only text from inside links they print is a suggested normalized thread URL"
    by: agent
    why: "A pasted URL can end up as a mapping key or nested value, such as - https://h/x?t=a: b, and A2 forbids printing it; the run upload check already reports an unknown key on the enclosing object"
    rejected: [echo unknown keys as validate does for other fields]
  - id: D14
    question: What does gf-change-write do when links already in change.md fail validate?
    answer: "It never drops an entry; it may replace a thread URL with its normalized form, which is the same link, and reports any other failing entry to the user"
    by: agent
    why: "D7 says it never removes entries, and its own validate step must pass; the normalized form is the only fix that cannot change which thread a link points to"
    rejected: [drop failing entries, leave them and stop]
  - id: D15
    question: Which YAML decides whether a ticket reads as a number?
    answer: "goodflows's own YAML 1.2 parser, the one change validate reads change.md with; it reads unquoted 291 and 0x1F as numbers, and unquoted 1_000, 12:30 and yes as strings"
    by: agent
    why: "Found while building: the requirement said a ticket that YAML reads as a number, without saying which YAML, and YAML 1.1 parsers read 1_000 and 12:30 as numbers too. D10's answer names the CLI's YAML, so the requirement now names it"
    rejected: [name YAML 1.1's number forms as well]
  - id: D16
    question: Does printable ASCII in a ticket include the space?
    answer: "No; a ticket is printable ASCII other than a space or a comma, the `!` to `~` range the upload check accepts"
    by: agent
    why: "Found while building: the requirement said printable ASCII other than a comma, which reads as allowing a space, but D1 says exactly the upload check's rules, and that check, the guide and the skill refuse a space. The requirement now says so"
    rejected: [allow a space in a ticket]
left_to_builder:
  - "The wording of every new error, with the bar that each names the field and position at fault and what to do next: an unquoted integer in tickets says to quote it, a leading-zero all-digit ticket says quoting does not help, and a thread URL that has a normalized form says to write that form. A non-integer number such as 1.5 keeps failing with today's unreadable front matter error."
  - "Whether validate reuses the run upload check in reporting::run_contract or builds on crate::links directly, as long as both apply the same rules."
  - "How gf-change-write finds the current thread's URL, as long as it is the thread the user is planning in, read the way run links read the Amp session (AMP_CURRENT_THREAD_ID, then AMP_THREAD_ID, under AMP_URL's origin), never a subagent's or parent thread's, and passes D1."
  - "How gf-change-write turns a ticket the user named into a links.tickets entry, as long as it writes the ticket ID, such as GOO-291, never a tracker URL, and skips with a note to the user any ticket that fails D1."
  - "How gf-change-write tells whether the installed goodflows accepts links, as long as goodflows 0.12.0 and older count as not accepting them and the check never makes the skill's own validate step fail."
  - "Where and how change show's text output lays out the links."
  - "How each requirement is tested, with the bar that breaking the behavior of any Must scenario fails an automated test, except the gf-change-write scenarios, which D11 covers."
---

## Why

The user wants to get back to a change's planning thread and ticket from the change's page in goodflows web. goodflows_web's `add-stored-change-links` (CR 24, merged at 4be8ef0) reads, stores and shows `links` from change.md. Nothing reaches it yet, because `goodflows change validate` refuses `links` as an unknown field.

## Context

The `goodflows-change/1` front matter has twelve required keys, and `change validate` reports any other key as unknown. Push sends each file's exact text, so it cannot fix a value on the author's behalf.

The run links rules already exist in this repo: `crate::links` (`valid_ticket`, `thread_url`, `normalized_thread_url`, `MAX_ENTRIES`) and the upload check for a run record's `links` in `reporting::run_contract`. goodflows_web uses the same rules. Hand-typed thread URLs are the main risk: a query, a fragment, an uppercase host, `:443` or a missing path fails them, and YAML reads an unquoted ticket such as `291` as a number.

No durable spec covers the change format or `change validate`; the format is described in the `goodflows agents` guide and the gf-change-write skill. This change starts the `goodflows-changes` capability for them, and keeps push and show in `stored-changes`. No active change touches either capability.

## Approaches

Strict validation (picked): validate applies the run links rules exactly and the author edits the file by hand; D1, D3 and D6 hold the details.

`change validate --fix` rewriting thread URLs in place. Less typing, but a read-only check would start editing files, the rewrite would have to keep the YAML's comments and quoting, and it adds a public flag. Rejected as more than one hand edit is worth.

Warnings only. Validate exits 0 and push still sends a `links` the server drops. Dropped because it defeats the reason for the change.
