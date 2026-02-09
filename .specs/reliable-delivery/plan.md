# Implementation Plan: Reliable Delivery

**Spec:** .specs/reliable-delivery/spec.md
**Created:** 2026-02-08
**Estimated Phases:** 5

## Overview

This implementation upgrades a simple sender→receiver channel to a reliable delivery protocol with ACKs, sequence numbers, retransmission, and deduplication. The work is divided into five phases, each producing testable progress:

1. **Time model** — Rework the simulator's clock semantics (clock-on-pop, implicit tick, `EventQueue` timestamp exposure).
2. **Protocol types** — Add `Ack` variant, `id` field on `Data`, `Tick` event variant, update `StateMachine` trait.
3. **Sender state machine** — `Ready`/`WaitingAck` states, id assignment, retransmission on timeout.
4. **Receiver state machine** — Sequence tracking, deduplication, ACK responses.
5. **Test updates** — Fix existing tests for new signatures, un-ignore property tests, add new unit tests.

Phases 1-2 are foundational and must come first. Phases 3-4 can be done in either order. Phase 5 comes last.

**Test philosophy:** Existing tests may rely on internal timing or pre-protocol behavior (no dedup, no ACKs). Best-effort to make them pass, but if any test is failing in complex ways or the appropriate fix is unclear, document it in `.specs/reliable-delivery/problems.md` and move on. A dedicated test overhaul will follow.

---

## Phase 1: Simulator Time Model

**Goal:** Rework `Simulator` so that `self.clock` represents "current simulated time" (set only when popping events), and add implicit tick + explicit `Tick` event support.

**Checkpoint:** Existing tests compile and pass with the new time model (before protocol changes). `cargo test` green.

### Tasks

- [x] `EventQueue::next()` — return `Option<(u64, Event)>` instead of `Option<Event>`, exposing the timestamp
- [x] `step()` — set `self.clock = timestamp` from the popped event before processing
- [x] Replace `enqueue_external(to, msg)` with `enqueue_external_at(to, msg, at_time)` — caller provides timestamp, no `self.clock` mutation
- [x] `enqueue_internal` (no faults path) — use `self.clock + 1` as timestamp (read only, no mutation)
- [x] `enqueue_internal` (faults + delay path) — use `self.clock + random(1..=JITTER_RANGE)`, remove `self.clock += 1`
- [x] `enqueue_internal` (faults + no delay path) — use `self.clock + 1`, remove `self.clock += 1`
- [x] Add `Tick { to: String, at_time: u64 }` variant to `Event` enum
- [x] `step()` — match on `Event::Tick`, set `self.clock = at_time`, call `tick(at_time)` on target machine, enqueue outgoing messages
- [x] `step()` — for `External`/`Internal` events: call `tick(self.clock)` before `on_message(msg, self.clock)` (implicit tick), collect and enqueue outgoing from both
- [x] `enqueue_tick(to, at_time)` — new public method, inserts `Tick` event at `at_time`
- [x] `enqueue_tick_all(at_time)` — new public method, inserts `Tick` for every registered state machine
- [x] Remove the existing TODO comment on line 190 about clock advancement

### Files to Modify

- `src/simulator.rs` — all changes in this phase

### Risks

- **No-fault message ordering:** With `clock+1` for internal messages, Data at `clock+1` may collide with a pre-enqueued External at the same timestamp. `External` sorts before `Internal` in `Event`'s `Ord`, so External pops first. Test helpers must space SendRequests accordingly (this is now the caller's responsibility since `enqueue_external` is replaced by `enqueue_external_at`).
- **`EventQueue::next()` API change:** Returning the timestamp requires changing `TimestampedEvent` or the pop logic. The timestamp is already in the struct; just return it alongside the event.

---

## Phase 2: Protocol Types & Trait Changes

**Goal:** Update `Message` enum and `StateMachine` trait with new variants and signatures. All existing code compiles with updated signatures (even if behavior is trivially adjusted).

**Checkpoint:** `cargo check` passes. All existing `StateMachine` implementors compile.

### Tasks

