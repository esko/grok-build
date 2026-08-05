# Quickstart

This creates a local adaptive job and stops at a verified commit on an isolated branch.

## 1. Check a provider

```console
croc models test --configured
```

## 2. Register the repository

```console
cd ~/src/my-app
croc projects add app .
croc projects validate app
```

## 3. Start the coordinator

```console
croc --project app
```

Ask:

> Fix the intermittent duplicate-notification bug. Reproduce it before changing code, preserve notification ordering, add a regression test, and stop after a verified local commit.

The coordinator shows preserved intent, estimated budget, delivery target, and provider exposure when policy requires confirmation.

## 4. Observe and steer

```console
croc job list
croc job show <job-id>
croc events follow --job <job-id> --format jsonl
croc job steer <job-id> "Do not change the delivery-provider abstraction."
```

## 5. Inspect and deliver

```console
croc job artifacts <job-id> --type diff
croc job artifacts <job-id> --type tests
croc job deliver <job-id> --target commit
```

This creates a commit on the job branch, not on your checked-out main branch.

Next: follow [Your first job](first-job.md) for a complete transcript.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
