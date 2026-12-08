use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

use multipart::server::Multipart;
use serde::Serialize;
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

use crate::i18n::{self, I18n, Lang};
use crate::model::{self, MAX_UPLOAD_BYTES, ShareItem, ShareKind, SharedModel};
use crate::paths;

const INDEX_HTML: &str = include_str!("../assets/web/index.html");
const STYLE_CSS: &str = include_str!("../assets/web/style.css");
const APP_JS: &str = include_str!("../assets/web/app.js");
const ICON_SVG: &str =
    include_str!("../assets/icons/scalable/apps/io.github.nebugodanesser.Transmitter.svg");

const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_TEXT_FORM_BYTES: u64 = 512 * 1024;

const FILE_ICON: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>"#;
const TEXT_ICON: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 6h16"/><path d="M4 11h16"/><path d="M4 16h10"/><path d="M4 21h7"/></svg>"#;
const EMPTY_ICON: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/><path d="M12 15V3"/></svg>"#;

#[derive(Debug, Clone)]
pub enum ServerEvent {
    FileReceived {
        name: String,
    },
    TextReceived {
        text: String,
        ack: Arc<ClipboardAck>,
    },
    UploadError(String),
    TextError(String),
}

/// Lets the HTTP worker wait until the GTK side has actually put the text on
/// the clipboard. The browser otherwise reports success up to one event-poll
/// interval before the clipboard changes, so a quick paste can still produce
/// the previous clipboard contents.
#[derive(Debug, Default)]
pub struct ClipboardAck {
    done: Mutex<bool>,
    condvar: Condvar,
}

impl ClipboardAck {
    pub fn complete(&self) {
        let mut done = self
            .done
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *done = true;
        self.condvar.notify_all();
    }

    pub fn wait(&self, timeout: Duration) -> bool {
        let done = self
            .done
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (done, _) = self
            .condvar
            .wait_timeout_while(done, timeout, |done| !*done)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *done
    }
}

pub struct ServerState {
    model: SharedModel,
    events: Mutex<Vec<ServerEvent>>,
    upload_limit: u64,
    clipboard_consumer: AtomicBool,
}

pub struct ServerHandle {
    pub port: u16,
    state: Arc<ServerState>,
    server: Arc<Server>,
}

impl ServerHandle {
    pub fn start(model: SharedModel, network_interface: &str) -> io::Result<Self> {
        let server =
            Server::http("0.0.0.0:0").map_err(|error| io::Error::other(error.to_string()))?;
        let port = server
            .server_addr()
            .to_ip()
            .map(|address| address.port())
            .ok_or_else(|| io::Error::other("the server did not bind to an IP address"))?;

        let token = model::lock(&model).token.clone();
        let url = format!(
            "http://{}:{}/t/{}/",
            paths::lan_ipv4_for(network_interface),
            port,
            token
        );
        model::lock(&model).set_base_url(url.clone());

        let state = Arc::new(ServerState {
            model,
            events: Mutex::new(Vec::new()),
            upload_limit: MAX_UPLOAD_BYTES,
            clipboard_consumer: AtomicBool::new(false),
        });
        let server = Arc::new(server);

        for index in 0..4 {
            let server = server.clone();
            let state = state.clone();
            thread::Builder::new()
                .name(format!("transmitter-http-{index}"))
                .spawn(move || {
                    loop {
                        match server.recv() {
                            Ok(request) => handle_request(request, &state),
                            Err(error) => {
                                if !error.to_string().is_empty() {
                                    eprintln!("transmitter: http server stopped: {error}");
                                }
                                break;
                            }
                        }
                    }
                })
                .ok();
        }

        Ok(Self {
            port,
            state,
            server,
        })
    }

    /// Called by the GTK window once it starts consuming server events.
    pub fn set_clipboard_consumer(&self) {
        self.state.clipboard_consumer.store(true, Ordering::Relaxed);
    }

