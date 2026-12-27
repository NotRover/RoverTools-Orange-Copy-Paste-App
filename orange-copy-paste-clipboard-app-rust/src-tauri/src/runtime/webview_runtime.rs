//! Makes sure the Microsoft Edge WebView2 Runtime is on this PC before any window
//! is built. Windows only.
//!
//! Every window is a WebView2 webview, so without the runtime the app cannot open
//! at all. Windows 11 ships it. Windows 10 usually has it from Edge updates, but
//! not always: LTSC and N editions, a removed runtime, a broken one. The installer
//! brings it in too, but skips that step when the registry says it is installed,
//! and an update never runs it. So `run()` checks here first.
//!
//! When it is missing the app offers to install it: download Microsoft's
//! bootstrapper, check that Microsoft signed it, run it, and check again. If the
//! user says no, or the install does not work (no internet, say), it offers
//! Microsoft's download page instead.
//!
//! The installer runs the same check through [`ENSURE_FLAG`]
//! (`windows/installer-hooks.nsh`), so installing and launching ask the same
//! question and fall back to the same link.

use std::path::Path;
use std::time::Duration;
use crate::runtime::platform::{dialog, DialogIcon};

/// Microsoft's Evergreen bootstrapper: a small installer that downloads and
/// installs the current runtime. The same link tauri's NSIS installer uses.
const BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
/// Where a user gets the runtime by hand. Shown in full in both dialogs (here and
/// in the startup failure report), so it can be typed or copied if no browser opens.
pub const DOWNLOAD_PAGE: &str = "https://developer.microsoft.com/en-us/microsoft-edge/webview2/";
/// The bootstrapper is about 2 MB; anything far bigger is not it.
const MAX_BOOTSTRAPPER_BYTES: usize = 20 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// The organization (O=) on the certificate that signs the bootstrapper.
const SIGNER: &str = "Microsoft Corporation";

/// The launch argument that runs only [`ensure`] and exits: 0 when the runtime
/// is there, 1 when it is still missing.
pub const ENSURE_FLAG: &str = "--ensure-webview2";

/// `true` when the runtime is available, after offering to install it if it was
/// not. `false` means it is still missing and the user has been told where to
/// get it.
pub fn ensure(identifier: &str) -> bool {
    if installed_version().is_some() {
        return true;
    }
    // The log has no file until `setup`, which never comes if this fails, so
    // open it here. `setup` opens it again; that is harmless.
    if let Some(dir) = dirs::data_dir() {
        crate::logging::attach_file(&dir.join(identifier));
    }
    log::warn!(target: "app", "webview2: runtime not found");

    let install = dialog(
        DialogIcon::Warning,
        "Orange Copy Paste needs the Microsoft Edge WebView2 Runtime",
        &format!(
            "It is missing on this PC. Install it now? The app downloads the installer \
             from Microsoft and runs it. This needs an internet connection and can take \
             a few minutes.\n\n\
             To install it yourself instead, get it from:\n{}",
            link(DOWNLOAD_PAGE)
        ),
        true,
    );

    let failure = if install {
        match install_runtime() {
            Ok(version) => {
                log::info!(target: "app", "webview2: installed {version}");
                return true;
            }
            Err(e) => {
                crate::health::note("webview2: install failed", &e);
                Some(e)
            }
        }
    } else {
        log::info!(target: "app", "webview2: install declined");
        None
    };

    let mut body = String::new();
    if let Some(e) = failure {
        body.push_str(&format!("The install did not work: {e}\n\n"));
    }
    body.push_str(&format!(
        "Get it from Microsoft's download page, install the Evergreen Bootstrapper, then \
         open Orange Copy Paste again:\n{}\n\n\
         Open the page now?",
        link(DOWNLOAD_PAGE)
    ));
    let open_page = dialog(
        DialogIcon::Error,
        "Orange Copy Paste cannot open without the Microsoft Edge WebView2 Runtime",
        &body,
        true,
    );
    if open_page {
        let _ = open::that(DOWNLOAD_PAGE);
    }
    false
}

/// A clickable link in a [`dialog`] that shows its own address.
pub fn link(url: &str) -> String {
    format!(r#"<a href="{url}">{url}</a>"#)
}

/// The installed runtime's version, or `None` when there is no usable one.
fn installed_version() -> Option<String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString;
    use windows_core::{PCWSTR, PWSTR};
    let mut out = PWSTR::null();
    let found =
        unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut out) }.is_ok();
    if out.is_null() {
        return None;
    }
    let version = unsafe { out.to_string() }.ok();
    unsafe { windows_sys::Win32::System::Com::CoTaskMemFree(out.0 as *const _) };
    version.filter(|v| found && !v.is_empty())
}

