use std::path::Path;
fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).parent().unwrap().to_path_buf();
    println!("cargo:rerun-if-changed=web/dist");
    let code = ["csrc/stream.c", "csrc/video.c"].map(|f| root.join(f));
    for f in &code { println!("cargo:rerun-if-changed={}", f.display()); }
    // Headers come from the libav*-dev packages, or from scripts/ffmpeg-dev.sh.
    let local = root.join(".ffmpeg-dev");
    let mut c = cc::Build::new();
    c.files(&code).opt_level(2);
    println!("cargo:rerun-if-env-changed=ALCOVA_FFMPEG");
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap();
    // Only to see whether the Rust code fits another system, which needs no ffmpeg for it: see scripts/check.sh.
    if std::env::var("ALCOVA_FFMPEG").is_ok_and(|v| v == "none") { return; }
    // For releases: ffmpeg from scripts/ffmpeg.sh becomes part of the program, so it needs nothing installed.
    if let Ok(at) = std::env::var("ALCOVA_FFMPEG") {
        c.include(format!("{at}/include")).compile("stream");
        println!("cargo:rustc-link-search=native={at}/lib");
        for l in ["avformat", "avcodec", "swscale", "swresample", "avutil", "x264", "dav1d", "z"] { println!("cargo:rustc-link-lib=static={l}"); }
        if target == "windows" { for l in ["bcrypt", "user32"] { println!("cargo:rustc-link-lib={l}"); } }
        return;
    }
    if local.exists() {
        c.include(local.join("include"));
        println!("cargo:rustc-link-search=native={}", local.join("lib").display());
    }
    c.compile("stream");
    for l in ["avformat", "avcodec", "swscale", "swresample", "avutil"] { println!("cargo:rustc-link-lib={l}"); }
}
