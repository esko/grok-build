//! CROC-067 local resource and sandbox scheduler: hard, atomic, recoverable
//! leases over finite local pools — CPU, memory, disk, worktrees, ports,
//! browsers, app instances, account pools, network, and sandboxes.
//!
//! A [`ResourceScheduler`] holds one [`ResourcePool`] per
//! [`ResourceKind`]. A [`ResourceRequest`] names the amounts it needs across
//! any of those pools; [`ResourceScheduler::acquire`] grants a
//! [`ResourceLease`] only when *every* requested pool can satisfy its amount
//! (atomic all-or-nothing acquisition — a partially satisfiable request is
//! never partially granted). A request that does not fit is queued by
//! priority (high before normal before low, FIFO within a priority) and
//! promoted as capacity frees up. Resource exhaustion queues work; it never
//! triggers source repair.
//!
//! Leases are hard: expiry is enforced, not advisory. A lease expired at
//! `now >= expires_at_ms` is auto-released at the start of every mutating
//! operation and excluded from live reads, so a stale lease cannot pin
//! capacity forever (deadline-exclusive semantics matching the CROC-041
//! dispatcher). Leases are also recoverable: [`ResourceScheduler::snapshot`]
//! emits a serializable [`ResourceSchedulerState`], and
//! [`ResourceScheduler::restore`] rebuilds a scheduler from it — dropping
//! released and already-expired leases and recomputing pool usage from the
//! surviving leases, so a restart reconciles leaked leases instead of
//! trusting last-used counters.
//!
//! The scheduler is deliberately inert, like the CROC-041 dispatcher: no
//! I/O, no randomness, no sleeps. Every operation has a deterministic
//! variant that takes the injected clock (`acquire_at`, `release_at`,
//! `used_at`, `restore_at`; the `types.rs::now_ms` convention), and the
//! live-clock wrappers delegate to them. Evaluation order in `acquire_at` is
//! fixed so results are deterministic: reap expired → reject malformed
//! requests → reject never-satisfiable requests → promote the queue → grant
//! or queue.

use serde::{Deserialize, Serialize};

use super::types::now_ms;

/// Default lease lifetime: 5 minutes, matching the CROC-041 reservation
/// timeout. A lease that is neither released nor renewed by then is
/// auto-released, so a stale lease can never pin capacity forever.
pub const DEFAULT_LEASE_TIMEOUT_MS: u64 = 300_000;

/// The kinds of finite local resources the scheduler arbitrates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// CPU cores.
    Cpu,
    /// Memory, in megabytes.
    MemoryMb,
    /// Disk, in megabytes.
    DiskMb,
    /// Git worktrees.
    Worktrees,
    /// TCP/UDP ports.
    Ports,
    /// Browser instances.
    Browsers,
    /// App instances.
    AppInstances,
    /// Account pools.
    AccountPools,
    /// Network bandwidth/connections.
    Network,
    /// Sandboxes.
    Sandboxes,
}

/// How urgently a request must be served. The queue is ordered by priority
/// (high before normal before low) and FIFO within a priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    High,
    Normal,
    Low,
}

impl Priority {
    /// Ordering key: smaller is served first.
    pub fn rank(self) -> u8 {
        match self {
            Priority::High => 0,
            Priority::Normal => 1,
            Priority::Low => 2,
        }
    }
}

impl Default for Priority {
    fn default() -> Self {
        Priority::Normal
    }
}

/// One amount of one resource pool, e.g. 2 CPU cores or 512 MB of memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolAmount {
    pub kind: ResourceKind,
    pub amount: u64,
}

/// A finite local pool with capacity. `used` is the amount currently held by
/// live leases; `default_timeout_ms` bounds leases over this pool when the
/// request does not name a timeout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourcePool {
    pub kind: ResourceKind,
    pub capacity: u64,
    pub used: u64,
    pub default_timeout_ms: u64,
}

