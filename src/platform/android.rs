use std::{
    ffi::OsStr,
    fs::File,
    future::ready,
    io,
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use jni::{
    Env, JValue, JValueOwned, JavaVM, jni_sig, jni_str,
    objects::{JObject, JString},
    refs::Reference as _,
    signature::MethodSignature,
    strings::JNIStr,
    sys::{jint, jobject},
};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::{ErrorKind, ViewerError},
    options::ShowParams,
    viewer::{ViewerResult, ViewerStatus},
};

pub(crate) struct NativeBackend;

const ACTION_VIEW: &str = "android.intent.action.VIEW";
const FLAG_GRANT_READ_URI_PERMISSION: jint = 1;
const STAGE_DIR: &str = "nsh-media-viewer";
const FALLBACK_MIME: &str = "application/octet-stream";
const STAGE_KEEP: Duration = Duration::from_secs(24 * 60 * 60);

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

impl From<jni::errors::Error> for ViewerError {
    fn from(_: jni::errors::Error) -> Self {
        ViewerError::new(ErrorKind::Failed)
    }
}

#[derive(Clone, Copy)]
struct Ptrs {
    vm: *mut jni::sys::JavaVM,
    context: jobject,
}

// SAFETY: the VM lives as long as the process, and ndk-context holds the context reference for it.
unsafe impl Send for Ptrs {}
// SAFETY: the pointers are only read, and the VM is safe to share between threads.
unsafe impl Sync for Ptrs {}

static ANDROID: OnceLock<Option<Ptrs>> = OnceLock::new();

fn pointers() -> Option<Ptrs> {
    *ANDROID.get_or_init(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let probe = std::panic::catch_unwind(ndk_context::android_context);
        std::panic::set_hook(previous);
        probe.ok().map(|context| Ptrs {
            vm: context.vm().cast(),
            context: context.context().cast(),
        })
    })
}

fn run_attached<R>(
    ptrs: Ptrs,
    work: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> Result<R, ViewerError>,
) -> Result<R, ViewerError> {
    // SAFETY: the VM pointer came from ndk-context, which keeps the VM alive for the whole process.
    let vm = unsafe { JavaVM::from_raw(ptrs.vm) };
    vm.attach_current_thread(|env| {
        // SAFETY: ndk-context holds this global context reference for the process, so it outlives the call.
        let context = unsafe { JObject::from_raw(env, ptrs.context) };
        work(env, &context)
    })
}

fn call<'local>(
    env: &mut Env<'local>,
    obj: &JObject<'_>,
    name: &JNIStr,
    sig: MethodSignature<'static, 'static>,
    args: &[JValue],
) -> Result<JValueOwned<'local>, ViewerError> {
    match env.call_method(obj, name, sig, args) {
        Ok(value) => Ok(value),
        Err(_) => {
            env.exception_clear();
            Err(ViewerError::new(ErrorKind::Failed))
        }
    }
}

fn static_call<'local>(
    env: &mut Env<'local>,
    class: &JNIStr,
    name: &JNIStr,
    sig: MethodSignature<'static, 'static>,
    args: &[JValue],
) -> Result<JValueOwned<'local>, ViewerError> {
    match env.call_static_method(class, name, sig, args) {
        Ok(value) => Ok(value),
        Err(_) => {
            env.exception_clear();
            Err(ViewerError::new(ErrorKind::Failed))
        }
    }
}

fn new_object<'local>(
    env: &mut Env<'local>,
    class: &JNIStr,
    sig: MethodSignature<'static, 'static>,
    args: &[JValue],
) -> Result<JObject<'local>, ViewerError> {
    match env.new_object(class, sig, args) {
        Ok(value) => Ok(value),
        Err(_) => {
            env.exception_clear();
            Err(ViewerError::new(ErrorKind::Failed))
        }
    }
}

fn java_string<'local>(env: &mut Env<'local>, text: &str) -> Result<JObject<'local>, ViewerError> {
    match env.new_string(text) {
        Ok(value) => Ok(value.into()),
        Err(_) => {
            env.exception_clear();
            Err(ViewerError::new(ErrorKind::Failed))
        }
    }
}

fn read_string(env: &mut Env<'_>, text: JObject<'_>) -> Result<String, ViewerError> {
    let text: JString<'_> = env.cast_local::<JString>(text)?;
    match text.mutf8_chars(env) {
        Ok(chars) => Ok(String::from(chars)),
        Err(_) => {
            env.exception_clear();
            Err(ViewerError::new(ErrorKind::Failed))
        }
    }
}

