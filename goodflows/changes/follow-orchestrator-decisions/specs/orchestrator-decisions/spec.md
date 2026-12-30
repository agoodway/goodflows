## ADDED Requirements

### Requirement: cr questions lists a change request's questions
Refs: D7, G1
`goodflows cr questions` SHALL send `GET change-requests/<N>/questions` and print one `change_request_questions` event with `number` and `questions`, the response's `data` in its order. Text output SHALL escape server text as the change-requests capability specifies. `-n` SHALL be accepted before or after the subcommands of `cr questions` and `cr merge-approval`, with the default `cr tasks` uses.

### Requirement: cr questions add posts one question
Refs: D2, D7, D32, G1
`goodflows cr questions add <QUESTION>` SHALL send `POST change-requests/<N>/questions` with `question`, and `recommendation` and `risk` only when `--recommendation` and `--risk ordinary|risky` are given. It SHALL print one `change_request_question` event with `number` and `question`, the response's `data`, and exit 0, also when the server returns a question it already had. A `<QUESTION>` that starts with `-` SHALL be a usage error with exit 2, sent nowhere.

### Requirement: cr questions answer records one answer
Refs: D5, D7, D32, G1
`goodflows cr questions answer <QUESTION_ID> <ANSWER>` SHALL send `POST change-requests/<N>/questions/<QUESTION_ID>/answer` with `answer`, and `note` only when `--note` is given. It SHALL print one `change_request_question` event with `number` and `question`, the response's `data`, and exit 0, also when the server returns the same answer it already had. An `<ANSWER>` that starts with `-` SHALL be a usage error with exit 2, sent nowhere.

### Requirement: cr merge-approval reads the recorded merge approval
Refs: D4, D7, G2
`goodflows cr merge-approval` SHALL send `GET change-requests/<N>/merge-approval` and print one `change_request_merge_approval` event with `number` and `merge_approval`, the response's `data`, which is null when there is none. It SHALL exit 0 in both cases.

### Requirement: cr merge-approval record records the orchestrator's yes
Refs: D8, G2
`goodflows cr merge-approval record` SHALL send `POST change-requests/<N>/merge-approval` with a JSON object that holds `note` only when `--note` is given, print one `change_request_merge_approval` event with `number` and `merge_approval`, the response's `data`, and exit 0, also when an approval was already stored.

### Requirement: Refused decisions name their reason
Refs: D7, D11
When the server refuses a command of this capability, goodflows SHALL exit 1 with a message that names the server's error code, such as `orchestrator_forbidden`, `not_orchestrator`, `already_answered` or `too_many_questions`. When the change request exists and the server has no such route, the message SHALL say the GoodFlows server is older than the command needs.
