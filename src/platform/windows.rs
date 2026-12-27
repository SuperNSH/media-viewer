use std::{os::windows::ffi::OsStrExt as _, path::Path, time::Duration};

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_PATH_NOT_FOUND},
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{
            Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HRESULT, PCWSTR, w},
};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    deadline::answer_within,
    error::{ErrorKind, ViewerError},
    options::ShowParams,
    viewer::{ViewerResult, ViewerStatus},
};

pub(crate) struct NativeBackend;

const OPEN_LIMIT: Duration = Duration::from_secs(30);

struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        // SAFETY: initializes COM on the calling thread, which only this function's call uses.
        let entered =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Self(entered.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful initialization on this same thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn win32_code(code: HRESULT) -> u32 {
    code.0.cast_unsigned() & 0xffff
}

fn shell_error(code: u32) -> ViewerError {
    let kind = if code == ERROR_FILE_NOT_FOUND.0 || code == ERROR_PATH_NOT_FOUND.0 {
        ErrorKind::FileNotFound
    } else if code == ERROR_NO_ASSOCIATION.0 {
        ErrorKind::NoApp
    } else {
        ErrorKind::Failed
    };
    ViewerError::new(kind).with_status(i64::from(code))
}

fn shell_path(path: &str) -> Vec<u16> {
    let wide: Vec<u16> = Path::new(path)
        .as_os_str()
        .encode_wide()
        .map(|unit| {
            if unit == u16::from(b'/') {
                u16::from(b'\\')
            } else {
                unit
            }
        })
        .collect();
    let plain = wide
        .strip_prefix(&[b'\\', b'\\', b'?', b'\\'].map(u16::from))
        .filter(|rest| rest.len() < 260 && rest.get(1) == Some(&u16::from(b':')));
    plain.unwrap_or(&wide).iter().copied().chain([0]).collect()
}

fn open(path: &str) -> Result<ViewerResult, ViewerError> {
    let _apartment = Apartment::enter();
    let file = shell_path(path);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // why: the thread ends after this call, so the shell must finish its DDE and COM work before returning.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the structure and the NUL-terminated strings it points to outlive the call.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|error| shell_error(win32_code(error.code())))?;
    Ok(ViewerResult {
        status: ViewerStatus::Opened,
    })
}

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(std::future::ready(Ok::<bool, ViewerError>(true)))
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        let Some(path) = params.files.get(params.index).cloned() else {
            return Err(ViewerError::new(ErrorKind::InvalidArgument));
        };
        answer_within(OPEN_LIMIT, done, move || open(&path))
    }
}

#[cfg(test)]
mod tests {
    use windows::core::HRESULT;

    use super::{ErrorKind, shell_error, shell_path, win32_code};

    fn wide(path: &str) -> Vec<u16> {
        path.encode_utf16().chain([0]).collect()
    }

    #[test]
    fn shell_codes_map_to_viewer_errors() {
        assert_eq!(shell_error(2).kind(), ErrorKind::FileNotFound);
        assert_eq!(shell_error(3).kind(), ErrorKind::FileNotFound);
        assert_eq!(shell_error(1155).kind(), ErrorKind::NoApp);
        let refused = shell_error(win32_code(HRESULT(0x8007_0005_u32.cast_signed())));
        assert_eq!(refused.kind(), ErrorKind::Failed);
        assert_eq!(refused.status(), Some(5));
    }

    #[test]
    fn the_shell_gets_backslashes_and_no_long_path_prefix() {
        assert_eq!(shell_path("C:/a b/c.md"), wide(r"C:\a b\c.md"));
        assert_eq!(shell_path(r"\\?\C:\a\c.md"), wide(r"C:\a\c.md"));
        assert_eq!(shell_path(r"\\?\UNC\host\c.md"), wide(r"\\?\UNC\host\c.md"));
    }
}
