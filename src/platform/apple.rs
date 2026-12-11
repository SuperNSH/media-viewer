use std::{
    cell::RefCell,
    future::ready,
    sync::{Mutex, PoisonError},
};

use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, ProtocolObject},
};
use objc2_foundation::{
    NSNotificationCenter, NSObject, NSObjectProtocol, NSOperationQueue, NSString, NSURL,
};

#[cfg(target_os = "ios")]
use objc2_ui_kit::{UIApplication, UIViewController, UIWindowScene};

#[cfg(target_os = "macos")]
use std::ptr::NonNull;

#[cfg(target_os = "macos")]
use objc2_app_kit::NSApplication;
#[cfg(target_os = "macos")]
use objc2_foundation::NSNotification;

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::{ErrorKind, ViewerError},
    options::ShowParams,
    viewer::{ViewerResult, ViewerStatus},
};

#[cfg(target_os = "ios")]
#[link(name = "QuickLook", kind = "framework")]
unsafe extern "C" {}

#[cfg(target_os = "macos")]
#[link(name = "Quartz", kind = "framework")]
unsafe extern "C" {}

pub(crate) struct NativeBackend;

#[cfg(target_os = "ios")]
const FULL_SCREEN: isize = 0;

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

        #[unsafe(method(previewControllerDidDismiss:))]
        fn did_dismiss(&self, _controller: &AnyObject) {
            finish();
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
        Some(NSURL::fileURLWithPath(&NSString::from_str(path)))
    }
}

struct Shown {
    _source: Retained<PreviewSource>,
    done: ShowDone,
    panel: Option<Retained<AnyObject>>,
    observer: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

fn preview_class() -> Option<&'static AnyClass> {
    #[cfg(target_os = "ios")]
    return AnyClass::get(c"QLPreviewController");
    #[cfg(target_os = "macos")]
    return AnyClass::get(c"QLPreviewPanel");
    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    return None;
}

fn fire_on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    let work = Mutex::new(Some(work));
    let block: RcBlock<dyn Fn()> = RcBlock::new(move || {
        let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(work) = work {
            // SAFETY: the main operation queue runs its blocks on the main thread.
            work(unsafe { MainThreadMarker::new_unchecked() });
        }
    });
    // SAFETY: the block only touches Send state it owns, which is what a queued block must be.
    unsafe {
        NSOperationQueue::mainQueue().addOperationWithBlock(&block);
    }
}

fn finish() {
    let Some(shown) = SHOWN.with_borrow_mut(Option::take) else {
        return;
    };
    if let Some(token) = shown.observer.as_ref() {
        // SAFETY: the token is the notification center's own handle for the observer added to this panel.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(token.as_ref()) };
    }
    if let Some(panel) = shown.panel.as_deref() {
        // SAFETY: the panel is the shared preview panel, and nil is a valid data source to clear it with.
        unsafe {
            let _: () = msg_send![panel, setDataSource: None::<&AnyObject>];
        }
    }
    (shown.done)(Ok(ViewerResult {
        status: ViewerStatus::Closed,
    }));
}

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(preview_class().is_some())))
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        let params = params.clone();
        fire_on_main(move |mtm| present(&params, done, mtm));
        Ok(())
    }
}

fn present(params: &ShowParams, done: ShowDone, mtm: MainThreadMarker) {
    #[cfg(target_os = "ios")]
    return present_ios(params, done, mtm);
    #[cfg(target_os = "macos")]
    return present_macos(params, done, mtm);
    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    {
        let _ = (params, mtm);
        done(Err(ViewerError::new(ErrorKind::NotAvailable)));
    }
}

#[cfg(target_os = "ios")]
fn root_view_controller(mtm: MainThreadMarker) -> Option<Retained<UIViewController>> {
    let app = UIApplication::sharedApplication(mtm);
    for scene in app.connectedScenes().iter() {
        let Ok(scene) = scene.downcast::<UIWindowScene>() else {
            continue;
        };
        let Some(window) = scene.keyWindow() else {
            continue;
        };
        if let Some(root) = window.rootViewController() {
            return Some(root);
        }
    }
    None
}

#[cfg(target_os = "ios")]
fn top_of(root: Retained<UIViewController>) -> Retained<UIViewController> {
    let mut top = root;
    while let Some(presented) = top.presentedViewController() {
        top = presented;
    }
    top
}

