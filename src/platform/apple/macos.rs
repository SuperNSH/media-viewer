use std::cell::{Cell, RefCell};

use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObjectProtocol},
};
use objc2_app_kit::{NSApplication, NSResponder, NSWindow};
use objc2_foundation::NSTimer;

use super::{PreviewSource, TICKS_TO_APPEAR, preview_class, repeating_on_main};
use crate::{
    backend::ShowDone,
    error::{ErrorKind, ViewerError},
    options::ShowParams,
    viewer::{ViewerResult, ViewerStatus},
};

struct Shown {
    source: Retained<PreviewSource>,
    done: ShowDone,
    panel: Retained<AnyObject>,
    controller: Retained<PanelController>,
    window: Option<Retained<NSWindow>>,
    timer: Option<Retained<NSTimer>>,
    index: Cell<isize>,
    appeared: Cell<bool>,
    ticks: Cell<u32>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSResponder))]
    #[thread_kind = MainThreadOnly]
    #[name = "NSHMediaViewerPanelController"]
    struct PanelController;

    unsafe impl NSObjectProtocol for PanelController {}

    impl PanelController {
        #[unsafe(method(acceptsPreviewPanelControl:))]
        fn accepts_control(&self, _panel: &AnyObject) -> bool {
            SHOWN.with_borrow(Option::is_some)
        }

        #[unsafe(method(beginPreviewPanelControl:))]
        fn begin_control(&self, panel: &AnyObject) {
            SHOWN.with_borrow(|shown| {
                if let Some(shown) = shown {
                    fill(panel, &shown.source, shown.index.get());
                }
            });
        }

        #[unsafe(method(endPreviewPanelControl:))]
        fn end_control(&self, panel: &AnyObject) {
            SHOWN.with_borrow(|shown| {
                if let Some(shown) = shown {
                    // SAFETY: a QLPreviewPanel accessor, on the main thread.
                    shown.index.set(unsafe { msg_send![panel, currentPreviewItemIndex] });
                }
            });
            // SAFETY: nil is a valid data source, on the main thread.
            unsafe {
                let _: () = msg_send![panel, setDataSource: None::<&AnyObject>];
            }
        }
    }
);

impl PanelController {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSResponder's designated initializer, called on an allocated instance.
        unsafe { msg_send![super(this), init] }
    }
}

fn fill(panel: &AnyObject, source: &PreviewSource, index: isize) {
    // SAFETY: the panel takes this data source, a reload and a current index, all on the main thread.
    unsafe {
        let _: () = msg_send![panel, setDataSource: source];
        let _: () = msg_send![panel, reloadData];
        let _: () = msg_send![panel, setCurrentPreviewItemIndex: index];
    }
}

pub(super) fn present(params: &ShowParams, done: ShowDone, mtm: MainThreadMarker) {
    let Some(class) = preview_class() else {
        done(Err(ViewerError::new(ErrorKind::NotAvailable)));
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    if !app.isRunning() {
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
    let controller = PanelController::new(mtm);
    let window = app.mainWindow().or_else(|| app.keyWindow());
    // SAFETY: the shown slot keeps the controller alive until `release` takes it out of both chains.
    unsafe {
        if let Some(window) = &window {
            controller.setNextResponder(window.nextResponder().as_deref());
            window.setNextResponder(Some(&controller));
        }
        let _: () = msg_send![&*panel, setNextResponder: &*controller];
    }
    let index = params.index as isize;
    SHOWN.with_borrow_mut(|slot| {
        *slot = Some(Shown {
            source: source.clone(),
            done,
            panel: panel.clone(),
            controller: controller.clone(),
            window,
            timer: None,
            index: Cell::new(index),
            appeared: Cell::new(false),
            ticks: Cell::new(0),
        });
    });
    // SAFETY: documented QLPreviewPanel and NSWindow messages, on the main thread.
    let in_control = unsafe {
        let _: () = msg_send![&*panel, makeKeyAndOrderFront: None::<&AnyObject>];
        let _: () = msg_send![&*panel, updateController];
        let current: Option<Retained<AnyObject>> = msg_send![&*panel, currentController];
        current.is_some_and(|current| {
            std::ptr::eq(
                Retained::as_ptr(&current).cast::<PanelController>(),
                Retained::as_ptr(&controller),
            )
        })
    };
    if !in_control {
        fill(&panel, &source, index);
    }
    let timer = repeating_on_main(watch);
    SHOWN.with_borrow_mut(|slot| {
        if let Some(shown) = slot {
            shown.timer = Some(timer);
        }
    });
}

fn watch(mtm: MainThreadMarker) {
    let answer = SHOWN.with_borrow(|shown| {
        let shown = shown.as_ref()?;
        // SAFETY: NSWindow accessors of the shared panel, on the main thread.
        let (visible, hides): (bool, bool) = unsafe {
            (
                msg_send![&*shown.panel, isVisible],
                msg_send![&*shown.panel, hidesOnDeactivate],
            )
        };
        if visible {
            shown.appeared.set(true);
            return None;
        }
        if shown.appeared.get() {
            let app = NSApplication::sharedApplication(mtm);
            let set_aside = app.isHidden() || (hides && !app.isActive());
            return (!set_aside).then(|| {
                Ok(ViewerResult {
                    status: ViewerStatus::Closed,
                })
            });
        }
        shown.ticks.set(shown.ticks.get() + 1);
        (shown.ticks.get() > TICKS_TO_APPEAR).then(|| Err(ViewerError::new(ErrorKind::NoWindow)))
    });
    if let Some(answer) = answer {
        finish(answer);
    }
}

fn finish(answer: Result<ViewerResult, ViewerError>) {
    let Some(shown) = SHOWN.with_borrow_mut(Option::take) else {
        return;
    };
    if let Some(timer) = &shown.timer {
        timer.invalidate();
    }
    // SAFETY: the controller leaves both responder chains before it is dropped, on the main thread.
    unsafe {
        if let Some(window) = &shown.window {
            window.setNextResponder(shown.controller.nextResponder().as_deref());
        }
        let _: () = msg_send![&*shown.panel, setNextResponder: None::<&NSResponder>];
        let _: () = msg_send![&*shown.panel, updateController];
        let _: () = msg_send![&*shown.panel, setDataSource: None::<&AnyObject>];
    }
    (shown.done)(answer);
}
