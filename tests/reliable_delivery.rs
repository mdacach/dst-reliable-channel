use proptest::prelude::*;
use proptest::property_test;
use reliable_channel::simulator::{ExternalEvent, FaultConfig, Simulator};
use reliable_channel::{ReceivedData, Receiver, Sender};
use std::cell::RefCell;
use std::rc::Rc;

type Payloads = Vec<Vec<u8>>;

#[derive(Debug, Clone)]
enum GenerateEvent {
    SendRequest { data: Vec<u8> },
    TickSender,
    TickReceiver,
    TickAll,
}

fn event_strategy() -> impl Strategy<Value = GenerateEvent> {
    prop_oneof![
        1 => prop::collection::vec(any::<u8>(), 0..1000)
                 .prop_map(|data| GenerateEvent::SendRequest { data }),
        1 => Just(GenerateEvent::TickSender),
        1 => Just(GenerateEvent::TickReceiver),
        1 => Just(GenerateEvent::TickAll),
    ]
}

fn actions_strategy(max_len: usize) -> impl Strategy<Value = Vec<(GenerateEvent, u8)>> {
    prop::collection::vec((event_strategy(), any::<u8>()), 0..max_len)
}

fn fault_config_strategy() -> impl Strategy<Value = FaultConfig> {
    (
        any::<u64>(),
        0.0..=0.9f64,
        0.0..=0.9f64,
        0.0..=0.9f64,
        0..=100u64,
    )
        .prop_map(
            |(
                seed,
                drop_probability,
                duplicate_probability,
                bitflip_probability,
                jitter_range,
            )| {
                FaultConfig {
                    seed,
                    drop_probability,
                    duplicate_probability,
                    bitflip_probability,
                    jitter_range,
                }
            },
        )
}

/// Convert a sequence of `(GenerateEvent, u8)` pairs into simulator events.
///
/// The `u8` delta is accumulated into a monotonic timestamp. Returns the list
/// of sent payloads (in send order) and the final timestamp, so callers can
/// append a retransmission tail.
fn materialize_actions(sim: &mut Simulator, actions: &[(GenerateEvent, u8)]) -> (Payloads, u64) {
    let mut current_clock = 0u64;
    let mut sent_data = Vec::new();
    for (action, delta) in actions {
        current_clock += *delta as u64;
        match action {
            GenerateEvent::SendRequest { data } => {
                sim.enqueue_external(
                    ExternalEvent::SendRequest {
                        payload: data.clone(),
                    },
                    current_clock,
                );
                sent_data.push(data.clone());
            }
            GenerateEvent::TickSender => {
                sim.enqueue_external(
                    ExternalEvent::Tick {
                        to: "sender".into(),
                    },
                    current_clock,
                );
            }
            GenerateEvent::TickReceiver => {
                sim.enqueue_external(
                    ExternalEvent::Tick {
                        to: "receiver".into(),
                    },
                    current_clock,
                );
            }
            GenerateEvent::TickAll => {
                sim.enqueue_external(ExternalEvent::TickAll, current_clock);
            }
        }
    }
    (sent_data, current_clock)
}

// REMARK: This is interesting. Claude generated this of its own volition when I
// asked it to "append enough ticks" or something. And it actually looks
// sensible — would it ever _not_ look sensible with LLMs? but anyway, it does.
// It didn't do a good job of explaining it though, so I've made changes and
// added my own comments to the function's body.

