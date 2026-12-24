//! Process environment, set up before the GUI starts (Linux only: elsewhere there is no glibc nor the
//! Vulkan loader to adjust).
//!
//! glibc and the Vulkan loader read their variables only at startup, and `std::env::set_var` is
//! `unsafe` (the workspace forbids it): to change them the client re-launches itself once with `exec`, which
//! keeps the PID. Measured on Linux with lyrics open (RSS after 15 s of playback):
//!
//! | Ambiente | RSS |
//! |---|---|
//! | predefinito | 367–388 MB |
//! | `MALLOC_ARENA_MAX=2` | 295 MB |
//! | + no NVIDIA Vulkan nor OpenGL driver | 222 MB |
//!
//! Measured again after eight songs played one after the other (PSS): 280 MB; 274 MB without OpenGL; 148–179 MB
//! with `MALLOC_MMAP_THRESHOLD_` fixed too. Without it glibc raises the threshold as songs are freed, then keeps
//! their memory for itself. The price falls on a full-screen video clip, whose frames are asked for again thirty
//! times a second: 40% of a core instead of 27%. With huge pages for those blocks it is 31%, at the same memory.
//! jemalloc as the Rust allocator was tried and kept 235–257 MB.

/// Whoever finds it set has already been through here: this avoids re-launching forever.
const MARKER: &str = "PSYTIFY_ENV_READY";
/// The variables set here, comma-separated: the programs the client opens must not inherit them.
const ADDED: &str = "PSYTIFY_ENV_ADDED";

/// Blocks this large go back to the system as soon as they are freed (glibc's starting threshold, kept there).
const MMAP_THRESHOLD: (&str, &str) = ("MALLOC_MMAP_THRESHOLD_", "131072");
/// Those blocks ask the kernel for huge pages: far fewer page faults when one is taken and given back often.
const HUGE_PAGES: (&str, &str) = ("GLIBC_TUNABLES", "glibc.malloc.hugetlb=1");
/// An empty list of EGL drivers: GPUI then finds no OpenGL, which it would otherwise load beside Vulkan.
const NO_EGL: (&str, &str) = ("__EGL_VENDOR_LIBRARY_FILENAMES", "/dev/null");

/// If one of these is set, the user has chosen the GPU and backend themselves: nothing is touched.
const GPU_OPT_OUT: [&str; 10] = [
    "PSYTIFY_ALL_GPUS",
    "VK_LOADER_DRIVERS_SELECT",
    "VK_LOADER_DRIVERS_DISABLE",
    "VK_ICD_FILENAMES",
    "VK_DRIVER_FILES",
    "WGPU_BACKEND",
    "WGPU_ADAPTER_NAME",
    "WGPU_POWER_PREF",
    "__NV_PRIME_RENDER_OFFLOAD",
    "DRI_PRIME",
];

/// Vulkan drivers of integrated GPUs (RADV, ANV, AMDVLK): if there is one, iced already draws there
/// (it asks for the low-power GPU) and the NVIDIA driver loads for nothing.
const INTEGRATED_DRIVERS: [&str; 3] = ["radeon", "intel", "amd"];

/// The files that describe the installed Vulkan drivers.
const VULKAN_ICD_DIRS: [&str; 3] =
    ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d", "/usr/local/share/vulkan/icd.d"];

