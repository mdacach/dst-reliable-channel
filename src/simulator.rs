use std::collections::{HashMap, VecDeque};

use crate::{Message, StateMachine};

pub enum Event {
    SendMessage { to: String, msg: Message },
}

pub struct Simulator {
    machines: HashMap<String, Box<dyn StateMachine>>,
    queue: VecDeque<Event>,
}

impl Default for Simulator {
    fn default() -> Self {
        Self::new()
    }
}

impl Simulator {
    pub fn new() -> Self {
        Self {
            machines: HashMap::new(),
            queue: VecDeque::new(),
        }
    }

    pub fn register(&mut self, name: impl Into<String>, machine: Box<dyn StateMachine>) {
        self.machines.insert(name.into(), machine);
    }

    pub fn enqueue(&mut self, event: Event) {
        self.queue.push_back(event);
    }

    pub fn step(&mut self) -> bool {
        let Some(event) = self.queue.pop_front() else {
            return false;
        };
        match event {
            Event::SendMessage { to, msg } => {
                if let Some(machine) = self.machines.get_mut(&to) {
                    match machine.on_message(&msg) {
                        Ok(outgoing) => {
                            for (dest, out_msg) in outgoing {
                                self.queue.push_back(Event::SendMessage {
                                    to: dest,
                                    msg: out_msg,
                                });
                            }
                        }
                        Err(e) => {
                            tracing::error!(target = %to, error = %e, "on_message failed");
                        }
                    }
                } else {
                    tracing::warn!(target = %to, "no machine with this name, skipping event");
                }
            }
        }
        true
    }

    pub fn run(&mut self) {
        while self.step() {}
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    struct Counter(Rc<Cell<u32>>);

    impl StateMachine for Counter {
        fn on_message(&mut self, _msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
            self.0.set(self.0.get() + 1);
            Ok(vec![])
        }
    }

    fn counter() -> (Rc<Cell<u32>>, Box<dyn StateMachine>) {
        let count = Rc::new(Cell::new(0));
        (count.clone(), Box::new(Counter(count)))
    }

    /// Forwards every message it receives to `forward_to`.
    struct Relay(String);

    impl StateMachine for Relay {
        fn on_message(&mut self, _msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
            Ok(vec![(self.0.clone(), Message::Hello)])
        }
    }

    /// Always fails when handling a message.
    struct Failing;

    impl StateMachine for Failing {
        fn on_message(&mut self, _msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
            anyhow::bail!("something went wrong")
        }
    }

    #[test]
    fn step_delivers_message() {
        let mut sim = Simulator::new();
        sim.register("counter", counter().1);
        sim.enqueue(Event::SendMessage {
            to: "counter".into(),
            msg: Message::Hello,
        });

        assert!(sim.step());
        assert!(!sim.step()); // queue now empty
    }

    #[test]
    fn missing_target_skips_without_panic() {
        let mut sim = Simulator::new();
        sim.enqueue(Event::SendMessage {
            to: "nonexistent".into(),
            msg: Message::Hello,
        });

        assert!(sim.step()); // should not panic
        assert!(!sim.step());
    }

    #[test]
    fn delivers_to_multiple_machines() {
        let (count_a, machine_a) = counter();
        let (count_b, machine_b) = counter();

        let mut sim = Simulator::new();
        sim.register("a", machine_a);
        sim.register("b", machine_b);

        sim.enqueue(Event::SendMessage { to: "a".into(), msg: Message::Hello });
        sim.enqueue(Event::SendMessage { to: "b".into(), msg: Message::Hello });
        sim.enqueue(Event::SendMessage { to: "a".into(), msg: Message::Hello });
        sim.enqueue(Event::SendMessage { to: "a".into(), msg: Message::Hello });
        sim.enqueue(Event::SendMessage { to: "b".into(), msg: Message::Hello });

        sim.run();

        assert_eq!(count_a.get(), 3);
        assert_eq!(count_b.get(), 2);
        assert!(!sim.step()); // queue is empty
    }

    #[test]
    fn outgoing_messages_are_delivered() {
        let (count, machine) = counter();

        let mut sim = Simulator::new();
        sim.register("relay", Box::new(Relay("counter".into())));
        sim.register("counter", machine);

        // Send to relay, which forwards to counter
        sim.enqueue(Event::SendMessage { to: "relay".into(), msg: Message::Hello });

        sim.run();

        assert_eq!(count.get(), 1);
        assert!(!sim.step());
    }

    #[test]
    fn error_in_on_message_continues_processing() {
        let (count, machine) = counter();

        let mut sim = Simulator::new();
        sim.register("failing", Box::new(Failing));
        sim.register("counter", machine);

        sim.enqueue(Event::SendMessage { to: "failing".into(), msg: Message::Hello });
        sim.enqueue(Event::SendMessage { to: "counter".into(), msg: Message::Hello });

        sim.run();

        // Counter should still receive its message despite the prior error
        assert_eq!(count.get(), 1);
        assert!(!sim.step());
    }
}