/// What one caller wants, across any number of pools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceRequest {
    /// The job or unit the lease is for; reported on the lease.
    pub requester: String,
    /// Amounts requested, one entry per pool, all granted or none.
    pub pools: Vec<PoolAmount>,
    pub priority: Priority,
    /// Override for the lease lifetime; defaults to the largest
    /// `default_timeout_ms` among the requested pools.
    pub lease_timeout_ms: Option<u64>,
}

/// A hard grant of pool amounts. `released` starts `false` and is the public
/// state flag of the contract; the scheduler removes a lease (and frees its
/// amounts) when it is released or expires.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLease {
    pub id: String,
    pub requester: String,
    pub pools: Vec<PoolAmount>,
    pub granted_at_ms: u64,
    pub expires_at_ms: u64,
    pub released: bool,
}

/// A queued request: the original request plus the FIFO sequence key and the
/// line deadline. A stale queued request (expired) leaves the line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueuedRequest {
    pub request: ResourceRequest,
    /// Monotonic insertion key: FIFO within a priority.
    pub seq: u64,
    /// The deadline the request waits until; expired queued requests leave
    /// the line instead of holding it forever.
    pub expires_at_ms: u64,
}

/// The outcome of one [`ResourceScheduler::acquire`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeaseResult {
    /// All requested amounts granted: the lease holds them until released or
    /// expired.
    Granted(ResourceLease),
    /// Some pool cannot satisfy the request now: queued at `position`
    /// (1-based) by priority, promoted as capacity frees up.
    Queued { position: usize, reason: String },
    /// The request was refused: malformed (no pools, zero amount, duplicate
    /// or unknown pool kind) or impossible (amount exceeds the pool's total
    /// capacity).
    Rejected { reason: String },
}

/// Serializable scheduler state for restart recovery
/// ([`ResourceScheduler::snapshot`] / [`ResourceScheduler::restore`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceSchedulerState {
    pub pools: Vec<ResourcePool>,
    pub active_leases: Vec<ResourceLease>,
    pub queued: Vec<QueuedRequest>,
    pub next_seq: u64,
}

/// The local resource scheduler: holds the pools, live leases, and the
/// priority-ordered wait queue.
pub struct ResourceScheduler {
    pools: Vec<ResourcePool>,
    active_leases: Vec<ResourceLease>,
    queued: Vec<QueuedRequest>,
    next_seq: u64,
}

impl ResourceScheduler {
    /// A scheduler over `pools` with no live leases and an empty queue.
    /// `used` in each pool should be 0; callers that reconstruct from a
    /// persisted state should use [`Self::restore`] instead, which
    /// reconciles `used` from the surviving leases.
    pub fn new(pools: Vec<ResourcePool>) -> Self {
        Self {
            pools,
            active_leases: Vec::new(),
            queued: Vec::new(),
            next_seq: 0,
        }
    }

    // ---------------------------------------------------------------------
    // Acquisition
    // ---------------------------------------------------------------------

    /// Acquires the requested pool amounts against the live clock. See
    /// [`Self::acquire_at`] for the deterministic variant and the fixed
    /// evaluation order.
    pub fn acquire(&mut self, request: ResourceRequest) -> LeaseResult {
        self.acquire_at(now_ms(), request)
    }

    /// Acquires at an injected clock. Deterministic: tests drive expiry
    /// without sleeping.
    ///
    /// Fixed evaluation order:
    /// 1. Reap expired leases (active and queued).
    /// 2. Reject malformed requests: no pools, a zero amount, duplicate
    ///    pool kinds, or a pool kind the scheduler does not manage.
    /// 3. Reject never-satisfiable requests: an amount larger than the
    ///    pool's total capacity could never be granted and would hold the
    ///    line forever.
    /// 4. Promote the queue (priority order) while capacity allows.
    /// 5. Grant when every requested pool fits (atomic all-or-nothing),
    ///    else queue at the priority-ordered position.
    pub fn acquire_at(&mut self, now_ms: u64, request: ResourceRequest) -> LeaseResult {
        self.reap_expired(now_ms);

        if let Err(reason) = self.validate_request(&request) {
            return LeaseResult::Rejected { reason };
        }

        self.promote(now_ms);

        if self.can_grant(&request) {
            let lease = self.grant(now_ms, &request);
            LeaseResult::Granted(lease)
        } else {
            let position = self.enqueue(now_ms, request);
            let reason = format!("resource capacity exhausted: queued at position {position}");
            LeaseResult::Queued { position, reason }
        }
    }

