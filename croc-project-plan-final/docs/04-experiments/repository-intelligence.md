# Experiment: Repository Intelligence Populations

## Question

Can cheap, isolated explorers build a more accurate subsystem map with less coordinator context than one broad exploration session?

## Method

Partition by package, entry point, data flow, configuration surface, tests, dependency direction, or runtime lifecycle. Require evidence pointers and a strict schema. Shard reducers merge overlaps and report contradictions.

## Compare

- native Grok explorer;
- DeepSeek V4 Flash explorer;
- optional Morph WarpGrep after native baselines;
- single long-context exploration;
- parallel sliced exploration.

## Metrics

Relevant-file recall, missed context found later, unnecessary reads, latency, cost, coordinator tokens, contradiction rate, and usefulness to downstream workers.
