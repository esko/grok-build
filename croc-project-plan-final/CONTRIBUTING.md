# Contributing

## Branch and commit policy

- Track `xai-org/grok-build` as `upstream`.
- Use the project fork as `origin`.
- Keep `mweinbach/open-grok` as a read-only donor remote when performing the Codex transplant.
- Port donor capabilities as separate, reviewable commits rather than merging donor history wholesale.
- Prefer conventional commits and small semantic changes.

## Required checks

The exact commands will evolve with the fork, but each PR should run the narrowest relevant checks plus the workspace baseline. New crates or commands must be added to the repository verification manifest.

## Architecture changes

Open or amend an ADR when a change:

- introduces a new durable concept;
- changes a public command, event, or persisted schema;
- adds an external dependency or service;
- changes provider semantics;
- changes human approval boundaries;
- creates a new execution mode rather than a reusable primitive.

## Experimental changes

Experiments must be reversible. Put them behind an explicit configuration switch, capture a baseline, define success and stop criteria, and remove failed experiments rather than leaving dormant branches in the product.