- [x] Add `Ack { id: u64 }` variant to `Message` enum
- [x] Add `id: u64` field to `Data` variant: `Data { id: u64, payload: Vec<u8> }`
- [x] Update `Message`'s `Ord`/`PartialOrd` derives (automatic since both derive `Ord`)
- [x] Update `StateMachine::on_message` signature: `fn on_message(&mut self, msg: &Message, at_time: u64) -> anyhow::Result<Vec<(String, Message)>>`
- [x] Add `StateMachine::tick` with default no-op: `fn tick(&mut self, _at_time: u64) -> anyhow::Result<Vec<(String, Message)>> { Ok(vec![]) }`
- [x] Update `Sender::on_message` signature (add `_at_time: u64`, ignore for now)
- [x] Update `Sender::on_message` to emit `Data { id: 0, payload }` (hardcoded id=0 placeholder)
- [x] Update `Receiver::on_message` signature (add `_at_time: u64`, ignore for now)
- [x] Update `Receiver::on_message` to match `Data { id: _, payload }` (ignore id for now)
- [x] Update any test-only `StateMachine` implementors (`Failing` in `channel.rs`, any others)

### Files to Modify

- `src/lib.rs` — `Message` enum, `StateMachine` trait, `Sender`, `Receiver`
- `tests/channel.rs` — `Failing` struct's `on_message` signature

### Risks

- Minimal — this is mostly mechanical signature updates. The `id: 0` placeholder in Sender keeps existing behavior working until Phase 3.

---

## Phase 3: Sender State Machine

**Goal:** Implement `Ready`/`WaitingAck` state machine with id assignment, ACK handling, and retransmission on timeout.

**Checkpoint:** Sender correctly sequences messages, transitions states, and retransmits. Verified by new unit tests (added in Phase 5).

### Tasks

- [x] Add `RETRANSMIT_TIMEOUT: u64 = 20` constant (start with 20, adjust if needed)
- [x] Define `SenderState` enum: `Ready` and `WaitingAck { id: u64, payload: Vec<u8>, last_sent_at: u64 }`
- [x] Add fields to `Sender`: `state: SenderState`, `next_id: u64`
- [x] `on_message` — `SendRequest` handling:
  - If `Ready`: assign `next_id`, emit `Data { id, payload }`, record `last_sent_at = at_time`, transition to `WaitingAck`, increment `next_id`
  - If `WaitingAck`: return `Err("sender busy: message in flight")`
- [x] `on_message` — `Ack { id }` handling:
  - If `WaitingAck { id: in_flight_id, .. }` and `id == in_flight_id`: transition to `Ready`, return `Ok(vec![])`
  - Otherwise: return `Err("unexpected ack")`
- [x] `on_message` — `Data`: return `Ok(vec![])` (ignore, not for sender)
- [x] `tick(at_time)` — retransmission:
  - If `WaitingAck { last_sent_at, .. }` and `at_time - last_sent_at >= RETRANSMIT_TIMEOUT`: re-emit `Data { id, payload }`, update `last_sent_at = at_time`
  - Otherwise: return `Ok(vec![])`

### Files to Modify

- `src/lib.rs` — `Sender` struct, `SenderState` enum, `StateMachine for Sender`

### Risks

- **`last_sent_at` initial value:** When Sender first sends (from `Ready`), `last_sent_at` is set from `at_time`. But the very first implicit `tick()` in the same `step()` happens *before* `on_message`, so `tick` sees `WaitingAck` only after `on_message` runs — no issue. However, a subsequent explicit `Tick` event will call `tick()` and check the timeout. This should be correct as long as `last_sent_at` is properly set.

---

## Phase 4: Receiver State Machine

**Goal:** Implement sequence tracking, deduplication, and ACK responses.

**Checkpoint:** Receiver correctly accepts in-order messages, deduplicates, rejects out-of-sequence, and sends ACKs. Verified by new unit tests (Phase 5).

### Tasks

