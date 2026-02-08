# Q&A Log: Fault Injection

Iteration history from `/iterate-spec` sessions.

---

## Iteration 1 - 2026-02-07

### Questions Asked

**Clarifications**

1. How should faults be configured? The current `Simulator::new()` takes no arguments. Should the simulator accept a fault configuration at construction time (e.g., a `FaultConfig` struct with drop/reorder/duplicate probabilities), or should faults be injected per-message via some other mechanism?

   > **Answer:** Simulator should accept a fault configuration at construction time, with: drop and duplicate probabilitiies. Reordering comes from the designation of the logical timestamp for message delivery. Make it so the runs are deterministic — probably means that simulator should accept a "seed" too, and that probabilities should be computed based on that seed so that it's reproducible between runs.

2. For message reordering — should this be modeled as assigning a random delay (logical timestamp) to each message, or as a specific operation like "swap adjacent messages"? The spec mentions a priority queue keyed by logical timestamp, which implies the former. Confirming.

   > **Answer:** Great question. As per above, message reordering is dealt with through the logical timestamp to messages/events.

3. For message duplication — should duplicated messages be delivered at the same logical time as the original, or at a later time? And is there a maximum number of duplicates per message (e.g., at most 1 extra copy)?

   > **Answer:** To follow real network behavior, they should be delivered at a later time. More than one copy is allowed.

**Integration**

4. The current `event_queue` is a `VecDeque<Event>` (FIFO). The spec proposes moving to a priority queue keyed by logical timestamp. Should the FIFO behavior be preserved as the default (i.e., when no faults are configured, messages still arrive in order), or is it acceptable for the queue to change semantics entirely?

   > **Answer:** Both. The queue should change to be a priority queue (and take logical timestamp into consideration), but FIFO behavior if no faults should be preserved. That can be handled at another layer — keep track of logical timestamps, and when enqueueing new events make sure they go to the end of the queue.

5. The current `enqueue()` method is public and used by tests to inject initial events. Should it continue to work as-is (with some default timestamp), or will the API change?

   > **Answer:** API changes are allowed — but make sure that the system as a whole makes sense, and to have updated test coverage as needed.

**Edge Cases**

6. Can a dropped message also be duplicated? (i.e., are faults applied independently per-message, or is exactly one fault chosen?) For example: a message could be "dropped" but also "duplicated," effectively delivering it once but at a different time.

   > **Answer:** No. Following real networks, it's either dropped or duplicated but not both.

7. Should faults apply to all messages equally, or only to messages between state machines (i.e., not to the initial `SendRequest` enqueued by the test harness to the sender)?

   > **Answer:** Only to messages between state machines — otherwise tests get messy.

**Determinism**

8. The spec mentions "deterministically created" timestamps. Should the simulator accept a seed (e.g., `u64`) so that fault behavior is reproducible across runs? This would align with deterministic simulation testing practices.

   > **Answer:** Exactly, great question. Alway used seeded randomness, and flag any non-determinism in the system or introduced through external dependencies.

### Spec Changes Made
- Filled in **Interface** section with `FaultConfig` struct and `Simulator` API changes
- Filled in **Example Usage** with construction and fault config
- Expanded **Technical Approach** with fault application order and timestamp mechanics
- Filled in **Constraints** (rand crate, backward compat with zero-fault config)
- Filled in **Edge Cases** table (6 cases)
- Added 2 remaining items to **Open Questions**
- Filled in **References**

---

## Iteration 2 - 2026-02-07

### Questions Asked

**Clarifications**

1. For logical timestamp assignment: should every message (including non-faulted ones) get a randomized timestamp to produce natural reordering, or should only faulted messages get timestamp jitter while normal messages get sequential timestamps? The former means _all_ inter-machine messages can arrive out of order; the latter means only fault-affected messages reorder.

   > **Answer:** All messages between state machines should be subject to timestamp jitter. That's because we're simulating those messages being sent by the network, where delivery timing is unpredictable.


2. What is the maximum number of duplicate copies per message? Options: (a) always exactly 1 extra copy, (b) a small fixed cap like 3, (c) sampled from a distribution (e.g., geometric). This affects how aggressive duplication can be.

   > **Answer:** (c), no cap on copies, but increasingly less likely to have more copies.

**Integration**

3. Should `Simulator::new()` (no-arg constructor) still exist as a convenience for the zero-fault case, or should all callers migrate to `Simulator::with_faults(config, seed)`?

   > **Answer:** You can keep a no-arg constructor for convenience, but give it a more descriptive name than `new()`.

4. The existing property tests in `channel_properties.rs` assert exact ordering and completeness. Under a faulted simulator these will fail. Should these tests: (a) be `#[ignore]`d with a reason string, (b) be updated to accept a `Simulator` parameter so they can run both with and without faults, or (c) left as-is since they test the no-fault path?

   > **Answer:** It is expected for these tests to fail. That being said, you should still run them and check. If they do in fact fail, then (a), ignore them with the reason string.

**Edge Cases**

5. When `drop_probability + duplicate_probability > 1.0`, should the constructor panic, return a `Result`, or silently clamp? Since drop is checked first, the effective duplicate rate would be `duplicate_probability * (1 - drop_probability)`, so it's technically functional but potentially confusing.

   > **Answer:** `drop_probablity + duplicate_probability > 1.0` is fine. They are disjoint. You can keep that as functional.

### Spec Changes Made
- Updated **Interface** — all inter-machine messages get timestamp jitter (not just faulted ones); convenience constructor renamed from `new()`
- Added **Duplication semantics** subsection — geometric distribution, unbounded copies
- Updated **Edge Cases** — clarified `with_faults` at zero probabilities still reorders; sum > 1.0 is allowed
- Updated **Technical Approach** — jitter on all inter-machine messages
- Moved all **Open Questions** to resolved
- Updated **Status** to Ready
