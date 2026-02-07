# Implementation Plan: Outgoing Messages

**Spec:** .specs/outgoing-messages/spec.md
**Created:** 2026-02-07
**Estimated Phases:** 3

## Overview
Change the `StateMachine` trait so `on_message` returns `anyhow::Result<Vec<(String, Message)>>`, then update the simulator to enqueue those outgoing messages. This is a breaking change that touches the trait, `Echo`, the simulator, and all existing tests.

## Phase 1: Dependency + Trait Change

**Goal:** Add `anyhow`, change `on_message` signature, update `Echo`.
**Checkpoint:** `cargo check` passes.

### Tasks
- [x] Add `anyhow` to `[dependencies]` in `Cargo.toml`
- [x] Change `StateMachine::on_message` to return `anyhow::Result<Vec<(String, Message)>>`
- [x] Update `Echo::on_message` to return `Ok(vec![])`

### Files to Create/Modify
- `Cargo.toml` — add `anyhow`
- `src/lib.rs` — update trait and `Echo` impl

### Risks
- None.

---

## Phase 2: Simulator Update

**Goal:** Update `step()` to handle the new return type — enqueue outgoing messages on `Ok`, log on `Err`.
**Checkpoint:** `cargo check` passes.

### Tasks
- [x] Update `step()`: on `Ok(outgoing)`, enqueue each `(to, msg)` as `Event::SendMessage`
- [x] Update `step()`: on `Err(e)`, log with `tracing::error!` and continue

### Files to Create/Modify
- `src/simulator.rs` — update `step()` method

### Risks
- None.

---

## Phase 3: Update + Add Tests

**Goal:** Fix existing tests for new signature, add tests for outgoing messages and error handling.
**Checkpoint:** `cargo test` passes, `cargo clippy` clean.

### Tasks
- [x] Update `Counter::on_message` to return `Ok(vec![])`
- [x] Existing tests should pass unchanged (they don't check outgoing messages)
- [x] Add test: machine generates outgoing message, verify it gets delivered to another machine
- [x] Add test: `on_message` returns error, simulator logs and continues processing

### Files to Create/Modify
- `src/simulator.rs` — update test module

### Risks
- None.

---

## Dependencies Between Phases
Phase 2 depends on Phase 1 (needs new trait signature). Phase 3 depends on Phase 2 (tests exercise full pipeline).

## Risk Areas
None — straightforward changes.

## Open Items
None.
