use std::{cell::RefCell, future::ready, path::Path};

use js_sys::{Array, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    Blob, BlobPropertyBag, Document, Element, Event, HtmlElement, KeyboardEvent, Url, Window,
};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::{ErrorKind, ViewerError},
    mime::{extension_of, static_mime},
    options::{DataFile, ShowDataParams, ShowParams},
    viewer::{ViewerResult, ViewerStatus},
};

pub(crate) struct NativeBackend;

const ROOT_ID: &str = "nsh-media-viewer";
const DETACHED_CHECK_MILLISECONDS: i32 = 250;
const CANNOT_SHOW: &str = "This browser cannot show this file.";
const ROOT_STYLE: &str = "position:fixed;inset:0;z-index:2147483647;display:flex;\
    flex-direction:column;background:#000;color:#fff;font:14px system-ui,sans-serif";
const BAR_STYLE: &str = "display:flex;gap:8px;align-items:center;padding:8px";
const BODY_STYLE: &str =
    "flex:1;min-height:0;display:flex;align-items:center;justify-content:center;overflow:hidden";
const FIT_STYLE: &str = "max-width:100%;max-height:100%";
const PAGE_STYLE: &str = "width:100%;height:100%;border:0;background:#fff";
const TEXT_STYLE: &str =
    "align-self:stretch;width:100%;margin:0;padding:16px;overflow:auto;white-space:pre-wrap";
const LINK_STYLE: &str = "color:inherit";

type Listener = Closure<dyn FnMut(Event)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Image,
    Video,
    Audio,
    Pdf,
    Text,
}

#[derive(Clone, Copy)]
enum Action {
    Close,
    Step(isize),
}

struct Shown {
    done: ShowDone,
    files: Vec<DataFile>,
    index: usize,
    first: usize,
    window: Window,
    document: Document,
    root: HtmlElement,
    title: Element,
    download: Element,
    body: Element,
    url: Option<String>,
    previous_focus: Option<HtmlElement>,
    interval: i32,
    keys: Listener,
    _clicks: Vec<Listener>,
    _check: Closure<dyn FnMut()>,
    content_failed: Option<Listener>,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

fn mime_of(name: &str) -> Option<&'static str> {
    static_mime(&extension_of(Path::new(name))?)
}

fn kind_of(name: &str) -> Option<(Kind, &'static str)> {
    let mime = mime_of(name)?;
    let kind = match mime.split_once('/')?.0 {
        "image" => Kind::Image,
        "video" => Kind::Video,
        "audio" => Kind::Audio,
        "text" => Kind::Text,
        _ if mime == "application/pdf" => Kind::Pdf,
        _ => return None,
    };
    Some((kind, mime))
}

fn shows_pdf(window: &Window) -> bool {
    Reflect::get(&window.navigator(), &JsValue::from_str("pdfViewerEnabled"))
        .ok()
        .and_then(|enabled| enabled.as_bool())
        != Some(false)
}

fn renderable(window: &Window, name: &str) -> Option<(Kind, &'static str)> {
    kind_of(name).filter(|(kind, _)| *kind != Kind::Pdf || shows_pdf(window))
}

fn create(document: &Document, tag: &str, style: &str) -> Result<HtmlElement, JsValue> {
    let element: HtmlElement = document.create_element(tag)?.dyn_into()?;
    element.style().set_css_text(style);
    Ok(element)
}

fn part(document: &Document, tag: &str, name: &str, style: &str) -> Result<HtmlElement, JsValue> {
    let element = create(document, tag, style)?;
    element.set_attribute("data-part", name)?;
    Ok(element)
}

fn button(
    document: &Document,
    name: &str,
    label: &str,
    action: Action,
) -> Result<(HtmlElement, Listener), JsValue> {
    let button = part(document, "button", name, "")?;
    button.set_attribute("type", "button")?;
    button.set_text_content(Some(label));
    let clicked = Listener::new(move |_| act(action));
    button.add_event_listener_with_callback("click", clicked.as_ref().unchecked_ref())?;
    Ok((button, clicked))
}

fn blob_url(data: &[u8], mime: &str) -> Result<String, JsValue> {
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    let blob = Blob::new_with_u8_array_sequence_and_options(
        &Array::of1(&Uint8Array::from(data)),
        &options,
    )?;
    Url::create_object_url_with_blob(&blob)
}

