# CROC-076 Verification — Role-Based Documentation Journeys

Checked: 2026-08-07. Documentation-only slice: no `cargo test` applies (no Rust changes). Checks below are executable grep/link checks over `docs/journeys/**` and the referenced documentation.

## Checklist

| Journey file | Template fields (Role / Prerequisites / Outcome / Steps / Next Steps / Related Reference) | Final step ends at an operational result | Next Steps present |
|---|---|---|---|
| `new-user.md` | all 6 present | yes — job `Succeeded` with verified commit on isolated branch and ship report readable via `croc job artifacts` | yes |
| `upstream-migrant.md` | all 6 present | yes — `migration-plan.json` + dated backup exist, `croc doctor` clean, one job completed with ship report | yes |
| `program-operator.md` | all 6 present | yes — unit delivered to target with verification evidence and ship report; priority visible; interruption recovered | yes |
| `population-experimenter.md` | all 6 present | yes — Pareto frontier in artifacts, gate result records pass or documented decision, evidence attached | yes |
| `ui-qa.md` | all 6 present | yes — annotated decision record naming selected base (or rejection) with rerun verification evidence | yes |
| `security.md` | all 6 present | yes — gate result recorded: pass, or fail with blockers fixed+verified or human-assigned owners | yes |
| `automation.md` | all 6 present | yes — terminal-state job, event stream consumed exactly once from stored sequence, verified commit/PR + ship report | yes |
| `extension-author.md` | all 6 present | yes — extension passed `croc projects validate` and was invoked in a completed job, or explicit calibration evidence against widening | yes |

Template-field check command (all must print 1 per field):

```sh
for f in docs/journeys/*.md; do
  [ "$f" = "docs/journeys/VERIFICATION.md" ] && continue
  for field in '^\*\*Role:\*\*' '^\*\*Prerequisites:\*\*' '^\*\*Outcome:\*\*' '^## Steps' '^## Next Steps' '^## Related Reference'; do
    grep -c "$field" "$f"
  done
done
```

Result: all eight files print `1 1 1 1 1 1`. Each journey also carries a bold `**Operational result:**` paragraph before `## Next Steps` naming the durable artifact, verified state, or decision record its final step produces — this is what makes "no journey ends before an operational result" mechanically checkable.

## New-user command whitelist

Every command used in `new-user.md` (code blocks and inline) appears in `docs/generated/cli-reference.md`, `docs/generated/tutorial.md`, or a linked `croc-user-docs-final` getting-started/reference doc:

| Command in `new-user.md` | Where documented |
|---|---|
| `curl -fsSL https://croc.build/install.sh \| sh` (or source build) | `croc-user-docs-final/docs/getting-started/installation.md` |
| `croc version` | `croc-user-docs-final/docs/reference/cli.md`, `migration-from-upstream.md` |
| `croc models test --configured` | `getting-started/choose-a-provider.md`, `getting-started/quickstart.md` |
| `mkdir -p .croc && printf '[croc]\njobs_core = true\n' > .croc/config.toml` | `docs/generated/cli-reference.md` (gate example) |
| `croc projects add first-job .` | `getting-started/first-job.md`, `docs/generated/cli-reference.md`, `tutorial.md` |
| `croc projects validate first-job` | `getting-started/first-job.md`, `docs/generated/cli-reference.md`, `tutorial.md` |
| `croc job start --project first-job --delivery commit "…"` | `getting-started/first-job.md`; base command in `docs/generated/cli-reference.md` |
| `croc job show <job-id>` | `docs/generated/cli-reference.md` |
| `croc job pause <job-id> --reason "…"` | `docs/generated/cli-reference.md` |
| `croc job resume <job-id>` | `docs/generated/cli-reference.md` |
| `croc job artifacts <job-id>` | `docs/generated/cli-reference.md` |

## Link resolution

All relative links in `docs/journeys/*.md` were resolved from the journey directory against the integrated tree (`/Users/esko/github/grok-build`):

- `croc-user-docs-final/docs/**` links — all resolve.
- `croc-project-plan-final/docs/**` and `croc-project-plan-final/templates/FINDING.md` links — all resolve.
- Inter-journey links (`new-user.md`, `program-operator.md`, etc.) — all resolve.
- `docs/generated/**` links (`cli-reference.md`, `tutorial.md`, `states-reference.md`, `events-reference.md`, `config-reference.md`, `schemas/ship-report-v1.md`) — all six files exist in the integrated tree and land on `croc/integration` with CROC-073; they are untracked at integration time, so the isolated worktree check was run against the main checkout.

## Other checks

- `git diff --check` — clean (no whitespace errors).
- No Rust, configuration, or generated files were touched; mutable scope was exactly `docs/journeys/**` and `docs/implementation/issues/CROC-076/`.
- Intent artifact: `docs/implementation/issues/CROC-076/intent.md` records objective, acceptance criteria, constraints, explicit exclusions, decisions, open product questions, risk, verification, telemetry, and rollback path.
