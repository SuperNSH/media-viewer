#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "macos")]
mod macos;

use std::{
    future::ready,
    ptr::NonNull,
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::Duration,
};

use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::AnyClass, runtime::AnyObject,
};
use objc2_foundation::{
    NSObject, NSObjectProtocol, NSOperationQueue, NSRunLoop, NSRunLoopCommonModes, NSString,
    NSTimer, NSURL,
};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::{ErrorKind, ViewerError},
    options::ShowParams,
};

#[cfg(target_os = "ios")]
use ios as system;
#[cfg(target_os = "macos")]
use macos as system;

#[cfg(target_os = "ios")]
#[link(name = "QuickLook", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "macos")]
#[link(name = "Quartz", kind = "framework")]
unsafe extern "C" {}

const MAIN_QUEUE_LIMIT: Duration = Duration::from_secs(10);
const WATCH_SECONDS: f64 = 0.2;
const TICKS_TO_APPEAR: u32 = 50;

pub(crate) struct NativeBackend;

struct Ivars {
    files: Vec<String>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct PreviewSource;

    unsafe impl NSObjectProtocol for PreviewSource {}

    impl PreviewSource {
        #[unsafe(method(numberOfPreviewItemsInPreviewController:))]
        fn count_in_controller(&self, _controller: &AnyObject) -> isize {
            self.count()
        }

        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count_in_panel(&self, _panel: &AnyObject) -> isize {
            self.count()
        }

        #[unsafe(method_id(previewController:previewItemAtIndex:))]
        fn item_in_controller(
            &self,
            _controller: &AnyObject,
            index: isize,
        ) -> Option<Retained<NSURL>> {
            self.url(index)
        }

        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item_in_panel(&self, _panel: &AnyObject, index: isize) -> Option<Retained<NSURL>> {
            self.url(index)
        }

        #[cfg(target_os = "ios")]
        #[unsafe(method(previewControllerDidDismiss:))]
        fn did_dismiss(&self, _controller: &AnyObject) {
            ios::dismissed_by_user(self);
        }
    }
);

impl PreviewSource {
    fn new(mtm: MainThreadMarker, files: Vec<String>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { files });
        // SAFETY: NSObject's designated initializer, called on an allocated instance whose ivars are set.
        unsafe { msg_send![super(this), init] }
    }

    fn count(&self) -> isize {
        self.ivars().files.len() as isize
    }

    fn url(&self, index: isize) -> Option<Retained<NSURL>> {
        let path = self.ivars().files.get(usize::try_from(index).ok()?)?;
        Some(file_url(path))
    }
}

fn file_url(path: &str) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(path))
}

fn preview_class() -> Option<&'static AnyClass> {
    #[cfg(target_os = "ios")]
    return AnyClass::get(c"QLPreviewController");
    #[cfg(target_os = "macos")]
    return AnyClass::get(c"QLPreviewPanel");
    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    return None;
}

fn repeating_on_main(tick: impl Fn(MainThreadMarker) + 'static) -> Retained<NSTimer> {
    let block: RcBlock<dyn Fn(NonNull<NSTimer>)> = RcBlock::new(move |_: NonNull<NSTimer>| {
        if let Some(mtm) = MainThreadMarker::new() {
            tick(mtm);
        }
    });
    // SAFETY: the timer is added to the main run loop only, so the block runs on the main thread.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(WATCH_SECONDS, true, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
        timer
    }
}

type Job = Arc<Mutex<Option<(ShowParams, ShowDone)>>>;

fn take(job: &Job) -> Option<(ShowParams, ShowDone)> {
    job.lock().unwrap_or_else(PoisonError::into_inner).take()
}

fn start_on_main(params: ShowParams, done: ShowDone) -> Result<(), ViewerError> {
    let job: Job = Arc::new(Mutex::new(Some((params, done))));
    let (started, waiting) = mpsc::channel::<()>();
    let watched = Arc::clone(&job);
    thread::Builder::new()
        .name("nsh-media-viewer-wait".to_owned())
        .spawn(move || {
            if waiting.recv_timeout(MAIN_QUEUE_LIMIT).is_err()
                && let Some((_, done)) = take(&watched)
            {
                done(Err(ViewerError::new(ErrorKind::NoWindow)));
            }
        })
        .map_err(|_| ViewerError::new(ErrorKind::Failed))?;
    let block: RcBlock<dyn Fn()> = RcBlock::new(move || {
        if let Some((params, done)) = take(&job) {
            let _ = started.send(());
            // SAFETY: the main operation queue runs its blocks on the main thread.
            present(&params, done, unsafe { MainThreadMarker::new_unchecked() });
        }
    });
    // SAFETY: the block only touches Send state it owns, which is what a queued block must be.
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
    Ok(())
}

fn present(params: &ShowParams, done: ShowDone, mtm: MainThreadMarker) {
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    return system::present(params, done, mtm);
    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    {
        let _ = (params, mtm);
        done(Err(ViewerError::new(ErrorKind::NotAvailable)));
    }
}

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(preview_class().is_some())))
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        start_on_main(params.clone(), done)
    }
}
