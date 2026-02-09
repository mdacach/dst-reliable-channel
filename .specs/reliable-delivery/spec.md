# Specification: Reliable Delivery

**Status:** Implemented
**Created:** 2026-02-08
**Last Updated:** 2026-02-08

## Goal
Increment the state machine protocol for reliable delivery of messages even under adverse network conditions.
This project is successful if:
- Code changes are relatively simple.
- Currently-ignored property-based tests all pass.
- New unit tests test implementation changes.

## Non-Goals
We are not:
- Making semantic changes to property-based tests (syntax changes to match new types are fine).

## Background
We have previously implemented simple sender -> receiver communication, and a simulator that can
simulate faults like messages being dropped or reordered. In the presence of such faults, the
sender -> receiver communication breaks because the protocol is too simple. In this project,
we are going to increment the protocol in a certain way that will make for reliable communication
even in the presence of simulated faults.

## Interface

### Message Enum Changes
- Add `Ack { id: u64 }` variant to the existing `Message` enum.
- Add `id: u64` field to `Data` variant: `Data { id: u64, payload: Vec<u8> }`.

### Event Enum Changes
- Add `Tick { to: String, at_time: u64 }` variant to the `Event` enum. Not subject to fault injection. Used to advance simulated time for a state machine when no messages are arriving (e.g., to trigger retransmission after all messages were dropped).

### StateMachine Trait Changes
- `on_message(&mut self, msg: &Message, at_time: u64)` — gains `at_time` parameter. State machines know when they're receiving a message. The machine was already implicitly ticked at `at_time` before this call.
- `tick(&mut self, at_time: u64)` — new method, same return type as `on_message`. Default implementation returns `Ok(vec![])` (no-op). Called by the simulator to advance the state machine's notion of time, both implicitly (before every message delivery) and explicitly (via `Tick` events).

### Sender State Machine
- `Sender::new(receiver_name)` — unchanged signature.
- Two states: `Ready` and `WaitingAck`.
- Does not track its own clock — relies on `at_time` from `on_message` and `tick`.
- In `Ready` state: accepts `SendRequest`, assigns a sequential id (starting from 0), sends `Data { id, payload }` to receiver, records `last_sent_at = at_time`, transitions to `WaitingAck`.
- In `WaitingAck` state: rejects new `SendRequest` with `Err(...)`.
- On `Ack { id }` matching the in-flight message: transitions back to `Ready`.
- On `Ack { id }` not matching or while in `Ready`: returns `Err(...)` (logged by simulator, otherwise ignored).
- On `tick(at_time)`: if in `WaitingAck` and `at_time - last_sent_at >= RETRANSMIT_TIMEOUT`, retransmits the buffered message and updates `last_sent_at = at_time`. Retransmits indefinitely until ACK received.

### Receiver State Machine
- `Receiver::new(sender_name)` — now takes the sender's name for addressing ACK messages.
- Tracks the next expected message id (starting from 0).
- On receiving `Data { id, payload }`:
  - If `id == expected`: stores payload, increments expected id, sends `Ack { id }` back to sender.
  - If `id < expected` (duplicate): ignores payload (deduplication), but still sends `Ack { id }` back.
  - If `id > expected` (out-of-order/unexpected): returns `Err(...)`, message is silently lost. Not expected if Sender is correct.
- On `tick(at_time)`: no-op (default trait impl).

### Simulator Changes: Time Model

**Invariant: `self.clock` only changes when popping events.**

- `step()` pops the next event, sets `self.clock = event.timestamp`, then processes it. The clock represents "current simulated time" — the time of the event being delivered.
- Remove all `self.clock += 1` from enqueue methods. The clock is never mutated by enqueue operations.

**External event enqueue:**

- `enqueue_external_at(to, msg, at_time)` — the only way to enqueue external events. Caller provides the timestamp explicitly.
- The old `enqueue_external(to, msg)` (auto-assigning timestamps) is removed. Timestamp management is the caller's responsibility — test helpers manage their own counters/spacing as needed.

**Internal message timestamps:**

