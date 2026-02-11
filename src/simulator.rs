mod event;
mod tests;

use std::collections::BTreeMap;

use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::{Message, StateMachine};

pub use event::ExternalEvent;

use event::{Event, EventQueue, InternalEvent};

/// Maximum number of duplicate copies per message to prevent runaway
/// duplication when `duplicate_probability` is at or near 1.0.
const MAX_DUPLICATES: u32 = 10;


#[derive(Debug, Clone)]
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
    /// Jitter range for internal message delivery. When `0`, all messages are
    /// scheduled at `clock + 1` (no reordering). When positive, each message's
    /// delivery timestamp is sampled uniformly from
    /// `clock + 1 ..= clock + jitter_range`, which can cause reordering.
    pub jitter_range: u64,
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

        let jitter = config.jitter_range;
        let bitflip = config.bitflip_probability;
        for _ in 0..copies {
            let timestamp = if jitter > 0 {
                // Jitter relative to current simulated time.
                self.clock + 1 + deterministic_rng.random_range(0..jitter)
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
    /// [`tick`](StateMachine::tick) before delivery so that time-driven
    /// behavior (e.g., retransmission) fires before the message is processed.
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
                tracing::debug!(t = self.clock, to = %to, "tick");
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
                tracing::debug!(t = self.clock, "tick_all");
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
                tracing::debug!(t = self.clock, payload_len = payload.len(), "send_request");
                self.deliver(
                    "sender",
                    Message::SendRequest { payload },
                    &mut all_outgoing,
                );
            }
            Event::Internal(InternalEvent::Deliver { to, msg }) => {
                tracing::debug!(t = self.clock, to = %to, msg = ?msg, "deliver");
                self.deliver(&to, msg, &mut all_outgoing);
            }
        }

        if !all_outgoing.is_empty() {
            tracing::debug!(
                t = self.clock,
                count = all_outgoing.len(),
                outgoing = ?all_outgoing.iter().map(|(to, msg)| (to.as_str(), msg)).collect::<Vec<_>>(),
                "outgoing messages"
            );
        }

        self.enqueue_outgoing(all_outgoing);
        true
    }

    pub fn run(&mut self) {
        while self.step() {}
    }
}
