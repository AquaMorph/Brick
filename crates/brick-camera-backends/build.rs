//! Lets this crate's tests find the Canon EDSDK libraries when they run,
//! when Brick is built with them (R10, R11), as the program's build script
//! does for the program. `brick-edsdk`'s build script reports where it found
//! them as `DEP_EDSDK_DIR`. On Windows it puts the SDK's DLLs where tests
//! find them.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=DEP_EDSDK_DIR");
    let Some(sdk) = std::env::var_os("DEP_EDSDK_DIR") else {
        return;
    };
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        println!(
            "cargo::rustc-link-arg=-Wl,-rpath,{}",
            std::path::Path::new(&sdk).display()
        );
    }
}
