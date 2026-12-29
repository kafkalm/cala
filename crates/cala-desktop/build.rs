fn main() {
    println!("cargo:rustc-check-cfg=cfg(cala_gtk)");
    #[cfg(target_os = "linux")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        linux_views()
    }
    for file in [
        "emoji-data.cjs",
        "package-lock.json",
        "src/shared/session/mermaidRuntime.ts",
    ] {
        println!("cargo:rerun-if-changed=../../desktop/{file}");
    }
    // Store the language packs separately so opening a picker reads only one translation.
    let catalog=std::process::Command::new("node")
        .current_dir("../../desktop").args(["-e",r#"
            const {icons,translations,groups}=require('./emoji-data.cjs');
            const path=require('node:path'),fs=require('node:fs'),z=require('node:zlib');
            const mermaid=fs.readFileSync('src/shared/session/mermaidRuntime.ts','utf8')
              .replace(/^import mermaid .*;$/m,'').replace('export function render','function render');
            fs.writeFileSync(path.join(process.env.OUT_DIR,'diagram.js'),require('node:module').stripTypeScriptTypes(mermaid));
            for(const [key,value] of Object.entries({icons,...translations,groups:JSON.stringify(groups)}))
              fs.writeFileSync(path.join(process.env.OUT_DIR,key+'.json.gz'),z.gzipSync(value));
        "#]).status().expect("Install Node.js to build the desktop catalog");
    assert!(
        catalog.success(),
        "Install desktop dependencies with npm ci --prefix desktop"
    );
    println!("cargo:rerun-if-changed=../../desktop/computer-use.cjs");
    let detector = include_str!("../../desktop/computer-use.cjs");
    for (from, to) in [
        ("version", "DRIVER_VERSION"),
        ("installerDigest", "DRIVER_SHA"),
    ] {
        let value = detector
            .lines()
            .find_map(|s| s.strip_prefix(&format!("const {from} = '")))
            .and_then(|s| s.strip_suffix("';"))
            .expect("desktop driver pin");
        println!("cargo:rustc-env={to}={value}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/platform.m");
        cc::Build::new()
            .file("src/platform.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("cala_platform");
        println!("cargo:rerun-if-changed=examples/scene.m");
        cc::Build::new()
            .file("examples/scene.m")
            .flag("-fobjc-arc")
            .flag("-fblocks")
            .compile("cala_scene_capture");
        for lib in [
            "AppKit",
            "UniformTypeIdentifiers",
            "QuartzCore",
            "WebKit",
            "PDFKit",
            "AVFoundation",
            "Carbon",
            "Accelerate",
        ] {
            println!("cargo:rustc-link-lib=framework={lib}");
        }
    }
}

#[cfg(target_os = "linux")]
fn linux_views() {
    println!("cargo:rerun-if-changed=src/platform_linux.c");
    let mut cc = cc::Build::new();
    let mut libs = vec!["webkit2gtk-4.1", "poppler-glib", "json-glib-1.0", "x11"];
    let mut headers = pkg_config::Config::new();
    headers.cargo_metadata(false);
    for &lib in &libs {
        let Ok(info) = headers.probe(lib) else {
            println!(
                "cargo:warning=Missing {lib}. Install WebKitGTK 4.1, Poppler GLib, JSON-GLib and X11 development files to enable embedded previews."
            );
            return;
        };
        cc.includes(info.include_paths);
    }
    if let Ok(info) = headers.probe("xcomposite") {
        libs.push("xcomposite");
        cc.includes(info.include_paths)
            .define("CALA_XCOMPOSITE", None);
    }
    cc.file("src/platform_linux.c")
        .flag("-std=gnu11")
        .flag_if_supported("-Wno-unused-parameter")
        .compile("cala_platform");
    // Test binaries link the C archive directly. With --as-needed, emit
    // pkg-config's shared libraries only after the archive that uses them.
    for lib in libs {
        pkg_config::probe_library(lib).expect("library found during header check");
    }
    // WebKitGTK's pkg-config adds --export-dynamic. Our callbacks are passed
    // by pointer; there are no plugins resolving Rust symbols from this binary.
    // Keep static libraries private so the linker can discard unused sections.
    println!("cargo:rustc-link-arg-bin=cala-desktop=-Wl,--exclude-libs,ALL");
    println!("cargo:rustc-cfg=cala_gtk");
}
