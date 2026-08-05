# Project Provider, Tool, and Data Policy

Routing is a data-governance decision. Project policy determines which providers, authentication modes, local endpoints, external CLIs, tools, network destinations, secrets, and artifact classes may receive project content.

## Resolution order

Global/user policy is most authoritative, then project policy, job narrowing, work-packet capability request, and finally role/profile preference. Lower layers cannot expand permissions.

## Controls

Projects may define allowed/denied providers, authentication modes, local-only requirements, endpoint/region rules, source/diff/log/screenshot exposure, retention class, approved model families, cost and quota ceilings, fallback order, writable roots, shell/network/Git/browser permissions, secret references, and external adapters.

Workers receive scoped secret references rather than the full supervisor environment. Files and artifacts may be classified `public`, `internal`, `confidential`, or `restricted` independently.

The router filters ineligible choices first, then optimizes capability, latency, expected retries, quota, cache continuity, and cost. Failure to find an eligible model pauses or fails with an explainable policy result; it never broadens exposure.

Example preflight summary:

```text
Source:       acme-web (confidential)
Allowed:      xai, codex
Denied:       deepseek by project policy
Screenshots:  local only
Network:      GitHub and package registries
Merge:        manual approval
```

Every provider/tool invocation records the controlling policy, data class, endpoint/model, artifact digests, and credential reference ID, subject to retention and redaction.
