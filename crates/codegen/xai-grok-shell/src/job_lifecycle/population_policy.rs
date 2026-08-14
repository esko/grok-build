//! Pure population policy engine (CROC-040): selects the initial population
//! width, widening decisions, narrowing decisions, and stopping criteria from
//! observable metrics.
//!
//! The engine is deliberately inert: [`PopulationPolicy::evaluate`] performs no
//! I/O, reads no clock, and consumes no randomness, so identical metric vectors
//! always yield identical decisions. The same code drives synthetic streams in
//! tests and real per-worker streams from a later coordinator; the only seam is
//! [`PopulationMetrics`].
//!
//! Metric semantics (all inputs are 0–1 fractions):
//! - `unique_yield`: fraction of worker output that is new relative to the
//!   population aggregate (measured by the future dedup tracker).
//! - `saturation`: how close the population is to diminishing returns (0 = still
//!   discovering new material, 1 = every additional worker re-finds what is
//!   already known).
//! - `contention`: hotspot contention ratio (0 = no shared-resource contention,
//!   1 = workers serialize on the same resource).
//! - `budget_remaining`: fraction of the tool-call budget still available,
//!   derived from CROC-030 `Budgets::max_tool_calls` by the caller.
//! - `elapsed_fraction`: fraction of the wall-clock budget used, derived from
//!   CROC-030 `Budgets::max_wall_clock_secs` by the caller.

/// Observable metrics driving one population decision.
///
/// Callers compute the fractions from their own primitives (e.g. CROC-030
/// `Budgets` for the two budget fractions, a future dedup tracker for
/// `unique_yield`); the engine only reads what it is given.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopulationMetrics {
    /// Fraction of worker output that is unique/new material (0–1).
    pub unique_yield: f64,
    /// How close the population is to diminishing returns (0–1).
    pub saturation: f64,
    /// Hotspot contention ratio (0–1).
    pub contention: f64,
    /// Fraction of the tool-call budget remaining (0–1).
    pub budget_remaining: f64,
    /// Fraction of the wall-clock budget used (0–1).
    pub elapsed_fraction: f64,
}

/// Tuning knobs for the population policy. All fields are public so a caller
/// can derive them from its own budget and workload knowledge.
#[derive(Debug, Clone, PartialEq)]
pub struct PopulationPolicy {
    /// Width a caller should start the population at before the first
    /// `evaluate` call. The engine never derives it: a fresh population has no
    /// metrics yet.
    pub initial_width: usize,
    /// Budget-capped maximum width. The caller caps this from its `Budgets`
    /// (e.g. `max_tool_calls` divided by a per-worker cost floor); the default
    /// is only the pure-engine fallback.
    pub max_width: usize,
    /// Stop when saturation exceeds this (diminishing returns).
    pub saturation_threshold: f64,
    /// Narrow when contention exceeds this (hotspot serialization).
    pub contention_threshold: f64,
    /// Stop when unique yield falls below this (nothing new is being found).
    pub min_unique_yield: f64,
}

/// The single decision one `evaluate` call produces.
#[derive(Debug, Clone, PartialEq)]
pub enum PopulationDecision {
    /// Grow the population. `new_width` never exceeds `max_width`.
    Widen { new_width: usize, reason: String },
    /// Shrink the population. `new_width` is never below 1.
    Narrow { new_width: usize, reason: String },
    /// Keep the current width; no metric fired a change.
    Maintain { width: usize },
    /// Stop the population and report the terminal reason.
    Stop { reason: String },
}

/// Widen only while saturation is below this ceiling: past it, extra workers
/// mostly re-discover what the current population already found.
const WIDEN_SATURATION_CEILING: f64 = 0.5;
/// Widen only while at least this fraction of the tool-call budget remains:
/// late in a budget, extra workers cannot repay their own cost.
const WIDEN_MIN_BUDGET_REMAINING: f64 = 0.5;
/// Widen only while at most this fraction of the wall-clock budget is used.
const WIDEN_MAX_ELAPSED_FRACTION: f64 = 0.5;