    pub fn drain_events(&self) -> Vec<ServerEvent> {
        let mut events = self
            .state
            .events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *events)
    }

    pub fn stop(&self) {
        self.server.unblock();
    }
}

fn handle_request(request: Request, state: &Arc<ServerState>) {
    let method = request.method().clone();
    let raw_url = request.url().to_string();
    let (path, query) = raw_url.split_once('?').unwrap_or((&raw_url, ""));
    let json = query.split('&').any(|part| part == "json=1");
    let lang = request_lang(&request);

    let token = model::lock(&state.model).token.clone();
    let prefix = format!("/t/{token}");
    let rest = if path == prefix {
        send_redirect(request, &format!("{prefix}/"), StatusCode(308));
        return;
    } else if let Some(rest) = path.strip_prefix(&format!("{prefix}/")) {
        rest.trim_end_matches('/')
    } else {
        send_error(request, 404, "Not found");
        return;
    };

    if method == Method::Get {
        match rest {
            "" | "index.html" => {
                let html = render_index(state, lang);
                respond_data(
                    request,
                    StatusCode(200),
                    "text/html; charset=utf-8",
                    html.into_bytes(),
                    security_headers(),
                );
            }
            "style.css" => respond_data(
                request,
                StatusCode(200),
                "text/css; charset=utf-8",
                STYLE_CSS.as_bytes().to_vec(),
                vec![header("Cache-Control", "no-store")],
            ),
            "app.js" => respond_data(
                request,
                StatusCode(200),
                "text/javascript; charset=utf-8",
                APP_JS.as_bytes().to_vec(),
                vec![header("Cache-Control", "no-store")],
            ),
            "favicon.svg" => respond_data(
                request,
                StatusCode(200),
                "image/svg+xml",
                ICON_SVG.as_bytes().to_vec(),
                vec![header("Cache-Control", "no-store")],
            ),
            "api/items" => handle_api_items(request, state, lang),
            other if other.starts_with("download/") => {
                let id = other["download/".len()..].parse::<u64>().ok();
                match id {
                    Some(id) => handle_download(request, state, id),
                    None => send_error(request, 404, "Not found"),
                }
            }
            _ => send_error(request, 404, "Not found"),
        }
        return;
    }

    if method == Method::Post {
        match rest {
            "upload" => handle_upload(request, state, json),
            "text" => handle_text(request, state, json),
            _ => send_error(request, 404, "Not found"),
        }
        return;
    }

    send_error(request, 405, "Method not allowed");
}

fn request_lang(request: &Request) -> Lang {
    let header = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Accept-Language"))
        .map(|header| header.value.to_string())
        .unwrap_or_default();
    i18n::detect_accept_language(&header)
}

