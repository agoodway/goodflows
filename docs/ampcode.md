# Using goodflows in Ampcode orbs

## Set up the orb

Commit `goodflows.toml` at the repository root. Add an executable `.agents/setup` that installs a [release archive](install.md#release-archives) into `/usr/local/bin`, plus any toolchains the jobs need. Orbs already have Git, Node.js, Python, `gh`, and `amp`.

Tell the agent to run goodflows from `AGENTS.md`:

```markdown
## Checks

Run `goodflows` from the repository root before finishing.
`goodflows --json=summary` prints JSON Lines. The final `summary` event has `success`.
Fix failures and rerun until `success` is true.
```

Ampcode snapshots the disk after setup succeeds. After you change `.agents/setup`, run `amp projects snapshots delete <project>` so the next thread installs again.

## Warm caches in setup

Jobs that declare [caches](../README.md#caches) can warm them from `.agents/setup`, after it installs goodflows, the toolchains and dependencies:

```toml
[[workflows.orb-setup.jobs]]
name = "plt"
command = "mix dialyzer --plt"

[[workflows.orb-setup.jobs.caches]]
name = "plts"
paths = ["priv/plts"]
key.files = [".tool-versions", "mix.lock"]
```

```bash
goodflows run orb-setup
```

When the main workflow's job declares the same cache, both share entries. The first orb restores the PLT from the remote store when CI already built it. A later setup over a snapshot finds the PLT present and keeps it.

Give orbs a long-lived read-only `ck_` key bound to the default branch. Mint it with an `sk_` key:

```bash
curl -sS -X POST "$GOODFLOWS_URL/api/v1/projects/<project>/cache-keys" \
  -H "Authorization: Bearer $GOODFLOWS_API_KEY" -H "Content-Type: application/json" \
  -d '{"access":"read","ttl_seconds":null,"scope":"main","name":"orbs"}'
```

Store the returned token as the Amp project secret `GOODFLOWS_CACHE_KEY`, and let CI on the default branch write the caches. Setup receives project secrets and snapshots are shared with project members, so a writable key in an orb would let any thread's experimental code save into the default branch's caches. An orb on a feature branch still reads the default branch's entries.

The local store also ends up in the snapshot, which keeps each cache twice. Skip it in orbs with a profile, and run `goodflows run orb-setup --env orb`:

```toml
[environments.orb.cache]
local = false
```

Leave `parallelism` unset so goodflows uses the orb's CPU count. The Linux release binary links against Debian 12's glibc, which the orbs have.

## Amp palette plugin

[`.amp/plugins/goodflows.ts`](../.amp/plugins/goodflows.ts) adds two palette commands, GoodFlows: Run and GoodFlows: Cancel, and two agent tools. Run executes the default workflow, or asks you to pick one, and sends failures to the agent. Cancel stops the goodflows process.

The plugin also gives the agent a `goodflows_watch_change_request` tool. When a change request is handed off for review, the agent calls it and ends its turn. The tool registers an Amp webhook owned by that thread and runs `goodflows cr webhooks add` with its URL, so the GoodFlows server POSTs the change request's `answer_recorded`, `task_created`, `verdict_changed`, `merge_queue_ready`, `merge_queue_removed`, `question_answered` and `merge_approved` events to it. One thread can watch several change requests, all through its one URL. Each event wakes the thread with one message saying the change request changed and naming it, who acted and the answer, task or verdict; a `verdict_changed` event whose verdict did not move, such as one sent after a push, appends nothing to the thread. The message tells the agent to check `cr review` first and, while items are still unanswered, to end its turn and wait for the next event. A merge queue event instead names the queue entry, head and target branch, with the claim deadline of a ready turn or the reason of a removal, and tells the agent to check the current queue status through the gf-change-merge skill: to claim a ready turn only for a merge it is authorized to make and that is still eligible, and to report a confirmed removal without rejoining the queue. The event itself never grants permission to merge. A `question_answered` or `merge_approved` event tells the agent to read the recorded decision with `goodflows cr questions` or `goodflows cr merge-approval`, then continue as gf-change-build when its build is held on a question, and as gf-change-land otherwise; the event itself decides nothing. A redelivered event is appended once. When a load finds more missed events than it lists one by one, or finds events lost to retention, its one resync message also tells an agent holding an authorized merge of that change request to check its queue status through gf-change-merge.

The plugin records each thread's watches in its cache directory. When it loads, it registers each watching thread's Amp webhook again. For each change request that is not merged or closed, it lists the change request's webhooks and runs `cr webhooks add` again only when the thread's webhook is still there, with the types it has on the server now. So a webhook disabled by a key rotation comes back once the orb has a new `sk_` key, while a webhook you deleted with `cr webhooks delete` or narrowed with `cr webhooks add` stays as you left it. A 404, or a 422 about the change request, the types or the URL, ends that watch; any other failure, such as the project's limit of 100 webhooks, is logged and tried again on the next load. A change request's record is dropped once it has been merged or closed for more than 7 days, counted from the first load that saw it so.

Losing the plugin's cache directory, as in a new orb, loses the watches: the agent calls the tool again for each change request still under review. Webhooks need an Orb thread, a server with change request webhooks, and an `sk_` key in the orb.

The second tool, `goodflows_watch_change`, wakes the thread waiting on a change's approval. `gf-change-write` calls it at handover and `gf-change-build` when it hands a revision back, each with the change id and the version awaiting review. The tool registers a second Amp webhook owned by the thread and runs `goodflows cr webhooks add --all` for `change_state_changed`, `change_pushed` and `change_deleted`, so one project webhook per thread carries every change it watches. Watching the same version again changes nothing, a newer version replaces the older watch of that change only, and an older version leaves the newer watch in place.

A delivery is only a hint. The plugin ignores malformed events and events about changes the thread does not watch, then reads the change from GoodFlows with `goodflows change show` and `goodflows change moves`. It wakes the thread once, with a message naming the change and version and no event text, only when a person's move is the change's newest, the change is still `ready_for_agent`, and the watched version is both its latest and its approved version. A draft change request closed for edits returns the old approval with cause `change_request` and wakes no one. When GoodFlows holds a newer version, the thread gets one notice naming both versions, and only a new handoff watches the new version. A change returned to the backlog, abandoned, deleted, or already in progress, in review or done ends its watch without a message. The thread's project webhook is deleted once it watches no change; a failed delete is logged and tried again on the next load.

The plugin keeps pending change watches in its cache directory too. It checks each one right after the tool registers it and again at every load, with the same rules, so an approval made before registration or while the plugin was not loaded still wakes the thread once. A failed read or append leaves the watch pending for the next delivery or load. The plugin does not poll. When the tool's first check already ends the watch, as for an approval made before the call or a change already in progress, its result says the change is not watched, why, and what to do next.

Losing the plugin's cache directory, as in a new orb, loses the change watches without a message, and nothing wakes the thread. Calling `goodflows_watch_change` again for a version still awaiting review is always safe, so `gf-change-write` and `gf-change-build` call it again when their thread resumes while the version they handed off still waits for approval.

The plugin is built into the goodflows binary, so it matches the goodflows you run. `goodflows skills install --harness amp`, or `goodflows skills install` run inside Amp, writes it to `.amp/plugins/goodflows.ts` along with the skills. An install for any other harness, or with no harness detected, does not write it. After upgrading goodflows, `goodflows skills update` rewrites the plugin when the repository already has `.amp/plugins/goodflows.ts`, and never creates it. Both commands replace local edits to the file. To keep your own plugin, give it another file name. Then run `plugins: reload`.

Commit `.amp/plugins/goodflows.ts` like the installed skills. Amp loads project plugins from the checkout, so a new orb has the plugin only if it is committed.

If you copied the plugin to `~/.config/amp/plugins/goodflows.ts` by hand before, delete that copy. Otherwise Amp loads two copies, and both register the same tool and webhook handler. The skills commands never read or write `~/.config/amp/plugins/`.
