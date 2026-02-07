# Implementation Plan: Simulator

**Spec:** .specs/simulator/spec.md
**Created:** 2026-02-07
**Estimated Phases:** 3

## Overview
Add a `Simulator` that owns state machines by name and processes a FIFO queue of events. Phase 1 adds the `tracing` dependency and the `Event` enum. Phase 2 adds the `Simulator` struct with `register`, `enqueue`, `step`, and `run`. All new code goes in `src/simulator.rs`, re-exported from `src/lib.rs`.

## Phase 1: Event Type + Dependency

**Goal:** Define the `Event` enum and add `tracing` to `Cargo.toml`.
**Checkpoint:** `cargo check` passes.

### Tasks
- [x] Add `tracing` to `[dependencies]` in `Cargo.toml`
- [x] Create `src/simulator.rs` with `pub enum Event { SendMessage { to: String, msg: Message } }`
- [x] Add `pub mod simulator;` to `src/lib.rs`

### Files to Create/Modify
- `Cargo.toml` — add `tracing` dependency
- `src/simulator.rs` — create with `Event` enum
- `src/lib.rs` — add `pub mod simulator;`

### Risks
- None.

---

## Phase 2: Simulator Struct

**Goal:** Implement `Simulator` with machine registry, event queue, and step/run loop.
**Checkpoint:** `cargo check` passes.

### Tasks
- [x] Add `Simulator` struct with `machines: HashMap<String, Box<dyn StateMachine>>` and `queue: VecDeque<Event>`
- [x] Implement `Simulator::new()` → empty simulator
- [x] Implement `register(&mut self, name: impl Into<String>, machine: Box<dyn StateMachine>)`
- [x] Implement `enqueue(&mut self, event: Event)`
- [x] Implement `step(&mut self) -> bool` — pop front, look up machine, call `on_message`; warn + skip on missing target; return false if queue was empty
- [x] Implement `run(&mut self)` — loop `step()` until it returns false

### Files to Create/Modify
- `src/simulator.rs` — add `Simulator` struct and all methods

### Risks
- None.

---

## Phase 3: Tests

**Goal:** Verify simulator behavior with unit tests.
**Checkpoint:** `cargo test` passes.

### Tasks
- [x] Add test-local `Counter` state machine using `Rc<Cell<u32>>` for observable state
- [x] `step_delivers_message` — single message delivery, verify step returns
- [x] `missing_target_skips_without_panic` — event to nonexistent machine doesn't panic
- [x] `delivers_to_multiple_machines` — 5 messages across 2 machines, assert counts and empty queue

### Files to Create/Modify
- `src/simulator.rs` — `#[cfg(test)]` module

### Risks
- None.

---

## Dependencies Between Phases
Phase 2 depends on Phase 1 (needs `Event` and `tracing`).

## Risk Areas
None — straightforward implementation.

## Open Items
None.
