//! Hooks to the platform that the core cannot reach by itself (on Android the shell in `android/`)
//! register them at startup, before `run`. On desktop the defaults apply.

use std::sync::OnceLock;

/// Who opens an address in the system browser, where the `open` crate does not reach (on Android the
/// shell, with an Intent). Returns `false` if it fails.
type UrlOpener = Box<dyn Fn(&str) -> bool + Send + Sync>;
static URL_OPENER: OnceLock<UrlOpener> = OnceLock::new();

/// Registers who opens an address in the system browser. The first call counts.
pub fn set_url_opener(open: impl Fn(&str) -> bool + Send + Sync + 'static) {
    let _ = URL_OPENER.set(Box::new(open));
}

/// Opens `url` in the browser: with the shell's hook if there is one, otherwise with the `open` crate.
pub fn open_url(url: &str) -> bool {
    match URL_OPENER.get() {
        Some(open) => open(url),
        None => launch(url.as_ref()),
    }
}

/// Opens a folder in the system file manager (`xdg-open`, Windows Explorer). On Android there is no
/// file manager to open from here: returns `false`, and the interface does not offer the button.
pub fn open_path(path: &std::path::Path) -> bool {
    #[cfg(target_os = "android")]
    {
        let _ = path;
        false
    }
    #[cfg(not(target_os = "android"))]
    launch(path.as_os_str())
}

/// Starts the system's opener for `target` and lets it go. On Linux without the variables the client gave itself
/// ([`crate::launch`]): a browser that inherited them would lose its graphics acceleration.
fn launch(target: &std::ffi::OsStr) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        use std::process::Stdio;

        let ours = crate::launch::added_variables();
        if !ours.is_empty() {
            return open::commands(target).into_iter().any(|mut command| {
                for name in &ours {
                    command.env_remove(name);
                }
                command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
                command.spawn().map(|mut child| std::thread::spawn(move || child.wait())).is_ok()
            });
        }
    }
    open::that_detached(target).is_ok()
}
