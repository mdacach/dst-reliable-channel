# Q&A Log: Sender and Receiver

Iteration history from `/iterate-spec` sessions.

---

## Iteration 1 - 2026-02-07

### Questions Asked

**Clarifications**

1. What does "data" look like? The current `Message` enum only has `Hello`. Should we add a `Data(Vec<u8>)` variant, a `Data(String)` variant, or something simpler like `Data(u32)` where the payload is just a number? Simpler payloads make testing easier.
   **Answer:** Make the payload be a `Vec<u8>`.

2. How does the simulator trigger the sender? The spec says "simulator injects send request events." Should this be: (a) a new `Message` variant like `Message::SendRequest { payload: ... }` that the simulator sends to the sender, which then wraps it in a `Data` message and forwards to receiver, or (b) a new `Event` variant like `Event::InjectData { payload: ... }` that the simulator handles specially?
   **Answer:** (a): the simulator must communicated with Sender through `on_message()` with a message. What triggers this message could be an event at the simulatr level, though.

3. Should Sender know the receiver's name at construction time (e.g., `Sender::new("receiver")`), or should the destination be part of the send request?
   **Answer:** Make Sender know the receiver's name at construction time — works fine because we only have one sender and one receiver.

4. The spec mentions "in order" delivery testing. Since the simulator is FIFO and there's no fault injection yet, messages will always arrive in order. Should the test still explicitly verify ordering (to set up the assertion for when faults are added later), or just verify all messages arrive?
   **Answer:** Explicitly verify that data arrived/was processed in order.

**Integration**

5. What happens to `Echo` and the `Hello` message variant? Should we: (a) remove them since they're no longer relevant, (b) keep them alongside the new types, or (c) replace `Hello` with the new message variants?
   **Answer:** They're no longer relevant. You can remove them if easier.

6. For the property-based test — should we add `proptest` as a dev-dependency now, or use a simpler approach like a loop with varying message counts?
   **Answer:** Property-based tests are extremely important. Please already start doing it, and put effort in creating the best property-based test that you can.

### Spec Changes Made
- Filled in Interface: `Message` enum with `SendRequest`/`Data`, `Sender` struct, `Receiver` struct, example usage
- Filled in Technical Approach with concrete steps
- Filled in Edge Cases table
- Filled in Constraints (breaking change, `proptest` dev-dep)
- Cleared Open Questions
- Updated status to Ready
