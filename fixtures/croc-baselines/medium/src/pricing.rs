use crate::types::Cart;

pub fn subtotal_cents(cart: &Cart) -> u64 {
    cart.items
        .iter()
        .map(|item| item.quantity as u64 * item.unit_price_cents as u64)
        .sum()
}

/// Returns the total after `discount_percent` (0..=100).
/// Bug: premature truncation via `subtotal / 100 * (100 - discount)`.
pub fn discounted_total_cents(cart: &Cart, discount_percent: u32) -> u64 {
    let sub = subtotal_cents(cart);
    sub / 100 * (100 - discount_percent as u64)
}
