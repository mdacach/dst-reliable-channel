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
                    machine.on_message(&msg);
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
        fn on_message(&mut self, _msg: &Message) {
            self.0.set(self.0.get() + 1);
        }
    }

    fn counter() -> (Rc<Cell<u32>>, Box<dyn StateMachine>) {
        let count = Rc::new(Cell::new(0));
        (count.clone(), Box::new(Counter(count)))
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
}
