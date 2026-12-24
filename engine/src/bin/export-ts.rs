//! Writes src/platform/generated.ts (see engine/src/typescript.rs).
//! Run with `npm run gen:types`.

fn main() {
    let joined = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(engine::typescript::OUTPUT);
    // engine/../src/platform/generated.ts → src/platform/generated.ts, for messages.
    let path = joined.parent().and_then(|d| d.canonicalize().ok()).map(|d| d.join("generated.ts")).unwrap_or(joined);
    let text = engine::typescript::bindings();
    if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
        println!("{} is up to date", path.display());
        return;
    }
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("couldn't write {}: {e}", path.display()));
    println!("wrote {}", path.display());
}
