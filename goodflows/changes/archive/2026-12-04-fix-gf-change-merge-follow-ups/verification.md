---
format: goodflows-verification/1
change: fix-gf-change-merge-follow-ups
base: 7e119d6bbdab6d37aff91fc2fee4f5af9cd1a96f
deltas:
  "change-merge": 8a8d14d209437af3d1d7cb2949142f12259afba7f83198032798bbe43e3bff68
files:
  "skills/gf-change-merge/SKILL.md": dd871897b8c4d125938e2f48d268d6e7e4c72211213333ee3284f251b1f9daf1
open: []
---

Verified by reading the skill as an agent that follows it literally, in two rounds: spec to code, code to spec, and decisions and bars. The repair made the target check match the exact remote ref, named who acts at each new stop, kept older-shape `kept.json` and `resolution.json` files instead of deleting them, and reapplied an older resolution only when it still matches. The full check gate passed: fmt, clippy, test and doc. The first gate run failed on `sprite::explicit_cancel_targets_only_the_named_run` (a 60 s timing test). The rerun passed, and this change touches no Rust code. The scenarios are driven at the pushed head through verify-goodflows-cli.
