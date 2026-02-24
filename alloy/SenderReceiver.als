module SenderReceiver

-- ======== Types and Configuration ========

-- We bound the maximum number of messages they exchange in order to have a
-- terminal `done` state. Another way is to rely on integer overflow — don't
-- love it.
one sig Config {
    maxMessages: one Int
}

fact { Config.maxMessages = 3 }

one sig Sender {
    var state: State,
    -- `acked` keeps track of how many messages we have received
    -- acknowledgements for. It should eventually be equal to the maximum number
    -- of messages we're exchanging.
    var acked: Int
}
enum State { 
    -- `Sender` is ready to send a message.
    Idle,
    -- `Sender` has sent a message and is waiting for ACK from receiver.
    WaitingACK,
    -- `Sender` is done — all messages have been ACKed.
    Done
}

one sig Receiver {
    -- `received` keeps track of how many non-corrupted and distinct messages
    -- the receiver has received. We expect this to always match the maximum
    -- number of messages allowed at the "end" of the execution.
    var received: Int
}

sig Message {
    -- `id` is the identifier for the message. It always starts at one and
    -- increases by one when the `Sender` receives an ACK.
    id: Int,
    type: MessageType,
    -- We simulate corruption with this single bool. In the real world,
    -- corruption identification would come from a mismatching checksum instead.
    -- This means the model does not allow for corruption with matching
    -- checksums, but that's very unlikely and it's unclear what we could do in
    -- that case...
    corrupted: Bool
}
enum MessageType {
    -- A `Data` message represents domain-level relevant message.
    Data,
    -- An `ACK` message is a protocol control message for identifying which
    -- `Data` messages were successfully received.
    ACK 
} 
enum Bool { True, False }

-- Because `Message` is an atom, they will be subject to the scope of `run` and
-- `check` commands. These following facts force Alloy to only generate messages
-- that are relevant to the system.
fact neededMessagesExist {
    all i: Int, t: MessageType, b: Bool |
     (i > 0 and i <= Config.maxMessages) implies
      one m: Message | m.id = i and m.type = t and m.corrupted = b
}

fact onlyValidMessages {
    all m: Message | m.id > 0 and m.id <= Config.maxMessages
}

one sig Network {
    -- `messages` keep track of the set of `Message`s that are in-flight at a 
    -- given moment. Note that this does not allow for duplicate messages in
    -- flight.
    var messages: set Message
}

-- ======== Frame Condition Helpers ========

pred unchangedSender {
    Sender.state' = Sender.state
    Sender.acked' = Sender.acked
}

pred unchangedReceiver {
    Receiver.received' = Receiver.received
}

pred unchangedNetwork {
    Network.messages' = Network.messages
}

-- ======== Initial State ========

pred init {
    Sender.state = Idle
    Sender.acked = 0
    Receiver.received = 0
    Network.messages = none
}

-- ======== Sender Actions ========

-- Enqueue a Data message into the network for the next unacked id.
-- Guard: sender is Idle and has unacked messages remaining.
pred sendData {
    Sender.state = Idle
    Sender.acked < Config.maxMessages

    -- THe message's id is based on acked (not sent), so retransmissions after
    -- timeout reuse the same id.
    some m: Message | {
        m.type = Data
        m.id = plus[Sender.acked, 1]
        m.corrupted = False
        Network.messages' = Network.messages + m
    }

    Sender.state' = WaitingACK
    Sender.acked' = Sender.acked
    unchangedReceiver
}

-- Consume a matching ACK from the network and advance acked.
-- Guard: sender is WaitingACK and a valid ACK is in the network.
pred receiveAck {
    Sender.state = WaitingACK
    some m: Network.messages | {
        m.type = ACK
        m.id = plus[Sender.acked, 1]
        m.corrupted = False

        Network.messages' = Network.messages - m
        Sender.acked' = m.id
    }

    Sender.state' = Idle
    unchangedReceiver
}

-- Sender gives up waiting for an ACK and returns to Idle, enabling
-- retransmission via sendData. Fairness constraints (eventuallySends)
-- ensure the retransmission eventually happens.
pred timeoutWait {
    Sender.state = WaitingACK

    Sender.state' = Idle
    Sender.acked' = Sender.acked
    unchangedReceiver
    unchangedNetwork
}

-- Terminal state: all messages have been ACKed. Acts as a stutter for
-- the lasso loop — once entered, done keeps firing forever.
pred done {
    Sender.state != WaitingACK
    Sender.acked = Config.maxMessages

    Sender.state' = Done
    Sender.acked' = Sender.acked
    unchangedReceiver
    unchangedNetwork
}

-- ======== Receiver Actions ========

