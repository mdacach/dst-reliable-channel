# reliable-channel

A reliable message delivery protocol relying on explicit acknowledgements and timeout-based retransmissions.

This project is an experiment with **deterministic simulation testing** (DST) and **model checking** (TLA+ & Alloy)
My main references were:

- [A Theater of State Machines][theater] from Polar Signals
- [sled simulation guide][sled-sim] by Tyler Neely
- [Lamport's TLA+ Video Course][lamport-video]
- [Learn TLA+][learn-tla] and [Hillel Wayne's blog][hillel]
- [Practical Alloy][practical-alloy]

[theater]: https://www.polarsignals.com/blog/posts/2025/07/08/dst-rust
[sled-sim]: http://sled.rs/simulation.html
[lamport-video]: http://lamport.azurewebsites.net/video/videos.html
[learn-tla]: https://learntla.com
[hillel]: https://www.hillelwayne.com
[practical-alloy]: https://practicalalloy.org/

## Model Checking

### TLA+ (`tla/ReliableChannel.tla`)

Models the network as a sequence of records and tracks progress with sets
(`sent`, `delivered`, `acked`). Checks safety properties (type invariant, set
contiguity, stop-and-wait ordering, no ACK without delivery) and liveness (all
messages eventually delivered and ACKed). Uses WF on sender actions and SF on
receiver/ACK actions.

### Alloy 6 (`alloy/ReliableChannel.als`)

Models the network as a set of message atoms (no duplicate messages in flight —
different from TLA+) and uses integer counters instead of sets. Checks safety
properties (bounded ACK count, receiver at most one ahead of sender, received
messages must have been in the network at least `once`) and liveness (all
messages eventually received and ACKed). Fairness is expressed as
`always (P implies eventually Q)` — per-state obligations rather than TLA+'s
action-level WF/SF.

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

This is a focused effort for experimenting with deterministic simulation testing
and model checking. Extra features (such as sliding windows or out-of-order
reassembly) or code improvements would be fun, but probably not the best use of
my time given the goal.
