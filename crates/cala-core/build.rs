use std::{env, fs, path::PathBuf};
fn main() {
    generate(
        "src/model_gateway/presets",
        "PRESETS",
        "Preset",
        "gateway_presets.rs",
    );
    generate(
        "src/subscriptions",
        "SOURCES",
        "Source",
        "subscription_sources.rs",
    );
}
fn generate(directory: &str, registry: &str, ty: &str, output: &str) {
    let dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join(directory);
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut paths: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    paths.sort();
    let mut source = String::new();
    let mut entries = Vec::new();
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap();
        source.push_str(&format!("#[path = {path:?}] mod preset_{name};\n"));
        entries.push(format!("preset_{name}::PROVIDER"));
    }
    source.push_str(&format!(
        "pub(crate) static {registry}: &[{ty}] = &[{}];",
        entries.join(",")
    ));
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(output),
        source,
    )
    .unwrap();
}
