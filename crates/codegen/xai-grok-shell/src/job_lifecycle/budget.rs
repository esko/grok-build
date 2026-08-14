//! CROC-038 bounded delegation: inherited budgets constrain child work.
//!
//! A worker inherits its parent's [`Budgets`] (CROC-030 WorkPacket) unchanged
//! (full inheritance) and tracks actual usage — tokens, cost, wall-clock, and
//! spawned agents — against those limits. A worker that exceeds any inherited
//! limit must fail closed: the delegation loop polls
//! [`BudgetTracker::can_continue`] (through the shared service gate
//! [`super::service::JobLifecycleService::assert_within_budget`]) before
//! proceeding, and an exhausted status rejects the operation with a typed
//! [`BudgetError`]. There is no preemption and no reallocation in this slice.
//!
//! The tracker is pure and in-process: usage is recorded by the delegation
//! loop (tokens from the workflow host's `AgentResult.tokens_used`, cost from
//! provider usage reporting, spawns at the delegation boundary). No durable
//! usage ledger exists yet (see the CROC-038 intent's open questions).
//!
//! Status evaluation order is fixed (token → cost → wall-clock → agents) so
//! the reported status is deterministic. Boundary semantics: token and cost
//! budgets are strict (`used > limit` is exhausted); wall-clock is
//! deadline-inclusive (`elapsed >= limit` is exhausted); the agent limit is
//! inclusive (`spawned >= limit` refuses further spawns).

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_work_packet::Budgets;

use super::types::now_ms;

/// The limits a delegation inherits. Every limit is optional: an enforcement
/// with no limits constrains nothing (always `WithinBudget`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetEnforcement {
    pub max_tokens: Option<u64>,
    pub max_cost_usd: Option<f64>,
    pub max_wall_seconds: Option<u64>,
    pub max_agents: Option<usize>,
}

impl BudgetEnforcement {
    /// Inherits the WorkPacket budgets unchanged (full inheritance, CROC-038).
    /// The CROC-030 `Budgets` schema has no token budget field, so
    /// `max_tokens` is `None` here; constructors that need a token cap set it
    /// directly. Callers should pass a validated `Budgets` (CROC-030
    /// validation rejects zero limits); a zero limit in a raw value would
    /// simply be reported as immediately exhausted, which fails closed.
    pub fn from_budgets(budgets: &Budgets) -> Self {
        Self {
            max_tokens: None,
            max_cost_usd: Some(budgets.max_cost_usd),
            max_wall_seconds: Some(budgets.max_wall_seconds),
            max_agents: Some(budgets.max_agents as usize),
        }
    }
}

/// The status of the tracker's budget: within budget, or which inherited
/// limit is exhausted. Reported deterministically in fixed limit order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BudgetStatus {
    WithinBudget,
    TokenBudgetExhausted { used: u64, limit: u64 },
    CostBudgetExhausted { used: f64, limit: f64 },
    WallClockExhausted { elapsed_secs: u64, limit: u64 },
    AgentLimitReached { used: usize, limit: usize },
}

/// Fail-closed error for an exhausted inherited budget (CROC-038). Surfaced
/// through [`super::types::JobLifecycleError::Budget`]; a worker that
/// exhausts any budget must not continue.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BudgetError {
    #[error("token budget exceeded: used {used}, limit {limit}")]
    TokenBudgetExhausted { used: u64, limit: u64 },
    #[error("cost budget exceeded: used ${used:.2}, limit ${limit:.2}")]
    CostBudgetExhausted { used: f64, limit: f64 },
    #[error("wall-clock budget exceeded: elapsed {elapsed_secs}s, limit {limit}s")]
    WallClockExhausted { elapsed_secs: u64, limit: u64 },
    #[error("agent limit reached: used {used}, limit {limit}")]
    AgentLimitReached { used: usize, limit: usize },
}

impl BudgetError {
    /// Maps an exhausted status to its error; `None` for `WithinBudget`.
    /// The service gate uses this so "within budget" can never become an
    /// error and every exhausted status maps to exactly one error.
    pub fn from_status(status: BudgetStatus) -> Option<Self> {
        match status {
            BudgetStatus::WithinBudget => None,
            BudgetStatus::TokenBudgetExhausted { used, limit } => {
                Some(Self::TokenBudgetExhausted { used, limit })
            }
            BudgetStatus::CostBudgetExhausted { used, limit } => {
                Some(Self::CostBudgetExhausted { used, limit })
            }
            BudgetStatus::WallClockExhausted { elapsed_secs, limit } => {
                Some(Self::WallClockExhausted { elapsed_secs, limit })
            }
            BudgetStatus::AgentLimitReached { used, limit } => {
                Some(Self::AgentLimitReached { used, limit })
            }
        }
    }
}

