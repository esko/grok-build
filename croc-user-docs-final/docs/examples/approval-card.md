# Example Approval Card

```text
Decision required: public pagination compatibility

The new API returns `next_cursor`, while the existing web client also reads
`next_page`. Two verified implementations remain:

A. Emit both fields for one release
   + No coordinated deployment required
   + Lowest immediate risk
   - Temporary duplicate contract and cleanup work

B. Change server and web atomically
   + Cleaner contract immediately
   - Older clients fail; requires coordinated deployment

Evidence
- API compatibility test: A passes old and new clients
- Deployment inventory: two older internal consumers still active
- Security impact: none identified

Recommended safe choice: A
Blocked units: web integration, release notes
```

The coordinator asks for a decision because compatibility duration is a product and rollout choice, not an objective coding defect.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
