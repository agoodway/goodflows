## ADDED Requirements

### Requirement: gf-change-write checks late additions for excess once
Refs: D1, D2, D7, D9, G1, A1, A2
After it applies the person's answers to the check questions, or finds it has none to ask, and before the handover, gf-change-write SHALL run the over-spec check once more when text was added or rewritten since the first over-spec check started. That pass SHALL propose cuts only to the added or rewritten text, not to the rest of a line that holds it. gf-change-write SHALL apply its cuts without asking the person, SHALL keep the behavior that the person or the builder check settled, and SHALL keep a line whose finding needs the person's view and name it in the handover. It SHALL NOT run the builder check again before the handover. Edits the person asks for in reply to the handover SHALL NOT start another check. When the pass fails, or the agent cannot tell what was added, it SHALL hand over and say that the late additions were not checked.

### Requirement: The checks keep what the person agreed to
Refs: D3, D8, G2
The over-spec check SHALL treat every goal, non-goal, anti-goal and `by: user` decision as agreed with the person, and SHALL NOT propose to move or delete one. When such a line and another line say the same, it SHALL propose the cut for the other line, or, when the person agreed to both, SHALL report the overlap with no cut. gf-change-write SHALL keep both lines of such an overlap unless the person says to drop one, and SHALL name it in the handover. Requirement text that states the behavior an agreed line calls for does not repeat that line; text that repeats its reasoning does. gf-change-write SHALL NOT remove an agreed line, or change what it says, on a finding of any check unless the person says so.

### Requirement: gf-change-write explains the warnings that remain
Refs: D5, D10, G3, A1
gf-change-write SHALL treat the warnings of `goodflows change validate` as advice: it SHALL NOT cut or shorten text only to silence one, and a warning SHALL NOT hold the handover. The handover SHALL list each warning that remains, with why it stands. The skill's own rules on a change's size and on `left_to_builder` SHALL still apply where validate only warns.
