use std::path::Path;
use std::process::Command;

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Set explicit AppUserModelID on Windows so the taskbar uses our custom app icon.
pub fn init_platform() {
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        let app_id: Vec<u16> = "valnahrok.vals.youtube.downloader.1.0\0"
            .encode_utf16()
            .collect();
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr());
        }
    }
}

/// Apply CREATE_NO_WINDOW on Windows so subprocesses never flash a console window.
pub fn configure_background_command(cmd: &mut tokio::process::Command) {
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

/// Open a file with the OS default player/application.
pub fn open_file(path: &str) -> bool {
    let p = Path::new(path);
    if !p.exists() {
        return false;
    }
    open::that_detached(p).is_ok()
}

/// Reveal a file in Windows Explorer / macOS Finder / Linux file manager.
pub fn reveal_in_folder(path: &str) -> bool {
    let p = Path::new(path);
    if !p.exists() {
        return false;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let abs = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        // Strip extended-length \\?\ prefix and normalize separators for explorer.exe
        let abs_str = abs.to_string_lossy();
        let clean = abs_str
            .strip_prefix(r"\\?\")
            .unwrap_or(&abs_str)
            .replace('/', "\\");
        // Use raw_arg so Rust does NOT wrap "/select,..." in outer quotes
        // (which causes explorer.exe to ignore /select and open Documents instead).
        Command::new("explorer")
            .raw_arg(format!(r#"/select,"{clean}""#))
            .spawn()
            .is_ok()
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg("-R").arg(p).spawn().is_ok()
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(parent) = p.parent() {
            Command::new("xdg-open").arg(parent).spawn().is_ok()
        } else {
            false
        }
    }
}

/// Open an HTTP(S) URL in the default web browser.
pub fn open_url(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        let _ = open::that_detached(url);
    }
}

/// Open a native folder picker dialog (call on a background thread so UI never blocks).
pub fn pick_folder(title: &str, initial_dir: Option<&str>) -> Option<String> {
    let mut dialog = rfd::FileDialog::new().set_title(title);
    if let Some(dir) = initial_dir {
        let p = Path::new(dir);
        if p.exists() {
            dialog = dialog.set_directory(p);
        }
    }
    dialog
        .pick_folder()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Terminate a process tree cleanly (especially important on Windows when yt-dlp spawns ffmpeg).
pub async fn kill_process_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = tokio::process::Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        configure_background_command(&mut cmd);
        let _ = cmd.output().await;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = tokio::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .output()
            .await;
    }
}
