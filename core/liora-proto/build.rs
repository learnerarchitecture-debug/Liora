//! Build script: compiles `proto/liora.proto` with prost.
//!
//! prost-build requires a `protoc` binary; `protoc-bin-vendored` provides a
//! version-pinned prebuilt one so no system protobuf toolchain is needed
//! (doc 12 §2 hermetic-build rule). Output lands in OUT_DIR and is included
//! by `src/lib.rs`.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Edition 2024 makes env mutation `unsafe`. This build script runs
    // single-threaded before any compiled artifact exists, and PROTOC is only
    // read by prost-build within this same process, so the mutation is scoped
    // and side-effect free outside the build.
    let protoc = protoc_bin_vendored::protoc_bin_path()?;
    // SAFETY: see comment above; single-threaded build script, process-local env.
    unsafe { std::env::set_var("PROTOC", protoc) };
    prost_build::compile_protos(&["proto/liora.proto"], &["proto"])?;
    Ok(())
}