fn call_string(
    env: &mut Env<'_>,
    obj: &JObject<'_>,
    name: &JNIStr,
    sig: MethodSignature<'static, 'static>,
    args: &[JValue],
) -> Result<String, ViewerError> {
    let value = call(env, obj, name, sig, args)?.l()?;
    if value.is_null() {
        return Err(ViewerError::new(ErrorKind::Failed));
    }
    read_string(env, value)
}

fn soft<'local>(
    env: &mut Env<'local>,
    obj: &JObject<'_>,
    name: &JNIStr,
    sig: MethodSignature<'static, 'static>,
    args: &[JValue],
) -> Option<JValueOwned<'local>> {
    match env.call_method(obj, name, sig, args) {
        Ok(value) => Some(value),
        Err(_) => {
            env.exception_clear();
            None
        }
    }
}

fn soft_static<'local>(
    env: &mut Env<'local>,
    class: &JNIStr,
    name: &JNIStr,
    sig: MethodSignature<'static, 'static>,
    args: &[JValue],
) -> Option<JValueOwned<'local>> {
    match env.call_static_method(class, name, sig, args) {
        Ok(value) => Some(value),
        Err(_) => {
            env.exception_clear();
            None
        }
    }
}

fn soft_object<'local>(
    env: &mut Env<'local>,
    obj: &JObject<'_>,
    name: &JNIStr,
    sig: MethodSignature<'static, 'static>,
    args: &[JValue],
) -> Option<JObject<'local>> {
    let value = soft(env, obj, name, sig, args)?.l().ok()?;
    (!value.is_null()).then_some(value)
}

fn read_string_soft(env: &mut Env<'_>, text: JObject<'_>) -> Option<String> {
    let text: JString<'_> = env.cast_local::<JString>(text).ok()?;
    match text.mutf8_chars(env) {
        Ok(chars) => Some(String::from(chars)),
        Err(_) => {
            env.exception_clear();
            None
        }
    }
}

fn java_string_soft<'local>(env: &mut Env<'local>, text: &str) -> Option<JObject<'local>> {
    match env.new_string(text) {
        Ok(value) => Some(value.into()),
        Err(_) => {
            env.exception_clear();
            None
        }
    }
}

fn is_activity(env: &mut Env<'_>, context: &JObject<'_>) -> Result<bool, ViewerError> {
    match env.is_instance_of(context, jni_str!("android/app/Activity")) {
        Ok(value) => Ok(value),
        Err(_) => {
            env.exception_clear();
            Err(ViewerError::new(ErrorKind::Failed))
        }
    }
}

fn io_error(error: std::io::Error) -> ViewerError {
    let kind = if error.kind() == std::io::ErrorKind::NotFound {
        ErrorKind::FileNotFound
    } else {
        ErrorKind::Failed
    };
    let viewer = ViewerError::new(kind);
    match error.raw_os_error() {
        Some(status) => viewer.with_status(i64::from(status)),
        None => viewer,
    }
}

fn extension_of(path: &Path) -> Option<String> {
    path.extension()
        .and_then(OsStr::to_str)
        .map(str::to_ascii_lowercase)
}

fn static_mime(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "opus" => "audio/ogg",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "rtf" => "application/rtf",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => return None,
    })
}

fn mime_from_map(env: &mut Env<'_>, extension: &str) -> Option<String> {
    let map = soft_static(
        env,
        jni_str!("android/webkit/MimeTypeMap"),
        jni_str!("getSingleton"),
        jni_sig!("()Landroid/webkit/MimeTypeMap;"),
        &[],
    )?
    .l()
    .ok()?;
    let extension = java_string_soft(env, extension)?;
    let mime = soft_object(
        env,
        &map,
        jni_str!("getMimeTypeFromExtension"),
        jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"),
        &[JValue::Object(&extension)],
    )?;
    read_string_soft(env, mime).filter(|mime| !mime.is_empty())
}

fn mime_for(env: &mut Env<'_>, extension: Option<&str>) -> String {
    let Some(extension) = extension else {
        return FALLBACK_MIME.to_owned();
    };
    mime_from_map(env, extension)
        .or_else(|| static_mime(extension).map(str::to_owned))
        .unwrap_or_else(|| FALLBACK_MIME.to_owned())
}

fn stage(cache: &Path, source: &Path) -> Result<PathBuf, ViewerError> {
    let name = source
        .file_name()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| ViewerError::new(ErrorKind::FileNotFound))?;
    let root = cache.join(STAGE_DIR);
    sweep(&root);
    let dir = root.join(fresh_name());
    std::fs::create_dir_all(&dir).map_err(io_error)?;
    let target = dir.join(name);
    if let Err(error) = copy_stream(source, &target) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(io_error(error));
    }
    Ok(target)
}