/// The variables to set, given the installed Vulkan drivers, the kernel drivers of the GPUs that are there and the
/// variables already present.
fn lean_env(
    manifests: &[String],
    gpus: &[String],
    is_set: impl Fn(&str) -> bool,
) -> Vec<(&'static str, &'static str)> {
    let mut changes = Vec::new();
    // One thread = one malloc arena: with 40 threads glibc opens 32 and keeps ~75 MB free but not returned.
    if !is_set("MALLOC_ARENA_MAX") {
        changes.push(("MALLOC_ARENA_MAX", "2"));
    }
    if !is_set(MMAP_THRESHOLD.0) {
        changes.push(MMAP_THRESHOLD);
    }
    if !is_set(HUGE_PAGES.0) {
        changes.push(HUGE_PAGES);
    }
    if leaves_nvidia_driver_unloaded(manifests, &is_set) {
        // Vulkan only: wgpu's OpenGL would load the NVIDIA and Mesa EGL libraries anyway.
        changes.push(("VK_LOADER_DRIVERS_DISABLE", "*nvidia*"));
        changes.push(("WGPU_BACKEND", "vulkan"));
        // GPUI ignores `WGPU_BACKEND` and starts OpenGL too. Only with a GPU that Vulkan really reaches: a driver
        // file alone does not mean the hardware is there, and then OpenGL is what draws the window.
        let chosen = is_set(NO_EGL.0) || is_set("__EGL_VENDOR_LIBRARY_DIRS");
        if !chosen && vulkan_reaches_a_gpu(manifests, gpus) {
            changes.push(NO_EGL);
        }
    }
    changes
}

/// An integrated (or AMD) GPU is present and its Vulkan driver is installed.
fn vulkan_reaches_a_gpu(manifests: &[String], gpus: &[String]) -> bool {
    let has = |vendor: &str| manifests.iter().any(|manifest| manifest.contains(vendor));
    gpus.iter().any(|gpu| match gpu.as_str() {
        "amdgpu" => has("radeon") || has("amd"),
        "i915" | "xe" => has("intel"),
        _ => false,
    })
}

/// There is an NVIDIA driver and one of an integrated GPU, and the user has not chosen the GPU by hand.
fn leaves_nvidia_driver_unloaded(manifests: &[String], is_set: &impl Fn(&str) -> bool) -> bool {
    if GPU_OPT_OUT.iter().any(|name| is_set(name)) {
        return false;
    }
    let has = |vendor: &str| manifests.iter().any(|manifest| manifest.contains(vendor));
    has("nvidia") && INTEGRATED_DRIVERS.iter().any(|vendor| has(vendor))
}

/// The names (in lowercase) of the installed Vulkan driver files.
fn installed_vulkan_drivers() -> Vec<String> {
    VULKAN_ICD_DIRS
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_lowercase())
        .collect()
}

/// The kernel drivers of the GPUs in the machine (`/sys/class/drm/card*`).
fn present_gpu_drivers() -> Vec<String> {
    std::fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|card| std::fs::read_link(card.path().join("device/driver")).ok())
        .filter_map(|driver| Some(driver.file_name()?.to_string_lossy().into_owned()))
        .collect()
}

/// The names of the variables this module added to the environment, the markers included: empty if none.
pub(crate) fn added_variables() -> Vec<String> {
    variables_in(&std::env::var(ADDED).unwrap_or_default())
}

fn variables_in(added: &str) -> Vec<String> {
    let mut names: Vec<String> =
        added.split(',').filter(|name| !name.is_empty()).map(str::to_owned).collect();
    if !names.is_empty() {
        names.extend([MARKER.to_owned(), ADDED.to_owned()]);
    }
    names
}

