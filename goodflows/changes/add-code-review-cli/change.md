---
format: goodflows-change/2
id: add-code-review-cli
size: project
door: one_way
capabilities: [config-layers, file-schemas, change-requests, code-reviews]
depends_on: []
links:
  threads: ["https://ampcode.com/threads/T-46d802dc-b524-43c6-9d06-d4a2b0e6c890", "https://ampcode.com/threads/T-28cfbc02-0f9e-4804-bf3c-18893cb910be"]
goals:
  - {id: G1, text: "Projects can share review preferences using the GoodFlows configuration they already maintain."}
  - {id: G2, text: "Any reviewer can prepare and check a Web-compatible review offline with GoodFlows alone."}
  - {id: G3, text: "Publish and retrieve permanent review evidence for the exact code reviewed, even after the branch moves."}
non_goals:
  - {id: N1, text: "Running reviewers, choosing the trusted review base, saving their local history and reporting from builds belong to add-self-contained-review."}
  - {id: N2, text: "Changing Web, human review answers, merge policy or verdicts."}
anti_goals:
  - {id: A1, text: "Claiming a dirty or historical review ran on the current clean head."}
  - {id: A2, text: "Duplicating a review after a lost reply or exposing private evidence through diagnostics."}
decisions:
  - {id: D1, question: "Where do projects set preferences?", answer: "Use optional project-wide [code_review] settings and per-role overrides in the existing config layers. Keep qualitative guidance in REVIEW.md and spending permission outside the repository.", by: user, why: "Accepted recommendation: projects already have shared, repository and developer overrides.", rejected: ["require .goodstack.toml", "another config file"]}
  - {id: D2, question: "What can projects tune?", answer: "Expose provider and model order, effort, role preferences, cross-vendor preference, fallback, timeout and parallelism. Check structure offline and leave availability to the runner.", by: user, why: "Accepted recommendation: the same project runs in different harnesses with different models.", rejected: ["fixed model catalog", "require a provider to validate"]}
  - {id: D3, question: "How does a reviewer prepare a document?", answer: "Expose code-review/1 through schema list, schema show and offline cr validate. Apply the complete Web contract before upload too, without truncation.", by: user, why: "Accepted recommendation: a downstream reviewer needs no Web checkout or credentials to check its output.", rejected: ["server-only checks"]}
  - {id: D4, question: "How does validation recognize reviews?", answer: "Use explicit .json paths and the code_review kind. Leave no-argument discovery unchanged.", by: agent, why: "Scanning saved review history would change unrelated validation runs.", rejected: ["scan .goodflows recursively"]}
  - {id: D5, question: "Which commands exchange evidence?", answer: "Add cr code-reviews upload, list and show with normal CR selection and output conventions. Send the supplied identity, commit, dirty flag and judgment unchanged.", by: user, why: "Accepted recommendation: cr review already reads a human review packet. A later upload must not change what the reviewer saw.", rejected: ["reuse cr review", "stamp HEAD on upload"]}
  - {id: D6, question: "How do interrupted uploads recover?", answer: "Check the original ID before retrying a transient failure. Respect server delays, stop on permanent failure and make at most three submission attempts with the same document.", by: user, why: "Accepted recommendation: Web may have stored the review before the reply was lost.", rejected: ["mint another ID", "retry every failure"]}
  - {id: D7, question: "What proves an ambiguous upload succeeded?", answer: "Compare every submitted field with the full record, accounting for the omitted format and server metadata. Stop if reconciliation fails or cannot prove equality or absence.", by: agent, why: "A concurrent writer could use the same ID for other content.", rejected: ["match on ID alone"]}
  - {id: D8, question: "What may diagnostics reveal?", answer: "Report safe field locations, status and recognized causes without echoing documents, unknown keys or raw server bodies. Make full evidence an explicit read.", by: agent, why: "A server or proxy can repeat private input even when the document fails validation.", rejected: ["quote bounded response bodies"]}
  - {id: D9, question: "How do scripts distinguish results?", answer: "Use code_review_uploaded, code_reviews and code_review events with the CR number and respectively a summary, summary list or full record. Preserve server redactions and freshness.", by: agent, why: "A script can reconcile by ID without dumping findings into upload logs.", rejected: ["print the report on upload"]}
  - {id: D10, question: "How are ambiguous preferences handled?", answer: "Require nonempty ordered lists with distinct, nonblank entries. With configured fallback, require at least one global provider or model constraint after merging.", by: agent, why: "An empty restriction must not silently permit every provider.", rejected: ["interpret empty as automatic"]}
  - {id: D11, question: "What if Web asks for a long wait?", answer: "Allow up to ten seconds per recovery wait. Stop rather than retry early for longer delays. Default to one second without valid guidance.", by: agent, why: "This keeps the existing wait bound without ignoring the server's requested delay.", rejected: ["unbounded waits", "shorten long delays"]}
  - {id: D12, question: "Does a missing review prove the upload can be retried?", answer: "After a recovery GET returns 404, require a successful collection read without the ID before retrying. Check direct upload replies against the input too.", by: agent, why: "Web uses the same 404 for a missing project, change request or record. A successful HTTP response alone cannot identify what was stored.", rejected: ["retry on any 404", "accept any 2xx"]}
left_to_builder:
  - "Provide the verification driver with a credential-free offline invocation and fault injection confined to the run's own loopback server. Capture no keys or evidence bodies in proxy logs."
  - "Choose the parser and transport within the document limits. Keep unrelated request limits intact."
  - "Choose error wording. Name the input or state at fault and what to do next."
  - "Choose how to test each requirement. Breaking any Must scenario must fail an automated test."
---

## Why

A downstream project needs to tell a reviewer which models it prefers and keep a record of what they reviewed. A reviewer may run before the change request has a head or find a problem that the next commit fixes.

## Context

GoodFlows Web accepts immutable code-review/1 records. It computes covers_head when reading them. The CLI currently rejects unknown config sections and caps the encoded project request at 1 MiB, below Web's 2 MiB review body limit. Projects must upgrade their CLI before adding the optional table. Existing configurations need no migration.

## Approaches

A skill alone would have to duplicate Web validation and recovery. A CLI that runs models would tie the command to provider tooling. We chose a CLI contract first, followed by a bundled skill that owns review judgment and automatic reporting. Neither requires the pending verification or change-type work.
