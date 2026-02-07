# Specification: Simulator

**Status:** Implemented + Tested
**Created:** 2026-02-07
**Last Updated:** 2026-02-07

## Goal
The current code is missing a driver to deliver messages to the state machines. The simulator will handle the delivery of messages, including user-requested ones, through an event loop with a FIFO queue.

## Non-Goals
- No fault-injection.
- No generated messages from state machines (outbound support deferred to future spec).
- No production behavior, only simple simulator.
- No error return from `on_message` (deferred to future spec).

## Background
In the desired architecture, the simulator schedules and delivers messages to state machines that optionally generate new messages. This feature gets us a step closer to that architecture — we will have state machines and messages and a simulator, but the scheduling will be crude.

## Interface

### `Event` enum
A single event type for now — delivering a message to a named state machine:

```rust
pub enum Event {
    SendMessage { to: String, msg: Message },
}
```

### `Simulator` struct
Owns state machines (keyed by string name) and a FIFO event queue:

```rust
pub struct Simulator {
    machines: HashMap<String, Box<dyn StateMachine>>,
    queue: VecDeque<Event>,
}
```

**Key methods:**
- `register(name, machine)` — add a state machine
- `enqueue(event)` — push an event to the back of the queue
- `step()` — pop and process one event; returns whether an event was processed
- `run()` — drain the queue by calling `step` in a loop

### Example Usage

```rust
let mut sim = Simulator::new();
sim.register("echo", Box::new(Echo));
sim.enqueue(Event::SendMessage {
    to: "echo".into(),
    msg: Message::Hello,
});
sim.run();
```

## Technical Approach
- `Event` enum with a `SendMessage` variant containing the target name and message.
- `Simulator` struct with a `HashMap<String, Box<dyn StateMachine>>` for machines and `VecDeque<Event>` for the FIFO queue.
- `step()` pops front of queue, looks up target machine, calls `on_message`. If target not found, log a warning via `tracing` and skip.
- `run()` loops `step()` until queue is empty.

## Constraints
- Performance: none
- Compatibility: none
- Dependencies: `tracing` for warning logs

## Edge Cases
| Case | Expected Behavior |
|------|-------------------|
| Event targets nonexistent machine | Skip with a `tracing::warn!`, continue processing |
| `run()` called with empty queue | Returns immediately |
| `step()` called with empty queue | Returns `false` (no event processed) |

## Open Questions
None — all questions resolved in iterations 1-2.

## References
Other documentation in the `formal-methods` directory, but note that this feature is a lot simpler than what's discussed there.