-- Consume the expected Data message from the network, respond with an ACK,
-- and advance the receiver's counter. This is an atomic receive-and-reply.
-- Guard: the network has an uncorrupted Data message with the next expected id.
pred receiveData {
    some dataMsg: Network.messages, newAckMsg: Message | {
        dataMsg.type = Data
        dataMsg.id = plus[Receiver.received, 1]
        dataMsg.corrupted = False

        newAckMsg.type = ACK
        newAckMsg.id = plus[Receiver.received, 1]
        newAckMsg.corrupted = False

        Network.messages' = Network.messages - dataMsg + newAckMsg
    }

    Receiver.received' = plus[Receiver.received, 1]
    unchangedSender
}

-- Silently remove a corrupted Data message from the network.
-- The sender will eventually retransmit after a timeout.
-- This mimics a receiver silently dropping messages.
pred discardCorrupted {
    some dataMsg: Network.messages | {
        dataMsg.type = Data
        dataMsg.corrupted = True
        Network.messages' = Network.messages - dataMsg
    }

    unchangedSender
    unchangedReceiver
}

-- ======== Network Actions ========

-- Replace an uncorrupted Data message with its corrupted variant.
-- Models bit errors in transit. The receiver will silently discard it.
pred corruptData {
    some inFlight: Network.messages, newCorrupted: Message | {
        inFlight.type = Data
        inFlight.corrupted = False

        newCorrupted.type = Data
        newCorrupted.corrupted = True
        newCorrupted.id = inFlight.id
        Network.messages' = Network.messages - inFlight + newCorrupted
    }

    unchangedSender
    unchangedReceiver
}

-- Remove any message from the network. Models message loss.
-- Can drop both Data and ACK messages.
pred dropMessage {
    some m: Network.messages | {
        Network.messages' = Network.messages - m
    }

    unchangedSender
    unchangedReceiver
}

-- ======== Traces ========

fact traces {
    init
    always (sendData
            or receiveData 
            or receiveAck 
            or timeoutWait 
            or dropMessage 
            or corruptData
            or discardCorrupted 
            or done )
}

-- ======== Fairness ========

-- If the sender is idle with unacked messages, it will eventually send.
-- A possible interpretation is that a `Sender` _wants_ to send messages to the
-- `Receiver`, and will do so if possible.
pred eventuallySends {
    always 
        ((Sender.state = Idle and Sender.acked < Config.maxMessages) implies 
            (eventually sendData))
}

-- If the right uncorrupted message is available, it will eventually be
-- consumed.
pred eventuallyReceives {
    always ((some m: Network.messages | m.type = Data
             and m.id = plus[Receiver.received, 1] and m.corrupted = False)
            implies eventually receiveData)
    always ((some m: Network.messages | m.type = ACK
             and m.id = plus[Sender.acked, 1] and m.corrupted = False)
            implies eventually receiveAck)
}

pred fairness {
    eventuallySends and eventuallyReceives
}

-- ======== Properties ========

-- Liveness: under fairness, all messages are eventually received and acked.
assert messagesAreReceived {
    fairness implies (eventually always (Receiver.received = Sender.acked and Sender.acked = Config.maxMessages))
}

check messagesAreReceived for 25 steps, 12 Message


-- Safety: acked counter never exceeds the configured maximum.
assert atMostMaxMessages {
    always (Sender.acked <= Config.maxMessages)
}

check atMostMaxMessages for 15 steps, 12 Message

-- Safety: receiver never gets more than one message ahead of acked.
assert receivedAtMostOneAhead {
    always (Receiver.received <= plus[Sender.acked, 1])
}

check receivedAtMostOneAhead for 15 steps, 12 Message

assert receivedMessagesExist {
    all n: Int | (n > 0 and n <= Config.maxMessages) implies (
        always ( Receiver.received = n implies once (some m: Network.messages | m.type = Data and m.id = n)))
    
}

check receivedMessagesExist for 15 steps, 12 Message

assert ifReceivesEventuallyAcks {
    all n: Int | (fairness and n > 0 and n <= Config.maxMessages) implies
    always (Receiver.received = n implies eventually Sender.acked = n)
}

check ifReceivesEventuallyAcks for 15 steps, 12 Message

-- Can the protocol recover from an ACK drop? Find a trace where an ACK
-- gets dropped but the system eventually reaches Done.
run ackDropRecovery {
    fairness
    eventually (some m: Network.messages | m.type = ACK and after (m not in Network.messages') and not receiveAck)
    eventually done
} for 20 steps, 12 Message


-- ======== Exploration ========

run {
    fairness
} for 20 steps, 12 Message

run {
    fairness
    eventually discardCorrupted
} for 20 steps, 12 Message

-- Attempt to find the infinite corruption loop (should fail under boundedFailure)
run corruptionLoop {
    fairness
    always (Receiver.received = 0)
} for 10 steps, 12 Message