    /// Whether every requested pool can satisfy its amount right now.
    /// All-or-nothing: a single short pool makes the whole request queued.
    pub fn can_grant(&self, request: &ResourceRequest) -> bool {
        request.pools.iter().all(|amount| {
            self.pool(amount.kind)
                .is_some_and(|pool| pool.used.saturating_add(amount.amount) <= pool.capacity)
        })
    }

    // ---------------------------------------------------------------------
    // Release
    // ---------------------------------------------------------------------

    /// Returns a live lease to the pools against the live clock. See
    /// [`Self::release_at`] for the deterministic variant.
    pub fn release(&mut self, lease_id: &str) -> bool {
        self.release_at(now_ms(), lease_id)
    }

    /// Returns a live lease to the pools at an injected clock: `true` when
    /// `lease_id` named a live granted lease — amounts are freed and the
    /// queue is promoted. `false` for unknown, already-released, or expired
    /// ids: double release is a no-op failure, and an expired lease was
    /// already auto-released. Queued requests are not addressable by id;
    /// they leave the line by promotion or expiry.
    pub fn release_at(&mut self, now_ms: u64, lease_id: &str) -> bool {
        self.reap_expired(now_ms);

        if let Some(index) = self
            .active_leases
            .iter()
            .position(|lease| lease.id == lease_id && !lease.released)
        {
            let lease = self.active_leases.remove(index);
            self.free_amounts(&lease.pools);
            self.promote(now_ms);
            true
        } else {
            false
        }
    }

    // ---------------------------------------------------------------------
    // Live reads
    // ---------------------------------------------------------------------

    /// Amount of `kind` held by live leases (not released, not expired
    /// against the live clock). A read: auto-released leases are excluded
    /// without mutating the scheduler.
    pub fn used(&self, kind: ResourceKind) -> u64 {
        self.used_at(now_ms(), kind)
    }

    /// Deterministic variant of [`Self::used`].
    pub fn used_at(&self, now_ms: u64, kind: ResourceKind) -> u64 {
        self.active_leases
            .iter()
            .filter(|lease| !lease.released && now_ms < lease.expires_at_ms)
            .flat_map(|lease| &lease.pools)
            .filter(|amount| amount.kind == kind)
            .map(|amount| amount.amount)
            .sum()
    }

    /// Live leases held (not released, not expired against the live clock).
    pub fn active_lease_count(&self) -> usize {
        self.active_lease_count_at(now_ms())
    }

    /// Deterministic variant of [`Self::active_lease_count`].
    pub fn active_lease_count_at(&self, now_ms: u64) -> usize {
        self.active_leases
            .iter()
            .filter(|lease| !lease.released && now_ms < lease.expires_at_ms)
            .count()
    }

    /// Requests waiting for capacity (queued, not expired against the live
    /// clock), in promotion order.
    pub fn pending(&self) -> Vec<&ResourceRequest> {
        self.pending_at(now_ms())
    }

    /// Deterministic variant of [`Self::pending`].
    pub fn pending_at(&self, now_ms: u64) -> Vec<&ResourceRequest> {
        self.queued
            .iter()
            .filter(|queued| now_ms < queued.expires_at_ms)
            .map(|queued| &queued.request)
            .collect()
    }

    /// Number of live queued requests (not expired against the live clock).
    pub fn pending_count(&self) -> usize {
        self.pending_count_at(now_ms())
    }

    /// Deterministic variant of [`Self::pending_count`].
    pub fn pending_count_at(&self, now_ms: u64) -> usize {
        self.queued
            .iter()
            .filter(|queued| now_ms < queued.expires_at_ms)
            .count()
    }

