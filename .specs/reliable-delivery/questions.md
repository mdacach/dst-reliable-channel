# Q&A Log: Reliable Delivery

Iteration history from `/iterate-spec` sessions.

---

## Iteration 1 - 2026-02-08

### Questions Asked

**Clarifications**

1. The spec says `Receiver` errors out on receiving a message without its expected id (ids start from 0). Does "errors out" mean return `Err(...)` from `on_message`, or something else like logging a warning and dropping the unexpected message? Returning `Err` currently causes the simulator to log an error and continue — the message is silently lost. Is that the intended behavior for out-of-order delivery?

   > **Answer:** Return an `Err(...)`, making the simulator issue a log. Message is silently lost. Reasoning for this is we don't expect any of this assuming the `Sender` is working correctly.

2. Should the `Receiver` handle duplicate messages (same id arriving twice)? The current spec mentions ACKs but doesn't explicitly say whether the `Receiver` should deduplicate. If a message is duplicated by the simulator and both copies arrive, should the `Receiver` store the payload once or twice?

   > **Answer:** The `Receiver` should handle deduplicating messages. Payload should be stored only once.

3. The spec says `Sender` retransmits after not receiving an ACK for `x` time. What should `x` be — a hardcoded constant, a configurable parameter on `Sender::new()`, or something else?

   > **Answer:** A hardcoded constant, that works well with the simulated clock (logical timestamp).

**Edge Cases**

4. Should the `Sender` have a maximum number of retransmission attempts, or should it retransmit indefinitely until an ACK arrives? (With drop_probability < 1.0, eventually a message will get through, but with drop_probability = 1.0 it would retransmit forever.)

   > **Answer:** It should retransmit forever, given infinite time. If retransmission depends on time, and time depends on explicit `tick()` events, infinite retrasmission can be avoided in tests.

5. Should ACK messages themselves be subject to fault injection (drops, duplicates, reordering)? They are `Internal` events (Receiver → Sender), so by the current simulator design they would be. This means the `Sender` might retransmit even after the `Receiver` successfully received a message. Is that the intended behavior?

   > **Answer:** Yes. That's intended behavior. ACKs can be lost just as messages, and the code should be resilient to this too.

**Integration**

6. The `StateMachine` trait currently only has `on_message`. Adding `tick(time)` would require changing the trait. Should `tick` be a new method on the `StateMachine` trait (with a default no-op impl), or should it be a separate trait, or just implemented directly on `Sender`/`Receiver` without being part of the trait?

   > **Answer:** `tick(at_time)` should be a new method on the `StateMachine` trait.

7. The `Message` enum currently has `SendRequest` and `Data`. Adding `ACK { id: ... }` means changing this enum. Since `Receiver` currently ignores non-`Data` messages and `Sender` ignores non-`SendRequest` messages via wildcard matches, this is backwards-compatible. Just confirming — should `ACK` be a new variant on the existing `Message` enum?

   > **Answer:** Yes. In the propesed plan, `ACK()` is a message from the `Receiver` to the `Sender`, which means it's subject to adverse network conditions too.

8. The simulator currently calls `run()` which drains the event queue. With retransmissions triggered by `tick()`, the simulation could run indefinitely if messages keep being dropped and retransmitted. How should the simulator know when to stop? Should `run()` have a maximum step count, or should the test harness use `step()` manually with a bound?

   > **Answer:** With careful testing we should not run into any infinite
   `run()`s. First, implement assuming that won't be a problem. If you identify
   that it's a problem after the fact, you can make run have an optional "max_steps".

**Rust-Specific**

9. The `Sender` currently has no state beyond `receiver_name`. With retransmissions, it needs to track unacknowledged messages and their send times. Should the `Sender` buffer all sent messages (potentially unbounded), or is there a flow-control mechanism (e.g., stop-and-wait where only one message is in-flight at a time)?

   > **Answer:** Only one message is in-flight at a time. The `Sender` must know
   which message it's attempting to send (and have that buffered in case it
   needs to retry). If there's already a message in-flight, `Sender` should
   return an error in `on_message()`. My thinking is that this should be handled
   by keeping two separate "states" on `Sender` — either `Ready` or
   `WaitingACK`.

### Spec Changes Made
- Filled in **Interface** section with Message enum changes, StateMachine trait changes, Sender/Receiver behavior
- Filled in **Constraints** section
- Filled in **Edge Cases** table with 6 cases from the answers
- Updated **Technical Approach** with deduplication, stop-and-wait flow control, ACK fault injection details
- Added **Open Questions** identified from the answers
- Added **Example Usage** section
- Added **References** section

---

## Iteration 2 - 2026-02-08

### Questions Asked

**Clarifications**

