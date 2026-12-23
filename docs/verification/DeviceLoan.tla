---------------------------- MODULE DeviceLoan ----------------------------
EXTENDS Naturals

\* One queued operation, one borrowed buffer. The driver may start before
\* the host sees an acknowledgement. ReleaseOnMiss injects a deliberate bug.
CONSTANT ReleaseOnMiss
VARIABLES driver, host, cancel, visible, outcome, releases
vars == <<driver, host, cancel, visible, outcome, releases>>

Init ==
    /\ driver = "queued" /\ host = "queued"
    /\ cancel = "none" /\ visible = FALSE
    /\ outcome = "pending" /\ releases = 0

Open == outcome = "pending" /\ host # "quarantined"

Start ==
    /\ driver = "queued" /\ driver' = "writing"
    /\ UNCHANGED <<host, cancel, visible, outcome, releases>>

Finish ==
    /\ driver = "writing" /\ driver' \in {"success", "failure"}
    /\ UNCHANGED <<host, cancel, visible, outcome, releases>>

Ack ==
    /\ host = "queued" /\ driver # "queued"
    /\ host' = "submitted"
    /\ UNCHANGED <<driver, cancel, visible, outcome, releases>>

Request ==
    /\ Open /\ cancel = "none" /\ cancel' = "requested"
    /\ UNCHANGED <<driver, host, visible, outcome, releases>>

Observe ==
    /\ Open /\ cancel = "requested" /\ cancel' = "effective"
    /\ UNCHANGED <<driver, host, visible, outcome, releases>>

\* Removal and driver start compete for the same queue entry. A miss here
\* means the driver took it first. Other removal failures are out of scope.
RemoveConfirmed ==
    /\ cancel = "effective" /\ host = "queued" /\ driver = "queued"
    /\ driver' = "removed" /\ host' = "quiescent"
    /\ UNCHANGED <<cancel, visible, outcome, releases>>

RemoveMissed ==
    /\ cancel = "effective" /\ host = "queued" /\ driver # "queued"
    /\ host' = "submitted"
    /\ releases' = IF ReleaseOnMiss THEN releases + 1 ELSE releases
    /\ UNCHANGED <<driver, cancel, visible, outcome>>

ConfirmStopped ==
    /\ host = "submitted" /\ driver \in {"success", "failure"}
    /\ host' = "quiescent"
    /\ UNCHANGED <<driver, cancel, visible, outcome, releases>>

\* If the host cannot establish quiescence it isolates the storage.
Quarantine ==
    /\ host = "submitted" /\ host' = "quarantined"
    /\ UNCHANGED <<driver, cancel, visible, outcome, releases>>

\* Section 5.3. The waiting task gets a device-lost error. The loan is never
\* released, because the driver may still access the storage.
ReportLost ==
    /\ host = "quarantined" /\ outcome = "pending" /\ outcome' = "lost"
    /\ UNCHANGED <<driver, host, cancel, visible, releases>>

\* Only publication visibility is modeled. Discard abstracts away any
\* cache maintenance and invalidation. There is no subsequent buffer read.
MakeVisible ==
    /\ Open /\ host = "quiescent" /\ driver = "success" /\ ~visible
    /\ visible' = TRUE
    /\ UNCHANGED <<driver, host, cancel, outcome, releases>>

\* Section 5.3. Only cancellation observed before commit wins.
Commit ==
    /\ Open /\ host = "quiescent"
    /\ visible \/ driver # "success" \/ cancel = "effective"
    /\ outcome' = IF driver = "success" /\ cancel # "effective"
                  THEN "published" ELSE "discarded"
    /\ releases' = releases + 1
    /\ UNCHANGED <<driver, host, cancel, visible>>

Next ==
    \/ Start \/ Finish \/ Ack \/ Request \/ Observe
    \/ RemoveConfirmed \/ RemoveMissed \/ ConfirmStopped \/ Quarantine
    \/ ReportLost \/ MakeVisible \/ Commit
    \/ (~Open /\ UNCHANGED vars)

\* The host keeps taking steps. Nothing is assumed about the driver, which
\* may hang before or during its writes.
Spec ==
    /\ Init /\ [][Next]_vars
    /\ WF_vars(RemoveConfirmed \/ RemoveMissed)
    /\ WF_vars(ConfirmStopped \/ Quarantine)
    /\ WF_vars(ReportLost) /\ WF_vars(Commit)

LoanProtected ==
    releases > 0 => (host = "quiescent" /\ driver \in {"removed", "success", "failure"})

ReleaseOnce ==
    releases = (IF outcome \in {"published", "discarded"} THEN 1 ELSE 0)

LostStaysIsolated ==
    outcome = "lost" => (host = "quarantined" /\ releases = 0)

PublicationSafe ==
    outcome = "published" => (driver = "success" /\ visible /\ cancel # "effective")

\* Once finalized, a pending request alone cannot suppress a successful result.
SuccessfulCommit ==
    (outcome \notin {"pending", "lost"} /\ driver = "success" /\ cancel # "effective")
    => outcome = "published"

\* A cancelled task never waits forever, even if the driver hangs.
CancelCompletes == (cancel = "effective") ~> (outcome # "pending")
=============================================================================