    // ---------------------------------------------------------------------
    // Restart recovery
    // ---------------------------------------------------------------------

    /// Emits a serializable snapshot for restart recovery. Pool `used`
    /// amounts are recomputed from the live leases so the snapshot is
    /// self-consistent and round-trips cleanly.
    pub fn snapshot(&self) -> ResourceSchedulerState {
        let mut pools: Vec<ResourcePool> = self
            .pools
            .iter()
            .map(|pool| ResourcePool {
                used: 0,
                ..pool.clone()
            })
            .collect();
        for lease in &self.active_leases {
            if lease.released {
                continue;
            }
            for amount in &lease.pools {
                if let Some(pool) = pools.iter_mut().find(|p| p.kind == amount.kind) {
                    pool.used = pool.used.saturating_add(amount.amount);
                }
            }
        }
        ResourceSchedulerState {
            pools,
            active_leases: self.active_leases.clone(),
            queued: self.queued.clone(),
            next_seq: self.next_seq,
        }
    }

    /// Rebuilds a scheduler from a persisted snapshot against the live
    /// clock. See [`Self::restore_at`] for the deterministic variant.
    ///
    /// Restart reconciliation: released and already-expired leases are
    /// dropped, and every pool's `used` amount is recomputed from the
    /// surviving leases — a lease leaked by a crash is reconciled instead of
    /// pinning capacity forever, and a stale `used` counter is never
    /// trusted. Restore is idempotent: restoring the same snapshot twice
    /// yields identical schedulers.
    pub fn restore(state: ResourceSchedulerState) -> Self {
        Self::restore_at(now_ms(), state)
    }

    /// Deterministic variant of [`Self::restore`]: expired leases are judged
    /// against the injected `now_ms`.
    pub fn restore_at(now_ms: u64, state: ResourceSchedulerState) -> Self {
        let mut scheduler = Self {
            pools: state
                .pools
                .into_iter()
                .map(|pool| ResourcePool { used: 0, ..pool })
                .collect(),
            active_leases: Vec::new(),
            queued: state.queued,
            next_seq: state.next_seq,
        };
        for lease in state.active_leases {
            if lease.released || now_ms >= lease.expires_at_ms {
                continue;
            }
            for amount in &lease.pools {
                if let Some(pool) = scheduler.pools.iter_mut().find(|p| p.kind == amount.kind) {
                    pool.used = pool.used.saturating_add(amount.amount);
                }
            }
            scheduler.active_leases.push(lease);
        }
        scheduler
    }

    // ---------------------------------------------------------------------
    // Internals
    // ---------------------------------------------------------------------

    fn pool(&self, kind: ResourceKind) -> Option<&ResourcePool> {
        self.pools.iter().find(|pool| pool.kind == kind)
    }

    fn pool_mut(&mut self, kind: ResourceKind) -> Option<&mut ResourcePool> {
        self.pools.iter_mut().find(|pool| pool.kind == kind)
    }

    /// Rejects malformed and never-satisfiable requests. `Ok` means the
    /// request is at least potentially satisfiable.
    fn validate_request(&self, request: &ResourceRequest) -> Result<(), String> {
        if request.pools.is_empty() {
            return Err("cannot acquire with no requested pools".to_string());
        }
        for (i, amount) in request.pools.iter().enumerate() {
            if amount.amount == 0 {
                return Err(format!("cannot request zero of a resource (pool index {i})"));
            }
            if request.pools[..i].iter().any(|other| other.kind == amount.kind) {
                return Err(format!("duplicate pool {:?} in request", amount.kind));
            }
        }
        for amount in &request.pools {
            let Some(pool) = self.pool(amount.kind) else {
                return Err(format!(
                    "request names a pool the scheduler does not manage: {:?}",
                    amount.kind
                ));
            };
            if amount.amount > pool.capacity {
                return Err(format!(
                    "request of {} exceeds total pool capacity {} for {:?}; never satisfiable",
                    amount.amount, pool.capacity, amount.kind
                ));
            }
        }
        Ok(())
    }