1. The spec says "not changing the simulator layer," but `tick()` needs to be called on state machines somehow. The simulator's `step()` currently pops events and calls `on_message()`. Who drives `tick()` calls? Options: (a) the simulator gets a `tick_all()` method that calls `tick(at_time)` on every registered state machine, (b) tests manually call `tick()` on state machines outside the simulator, (c) ticks are enqueued as a special `Event`/`Message` variant. Which approach, or something else?

   > **Answer:** A `tick()` is an `External` event (so, not subject to network
   faults) that makes it so the simulator calls the `tick()` method in one of
   the state machines. It should be queued just as any event, and target a
   specific state machine. Can optionally have a `tick_all()` event too.

2. The `Data` message currently has only `payload: Vec<u8>`. Adding an `id` field changes it to `Data { id: u64, payload: Vec<u8> }`. This will break the existing property-based tests and basic tests that construct `Data` messages. The non-goal says "not changing property-based tests" — but they reference `Message::Data { payload }` which would need to become `Message::Data { id, payload }`. Is updating the `Data` variant (and the resulting minimal test syntax changes) acceptable, or should we use a separate message variant for reliable data?

   > **Answer:** Please update all tests needed accordingly. I meant "no semantic changes to tests" instead. My bad.

3. The `Sender` needs to know who to send ACKs back to (i.e., the Receiver needs to know the Sender's name to address ACK messages). Currently `Receiver::new()` takes no arguments. Should `Receiver::new()` take a `sender_name` parameter, similar to how `Sender::new()` takes `receiver_name`?

   > **Answer:** Yes. That's acceptable because we only have a single sender and
   a single receiver. We can assume the configuration is fixed and they know
   each other.

**Edge Cases**

4. When the `Sender` receives an `Ack { id }` for an id that doesn't match its current in-flight message (e.g., a stale/duplicate ACK from a previous round), should it silently ignore it or return an error?

   > **Answer:** It should return an error from `on_message()` so that the simulator logs it. But otherwise ignore the message.

5. When the `Sender` receives an `Ack` while in `Ready` state (no message in-flight), should it silently ignore it or return an error?

   > **Answer:** Yes. As above.

**Integration**

6. The existing `complete_ordered_delivery` property test uses `sim.run()` which drains the queue. But with stop-and-wait, the test sends multiple `SendRequest`s upfront — the first will be accepted, but all subsequent ones will hit `WaitingAck` and return `Err`. The test would need to send one message, wait for ACK, send the next, etc. Since the non-goal says "not changing property-based tests," how should this work? Should the `Sender` buffer/queue multiple `SendRequest`s instead of rejecting them?

   > **Answer:** Investigate if adding in `tick()` events between the messages would work. Otherwise we will need to think about this.

### Spec Changes Made
- Updated **Non-Goals** to clarify "no semantic changes" to tests (syntax changes are fine)
- Updated **Interface** with tick-as-External-event, `Tick` message variant, `Receiver::new(sender_name)`
- Updated **Interface** with `Simulator` changes: `enqueue_tick()` and `enqueue_tick_all()`
- Resolved both **Open Questions** from Iteration 1

---

## Iteration 3 - 2026-02-08

### Questions Asked

**Clarifications**

1. I investigated the stop-and-wait vs. property test problem (Iteration 2, Q6). Tick events between `SendRequest`s won't solve it — ticks only trigger retransmissions, not acceptance of new messages. The Sender needs an `Ack` before accepting the next `SendRequest`, but ACKs are only generated *during* simulation. The tests enqueue all `SendRequest`s *before* calling `run()`. This means the only viable approach is: **Sender internally queues `SendRequest`s** instead of rejecting them — it accepts all incoming sends into a buffer and processes them one at a time (send first, wait for ACK, pop next from buffer, send it, etc.). This preserves the test semantics exactly. The `WaitingAck` state still exists, but it means "don't send the next queued message yet," not "reject new SendRequests." Does this approach work for you?

   > **Answer:** No. Don't proceed with this. Further questions: `SendRequests`
   generate `Data` messages from `Sender`, which generate `ACK` messages from
   receiver. Wouldn't that be taken care of by the simulation itself? A request
   enqueues data which enqueues ACK. If the send requests are spaced far enough
   (their timestamps), it should work?

2. With `Tick` as a `Message` variant processed by the simulator, the simulator's `step()` needs to distinguish between `Tick` (calls `state_machine.tick(at_time)`) and other messages (calls `state_machine.on_message()`). Currently `step()` always calls `on_message()`. This means a small change to `step()` — is that acceptable given the "don't change the simulator" non-goal, or does this count as an acceptable extension?

   > **Answer:** What if we don't design `Tick` as a message, and make it only an event that triggers specific `tick()` calls on the state machine?

3. What logical time value should the `Tick` carry? Options: (a) the simulator's current clock value when the tick is processed, (b) an explicit time value provided by the caller of `enqueue_tick()`, (c) auto-incrementing per tick. Which approach?

   > **Answer:** The tick event should carry the timestamp the simulator wants
   the state machines to be in. Most probably its own timestamp? But could be
   different. I'm not clear on this one. We will need to try and see if it works.

**Integration**

4. The `step_by_step_prefix_invariant` test checks that received payloads are always a prefix of sent payloads at each step. With the reliable protocol, the Sender processes one message at a time, but tick events and ACK events will also trigger `step()` calls. The test checks received state after *every* step (including ticks and ACKs). The prefix property should still hold because: the Receiver only stores payloads in order (by id), and duplicates are deduplicated. However, the test currently expects `received.len() == payloads.len()` at the end — meaning all messages must be delivered. This requires enough tick events to drive all retransmissions to completion. Should the test (or test helper) enqueue a generous number of tick events, or should the simulator automatically generate periodic ticks?

   > **Answer:** The test should enqueue ticks(), I think?

5. The `Data` variant gains an `id` field. The `payload_integrity` test checks `sent_set.contains(got.as_slice())` — it compares received payloads against sent payloads. This test doesn't construct `Data` messages directly, so it should work unchanged (Receiver stores payloads, test checks payloads). Confirming: this test should continue to pass with no changes beyond updating `channel_with_faults` helper to use the new `Receiver::new("sender")` signature?

   > **Answer:** Comparing only payloads seems fine.

### Spec Changes Made
- Revised **Tick** design: `Tick` is an `Event` variant (not a `Message` variant), dispatched by `step()` to `tick()` instead of `on_message()`
- Revised **Sender** behavior: strict stop-and-wait, `SendRequest` while `WaitingAck` returns `Err(...)` (no internal buffering)
- Updated **Open Questions** with timing/spacing concern for property tests
- Updated **Tick time** to use caller-provided value, resolved as "try and see"

---

## Iteration 4 - 2026-02-08 (out-of-band discussion)

This iteration was conducted as a direct discussion rather than structured Q&A.

### Discussion: Simulated Time Model

Investigation of the simulator's clock revealed a fundamental problem: `self.clock` serves dual duty as both "current simulated time" and "next available timestamp slot." The clock is mutated in 3 enqueue sites (`enqueue_external` L147, `enqueue_internal` no-faults L158, `enqueue_internal` with-faults L191/L194) but **never when popping/delivering events** in `step()`. This means the simulator's notion of "now" is disconnected from the event being processed.

**Problem trace:** With `send(A)` at clock=1, `send(B)` at clock=2, during `run()` the first SendRequest produces Data(A) enqueued at clock=3+jitter. But SendRequest(B) at t=2 pops before Data(A) at t=3+, hitting the Sender while still in WaitingAck.

### Agreed Design: Clock-on-Pop

1. **`self.clock` only changes when popping events.** Invariant: clock only changes from events. `step()` sets `self.clock = event.timestamp` before processing.

2. **Remove all `self.clock += 1` from enqueue methods.** The clock is never mutated by enqueue operations.

3. **Auxiliary counter for sequential enqueue.** `enqueue_external` and `enqueue_internal` (no faults) use a separate `next_delivery` counter for timestamp assignment. This counter is independent of simulated time — it's purely an ordering mechanism.

4. **Implicit tick before every message delivery.** Before calling `on_message()`, the simulator calls `tick(at_time)` on the target state machine with the event's timestamp. This advances the state machine's notion of time and may produce outgoing messages (e.g., retransmissions). Time advances before message processing — principled ordering.

5. **State machines don't track their own clock.** They rely on `tick(at_time)` and the new `on_message(msg, at_time)` parameter. The Sender uses `at_time` from `on_message` to record when it last sent a message (for retransmission timeout calculation).

6. **`on_message` gains `at_time` parameter.** `on_message(&mut self, msg: &Message, at_time: u64)`. State machines know "when" they're receiving a message. The assumption is that the machine was already ticked at that time before the message.

7. **Explicit `Tick` events still needed.** For "dead air" scenarios where all in-flight messages were dropped and nothing arrives at the Sender to trigger implicit ticks. Tests enqueue `Tick` events to wake up the Sender for retransmission.

8. **`enqueue_external_at(to, msg, at_time)`** — allow tests to specify explicit timestamps for external events. Enables precise control over SendRequest spacing.

9. **Jitter uses clock (not auxiliary counter).** With faults + delay, internal messages get `self.clock + random(1..=JITTER_RANGE)`. Since clock is the actual simulated time when the message was produced, jitter is relative to "now." For no-fault internal messages: `self.clock + 1` as a read (no mutation).

### SendRequest Spacing

The test helpers need to space SendRequests far enough apart for the Data→Ack chain to complete. Primary approach: space by `2 * JITTER_RANGE + retransmission_timeout`. Fallback approach (if spacing proves fragile): tests only assert on messages that were actually sent through the state machine (i.e., the ones the Sender accepted).

### Spec Changes Made
- Rewrote **Simulator Changes** section with clock-on-pop model
- Added `on_message(msg, at_time)` to trait changes
- Removed "not changing the simulator" from non-goals
- Updated **Technical Approach** with implicit tick + explicit Tick events
- Resolved open questions about tick time values
- Documented SendRequest spacing strategy and fallback