/// Download, check and run the bootstrapper; the runtime's version once it is
/// there. The error says which step failed, in words for the dialog.
fn install_runtime() -> Result<String, String> {
    let path = std::env::temp_dir().join(format!(
        "OrangeCopyPaste-WebView2Setup-{}.exe",
        std::process::id()
    ));
    let result = download(&path)
        .and_then(|()| signed_by_microsoft(&path))
        .and_then(|()| run_bootstrapper(&path));
    let _ = std::fs::remove_file(&path);
    result?;
    installed_version().ok_or_else(|| {
        "the installer finished, but the runtime is still not available.".to_string()
    })
}

fn download(path: &Path) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start the download: {e}"))?;
    let bytes = rt.block_on(async {
        let client = reqwest::Client::builder()
            .timeout(DOWNLOAD_TIMEOUT)
            .build()
            .map_err(|e| e.to_string())?;
        let mut resp = client
            .get(BOOTSTRAPPER_URL)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MAX_BOOTSTRAPPER_BYTES {
                return Err("the file was larger than expected".to_string());
            }
        }
        Ok::<_, String>(bytes)
    });
    let bytes = bytes.map_err(|e| format!("the download from Microsoft failed ({e})."))?;
    std::fs::write(path, bytes).map_err(|e| format!("the installer could not be saved ({e})."))
}

/// Check the file's Authenticode signature with Windows' own verifier, and that
/// the signing certificate belongs to Microsoft. Nothing runs otherwise.
fn signed_by_microsoft(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Security::WinTrust::{
        WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_FILE_INFO,
        WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
        WTD_UI_NONE,
    };

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        hFile: std::ptr::null_mut(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut data: WINTRUST_DATA = unsafe { std::mem::zeroed() };
    data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.Anonymous.pFile = &mut file;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;

    let status = unsafe {
        WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut data as *mut _ as *mut _)
    };
    let signer = if status == 0 {
        unsafe { signer_organization(data.hWVTStateData) }
    } else {
        None
    };
    // Releases the state the verify call kept for the signer lookup.
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut data as *mut _ as *mut _) };

    if status != 0 {
        return Err(format!(
            "the downloaded installer's signature is not valid (0x{:08X}).",
            status as u32
        ));
    }
    match signer {
        Some(s) if s == SIGNER => Ok(()),
        Some(s) => Err(format!("the downloaded installer is signed by {s}, not Microsoft.")),
        None => Err("the downloaded installer's signer could not be read.".to_string()),
    }
}

/// The O= of the first signer's certificate, from a verify call's kept state.
unsafe fn signer_organization(state: windows_sys::Win32::Foundation::HANDLE) -> Option<String> {
    use windows_sys::Win32::Security::Cryptography::{
        szOID_ORGANIZATION_NAME, CertGetNameStringW, CERT_NAME_ATTR_TYPE,
    };
    use windows_sys::Win32::Security::WinTrust::{
        WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain,
        WTHelperProvDataFromStateData,
    };

    let prov = WTHelperProvDataFromStateData(state);
    if prov.is_null() {
        return None;
    }
    let signer = WTHelperGetProvSignerFromChain(prov, 0, 0, 0);
    if signer.is_null() {
        return None;
    }
    let cert = WTHelperGetProvCertFromChain(signer, 0);
    if cert.is_null() || (*cert).pCert.is_null() {
        return None;
    }
    let mut buf = [0u16; 256];
    let len = CertGetNameStringW(
        (*cert).pCert,
        CERT_NAME_ATTR_TYPE,
        0,
        szOID_ORGANIZATION_NAME as *const _,
        buf.as_mut_ptr(),
        buf.len() as u32,
    ) as usize;
    // The count includes the terminating NUL; 1 means an empty name.
    (len > 1).then(|| String::from_utf16_lossy(&buf[..len - 1]))
}

/// Run the bootstrapper with its own progress window, and wait for it.
fn run_bootstrapper(path: &Path) -> Result<(), String> {
    let status = std::process::Command::new(path)
        .arg("/install")
        .status()
        .map_err(|e| format!("the installer could not be started ({e})."))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "the installer stopped with code 0x{:08X}.",
            status.code().unwrap_or(-1) as u32
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reaches Microsoft: run with `cargo test -- --ignored webview2`.
    #[test]
    #[ignore = "downloads from Microsoft"]
    fn webview2_bootstrapper_downloads_and_is_signed_by_microsoft() {
        crate::sync::tls::install_default_provider();
        let path = std::env::temp_dir().join("OrangeCopyPaste-WebView2Setup-test.exe");
        download(&path).unwrap();
        let checked = signed_by_microsoft(&path);
        let _ = std::fs::remove_file(&path);
        checked.unwrap();
    }

    /// An unsigned file never passes, whoever claims to have made it.
    #[test]
    fn webview2_unsigned_file_is_refused() {
        let path = std::env::temp_dir().join(format!("ocp-unsigned-{}.exe", std::process::id()));
        std::fs::write(&path, b"MZ not a real program").unwrap();
        let checked = signed_by_microsoft(&path);
        let _ = std::fs::remove_file(&path);
        assert!(checked.is_err());
    }
}
