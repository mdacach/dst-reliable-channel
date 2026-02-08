# Problems Log: Fault Injection

Track unforeseen issues discovered during implementation.

---

## Problem: Jitter windows didn't overlap, preventing reordering
**Category:** design-flaw
**Phase:** Phase 3 (discovered via test)

### Description
The initial jitter implementation advanced the clock by `JITTER_RANGE` after each message, meaning each message's jitter window (`clock+1..=clock+JITTER_RANGE`) was entirely disjoint from the next. Since the sender produces one `Data` message per `SendRequest`, messages were always delivered in order despite jitter being enabled.

### Solution/Workaround
Changed to advance the clock by 1 per message (instead of by `JITTER_RANGE`), and sample timestamps from `clock + 0..JITTER_RANGE`. This makes successive messages' jitter windows overlap, producing realistic reordering.

### Lesson
When designing timestamp jitter, think about the relationship between clock advancement rate and jitter window size. If the clock jumps by more than the window size between messages, windows can't overlap and reordering is impossible.
