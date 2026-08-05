# Authoring a Trustworthy Evaluator

Population search begins with the evaluator, not the worker count.

## 1. Separate validity and optimization

```toml
[evaluators.kernel-speed]
version = "1.0.0"
kind = "multi-objective"

[[evaluators.kernel-speed.constraints]]
metric = "correct_cases"
op = "eq"
value = 1000

[[evaluators.kernel-speed.objectives]]
metric = "median_us"
direction = "minimize"
minimum_improvement = 0.02
```

A fast incorrect candidate is invalid, not second best.

## 2. Declare runner and resources

```toml
[evaluators.kernel-speed.runner]
command = "./scripts/evaluate-kernel {candidate}"
timeout = "5m"

[evaluators.kernel-speed.resources]
cpu_weight = 4
memory_mb = 4096
exclusive_keys = ["gpu:0"]
```

Timeouts and runner crashes are evaluator failures, not candidate score zero.

## 3. Calibrate

```console
croc evaluator calibrate kernel-speed --project kernels
```

Use known-good, degraded, and invalid fixtures. Calibration measures noise, minimum meaningful difference, parser failure, timeout, and accidental score leakage.

## 4. Protect held-out evidence

Do not expose held-out cases or secret weights to candidate workers. Fix the selection protocol before observing results. For semantic or UI comparison, combine deterministic checks with blinded comparative review.

## 5. Pilot and widen

```console
croc job start --project kernels --capability population-search --max-agents 4   "Improve the selected kernel against evaluator kernel-speed."
```

Inspect valid unique yield, score variance, evaluator failures, and resource wait. Widen only when the pilot demonstrates value.

## 6. Reproduce

```console
croc evaluator run kernel-speed --candidate <path>
croc job export <job> ./experiment-record
```

Related: [Population search](population-search.md), [Population policy](../reference/population-policy.md), and [Resource scheduling](../operations/resource-scheduling.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
