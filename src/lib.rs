pub mod simulator;

pub enum Message {
    Hello,
}

pub trait StateMachine {
    fn on_message(&mut self, msg: &Message);
}

pub struct Echo;

impl StateMachine for Echo {
    fn on_message(&mut self, msg: &Message) {
        match msg {
            Message::Hello => {}
        }
    }
}
