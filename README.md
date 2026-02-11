# reliable-channel

A reliable message delivery protocol tested via deterministic simulation with fault injection.

This project is an experiment with **deterministic simulation testing** (DST) —
a technique for testing distributed systems by simulating a bunch of stuff.
My main references were:

- [A Theater of State Machines][theater] from Polar Signals, and
- [sled simulation guide][sled-sim] by Tyler Neely.

[theater]: https://www.polarsignals.com/blog/posts/2025/07/08/dst-rust
[sled-sim]: http://sled.rs/simulation.html

## Code Stuff

### State Machines

```rust
pub trait StateMachine {
    fn on_message(&mut self, msg: Message, at_time: u64) -> OutgoingMessages;
    fn tick(&mut self, at_time: u64) -> OutgoingMessages;
}
```

- `on_message` — react to an incoming message, like receiving data.
- `tick` — react to the passage of time, like triggering retransmission for
  message that hasn't been acknowledged.

The state machine + message passing model makes it easier to simulate failures —
for instance, unstable networking is represented by simply the simulator
dropping messages.

### Sender

Implements a **stop-and-wait** protocol:

- Assigns sequential IDs starting from 0.
- Sends one `Data { id, payload, checksum }` message at a time.
- Buffers subsequent `SendRequest`s while waiting for an ACK.
- Retransmits after a configurable timeout if no ACK has arrived.

### Receiver

Receives stuff, sometimes:

- Validates payload integrity via XOR-fold checksum.
- Deduplicates already-seen messages.

### Simulator

A discrete event simulator driving the state machines that simulates dropped
messages, duplicate delivery, corrupted payloads and delivery delay.

### Property-based tests

Generated event sequences of interleaved send requests and passing of time. Also
generates various network conditions with respect to message delivery.

1. **`ordered_delivery`** — after the simulation completes all steps, the
receiver's payloads exactly match the sent payloads in order.
2. **`step_by_step_ordered_delivery`** — after *every* simulation step, the
received payloads are a prefix of the sent payloads. This is a stronger property
that in fact would fail if we were to implement "reassembly" at the receiver
side.
   

## Out of scope

This is a focused experiment with the clear goal of letting myself experiment
with deterministic simulation testing. Extra features (such as sliding windows
or out-of-order reassembly) or code improvements would be fun, but probably not
the best use of my time given the clear goal above. I will be pouring extra
efforts in other projects instead.
