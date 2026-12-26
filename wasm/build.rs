fn main() {
    // The default is 1 MB. Calls inside calls are lowered with recursion, see `MAX_CALL_NESTING`.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rustc-link-arg=-zstack-size=4194304");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
