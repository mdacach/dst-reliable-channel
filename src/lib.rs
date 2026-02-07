pub mod simulator;

pub enum Message {
    Hello,
}

pub trait StateMachine {
    fn on_message(&mut self, msg: &Message) -> anyhow::Result<Vec<(String, Message)>>;
}

pub struct Echo;

impl StateMachine for Echo {
    fn on_message(&mut self, _msg: &Message) -> anyhow::Result<Vec<(String, Message)>> {
        Ok(vec![])
    }
}
