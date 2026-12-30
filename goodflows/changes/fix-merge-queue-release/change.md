---
format: goodflows-change/2
id: fix-merge-queue-release
size: project
door: two_way
capabilities: [merge-coordination, change-merge, amp-plugin]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-582c90f5-1710-4e77-85d9-a7b0cdccd634"]
goals:
  - {id: G1, text: "Describe the lease failures the Blood CLI actually returns."}
  - {id: G2, text: "Stop for review only when the current lease needs it."}
  - {id: G3, text: "Keep newly registered Amp watches through reload after cache damage."}
non_goals:
  - {id: N1, text: "Changing the CLI output, server protocol, queue order or valid cache format."}
anti_goals:
  - {id: A1, text: "Pushing on a lost lease or treating a notification as permission to merge."}
decisions:
  - id: D1
    question: Which lease messages govern callers?
    answer: Keep Blood's existing distinction between dedicated errors and ordinary HTTP failures.
    by: agent
    why: Restoring the former messages would change the CLI for existing callers.
    rejected: [Restore the Rust wording]
  - id: D2
    question: What identifies a review stop?
    answer: Only the dedicated heartbeat diagnostic for the active lease, including on retry and when read back later.
    by: agent
    why: An unrelated server response can quote the same words.
    rejected: [Search the whole output for needs_review]
  - id: D3
    question: What survives an invalid watch cache?
    answer: Warn and restart only the malformed store with an empty thread map. Preserve every valid store.
    by: agent
    why: An array cannot persist named thread keys. Guessing which thread owns damaged data risks waking the wrong agent.
    rejected: [Accept arrays, Stop all watches]
  - id: D4
    question: Does a slot_taken code outside a 409 name a taken slot?
    answer: No. Only a 409 gets the slot_taken message. Any other status that quotes slot_taken prints as a normal server error.
    by: agent
    why: "Found while building: acquire rewrote slot_taken under any status, so a 503 that quoted it read as contention instead of a server failure that gf-change-merge retries."
    rejected: [Rewrite slot_taken under any status]
  - id: D5
    question: What does a watch store do when its file exists but cannot be read?
    answer: The plugin leaves the path and its contents as they are and never writes there. It warns which store cannot be read and with which error code, without logging cache contents, and fails every save to that store. The watch tool says the registration could not be saved and names the path to fix, so the owner can register again, and it creates no GoodFlows webhook for that registration. Until the path can be read, deliveries for that store fail without waking a thread, so GoodFlows sends them again, and a load does not register that store's watches again.
    by: agent
    why: "Found while building: the requirement covered only invalid JSON, invalid containers and a missing file, and a directory at the path failed every later write, because a rename cannot replace a directory. Recovering by deleting whatever is at the path was not approved, so the plugin refuses to save instead of claiming a registration it cannot keep."
    rejected: [Delete and replace whatever is at the path]
  - id: D6
    question: Does a needs_review code outside a 409 name the review refusal?
    answer: No. Only a 409 heartbeat failure gets the review message. Any other status that quotes needs_review prints as a normal server error.
    by: agent
    why: "Found while building: the durable requirement already defines the review refusal as a 409, but heartbeat rewrote needs_review under any status, so a 503 that quoted it read as a review stop. This is the same gate D4 records for slot_taken."
    rejected: [Rewrite needs_review under any status]
left_to_builder:
  - How to parse errors and validate cache containers without changing valid data.
  - Warning wording that identifies the affected store and tells the owner to register again without exposing cached data.
  - How to test each requirement so breaking any Must scenario fails an automated test.
---

## Why

The merge queue handoff passed in two orbs, but a misleading failure can send a merge to review and a damaged cache can leave the waiting thread asleep.

## Context

GoodFlows CR #36 exposed these gaps and stale lease examples. Manual cleanup left an array where the plugin expected a thread map. Normal writes start with a map. The active webhook, orchestrator and change-type proposals do not supply behavior these fixes need.

## Approaches

One change lets the three fixes proceed in parallel and checks the installed skill and plugin together. Separate changes would require repeated integration of the generated bundle.
