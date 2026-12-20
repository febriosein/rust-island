// Sematkan ikon aplikasi (packaging/island.ico) ke exe.
include!("../../packaging/winres.rs");

fn main() {
    let root = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    embed_resources(&root.join("packaging/island.ico"), None, &out);
}
