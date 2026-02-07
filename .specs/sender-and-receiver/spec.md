# Specification: Sender and Receiver

**Status:** Implemented + Tested
**Created:** 2026-02-07
**Last Updated:** 2026-02-07

## Goal
We're updating the code so that it turns into a channel of messages between two state machines:
a sender and a receiver. The Simulator injects "send request" events in the queue, and Sender creates messages for Receiver.

Success looks like:
- Receiver receives messages sent by Sender
- Simulator delivers a `SendRequest` message to Sender, which wraps the payload and forwards a `Data` message to Receiver
- A comprehensive property-based test verifying Receiver receives all data, in order

## Non-Goals
- No protocol for reliable communication — no ACKs, no sequence numbers, no retries.
- No fault injection.

## Background
This project is morphing into a reliable channel project. We're going to start simply with
very bare communication between sender and receiver, but eventually increment it into a
robust protocol.

## Interface

### Updated `Message` enum

```rust
pub enum Message {
    /// Simulator → Sender: request to send this payload to the receiver.
    SendRequest { payload: Vec<u8> },
    /// Sender → Receiver: data in transit.
    Data { payload: Vec<u8> },
}
```

### `Sender` struct

```rust
pub struct Sender {
    receiver_name: String,
}

impl Sender {
    pub fn new(receiver_name: impl Into<String>) -> Self { ... }
}
```

On receiving `SendRequest { payload }`, emits `(receiver_name, Data { payload })`.
Ignores other message variants.

### `Receiver` struct

```rust
pub struct Receiver {
    received: Vec<Vec<u8>>,
}
```

On receiving `Data { payload }`, appends `payload` to `received`.
Ignores other message variants.

### Example Usage

```rust
let mut sim = Simulator::new();
sim.register("sender", Box::new(Sender::new("receiver")));
sim.register("receiver", Box::new(Receiver::new()));

sim.enqueue(Event::SendMessage {
    to: "sender".into(),
    msg: Message::SendRequest { payload: vec![1, 2, 3] },
});

sim.run();
// receiver.received == [vec![1, 2, 3]]
```

## Technical Approach
- Remove `Echo` struct and `Message::Hello` variant.
- Add `Message::SendRequest` and `Message::Data` variants with `Vec<u8>` payloads.
- Implement `Sender` struct with `receiver_name` field, forwarding payloads as `Data`.
- Implement `Receiver` struct collecting payloads into `received: Vec<Vec<u8>>`.
- Add `proptest` as dev-dependency for property-based testing.
- Property-based test: generate arbitrary sequences of `Vec<u8>` payloads, send them all through the simulator, assert Receiver's collected data matches the input sequence exactly (same values, same order).
- Update existing simulator tests to use new message variants.

## Constraints
- Performance: none
- Compatibility: breaking change — removes `Hello` and `Echo`
- Dependencies: add `proptest` (dev-dependency)

## Edge Cases
| Case | Expected Behavior |
|------|-------------------|
| Sender receives `Data` message | Ignores it (not a `SendRequest`) |
| Receiver receives `SendRequest` | Ignores it (not a `Data`) |
| Empty payload `vec![]` | Delivered normally, Receiver stores empty vec |

## Open Questions
None — all questions resolved in iteration 1.

## References
- `.specs/simulator/spec.md` — simulator architecture
- `.specs/outgoing-messages/spec.md` — outgoing message support
