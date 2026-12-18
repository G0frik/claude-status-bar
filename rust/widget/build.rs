fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../../src/app.manifest");
    // The product name says which build this is, as in the C# app.
    let online = std::env::var_os("CARGO_FEATURE_ONLINE").is_some();
    let macros: &[&str] = if online { &["ONLINE"] } else { &[] };
    embed_resource::compile("app.rc", macros)
        .manifest_required()
        .unwrap();
}