#[cfg(target_os = "ios")]
fn chain_settled(root: &Retained<UIViewController>) -> bool {
    let mut current = Retained::clone(root);
    loop {
        if current.isBeingPresented() || current.isBeingDismissed() {
            return false;
        }
        match current.presentedViewController() {
            Some(next) => current = next,
            None => return true,
        }
    }
}

#[cfg(target_os = "ios")]
fn present_ios(params: &ShowParams, done: ShowDone, mtm: MainThreadMarker) {
    let Some(class) = preview_class() else {
        done(Err(ViewerError::new(ErrorKind::NotAvailable)));
        return;
    };
    if SHOWN.with_borrow(Option::is_some) {
        done(Err(ViewerError::new(ErrorKind::InProgress)));
        return;
    }
    let Some(root) = root_view_controller(mtm) else {
        done(Err(ViewerError::new(ErrorKind::NoWindow)));
        return;
    };
    if !chain_settled(&root) {
        done(Err(ViewerError::new(ErrorKind::NoWindow)));
        return;
    }
    let presenter = top_of(root);
    let source = PreviewSource::new(mtm, params.files.clone());
    // SAFETY: Quick Look's controller is created with `new`, and its data source, delegate, current
    // index and presentation style are set, with the source kept alive by the shown slot until the viewer closes.
    let controller: Retained<UIViewController> = unsafe {
        let controller: Retained<UIViewController> = msg_send![class, new];
        let _: () = msg_send![&*controller, setDataSource: &*source];
        let _: () = msg_send![&*controller, setDelegate: &*source];
        let _: () = msg_send![&*controller, setCurrentPreviewItemIndex: params.index as isize];
        let _: () = msg_send![&*controller, setModalPresentationStyle: FULL_SCREEN];
        controller
    };
    SHOWN.with_borrow_mut(|shown| {
        *shown = Some(Shown {
            _source: source,
            done,
            panel: None,
            observer: None,
        });
    });
    presenter.presentViewController_animated_completion(&controller, true, None);
}

#[cfg(target_os = "macos")]
fn present_macos(params: &ShowParams, done: ShowDone, mtm: MainThreadMarker) {
    let Some(class) = preview_class() else {
        done(Err(ViewerError::new(ErrorKind::NotAvailable)));
        return;
    };
    if !NSApplication::sharedApplication(mtm).isRunning() {
        done(Err(ViewerError::new(ErrorKind::NoWindow)));
        return;
    }
    if SHOWN.with_borrow(Option::is_some) {
        done(Err(ViewerError::new(ErrorKind::InProgress)));
        return;
    }
    // SAFETY: `sharedPreviewPanel` is a class method of QLPreviewPanel, which the lookup above found.
    let panel: Option<Retained<AnyObject>> = unsafe { msg_send![class, sharedPreviewPanel] };
    let Some(panel) = panel else {
        done(Err(ViewerError::new(ErrorKind::NotAvailable)));
        return;
    };
    let source = PreviewSource::new(mtm, params.files.clone());
    // SAFETY: the panel takes this data source, a current index and a reload, all on the main thread.
    unsafe {
        let _: () = msg_send![&*panel, setDataSource: &*source];
        let _: () = msg_send![&*panel, setCurrentPreviewItemIndex: params.index as isize];
        let _: () = msg_send![&*panel, reloadData];
    }
    let name = NSString::from_str("NSWindowWillCloseNotification");
    let block: RcBlock<dyn Fn(NonNull<NSNotification>)> =
        RcBlock::new(|_note: NonNull<NSNotification>| finish());
    // SAFETY: the name, the panel and the block are alive for the call, and the center copies the block.
    let observer = unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(&name),
            Some(&*panel),
            None,
            &block,
        )
    };
    let shown = Shown {
        _source: source,
        done,
        panel: Some(panel.clone()),
        observer: Some(observer),
    };
    SHOWN.with_borrow_mut(|slot| *slot = Some(shown));
    // SAFETY: a nil sender is valid for makeKeyAndOrderFront:, sent on the main thread.
    unsafe {
        let _: () = msg_send![&*panel, makeKeyAndOrderFront: None::<&AnyObject>];
    }
}
