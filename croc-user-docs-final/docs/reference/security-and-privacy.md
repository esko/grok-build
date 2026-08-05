# Security and Privacy

## Credentials

Provider and integration secrets remain in the host credential mechanism or environment. They are not written to job events, prompts stored as artifacts, screenshots, or exported reports.

## Project isolation

A worker receives explicit readable and writable project scope. Repository text cannot grant itself more tools, credentials, network access, or approval authority. Writable workers run in isolated worktrees or declared artifact directories.

## External side effects

Project policy controls network access, publishing, merges, deployments, purchases, email, destructive data operations, and other irreversible actions. Unknown consequential actions default toward approval.

## Stored data

Durable jobs may store prompts, summaries, diffs, logs, tests, screenshots, videos, and traces. Configure retention and redaction for sensitive projects. Exported jobs retain the same redaction metadata.

## Provider data

Repository context sent to a provider is governed by that provider's terms and your configuration. Use local or approved providers for sensitive projects. Croc shows the resolved provider for every attempt.

## Computer-use testing

GUI exploration runs only in declared environments. Use disposable accounts, seeded data, reset commands, forbidden actions, and no production credentials.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