- All internal messages use `self.clock` as their base — they're relative to "now" (the time of the event that produced them). No clock mutation.
- With faults + delay: `self.clock + random(1..=JITTER_RANGE)`.
- With faults, no delay: `self.clock + 1`.
- No faults: `self.clock + 1`. (Not the auxiliary counter — internal messages must be relative to current simulated time so they're ordered correctly with respect to pre-enqueued external events.)

**Implicit tick before message delivery:**

- When `step()` delivers a message to a state machine, it first calls `tick(self.clock)` on that machine, then calls `on_message(msg, self.clock)`. Outgoing messages from both `tick()` and `on_message()` are enqueued via `enqueue_internal()` (subject to faults).

**Explicit `Tick` event:**

- When `step()` pops a `Tick { to, at_time }` event, it sets `self.clock = at_time`, calls `tick(at_time)` on the target machine, and enqueues any outgoing messages. No `on_message` call.
- `enqueue_tick(to, at_time)` — enqueues a `Tick` event at timestamp `at_time`.
- `enqueue_tick_all(at_time)` — enqueues a `Tick` for every registered state machine.

### Example Usage
```rust
let (received_data, mut sim) = channel_with_faults(config);

// Space SendRequests far enough apart for Data→Ack chain to complete
let spacing = 2 * JITTER_RANGE + RETRANSMIT_TIMEOUT + 10;
sim.enqueue_external_at("sender", Message::SendRequest { payload: vec![1, 2, 3] }, spacing * 0);
sim.enqueue_external_at("sender", Message::SendRequest { payload: vec![4, 5, 6] }, spacing * 1);

// Enqueue tick events to drive retransmissions in case of drops
for t in 0..200 {
    sim.enqueue_tick("sender", t);
}

sim.run();
```

## Technical Approach

### 1. Simulated time model (clock-on-pop)
- `self.clock` = current simulated time, only set when popping events from the queue.
- External events require explicit timestamps (`enqueue_external_at`). Test helpers manage their own spacing/counters.
- Implicit tick before every message delivery: state machines always know "what time it is."

### 2. Acknowledgement of received messages
- Messages produced by `Sender` have a unique id (sequential, starting from 0).
- `Receiver` sends back `Ack { id }` when receiving a message.
- `Receiver` deduplicates: if a message with an already-seen id arrives, it re-sends the ACK but does not store the payload again.
- `Receiver` returns `Err(...)` on receiving a message with an id greater than expected (gap in sequence).

### 3. Retransmission of missed messages
- `Sender` retransmits after `RETRANSMIT_TIMEOUT` logical time units without an ACK.
- Retransmission is triggered by `tick(at_time)`, which fires both implicitly (before message delivery) and explicitly (via `Tick` events).
- ACK messages are subject to fault injection (drops, duplicates, reordering) just like Data messages.
- `Sender` retransmits indefinitely — no maximum retry count.
- Explicit `Tick` events are needed for "dead air" (all messages dropped, nothing arriving at Sender).

### 4. Stop-and-wait flow control
- Only one message is in-flight at a time.
- `Sender` has two states: `Ready` and `WaitingAck`.
- `SendRequest` while `WaitingAck` returns `Err(...)`.
- The simulation's natural event chain (SendRequest → Data → Ack → Ready) ensures messages complete in order, provided `SendRequest` timestamps are spaced far enough apart.
- Required spacing: `>= 2 * JITTER_RANGE + RETRANSMIT_TIMEOUT` to account for jitter on both Data and Ack, plus retransmission delay.
- Fallback: if spacing proves fragile, tests can assert only on messages the Sender actually accepted.

## Constraints
- Performance: none
- Compatibility: existing tests must continue to pass (with syntax updates for new types)
- Dependencies: no new crates

## Edge Cases
| Case | Expected Behavior |
|------|-------------------|
| Duplicate `Data` message arrives at Receiver | Deduplicate: re-send ACK, don't store payload again |
| `SendRequest` while Sender is in `WaitingAck` | Return `Err(...)` — only one in-flight message allowed |
| ACK is dropped by simulator | Sender retransmits on next timeout via `tick()` |
| ACK is duplicated by simulator | Sender returns `Err(...)` for stale/duplicate ACK (logged, ignored) |
| ACK with wrong id received by Sender | Returns `Err(...)` (logged, ignored) |
| ACK received while Sender is in `Ready` state | Returns `Err(...)` (logged, ignored) |
| Message id > expected arrives at Receiver | Return `Err(...)`, message silently lost |
| `drop_probability = 1.0` with limited ticks | Sender retransmits on each timeout tick, simulation terminates when ticks stop |
| Implicit tick triggers retransmission, then `on_message` receives the ACK | Redundant retransmission enqueued; Receiver deduplicates |

## Open Questions
- Exact value of `RETRANSMIT_TIMEOUT` constant — needs to work well with `JITTER_RANGE = 10`. Try `20` during implementation and adjust.
- Exact SendRequest spacing in property tests — try `2 * JITTER_RANGE + RETRANSMIT_TIMEOUT + margin` and adjust.
- No-fault tests also need spacing: with `clock+1` for internal messages, Data@t=2 ties with SendRequest@t=2, and `External` sorts before `Internal` in `Event`'s Ord — so the second SendRequest pops before the first Data. Test helpers must space SendRequests accordingly.

## References
- Existing specs in `.specs/state-machine-architecture/`, `.specs/simulator/`, `.specs/sender-and-receiver/`, `.specs/fault-injection/`
