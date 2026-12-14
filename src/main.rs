//! The `pdvim` command: opens the files named on the command line.

// On Windows, a program for the console gets a console window of its own
// when started from the desktop.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: pdvim [FILE]...\n       pdvim --version";

#[expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the version and usage asked for, and why no window could be made"
)]
fn main() -> ExitCode {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if paths
        .iter()
        .any(|path| matches!(path.to_str(), Some("--version" | "-V")))
    {
        println!("{}", pdvim::ABOUT);
        return ExitCode::SUCCESS;
    }
    if paths
        .iter()
        .any(|path| path.as_os_str().as_encoded_bytes().starts_with(b"-"))
    {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    #[cfg(target_os = "linux")]
    leave_absent_card_alone();
    match pdvim::run(paths) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pdvim: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Where Vulkan drivers are listed for the loader to find.
#[cfg(target_os = "linux")]
const DRIVER_LISTS: [&str; 2] = ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d"];

/// What says which Vulkan drivers to load: set, the choice is left alone.
#[cfg(target_os = "linux")]
const DRIVER_CHOICES: [&str; 4] = [
    "VK_LOADER_DRIVERS_DISABLE",
    "VK_LOADER_DRIVERS_SELECT",
    "VK_DRIVER_FILES",
    "VK_ICD_FILENAMES",
];

/// Starts pdvim over with Vulkan told to leave NVIDIA's driver unloaded,
/// on a machine that has the driver installed but is not running it: the
/// loader asks every installed driver for its cards before a window can
/// be made, and NVIDIA's takes a quarter of a second to say it has none.
/// The setting can only be given to a program as it starts. Nothing is
/// done where the kernel's modules cannot be seen, as in a sandbox, or
/// where the drivers to load have been chosen already; and if pdvim
/// cannot be started over, it goes on as it is.
#[cfg(target_os = "linux")]
fn leave_absent_card_alone() {
    use std::os::unix::process::CommandExt as _;
    use std::path::Path;

    let chosen = DRIVER_CHOICES
        .iter()
        .any(|name| std::env::var_os(name).is_some());
    let modules = Path::new("/sys/module");
    if chosen || !modules.is_dir() || modules.join("nvidia").exists() {
        return;
    }
    let installed = DRIVER_LISTS
        .iter()
        .filter_map(|list| std::fs::read_dir(list).ok())
        .flatten()
        .filter_map(Result::ok)
        .any(|driver| driver.file_name().to_string_lossy().contains("nvidia"));
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    if installed {
        // Comes back only if it could not be done.
        let _failed: std::io::Error = std::process::Command::new(program)
            .args(std::env::args_os().skip(1))
            .env("VK_LOADER_DRIVERS_DISABLE", "*nvidia*")
            .exec();
    }
}
