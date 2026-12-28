use std::{
    fs::File,
    future::ready,
    io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use nsh::{
    activity::{self, ActivityError},
    jni::{
        JNIEnv,
        objects::{GlobalRef, JObject, JString, JValue},
        sys::jobject,
    },
};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::{ErrorKind, ViewerError},
    mime::{extension_of, static_mime},
    options::ShowParams,
    staging::{fresh_dir, io_error},
    viewer::{ViewerResult, ViewerStatus},
};

pub(crate) struct NativeBackend;

const ACTION_VIEW: &str = "android.intent.action.VIEW";
const FLAG_GRANT_READ_URI_PERMISSION: i32 = 1;
const FALLBACK_MIME: &str = "application/octet-stream";
// why: a viewer that opens in a task of its own answers the start at once, while it stays on screen.
const SEPARATE_TASK: Duration = Duration::from_secs(1);

fn failed<E>(_: E) -> ViewerError {
    ViewerError::new(ErrorKind::Failed)
}

fn java_error(error: nsh::jni::errors::Error) -> ViewerError {
    match error {
        nsh::jni::errors::Error::NullPtr(_) => ViewerError::new(ErrorKind::NoWindow),
        _ => ViewerError::new(ErrorKind::Failed),
    }
}

fn activity_error(error: &ActivityError) -> ViewerError {
    ViewerError::new(match error {
        ActivityError::NotFound => ErrorKind::NoApp,
        ActivityError::NotStarted | ActivityError::NoActivity(_) => ErrorKind::NoWindow,
        _ => ErrorKind::Failed,
    })
}

fn outcome(
    answer: Result<(), ActivityError>,
    waited: Duration,
) -> Result<ViewerResult, ViewerError> {
    let status = match answer {
        Ok(()) if waited >= SEPARATE_TASK => ViewerStatus::Closed,
        Ok(()) => ViewerStatus::Opened,
        Err(ActivityError::NoActivity(_)) if waited >= SEPARATE_TASK => ViewerStatus::Opened,
        Err(error) => return Err(activity_error(&error)),
    };
    Ok(ViewerResult { status })
}

fn application() -> Result<jobject, ViewerError> {
    std::panic::catch_unwind(ndk_context::android_context)
        .map(|context| context.context().cast())
        .map_err(|_| ViewerError::new(ErrorKind::NoWindow))
}

fn cache_dir() -> Result<PathBuf, ViewerError> {
    let context = application()?;
    nsh::with_env(|env| {
        // SAFETY: ndk-context holds this global reference to the application for the whole process.
        let context = unsafe { JObject::from_raw(context) };
        let dir = env
            .call_method(&context, "getCacheDir", "()Ljava/io/File;", &[])?
            .l()?;
        let path: JString = env
            .call_method(&dir, "getAbsolutePath", "()Ljava/lang/String;", &[])?
            .l()?
            .into();
        Ok(PathBuf::from(String::from(env.get_string(&path)?)))
    })
    .map_err(java_error)
}

fn copy_stream(source: &Path, target: &Path) -> io::Result<()> {
    let mut input = File::open(source)?;
    let mut output = File::create(target)?;
    io::copy(&mut input, &mut output)?;
    output.sync_all()
}

fn stage(cache: &Path, source: &Path) -> Result<PathBuf, ViewerError> {
    let name = source
        .file_name()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| ViewerError::new(ErrorKind::FileNotFound))?;
    let dir = fresh_dir(cache).map_err(io_error)?;
    let target = dir.join(name);
    if let Err(error) = copy_stream(source, &target) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(io_error(error));
    }
    Ok(target)
}

type Started =
    std::pin::Pin<Box<dyn Future<Output = Result<activity::ActivityResult, ActivityError>> + Send>>;

fn view(env: &mut JNIEnv, uri: &GlobalRef, mime: &str) -> nsh::jni::errors::Result<Started> {
    let action = env.new_string(ACTION_VIEW)?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[JValue::Object(&action)],
    )?;
    let mime = env.new_string(mime)?;
    env.call_method(
        &intent,
        "setDataAndType",
        "(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;",
        &[JValue::Object(uri.as_obj()), JValue::Object(&mime)],
    )?;
    env.call_method(
        &intent,
        "addFlags",
        "(I)Landroid/content/Intent;",
        &[JValue::Int(FLAG_GRANT_READ_URI_PERMISSION)],
    )?;
    Ok(Box::pin(activity::start_for_result(env, &intent)))
}

fn start(file: &Path) -> Result<Started, ViewerError> {
    let fallback = extension_of(file)
        .as_deref()
        .and_then(static_mime)
        .unwrap_or(FALLBACK_MIME);
    nsh::with_env(|env| {
        let served = match activity::content_uri(env, file) {
            Ok(Some(served)) => served,
            Ok(None) => return Ok(Err(ViewerError::new(ErrorKind::Failed))),
            Err(error) => return Ok(Err(activity_error(&error))),
        };
        let mime = if served.mime == FALLBACK_MIME {
            fallback
        } else {
            &served.mime
        };
        view(env, &served.uri, mime).map(Ok)
    })
    .map_err(java_error)?
}

fn open(path: &str) -> Result<ViewerResult, ViewerError> {
    let staged = stage(&cache_dir()?, Path::new(path))?;
    let began = Instant::now();
    let answer = pollster::block_on(start(&staged)?);
    outcome(answer.map(|_| ()), began.elapsed())
}

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(application().is_ok())))
    }

    fn staging_root(&self) -> Result<Option<PathBuf>, ViewerError> {
        cache_dir().map(Some)
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        let Some(path) = params.files.get(params.index).cloned() else {
            return Err(ViewerError::new(ErrorKind::InvalidArgument));
        };
        thread::Builder::new()
            .name("nsh-media-viewer-open".to_owned())
            .spawn(move || done(open(&path)))
            .map(|_| ())
            .map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{ActivityError, ErrorKind, SEPARATE_TASK, ViewerStatus, outcome};

    const AT_ONCE: Duration = Duration::from_millis(20);

    #[test]
    fn a_viewer_that_answers_later_was_closed_by_the_user() {
        let status = |waited| outcome(Ok(()), waited).unwrap().status;
        assert_eq!(status(AT_ONCE), ViewerStatus::Opened);
        assert_eq!(status(SEPARATE_TASK), ViewerStatus::Closed);
    }

    #[test]
    fn a_refused_start_has_its_viewer_code() {
        let kind = |error| outcome(Err(error), AT_ONCE).unwrap_err().kind();
        assert_eq!(kind(ActivityError::NotFound), ErrorKind::NoApp);
        assert_eq!(kind(ActivityError::NotStarted), ErrorKind::NoWindow);
        assert_eq!(
            kind(ActivityError::NoActivity(String::new())),
            ErrorKind::NoWindow
        );
        assert_eq!(
            kind(ActivityError::Failed(String::new())),
            ErrorKind::Failed
        );
    }
}