impl Shown {
    fn render(&mut self) -> Result<(), JsValue> {
        let file = &self.files[self.index];
        let title = if self.files.len() > 1 {
            format!("{} ({} of {})", file.name, self.index + 1, self.files.len())
        } else {
            file.name.clone()
        };
        self.title.set_text_content(Some(&title));
        self.root.set_attribute("aria-label", &title)?;
        self.body.set_text_content(None);
        self.content_failed = None;
        if let Some(url) = self.url.take() {
            Url::revoke_object_url(&url)?;
        }
        let mime = mime_of(&file.name).unwrap_or("application/octet-stream");
        let url = blob_url(&file.data, mime)?;
        self.download.set_attribute("href", &url)?;
        self.download.set_attribute("download", &file.name)?;
        self.download.set_text_content(Some("Download"));
        self.url = Some(url.clone());
        let Some((kind, _)) = renderable(&self.window, &file.name) else {
            let message = create(&self.document, "p", "")?;
            message.set_text_content(Some(CANNOT_SHOW));
            self.body.append_child(&message)?;
            return Ok(());
        };
        if kind == Kind::Text {
            let text = create(&self.document, "pre", TEXT_STYLE)?;
            text.set_text_content(Some(&String::from_utf8_lossy(&file.data)));
            self.body.append_child(&text)?;
            return Ok(());
        }
        let (tag, style) = match kind {
            Kind::Image => ("img", FIT_STYLE),
            Kind::Video => ("video", FIT_STYLE),
            Kind::Audio => ("audio", FIT_STYLE),
            _ => ("iframe", PAGE_STYLE),
        };
        let content = create(&self.document, tag, style)?;
        match kind {
            Kind::Image => content.set_attribute("alt", &file.name)?,
            Kind::Pdf => content.set_attribute("title", &file.name)?,
            _ => content.set_attribute("controls", "")?,
        }
        if kind != Kind::Pdf {
            let failed = Listener::new(content_failed);
            content.add_event_listener_with_callback("error", failed.as_ref().unchecked_ref())?;
            self.content_failed = Some(failed);
        }
        content.set_attribute("src", &url)?;
        self.body.append_child(&content)?;
        Ok(())
    }
}

fn content_failed(event: Event) {
    let unopened = SHOWN.with_borrow(|slot| {
        let shown = slot.as_ref()?;
        let current = shown.body.first_element_child()?;
        let target = event.target()?.dyn_into::<Element>().ok()?;
        if !current.is_same_node(Some(&target)) {
            return None;
        }
        if shown.index == shown.first {
            return Some(true);
        }
        shown.body.set_text_content(Some(CANNOT_SHOW));
        Some(false)
    });
    if unopened == Some(true) {
        finish(Err(ViewerError::new(ErrorKind::NoApp)));
    }
}

fn closed() -> Result<ViewerResult, ViewerError> {
    Ok(ViewerResult {
        status: ViewerStatus::Closed,
    })
}

fn act(action: Action) {
    match action {
        Action::Close => finish(closed()),
        Action::Step(by) => {
            let rendered = SHOWN.with_borrow_mut(|slot| {
                let Some(shown) = slot else {
                    return Ok(());
                };
                let count = shown.files.len() as isize;
                shown.index = (shown.index as isize + by).rem_euclid(count) as usize;
                shown.first = usize::MAX;
                shown.render()
            });
            if rendered.is_err() {
                finish(Err(ViewerError::new(ErrorKind::Failed)));
            }
        }
    }
}

fn key_pressed(event: Event) {
    let Ok(key) = event.dyn_into::<KeyboardEvent>() else {
        return;
    };
    let many = SHOWN.with_borrow(|slot| slot.as_ref().is_some_and(|shown| shown.files.len() > 1));
    let action = match key.key().as_str() {
        "Escape" => Action::Close,
        "ArrowLeft" if many => Action::Step(-1),
        "ArrowRight" if many => Action::Step(1),
        _ => return,
    };
    key.prevent_default();
    key.stop_propagation();
    act(action);
}