- [x] Add `sender_name: String` field to `Receiver`
- [x] Update `Receiver::new(sender_name)` to accept sender name parameter: `pub fn new(sender_name: impl Into<String>) -> (Rc<RefCell<ReceivedData>>, Self)`
- [x] Add `next_expected_id: u64` field to `Receiver`, initialized to `0`
- [x] `on_message` — `Data { id, payload }` handling:
  - If `id == next_expected_id`: store payload, increment `next_expected_id`, emit `Ack { id }` to `sender_name`
  - If `id < next_expected_id` (duplicate): do NOT store payload, emit `Ack { id }` to `sender_name`
  - If `id > next_expected_id`: return `Err("unexpected message id: gap in sequence")`
- [x] `on_message` — `SendRequest`, `Ack`: return `Ok(vec![])` (ignore, not for receiver)

### Files to Modify

- `src/lib.rs` — `Receiver` struct, `StateMachine for Receiver`

### Risks

- **`Receiver::new` signature change** breaks all call sites. Fixed in Phase 5 (test updates), but will cause compilation errors until then. Phases 3+4 may need to be done together before tests compile.

---

## Phase 5: Test Updates & New Tests

**Goal:** Update all existing tests for new signatures, un-ignore property tests, add new unit tests for the reliable protocol, and verify everything passes.

**Checkpoint:** New reliable delivery tests pass. Previously-ignored property tests pass if spacing/ticks are sufficient. Any existing tests that can't be fixed without deep rework are documented in `problems.md` and `#[ignore]`d with a reason.

### Tasks

#### Test helper updates (`tests/common/mod.rs`)

- [x] Update `channel()` — `Receiver::new("sender")` instead of `Receiver::new()`
- [x] Update `channel_with_faults()` — same
- [x] Rewrite `send()` to use `enqueue_external_at` — manage a spacing counter internally (e.g., a `send_with_spacing` helper that tracks the next timestamp and spaces by a configurable gap)
- [x] Add `enqueue_ticks(sim, target, count, spacing)` helper for bulk tick scheduling

#### Existing test updates (`tests/channel.rs`)

- [x] `Failing` struct — update `on_message` signature to include `_at_time: u64`
- [x] Verify `single_payload_delivery` passes (single message, no spacing issue)
- [x] `multiple_payloads_in_order` — try with spacing; if complex timing issues arise, flag in `problems.md` and `#[ignore]`
- [x] Verify all other tests in `channel.rs` — best-effort fix, flag if problematic

#### Existing test updates (`tests/fault_injection.rs`)

Best-effort for each. These tests were written for pre-protocol behavior and may conflict with ACKs/dedup/stop-and-wait. If a test can't be fixed with a simple change, `#[ignore]` it with a reason and log in `problems.md`.

- [x] `drop_all_messages` — without tick events, Sender can't retransmit, so messages stay dropped. Should still pass.
- [x] `duplicate_all_messages` — Receiver deduplicates now, so `received.len() > 1` assertion will fail. `#[ignore]`d with reason.
- [x] `deterministic_replay` — try adding spacing + ticks; if fragile, flag it
- [x] `reordering_occurs` — reliable protocol masks reordering from Receiver. `#[ignore]`d with reason.
- [x] `delay_false_preserves_order` — reliable protocol masks reordering. `#[ignore]`d with reason.
- [x] `no_fault_config_preserves_fifo` — try with spacing; flag if problematic

#### Property test updates (`tests/channel_properties.rs`)

These are the primary success criteria — getting these to pass (un-ignored) is the goal.

- [x] Remove `#[ignore]` from `complete_ordered_delivery`
- [x] Remove `#[ignore]` from `step_by_step_prefix_invariant`
- [x] Update both tests to use spaced `SendRequest` timestamps via `enqueue_external_at`
- [x] Add tick events for retransmission: enqueue `Tick` events for the sender at regular intervals spanning the simulation duration
- [x] Verify `payload_integrity` still passes (it should — just needs helper update for `Receiver::new("sender")`)
- [x] Adjust spacing from 100 to 300 to prevent flaky failures under 10% drop probability

#### New unit tests (`tests/reliable_delivery.rs`)

