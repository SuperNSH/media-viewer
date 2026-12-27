#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    panel::run();
}

#[cfg(target_os = "macos")]
mod panel {
    use std::{
        path::PathBuf,
        sync::{Mutex, PoisonError, mpsc},
        thread,
        time::{Duration, Instant},
    };

    use block2::RcBlock;
    use nsh_media_viewer::{MediaViewer, ShowParams, ViewerStatus};
    use objc2::{
        MainThreadMarker, MainThreadOnly, msg_send,
        rc::Retained,
        runtime::{AnyClass, AnyObject},
    };
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSWindow,
        NSWindowStyleMask,
    };
    use objc2_foundation::{NSOperationQueue, NSPoint, NSRect, NSSize, NSString};

    const PATIENCE: Duration = Duration::from_secs(15);
    const ESCAPE_KEY: u16 = 53;
    const KEY_DOWN: usize = 10;

    type Answer = Result<ViewerStatus, String>;

    struct Seen {
        visible: bool,
        controller: String,
        has_source: bool,
        index: isize,
    }

    fn on_main<R: Send + 'static>(work: impl FnOnce(MainThreadMarker) -> R + Send + 'static) -> R {
        let (send, receive) = mpsc::channel();
        let work = Mutex::new(Some(work));
        let block: RcBlock<dyn Fn()> = RcBlock::new(move || {
            let work = work.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(work) = work {
                // SAFETY: the main operation queue runs its blocks on the main thread.
                let _ = send.send(work(unsafe { MainThreadMarker::new_unchecked() }));
            }
        });
        // SAFETY: the block only touches Send state it owns.
        unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
        receive
            .recv_timeout(PATIENCE)
            .expect("the main thread did not answer")
    }

    fn shared_panel() -> Retained<AnyObject> {
        let class = AnyClass::get(c"QLPreviewPanel").expect("Quick Look is linked");
        // SAFETY: a class method of QLPreviewPanel, called on the main thread.
        unsafe { msg_send![class, sharedPreviewPanel] }
    }

    fn look() -> Seen {
        on_main(|_| {
            let panel = shared_panel();
            // SAFETY: documented QLPreviewPanel and NSWindow accessors, on the main thread.
            unsafe {
                let visible: bool = msg_send![&*panel, isVisible];
                let controller: Option<Retained<AnyObject>> = msg_send![&*panel, currentController];
                let source: Option<Retained<AnyObject>> = msg_send![&*panel, dataSource];
                let index: isize = msg_send![&*panel, currentPreviewItemIndex];
                Seen {
                    visible,
                    controller: controller.map_or_else(String::new, |controller| {
                        controller.class().name().to_string_lossy().into_owned()
                    }),
                    has_source: source.is_some(),
                    index,
                }
            }
        })
    }

    fn show(files: Vec<String>, index: usize) -> mpsc::Receiver<Answer> {
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .unwrap();
            let answer = runtime.block_on(MediaViewer::new().show(ShowParams { files, index }));
            let _ = send.send(
                answer
                    .map(|result| result.status)
                    .map_err(|error| error.code().to_owned()),
            );
        });
        receive
    }

    fn wait_until_visible() -> bool {
        let asked = Instant::now();
        while asked.elapsed() < PATIENCE {
            if look().visible {
                thread::sleep(Duration::from_millis(700));
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    }

    fn close() {
        on_main(|_| {
            // SAFETY: closing the shared panel on the main thread.
            unsafe {
                let _: () = msg_send![&*shared_panel(), close];
            }
        });
    }

    fn order_out() {
        on_main(|_| {
            // SAFETY: a nil sender is valid, on the main thread.
            unsafe {
                let _: () = msg_send![&*shared_panel(), orderOut: None::<&AnyObject>];
            }
        });
    }

    fn escape() {
        on_main(|_| {
            let panel = shared_panel();
            let events = AnyClass::get(c"NSEvent").expect("AppKit is linked");
            let escape = NSString::from_str("\u{1b}");
            // SAFETY: the documented key event constructor and NSWindow sendEvent:, on the main thread.
            unsafe {
                let window: isize = msg_send![&*panel, windowNumber];
                let event: Option<Retained<AnyObject>> = msg_send![
                    events,
                    keyEventWithType: KEY_DOWN,
                    location: NSPoint::new(0.0, 0.0),
                    modifierFlags: 0usize,
                    timestamp: 0.0f64,
                    windowNumber: window,
                    context: None::<&AnyObject>,
                    characters: &*escape,
                    charactersIgnoringModifiers: &*escape,
                    isARepeat: false,
                    keyCode: ESCAPE_KEY
                ];
                let event = event.expect("a key event");
                let _: () = msg_send![&*panel, sendEvent: &*event];
            }
        });
    }

    fn files() -> Vec<String> {
        let dir: PathBuf =
            std::env::temp_dir().join(format!("nsh-media-viewer-panel-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        ["one.txt", "two.txt"]
            .iter()
            .map(|name| {
                let path = dir.join(name);
                std::fs::write(&path, name).unwrap();
                path.to_str().unwrap().to_owned()
            })
            .collect()
    }

    fn scenarios(window_key: impl Fn()) -> Vec<String> {
        let mut failures = Vec::new();
        let files = files();
        let dismissals: [(&str, fn()); 3] = [
            ("close", close),
            ("order out", order_out),
            ("escape", escape),
        ];
        for (name, dismiss) in dismissals {
            let answer = show(files.clone(), 1);
            if !wait_until_visible() {
                failures.push(format!(
                    "{name}: the panel never showed, answer {:?}",
                    answer.try_recv()
                ));
                continue;
            }
            for moment in ["after showing", "after the app window took the keyboard"] {
                let seen = look();
                if !seen.controller.contains("NSHMediaViewer") {
                    failures.push(format!(
                        "{name}: {moment}, the panel's controller is {:?}",
                        seen.controller
                    ));
                }
                if !seen.has_source || seen.index != 1 {
                    failures.push(format!(
                        "{name}: {moment}, data source {} at index {}",
                        seen.has_source, seen.index
                    ));
                }
                window_key();
                thread::sleep(Duration::from_millis(700));
            }
            dismiss();
            match answer.recv_timeout(PATIENCE) {
                Ok(Ok(ViewerStatus::Closed)) => println!("{name}: closed"),
                other => failures.push(format!("{name}: the show answered {other:?}")),
            }
            thread::sleep(Duration::from_millis(700));
        }
        failures
    }

    pub fn run() {
        let mtm = MainThreadMarker::new().expect("main is the main thread");
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let frame = NSRect::new(NSPoint::new(80.0, 80.0), NSSize::new(320.0, 240.0));
        // SAFETY: a titled, buffered window made on the main thread and kept for the whole run.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                NSWindowStyleMask::Titled,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.makeKeyAndOrderFront(None);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        let number = window.windowNumber();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(1));
            let window_key = move || {
                on_main(move |mtm| {
                    let app = NSApplication::sharedApplication(mtm);
                    if let Some(window) = app.windowWithWindowNumber(number) {
                        window.makeKeyAndOrderFront(None);
                    }
                });
            };
            let failures = scenarios(window_key);
            for failure in &failures {
                eprintln!("FAILED {failure}");
            }
            std::process::exit(i32::from(!failures.is_empty()));
        });
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(150));
            eprintln!("FAILED the panel test did not finish");
            std::process::exit(2);
        });
        app.run();
    }
}