/// Live usage against inherited limits for one delegation. The delegation
/// loop records usage as it happens and polls [`Self::can_continue`] before
/// each step; an exhausted status fails closed.
#[derive(Debug, Clone, PartialEq)]
pub struct BudgetTracker {
    limits: BudgetEnforcement,
    tokens_used: u64,
    cost_usd: f64,
    started_at_ms: u64,
    agents_spawned: usize,
}

impl BudgetTracker {
    /// Starts a tracker against `limits`. `started_at_ms` anchors the
    /// wall-clock budget (the `types.rs` millisecond convention); pass
    /// [`now_ms`] for the live clock, a fixed value for deterministic tests.
    pub fn new(limits: BudgetEnforcement, started_at_ms: u64) -> Self {
        Self {
            limits,
            tokens_used: 0,
            cost_usd: 0.0,
            started_at_ms,
            agents_spawned: 0,
        }
    }

    pub fn limits(&self) -> &BudgetEnforcement {
        &self.limits
    }

    pub fn tokens_used(&self) -> u64 {
        self.tokens_used
    }

    pub fn cost_usd(&self) -> f64 {
        self.cost_usd
    }

    pub fn agents_spawned(&self) -> usize {
        self.agents_spawned
    }

    /// Whether the delegation may proceed, evaluated against the live clock.
    pub fn can_continue(&self) -> BudgetStatus {
        self.can_continue_at(now_ms())
    }

    /// Whether the delegation may proceed, evaluated at an injected `now_ms`.
    /// Deterministic: tests drive wall-clock exhaustion without sleeping.
    ///
    /// Limits are evaluated in fixed order token → cost → wall-clock →
    /// agents. Token and cost budgets are strict (`used > limit`); the
    /// wall-clock budget is deadline-inclusive (`elapsed >= limit` — at the
    /// deadline no time remains); the agent limit is inclusive
    /// (`spawned >= limit`).
    pub fn can_continue_at(&self, now_ms: u64) -> BudgetStatus {
        if let Some(limit) = self.limits.max_tokens {
            if self.tokens_used > limit {
                return BudgetStatus::TokenBudgetExhausted {
                    used: self.tokens_used,
                    limit,
                };
            }
        }
        if let Some(limit) = self.limits.max_cost_usd {
            if self.cost_usd > limit {
                return BudgetStatus::CostBudgetExhausted {
                    used: self.cost_usd,
                    limit,
                };
            }
        }
        if let Some(limit) = self.limits.max_wall_seconds {
            let elapsed_secs = now_ms.saturating_sub(self.started_at_ms) / 1000;
            if elapsed_secs >= limit {
                return BudgetStatus::WallClockExhausted {
                    elapsed_secs,
                    limit,
                };
            }
        }
        if let Some(limit) = self.limits.max_agents {
            if self.agents_spawned >= limit {
                return BudgetStatus::AgentLimitReached {
                    used: self.agents_spawned,
                    limit,
                };
            }
        }
        BudgetStatus::WithinBudget
    }

    /// Records tokens consumed by delegated work (e.g. the workflow host's
    /// `AgentResult.tokens_used`). Saturating, so recorded usage can never
    /// wrap around and silently reset the token budget.
    pub fn record_tokens(&mut self, count: u64) {
        self.tokens_used = self.tokens_used.saturating_add(count);
    }

    /// Records cost in USD from provider usage reporting. Callers must pass
    /// non-negative, finite amounts; the tracker does not interpret or
    /// normalize provider-specific usage fields.
    pub fn record_cost(&mut self, usd: f64) {
        self.cost_usd += usd;
    }

    /// Records one spawned agent, refusing the spawn (fail closed) when the
    /// inherited agent limit is already reached. A refused spawn is not
    /// recorded, so the used count never exceeds the limit.
    pub fn record_agent_spawned(&mut self) -> Result<(), BudgetError> {
        if let Some(limit) = self.limits.max_agents {
            if self.agents_spawned >= limit {
                return Err(BudgetError::AgentLimitReached {
                    used: self.agents_spawned,
                    limit,
                });
            }
        }
        self.agents_spawned += 1;
        Ok(())
    }
}
