//! CROC-041 rolling dispatcher: reserve agent and provider capacity without
//! launching blindly.
//!
//! A [`Dispatcher`] grants bounded, expiring [`Reservation`]s (agent count,
//! provider, model) against a global capacity ceiling. A grant that would
//! exceed the ceiling is queued FIFO instead, and freed capacity rolls
//! forward to the queue (rolling dispatch). Cancellation
//! ([`Dispatcher::release`]) and expiry release capacity; expiry is
//! deadline-exclusive (`now >= expires_at_ms`) and reaped lazily at the
//! start of every mutating operation and on live reads.
//!
//! Budget interaction (CROC-038): grants consult the inherited
//! [`BudgetTracker`] fail-closed. A reserve on a budget whose
//! [`BudgetStatus`] is not `WithinBudget` is rejected, and a reserve that
//! would push the tracker's inherited agent limit past its ceiling is
//! rejected — no reservation is granted on an exhausted budget and no
//! reservation can overspend the delegation's agent budget. The tracker is
//! read-only here; actual usage is recorded by the delegation loop at spawn
//! time, where the CROC-038 service gate remains the fail-closed backstop.
//!
//! The dispatcher is deliberately inert, like the CROC-040 population
//! policy: it performs no I/O, reads no randomness, and the deterministic
//! entry point [`Dispatcher::reserve_at`] takes the clock so tests drive
//! expiry without sleeping. The coordinator loop that turns a CROC-040
//! `PopulationDecision` into `reserve` calls is a later slice; this module
//! only gates admission against capacity and budget.
//!
//! Evaluation order in `reserve_at` is fixed so results are deterministic:
//! reap expired → reject zero counts → budget gate → inherited agent-limit
//! anticipation → promote the FIFO queue → grant or queue.

use super::budget::{BudgetStatus, BudgetTracker};
use super::capability_profile::CapabilityProfile;
use super::types::now_ms;

/// Default reservation lifetime: 5 minutes. A reservation that is neither
/// released nor used by then is auto-released, so stale reservations can
/// never pin capacity forever.
pub const DEFAULT_RESERVATION_TIMEOUT_MS: u64 = 300_000;

/// A grant of agent and provider capacity. `released` starts `false` and is
/// the public state flag of the contract; the dispatcher marks a
/// reservation released (and removes it) when capacity is returned.
#[derive(Debug, Clone, PartialEq)]
pub struct Reservation {
    pub id: String,
    pub agent_count: usize,
    pub provider: String,
    pub model_id: String,
    pub reserved_at_ms: u64,
    pub expires_at_ms: u64,
    pub released: bool,
}

/// The outcome of one [`Dispatcher::reserve`] call.
#[derive(Debug, Clone, PartialEq)]
pub enum DispatchResult {
    /// Capacity granted: the reservation holds `agent_count` agents until
    /// released or expired.
    Reserved(Reservation),
    /// Capacity not available now: the request is queued FIFO at
    /// `position` (1-based) and will be promoted as capacity frees up.
    Queued { position: usize, reason: String },
    /// The request was refused: zero count, exhausted inherited budget, or
    /// a reservation that would overspend the inherited agent limit.
    Rejected { reason: String },
}

/// The rolling dispatcher: holds granted reservations and a FIFO queue of
/// requests waiting for capacity.
pub struct Dispatcher {
    /// Granted reservations holding capacity (live: not released, not
    /// expired after reaping).
    reservations: Vec<Reservation>,
    /// Requests waiting for capacity, in FIFO order. Queued requests carry
    /// the same expiry as granted ones, so a stale request cannot hold the
    /// line forever.
    queued: Vec<Reservation>,
    /// Monotonic counter making reservation ids unique within this
    /// dispatcher.
    next_seq: u64,
    /// Agents held by granted reservations.
    active_agents: usize,
    /// Global capacity ceiling; the coordinator derives it from the
    /// CROC-040 population policy (e.g. `max_width`).
    max_agents: usize,
    /// How long a reservation (granted or queued) lives before expiry.
    reservation_timeout_ms: u64,
}

impl Dispatcher {
    /// A dispatcher with `max_agents` capacity and the default 5-minute
    /// reservation lifetime.
    pub fn new(max_agents: usize) -> Self {
        Self::with_timeout(max_agents, DEFAULT_RESERVATION_TIMEOUT_MS)
    }

    /// A dispatcher with `max_agents` capacity and an explicit reservation
    /// lifetime, for tests and tuned deployments.
    pub fn with_timeout(max_agents: usize, reservation_timeout_ms: u64) -> Self {
        Self {
            reservations: Vec::new(),
            queued: Vec::new(),
            next_seq: 0,
            active_agents: 0,
            max_agents,
            reservation_timeout_ms,
        }
    }

    /// Reserves capacity for `count` agents under `profile` and `budget`,
    /// against the live clock. See [`Self::reserve_at`] for the
    /// deterministic variant and the fixed evaluation order.
    pub fn reserve(
        &mut self,
        count: usize,
        profile: &CapabilityProfile,
        budget: &BudgetTracker,
    ) -> DispatchResult {
        self.reserve_at(now_ms(), count, profile, budget)
    }

