//! Croc executable identity backed by the existing Grok Build composition root.

#[path = "main.rs"]
mod composition_root;

fn main() {
    composition_root::main();
}