    /// Grants the request: increments pool usage and registers the lease.
    /// Only called after [`Self::can_grant`], so the grant is atomic — all
    /// amounts are booked in one step and no partial grant is ever visible.
    fn grant(&mut self, now_ms: u64, request: &ResourceRequest) -> ResourceLease {
        self.next_seq += 1;
        let lease = ResourceLease {
            id: format!("lease-{now_ms}-{}", self.next_seq),
            requester: request.requester.clone(),
            pools: request.pools.clone(),
            granted_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(self.lease_timeout(request)),
            released: false,
        };
        for amount in &lease.pools {
            if let Some(pool) = self.pool_mut(amount.kind) {
                pool.used = pool.used.saturating_add(amount.amount);
            }
        }
        self.active_leases.push(lease.clone());
        lease
    }

    /// Frees the amounts of a returned or expired lease from the pools.
    fn free_amounts(&mut self, amounts: &[PoolAmount]) {
        for amount in amounts {
            if let Some(pool) = self.pool_mut(amount.kind) {
                pool.used = pool.used.saturating_sub(amount.amount);
            }
        }
    }

    /// The lifetime of a lease or a queue slot: the request override, else
    /// the largest `default_timeout_ms` among the requested pools, else the
    /// module default.
    fn lease_timeout(&self, request: &ResourceRequest) -> u64 {
        request.lease_timeout_ms.unwrap_or_else(|| {
            request
                .pools
                .iter()
                .filter_map(|amount| self.pool(amount.kind))
                .map(|pool| pool.default_timeout_ms)
                .max()
                .unwrap_or(DEFAULT_LEASE_TIMEOUT_MS)
        })
    }

    /// Inserts a request into the priority-ordered queue and returns its
    /// 1-based position: before the first strictly lower-priority entry, so
    /// higher priority is served first and FIFO holds within a priority.
    /// The queued request carries the same deadline a grant would have, so a
    /// stale request cannot hold the line forever.
    fn enqueue(&mut self, now_ms: u64, request: ResourceRequest) -> usize {
        let seq = self.next_seq;
        self.next_seq += 1;
        let queued = QueuedRequest {
            expires_at_ms: now_ms.saturating_add(self.lease_timeout(&request)),
            request,
            seq,
        };
        let rank = queued.request.priority.rank();
        let index = self
            .queued
            .iter()
            .position(|q| q.request.priority.rank() > rank)
            .unwrap_or(self.queued.len());
        self.queued.insert(index, queued);
        index + 1
    }

    /// Drops expired (and defensively, released) leases, freeing their
    /// amounts, and drops expired queued requests. Expiry is
    /// deadline-exclusive: `now >= expires_at_ms` is expired.
    fn reap_expired(&mut self, now_ms: u64) {
        let mut live = Vec::with_capacity(self.active_leases.len());
        let mut freed: Vec<PoolAmount> = Vec::new();
        for lease in self.active_leases.drain(..) {
            if lease.released || now_ms >= lease.expires_at_ms {
                freed.extend(lease.pools.iter().copied());
            } else {
                live.push(lease);
            }
        }
        self.active_leases = live;
        self.free_amounts(&freed);
        self.queued
            .retain(|queued| now_ms < queued.expires_at_ms);
    }

    /// Promotes queued requests (priority order) into grants while capacity
    /// allows. The head of the line is never leapfrogged: if it does not
    /// fit, the rest stay queued — same policy as the CROC-041 dispatcher.
    fn promote(&mut self, now_ms: u64) {
        while let Some(first) = self.queued.first() {
            if now_ms >= first.expires_at_ms {
                self.queued.remove(0);
                continue;
            }
            if self.can_grant(&first.request) {
                let queued = self.queued.remove(0);
                self.grant(now_ms, &queued.request);
            } else {
                break;
            }
        }
    }
}
