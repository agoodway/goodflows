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

[`.amp/plugins/goodflows.ts`](../.amp/plugins/goodflows.ts) adds two palette commands, GoodFlows: Run and GoodFlows: Cancel, and one agent tool. Run executes the default workflow, or asks you to pick one, and sends failures to the agent. Cancel stops the goodflows process.

The plugin also gives the agent a `goodflows_watch_change_request` tool. When a change request is handed off for review, the agent calls it and ends its turn. The tool registers an Amp webhook owned by that thread and runs `goodflows cr webhooks add` with its URL, so the GoodFlows server POSTs the change request's `answer_recorded`, `task_created`, `verdict_changed`, `merge_queue_ready` and `merge_queue_removed` events to it. One thread can watch several change requests, all through its one URL. Each event wakes the thread with one message saying the change request changed and naming it, who acted and the answer, task or verdict; a `verdict_changed` event whose verdict did not move, such as one sent after a push, appends nothing to the thread. The message tells the agent to check `cr review` first and, while items are still unanswered, to end its turn and wait for the next event. A merge queue event instead names the queue entry, head and target branch, with the claim deadline of a ready turn or the reason of a removal, and tells the agent to check the current queue status through the gf-change-merge skill: to claim a ready turn only for a merge it is authorized to make and that is still eligible, and to report a confirmed removal without rejoining the queue. The event itself never grants permission to merge. A redelivered event is appended once. When a load finds more missed events than it lists one by one, or finds events lost to retention, its one resync message also tells an agent holding an authorized merge of that change request to check its queue status through gf-change-merge.

The plugin records each thread's watches in its cache directory. When it loads, it registers each watching thread's Amp webhook again. For each change request that is not merged or closed, it lists the change request's webhooks and runs `cr webhooks add` again only when the thread's webhook is still there, with the types it has on the server now. So a webhook disabled by a key rotation comes back once the orb has a new `sk_` key, while a webhook you deleted with `cr webhooks delete` or narrowed with `cr webhooks add` stays as you left it. A 404, or a 422 about the change request, the types or the URL, ends that watch; any other failure, such as the project's limit of 100 webhooks, is logged and tried again on the next load. A change request's record is dropped once it has been merged or closed for more than 7 days, counted from the first load that saw it so.

Losing the plugin's cache directory, as in a new orb, loses the watches: the agent calls the tool again for each change request still under review. Webhooks need an Orb thread, a server with change request webhooks, and an `sk_` key in the orb.

The plugin is built into the goodflows binary, so it matches the goodflows you run. `goodflows skills install --harness amp`, or `goodflows skills install` run inside Amp, writes it to `.amp/plugins/goodflows.ts` along with the skills. An install for any other harness, or with no harness detected, does not write it. After upgrading goodflows, `goodflows skills update` rewrites the plugin when the repository already has `.amp/plugins/goodflows.ts`, and never creates it. Both commands replace local edits to the file. To keep your own plugin, give it another file name. Then run `plugins: reload`.

Commit `.amp/plugins/goodflows.ts` like the installed skills. Amp loads project plugins from the checkout, so a new orb has the plugin only if it is committed.

If you copied the plugin to `~/.config/amp/plugins/goodflows.ts` by hand before, delete that copy. Otherwise Amp loads two copies, and both register the same tool and webhook handler. The skills commands never read or write `~/.config/amp/plugins/`.
