# Implementation Plan: Fault Injection

**Spec:** .specs/fault-injection/spec.md
**Created:** 2026-02-07
**Estimated Phases:** 3

## Overview

The simulator currently uses a `VecDeque<Event>` for FIFO message delivery with no fault modeling. This plan replaces the queue with a `BinaryHeap` keyed by logical timestamp, adds a `FaultConfig` struct for drop/duplicate probabilities, and uses seeded `SmallRng` for deterministic randomness. The key change point is `step()` — where outgoing messages from state machines are enqueued — which becomes the fault injection site: messages are dropped, duplicated (geometric distribution), or enqueued with jittered timestamps for natural reordering.

The plan is split into three phases: (1) replace the queue and add timestamp-based ordering without any faults, ensuring existing tests still pass; (2) add fault injection logic; (3) update tests.

## Phase 1: Priority Queue + Constructors
**Goal:** Replace `VecDeque<Event>` with a `BinaryHeap` keyed by logical timestamp. Add `FaultConfig`, new constructors, and `rand` dependency. No fault logic yet — all messages get sequential timestamps (FIFO preserved).
**Checkpoint:** All existing tests pass unchanged.

### Tasks
- [x] Add `rand` to `[dependencies]` in `Cargo.toml`
- [x] Define `FaultConfig` struct in `src/simulator.rs` with `drop_probability: f64`, `duplicate_probability: f64`, and `delay: bool`
- [x] Add a `TimestampedEvent` wrapper struct (event + `u64` timestamp) with `Ord` impl (min-heap: lowest timestamp first)
- [x] Replace `event_queue: VecDeque<Event>` with `event_queue: BinaryHeap<TimestampedEvent>` and add `clock: u64` counter
- [x] Add `rng: Option<SmallRng>` and `fault_config: Option<FaultConfig>` fields to `Simulator`
- [x] Rename `Simulator::new()` to `Simulator::no_faults()`, update `Default` impl to call it
- [x] Add `Simulator::with_faults(config: FaultConfig, seed: u64)` constructor
- [x] Update `enqueue()` to assign the next monotonic timestamp (increment `clock`)
- [x] Update `step()` to pop from `BinaryHeap` instead of `VecDeque` — outgoing messages still get sequential timestamps (no jitter yet)
- [x] Update all call sites in tests: `Simulator::new()` → `Simulator::no_faults()`

### Files to Create/Modify
- `Cargo.toml` — add `rand` dependency
- `src/simulator.rs` — `FaultConfig`, `TimestampedEvent`, rewrite `Simulator` struct and methods
- `tests/common/mod.rs` — update `channel()` to use `Simulator::no_faults()`
- `tests/channel.rs` — update direct `Simulator::new()` calls

### Risks
- `BinaryHeap` is a max-heap by default — need `Reverse` or custom `Ord` to get min-heap behavior. Easy to get wrong silently.

---

## Phase 2: Fault Injection Logic
**Goal:** Implement drop, duplicate, and reorder in `step()` when processing outgoing messages from state machines.
**Checkpoint:** Manually verify with a simple test that dropping works (send a message with `drop_probability: 1.0`, confirm nothing arrives).

### Tasks
- [x] In `step()`, when a state machine returns outgoing messages and `fault_config` is `Some`, apply fault logic:
  - For each outgoing `(to, msg)`:
    1. Roll `rng` against `drop_probability` → if hit, skip (don't enqueue), log with `tracing::debug!`
    2. Else roll against `duplicate_probability` → if hit, enqueue original + N copies (geometric distribution via repeated rolls) at later timestamps
    3. Else enqueue normally
  - If `delay` is `true`, inter-machine messages get a jittered timestamp: `clock + rng.gen_range(1..=jitter_range)` where `jitter_range` is a reasonable window (e.g., number of registered machines * constant)
  - If `delay` is `false`, inter-machine messages get sequential timestamps (FIFO for non-dropped/non-duplicated messages)
- [x] When `fault_config` is `None` (no-faults mode), outgoing messages get sequential timestamps as in Phase 1 — no jitter, no fault rolls
- [x] Implement geometric duplicate count: loop `while rng.gen_bool(duplicate_probability)` to produce additional copies, each at a later timestamp than the previous
- [x] Add `tracing::debug!` logging for drops and duplicates

### Files to Create/Modify
- `src/simulator.rs` — fault logic in `step()`

### Risks
- Geometric distribution via `gen_bool(duplicate_probability)` when `duplicate_probability` is 1.0 produces infinite copies → need a safety cap or accept that 1.0 is a degenerate case. Recommendation: cap at a sensible maximum (e.g., 10) and log a warning.
- Jitter range needs to be large enough to produce meaningful reordering but not so large that events drift far into the future, creating long empty `step()` gaps. Since there's no "empty step" concept (we always pop), this is fine — but it affects how interleaved events from different sources become.

---

## Phase 3: Tests
**Goal:** Run existing tests, `#[ignore]` any that fail under faults, and write new tests exercising fault injection.
**Checkpoint:** `cargo test` passes. `cargo test -- --ignored` runs the faulted tests (which may fail by design).

### Tasks
- [x] Run existing tests with `Simulator::no_faults()` — confirm all pass
- [x] Write a new test file `tests/fault_injection.rs` with:
  - `drop_all_messages`: `drop_probability: 1.0`, verify receiver gets nothing
  - `duplicate_all_messages`: `duplicate_probability: 1.0`, verify receiver gets more than sent
  - `deterministic_replay`: run same seed twice, verify identical outcomes
  - `no_fault_config_preserves_fifo`: use `Simulator::no_faults()`, verify ordering (existing tests cover this, but good to have an explicit one)
  - `reordering_occurs`: use `with_faults` with zero probabilities but `delay: true`, verify messages can arrive out of order (timestamp jitter alone)
  - `delay_false_preserves_order`: use `with_faults` with zero probabilities and `delay: false`, verify FIFO ordering
- [x] Update `tests/common/mod.rs`: add a `channel_with_faults(config, seed)` helper alongside existing `channel()`
- [x] Run property tests in `channel_properties.rs` — these use `channel()` which calls `no_faults()`, so they should still pass. If any fail, `#[ignore]` with reason.

### Files to Create/Modify
- `tests/fault_injection.rs` — new test file
- `tests/common/mod.rs` — add `channel_with_faults` helper
- `tests/channel_properties.rs` — potentially add `#[ignore]` if needed

### Risks
- Property tests with `no_faults()` should still pass since FIFO is preserved, but worth verifying.

---

## Dependencies Between Phases
- Phase 1 must complete before Phase 2 (Phase 2 builds on the priority queue)
- Phase 2 must complete before Phase 3 (tests exercise fault logic)

## Risk Areas
- **Min-heap vs max-heap**: `BinaryHeap` defaults to max-heap. Using `std::cmp::Reverse<u64>` for timestamps or implementing `Ord` accordingly on `TimestampedEvent` is critical. Getting this wrong means events fire in reverse order — tests would catch it but it could be confusing to debug.
- **Geometric duplication at probability 1.0**: Infinite loop. Must cap.
- **Message cloning**: `Message` doesn't derive `Clone`. Duplication requires cloning messages. Need to add `#[derive(Clone)]` to `Message` enum.

## Open Items
- Jitter range constant: needs a reasonable default. Can start with a fixed range (e.g., 1..=10) and adjust if reordering is too mild or too aggressive.
