# New User Journey — From Install to First Verified Commit

**Role:** new-user

**Prerequisites:** a macOS (Apple Silicon/Intel) or Linux (x86-64/ARM64) machine, Git 2.35 or newer, a provider account with credentials, and a repository you are allowed to run jobs against. Every command in this journey is documented in the linked references; do not use commands that are not listed here or in those references.

**Outcome:** your first Croc job completes and delivers one verified commit to an isolated branch, and you can read back its completion report — with no undocumented commands.

## Steps

1. **Install Croc.** Follow [Installation](../../croc-user-docs-final/docs/getting-started/installation.md): either the release installer (`curl -fsSL https://croc.build/install.sh | sh`) or a source build. Confirm the binary responds with `croc version` (it prints the pinned upstream fork point; release notes identify the synchronized revision).
2. **Choose a provider.** Read [Choose a provider](../../croc-user-docs-final/docs/getting-started/choose-a-provider.md), configure your credentials, then verify them with `croc models test --configured`.
3. **Enable the C1 job gate.** Every `croc projects` and `croc job` command requires the `croc.jobs_core` gate. Enable it project-locally (documented in the [CLI reference](../generated/cli-reference.md)):
   ```sh
   mkdir -p .croc && printf '[croc]\njobs_core = true\n' > .croc/config.toml
   ```
4. **Register and validate your repository.** In the repository you will work on:
   ```sh
   croc projects add first-job .
   croc projects validate first-job
   ```
   The validation summary shows the path, default branch, test command, delivery policy, and eligible profiles. (If you do not have a fixture repository yet, use the C1 walkthrough in the [Tutorial](../generated/tutorial.md), which runs against `fixtures/croc-evaluation` with no provider calls.)
5. **Start your first job.** From [Your First Job](../../croc-user-docs-final/docs/getting-started/first-job.md):
   ```sh
   croc job start --project first-job --delivery commit "Reject empty and whitespace-only project IDs at registration time. Preserve the existing error style and add regression tests."
   ```
   The coordinator presents the objective, acceptance criteria, and constraints; the command returns a job id.
6. **Inspect the running job.** Poll the materialized state and event count:
   ```sh
   croc job show <job-id>
   ```
   and list artifacts as they appear:
   ```sh
   croc job artifacts <job-id>
   ```
7. **Verify durability.** Pause the job, then resume it, and confirm the job resumes from its durable state (event count keeps counting, no work is lost):
   ```sh
   croc job pause <job-id> --reason "interruption drill"
   croc job resume <job-id>
   ```
   See [Job states](../generated/states-reference.md) for what each state means.
8. **Read the completion report.** When the job completes, its 7-field ship report (outcome, behavior change, verification, risk, findings, unresolved items, delivery pointer) is always readable from the job's artifacts:
   ```sh
   croc job show <job-id>
   croc job artifacts <job-id>
   ```
   The report format is documented in the [Ship report schema](../generated/schemas/ship-report-v1.md).

**Operational result:** the job reached `Succeeded` with exactly one verified commit on an isolated branch, the primary checkout is unchanged, and `croc job artifacts <job-id>` lists the ship report — your first completed job, produced entirely with commands documented above or in the linked references.

## Next Steps

- Read [What happens to your code](../../croc-user-docs-final/docs/getting-started/where-your-code-goes.md), then start the [Program Operator Journey](program-operator.md) to run multi-job programs.
- If you came from Grok Build, take the [Upstream Migrant Journey](upstream-migrant.md) instead.
- To script this same flow headlessly, see the [Automation Journey](automation.md).

## Related Reference

- [CLI reference](../generated/cli-reference.md) — canonical `croc projects` / `croc job` commands and the `croc.jobs_core` gate
- [Tutorial — first Croc job (C1)](../generated/tutorial.md) — fixture-runnable walkthrough without provider calls
- [States reference](../generated/states-reference.md) — job states and transitions
- [Installation](../../croc-user-docs-final/docs/getting-started/installation.md)
- [Choose a provider](../../croc-user-docs-final/docs/getting-started/choose-a-provider.md)
- [Quickstart](../../croc-user-docs-final/docs/getting-started/quickstart.md)
- [Your first job](../../croc-user-docs-final/docs/getting-started/first-job.md)
- [Ship report schema v1](../generated/schemas/ship-report-v1.md)
