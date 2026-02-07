# Q&A Log: Outgoing Messages

Iteration history from `/iterate-spec` sessions.

---

## Iteration 1 - 2026-02-07

### Questions Asked

**Clarifications**

1. The spec says `on_message` should return `Vec<(Message, destination)>`. Should `destination` be a `String` (matching the current machine naming), or a new type? And should this return type be a `Vec`, or would a small fixed-size container (e.g., `SmallVec` or just an iterator) be preferred?
   **Answer:** `destination` should be a string with the name of the state machine that shall received that `Message`. `Vec` is fine.

2. Should a state machine be able to send a message to itself? If machine "a" handles a message and emits `("a", Message::Hello)`, should the simulator enqueue and deliver that?
   **Answer:** It's allowed, but if it's simpler to prevent it that's okay.

3. The spec says "returns a result of vec." Does "result" mean `Result<Vec<...>, E>` (i.e., the handler can now fail), or just the word "result" meaning "the return value"? The previous simulator spec explicitly deferred error handling.
   **Answer:** The handler can now fail, and the simulator should handle those errors (for now, keep it simple).

**Integration**

4. This changes the `StateMachine` trait signature, which breaks the existing `Echo` impl and all test `Counter` impls. Should `Echo` return an empty vec (no outgoing messages), or should it be replaced with a more interesting example that actually generates a reply?
   **Answer:** For simpler state machines, it's fine to simply return an empty vec. Let's keep `Echo` for now.

5. Should `step()` process only the original event and enqueue any generated messages for later steps, or should it recursively process all transitively generated messages in one call? (The spec says `run()` handles generated messages — confirming that `step` just enqueues and returns.)
   **Answer:** `step()` should process only the current event, and enqueue generated messages for later steps.

**Edge Cases**

6. Is there a limit on how many messages a single `on_message` call can generate, or is it unbounded?
   **Answer:** It's unbounded by the system.

7. If machine "a" sends to machine "b" which sends back to "a" indefinitely, this creates an infinite loop in `run()`. Should there be a max-steps guard, or is that the caller's responsibility?
   **Answer:** That's the caller's responsibility.

### Spec Changes Made
- Filled in Interface with updated trait signature and simulator behavior
- Filled in Example Usage with Echo and Relay
- Filled in Technical Approach
- Filled in Edge Cases table
- Filled in Constraints and References

---

## Iteration 2 - 2026-02-07

### Questions Asked

**Error Handling**

1. What error type should `on_message` use? Options: (a) `Box<dyn std::error::Error>` (simple, no deps), (b) `anyhow::Error` (ergonomic, adds dep), (c) a custom error enum defined in this crate?
   **Answer:** `anyhow`.

2. When `on_message` returns an error, what should the simulator do? (a) Log the error and continue processing the queue, (b) stop processing and return the error from `step()`/`run()`, (c) log and continue but collect errors for the caller to inspect later?
   **Answer:** (a). 

### Spec Changes Made
- Confirmed `anyhow` as error type
- Confirmed log-and-continue error strategy
- Updated spec status to Ready
