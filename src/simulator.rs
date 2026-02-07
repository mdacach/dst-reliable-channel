use std::collections::{HashMap, VecDeque};

use crate::{Message, StateMachine};

pub enum Event {
    SendMessage { to: String, msg: Message },
}

pub struct Simulator {
    state_machines: HashMap<String, Box<dyn StateMachine>>,
    event_queue: VecDeque<Event>,
}

impl Default for Simulator {
    fn default() -> Self {
        Self::new()
    }
}

impl Simulator {
    pub fn new() -> Self {
        Self {
            state_machines: HashMap::new(),
            event_queue: VecDeque::new(),
        }
    }

    pub fn register(&mut self, name: impl Into<String>, machine: Box<dyn StateMachine>) {
        self.state_machines.insert(name.into(), machine);
    }

    pub fn enqueue(&mut self, event: Event) {
        self.event_queue.push_back(event);
    }

    pub fn step(&mut self) -> bool {
        let Some(event) = self.event_queue.pop_front() else {
            return false;
        };
        match event {
            Event::SendMessage { to, msg } => {
                if let Some(machine) = self.state_machines.get_mut(&to) {
                    match machine.on_message(&msg) {
                        Ok(outgoing) => {
                            for (to, msg) in outgoing {
                                self.event_queue.push_back(Event::SendMessage {
                                    to,
                                    msg,
                                });
                            }
                        }
                        Err(e) => {
                            tracing::error!(target = %to, error = %e, "on_message failed");
                        }
                    }
                } else {
                    tracing::warn!(target = %to, "no state machine with this name, skipping event");
                }
            }
        }
        true
    }

    pub fn run(&mut self) {
        while self.step() {}
    }
}
