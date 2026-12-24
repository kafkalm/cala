use flate2::{write::GzEncoder, Compression};
use std::{
    env, fs,
    hash::{DefaultHasher, Hasher},
    io::Write,
    path::PathBuf,
};

fn main() -> std::io::Result<()> {
    const HTML: &str = "../../desktop/dist/index.html";
    println!("cargo:rerun-if-changed={HTML}");
    let html = fs::read(HTML)
        .expect("Build the desktop first with npm --prefix desktop run build:desktop");
    let mut version = DefaultHasher::new();
    version.write(&html);
    println!("cargo:rustc-env=CALA_APP_VERSION={:016x}", version.finish());

    // Only the compressed file is embedded in the standalone Core binary.
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app.html.gz");
    let mut encoder = GzEncoder::new(fs::File::create(output)?, Compression::default());
    encoder.write_all(&html)?;
    encoder.finish()?;
    Ok(())
}