impl Default for PopulationPolicy {
    fn default() -> Self {
        Self {
            initial_width: 3,
            max_width: 9,
            saturation_threshold: 0.9,
            contention_threshold: 0.7,
            min_unique_yield: 0.1,
        }
    }
}

impl PopulationPolicy {
    /// Decide what to do with a population of `current_width` workers given
    /// `metrics`.
    ///
    /// Decision order is fixed for determinism:
    /// 1. Hard stops: saturation above threshold, unique yield below minimum,
    ///    tool-call budget exhausted, wall-clock budget exhausted.
    /// 2. Contention: narrow when contention exceeds the threshold and width
    ///    allows it; a contended width-1 population maintains rather than
    ///    widens (widening would amplify the hotspot).
    /// 3. Widen: only while room remains under `max_width` and the population
    ///    is early in both budgets with saturation below the widen ceiling.
    /// 4. Maintain: nothing fired.
    ///
    /// Non-finite metrics fail toward no change ([`PopulationDecision::Maintain`]),
    /// never toward a stop or a resize: a metric glitch must not kill or
    /// reshape the population.
    pub fn evaluate(
        &self,
        metrics: &PopulationMetrics,
        current_width: usize,
    ) -> PopulationDecision {
        if !metrics.unique_yield.is_finite()
            || !metrics.saturation.is_finite()
            || !metrics.contention.is_finite()
            || !metrics.budget_remaining.is_finite()
            || !metrics.elapsed_fraction.is_finite()
        {
            return PopulationDecision::Maintain {
                width: current_width,
            };
        }

        // A zero-width population cannot make progress; fail safe.
        if current_width == 0 {
            return PopulationDecision::Stop {
                reason: "population width is zero; nothing can make progress".to_string(),
            };
        }

        // 1. Hard stops, in a fixed order so the reason is reproducible.
        if metrics.saturation > self.saturation_threshold {
            return PopulationDecision::Stop {
                reason: format!(
                    "saturation {:.3} exceeds threshold {:.3}",
                    metrics.saturation, self.saturation_threshold
                ),
            };
        }
        if metrics.unique_yield < self.min_unique_yield {
            return PopulationDecision::Stop {
                reason: format!(
                    "unique yield {:.3} below minimum {:.3}",
                    metrics.unique_yield, self.min_unique_yield
                ),
            };
        }
        if metrics.budget_remaining <= 0.0 {
            return PopulationDecision::Stop {
                reason: "budget exhausted; no tool-call budget remains".to_string(),
            };
        }
        if metrics.elapsed_fraction >= 1.0 {
            return PopulationDecision::Stop {
                reason: "wall-clock budget exhausted".to_string(),
            };
        }

        // 2. Contention narrows before widening is considered, so a hotspot is
        //    never amplified.
        if metrics.contention > self.contention_threshold {
            if current_width > 1 {
                let new_width = (current_width / 2).max(1);
                return PopulationDecision::Narrow {
                    new_width,
                    reason: format!(
                        "contention {:.3} exceeds threshold {:.3}",
                        metrics.contention, self.contention_threshold
                    ),
                };
            }
            return PopulationDecision::Maintain {
                width: current_width,
            };
        }

        // 3. Widen only while there is room and both budgets are early.
        if current_width < self.max_width
            && metrics.saturation < WIDEN_SATURATION_CEILING
            && metrics.budget_remaining > WIDEN_MIN_BUDGET_REMAINING
            && metrics.elapsed_fraction < WIDEN_MAX_ELAPSED_FRACTION
        {
            let new_width = current_width.saturating_mul(2).min(self.max_width);
            return PopulationDecision::Widen {
                new_width,
                reason: "saturation low and budget remains; widen".to_string(),
            };
        }

        // 4. Nothing fired.
        PopulationDecision::Maintain {
            width: current_width,
        }
    }
}
