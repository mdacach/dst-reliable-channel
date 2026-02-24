--------------------------- MODULE ReliableChannel --------------------------

EXTENDS Naturals, Sequences, FiniteSets

CONSTANT MaxMsg, MaxNetworkSize

VARIABLES network, \* in-flight messages
          sender_status, \* initially "idle", but generally "waiting_ack" for previous send
          sent,  \* set of all messages sender has already sent
          delivered, \* set of all messages receiver has received
          acked \* set of all messages sender has received an ack for

\* --- Helper operators ---
\* Remove element at index i from sequence seq
RemoveFromSeq(seq, i) ==
    SubSeq(seq, 1, i-1) \o SubSeq(seq, i+1, Len(seq))

vars == <<network, sender_status, delivered, sent, acked>>

\* MaxMsg limits the amount of messages a sender will ever send, for
\* model checking purposes. It's quite easy to generate too-big of
\* a state space.
\* Messages do not carry a payload because it wouldn't be used,
\* instead, we explicitly model a message that has been corrupted
\* (and shouldn't be received).
DataMsg == [type : {"data"}, id : 1..MaxMsg, corrupted : BOOLEAN]
AckMsg == [type : {"ack"}, id : 1..MaxMsg]

\* Simple initial state where nothing is happening.
Init ==
    /\ sender_status = "idle"
    /\ network = <<>>
    /\ sent = {}
    /\ delivered = {}
    /\ acked = {}

\* --- Sender actions ---

\* Variants for new message and retransmissions are separate so that
\* error traces are easier to understand.
\* Note: Cardinality(sent) + 1 works as the next id because sent is always
\* contiguous {1..k} — we never skip ids. SetsAreContiguous checks this.
SendNewMessage ==
    /\ sender_status = "idle"
       \* We bound how many messages we send to not explode state space
    /\ Cardinality(sent) < MaxMsg
    /\ Len(network) < MaxNetworkSize
    /\ LET id == Cardinality(sent) + 1
       IN /\ network' = Append(network, [type |-> "data", id |-> id, corrupted |-> FALSE])
          /\ sent' = sent \cup {id}
          /\ sender_status' = "waiting_ack"
          /\ UNCHANGED <<delivered, acked>>

\* Same reasoning: Cardinality(acked) + 1 works because acked is always {1..k}.
RetransmitCurrentMessage ==
    /\ sender_status = "waiting_ack"
    /\ Len(network) < MaxNetworkSize
    /\ LET id == Cardinality(acked) + 1
       IN /\ network' = Append(network, [type |-> "data", id |-> id, corrupted |-> FALSE])
          /\ UNCHANGED <<sender_status, delivered, sent, acked>>

\* --- Receiver actions ---

\* Receiver gets a new message it hasn't seen before.
Receive ==
    /\ network /= <<>>
    /\ \E i \in 1..Len(network) :
        /\ network[i].type = "data"
        /\ ~network[i].corrupted
        /\ network[i].id \notin delivered
        /\ LET msg == network[i]
           IN /\ delivered' = delivered \cup {msg.id}
              /\ network' = Append(RemoveFromSeq(network, i), [type |-> "ack", id |-> msg.id])
              /\ UNCHANGED <<sender_status, sent, acked>>

\* Receiver gets a message it has already delivered. Still ACKs it
\* (the original ACK may have been dropped, so the sender needs this).
ReceiveDuplicate ==
    /\ network /= <<>>
    /\ \E i \in 1..Len(network) :
        /\ network[i].type = "data"
        /\ ~network[i].corrupted
        /\ network[i].id \in delivered
        /\ LET msg == network[i]
           IN /\ network' = Append(RemoveFromSeq(network, i), [type |-> "ack", id |-> msg.id])
              /\ UNCHANGED <<sender_status, delivered, sent, acked>>

\* Receiver gets a corrupted message. Silently discards it — no ACK, no delivery.
ReceiveCorrupted ==
    /\ network /= <<>>
    /\ \E i \in 1..Len(network) :
        /\ network[i].type = "data"
        /\ network[i].corrupted
        /\ network' = RemoveFromSeq(network, i)
        /\ UNCHANGED <<sender_status, delivered, sent, acked>>

\* --- Sender ACK processing ---

\* Sender gets an ACK for the message it's waiting on.
ReceiveAck ==
    /\ sender_status = "waiting_ack"
    /\ \E i \in 1..Len(network) :
        /\ network[i].type = "ack"
        /\ network[i].id \notin acked
        /\ acked' = acked \cup {network[i].id}
        /\ network' = RemoveFromSeq(network, i)
        /\ sender_status' = "idle"
        /\ UNCHANGED <<delivered, sent>>

\* Sender gets an ACK it has already processed (e.g., from a duplicate
\* data message triggering a duplicate ACK). Consumes it, no state change.
\* No sender_status guard: stale ACKs can arrive after the sender has
\* already moved on (e.g., retransmission triggered a duplicate ACK).
ReceiveDuplicateAck ==
    /\ \E i \in 1..Len(network) :
        /\ network[i].type = "ack"
        /\ network[i].id \in acked
        /\ network' = RemoveFromSeq(network, i)
        /\ UNCHANGED <<sender_status, delivered, sent, acked>>

\* --- Network faults (adversarial — no fairness, see FairSpec) ---

Drop ==
    /\ network /= <<>>
    /\ \E i \in 1..Len(network) :
        /\ network' = RemoveFromSeq(network, i)
        /\ UNCHANGED <<sender_status, delivered, sent, acked>>

\* Corrupt a data message in the network.
\* ACK corruption is not modeled separately — a corrupted ACK has the same
\* effect as a dropped ACK (sender doesn't recognize it, retransmits), so
\* Drop already covers that behavior.
Corrupt ==
    /\ network /= <<>>
    /\ \E i \in 1..Len(network) :
        /\ network[i].type = "data"
        /\ network[i].corrupted = FALSE
        /\ LET msg == network[i]
           IN network' = [network EXCEPT ![i] = [msg EXCEPT !.corrupted = TRUE]]
        /\ UNCHANGED <<sender_status, delivered, sent, acked>>

\* --- Spec definitions ---

Next ==
    \/ SendNewMessage
    \/ RetransmitCurrentMessage
    \/ Receive
    \/ ReceiveDuplicate
    \/ ReceiveCorrupted
    \/ ReceiveAck
    \/ ReceiveDuplicateAck
    \/ Drop
    \/ Corrupt

\* Basic spec without fairness. Use for checking safety properties only
\* (faster — TLC doesn't need to build the full state graph for liveness).
Spec == Init /\ [][Next]_vars

\* Fairness design:
\* - WF on sender actions: the sender keeps trying (retransmits, sends new).
\*   Continuous enablement is fine here since nothing interrupts the sender.
\* - SF on receiver/ACK actions: must be strong because Drop can interrupt
\*   continuous enablement. With only WF, the channel could drop just often
\*   enough to prevent any single Receive from being continuously enabled.
\*   SF says: if it keeps getting re-enabled (via retransmission), it fires.
\* - No fairness on Drop/Corrupt: the network is adversarial. These actions
\*   MAY fire but are never obligated to. This models worst-case behavior.
FairSpec ==
    /\ Spec
    /\ WF_vars(SendNewMessage)
    /\ WF_vars(RetransmitCurrentMessage)
    /\ SF_vars(Receive)
    /\ SF_vars(ReceiveDuplicate)
    /\ SF_vars(ReceiveCorrupted)
    /\ SF_vars(ReceiveAck)
    /\ SF_vars(ReceiveDuplicateAck)


\* --- Safety invariants ---

\* Type invariant: constrains every variable to its expected domain.
\* Catches typos, wrong field names, and out-of-range values cheaply.
TypeOK ==
    /\ network \in Seq(DataMsg \cup AckMsg)
    /\ sender_status \in {"idle", "waiting_ack"}
    /\ sent \subseteq 1..MaxMsg
    /\ delivered \subseteq 1..MaxMsg
    /\ acked \subseteq 1..MaxMsg

\* The tracking sets are always contiguous {1..k} for some k — we never
\* skip ids. This validates the assumption behind Cardinality(sent) + 1
\* and Cardinality(acked) + 1 used in sender actions to derive the next id.
SetsAreContiguous ==
    /\ \E k \in 0..MaxMsg : sent = 1..k
    /\ \E k \in 0..MaxMsg : delivered = 1..k
    /\ \E k \in 0..MaxMsg : acked = 1..k

\* Stop-and-wait: if data message with id N is in the network, then all
\* previous messages (1..N-1) have been acked. The sender never sends
\* message N+1 before message N is acknowledged. Stale retransmissions
\* of older ids may still be in the network — that's fine.
StopAndWait ==
    \A i \in 1..Len(network) :
        network[i].type = "data" =>
            1..network[i].id - 1 \subseteq acked

\* Every ACK in the network or in `acked` is for a message that was delivered.
\* You can't ACK what you haven't received.
NoAckWithoutDelivery ==
    /\ \A i \in 1..Len(network) :
        network[i].type = "ack" => network[i].id \in delivered
    /\ acked \subseteq delivered

\* If delivered grows, there must have been an uncorrupted data message
\* in the network. This is a transition (action) property — it talks about
\* the relationship between current and next state, so it uses primed
\* variables and must be checked as a PROPERTY, not an INVARIANT.
NoCorruptedDelivery ==
    [][delivered' /= delivered =>
        \E i \in 1..Len(network) :
            /\ network[i].type = "data"
            /\ ~network[i].corrupted]_vars

\* --- Liveness properties ---

\* Infinitely often, sent and delivered match — the system keeps converging.
\* This is weaker than the leads-to properties below: it doesn't prevent
\* temporary divergence as long as the sets re-converge.
AllMessagesDelivered == []<>(sent = delivered)
\* We also check for acknowledgements, as it's important for the
\* sender to know what was received.
AllMessagesAcked == []<>(sent = acked)

\* Leads-to variants: these are stronger because they express a per-message
\* causal guarantee. []<>(sent = delivered) only says the sets keep converging
\* globally — it would be satisfied even if message 1 were "undelivered" and
\* then re-delivered, as long as the sets matched again. The ~> versions say:
\* once a specific message is sent, that specific message is never permanently
\* undelivered. They express intent more directly: "sending causes delivery."
SendLeadsToDelivery ==
    \A id \in 1..MaxMsg :
        (id \in sent) ~> (id \in delivered)

SendLeadsToAck ==
    \A id \in 1..MaxMsg :
        (id \in sent) ~> (id \in acked)


=============================================================================