fn fresh_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let count = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{nanos:x}-{count:x}")
}

fn sweep(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > STAGE_KEEP);
        if stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn copy_stream(source: &Path, target: &Path) -> io::Result<()> {
    let mut input = File::open(source)?;
    let mut output = File::create(target)?;
    io::copy(&mut input, &mut output)?;
    output.sync_all()
}

fn content_uri<'local>(
    env: &mut Env<'local>,
    context: &JObject<'_>,
    file: &Path,
) -> Result<JObject<'local>, ViewerError> {
    let path = java_string(env, &file.to_string_lossy())?;
    let file = new_object(
        env,
        jni_str!("java/io/File"),
        jni_sig!("(Ljava/lang/String;)V"),
        &[JValue::Object(&path)],
    )?;
    let uri = static_call(
        env,
        jni_str!("com/longbridge/nsh/FilesProvider"),
        jni_str!("uriFor"),
        jni_sig!("(Landroid/content/Context;Ljava/io/File;)Landroid/net/Uri;"),
        &[JValue::Object(context), JValue::Object(&file)],
    )?
    .l()?;
    if uri.is_null() {
        return Err(ViewerError::new(ErrorKind::Failed));
    }
    Ok(uri)
}

fn view_intent<'local>(
    env: &mut Env<'local>,
    uri: &JObject<'_>,
    mime: &str,
) -> Result<JObject<'local>, ViewerError> {
    let intent = new_object(
        env,
        jni_str!("android/content/Intent"),
        jni_sig!("()V"),
        &[],
    )?;
    let action = java_string(env, ACTION_VIEW)?;
    call(
        env,
        &intent,
        jni_str!("setAction"),
        jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;"),
        &[JValue::Object(&action)],
    )?;
    let mime = java_string(env, mime)?;
    call(
        env,
        &intent,
        jni_str!("setDataAndType"),
        jni_sig!("(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;"),
        &[JValue::Object(uri), JValue::Object(&mime)],
    )?;
    call(
        env,
        &intent,
        jni_str!("addFlags"),
        jni_sig!("(I)Landroid/content/Intent;"),
        &[JValue::Int(FLAG_GRANT_READ_URI_PERMISSION)],
    )?;
    Ok(intent)
}

fn start_activity(
    env: &mut Env<'_>,
    context: &JObject<'_>,
    intent: &JObject<'_>,
) -> Result<(), ViewerError> {
    let started = env.call_method(
        context,
        jni_str!("startActivity"),
        jni_sig!("(Landroid/content/Intent;)V"),
        &[JValue::Object(intent)],
    );
    if started.is_ok() {
        return Ok(());
    }
    let thrown = env.exception_occurred();
    env.exception_clear();
    let missing = match thrown {
        Some(thrown) => env
            .is_instance_of(
                &thrown,
                jni_str!("android/content/ActivityNotFoundException"),
            )
            .unwrap_or_else(|_| {
                env.exception_clear();
                false
            }),
        None => false,
    };
    Err(ViewerError::new(if missing {
        ErrorKind::NoApp
    } else {
        ErrorKind::Failed
    }))
}

fn open(path: &str) -> Result<ViewerResult, ViewerError> {
    let Some(ptrs) = pointers() else {
        return Err(ViewerError::new(ErrorKind::NoWindow));
    };
    let source = Path::new(path);
    let extension = extension_of(source);
    run_attached(ptrs, |env, context| {
        if !is_activity(env, context)? {
            return Err(ViewerError::new(ErrorKind::NoWindow));
        }
        let cache = call(
            env,
            context,
            jni_str!("getCacheDir"),
            jni_sig!("()Ljava/io/File;"),
            &[],
        )?
        .l()?;
        let cache = call_string(
            env,
            &cache,
            jni_str!("getAbsolutePath"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?;
        let staged = stage(Path::new(&cache), source)?;
        let mime = mime_for(env, extension.as_deref());
        let uri = content_uri(env, context, &staged)?;
        let intent = view_intent(env, &uri, &mime)?;
        start_activity(env, context, &intent)?;
        Ok(ViewerResult {
            status: ViewerStatus::Opened,
        })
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
    use std::path::Path;

    use super::{extension_of, static_mime};

    #[test]
    fn mime_follows_the_lowercased_extension() {
        assert_eq!(
            extension_of(Path::new("/a/Photo.JPG")).as_deref(),
            Some("jpg")
        );
        assert_eq!(static_mime("jpg"), Some("image/jpeg"));
        assert_eq!(static_mime("pdf"), Some("application/pdf"));
        assert_eq!(static_mime("svg"), None);
        assert_eq!(extension_of(Path::new("/a/README")), None);
    }
}
