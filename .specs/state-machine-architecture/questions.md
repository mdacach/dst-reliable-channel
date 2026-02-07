# Q&A Log: State Machine Architecture

Iteration history from `/iterate-spec` sessions.

---

## Iteration 1 - 2026-02-07

### Questions Asked

**Clarifications**

1. The spec says "state machines that handle messages." Should each state machine define its own message type (via an associated type on the trait), or should there be a single unified message enum shared across all state machines?
   **Answer:** A single unified message `enum` that is shared across all state machines.

2. What should the return type of the message handler be? Options include: (a) a list of outbound messages/effects to emit, (b) a `Result` indicating success/failure, (c) nothing (pure state mutation), or (d) some combination?
   **Answer:** (c), nothing.

3. The project is called "reliable-channel" — does the state machine architecture need to be generic/reusable, or is it specifically being designed toward modeling a reliable channel protocol (e.g., something like TCP-style ack/retransmit)?
   **Answer:** Generic and reusable.

**Rust-Specific Design**

4. Should state machines use an enum-based state representation (where each variant is a distinct state with its own data), or a struct with a state field? Enum-based makes invalid states unrepresentable but can be verbose; struct-based is simpler but allows invalid combinations.
   **Answer:** Enum-based representation.

5. Should the trait be generic over the message type (`trait StateMachine<M>`), use an associated type (`trait StateMachine { type Message; }`), or use a concrete type? This affects composability and how different state machines interact.
   **Answer:** Use a concrete type.

6. Should state transitions be modeled as consuming `self` and returning a new state (ownership-transfer style), or as `&mut self` mutation? Ownership-transfer prevents accidental use of stale state but requires more boilerplate.
   **Answer:** Ownership.

**Edge Cases**

7. Should there be any concept of a "terminal" or "completed" state that a state machine can reach, after which it refuses further messages? Or do all state machines run indefinitely?
   **Answer:** No.

**Constraints**

8. Should the architecture be `no_std`-compatible, or is `std` fine? This affects which types and traits are available (e.g., `Box`, `String`, `HashMap`).
   **Answer:** `std` is fine.

### Spec Changes Made
- (pending iteration 2)

---

## Iteration 2 - 2026-02-07

### Questions Asked

**Clarifications**

1. You said the trait should use a concrete message type, but also be generic/reusable. These seem to conflict — a concrete type ties the trait to a specific project's message enum. Did you mean: (a) the trait uses an associated type (`type Message`) so each implementor picks its own, but there's one shared concrete enum in *this* project, or (b) the trait literally has `fn handle(self, msg: Message) -> Self` where `Message` is a specific enum defined in the crate?
   **Answer:** (b). 

2. With ownership-transfer (`self` consumed), the handler must return the new state — otherwise the value is dropped. So the signature would be something like `fn handle(self, msg: Message) -> Self`. When you said "returns nothing," did you mean no *side-effects/outbound messages* (but it still returns the new state), correct?
   **Answer:** Great question. Do it with `&mut` then, instead of ownership-transfer.

3. For the "bare minimum" unified message enum — should it start empty (just a placeholder), or should it have a small set of starter variants (e.g., `Tick`, `Custom(String)`, etc.)? What's the minimum you want to see?
   **Answer:** Create a small enum that simply contains a `Hello` message.

### Spec Changes Made
- Reversed ownership-transfer to `&mut self` mutation per answer #2
- Resolved concrete-type vs. reusable tension: trait uses concrete `Message` enum from this crate
- Added `Hello` variant to `Message` enum
- Updated spec status to **Ready**
- Filled in all sections: Goal, Interface (with code examples), Technical Approach, Constraints, Edge Cases
- Cleared Open Questions
