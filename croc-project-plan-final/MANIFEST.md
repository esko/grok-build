# Croc Project and Implementation Starter Manifest

Implementation, architecture, ADR, experiment, delivery, and agent-operating documents.

Generated: 2026-08-06

- Package directory: `croc-project-plan-final`
- Content files excluding this manifest: **113**
- Markdown documents excluding this manifest: **113**
- Approximate Markdown word count excluding this manifest: **28,931**

The table excludes `MANIFEST.md` so its own hash and counts do not become circular.

| Path | Words | SHA-256 (first 12) |
|---|---:|---|
| `AGENTS.md` | 524 | `d155d116f105` |
| `CONTRIBUTING.md` | 167 | `2c27b6225600` |
| `NORTH_STAR.md` | 513 | `77194174b729` |
| `QUALITY_AUDIT.md` | 439 | `1e2366f444f5` |
| `README.md` | 620 | `cb48cb5d079d` |
| `REMEDIATION_REPORT.md` | 142 | `513f35e3f3cc` |
| `docs/00-context/open-grok-donor-map.md` | 514 | `d024336603c6` |
| `docs/00-context/fork-design-donor-map.md` | 497 | `6608deaa3163` |
| `docs/00-context/research-lessons.md` | 465 | `90ae8e05ec3a` |
| `docs/00-context/upstream-baseline.md` | 327 | `e85db9ef144b` |
| `docs/01-product/principles.md` | 271 | `3e203b001e92` |
| `docs/01-product/scope.md` | 284 | `fcc29d9a1fa9` |
| `docs/01-product/user-stories.md` | 230 | `dc16bcb0c283` |
| `docs/01-product/vision.md` | 224 | `2cb405b045b6` |
| `docs/02-architecture/adaptive-orchestration.md` | 351 | `5e35f801d4f7` |
| `docs/02-architecture/artifacts-and-context.md` | 187 | `d227900d4983` |
| `docs/02-architecture/elastic-populations.md` | 362 | `3ec584f07573` |
| `docs/02-architecture/evaluator-framework.md` | 314 | `b1cdbdf94464` |
| `docs/02-architecture/failure-modes.md` | 689 | `a3fddd9071e2` |
| `docs/02-architecture/git-delivery-lifecycle.md` | 474 | `89772bd7f7c8` |
| `docs/02-architecture/headless-and-automation.md` | 214 | `d2ce9d8b225f` |
| `docs/02-architecture/herdr.md` | 112 | `33ee8c569ad0` |
| `docs/02-architecture/job-lifecycle.md` | 242 | `883d2c2dcb1a` |
| `docs/02-architecture/job-supervisor.md` | 356 | `7012fe1c8d84` |
| `docs/02-architecture/model-strategy.md` | 329 | `aff8cf7172c7` |
| `docs/02-architecture/observability.md` | 174 | `626668173101` |
| `docs/02-architecture/program-unit-operations.md` | 223 | `ebda14e1287f` |
| `docs/02-architecture/project-provider-policy.md` | 212 | `36c3f86bd251` |
| `docs/02-architecture/prompt-tool-and-delegation-policy.md` | 720 | `1055020cbb24` |
| `docs/02-architecture/quality-gates.md` | 234 | `c06614993596` |
| `docs/02-architecture/resource-and-sandbox-scheduling.md` | 300 | `4650b5e2508b` |
| `docs/02-architecture/security-and-trust.md` | 211 | `84197b78d9d0` |
| `docs/02-architecture/system-overview.md` | 334 | `6efc6ed433f1` |
| `docs/02-architecture/ui-artifact-review.md` | 177 | `ea3acbbfca94` |
| `docs/02-architecture/workspaces-and-integration.md` | 266 | `056772e0845d` |
| `docs/03-specs/cli-tools.md` | 179 | `dce06ffb91f1` |
| `docs/03-specs/configuration.md` | 132 | `e4a48ca6e2f8` |
| `docs/03-specs/evaluators.md` | 95 | `596825364e1a` |
| `docs/03-specs/events.md` | 103 | `d5c8d24b18de` |
| `docs/03-specs/findings-and-gates.md` | 125 | `64404208912c` |
| `docs/03-specs/git-delivery.md` | 111 | `dc824f8a43e9` |
| `docs/03-specs/headless-api.md` | 92 | `12b830ab6519` |
| `docs/03-specs/job-store.md` | 151 | `34e2f4394ae7` |
| `docs/03-specs/population-policy.md` | 162 | `7c23f891cfa8` |
| `docs/03-specs/product-shell-and-lifecycle.md` | 162 | `b89d1173c2e2` |
| `docs/03-specs/program-units.md` | 96 | `60adf6b838e4` |
| `docs/03-specs/project-policy.md` | 58 | `c0450bbd6cd4` |
| `docs/03-specs/project-registry.md` | 119 | `01786b60160d` |
| `docs/03-specs/provider-adapters.md` | 304 | `efda2c1b5816` |
| `docs/03-specs/resource-scheduler.md` | 70 | `661f7234a8bd` |
| `docs/03-specs/supervisor.md` | 103 | `1b2495db1f26` |
| `docs/03-specs/swarm-primitives.md` | 174 | `35a173a9c6f7` |
| `docs/03-specs/ui-gallery.md` | 63 | `7bba84c4fb83` |
| `docs/03-specs/work-packet.md` | 137 | `2af9d33c96c9` |
| `docs/04-experiments/cursor-harness-lessons.md` | 791 | `21ba46a02366` |
| `docs/04-experiments/deepseek-population-study.md` | 195 | `896b0d1578ca` |
| `docs/04-experiments/evaluation-framework.md` | 165 | `123a86d7afe6` |
| `docs/04-experiments/gui-chaos-testing.md` | 262 | `a58fedf40a33` |
| `docs/04-experiments/migration-factory.md` | 115 | `9ec5df2dc3a8` |
| `docs/04-experiments/population-use-case-catalog.md` | 967 | `e07271a290cc` |
| `docs/04-experiments/project-success-and-kill-criteria.md` | 330 | `f13d1ce4fce5` |
| `docs/04-experiments/repository-intelligence.md` | 96 | `48e22615d90b` |
| `docs/04-experiments/review-ensembles.md` | 108 | `8e43e0f4ea7b` |
| `docs/04-experiments/ui-exploration.md` | 206 | `67ac3172d32e` |
| `docs/05-delivery/definition-of-done.md` | 88 | `3938c1eb071f` |
| `docs/05-delivery/issues/backlog.md` | 3,355 | `9667e09c481f` |
| `docs/05-delivery/issues/implementation-ready-core-slice.md` | 701 | `60276b752be6` |
| `docs/05-delivery/milestones/C1-core-vertical-slice.md` | 114 | `6b82b87ab1e2` |
| `docs/05-delivery/milestones/M0-baseline-and-measurement.md` | 112 | `75347d4e6ad2` |
| `docs/05-delivery/milestones/M1-provider-foundation.md` | 131 | `1b7087b1fa21` |
| `docs/05-delivery/milestones/M2-durable-jobs.md` | 81 | `9f0bc8a6c494` |
| `docs/05-delivery/milestones/M3-adaptive-orchestration.md` | 93 | `a04b20cd42e9` |
| `docs/05-delivery/milestones/M4-elastic-populations.md` | 78 | `460828893047` |
| `docs/05-delivery/milestones/M5-productization.md` | 108 | `796031ceb76b` |
| `docs/05-delivery/release-strategy.md` | 210 | `dd5c416a0382` |
| `docs/05-delivery/release-tiers.md` | 169 | `c240fb245c27` |
| `docs/05-delivery/roadmap.md` | 357 | `490b65f7569d` |
| `docs/05-delivery/test-strategy.md` | 510 | `07fb09b0f502` |
| `docs/05-delivery/traceability.md` | 760 | `a857d2245df7` |
| `docs/05-delivery/upstream-maintenance.md` | 328 | `6bfeccea07fd` |
| `docs/06-adrs/ADR-0001-use-current-xai-grok-build-as-permanent-upstream.md` | 137 | `947784f8ff56` |
| `docs/06-adrs/ADR-0002-extend-the-built-in-orchestrator.md` | 111 | `a890a56aa726` |
| `docs/06-adrs/ADR-0003-use-adaptive-jobs-and-program-jobs.md` | 125 | `535b44bbfb16` |
| `docs/06-adrs/ADR-0004-use-execution-primitives-instead-of-pstack-workflow-ports.md` | 132 | `4f34c9a5460f` |
| `docs/06-adrs/ADR-0005-keep-core-orchestration-in-process-rust.md` | 122 | `262c020cc120` |
| `docs/06-adrs/ADR-0006-preserve-provider-native-behavior.md` | 104 | `b09dd9adb23a` |
| `docs/06-adrs/ADR-0007-use-upstream-hashline-as-preferred-editing-path.md` | 120 | `4b1041ee6d08` |
| `docs/06-adrs/ADR-0008-persist-jobs-with-append-only-local-events.md` | 115 | `703b5ab36d70` |
| `docs/06-adrs/ADR-0009-use-isolated-writers-and-neutral-integration.md` | 110 | `6f62f2b9265e` |
| `docs/06-adrs/ADR-0010-scale-populations-by-marginal-verified-yield.md` | 124 | `7d05cce1febe` |
| `docs/06-adrs/ADR-0011-separate-reviewers-from-repair-writers.md` | 118 | `908db765a732` |
| `docs/06-adrs/ADR-0012-use-herdr-only-as-a-visibility-surface.md` | 118 | `9e49d07414d9` |
| `docs/06-adrs/ADR-0013-add-ui-exploration-and-gui-chaos-as-optional-capabilities.md` | 133 | `ddf948818eb4` |
| `docs/06-adrs/ADR-0014-postpone-morph-and-semantic-memory.md` | 118 | `bb9c8d2ed7db` |
| `docs/06-adrs/ADR-0015-specify-git-pr-ci-and-merge-delivery.md` | 103 | `65b16e64a813` |
| `docs/06-adrs/ADR-0016-use-an-optional-in-process-job-supervisor.md` | 99 | `90e29541d1ef` |
| `docs/06-adrs/ADR-0017-make-evaluators-first-class-versioned-artifacts.md` | 98 | `e1316c0cc965` |
| `docs/06-adrs/ADR-0018-schedule-real-resources-not-agent-counts.md` | 96 | `65b050441164` |
| `docs/06-adrs/ADR-0019-provide-a-stable-headless-interface.md` | 93 | `67079da0b209` |
| `docs/06-adrs/ADR-0020-enforce-project-provider-and-tool-policy-before-routing.md` | 100 | `14c9f9beb950` |
| `docs/06-adrs/ADR-0021-add-a-local-ui-artifact-gallery.md` | 97 | `cfcbd555c565` |
| `docs/06-adrs/ADR-0022-model-program-units-as-first-class-operational-objects.md` | 95 | `8aae1d4cb31a` |
| `docs/06-adrs/ADR-0023-use-croc-product-identity.md` | 221 | `a41a562ec255` |
| `docs/06-adrs/ADR-0024-decouple-core-delivery-from-provider-expansion.md` | 186 | `8e3a14f67a4b` |
| `docs/06-adrs/README.md` | 465 | `5d7fe28b0d2e` |
| `docs/07-references/sources.md` | 421 | `5ea7b018910f` |
| `templates/DESIGN_DECISION.md` | 89 | `24bfb661d7c4` |
| `templates/EXPERIMENT.md` | 104 | `2abeaf111e57` |
| `templates/FINDING.md` | 62 | `a5c0307b46b4` |
| `templates/INTENT.md` | 52 | `a01ae5053fbe` |
| `templates/ISSUE.md` | 92 | `59506b6017d1` |
| `templates/SHIP_REPORT.md` | 90 | `bbd595dafee7` |
| `templates/WORK_PACKET.md` | 117 | `3743b85ea23d` |