/// Enqueue sender ticks after the generated events to drive retransmission
/// until all in-flight messages are delivered.
///
/// The tail length adapts to the fault configuration: higher drop/bitflip
/// probabilities need more retransmission attempts. For each message, we
/// compute enough attempts so that P(at least one round-trip succeeds) >
/// 1 - 1e-6, then multiply by the retransmission timeout.
///
/// This is still a heuristic — it assumes independent Bernoulli trials, which
/// is approximately true for our fault model. Under adversarial RNG seeds it's
/// theoretically possible (though astronomically unlikely) to exhaust the
/// budget.
fn enqueue_retransmission_tail(
    sim: &mut Simulator,
    after: u64,
    sent_count: usize,
    config: &FaultConfig,
    retransmit_timeout: u64,
) {
    // For a message to successfully be received, it needs:
    // 1. its payload to not be corrupted.
    // 2. its transmission to not get dropped.
    // 3. its acknowledgement to not get dropped.
    // Note that ACKs can not be corrupted under our model.
    let not_dropped = 1.0 - config.drop_probability;
    let not_corrupted = 1.0 - config.bitflip_probability;
    let delivered = not_corrupted * not_dropped * not_dropped;

    // Our overall strategy, then, is to make enough "time" pass so that each
    // message we send has a very high probability of being delivered
    // successfully. We also treat each message independently — let's come up
    // with the #attempts that makes one single message be reliably delivered,
    // and then multiply it by each message.

    // High probability of being delivered: 1.0 - 1e-6 (a lot of nines!).
    // From Bernouilli trials, with `p` probability of success, the #attempts
    // (N) must be bigger than ln(1.0 - 1e-6) / ln (1 - p);
    let attempts_per_message =
        ((-6.0 * std::f64::consts::LN_10) / (1.0 - delivered).ln()).ceil() as u64;

    let tail_len = sent_count as u64 * attempts_per_message * retransmit_timeout + 500;
    for t in (after + 1)..=(after + tail_len) {
        sim.enqueue_external(
            ExternalEvent::Tick {
                to: "sender".into(),
            },
            t,
        );
    }
}

fn channel_with_faults(
    config: FaultConfig,
    retransmit_timeout: u64,
) -> (Rc<RefCell<ReceivedData>>, Simulator) {
    let (received_data, receiver_machine) = Receiver::new("sender");
    let mut sim = Simulator::with_faults(config);
    sim.register("sender", Box::new(Sender::new("receiver", retransmit_timeout)));
    sim.register("receiver", Box::new(receiver_machine));
    (received_data, sim)
}

/// Checks that after the simulation completes, the receiver's payloads match
/// the sent payloads exactly, in order.
///
/// Catches: dropped messages (incomplete delivery), reordering, duplicate
/// delivery, and any corruption that changes the payload value.
#[property_test]
fn ordered_delivery(
    #[strategy = actions_strategy(50)] actions: Vec<(GenerateEvent, u8)>,
    #[strategy = fault_config_strategy()] config: FaultConfig,
    #[strategy = 1..=20u64] retransmit_timeout: u64,
) -> Result<(), TestCaseError> {
    let (received, mut sim) = channel_with_faults(config.clone(), retransmit_timeout);
    let (sent_payloads, last_time) = materialize_actions(&mut sim, &actions);
    enqueue_retransmission_tail(&mut sim, last_time, sent_payloads.len(), &config, retransmit_timeout);

    sim.run();

    // The receiver must have every payload, in exactly the order sent.
    let received = received.borrow();
    prop_assert_eq!(received.payloads(), &sent_payloads[..]);
    Ok(())
}

/// Invariant checked at every simulation step: the received payloads are always
/// a prefix of the sent payloads, and all payloads are delivered by the end.
///
/// Catches: transient ordering violations mid-simulation that would be invisible
/// to a run-to-completion test — e.g. a payload delivered out of order then
/// "fixed" by later events.
///
/// In fact, if we allowed for out-of-order delivery with the receiver patching
/// them together after-the-fact, this test would fail. But we don't allow that,
/// so this test doesn't fail.
#[property_test]
fn step_by_step_ordered_delivery(
    #[strategy = actions_strategy(30)] actions: Vec<(GenerateEvent, u8)>,
    #[strategy = fault_config_strategy()] config: FaultConfig,
    #[strategy = 1..=20u64] retransmit_timeout: u64,
) -> Result<(), TestCaseError> {
    let (received, mut sim) = channel_with_faults(config.clone(), retransmit_timeout);
    let (sent_payloads, last_time) = materialize_actions(&mut sim, &actions);
    enqueue_retransmission_tail(&mut sim, last_time, sent_payloads.len(), &config, retransmit_timeout);

    while sim.step() {
        let received = received.borrow();
        let n = received.len();
        // Can't have received more payloads than were sent.
        prop_assert!(
            n <= sent_payloads.len(),
            "received {} payloads but only sent {}",
            n,
            sent_payloads.len()
        );
        // What we've received so far must match the first n sent payloads.
        prop_assert_eq!(
            received.payloads(),
            &sent_payloads[..n],
            "received payloads are not a prefix of sent payloads at step with {} received",
            n
        );
    }

    // After the simulation completes, everything must have been delivered.
    let received = received.borrow();
    prop_assert_eq!(received.len(), sent_payloads.len());
    Ok(())
}
