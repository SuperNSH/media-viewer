use std::{future::ready, thread};

use windows::{
    Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::{ErrorKind, ViewerError},
    options::ShowParams,
    viewer::{ViewerResult, ViewerStatus},
};

pub(crate) struct NativeBackend;

const SE_ERR_FNF: isize = 2;
const SE_ERR_PNF: isize = 3;
const SE_ERR_NOASSOC: isize = 31;

struct Apartment(bool);

impl Apartment {
    fn enter() -> Self {
        // SAFETY: plain call with no pointers; S_OK and S_FALSE owe a matching CoUninitialize.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: paired with the CoInitializeEx that succeeded on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

fn outcome(code: isize) -> Result<(), ViewerError> {
    if code > 32 {
        return Ok(());
    }
    let kind = match code {
        SE_ERR_NOASSOC => ErrorKind::NoApp,
        SE_ERR_FNF | SE_ERR_PNF => ErrorKind::FileNotFound,
        _ => ErrorKind::Failed,
    };
    Err(ViewerError::new(kind).with_status(code as i64))
}

fn open(path: &str) -> Result<ViewerResult, ViewerError> {
    let _apartment = Apartment::enter();
    let file = HSTRING::from(path);
    // SAFETY: a plain call with no owner window, and NUL-terminated strings that outlive the call.
    let instance = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    outcome(instance.0 as isize).map(|()| ViewerResult {
        status: ViewerStatus::Opened,
    })
}

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(true)))
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        let Some(path) = params.files.get(params.index).cloned() else {
            return Err(ViewerError::new(ErrorKind::InvalidArgument));
        };
        thread::Builder::new()
            .name("nsh-media-viewer-open".to_owned())
            .spawn(move || done(open(&path)))
            .map(|_| ())
            .map_err(|_| ViewerError::new(ErrorKind::Failed))
    }
}

#[cfg(test)]
mod tests {
    use super::{ErrorKind, outcome};

    #[test]
    fn shell_codes_map_to_viewer_errors() {
        assert!(outcome(33).is_ok());
        assert_eq!(
            outcome(31).err().map(|error| error.kind()),
            Some(ErrorKind::NoApp)
        );
        assert_eq!(
            outcome(2).err().map(|error| error.kind()),
            Some(ErrorKind::FileNotFound)
        );
        assert_eq!(
            outcome(3).err().map(|error| error.kind()),
            Some(ErrorKind::FileNotFound)
        );
        assert_eq!(
            outcome(0).err().map(|error| error.kind()),
            Some(ErrorKind::Failed)
        );
    }
}
