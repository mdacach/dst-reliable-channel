# Specification: State Machine Architecture

**Status:** Implemented
**Created:** 2026-02-05
**Last Updated:** 2026-02-07

## Goal
Define the bare-minimum state machine architecture for the reliable-channel project. Success is a working `StateMachine` trait, a concrete `Message` enum, and a struct-based state machine that future machines will follow.

## Non-Goals
- Simulator is out of scope.
- Message passing / routing between state machines is out of scope.
- Tests are out of scope.
- Outbound messages / side-effects from handlers.
- Terminal / completed states.

## Background
This will be the starting code for a new project that uses state machines and message passing. Now we're only aiming for the bare minimum foundational types that the rest of the system will build on.

## Interface

### `Message` enum
A single unified message enum shared across all state machines. Starts with one variant:

```rust
pub enum Message {
    Hello,
}
```

### `StateMachine` trait
A trait with a handler that takes the message enum by reference and mutates state:

```rust
pub trait StateMachine {
    fn on_message(&mut self, msg: &Message);
}
```

### State representation pattern
State machines are structs. With only one state currently, there's no need for enum-based state representation yet — that can be introduced later when multiple states are needed.

### Example Usage

```rust
pub struct MyMachine;

impl StateMachine for MyMachine {
    fn on_message(&mut self, msg: &Message) {
        match msg {
            Message::Hello => { /* handle */ }
        }
    }
}
```

## Technical Approach
- Define `Message` enum in its own module or at crate root.
- Define `StateMachine` trait at crate root.
- Provide one example state machine implementation to validate the pattern.

## Constraints
- Performance: none
- Compatibility: Rust 2024 edition, `std` is fine
- Dependencies: none (no external crates needed for this scope)

## Edge Cases
| Case | Expected Behavior |
|------|-------------------|
| Unhandled message variant | State machine ignores it (no-op), or handles via a catch-all arm |

## Open Questions
None — all questions resolved in iterations 1-2.

## References
None
