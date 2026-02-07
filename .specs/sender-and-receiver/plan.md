# Implementation Plan: Sender and Receiver

**Spec:** .specs/sender-and-receiver/spec.md
**Created:** 2026-02-07
**Estimated Phases:** 4

## Overview
Replace `Message::Hello` and `Echo` with `SendRequest`/`Data` variants and `Sender`/`Receiver` structs. Introduce a `ReceivedData` wrapper type to make the shared-state test pattern readable. Replace the existing simulator tests entirely with a new test suite in the sender/receiver domain. Phase 4 is the major effort: comprehensive property-based testing with `proptest`.

## Phase 1: Message Enum + Dependencies

**Goal:** Replace `Hello` with `SendRequest`/`Data`, add `proptest` dev-dep, remove `Echo`.
**Checkpoint:** `cargo check` passes (tests will be broken — that's expected).

### Tasks
- [x] Replace `Message::Hello` with `SendRequest { payload: Vec<u8> }` and `Data { payload: Vec<u8> }`
- [x] Remove `Echo` struct and its `StateMachine` impl
- [x] Add `proptest` to `[dev-dependencies]` in `Cargo.toml`

### Files to Create/Modify
- `src/lib.rs` — replace Message variants, remove Echo
- `Cargo.toml` — add proptest dev-dep

### Risks
- None.

---

## Phase 2: Sender, Receiver, ReceivedData

**Goal:** Implement `Sender`, `Receiver`, and `ReceivedData` types.
**Checkpoint:** `cargo check` passes.

### Tasks
- [x] Implement `ReceivedData` wrapper struct around `Vec<Vec<u8>>` with `push()`, `payloads()`, `len()` methods. Doc comment explains that it exists to name the `Vec<Vec<u8>>` type and is wrapped in `Rc<RefCell<...>>` in tests so they can observe state inside `Box<dyn StateMachine>` owned by the Simulator.
- [x] Implement `Sender` struct with `receiver_name: String` and `Sender::new(receiver_name: impl Into<String>)`
- [x] Implement `StateMachine` for `Sender`: on `SendRequest`, emit `(receiver_name, Data { payload })`; ignore `Data`; return `Ok(vec![])`
- [x] Implement `Receiver` struct with `received: Rc<RefCell<ReceivedData>>`
- [x] Implement `Receiver::new()` returning `(Rc<RefCell<ReceivedData>>, Self)` — returns the shared handle and the machine
- [x] Implement `StateMachine` for `Receiver`: on `Data`, push payload to `received`; ignore `SendRequest`; return `Ok(vec![])`

### Files to Create/Modify
- `src/lib.rs` — add ReceivedData, Sender, Receiver

### Risks
- None.

---

## Phase 3: Rewrite Tests in Sender/Receiver Domain

**Goal:** Delete all old simulator tests (Counter, Relay, Failing). Replace with a new suite that tests the same simulator properties using Sender and Receiver.
**Checkpoint:** `cargo test` passes.

### Tasks
- [x] Delete old test helpers (Counter, Relay, Failing) and all old tests
- [x] **Test: single payload delivery** — send one SendRequest through sender→receiver, verify it arrives (replaces `step_delivers_message` + `outgoing_messages_are_delivered`)
- [x] **Test: multiple payloads in order** — send several payloads, verify all arrive in correct order (replaces `delivers_to_multiple_machines`)
- [x] **Test: missing target skips** — event to nonexistent machine doesn't panic (same property, new message types)
- [x] **Test: error continues processing** — a Failing machine (kept as minimal test-only struct) alongside sender/receiver, verify receiver still gets its messages
- [x] **Test: empty queue** — `step()` returns false on empty queue

### Files to Create/Modify
- `src/simulator.rs` — rewrite entire `#[cfg(test)]` module

### Risks
- None.

---

## Phase 4: Property-Based Tests

**Goal:** Comprehensive property-based tests using `proptest` that verify the sender→receiver channel works correctly under arbitrary inputs.
**Checkpoint:** `cargo test` passes, `cargo clippy` clean.

### Tasks
- [x] Add `proptest` imports and `proptest!` macro setup
- [x] **Property 1: Complete ordered delivery** — generate arbitrary `Vec<Vec<u8>>` payloads (0..50 payloads, 0..100 bytes each), send all through simulator, assert `received.payloads() == payloads` (covers: all arrive, in order, no extras, no corruption, empty payloads, zero payloads)
- [x] **Property 2: Noise resilience** — interleave `SendRequest` events to Sender with `Data` events sent directly to Sender (which Sender should ignore), assert only the `SendRequest` payloads appear in Receiver's output
- [x] **Property 3: Step-by-step prefix invariant** — send N payloads, step the simulator one event at a time, assert that at every point the received payloads are a prefix of the sent payloads (stronger: ordering holds at every intermediate state, not just at the end)
- [x] **Property 4: Payload integrity** — generate payloads with distinctive byte patterns, verify each received payload is byte-for-byte identical to the corresponding sent payload (use `prop_assert_eq!` with index for clear failure messages)

### Files to Create/Modify
- `src/simulator.rs` — add proptest block to test module

### Risks
- `proptest` with `Vec<Vec<u8>>` can generate very large inputs if ranges aren't bounded — keep payload size ≤100 bytes and count ≤50 to avoid slow tests.

---

## Dependencies Between Phases
1 → 2 → 3 → 4 (strictly sequential).

## Risk Areas
None significant.

## Open Items
None.