    /// Reserves capacity at an injected clock. Deterministic: tests drive
    /// expiry without sleeping.
    ///
    /// Fixed evaluation order:
    /// 1. Reap expired reservations (granted and queued).
    /// 2. `count == 0` → `Rejected` (a no-op reservation is a caller bug).
    /// 3. Budget gate: `budget.can_continue_at(now)` not `WithinBudget` →
    ///    `Rejected` (fail closed; no new capacity on an exhausted budget).
    /// 4. Inherited agent-limit anticipation: a `max_agents` limit with
    ///    `agents_spawned + count > limit` → `Rejected` (no budget
    ///    overspent by a grant).
    /// 5. Promote queued requests FIFO while capacity allows.
    /// 6. Grant when `active_agents + count <= max_agents`, else queue with
    ///    a 1-based position.
    pub fn reserve_at(
        &mut self,
        now_ms: u64,
        count: usize,
        profile: &CapabilityProfile,
        budget: &BudgetTracker,
    ) -> DispatchResult {
        self.reap_expired(now_ms);

        if count == 0 {
            return DispatchResult::Rejected {
                reason: "cannot reserve zero agents".to_string(),
            };
        }

        // Budget gate (CROC-038): fail closed on an exhausted budget.
        match budget.can_continue_at(now_ms) {
            BudgetStatus::WithinBudget => {}
            status => {
                return DispatchResult::Rejected {
                    reason: format!("budget exhausted: {status:?}"),
                };
            }
        }

        // No budget overspent: a grant must not push the delegation past its
        // inherited agent limit. The tracker counts agents actually spawned;
        // this anticipation refuses a reservation that would exceed the
        // limit once the reserved agents are launched.
        if let Some(limit) = budget.limits().max_agents {
            if budget.agents_spawned().saturating_add(count) > limit {
                return DispatchResult::Rejected {
                    reason: format!(
                        "reserving {count} agent(s) would exceed the inherited agent limit {limit} (used {})",
                        budget.agents_spawned()
                    ),
                };
            }
        }

        // Free capacity rolls forward to the queue before the new request,
        // preserving FIFO order.
        self.promote(now_ms);

        if self.active_agents.saturating_add(count) <= self.max_agents {
            let reservation = self.new_reservation(now_ms, count, profile);
            self.active_agents += count;
            self.reservations.push(reservation.clone());
            DispatchResult::Reserved(reservation)
        } else {
            let reservation = self.new_reservation(now_ms, count, profile);
            let position = self.queued.len() + 1;
            let reason = format!(
                "agent capacity exhausted: {count} agent(s) requested, {} of {} agents reserved",
                self.active_agents, self.max_agents
            );
            self.queued.push(reservation);
            DispatchResult::Queued { position, reason }
        }
    }

    /// Cancels a granted reservation: returns `true` when `reservation_id`
    /// named a live granted reservation — capacity is freed and the FIFO
    /// queue is promoted, so the freed capacity rolls forward. Returns
    /// `false` for unknown, already-released, or expired ids: double
    /// release is a no-op failure, and an expired reservation was already
    /// auto-released. Queued requests are not addressable by id (the
    /// `Queued` result carries only position and reason); they leave the
    /// line by promotion or expiry.
    pub fn release(&mut self, reservation_id: &str) -> bool {
        self.reap_expired(now_ms());

        if let Some(index) = self
            .reservations
            .iter()
            .position(|reservation| reservation.id == reservation_id && !reservation.released)
        {
            let reservation = self.reservations.remove(index);
            self.active_agents = self.active_agents.saturating_sub(reservation.agent_count);
            self.promote(now_ms());
            return true;
        }

        false
    }

    /// Agents held by live granted reservations (not released, not expired
    /// against the live clock). Never includes released or expired
    /// capacity.
    pub fn active_count(&self) -> usize {
        let now = now_ms();
        self.reservations
            .iter()
            .filter(|reservation| !reservation.released && now < reservation.expires_at_ms)
            .map(|reservation| reservation.agent_count)
            .sum()
    }

    /// Requests waiting for capacity (queued, not expired against the live
    /// clock).
    pub fn pending_count(&self) -> usize {
        let now = now_ms();
        self.queued
            .iter()
            .filter(|reservation| now < reservation.expires_at_ms)
            .count()
    }

    /// Builds a fresh reservation for `count` agents under `profile`, with
    /// a dispatcher-unique id and the configured lifetime.
    fn new_reservation(
        &mut self,
        now_ms: u64,
        count: usize,
        profile: &CapabilityProfile,
    ) -> Reservation {
        self.next_seq += 1;
        Reservation {
            id: format!("rsv-{now_ms}-{}", self.next_seq),
            agent_count: count,
            provider: profile.model.provider.clone(),
            model_id: profile.model.model_id.clone(),
            reserved_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(self.reservation_timeout_ms),
            released: false,
        }
    }

    /// Drops expired (and defensively, released) granted reservations,
    /// freeing their capacity, and drops expired queued requests. Expiry is
    /// deadline-exclusive: `now >= expires_at_ms` is expired.
    fn reap_expired(&mut self, now_ms: u64) {
        let mut live = Vec::with_capacity(self.reservations.len());
        let mut freed = 0usize;
        for reservation in self.reservations.drain(..) {
            if reservation.released || now_ms >= reservation.expires_at_ms {
                freed = freed.saturating_add(reservation.agent_count);
            } else {
                live.push(reservation);
            }
        }
        self.reservations = live;
        self.active_agents = self.active_agents.saturating_sub(freed);
        self.queued
            .retain(|reservation| now_ms < reservation.expires_at_ms);
    }

    /// Promotes queued requests FIFO into granted reservations while
    /// capacity allows. The head of the line is never leapfrogged: if it
    /// does not fit, the rest stay queued.
    fn promote(&mut self, now_ms: u64) {
        while let Some(first) = self.queued.first() {
            if now_ms >= first.expires_at_ms {
                self.queued.remove(0);
                continue;
            }
            if self.active_agents.saturating_add(first.agent_count) <= self.max_agents {
                let reservation = self.queued.remove(0);
                self.active_agents += reservation.agent_count;
                self.reservations.push(reservation);
            } else {
                break;
            }
        }
    }
}