fn render_index(state: &Arc<ServerState>, lang: Lang) -> String {
    let i18n = I18n::load_for(lang);
    let items = {
        let model = model::lock(&state.model);
        model.items.clone()
    };

    let items_html = if items.is_empty() {
        empty_items_html(&i18n)
    } else {
        items
            .iter()
            .map(|item| render_item(item, &i18n))
            .collect::<String>()
    };

    let config = WebConfig {
        copied: i18n.t("web_copied"),
        copy_failed: i18n.t("web_copy_failed"),
        upload_error: i18n.t("web_upload_error"),
        upload_done: i18n.t("web_upload_done"),
        uploading: i18n.t("web_uploading"),
        too_large: i18n.t("web_upload_too_large"),
        text_empty: i18n.t("web_text_empty"),
        sent: i18n.t("web_sent"),
        send_error: i18n.t("web_send_error"),
        file: i18n.t("web_file"),
        text: i18n.t("web_text"),
        download: i18n.t("web_download"),
        copy_text: i18n.t("web_copy_text"),
        empty: i18n.t("web_shared_empty"),
    };
    let config_json = serde_json::to_string(&config)
        .unwrap_or_else(|_| "{}".to_string())
        .replace('<', "\\u003c");

    let mut html = INDEX_HTML.to_string();
    let replacements = [
        ("{{LANG}}", lang.code().replace('_', "-")),
        ("{{TITLE}}", i18n.t("web_title")),
        ("{{TAGLINE}}", i18n.t("web_tagline")),
        ("{{CONNECTED}}", i18n.t("web_connected")),
        ("{{SHARED_TITLE}}", i18n.t("web_shared_title")),
        ("{{SEND_TITLE}}", i18n.t("web_send_title")),
        ("{{UPLOAD_TITLE}}", i18n.t("web_upload_title")),
        ("{{UPLOAD_HINT}}", i18n.t("web_upload_hint")),
        ("{{CHOOSE_FILES}}", i18n.t("web_choose_files")),
        ("{{TEXT_TITLE}}", i18n.t("web_text_title")),
        ("{{TEXT_PLACEHOLDER}}", i18n.t("web_text_placeholder")),
        ("{{SEND}}", i18n.t("web_send")),
        ("{{SAVED_HINT}}", i18n.t("web_saved_hint")),
        ("{{FOOTER}}", i18n.t("web_footer")),
        ("{{NO_JS}}", i18n.t("web_no_js")),
    ];
    for (placeholder, value) in replacements {
        html = html.replace(placeholder, &html_escape(&value));
    }
    html = html.replace("{{MAX_BYTES}}", &state.upload_limit.to_string());
    html = html.replace("{{CONFIG}}", &config_json);
    // User-provided text is inserted last, so placeholders inside it are not
    // interpreted as template markers.
    html = html.replace("{{ITEMS}}", &items_html);
    html
}

fn render_item(item: &ShareItem, i18n: &I18n) -> String {
    let name = item.display_name(&i18n.t("web_text"));
    let name = html_escape(&name);
    let size = format_size(item.size().unwrap_or(0));
    let (kind, icon) = if item.is_file() {
        (i18n.t("web_file"), FILE_ICON)
    } else {
        (i18n.t("web_text"), TEXT_ICON)
    };
    let meta = format!(
        r#"<div class="item-meta">{} · {}</div>"#,
        html_escape(&kind),
        size
    );

    let (extra, action) = match &item.kind {
        ShareKind::File { .. } => (
            String::new(),
            format!(
                r#"<a class="button secondary small" href="download/{}" download>{}</a>"#,
                item.id,
                html_escape(&i18n.t("web_download"))
            ),
        ),
        ShareKind::Text { text } => (
            format!(
                r#"<pre class="item-text" id="text-{}">{}</pre>"#,
                item.id,
                html_escape(text)
            ),
            format!(
                r#"<button type="button" class="button secondary small" data-copy-target="text-{}">{}</button>"#,
                item.id,
                html_escape(&i18n.t("web_copy_text"))
            ),
        ),
    };

    format!(
        r#"<div class="item" data-id="{id}"><div class="item-icon">{icon}</div><div class="item-body"><div class="item-name" title="{name}">{name}</div>{meta}{extra}</div><div class="item-action">{action}</div></div>"#,
        id = item.id,
        icon = icon,
        name = name,
        meta = meta,
        extra = extra,
        action = action,
    )
}

fn empty_items_html(i18n: &I18n) -> String {
    format!(
        r#"<div class="empty"><span>{icon}</span><span>{text}</span></div>"#,
        icon = EMPTY_ICON,
        text = html_escape(&i18n.t("web_shared_empty"))
    )
}

#[derive(Serialize)]
struct WebConfig {
    copied: String,
    copy_failed: String,
    upload_error: String,
    upload_done: String,
    uploading: String,
    too_large: String,
    text_empty: String,
    sent: String,
    send_error: String,
    file: String,
    text: String,
    download: String,
    copy_text: String,
    empty: String,
}

