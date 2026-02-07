# Retrospective: State Machine Architecture + Simulator + Outgoing Messages

**Completed:** 2026-02-07
**Duration:** Single session

## Summary
Built a minimal state machine framework from scratch: a `StateMachine` trait, `Message` enum, `Simulator` with FIFO event queue, and outgoing message support with error handling. Three specs were written, iterated, planned, and implemented sequentially.

## What Went Well
- The spec → iterate → plan → implement workflow caught design issues early (e.g., ownership-transfer vs `&mut self` conflict was resolved during spec iteration, not during coding)
- Zero problems logged across all three implementations — specs were thorough enough that no surprises arose
- Each feature built cleanly on the previous one with no rework
- Iterative Q&A kept scope tight and decisions explicit

## What Could Improve
- The state-machine-architecture spec went through an unnecessary back-and-forth on enum vs struct state representation — the user changed their mind after implementation. Starting with "what's the simplest thing" would have avoided this
- The simulator spec initially said "priority queue" when FIFO was actually intended — imprecise terminology in early drafts wastes iteration rounds
- Three separate specs for what amounted to ~80 lines of code was heavy on process. For a project this small, a single combined spec might have been more efficient

## Lessons Learned

### For Future Specs
- Ask about error handling strategy early — it was deferred in the simulator spec and then had to be introduced as part of outgoing messages, touching the trait signature
- When the spec says "returns nothing," clarify whether that means no return value or no side-effects — these are different things and caused confusion with the ownership model
- Include the trait signature in the spec from the start, not just a description of it

### For Future Plans
- For very small implementations (single file, <50 lines), a single-phase plan is sufficient — splitting into multiple phases adds overhead without benefit
- Breaking trait changes should be done in one phase that includes updating all impls, not split across phases

### Rust-Specific
- `Rc<Cell<u32>>` is the right choice for test-observable state in single-threaded code — no need for `Arc<AtomicU32>`
- Clippy enforces `Default` impl when `new()` takes no arguments — plan for this
- Changing a trait signature is a safe refactor in Rust — the compiler catches every impl that needs updating

## Problems Summary

| Category | Count | Key Insight |
|----------|-------|-------------|
| All | 0 | Thorough spec iteration prevented implementation problems |

## Recommendations
- For future features on this project, consider whether the feature is large enough to warrant its own spec or if it can be folded into an existing one
- The `StateMachine` trait is likely to keep evolving — expect breaking changes and plan test helpers (like `Counter`, `Relay`, `Failing`) to be updated each time
- Consider adding a `Addressed` type alias for `(String, Message)` to reduce tuple noise as outgoing messages become more common
