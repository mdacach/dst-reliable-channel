use std::collections::BinaryHeap;

use crate::Message;

/// Top-level event type distinguishing external stuff (user requests,
/// passage of time) from inter-machine communication.
#[derive(PartialEq, Eq)]
pub enum Event {
    External(ExternalEvent),
    Internal(InternalEvent),
}

/// Externally-originated event. Not subject to network fault injection.
///
/// These events represent stimuli from outside the system under test (user
/// requests, passage of time). Making their delivery unreliable would just
/// make testing harder for no benefit.
#[derive(PartialEq, Eq)]
pub enum ExternalEvent {
    /// Request the sender to transmit a payload. The simulator delivers
    /// this as a [`Message::SendRequest`] to the sender state machine.
    SendRequest { payload: Vec<u8> },
    /// Advance time for a specific state machine without delivering a message.
    /// Used to trigger time-driven behavior such as retransmission when no
    /// messages are arriving ("dead air").
    Tick { to: String },
    /// Advance time for all registered state machines. Expanded into
    /// per-machine ticks by the simulator at processing time.
    TickAll,
}

/// Internally-originated event. Subject to network fault injection.
///
/// These are messages between state machines (e.g., [`Sender`]-originated
/// [`Message::Data`]). Because we're simulating communication through the
/// network, these events are subject to drops, duplicates, and reordering.
#[derive(PartialEq, Eq)]
pub enum InternalEvent {
    /// Deliver a message to a specific state machine.
    Deliver { to: String, msg: Message },
}

/// An event tagged with a logical timestamp for simulated delivery ordering.
///
/// A logical timestamp lets us simulate time itself — for instance, to simulate
/// message delivery delay (and reordering).
///
/// Events with equal timestamps are processed in insertion order (FIFO),
/// determined by the auto-incrementing `sequence_number` field assigned by
/// [`EventQueue`].
#[derive(PartialEq, Eq)]
struct TimestampedEvent {
    /// Logical timestamp for when the event should be processed.
    timestamp: u64,
    /// Insertion sequence number. Monotonically increasing across all events
    /// in a given [`EventQueue`]. Used as a tiebreaker when timestamps are
    /// equal, giving FIFO ordering.
    sequence_number: u64,
    /// The event itself!
    event: Event,
}

impl PartialOrd for TimestampedEvent {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for TimestampedEvent {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        // Events are sorted first by lower timestamp, then by lower sequence number.
        // `reverse()` is used since `BinaryHeap` is a max-heap by default.
        self.timestamp
            .cmp(&other.timestamp)
            .then(self.sequence_number.cmp(&other.sequence_number))
            .reverse()
    }
}

/// A stable min-heap of [`TimestampedEvent`]s.
///
/// Events with the lowest timestamp are processed first. Events with equal
/// timestamps are processed in insertion order (FIFO).
pub(super) struct EventQueue {
    queue: BinaryHeap<TimestampedEvent>,
    next_sequence_number: u64,
}

impl EventQueue {
    pub(super) fn new() -> Self {
        Self {
            queue: BinaryHeap::new(),
            next_sequence_number: 0,
        }
    }

    pub(super) fn insert(&mut self, timestamp: u64, event: Event) {
        self.queue.push(TimestampedEvent {
            timestamp,
            sequence_number: self.next_sequence_number,
            event,
        });
        self.next_sequence_number += 1;
    }

    pub(super) fn next(&mut self) -> Option<(u64, Event)> {
        self.queue.pop().map(|te| (te.timestamp, te.event))
    }
}
