use std::cell::{Cell, RefCell};

use objc2::{
    MainThreadMarker, msg_send,
    rc::{Retained, Weak},
};
use objc2_foundation::NSTimer;
use objc2_ui_kit::{UIApplication, UIViewController, UIWindowScene};

use super::{PreviewSource, TICKS_TO_APPEAR, file_url, preview_class, repeating_on_main};
use crate::{
    backend::ShowDone,
    error::{ErrorKind, ViewerError},
    options::ShowParams,
    viewer::{ViewerResult, ViewerStatus},
};

const FULL_SCREEN: isize = 0;
const MISSES_TO_GONE: u32 = 2;

struct Shown {
    source: Retained<PreviewSource>,
    done: ShowDone,
    controller: Weak<UIViewController>,
    timer: Option<Retained<NSTimer>>,
    appeared: Cell<bool>,
    ticks: Cell<u32>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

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

fn top_of(root: Retained<UIViewController>) -> Retained<UIViewController> {
    let mut top = root;
    while let Some(presented) = top.presentedViewController() {
        top = presented;
    }
    top
}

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

pub(super) fn present(params: &ShowParams, done: ShowDone, mtm: MainThreadMarker) {
    let Some(class) = preview_class() else {
        done(Err(ViewerError::new(ErrorKind::NotAvailable)));
        return;
    };
    if SHOWN.with_borrow(Option::is_some) {
        done(Err(ViewerError::new(ErrorKind::InProgress)));
        return;
    }
    let renders = params.files.iter().all(|file| {
        // SAFETY: `canPreviewItem:` is a class method of QLPreviewController, and a file URL is a preview item.
        unsafe { msg_send![class, canPreviewItem: &*file_url(file)] }
    });
    if !renders {
        done(Err(ViewerError::new(ErrorKind::UnsupportedType)));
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
            source,
            done,
            controller: Weak::from_retained(&controller),
            timer: None,
            appeared: Cell::new(false),
            ticks: Cell::new(0),
        });
    });
    presenter.presentViewController_animated_completion(&controller, true, None);
    let timer = repeating_on_main(|_| watch());
    SHOWN.with_borrow_mut(|shown| {
        if let Some(shown) = shown {
            shown.timer = Some(timer);
        }
    });
}

fn on_screen(controller: &UIViewController) -> bool {
    controller.presentingViewController().is_some()
        && (controller.presentedViewController().is_some()
            || controller
                .viewIfLoaded()
                .is_some_and(|view| view.window().is_some()))
}

fn watch() {
    let answer = SHOWN.with_borrow(|shown| {
        let shown = shown.as_ref()?;
        let attached = shown
            .controller
            .load()
            .is_some_and(|controller| on_screen(&controller));
        if attached {
            shown.appeared.set(true);
            shown.ticks.set(0);
            return None;
        }
        shown.ticks.set(shown.ticks.get() + 1);
        if shown.appeared.get() {
            return (shown.ticks.get() >= MISSES_TO_GONE).then(closed);
        }
        (shown.ticks.get() > TICKS_TO_APPEAR).then(|| Err(ViewerError::new(ErrorKind::NoWindow)))
    });
    if let Some(answer) = answer {
        finish(answer);
    }
}

fn closed() -> Result<ViewerResult, ViewerError> {
    Ok(ViewerResult {
        status: ViewerStatus::Closed,
    })
}

pub(super) fn dismissed_by_user(source: &PreviewSource) {
    let current = SHOWN.with_borrow(|shown| {
        shown
            .as_ref()
            .is_some_and(|shown| std::ptr::eq(&*shown.source, source))
    });
    if current {
        finish(closed());
    }
}

fn finish(answer: Result<ViewerResult, ViewerError>) {
    let Some(shown) = SHOWN.with_borrow_mut(Option::take) else {
        return;
    };
    if let Some(timer) = &shown.timer {
        timer.invalidate();
    }
    (shown.done)(answer);
}
