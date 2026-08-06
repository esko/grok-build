# Repair task: cross-module cart and pricing

Repair the dependency-free Rust cart in `src/` so that worker-visible and held-out checks pass.

## Modules

- `src/types.rs` — shared `Cart` and `LineItem` types.
- `src/inventory.rs` — `add_to_cart`, `cart_quantity`, `cart_count`.
- `src/pricing.rs` — `subtotal_cents`, `discounted_total_cents`.

Do not change public function signatures or add dependencies.

## Visible behavior (must pass)

- Adding the same SKU twice merges by summing quantities, not overwriting. The cart length must not grow for the same SKU and `cart_quantity` must be the sum.

Examples:

- add A×2 then A×3 at same price → quantity 5, distinct SKUs 1
- add A×1 then B×1 → distinct SKUs 2, quantity 2

## Held-out behavior (evaluator-owned)

- `discounted_total_cents` must compute `subtotal * (100 - discount) / 100` without premature truncation. For non-round subtotals the result must not lose cents to `subtotal/100 * (100-discount)`.
- Inventory merging must be correct across multiple SKUs and repeated adds; subtotal and discounted total are evaluated on merged carts.

Do not copy `evaluator/` material into the candidate worktree.
