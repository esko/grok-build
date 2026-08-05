# Quality Gates and Repair

## Gate model

A gate consumes an artifact plus preserved intent and returns typed findings. It may be deterministic, model-based, or hybrid.

```text
artifact → gate → pass
                → auto-fix findings
                → ask-user findings
                → no-op observations
                → fail
```

## Finding actions

- `auto_fix`: objective defect with enough evidence and a permitted repair scope.
- `ask_user`: product choice, irreversible action, policy ambiguity, or unknown consequential classification.
- `no_op`: valid observation that does not block the current objective.
- `fail`: unrecoverable gate or infrastructure failure.

Unknown action classification defaults to `ask_user` for consequential findings.

## Reviewer isolation

Reviewers are read-only. They should not silently “improve” code while judging it. Accepted repair findings are sent to a separate repair worker, then the same gate runs again.

## Repair bounds

Suggested defaults:

- deterministic test/lint repair: 3 attempts;
- CI infrastructure rerun: 3 deterministic reruns before model repair;
- model review repair: 1 attempt unless the issue is clearly mechanical;
- security/high-risk repair: explicit policy, often human review after one failed repair.

## Review lenses

Use multiple lenses only when risk or uncertainty warrants them. Lenses may differ by rubric, context, tool access, or model family. Examples: correctness, concurrency, security, API compatibility, resource lifecycle, UI behavior, accessibility, test sufficiency, and intent consistency.

## Gate evidence

Every blocking finding needs evidence: file/line, failing command, trace, screenshot, minimal reproduction, benchmark delta, or explicit violated acceptance criterion. Pure stylistic preference is nonblocking unless repository policy says otherwise.
