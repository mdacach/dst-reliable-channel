# Implementation Plan: State Machine Architecture

**Spec:** .specs/state-machine-architecture/spec.md
**Created:** 2026-02-07
**Estimated Phases:** 1

## Overview
Replace the placeholder `lib.rs` with three items: a `Message` enum with a `Hello` variant, a `StateMachine` trait with `fn on_message(&mut self, msg: &Message)`, and one example struct implementing the trait. All code lives in `src/lib.rs` — the scope is too small to warrant separate modules.

## Phase 1: Core Types

**Goal:** Define `Message`, `StateMachine`, and one example implementor.
**Checkpoint:** `cargo check` passes.

### Tasks
- [ ] Define `pub enum Message { Hello }`
- [ ] Define `pub trait StateMachine { fn on_message(&mut self, msg: &Message); }`
- [ ] Define a `pub struct Echo;` that implements `StateMachine` (matches on `Message::Hello`, no-op or prints)
- [ ] Remove placeholder `add` function and tests
- [ ] Run `cargo check`

### Files to Create/Modify
- `src/lib.rs` — replace contents with `Message`, `StateMachine`, and `Echo`

### Risks
- None. This is ~15 lines of code.

---

## Dependencies Between Phases
N/A — single phase.

## Risk Areas
None.

## Open Items
None.
