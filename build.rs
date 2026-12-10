use std::env;
use std::error::Error;
#[cfg(feature = "regen-bindings")]
use std::path::Path;

use jiff::{Timestamp, tz::TimeZone};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=vendor/reframework/API.h");
    println!("cargo:rerun-if-env-changed=LIBCLANG_PATH");
    println!("cargo:rerun-if-env-changed=SOURCE_DATE_EPOCH");
    println!("cargo:rerun-if-env-changed=TZ");

    let build_time = env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .and_then(|secs| Timestamp::from_second(secs).ok())
        .unwrap_or_else(Timestamp::now)
        .to_zoned_datetime(TimeZone::system());
    println!(
        "cargo:rustc-env=RUSTIC_TRAINER_BUILD_DATE={}",
        build_time.strftime("%Y-%m-%d %H:%M %:z")
    );
    println!(
        "cargo:rustc-env=RUSTIC_TRAINER_BUILD_TIMESTAMP={}",
        build_time.timestamp().as_second()
    );

    #[cfg(feature = "regen-bindings")]
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64")
        && (env::var_os("CARGO_FEATURE_CORE").is_some()
            || env::var_os("CARGO_FEATURE_LOADER").is_some())
    {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let header = manifest.join("vendor/reframework/API.h");
        let rust_target =
            bindgen::RustTarget::stable(85, 0).map_err(|_| "unsupported Rust target")?;

        let generated = bindgen::Builder::default()
            .header(header.to_str().ok_or("API.h path is not UTF-8")?)
            .clang_args(["-x", "c", "--target=x86_64-pc-windows-msvc"])
            .allowlist_type("REFrameworkPlugin(InitializeParam|Version)")
            .allowlist_var(
                "REFRAMEWORK_(ERROR_NONE|RENDERER_D3D12|HOOK_CALL_ORIGINAL|HOOK_SKIP_ORIGINAL)",
            )
            // The SDK exposes this empty C struct only through a pointer.
            .blocklist_type("REFrameworkTDBProperty")
            .raw_line("pub enum REFrameworkTDBProperty {}")
            .rust_target(rust_target)
            .rust_edition(bindgen::RustEdition::Edition2024)
            .generate_comments(false)
            .generate()?
            .to_string();

        let dest = manifest.join("src/bindings_generated.rs");
        if std::fs::read_to_string(&dest).ok().as_deref() != Some(&generated) {
            std::fs::write(&dest, generated)?;
        }
    }

    Ok(())
}
