# Steering and Approvals

## Steer a running job

```console
croc job steer <job> "Prefer the existing event abstraction; do not introduce Kafka."
```

Inside the TUI:

```text
/steer Prefer the existing event abstraction; do not introduce Kafka.
```

Steering is recorded and may invalidate pending units. Completed work is not silently rewritten; the coordinator explains any rework.

## Pause and resume

```console
croc job pause <job>
croc job resume <job>
```

Pause stops new work and requests cancellation of active attempts when safe. Durable state remains available.

## Approval cards

When human input is required, Croc shows:

- the exact decision;
- concrete alternatives;
- consequences and evidence;
- which units are blocked;
- the safest default action.

Approve from the TUI or CLI:

```console
croc job approve <job> --choice keep-backward-compat
```

## What should reach you

Product choices, irreversible changes, security-sensitive ambiguity, public API breaks, and exhausted high-risk repairs. Ordinary test failures and objective review findings should repair autonomously within policy.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
