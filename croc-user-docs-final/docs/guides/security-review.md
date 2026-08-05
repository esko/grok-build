# Security Review

Security review is best treated as a set of narrow, evidence-required lenses rather than one broad request to “find vulnerabilities.”

## Partition by trust boundary

Inputs, authentication, authorization, secret handling, file formats, network endpoints, privilege transitions, unsafe code, dependency boundaries, and concurrency.

## Request

> Review the token-issuance change. Use separate lenses for authorization bypass, secret leakage, replay, logging, and backward compatibility. Every blocking finding needs a concrete path or reproduction attempt. Do not modify code during review.

## Repair

Accepted objective findings go to a separate repair worker and the original security gate reruns. High-risk ambiguous findings surface to the user after the bounded repair policy is exhausted.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
