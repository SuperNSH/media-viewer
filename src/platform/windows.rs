use std::{ffi::OsStr, os::windows::ffi::OsStrExt as _, path::Path, time::Duration};

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_PATH_NOT_FOUND},
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{
            Shell::{
                ASSOC_FILTER_RECOMMENDED, ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_APPID,
                ASSOCSTR_COMMAND, ASSOCSTR_DELEGATEEXECUTE, ASSOCSTR_DROPTARGET, AssocQueryStringW,
                SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHAssocEnumHandlers, SHELLEXECUTEINFOW,
                ShellExecuteExW,
            },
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
    let bits = code.0.cast_unsigned();
    if bits & 0xffff_0000 == 0x8007_0000 {
        bits & 0xffff
    } else {
        bits
    }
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
        .strip_prefix(&(*br"\\?\").map(u16::from))
        .filter(|rest| rest.len() < 260 && rest.get(1) == Some(&u16::from(b':')));
    plain.unwrap_or(&wide).iter().copied().chain([0]).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Launch {
    DefaultApp,
    Picker,
    NoApp,
}

impl Launch {
    fn of(extension: &OsStr) -> Self {
        let association: Vec<u16> = [u16::from(b'.')]
            .into_iter()
            .chain(extension.encode_wide())
            .chain([0])
            .collect();
        let association = PCWSTR(association.as_ptr());
        if has_default_app(association) {
            Self::DefaultApp
        } else if has_recommended_app(association) {
            Self::Picker
        } else {
            Self::NoApp
        }
    }

    // why: on Windows 11 "open" failed with 0x80004021 for a type that lists apps and has no choice; "openas" is the picker.
    fn verb(self) -> Result<PCWSTR, ViewerError> {
        match self {
            Self::DefaultApp => Ok(w!("open")),
            Self::Picker => Ok(w!("openas")),
            Self::NoApp => Err(shell_error(ERROR_NO_ASSOCIATION.0)),
        }
    }
}

fn has_default_app(association: PCWSTR) -> bool {
    [
        ASSOCSTR_COMMAND,
        ASSOCSTR_DELEGATEEXECUTE,
        ASSOCSTR_DROPTARGET,
        ASSOCSTR_APPID,
    ]
    .into_iter()
    .any(|handler| {
        let mut length = 0;
        // SAFETY: both strings are NUL-terminated and outlive the call, and with no output buffer only the length is written.
        unsafe {
            AssocQueryStringW(
                ASSOCF_INIT_IGNOREUNKNOWN,
                handler,
                association,
                w!("open"),
                None,
                &mut length,
            )
        }
        .is_ok()
    })
}

fn has_recommended_app(association: PCWSTR) -> bool {
    // SAFETY: the NUL-terminated extension outlives the call.
    let Ok(handlers) = (unsafe { SHAssocEnumHandlers(association, ASSOC_FILTER_RECOMMENDED) })
    else {
        return false;
    };
    let mut first = [None];
    let mut fetched = 0;
    // SAFETY: the array has room for the one handler asked for, and `fetched` outlives the call.
    unsafe { handlers.Next(&mut first, Some(&mut fetched)) }.is_ok() && fetched == 1
}

fn open(path: &str) -> Result<ViewerResult, ViewerError> {
    let _apartment = Apartment::enter();
    let target = Path::new(path);
    let verb = match target.extension() {
        Some(extension) if target.is_file() => Launch::of(extension).verb()?,
        _ => w!("open"),
    };
    let file = shell_path(path);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // why: the thread ends after this call, so the shell must finish its DDE and COM work before returning.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb,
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
    use std::{
        ffi::OsStr,
        path::Path,
        process::Command,
        sync::mpsc,
        time::{Duration, Instant},
    };

    use windows::core::HRESULT;

    use super::{
        Backend as _, ErrorKind, Launch, NativeBackend, ShowParams, ViewerError, ViewerResult,
        ViewerStatus, shell_error, shell_path, win32_code,
    };

    const PATIENCE: Duration = Duration::from_secs(40);

    fn reg(args: &[&str]) {
        let status = Command::new("reg").args(args).status().unwrap();
        assert!(status.success() || args[0] == "delete", "reg {args:?}");
    }

    fn start(file: &Path) -> Result<ViewerResult, ViewerError> {
        let (send, receive) = mpsc::channel();
        let params = ShowParams {
            files: vec![file.to_str().unwrap().replace('\\', "/")],
            index: 0,
        };
        NativeBackend
            .start_show(
                &params,
                Box::new(move |answer| {
                    let _ = send.send(answer);
                }),
            )
            .unwrap();
        receive.recv_timeout(PATIENCE).expect("the shell answers")
    }

    fn handled_by(marker: &Path) -> String {
        let asked = Instant::now();
        let mut given = String::new();
        while given.trim().is_empty() && asked.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(100));
            given = std::fs::read_to_string(marker).unwrap_or_default();
        }
        let _ = std::fs::remove_file(marker);
        given.trim().to_owned()
    }

    #[test]
    fn the_shell_opens_a_file_with_its_handler_and_reports_a_missing_one() {
        let id = std::process::id();
        let progid = format!("NshMediaViewerTest{id}");
        let program = format!(r"HKCU\Software\Classes\{progid}");
        let extension = format!(r"HKCU\Software\Classes\.nshmv{id}");
        let dir = std::env::temp_dir().join(format!("nsh media viewer {id}"));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("opened.txt");
        let handler = dir.join("handler.cmd");
        std::fs::write(&handler, format!("@echo %~1> \"{}\"\r\n", marker.display())).unwrap();
        let command = format!("\"{}\" \"%1\"", handler.display());
        reg(&[
            "add",
            &format!(r"{program}\shell\open\command"),
            "/ve",
            "/d",
            &command,
            "/f",
        ]);
        reg(&["add", &extension, "/ve", "/d", &progid, "/f"]);

        let handled = dir.join(format!("notes file.nshmv{id}"));
        std::fs::write(&handled, "text").unwrap();
        let answer = start(&handled);
        let given = handled_by(&marker);

        let unhandled = dir.join(format!("notes file.nshmvnone{id}"));
        std::fs::write(&unhandled, "text").unwrap();
        let refused = start(&unhandled);

        let second = format!("{progid}Second");
        let other_program = format!(r"HKCU\Software\Classes\{second}");
        reg(&[
            "add",
            &format!(r"{other_program}\shell\open\command"),
            "/ve",
            "/d",
            &command,
            "/f",
        ]);
        let list = |key: &str, progid: &str| {
            reg(&[
                "add",
                &format!(r"{key}\OpenWithProgids"),
                "/v",
                progid,
                "/f",
            ]);
        };

        let listed = format!(r"HKCU\Software\Classes\.nshmvlisted{id}");
        list(&listed, &progid);
        let only_listed = dir.join(format!("notes file.nshmvlisted{id}"));
        std::fs::write(&only_listed, "text").unwrap();
        let listed_answer = start(&only_listed);
        let listed_given = handled_by(&marker);

        let undecided = format!(r"HKCU\Software\Classes\.nshmvtwo{id}");
        list(&undecided, &progid);
        list(&undecided, &second);
        let offered = Launch::of(OsStr::new(&format!("nshmvtwo{id}")));

        let leftover = format!(r"HKCU\Software\Classes\.nshmvgone{id}");
        reg(&[
            "add",
            &leftover,
            "/ve",
            "/d",
            &format!("NshMediaViewerGone{id}"),
            "/f",
        ]);
        let orphaned = dir.join(format!("notes file.nshmvgone{id}"));
        std::fs::write(&orphaned, "text").unwrap();
        let abandoned = start(&orphaned);

        reg(&["delete", &undecided, "/f"]);
        reg(&["delete", &listed, "/f"]);
        reg(&["delete", &other_program, "/f"]);
        reg(&["delete", &leftover, "/f"]);
        reg(&["delete", &extension, "/f"]);
        reg(&["delete", &program, "/f"]);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(answer.map(|result| result.status), Ok(ViewerStatus::Opened));
        assert!(!given.contains('/'), "the handler got {given}");
        assert!(
            given.ends_with(&format!(r"\notes file.nshmv{id}")),
            "the handler got {given}"
        );
        let no_app = Err(ViewerError::new(ErrorKind::NoApp).with_status(1155));
        assert_eq!(refused, no_app);
        assert_eq!(abandoned, no_app);
        assert_eq!(
            listed_answer.map(|result| result.status),
            Ok(ViewerStatus::Opened)
        );
        assert!(
            listed_given.ends_with(&format!(r"\notes file.nshmvlisted{id}")),
            "the only listed app got {listed_given}"
        );
        assert_eq!(offered, Launch::Picker);
    }

    #[test]
    fn a_type_windows_registers_itself_opens_in_its_default_app() {
        assert_eq!(Launch::of(OsStr::new("txt")), Launch::DefaultApp);
        assert_eq!(
            Launch::of(OsStr::new("nshmv-never-registered")),
            Launch::NoApp
        );
    }

    fn verb_of(launch: Launch) -> Result<String, ViewerError> {
        // SAFETY: every verb is a NUL-terminated literal.
        launch
            .verb()
            .map(|verb| unsafe { verb.to_string() }.unwrap())
    }

    #[test]
    fn a_default_app_is_opened() {
        assert_eq!(verb_of(Launch::DefaultApp).as_deref(), Ok("open"));
    }

    #[test]
    fn apps_without_a_default_get_the_picker() {
        assert_eq!(verb_of(Launch::Picker).as_deref(), Ok("openas"));
    }

    #[test]
    fn a_type_nothing_handles_is_no_app() {
        assert_eq!(
            verb_of(Launch::NoApp),
            Err(ViewerError::new(ErrorKind::NoApp).with_status(1155))
        );
    }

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
        let activation = win32_code(HRESULT(0x8000_4021_u32.cast_signed()));
        assert_eq!(shell_error(activation).status(), Some(0x8000_4021));
    }

    #[test]
    fn the_shell_gets_backslashes_and_no_long_path_prefix() {
        assert_eq!(shell_path("C:/a b/c.md"), wide(r"C:\a b\c.md"));
        assert_eq!(shell_path(r"\\?\C:\a\c.md"), wide(r"C:\a\c.md"));
        assert_eq!(shell_path(r"\\?\UNC\host\c.md"), wide(r"\\?\UNC\host\c.md"));
    }
}
