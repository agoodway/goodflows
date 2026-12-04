## ADDED Requirements

### Requirement: A 401 points at a different key in ~/.env
Refs: D1, D2, D3, D4, D5, G1, A1
When a command that uses the change request API client gets `401` from the GoodFlows API and `$HOME/.env`, read as D5 says, assigns the `token_env` variable a non-empty value that differs from the key the command sent, the failure SHALL carry a hint that names the variable, says `~/.env` holds a different key, and names `amp orb restart-processes` and `source ~/.env`. With `--json` the hint SHALL be the `error` event's `hint` field; text output SHALL print it on a `Hint:` line after the error. The error message, the exit code and the error event's `code` SHALL stay as they are without the hint. Any other status, the same key, no non-empty assignment, an unset `HOME` or an unreadable file SHALL add no hint. Neither key SHALL appear in the output.
