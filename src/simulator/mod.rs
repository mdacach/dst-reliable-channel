mod tests;

use std::collections::{BTreeMap, BinaryHeap};

use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::{Message, StateMachine};

/// Maximum number of duplicate copies per message to prevent runaway
/// duplication when `duplicate_probability` is at or near 1.0.
const MAX_DUPLICATES: u32 = 10;

/// Range for timestamp jitter when `delay` is enabled. A message's delivery
/// timestamp is sampled uniformly from `clock + 1..=clock + JITTER_RANGE`.
pub const JITTER_RANGE: u64 = 10;

pub struct FaultConfig {
    /// Seed for the deterministic RNG. Two runs with the same seed and the same
    /// sequence of events will produce identical results, making failures
    /// reproducible.
    pub seed: u64,
    /// Probability that any given internal message is dropped (never delivered).
    /// Range: `0.0` (no drops) to `1.0` (drop everything).
    pub drop_probability: f64,
    /// Probability that a surviving message is duplicated. Duplication is
    /// applied repeatedly (geometrically) up to [`MAX_DUPLICATES`] copies.
    /// Range: `0.0` (no duplicates) to `1.0` (always duplicate).
    pub duplicate_probability: f64,
    /// Probability that a [`Message::Data`] payload is corrupted by flipping
    /// one random bit. Applied independently to each copy (including
    /// duplicates). Only affects `Data` messages — `Ack` has no payload.
    /// Range: `0.0` (no corruption) to `1.0` (always corrupt).
    pub bitflip_probability: f64,
    /// When `true`, internal messages are delivered with random jitter in
    /// `1..=JITTER_RANGE` time units after the current clock, which can cause
    /// reordering. When `false`, all copies are scheduled at `clock + 1`.
    pub delay_message_delivery: bool,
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

#[derive(PartialEq, Eq)]
pub enum Event {
    External(ExternalEvent),
    Internal(InternalEvent),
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
/// determined by the auto-incrementing `seq` field assigned by [`EventQueue`].
struct TimestampedEvent {
    timestamp: u64,
    /// Insertion sequence number. Monotonically increasing across all events
    /// in a given [`EventQueue`]. Used as a tiebreaker when timestamps are
    /// equal, giving FIFO ordering.
    sequence_number: u64,
    event: Event,
}

impl PartialEq for TimestampedEvent {
    fn eq(&self, other: &Self) -> bool {
        self.sequence_number == other.sequence_number
    }
}

impl Eq for TimestampedEvent {}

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
            .then(self.sequence_number.cmp(&other.sequence_number)).reverse()
    }
}

/// A stable min-heap of [`TimestampedEvent`]s.
///
/// Events with the lowest timestamp are processed first. Events with equal
/// timestamps are processed in insertion order (FIFO).
struct EventQueue {
    queue: BinaryHeap<TimestampedEvent>,
    next_sequence_number: u64,
}

impl EventQueue {
    fn new() -> Self {
        Self {
            queue: BinaryHeap::new(),
            next_sequence_number: 0,
        }
    }

    fn insert(&mut self, timestamp: u64, event: Event) {
        self.queue.push(TimestampedEvent {
            timestamp,
            sequence_number: self.next_sequence_number,
            event,
        });
        self.next_sequence_number += 1;
    }

    fn next(&mut self) -> Option<(u64, Event)> {
        self.queue.pop().map(|te| (te.timestamp, te.event))
    }
}

pub struct Simulator {
    /// Registered state machines, keyed by name. Uses [`BTreeMap`] so that
    /// iteration order (e.g., in [`ExternalEvent::TickAll`]) is deterministic
    /// regardless of insertion order.
    state_machines: BTreeMap<String, Box<dyn StateMachine>>,
    /// Priority queue driving the simulation. Events with the lowest timestamp
    /// are processed first.
    event_queue: EventQueue,
    /// Current simulated time. Only updated when popping events from the queue.
    clock: u64,
    /// Fault injection configuration. `None` means no faults — messages are
    /// delivered reliably at `clock + 1`.
    fault_config: Option<FaultConfig>,
    /// Deterministic RNG for fault injection decisions. Uses ChaCha8 (a named,
    /// portable algorithm) so that a given seed produces identical results
    /// across platforms and compiler versions — unlike the default `StdRng`
    /// which may change algorithms between releases.
    rng: Option<ChaCha8Rng>,
}

impl Default for Simulator {
    fn default() -> Self {
        Self::no_faults()
    }
}

impl Simulator {
    /// Create a simulator with no fault injection. Events with equal timestamps
    /// are processed in insertion order (FIFO).
    pub fn no_faults() -> Self {
        Self {
            state_machines: BTreeMap::new(),
            event_queue: EventQueue::new(),
            clock: 0,
            fault_config: None,
            rng: None,
        }
    }

    /// Create a simulator with fault injection. The seed in [`FaultConfig`]
    /// ensures deterministic, reproducible runs.
    pub fn with_faults(config: FaultConfig) -> Self {
        let rng = ChaCha8Rng::seed_from_u64(config.seed);
        Self {
            state_machines: BTreeMap::new(),
            event_queue: EventQueue::new(),
            clock: 0,
            fault_config: Some(config),
            rng: Some(rng),
        }
    }

    pub fn register(&mut self, name: impl Into<String>, machine: Box<dyn StateMachine>) {
        self.state_machines.insert(name.into(), machine);
    }

