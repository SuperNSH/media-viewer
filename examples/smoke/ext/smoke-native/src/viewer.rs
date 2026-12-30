#[cfg(target_vendor = "apple")]
use objc2::MainThreadMarker;

#[cfg(target_vendor = "apple")]
async fn on_main<R: Send + 'static>(
    work: impl FnOnce(MainThreadMarker) -> R + Send + 'static,
) -> Option<R> {
    use std::sync::{Mutex, PoisonError};

    let (send, receive) = tokio::sync::oneshot::channel();
    {
        let work = Mutex::new(Some((work, send)));
        let block: block2::RcBlock<dyn Fn()> = block2::RcBlock::new(move || {
            let taken = work.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some((work, send)) = taken {
                // SAFETY: the main operation queue runs its blocks on the main thread.
                let _ = send.send(work(unsafe { MainThreadMarker::new_unchecked() }));
            }
        });
        // SAFETY: the block only touches Send state it owns.
        unsafe { objc2_foundation::NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
    }
    receive.await.ok()
}

#[cfg(target_os = "macos")]
pub async fn front() {
    on_main(|mtm| {
        let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Regular);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
    })
    .await;
}

#[cfg(not(target_os = "macos"))]
pub async fn front() {}

#[cfg(target_os = "ios")]
fn presented(mtm: MainThreadMarker) -> Option<objc2::rc::Retained<objc2_ui_kit::UIViewController>> {
    use objc2_ui_kit::{UIApplication, UIWindowScene};

    let app = UIApplication::sharedApplication(mtm);
    for scene in app.connectedScenes().iter() {
        let Ok(scene) = scene.downcast::<UIWindowScene>() else {
            continue;
        };
        let Some(root) = scene
            .keyWindow()
            .and_then(|window| window.rootViewController())
        else {
            continue;
        };
        let mut top = root.presentedViewController()?;
        while let Some(next) = top.presentedViewController() {
            top = next;
        }
        return Some(top);
    }
    None
}

#[cfg(target_os = "ios")]
pub async fn shown() -> String {
    on_main(|mtm| {
        presented(mtm)
            .filter(|top| !top.isBeingPresented())
            .map(|top| top.class().name().to_string_lossy().into_owned())
            .unwrap_or_default()
    })
    .await
    .unwrap_or_default()
}

#[cfg(target_os = "ios")]
pub async fn dismiss(_how: String) {
    on_main(|mtm| {
        if let Some(top) = presented(mtm) {
            top.dismissViewControllerAnimated_completion(false, None);
        }
    })
    .await;
}

#[cfg(target_os = "macos")]
fn panel() -> Option<objc2::rc::Retained<objc2::runtime::AnyObject>> {
    use objc2::{msg_send, runtime::AnyClass};

    let class = AnyClass::get(c"QLPreviewPanel")?;
    // SAFETY: class methods of QLPreviewPanel, called on the main thread.
    unsafe {
        let exists: bool = msg_send![class, sharedPreviewPanelExists];
        if !exists {
            return None;
        }
        msg_send![class, sharedPreviewPanel]
    }
}

#[cfg(target_os = "macos")]
pub async fn shown() -> String {
    on_main(|_| {
        // SAFETY: an NSWindow accessor, on the main thread.
        let visible = panel().is_some_and(|panel| unsafe { objc2::msg_send![&*panel, isVisible] });
        if visible {
            "QLPreviewPanel".to_owned()
        } else {
            String::new()
        }
    })
    .await
    .unwrap_or_default()
}

#[cfg(target_os = "macos")]
pub async fn dismiss(_how: String) {
    on_main(|_| {
        if let Some(panel) = panel() {
            // SAFETY: a nil sender is valid for orderOut:, on the main thread.
            unsafe {
                let _: () = objc2::msg_send![&*panel, orderOut: None::<&objc2::runtime::AnyObject>];
            }
        }
    })
    .await;
}

#[cfg(target_arch = "wasm32")]
fn overlay_part(part: &str) -> Option<web_sys::Element> {
    web_sys::window()?
        .document()?
        .query_selector(&format!("#nsh-media-viewer [data-part={part}]"))
        .ok()
        .flatten()
}

#[cfg(target_arch = "wasm32")]
pub async fn shown() -> String {
    let Some(title) = overlay_part("title") else {
        return String::new();
    };
    let body = overlay_part("body")
        .and_then(|body| body.first_element_child())
        .map_or_else(String::new, |child| child.tag_name().to_ascii_lowercase());
    format!("{} {body}", title.text_content().unwrap_or_default())
}

#[cfg(target_arch = "wasm32")]
pub async fn download() -> String {
    let Some(link) = overlay_part("download") else {
        return String::new();
    };
    let name = link.get_attribute("download").unwrap_or_default();
    let scheme = link
        .get_attribute("href")
        .and_then(|href| href.split_once(':').map(|(scheme, _)| scheme.to_owned()))
        .unwrap_or_default();
    format!("{scheme}: {name}")
}

#[cfg(target_arch = "wasm32")]
pub async fn dismiss(how: String) {
    use wasm_bindgen::JsCast;

    let Some(window) = web_sys::window() else {
        return;
    };
    if how == "escape" || how == "ArrowRight" {
        let init = web_sys::KeyboardEventInit::new();
        init.set_key(if how == "escape" { "Escape" } else { &how });
        init.set_bubbles(true);
        if let Ok(event) =
            web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init)
        {
            let _ = window.dispatch_event(&event);
        }
    } else if let Some(button) =
        overlay_part("close").and_then(|button| button.dyn_into::<web_sys::HtmlElement>().ok())
    {
        button.click();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn download() -> String {
    String::new()
}

#[cfg(not(any(target_os = "ios", target_os = "macos", target_arch = "wasm32")))]
pub async fn shown() -> String {
    String::new()
}

#[cfg(not(any(target_os = "ios", target_os = "macos", target_arch = "wasm32")))]
pub async fn dismiss(_how: String) {}
