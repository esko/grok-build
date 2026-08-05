# Troubleshooting

## A population is producing duplicate work

Inspect `croc job show <job> --population`. Reduce concurrency, increase brief diversity, partition by explicit units, or stop widening. Duplicate trajectories with the same context rarely add much value.

## Merge conflicts are increasing

Pause widening and inspect file hotspots. Ensure one writer owns each scope. Let neutral integration handle collisions. Repartition or refactor an overgrown shared file before adding workers.

## DeepSeek tool calls fail during long thinking sessions

Run `croc models test deepseek/deepseek-v4-flash --tools`. Verify that the native adapter is active and provider reasoning content is preserved. Do not route DeepSeek through a compatibility layer that drops provider-specific fields.

## A job asks too many questions

Review project approval policy. Objective test failures and evidence-backed mechanical findings should normally auto-repair. Product choices and high-risk uncertainty should still reach you.

## The coordinator is slow

Confirm it is using the fast coordinator profile and not receiving raw worker logs. Inspect reducer fan-in and artifact size. Large evidence should be stored as files with compact references.

## UI chaos loops on the same screen

Enable or tighten state abstraction, reset the environment, diversify personas, and require transition novelty. Pure random clicking without state awareness is intentionally not the default.

## The job spends budget without score improvement

Stop widening, inspect evaluator validity, and compare candidate diversity. Population search requires a discriminating evaluator; otherwise switch to a small design exploration or stronger single-agent analysis.

## Herdr shows no events

Check `croc config explain herdr.emit_jsonl`, file permissions, and Herdr's observer path. Croc jobs continue independently of Herdr.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md)