#[derive(Serialize)]
struct ApiItem {
    id: u64,
    kind: &'static str,
    name: String,
    size: u64,
    size_label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

#[derive(Serialize)]
struct ApiItems {
    items: Vec<ApiItem>,
}

#[derive(Serialize)]
struct ApiOk {
    ok: bool,
}

#[derive(Serialize)]
struct ApiUploadOk {
    ok: bool,
    files: Vec<String>,
}

#[derive(Serialize)]
struct ApiError {
    ok: bool,
    error: String,
}

fn handle_api_items(request: Request, state: &Arc<ServerState>, lang: Lang) {
    let i18n = I18n::load_for(lang);
    let items = {
        let model = model::lock(&state.model);
        model
            .items
            .iter()
            .map(|item| ApiItem {
                id: item.id,
                kind: if item.is_file() { "file" } else { "text" },
                name: item.display_name(&i18n.t("web_text")),
                size: item.size().unwrap_or(0),
                size_label: format_size(item.size().unwrap_or(0)),
                text: match &item.kind {
                    ShareKind::Text { text } => Some(text.clone()),
                    ShareKind::File { .. } => None,
                },
            })
            .collect()
    };
    respond_json(request, 200, &ApiItems { items });
}

fn handle_download(request: Request, state: &Arc<ServerState>, id: u64) {
    let item = {
        let model = model::lock(&state.model);
        model.find_item(id).cloned()
    };
    let Some(item) = item else {
        send_error(request, 404, "Not found");
        return;
    };
    let ShareKind::File { path, .. } = item.kind else {
        send_error(request, 404, "Not found");
        return;
    };

    let file = match File::open(&path) {
        Ok(file) => file,
        Err(_) => {
            send_error(request, 404, "Not found");
            return;
        }
    };
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let disposition = content_disposition(&name);
    let response = Response::from_file(file)
        .with_header(header("Content-Type", "application/octet-stream"))
        .with_header(header("Content-Disposition", &disposition))
        .with_header(header("X-Content-Type-Options", "nosniff"))
        .with_header(header("Cache-Control", "no-store"));
    let _ = request.respond(response);
}

fn handle_upload(mut request: Request, state: &Arc<ServerState>, json: bool) {
    let content_type = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Content-Type"))
        .map(|header| header.value.to_string())
        .unwrap_or_default();
    let boundary = content_type
        .split(';')
        .find_map(|part| part.trim().strip_prefix("boundary="))
        .map(|value| value.trim_matches('"').to_string());

    let Some(boundary) = boundary else {
        upload_error(
            state,
            request,
            json,
            "Missing multipart boundary".to_string(),
        );
        return;
    };

    let mut saved: Vec<(PathBuf, u64)> = Vec::new();
    let mut error: Option<String> = None;

    {
        let reader = request.as_reader();
        let mut multipart = Multipart::with_body(reader, boundary);
        loop {
            match multipart.read_entry() {
                Ok(Some(mut field)) => {
                    if field.headers.name.as_ref() != "file" {
                        continue;
                    }
                    let filename = field
                        .headers
                        .filename
                        .clone()
                        .unwrap_or_else(|| "file".to_string());
                    match save_upload(state, &filename, &mut field.data) {
                        Ok(saved_file) => saved.push(saved_file),
                        Err(upload_error) => {
                            error = Some(upload_error.to_string());
                            break;
                        }
                    }
                }
                Ok(None) => break,
                Err(upload_error) => {
                    error = Some(upload_error.to_string());
                    break;
                }
            }
        }
    }

    let mut names = Vec::new();
    if !saved.is_empty() {
        let mut model = model::lock(&state.model);
        for (path, size) in &saved {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "file".to_string());
            model.add_received_file(path.clone(), *size);
            names.push(name);
        }
    }

    for name in &names {
        push_event(state, ServerEvent::FileReceived { name: name.clone() });
    }

