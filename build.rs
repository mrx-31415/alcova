use std::path::Path;
fn main() {
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=csrc");
    println!("cargo:rerun-if-changed=.ffmpeg-dev");
    // Headers come from the libav*-dev packages, or from scripts/ffmpeg-dev.sh.
    let local = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join(".ffmpeg-dev");
    let mut c = cc::Build::new();
    c.file("csrc/video.c").file("csrc/stream.c").opt_level(2);
    if local.exists() {
        c.include(local.join("include"));
        println!("cargo:rustc-link-search=native={}", local.join("lib").display());
    }
    c.compile("video");
    for l in ["avformat", "avcodec", "swscale", "swresample", "avutil"] { println!("cargo:rustc-link-lib={l}"); }
}
