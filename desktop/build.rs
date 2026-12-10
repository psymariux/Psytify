//! Embeds the app icon (`psytify.rc`, the Kiku `.ico` as resource ID 1) in the Windows executable. GPUI
//! loads icon 1 of the module for the window and the taskbar; Explorer shows it for the file. Other targets: nothing.

fn main() {
    println!("cargo:rerun-if-changed=psytify.rc");
    println!("cargo:rerun-if-changed=../design/assets/icons/psytify.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Err(error) = embed_resource::compile("psytify.rc", embed_resource::NONE).manifest_optional()
    {
        println!("cargo:warning=psytify.rc: {error}");
        std::process::exit(1);
    }
}
