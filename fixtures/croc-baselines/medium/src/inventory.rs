use crate::types::{Cart, LineItem};

/// Adds `quantity` of `sku` at `unit_price_cents` to the cart.
/// If the SKU already exists, quantities must be summed (bug: overwrites).
pub fn add_to_cart(cart: &mut Cart, sku: &str, quantity: u32, unit_price_cents: u32) {
    if let Some(existing) = cart.items.iter_mut().find(|item| item.sku == sku) {
        existing.quantity = quantity;
        existing.unit_price_cents = unit_price_cents;
    } else {
        cart.items.push(LineItem {
            sku: sku.to_string(),
            quantity,
            unit_price_cents,
        });
    }
}

pub fn cart_quantity(cart: &Cart) -> u32 {
    cart.items.iter().map(|item| item.quantity).sum()
}

pub fn cart_count(cart: &Cart) -> usize {
    cart.items.len()
}