/// Re-launches the client with the lighter environment, if needed. It must be called first in `main`.
pub fn relaunch_with_lean_env() {
    use std::os::unix::process::CommandExt;

    if std::env::var_os(MARKER).is_some() {
        return;
    }
    let changes = lean_env(&installed_vulkan_drivers(), &present_gpu_drivers(), |name| {
        std::env::var_os(name).is_some()
    });
    if changes.is_empty() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    // Kept across an update's restart, which removes the marker but inherits the variables.
    let mut added = std::env::var(ADDED).unwrap_or_default();
    for (name, _) in &changes {
        added.push_str(name);
        added.push(',');
    }
    // `exec` returns only if it fails: in that case the client starts anyway, with the previous environment.
    let _failed = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .env(MARKER, "1")
        .env(ADDED, added)
        .envs(changes)
        .exec();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drivers(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn nothing_set(_: &str) -> bool {
        false
    }

    /// The changes on a machine with an AMD integrated GPU.
    fn on_amd(manifests: &[String], is_set: impl Fn(&str) -> bool) -> Vec<(&'static str, &'static str)> {
        lean_env(manifests, &drivers(&["amdgpu"]), is_set)
    }

    #[test]
    fn the_malloc_arenas_are_capped_unless_the_user_chose() {
        assert!(on_amd(&[], nothing_set).contains(&("MALLOC_ARENA_MAX", "2")));
        let chosen = on_amd(&[], |name| name == "MALLOC_ARENA_MAX");
        assert!(!chosen.iter().any(|(name, _)| *name == "MALLOC_ARENA_MAX"));
    }

    #[test]
    fn freed_songs_go_back_to_the_system() {
        assert!(on_amd(&[], nothing_set).contains(&MMAP_THRESHOLD));
        assert!(!on_amd(&[], |name| name == MMAP_THRESHOLD.0).contains(&MMAP_THRESHOLD));
    }

    #[test]
    fn huge_pages_are_asked_for_unless_the_user_tuned_glibc() {
        assert!(on_amd(&[], nothing_set).contains(&HUGE_PAGES));
        assert!(!on_amd(&[], |name| name == HUGE_PAGES.0).contains(&HUGE_PAGES));
    }

    #[test]
    fn the_nvidia_driver_is_skipped_when_an_integrated_one_is_there() {
        let changes = on_amd(&drivers(&["nvidia_icd.json", "radeon_icd.json"]), nothing_set);
        assert!(changes.contains(&("VK_LOADER_DRIVERS_DISABLE", "*nvidia*")));
        assert!(changes.contains(&("WGPU_BACKEND", "vulkan")));
    }

    #[test]
    fn opengl_stays_unless_vulkan_reaches_a_gpu_that_is_there() {
        let manifests = drivers(&["nvidia_icd.json", "radeon_icd.json"]);
        let with = |gpus: &[&str]| lean_env(&manifests, &drivers(gpus), nothing_set).contains(&NO_EGL);
        assert!(with(&["nvidia", "amdgpu"]));
        // The radeon driver file is installed but only an NVIDIA card is there: OpenGL draws the window.
        assert!(!with(&["nvidia"]));
        assert!(!with(&["i915"]));
        assert!(!with(&[]));
    }

    #[test]
    fn an_nvidia_only_machine_keeps_its_driver() {
        let changes = on_amd(&drivers(&["nvidia_icd.json", "lvp_icd.json"]), nothing_set);
        assert!(!changes.iter().any(|(name, _)| *name == "VK_LOADER_DRIVERS_DISABLE"));
    }

    #[test]
    fn a_machine_without_nvidia_is_left_alone() {
        let changes = on_amd(&drivers(&["intel_icd.json"]), nothing_set);
        assert!(!changes.iter().any(|(name, _)| *name == "WGPU_BACKEND"));
    }

    #[test]
    fn the_gpu_is_not_touched_when_the_user_picked_one() {
        let manifests = drivers(&["nvidia_icd.json", "radeon_icd.json"]);
        for opt_out in ["DRI_PRIME", "__NV_PRIME_RENDER_OFFLOAD", "WGPU_BACKEND", "PSYTIFY_ALL_GPUS"] {
            let changes = on_amd(&manifests, |name| name == opt_out);
            assert!(!changes.iter().any(|(name, _)| *name == "VK_LOADER_DRIVERS_DISABLE"), "{opt_out}");
            assert!(!changes.contains(&NO_EGL), "{opt_out}");
        }
    }

    #[test]
    fn only_what_was_added_is_taken_from_the_programs_opened() {
        assert!(variables_in("").is_empty());
        assert_eq!(variables_in("MALLOC_ARENA_MAX,"), ["MALLOC_ARENA_MAX", MARKER, ADDED]);
    }
}
