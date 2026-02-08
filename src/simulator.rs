use std::collections::{BinaryHeap, HashMap};

use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::{Message, StateMachine};

/// Maximum number of duplicate copies per message to prevent runaway
/// duplication when `duplicate_probability` is at or near 1.0.
const MAX_DUPLICATES: u32 = 10;

/// Range for timestamp jitter when `delay` is enabled. A message's delivery
/// timestamp is sampled uniformly from `clock + 1..=clock + JITTER_RANGE`.
const JITTER_RANGE: u64 = 10;

pub struct FaultConfig {
    // All randomness must be seeded (and reproducible) in order to reproduce
    // simulation results.
    pub seed: u64,
    pub drop_probability: f64,
    pub duplicate_probability: f64,
    pub delay_message_delivery: bool,
    // TODO: Add "bitflip" faults when checksumming is a thing.
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub enum Event {
    /// Externally-originated event. Not subject to network fault injection.
    ///
    /// One example is an user-requested sending of data. This kind of event
    /// should not be subject to fault injection because it happens outside of
    /// the system under test. Making delivery of those events unreliable just
    /// makes testing harder for no benefit.
    External { to: String, msg: Message },
    /// Internally-originated event. Subject to network fault injection.
    ///
    /// One example is the [`Sender`]-originated [`Message::Data`] — the
    /// delivery of data to another state machine. Because we're simulating
    /// communication of state machines through the network, interval events are
    /// subject to all kinds of network conditions and faults.
    Internal { to: String, msg: Message },
}

/// An event tagged with a logical timestamp for simulated delivery ordering.
///
/// A logical timestamp lets us simulate time itself — for instance, to simulate
/// message delivery delay (and reordering).
struct TimestampedEvent {
    timestamp: u64,
    event: Event,
}

impl PartialEq for TimestampedEvent {
    fn eq(&self, other: &Self) -> bool {
        self.timestamp == other.timestamp && self.event == other.event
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
        // Reverse so that BinaryHeap (a max-heap) pops the *lowest* timestamp
        // first. Equal timestamps are broken by Event's Ord, which is arbitrary
        // but deterministic.
        self.timestamp
            .cmp(&other.timestamp)
            .reverse()
            .then(self.event.cmp(&other.event))
    }
}

/// A min-heap of [`TimestampedEvent`]s.
///
/// Events with the lowest timestamp are popped first. Events with equal
/// timestamps are ordered by [`Event`]'s `Ord` implementation.
struct EventQueue(BinaryHeap<TimestampedEvent>);

impl EventQueue {
    fn new() -> Self {
        Self(BinaryHeap::new())
    }

    fn insert(&mut self, timestamp: u64, event: Event) {
        self.0.push(TimestampedEvent { timestamp, event });
    }

    fn next(&mut self) -> Option<Event> {
        self.0.pop().map(|te| te.event)
    }
}

pub struct Simulator {
    state_machines: HashMap<String, Box<dyn StateMachine>>,
    event_queue: EventQueue,
    clock: u64,
    fault_config: Option<FaultConfig>,
    rng: Option<ChaCha8Rng>,
}

impl Default for Simulator {
    fn default() -> Self {
        Self::no_faults()
    }
}

impl Simulator {
    /// Create a simulator with no fault injection. Messages are delivered in
    /// FIFO order.
    pub fn no_faults() -> Self {
        Self {
            state_machines: HashMap::new(),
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
            state_machines: HashMap::new(),
            event_queue: EventQueue::new(),
            clock: 0,
            fault_config: Some(config),
            rng: Some(rng),
        }
    }

    pub fn register(&mut self, name: impl Into<String>, machine: Box<dyn StateMachine>) {
        self.state_machines.insert(name.into(), machine);
    }

    /// Enqueue an external event. External events are not subject to fault
    /// injection and are always delivered in FIFO order.
    pub fn enqueue_external(&mut self, to: impl Into<String>, msg: Message) {
        self.clock += 1;
        self.event_queue
            .insert(self.clock, Event::External { to: to.into(), msg });
    }

    /// Enqueue an internal event, applying fault injection if configured.
    fn enqueue_internal(&mut self, to: String, msg: Message) {
        let Some(config) = &self.fault_config else {
            // If no injected faults, simply enqueue for the next tick. Note
            // that this might not be FIFO ordering, depending on the other
            // events in the queue.
            self.clock += 1;
            self.event_queue
                .insert(self.clock, Event::Internal { to, msg });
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
            while copies < MAX_DUPLICATES && deterministic_rng.random_bool(config.duplicate_probability) {
                copies += 1;
            }
            tracing::debug!(target = %to, copies, duplicate_probability = config.duplicate_probability, "message duplicated by fault injection");
        }

        let delay = config.delay_message_delivery;
        for _message in 0..copies {
            let timestamp = if delay {
                // Jitter relative to current clock. We advance clock by 1 per
                // message so that successive messages have overlapping jitter
                // windows, producing realistic reordering.
                // TODO: We probably should not be manually advancing the clock when `tick()` is a thing.
                self.clock += 1;
                self.clock + deterministic_rng.random_range(0..JITTER_RANGE)
            } else {
                self.clock += 1;
                self.clock
            };
            self.event_queue.insert(
                timestamp,
                Event::Internal {
                    to: to.clone(),
                    msg: msg.clone(),
                },
            );
        }
    }

    pub fn step(&mut self) -> bool {
        let Some(event) = self.event_queue.next() else {
            return false;
        };
        let (to, msg) = match event {
            Event::External { to, msg } | Event::Internal { to, msg } => (to, msg),
        };
        if let Some(machine) = self.state_machines.get_mut(&to) {
            match machine.on_message(&msg) {
                Ok(outgoing) => {
                    for (to, msg) in outgoing {
                        self.enqueue_internal(to, msg);
                    }
                }
                Err(e) => {
                    tracing::error!(target = %to, error = %e, "on_message failed");
                }
            }
        } else {
            tracing::warn!(target = %to, "no state machine with this name, skipping event");
        }
        true
    }

    pub fn run(&mut self) {
        while self.step() {}
    }
}
