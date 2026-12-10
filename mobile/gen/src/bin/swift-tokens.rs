//! Writes the Swift design tokens of the iOS app. Usage: `swift-tokens [OUT]`; without `OUT`, the file in
//! the iOS app (`psytify_mobile_gen::swift::IDENTITY_SWIFT`, from the repository root), and the launch screen's
//! colour next to it.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let out = std::env::args_os().nth(1).map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(psytify_mobile_gen::swift::IDENTITY_SWIFT)
    });
    if let Some(dir) = out.parent()
        && let Err(err) = std::fs::create_dir_all(dir)
    {
        eprintln!("swift-tokens: {}: {err}", dir.display());
        return ExitCode::FAILURE;
    }
    if let Err(err) = std::fs::write(&out, psytify_mobile_gen::swift::swift_identity()) {
        eprintln!("swift-tokens: {}: {err}", out.display());
        return ExitCode::FAILURE;
    }
    if std::env::args_os().nth(1).is_some() {
        return ExitCode::SUCCESS;
    }
    let launch = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(psytify_mobile_gen::swift::LAUNCH_BACKGROUND);
    if let Some(dir) = launch.parent()
        && let Err(err) = std::fs::create_dir_all(dir)
    {
        eprintln!("swift-tokens: {}: {err}", dir.display());
        return ExitCode::FAILURE;
    }
    if let Err(err) = std::fs::write(&launch, psytify_mobile_gen::swift::launch_background_colorset()) {
        eprintln!("swift-tokens: {}: {err}", launch.display());
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
