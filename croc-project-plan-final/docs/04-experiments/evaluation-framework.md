# Evaluation Framework

## Purpose

Every orchestration feature must be evaluated against a simpler baseline. The project is especially vulnerable to building impressive machinery that produces more activity but worse software.

## Baselines

At minimum compare:

1. one capable agent with ordinary Grok tools;
2. adaptive coordinator with one worker;
3. adaptive coordinator with cheap parallel workers;
4. stronger planner plus cheap workers where applicable.

## Task suite

Maintain representative local tasks:

- small bug fix;
- cross-module feature;
- multi-repository contract change;
- large mechanical migration;
- intermittent bug diagnosis;
- benchmark optimization;
- UI redesign exploration;
- exploratory GUI defect discovery;
- security review;
- restart/recovery scenario.

## Metrics

Outcome correctness, held-out tests, human acceptance, time, cost, tokens, cache behavior, conflict count, duplicate work, code size, architecture health, repair count, and human interruptions.

## Experimental discipline

- predeclare hypothesis and success threshold;
- pin repository revision and provider model versions;
- use multiple runs for stochastic comparisons;
- store prompts, configs, artifacts, and traces;
- distinguish provider outage from model or harness failure;
- report negative results and remove failed complexity.
