# Specification: Outgoing Messages

**Status:** Implemented + Tested
**Created:** 2026-02-07
**Last Updated:** 2026-02-07

## Goal
State machines are limited in their ability to generate messages.
Success is:
- state machines can generate messages as a side-effect of handling a message.
- these generated messages are enqueued into the simulator queue and eventually delivered.

## Non-Goals
- No random scheduling — new messages are enqueued at the end of the queue (FIFO).
- No max-steps guard — infinite loops from circular messaging are the caller's responsibility.

## Background
The state machine's ability of generating messages makes communication richer — the system interacts with itself.

## Interface

### Updated `StateMachine` trait

```rust
pub trait StateMachine {
    fn on_message(&mut self, msg: &Message) -> anyhow::Result<Vec<(String, Message)>>;
}
```

Returns `Ok(vec)` where each element is `(destination_name, message)` to be enqueued. Returns `Err` on failure.

### Updated `Simulator::step()`
- Calls `on_message` on the target machine.
- On `Ok(outgoing)`: enqueues each `(destination, msg)` as a new `Event::SendMessage` at the back of the queue.
- On `Err(e)`: logs the error via `tracing::error!` and continues processing (does not stop).

### Example Usage

```rust
pub struct Echo;

impl StateMachine for Echo {
    fn on_message(&mut self, msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
        Ok(vec![]) // no outgoing messages
    }
}

pub struct Relay {
    pub forward_to: String,
}

impl StateMachine for Relay {
    fn on_message(&mut self, msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
        Ok(vec![(self.forward_to.clone(), Message::Hello)])
    }
}
```

## Technical Approach
- Change `on_message` signature to return `anyhow::Result<Vec<(String, Message)>>`.
- Add `anyhow` dependency to `Cargo.toml`.
- Update `Simulator::step()` to collect outgoing messages and enqueue them as `Event::SendMessage`.
- On error from `on_message`, log with `tracing::error!` and continue.
- Update `Echo` impl and all test impls to return `Ok(vec![])`.
- Add tests for outgoing message delivery and error handling.

## Constraints
- Performance: none
- Compatibility: breaking change to `StateMachine` trait
- Dependencies: add `anyhow`

## Edge Cases
| Case | Expected Behavior |
|------|-------------------|
| `on_message` returns empty vec | No new events enqueued, normal operation |
| `on_message` returns error | Log error, skip outgoing messages, continue queue |
| Machine sends to itself | Allowed — message enqueued and delivered on a later step |
| Circular messaging (a→b→a→...) | Runs until queue is drained; no guard (caller's responsibility) |
| Generated message targets nonexistent machine | Handled by existing "skip with warning" logic in step |

## Open Questions
None — all questions resolved in iterations 1-2.

## References
- `.specs/simulator/spec.md` — prior simulator spec
- `.specs/state-machine-architecture/spec.md` — original trait design