    if let Some(error) = error {
        upload_error(state, request, json, error);
        return;
    }
    if names.is_empty() {
        upload_error(state, request, json, "No files were uploaded".to_string());
        return;
    }

    if json {
        respond_json(
            request,
            200,
            &ApiUploadOk {
                ok: true,
                files: names,
            },
        );
    } else {
        send_redirect(request, "./", StatusCode(303));
    }
}

fn upload_error(state: &Arc<ServerState>, request: Request, json: bool, error: String) {
    push_event(state, ServerEvent::UploadError(error.clone()));
    if json {
        respond_json(request, 400, &ApiError { ok: false, error });
    } else {
        send_error(request, 400, &format!("Upload failed: {error}"));
    }
}

fn save_upload<R: Read>(
    state: &Arc<ServerState>,
    filename: &str,
    reader: &mut R,
) -> io::Result<(PathBuf, u64)> {
    let dir = {
        let model = model::lock(&state.model);
        model.downloads_dir.clone()
    };
    fs::create_dir_all(&dir)?;

    for _ in 0..8 {
        let path = paths::unique_path(&dir, filename);
        let file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };

        let result = (|| -> io::Result<u64> {
            let mut file = file;
            let mut limited = reader.take(state.upload_limit + 1);
            let copied = io::copy(&mut limited, &mut file)?;
            if copied > state.upload_limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "the file is larger than the 2 GB limit",
                ));
            }
            file.flush()?;
            Ok(copied)
        })();

        match result {
            Ok(size) => return Ok((path, size)),
            Err(error) => {
                let _ = fs::remove_file(&path);
                return Err(error);
            }
        }
    }

    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not choose a unique file name",
    ))
}

fn handle_text(mut request: Request, state: &Arc<ServerState>, json: bool) {
    let body = {
        let reader = request.as_reader();
        read_limited(reader, MAX_TEXT_FORM_BYTES)
    };
    let body = match body {
        Ok(body) => body,
        Err(error) => {
            text_error(state, request, json, error.to_string());
            return;
        }
    };
    let body = String::from_utf8_lossy(&body);
    let Some(text) = form_field(&body, "text") else {
        text_error(state, request, json, "Missing text field".to_string());
        return;
    };
    let text = text.trim();
    if text.is_empty() {
        text_error(state, request, json, "The text is empty".to_string());
        return;
    }
    if text.len() > MAX_TEXT_BYTES {
        text_error(state, request, json, "The text is too long".to_string());
        return;
    }
    let text = text.to_string();
    {
        let mut model = model::lock(&state.model);
        model.add_received_text(text.clone());
    }
    let ack = Arc::new(ClipboardAck::default());
    push_event(
        state,
        ServerEvent::TextReceived {
            text,
            ack: ack.clone(),
        },
    );
    // Wait for the GTK main loop to claim the clipboard before telling the
    // phone that the text has been delivered. Tests and other headless
    // consumers do not register, so they never block here.
    if state.clipboard_consumer.load(Ordering::Relaxed) {
        ack.wait(Duration::from_secs(2));
    }

    if json {
        respond_json(request, 200, &ApiOk { ok: true });
    } else {
        send_redirect(request, "./", StatusCode(303));
    }
}

fn text_error(state: &Arc<ServerState>, request: Request, json: bool, error: String) {
    push_event(state, ServerEvent::TextError(error.clone()));
    if json {
        respond_json(request, 400, &ApiError { ok: false, error });
    } else {
        send_error(request, 400, &format!("Could not send the text: {error}"));
    }
}

fn read_limited(reader: &mut dyn Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut limited = reader.take(limit + 1);
    limited.read_to_end(&mut body)?;
    if body.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the request is too large",
        ));
    }
    Ok(body)
}

fn form_field(body: &str, key: &str) -> Option<String> {
    for pair in body.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if url_decode(name) == key {
            return Some(url_decode(value));
        }
    }
    None
}