fn finish(answer: Result<ViewerResult, ViewerError>) {
    let Some(shown) = SHOWN.with_borrow_mut(Option::take) else {
        return;
    };
    shown.window.clear_interval_with_handle(shown.interval);
    let _ = shown.window.remove_event_listener_with_callback_and_bool(
        "keydown",
        shown.keys.as_ref().unchecked_ref(),
        true,
    );
    shown.root.remove();
    if let Some(url) = &shown.url {
        let _ = Url::revoke_object_url(url);
    }
    if let Some(element) = &shown.previous_focus {
        let _ = element.focus();
    }
    (shown.done)(answer);
}

fn check_attached() {
    let detached = SHOWN.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|shown| !shown.root.is_connected())
    });
    if detached {
        finish(closed());
    }
}

struct Page {
    window: Window,
    document: Document,
    body: HtmlElement,
}

fn page() -> Option<Page> {
    let window = web_sys::window()?;
    let document = window.document()?;
    let body = document.body()?;
    Some(Page {
        window,
        document,
        body,
    })
}

fn build(page: Page, params: ShowDataParams, done: ShowDone) -> Result<Shown, JsValue> {
    let Page {
        window,
        document,
        body: page_body,
    } = page;
    let previous_focus = document
        .active_element()
        .and_then(|element| element.dyn_into::<HtmlElement>().ok());
    let root = create(&document, "div", ROOT_STYLE)?;
    root.set_id(ROOT_ID);
    root.set_attribute("role", "dialog")?;
    root.set_attribute("aria-modal", "true")?;
    let bar = create(&document, "div", BAR_STYLE)?;
    let title = part(&document, "span", "title", "flex:1")?;
    bar.append_child(&title)?;
    let download = part(&document, "a", "download", LINK_STYLE)?;
    bar.append_child(&download)?;
    let many = params.files.len() > 1;
    let mut clicks = Vec::new();
    let mut close = None;
    for (name, label, action) in [
        ("previous", "Previous", Action::Step(-1)),
        ("next", "Next", Action::Step(1)),
        ("close", "Close", Action::Close),
    ] {
        if !many && name != "close" {
            continue;
        }
        let (element, clicked) = button(&document, name, label, action)?;
        bar.append_child(&element)?;
        clicks.push(clicked);
        close = Some(element);
    }
    let body = part(&document, "div", "body", BODY_STYLE)?;
    root.append_child(&bar)?;
    root.append_child(&body)?;
    page_body.append_child(&root)?;
    if let Some(close) = close {
        close.focus()?;
    }
    let keys = Listener::new(key_pressed);
    window.add_event_listener_with_callback_and_bool(
        "keydown",
        keys.as_ref().unchecked_ref(),
        true,
    )?;
    let check = Closure::<dyn FnMut()>::new(check_attached);
    let interval = window.set_interval_with_callback_and_timeout_and_arguments_0(
        check.as_ref().unchecked_ref(),
        DETACHED_CHECK_MILLISECONDS,
    )?;
    Ok(Shown {
        done,
        index: params.index,
        first: params.index,
        files: params.files,
        window,
        document,
        root,
        title: title.into(),
        download: download.into(),
        body: body.into(),
        url: None,
        previous_focus,
        interval,
        keys,
        _clicks: clicks,
        _check: check,
        content_failed: None,
    })
}

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(page().is_some())))
    }

    fn start_show(&self, _params: &ShowParams, _done: ShowDone) -> Result<(), ViewerError> {
        Err(ViewerError::new(ErrorKind::NotAvailable))
    }

    fn start_show_data(&self, params: &ShowDataParams, done: ShowDone) -> Result<(), ViewerError> {
        let page = page().ok_or_else(|| ViewerError::new(ErrorKind::NoWindow))?;
        if SHOWN.with_borrow(Option::is_some) {
            return Err(ViewerError::new(ErrorKind::InProgress));
        }
        let first = params
            .files
            .get(params.index)
            .ok_or_else(|| ViewerError::new(ErrorKind::InvalidArgument))?;
        if renderable(&page.window, &first.name).is_none() {
            return Err(ViewerError::new(ErrorKind::NoApp));
        }
        let failed = |_| ViewerError::new(ErrorKind::Failed);
        let shown = build(page, params.clone(), done).map_err(failed)?;
        SHOWN.with_borrow_mut(|slot| *slot = Some(shown));
        let rendered = SHOWN.with_borrow_mut(|slot| slot.as_mut().map(Shown::render));
        if matches!(rendered, Some(Err(_))) {
            finish(Err(ViewerError::new(ErrorKind::Failed)));
        }
        Ok(())
    }
}
