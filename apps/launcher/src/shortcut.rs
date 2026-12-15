//! A shortcut on the desktop that starts the game straight away (`Whiskey.exe --play`): the
//! launcher's checks and settings, without its window.

use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
use windows::core::{HSTRING, Interface};

/// The argument that starts the game without the window.
pub const PLAY: &str = "--play";

/// The user's desktop, wherever Windows keeps it.
fn desktop() -> Result<PathBuf, String> {
    // SAFETY: the path Windows returns is read, then freed as it asks.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).map_err(|e| format!("the desktop was not found: {e}"))?;
        let found = PathBuf::from(path.to_string().map_err(|e| format!("the desktop's path could not be read: {e}"))?);
        CoTaskMemFree(Some(path.0.cast()));
        Ok(found)
    }
}

/// Makes `Whiskey - Play.lnk` on the desktop for the launcher at `exe`: the shortcut's path.
pub fn make(exe: &Path, name: &str, description: &str) -> Result<PathBuf, String> {
    let to = desktop()?.join(format!("{name}.lnk"));
    let failed = |e: windows::core::Error| format!("the shortcut could not be made: {e}");
    // SAFETY: COM on this thread (a second initialisation is answered and harmless); the link's
    // strings outlive the calls.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
        link.SetPath(&HSTRING::from(exe.as_os_str())).map_err(failed)?;
        link.SetArguments(&HSTRING::from(PLAY)).map_err(failed)?;
        if let Some(dir) = exe.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str())).map_err(failed)?;
        }
        link.SetDescription(&HSTRING::from(description)).map_err(failed)?;
        link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0).map_err(failed)?;
        let file: IPersistFile = link.cast().map_err(failed)?;
        file.Save(&HSTRING::from(to.as_os_str()), true).map_err(failed)?;
    }
    Ok(to)
}