fn url_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                output.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                match (hex_value(bytes[index + 1]), hex_value(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        output.push(high * 16 + low);
                        index += 3;
                    }
                    _ => {
                        output.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                output.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{} KB", trim_decimal(bytes as f64 / KB))
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{} MB", trim_decimal(bytes as f64 / MB))
    } else {
        format!("{} GB", trim_decimal(bytes as f64 / GB))
    }
}

fn trim_decimal(value: f64) -> String {
    let text = format!("{value:.1}");
    text.trim_end_matches(".0").to_string()
}

fn content_disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|character| {
            if character.is_ascii()
                && character != '"'
                && character != '\\'
                && !character.is_control()
            {
                character
            } else {
                '_'
            }
        })
        .collect();
    let ascii = if ascii.trim().is_empty() {
        "file".to_string()
    } else {
        ascii
    };
    format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        ascii,
        percent_encode(name)
    )
}

fn percent_encode(value: &str) -> String {
    let mut output = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            output.push(*byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

fn html_escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            other => output.push(other),
        }
    }
    output
}

fn push_event(state: &Arc<ServerState>, event: ServerEvent) {
    let mut events = state
        .events
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    events.push(event);
}

fn security_headers() -> Vec<Header> {
    vec![
        header("Cache-Control", "no-store"),
        header(
            "Content-Security-Policy",
            "default-src 'self'; style-src 'self'; script-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
        ),
        header("X-Content-Type-Options", "nosniff"),
        header("X-Frame-Options", "DENY"),
        header("Referrer-Policy", "no-referrer"),
    ]
}

fn respond_data(
    request: Request,
    status: StatusCode,
    content_type: &'static str,
    body: Vec<u8>,
    extra_headers: Vec<Header>,
) {
    let mut response = Response::from_data(body)
        .with_status_code(status)
        .with_header(header("Content-Type", content_type));
    for extra in extra_headers {
        response = response.with_header(extra);
    }
    let _ = request.respond(response);
}

fn respond_json<T: Serialize>(request: Request, status: u16, value: &T) {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{\"ok\":false}".to_vec());
    respond_data(
        request,
        StatusCode(status),
        "application/json; charset=utf-8",
        body,
        vec![
            header("Cache-Control", "no-store"),
            header("X-Content-Type-Options", "nosniff"),
        ],
    );
}

fn send_error(request: Request, status: u16, message: &str) {
    respond_data(
        request,
        StatusCode(status),
        "text/plain; charset=utf-8",
        message.as_bytes().to_vec(),
        vec![
            header("Cache-Control", "no-store"),
            header("X-Content-Type-Options", "nosniff"),
        ],
    );
}

fn send_redirect(request: Request, location: &str, status: StatusCode) {
    let response = Response::empty(status)
        .with_header(header("Location", location))
        .with_header(header("Cache-Control", "no-store"));
    let _ = request.respond(response);
}

