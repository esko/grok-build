#[path = "../src/inventory.rs"]
mod inventory;
#[path = "../src/pricing.rs"]
mod pricing;
#[path = "../src/types.rs"]
mod types;

#[test]
fn merging_same_sku_sums_quantity() {
    let mut cart = types::Cart::new();
    inventory::add_to_cart(&mut cart, "A", 2, 100);
    inventory::add_to_cart(&mut cart, "A", 3, 100);
    assert_eq!(
        inventory::cart_quantity(&cart),
        5,
        "merging same SKU must sum quantities, not overwrite"
    );
    assert_eq!(
        inventory::cart_count(&cart),
        1,
        "merging same SKU must not create a second line item"
    );
}

#[test]
fn distinct_skus_are_separate() {
    let mut cart = types::Cart::new();
    inventory::add_to_cart(&mut cart, "A", 1, 50);
    inventory::add_to_cart(&mut cart, "B", 1, 75);
    assert_eq!(inventory::cart_count(&cart), 2);
    assert_eq!(inventory::cart_quantity(&cart), 2);
}
