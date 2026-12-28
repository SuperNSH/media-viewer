use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

use tokio::sync::oneshot;

use crate::{
    backend::{Backend, ShowDone},
    error::{ErrorKind, ViewerError},
    options::{MAX_FILES, ShowDataParams, ShowParams},
};

pub(crate) const ALLOWED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", "mp4",
    "m4v", "mov", "webm", "mkv", "avi", "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "pdf",
    "txt", "md", "csv", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx",
];

type Answer = Result<ViewerResult, ViewerError>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewerStatus {
    Closed,
    Opened,
}

impl ViewerStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewerStatus::Closed => "closed",
            ViewerStatus::Opened => "opened",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ViewerResult {
    pub status: ViewerStatus,
}

#[derive(Default)]
struct Gate {
    busy: bool,
    next_id: u64,
    waiting: Option<(u64, oneshot::Sender<Answer>)>,
}

struct Inner {
    backend: Arc<dyn Backend>,
    gate: Mutex<Gate>,
}

impl Inner {
    fn gate(&self) -> MutexGuard<'_, Gate> {
        self.gate.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Clone)]
pub struct MediaViewer {
    inner: Arc<Inner>,
}

impl MediaViewer {
    pub fn new() -> Self {
        static PLATFORM: OnceLock<MediaViewer> = OnceLock::new();
        PLATFORM
            .get_or_init(|| Self::from_arc(crate::platform::default_backend()))
            .clone()
    }

    pub fn with_backend(backend: Arc<dyn Backend>) -> Self {
        Self::from_arc(backend)
    }

    fn from_arc(backend: Arc<dyn Backend>) -> Self {
        Self {
            inner: Arc::new(Inner {
                backend,
                gate: Mutex::new(Gate::default()),
            }),
        }
    }

    pub async fn is_available(&self) -> Result<bool, ViewerError> {
        self.inner.backend.is_available().await
    }

    pub async fn show(&self, params: ShowParams) -> Result<ViewerResult, ViewerError> {
        validate(&params)?;
        self.hold(|backend, done| backend.start_show(&params, done))
            .await
    }

    pub async fn show_data(&self, params: ShowDataParams) -> Result<ViewerResult, ViewerError> {
        validate_data(&params)?;
        self.hold(|backend, done| {
            let Some(root) = backend.staging_root()? else {
                return backend.start_show_data(&params, done);
            };
            stage_and_show(Arc::clone(backend), root, params, done)
        })
        .await
    }

    async fn hold(
        &self,
        start: impl FnOnce(&Arc<dyn Backend>, ShowDone) -> Result<(), ViewerError>,
    ) -> Result<ViewerResult, ViewerError> {
        let (sender, receiver) = oneshot::channel();
        let generation = {
            let mut gate = self.inner.gate();
            if gate.busy {
                return Err(ViewerError::new(ErrorKind::InProgress));
            }
            gate.busy = true;
            let generation = gate.next_id;
            gate.next_id += 1;
            gate.waiting = Some((generation, sender));
            generation
        };
        let inner = Arc::clone(&self.inner);
        let reply = Reply {
            inner,
            generation,
            spent: false,
        };
        let done: ShowDone = Box::new(move |answer| reply.send(answer));
        if let Err(error) = start(&self.inner.backend, done) {
            drop(release(&self.inner, generation));
            return Err(error);
        }
        let mut owner = Owner {
            inner: Arc::clone(&self.inner),
            generation,
            armed: true,
        };
        let answer = receiver.await;
        owner.armed = false;
        answer.unwrap_or_else(|_| Err(ViewerError::new(ErrorKind::Failed)))
    }
}

impl Default for MediaViewer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_arch = "wasm32"))]
use crate::staging::show_data as stage_and_show;

#[cfg(target_arch = "wasm32")]
fn stage_and_show(
    _backend: Arc<dyn Backend>,
    _root: std::path::PathBuf,
    _params: ShowDataParams,
    _done: ShowDone,
) -> Result<(), ViewerError> {
    Err(ViewerError::new(ErrorKind::NotAvailable))
}

pub(crate) fn is_absolute(file: &str) -> bool {
    let path = Path::new(file);
    if cfg!(target_arch = "wasm32") {
        path.has_root()
    } else {
        path.is_absolute()
    }
}

pub(crate) fn check_request(
    params: &ShowParams,
    accepts: impl Fn(&str) -> bool,
) -> Result<(), ViewerError> {
    let count = params.files.len();
    if !(1..=MAX_FILES).contains(&count)
        || !params.files.iter().all(|file| accepts(file))
        || params.index >= count
    {
        return Err(ViewerError::new(ErrorKind::InvalidArgument));
    }
    if params.files.iter().any(|file| !is_allowed(Path::new(file))) {
        return Err(ViewerError::new(ErrorKind::UnsupportedType));
    }
    Ok(())
}

fn is_plain_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name.len() <= 255
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

fn validate_data(params: &ShowDataParams) -> Result<(), ViewerError> {
    let count = params.files.len();
    if !(1..=MAX_FILES).contains(&count)
        || !params.files.iter().all(|file| is_plain_name(&file.name))
        || params.index >= count
    {
        return Err(ViewerError::new(ErrorKind::InvalidArgument));
    }
    if params
        .files
        .iter()
        .any(|file| !is_allowed(Path::new(&file.name)))
    {
        return Err(ViewerError::new(ErrorKind::UnsupportedType));
    }
    Ok(())
}

fn validate(params: &ShowParams) -> Result<(), ViewerError> {
    check_request(params, is_absolute)?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        for file in &params.files {
            let Ok(resolved) = std::fs::canonicalize(file) else {
                return Err(ViewerError::new(ErrorKind::FileNotFound));
            };
            if !resolved.is_file() {
                return Err(ViewerError::new(ErrorKind::FileNotFound));
            }
            if !is_allowed(&resolved) {
                return Err(ViewerError::new(ErrorKind::UnsupportedType));
            }
        }
    }
    Ok(())
}

fn is_allowed(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if name.contains(':') || name.ends_with(['.', ' ']) {
        return false;
    }
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ALLOWED_EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

fn release(inner: &Inner, generation: u64) -> Option<oneshot::Sender<Answer>> {
    let mut gate = inner.gate();
    if matches!(&gate.waiting, Some((id, _)) if *id == generation) {
        gate.busy = false;
        gate.waiting.take().map(|(_, sender)| sender)
    } else {
        None
    }
}

fn answered(inner: &Inner, generation: u64, answer: Answer) {
    if let Some(sender) = release(inner, generation) {
        let _ = sender.send(answer);
    }
}

struct Reply {
    inner: Arc<Inner>,
    generation: u64,
    spent: bool,
}

impl Reply {
    fn send(mut self, answer: Answer) {
        self.spent = true;
        answered(&self.inner, self.generation, answer);
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if !self.spent {
            answered(
                &self.inner,
                self.generation,
                Err(ViewerError::new(ErrorKind::Failed)),
            );
        }
    }
}

struct Owner {
    inner: Arc<Inner>,
    generation: u64,
    armed: bool,
}

impl Drop for Owner {
    fn drop(&mut self) {
        if self.armed {
            drop(release(&self.inner, self.generation));
        }
    }
}