fn header(name: &'static str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid HTTP header")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use std::io::Write;
    use std::net::TcpStream;
    use std::time::Duration;

    #[test]
    fn sizes_are_human_readable() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5 MB");
        assert_eq!(format_size(2 * 1024 * 1024 * 1024), "2 GB");
    }

    #[test]
    fn content_disposition_handles_unicode() {
        let value = content_disposition("фото 1.jpg");
        assert!(value.starts_with("attachment; filename=\""));
        assert!(value.contains("filename*=UTF-8''"));
        assert!(value.contains("%D1%84"));
    }

    #[test]
    fn form_values_are_decoded() {
        assert_eq!(url_decode("hello+world%21"), "hello world!");
        assert_eq!(url_decode("%D0%BF%D1%80%D0%B8%D0%B2%D0%B5%D1%82"), "привет");
        assert_eq!(
            form_field("a=1&text=hello+world", "text").unwrap(),
            "hello world"
        );
        assert!(form_field("a=1", "text").is_none());
    }

    #[test]
    fn html_is_escaped() {
        assert_eq!(
            html_escape("<script>&\"'"),
            "&lt;script&gt;&amp;&quot;&#39;"
        );
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("transmitter-server-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn http_request(
        port: u16,
        method: &str,
        path: &str,
        content_type: Option<&str>,
        body: &[u8],
    ) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request =
            format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
        if let Some(content_type) = content_type {
            request.push_str(&format!("Content-Type: {content_type}\r\n"));
        }
        request.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
        stream.write_all(request.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        let response = String::from_utf8_lossy(&response).into_owned();
        let status = response
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        let body = response
            .split_once("\r\n\r\n")
            .map(|(_, body)| body.to_string())
            .unwrap_or_default();
        (status, body)
    }

    #[test]
    fn clipboard_ack_reports_completion() {
        let ack = ClipboardAck::default();
        assert!(!ack.wait(Duration::from_millis(10)));
        ack.complete();
        assert!(ack.wait(Duration::from_millis(10)));
    }

    #[test]
    fn server_serves_the_page_and_receives_text() {
        let dir = temp_dir("text");
        let model = Model::shared("testtoken".into(), dir.clone());
        let handle = ServerHandle::start(model.clone(), "auto").unwrap();
        let base = format!("/t/testtoken/");

        let (status, page) = http_request(handle.port, "GET", &base, None, b"");
        assert_eq!(status, 200);
        assert!(page.contains("Transmitter"));
        assert!(page.contains("Nothing has been shared yet."));

        let (status, response) = http_request(
            handle.port,
            "POST",
            &format!("{base}text?json=1"),
            Some("application/x-www-form-urlencoded"),
            b"text=hello+from+the+phone",
        );
        assert_eq!(status, 200);
        assert!(response.contains("\"ok\":true"));

        let events = handle.drain_events();
        assert!(events.iter().any(
            |event| matches!(event, ServerEvent::TextReceived { text, .. } if text == "hello from the phone")
        ));
        let model = model::lock(&model);
        assert!(matches!(
            &model.received[0].kind,
            model::ReceivedKind::Text { text } if text == "hello from the phone"
        ));
        drop(model);

        handle.stop();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn server_receives_a_multipart_file() {
        let dir = temp_dir("upload");
        let model = Model::shared("uploadtoken".into(), dir.clone());
        let handle = ServerHandle::start(model.clone(), "auto").unwrap();
        let boundary = "----transmitter-test";
        let body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"hello.txt\"\r\nContent-Type: text/plain\r\n\r\nhello world\r\n--{boundary}--\r\n"
        );
        let (status, response) = http_request(
            handle.port,
            "POST",
            "/t/uploadtoken/upload?json=1",
            Some(&format!("multipart/form-data; boundary={boundary}")),
            body.as_bytes(),
        );
        assert_eq!(status, 200, "{response}");
        assert!(response.contains("\"ok\":true"));
        let saved_path = dir.join("hello.txt");
        assert_eq!(fs::read_to_string(&saved_path).unwrap(), "hello world");

        let events = handle.drain_events();
        assert!(events.iter().any(
            |event| matches!(event, ServerEvent::FileReceived { name, .. } if name == "hello.txt")
        ));
        let model = model::lock(&model);
        assert!(matches!(
            &model.received[0].kind,
            model::ReceivedKind::File { path, size } if path == &saved_path && *size == 11
        ));
        drop(model);

        handle.stop();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_token_is_not_served() {
        let dir = temp_dir("token");
        let model = Model::shared("righttoken".into(), dir.clone());
        let handle = ServerHandle::start(model, "auto").unwrap();
        let (status, _) = http_request(handle.port, "GET", "/t/wrongtoken/", None, b"");
        assert_eq!(status, 404);
        handle.stop();
        let _ = fs::remove_dir_all(&dir);
    }
}
