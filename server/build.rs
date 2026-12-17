use std::path::Path;
fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).parent().unwrap().to_path_buf();
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed={}", root.join("csrc/stream.c").display());
    // Headers come from the libav*-dev packages, or from scripts/ffmpeg-dev.sh.
    let local = root.join(".ffmpeg-dev");
    let mut c = cc::Build::new();
    c.file(root.join("csrc/stream.c")).opt_level(2);
    if local.exists() {
        c.include(local.join("include"));
        println!("cargo:rustc-link-search=native={}", local.join("lib").display());
    }
    c.compile("stream");
    for l in ["avformat", "avcodec", "swscale", "swresample", "avutil"] { println!("cargo:rustc-link-lib={l}"); }
}