    /// Enqueue an [`ExternalEvent`] at a specific timestamp. External events
    /// are not subject to fault injection.
    pub fn enqueue_external(&mut self, event: ExternalEvent, at_time: u64) {
        self.event_queue.insert(at_time, Event::External(event));
    }

    /// Enqueue an internal event, applying fault injection if configured.
    fn enqueue_internal(&mut self, to: String, msg: Message) {
        let Some(config) = &self.fault_config else {
            // No faults: deliver one tick after current simulated time.
            let timestamp = self.clock + 1;
            self.event_queue.insert(
                timestamp,
                Event::Internal(InternalEvent::Deliver { to, msg }),
            );
            return;
        };

        let deterministic_rng = self
            .rng
            .as_mut()
            .expect("rng must be set when fault_config is set");

        if deterministic_rng.random_bool(config.drop_probability) {
            tracing::debug!(target = %to, drop_probability = config.drop_probability, "message dropped by fault injection");
            return;
        }

        // Repeated duplication is allowed, but increasingly unlikely.
        let mut copies = 1u32;
        if deterministic_rng.random_bool(config.duplicate_probability) {
            copies += 1;
            while copies < MAX_DUPLICATES
                && deterministic_rng.random_bool(config.duplicate_probability)
            {
                copies += 1;
            }
            tracing::debug!(target = %to, copies, duplicate_probability = config.duplicate_probability, "message duplicated by fault injection");
        }

        let delay = config.delay_message_delivery;
        let bitflip = config.bitflip_probability;
        for _ in 0..copies {
            let timestamp = if delay {
                // Jitter relative to current simulated time.
                self.clock + 1 + deterministic_rng.random_range(0..JITTER_RANGE)
            } else {
                self.clock + 1
            };
            let mut copy = msg.clone();
            if let Message::Data { ref mut payload, .. } = copy
                && !payload.is_empty()
                && deterministic_rng.random_bool(bitflip)
            {
                // We only simulate corruption of the payload of the message,
                // but honestly it wouldn't change much if we were to simulate
                // corruption of other fields, so let's just not do it.
                let byte_idx = deterministic_rng.random_range(0..payload.len());
                let bit_idx = deterministic_rng.random_range(0..8u8);
                payload[byte_idx] ^= 1 << bit_idx;
                tracing::debug!(target = %to, byte_idx, bit_idx, "payload corrupted by bitflip fault injection");
            }
            self.event_queue.insert(
                timestamp,
                Event::Internal(InternalEvent::Deliver {
                    to: to.clone(),
                    msg: copy,
                }),
            );
        }
    }

    /// Process outgoing messages from a state machine method call.
    fn enqueue_outgoing(&mut self, outgoing: Vec<(String, Message)>) {
        for (to, msg) in outgoing {
            self.enqueue_internal(to, msg);
        }
    }

    /// Deliver a message to a state machine by name. Performs an implicit
    /// [`tick`](StateMachine::tick) before delivery to advance the machine's
    /// time.
    fn deliver(&mut self, to: &str, msg: Message, outgoing: &mut Vec<(String, Message)>) {
        if let Some(machine) = self.state_machines.get_mut(to) {
            match machine.tick(self.clock) {
                Ok(out) => outgoing.extend(out),
                Err(e) => {
                    tracing::error!(target = %to, error = %e, "implicit tick failed");
                }
            }
            match machine.on_message(msg, self.clock) {
                Ok(out) => outgoing.extend(out),
                Err(e) => {
                    tracing::error!(target = %to, error = %e, "on_message failed");
                }
            }
        } else {
            tracing::warn!(target = %to, "no state machine with this name, skipping delivery");
        }
    }

    pub fn step(&mut self) -> bool {
        let Some((timestamp, event)) = self.event_queue.next() else {
            return false;
        };

        // Advance simulated clock to the event's timestamp.
        self.clock = timestamp;

        // Collect all outgoing messages, then enqueue after releasing the
        // mutable borrow on the state machine.
        let mut all_outgoing = Vec::new();

        match event {
            Event::External(ExternalEvent::Tick { to }) => {
                if let Some(machine) = self.state_machines.get_mut(&to) {
                    match machine.tick(self.clock) {
                        Ok(outgoing) => all_outgoing.extend(outgoing),
                        Err(e) => {
                            tracing::error!(target = %to, error = %e, "tick failed");
                        }
                    }
                } else {
                    tracing::warn!(target = %to, "no state machine with this name, skipping tick");
                }
            }
            Event::External(ExternalEvent::TickAll) => {
                for (name, machine) in &mut self.state_machines {
                    match machine.tick(self.clock) {
                        Ok(outgoing) => all_outgoing.extend(outgoing),
                        Err(e) => {
                            tracing::error!(target = %name, error = %e, "tick failed");
                        }
                    }
                }
            }
            Event::External(ExternalEvent::SendRequest { payload }) => {
                self.deliver(
                    "sender",
                    Message::SendRequest { payload },
                    &mut all_outgoing,
                );
            }
            Event::Internal(InternalEvent::Deliver { to, msg }) => {
                self.deliver(&to, msg, &mut all_outgoing);
            }
        }

        self.enqueue_outgoing(all_outgoing);
        true
    }

    pub fn run(&mut self) {
        while self.step() {}
    }
}
