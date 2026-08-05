# Future-State Documentation Verification Record

> This audit applies to a future-state design exercise for Croc, not a released product.

Audit date: 2026-08-04

The manual is organized around user journeys and clearly distinguishes **Croc** from upstream **Grok Build** and xAI **Grok** models. Product-owned commands, paths, branches, and metadata consistently use Croc naming.

## Journey coverage

The package guides:

- a first-time developer from installation through a verified commit;
- an upstream Grok Build user through compatibility, migration, and rollback;
- a model power user through authentication, profiles, fallbacks, quotas, privacy, and capability tests;
- an operator through foreground and detached jobs, recovery, and program-unit control;
- a population experimenter through evaluator authoring, calibration, budgets, and stopping behavior;
- frontend and QA users through UI exploration, visual comparison, and isolated GUI chaos testing;
- CI users through JSON/JSONL, stable exit classes, event resumption, and exported evidence;
- administrators through provider/tool/secret/network and data policy;
- contributors through supported extension surfaces.

## Consistency guarantees

- The CLI reference includes every Croc command family used by the guides.
- Provider IDs and model profiles use canonical names.
- Product state uses `.croc`, XDG Croc paths, and `croc/...` branches; upstream `.grok` content is mentioned only as compatibility surface.
- The README prominently labels URLs, commands, and model claims as an imagined end-state contract.
- Release tiers separate stable daily behavior from calibrated experimental populations and UI/GUI capabilities.
- Every content page routes back to the documentation home and operational reference.

Before real publication, generated runtime references and actual release metadata replace this design package as authority.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](README.md) · [CLI reference](docs/reference/cli.md) · [Troubleshooting](docs/operations/troubleshooting.md)
