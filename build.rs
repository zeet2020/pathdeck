// Embed assets/pathdeck.ico as the .exe icon on Windows; no-op elsewhere.
fn main() {
    println!("cargo:rerun-if-changed=assets/pathdeck.rc");
    println!("cargo:rerun-if-changed=assets/pathdeck.ico");
    embed_resource::compile("assets/pathdeck.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