- [x] **Single message with ACK:** Send one message, verify received, verify Sender returns to `Ready`
- [x] **ACK with faults:** Send one message with ACK drops, verify retransmission via tick events delivers it
- [x] **Multiple sequential messages:** Send N messages with spacing, verify all received in order
- [x] **Duplicate Data deduplication:** Configure `duplicate_probability: 1.0`, verify Receiver stores payload once
- [x] **SendRequest while WaitingAck:** Send two messages at same timestamp, verify second returns `Err`
- [x] **Stale ACK ignored:** After ACK for msg 0, send msg 1, then inject a duplicate ACK for msg 0, verify Sender logs error and stays WaitingAck
- [x] **Retransmission timeout:** Send one message, drop it, advance time via ticks past `RETRANSMIT_TIMEOUT`, verify retransmission occurs
- [x] **Dead air recovery:** Drop all Data and ACK for first message, verify tick events eventually trigger retransmission that gets through
- [x] **Multiple messages under faults:** Send 5 messages with 20% drop/dup and delay, verify all received in order

### Files to Create/Modify

- `tests/common/mod.rs` — helper updates
- `tests/channel.rs` — signature updates, spacing fixes
- `tests/fault_injection.rs` — assertion updates for deduplication, spacing
- `tests/channel_properties.rs` — un-ignore, add spacing + ticks
- `tests/reliable_delivery.rs` — **new file** for reliable protocol unit tests

### Risks

- **Existing tests may conflict with protocol changes.** Tests like `duplicate_all_messages`, `reordering_occurs`, and `delay_false_preserves_order` were written for pre-protocol behavior. Don't spend excessive time fixing them — flag in `problems.md` and `#[ignore]` if the fix isn't straightforward. A test overhaul will follow.
- **Property test spacing values.** The exact spacing and tick count needed is TBD. Start generous (`spacing = 100`, ticks every 1 unit up to `spacing * num_payloads + 1000`) and tighten.
- **No-fault multi-send spacing.** Since `enqueue_external_at` is now the only way to enqueue externals, test helpers must space timestamps correctly. The `send()` helper needs to space SendRequests far enough apart for the Data→Ack chain to complete between them.

---

## Dependencies Between Phases

```
Phase 1 (Time Model) ──┐
                        ├──→ Phase 3 (Sender) ──┐
Phase 2 (Types/Trait) ──┘                        ├──→ Phase 5 (Tests)
                        ├──→ Phase 4 (Receiver) ─┘
                        │
                        └─ (Phases 3 & 4 are independent of each other
                            but both depend on 1 & 2)
```

- **Phase 1 + 2** must be done first (in either order, but 1 before 2 is cleaner since 2's trait changes reference `tick`)
- **Phase 3 + 4** can be done in parallel or either order
- **Phase 5** depends on all previous phases
- In practice, **Phases 1-4 should all be done before attempting `cargo test`**, since the trait signature changes in Phase 2 break all implementors until Phases 3-4 update them.

## Risk Areas

1. **SendRequest spacing.** This is the most uncertain part of the design. The exact spacing needed depends on the interplay between `JITTER_RANGE`, `RETRANSMIT_TIMEOUT`, and the number of retransmission rounds. Start generous, tighten if tests are slow.

2. **No-fault test breakage.** Tests like `multiple_payloads_in_order` assume tight FIFO delivery. With stop-and-wait, they need spacing. This is easy to fix but touches many test files.

3. **Fault injection test semantics.** Tests like `duplicate_all_messages` and `reordering_occurs` were testing pre-protocol behavior. With the reliable protocol, their assertions change. Best-effort fix; flag and `#[ignore]` if complex. Test overhaul follows.

4. **Implicit tick before on_message.** The Sender's `tick()` runs before `on_message()` in the same `step()`. If `tick` triggers retransmission and then `on_message` receives an ACK, the retransmission was unnecessary. This is correct behavior (Receiver deduplicates), but may produce confusing tracing output.

## Resolved Open Items

- `RETRANSMIT_TIMEOUT` value — settled on `20`, works well with tests
- SendRequest spacing — `300` in property tests provides ~14 retransmission cycles under 10% drops (P(fail) ≈ 8e-11)
- Test helper spacing — `SEND_SPACING = JITTER_RANGE * 3 = 30` for non-fault tests (via `send()` helper)
- Existing tests that conflict — 3 tests `#[ignore]`d with reasons, logged for future test overhaul
