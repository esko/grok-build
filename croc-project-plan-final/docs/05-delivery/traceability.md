# Architecture and Delivery Traceability

This matrix prevents important decisions from remaining only in narrative documents. Each row points to the normative design, implementation issue, and evidence expected before completion.

| Capability or constraint | Primary design | Delivery issues | Required evidence |
|---|---|---|---|
| Permanent upstream and donor policy | ADR-0001; Open Grok donor map | CROC-010–CROC-014 | remote layout, port ledgers, upstream regression suite |
| Extend built-in orchestrator | ADR-0002; adaptive orchestration | CROC-032 | profile/toolset tests, no second coordinator runtime |
| Adaptive and program jobs | ADR-0003; job lifecycle | CROC-021–CROC-024, CROC-054 | recovery fixtures, small-task no-ceremony eval, long program restart |
| No fixed pstack workflow ports | ADR-0004; prompt/tool/delegation policy | CROC-017, CROC-032 | prompt-fragment evals, topology traces, removable fragments |
| In-process Rust core | ADR-0005; system overview | all runtime issues | dependency review, no required sidecar or gateway |
| Provider-native behavior | ADR-0006; provider adapter spec | CROC-012–CROC-016 | recorded contracts, live smoke tests, usage/cache/compaction continuity |
| Hashline preferred editing | ADR-0007; upstream baseline | CROC-005 | edit success/retry benchmark and regression tests |
| Append-only durable jobs | ADR-0008; job-store spec | CROC-021–CROC-023 | crash/replay/reconciliation matrix |
| Isolated writers and neutral integration | ADR-0009; workspace architecture | CROC-031, CROC-041, CROC-045 | worktree ownership tests, conflict/hotspot telemetry |
| Elastic populations by marginal yield | ADR-0010; population policy | CROC-040–CROC-046 | scaling curves, stop decisions, reducer capacity, negative results |
| Read-only review and separate repair | ADR-0011; findings/gates | CROC-034–CROC-037 | reviewer write denial, bounded repair, same-gate rerun |
| Herdr visibility only | ADR-0012; Herdr architecture | CROC-025, CROC-055 | event compatibility and job independence from Herdr |
| UI exploration and GUI chaos | ADR-0013; experiment specs | CROC-050–CROC-053 | candidate artifacts, sandbox escape tests, reproducible defects |
| Postpone Morph and semantic memory | ADR-0014; scope | experiment-only | native baseline and explicit A/B evidence before any adoption ADR |
| Multi-project execution | project registry; WorkPacket | CROC-020, CROC-030–CROC-031 | distinct repo/cwd fixtures and permission boundaries |
| Bounded delegation and role toolsets | prompt/tool/delegation policy | CROC-017, CROC-038 | depth/budget tests and tool denial tests |
| Intent preservation | WorkPacket and artifacts | CROC-030, CROC-024 | criterion/exclusion propagation fixtures and ship-report mapping |
| Infrastructure failure classification | failure modes; quality gates | CROC-037 | cancelled/flaky/provider-outage fixtures without unnecessary edits |
| Security and redaction | security/trust architecture | CROC-056 | secret scanning, sandbox boundaries, destructive-action interception |
| User-facing documentation quality | test strategy | CROC-057–CROC-058 | docs validation, examples, migration and recovery walkthroughs |


| Git, PR, CI, and merge delivery | ADR-0015; delivery architecture/spec | CROC-060–CROC-062 | interruption matrix, protected branch, full PR journey |
| Foreground/detached ownership | ADR-0016; supervisor architecture/spec | CROC-063 | dual-owner, stale epoch, detach/attach, crash recovery |
| Evaluators and selection | ADR-0017; evaluator architecture/spec | CROC-065–CROC-066 | calibration, noisy benchmark, held-out regression |
| Resource and sandbox scheduling | ADR-0018; scheduler spec | CROC-067–CROC-068 | atomic leases, browser/port/account isolation, cleanup/backpressure |
| Headless and CI operation | ADR-0019; headless spec | CROC-069, CROC-073 | JSON schemas, event resume, CI fixture |
| Project provider/tool/data policy | ADR-0020; project policy spec | CROC-070, CROC-075 | deny/fallback, scoped secrets, exposure dry run |
| Visual artifact review | ADR-0021; gallery spec | CROC-071 | gallery isolation, blinded comparison, annotations/synthesis |
| Program unit operations | ADR-0022; unit architecture/spec | CROC-064 | priority/retry/invalidation/partial delivery/replay |
| Extension compatibility | prompt/tool/delegation policy | CROC-072 | agent, skill, evaluator, adapter schemas and permission tests |
| Fresh-user journey | roadmap and test strategy | CROC-073–CROC-076 | generated reference, runnable tutorial, usability test |

| Croc product identity and namespace | ADR-0023; naming contract | CROC-002, CROC-080–CROC-083 | binary/path/branch/metadata consistency and upstream-content compatibility |
| Core/provider track independence | ADR-0024; roadmap | CROC-001, CROC-020–CROC-034, CROC-060 | core fixture succeeds before provider track completion |
| Upstream maintenance and divergence | upstream maintenance strategy | CROC-084–CROC-085 | compatibility CI, patch inventory, rebase-cost metrics, deletion evidence |
| Product shell and lifecycle | product shell spec | CROC-080–CROC-083 | generated help/completions, signed release, migration and retention fixtures |
| Product-level validation and kill criteria | project success and kill criteria | CROC-086 | baseline comparison, promotion/removal verdict per release |

## Milestone exit discipline

A milestone is not complete because its issues are closed. Its exit criteria must link to stored evaluation artifacts, and later milestones may not silently relax an earlier invariant. Any change to an accepted row requires an ADR amendment or superseding ADR plus updated issues and tests.
