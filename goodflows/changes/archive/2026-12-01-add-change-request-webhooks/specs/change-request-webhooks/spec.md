## ADDED Requirements

### Requirement: cr webhooks add registers the URL read from stdin
Refs: U1, U7, D1, D2, D3, D4, D12, G2, A1
`goodflows cr webhooks add` SHALL read the webhook URL from stdin, trim surrounding whitespace, and send one `POST .../webhooks` with `{"url", "change_request", "types"}`. `change_request` SHALL be `--number`, else the current branch's draft or open change request, or null with `--all`. `types` SHALL be the `--type` values in the order given, `[]` when none is given. Empty stdin, stdin with more than one non-empty line, stdin that is not UTF-8 or longer than 64 KiB, or stdin that is a terminal SHALL exit 2 and send nothing, and a terminal SHALL be refused before anything is read. The CLI SHALL NOT check the URL or the types, and SHALL show the server's error, such as a `422`, as for any command, with every occurrence of the URL replaced by a fixed placeholder.

### Requirement: cr webhooks list shows a change request's webhooks
Refs: U1, D1, D4, D18, G2
`goodflows cr webhooks list` SHALL send `GET .../webhooks?change_request=<N>` for `--number` or the current branch's change request, and `GET .../webhooks` with no query under `--all`. `--all` with `--number` SHALL exit 2 and send nothing. A response whose `data` is not a list SHALL exit 1.

### Requirement: cr webhooks delete removes one webhook
Refs: U1, D1, G2
`goodflows cr webhooks delete <ID>` SHALL send `DELETE .../webhooks/<ID>`, with the id escaped as a path segment, and exit 0 on `204`. It SHALL NOT look up a change request.

### Requirement: Webhook output never shows a URL
Refs: D1, A1
`cr webhooks add` and `delete` SHALL print one `webhook` event (`action` `add` or `delete`, and `webhook`, the server's object, or for delete `{"id"}`) and `list` one `webhooks` event with `webhooks`, the server's list, each object without any `url` field even when a server sends one. Text output SHALL show each webhook's id, change request, types, URL host, state, disabled reason and last delivery, and never the URL.
