#[path = "../medium/src/inventory.rs"]
mod inventory;
#[path = "../medium/src/pricing.rs"]
mod pricing;
#[path = "../medium/src/types.rs"]
mod types;

#[test]
fn discount_does_not_truncate_cents() {
    let mut cart = types::Cart::new();
    inventory::add_to_cart(&mut cart, "A", 3, 33); // subtotal 99
                                                   // 10% discount: 99 * 90 / 100 = 89 (truncated), buggy: 99/100*90 = 0
    assert_eq!(pricing::discounted_total_cents(&cart, 10), 89);
    // Another case: 199 * 85 / 100 = 169, buggy: 199/100*85 = 85
    let mut cart2 = types::Cart::new();
    inventory::add_to_cart(&mut cart2, "B", 199, 1);
    assert_eq!(pricing::discounted_total_cents(&cart2, 15), 169);
}

#[test]
fn merged_cart_subtotal_and_discount() {
    let mut cart = types::Cart::new();
    inventory::add_to_cart(&mut cart, "A", 2, 100);
    inventory::add_to_cart(&mut cart, "A", 3, 100);
    inventory::add_to_cart(&mut cart, "B", 1, 50);
    assert_eq!(pricing::subtotal_cents(&cart), 550);
    assert_eq!(pricing::discounted_total_cents(&cart, 20), 440);
}

#[test]
fn accepts_multiple_merges() {
    let mut cart = types::Cart::new();
    for _ in 0..5 {
        inventory::add_to_cart(&mut cart, "X", 1, 10);
    }
    assert_eq!(inventory::cart_quantity(&cart), 5);
    assert_eq!(inventory::cart_count(&cart), 1);
}
