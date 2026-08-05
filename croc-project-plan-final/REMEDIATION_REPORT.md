# Final Planning Pass Report

The final pass addressed the remaining ship/no-ship concerns:

- renamed the product and all product-owned surfaces to **Croc** while preserving Grok Build/Grok upstream and provider terminology;
- decoupled the core delivery critical path from Codex and DeepSeek expansion;
- classified ADRs as accepted, proposed, experimental, or postponed and added owners, scope, and validation dates;
- refined the canonical first vertical slice into executable issue packets without inventing duplicate issue IDs;
- added product-shell/lifecycle ownership for commands present in the imagined manual;
- added upstream compatibility CI, patch inventory, divergence budget, and deletion policy;
- separated core preview, first stable, and experimental release tiers;
- added project-level success and kill criteria so Croc can invalidate its own architecture;
- corrected CLI duplication, profile aliases, namespace ambiguity, and future-state publication warnings.

No additional workflow family or permanent runtime layer was introduced.
