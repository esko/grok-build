use std::path::PathBuf;
fn main() -> std::io::Result<()> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out_dir = manifest_dir.join("../../..").join("docs/generated");
    let out_dir = out_dir.canonicalize().unwrap_or(out_dir);
    let written = xai_grok_docs_gen::write_all(&out_dir)?;
    for path in &written {
        println!("wrote {}", path.display());
    }
    Ok(())
}
