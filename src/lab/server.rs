//! Loopback HTTP: access token, static assets and a small request pool.
//!
//! The terminal prints `http://127.0.0.1:PORT/?token=…`. The page is served
//! only with that token (or the HttpOnly cookie set from it), and API calls
//! must carry the token in a header from the exact origin. Requests run on a
//! few threads; notebook state uses short locks and each session its own, so
//! a long cell does not block browsing, saving or Interrupt.
use super::{paths::entropy, Lab, Result, Shared, MAX_SOURCE};
use std::{
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const BODY_LIMIT: usize = 7 * MAX_SOURCE;
const THREADS: usize = 4;
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

struct Access {
    host: String,
    origin: String,
    token: String,
    cookie: String,
}

impl Access {
    fn page_allowed(&self, req: &Request) -> bool {
        let query_token = req
            .url()
            .split_once('?')
            .into_iter()
            .flat_map(|(_, query)| query.split('&'))
            .find_map(|pair| pair.strip_prefix("token="));
        query_token == Some(self.token.as_str())
            || header(req, "Cookie").is_some_and(|cookies| {
                cookies.split(';').any(|c| {
                    c.trim()
                        .strip_prefix(&self.cookie)
                        .and_then(|rest| rest.strip_prefix('='))
                        == Some(self.token.as_str())
                })
            })
    }

    fn api_allowed(&self, req: &Request) -> bool {
        req.method() == &Method::Post
            && req.url() == "/api"
            && header(req, "Origin").as_deref() == Some(&self.origin)
            && header(req, "X-Rnb-Token").as_deref() == Some(&self.token)
            && header(req, "Content-Type").as_deref() == Some("application/json")
    }
}

fn header(req: &Request, key: &str) -> Option<String> {
    let mut found = req
        .headers()
        .iter()
        .filter(|h| h.field.as_str().as_str().eq_ignore_ascii_case(key));
    let value = found.next()?.value.as_str().to_owned();
    // A repeated security header is ambiguous; treat it as absent.
    found.next().is_none().then_some(value)
}

fn respond(req: Request, status: u16, mime: &str, payload: String, extra: &[(&str, &str)]) {
    let mut response = Response::from_string(payload).with_status_code(StatusCode(status));
    let base = [
        ("Content-Type", mime),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Content-Security-Policy", CSP),
    ];
    for (k, v) in base.iter().chain(extra) {
        response.add_header(Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("valid header"));
    }
    let _ = req.respond(response);
}

fn json_error(req: Request, code: u16, error: &str) {
    respond(
        req,
        code,
        "application/json; charset=utf-8",
        serde_json::json!({"ok":false,"error":error}).to_string(),
        &[],
    );
}

fn asset(path: &str) -> Option<(&'static str, &'static str)> {
    let js = "text/javascript; charset=utf-8";
    Some(match path {
        "/lab.js" => (js, include_str!("../../lab_static/lab.js")),
        "/editor.mjs" => (js, include_str!("../../lab_static/editor.mjs")),
        "/render.mjs" => (js, include_str!("../../lab_static/render.mjs")),
        "/menus.mjs" => (js, include_str!("../../lab_static/menus.mjs")),
        "/lab.css" => (
            "text/css; charset=utf-8",
            include_str!("../../lab_static/lab.css"),
        ),
        _ => return None,
    })
}

fn handle(shared: &Shared, access: &Access, mut req: Request) {
    if header(&req, "Host").as_deref() != Some(&access.host) {
        json_error(
            req,
            403,
            "Use the exact loopback address shown in the terminal.",
        );
        return;
    }
    if req.method() == &Method::Get {
        let path = req.url().split('?').next().unwrap_or("").to_owned();
        if let Some((mime, body)) = asset(&path) {
            respond(req, 200, mime, body.into(), &[]);
        } else if path == "/theme.css" {
            let css = super::theme::css(&shared.lab().theme);
            respond(req, 200, "text/css; charset=utf-8", css, &[]);
        } else if path != "/" {
            json_error(req, 404, "File not found.");
        } else if access.page_allowed(&req) {
            let page = include_str!("../../lab_static/index.html")
                .replace("{{TOKEN}}", &access.token)
                .replace("{{VERSION}}", env!("CARGO_PKG_VERSION"));
            let cookie = format!(
                "{}={}; HttpOnly; SameSite=Strict; Path=/",
                access.cookie, access.token
            );
            respond(
                req,
                200,
                "text/html; charset=utf-8",
                page,
                &[("Set-Cookie", &cookie)],
            );
        } else {
            respond(
                req,
                403,
                "text/plain; charset=utf-8",
                "Open Workbench Lab with the link printed in its terminal; it includes an access token.".into(),
                &[],
            );
        }
        return;
    }
    if !access.api_allowed(&req) {
        json_error(req, 403, "Open Workbench Lab from its local address.");
        return;
    }
    if req.body_length().is_none_or(|n| n > BODY_LIMIT || n == 0) {
        json_error(req, 400, "Invalid request size.");
        return;
    }
    let mut body = Vec::new();
    if req
        .as_reader()
        .take(BODY_LIMIT as u64 + 1)
        .read_to_end(&mut body)
        .is_err()
        || body.len() > BODY_LIMIT
    {
        json_error(req, 400, "Could not read the request body.");
        return;
    }
    let answer = serde_json::from_slice(&body)
        .map_err(|_| "Invalid JSON.".to_owned())
        .and_then(|v| super::api(shared, v));
    match answer {
        Ok(state) => respond(
            req,
            200,
            "application/json; charset=utf-8",
            state.to_string(),
            &[],
        ),
        Err(error) => json_error(req, 400, &error),
    }
}

pub(super) fn run(lab: Lab, port: u16) -> Result<()> {
    let server =
        Server::http(("127.0.0.1", port)).map_err(|e| format!("Starting local server: {e}"))?;
    let address = server.server_addr().to_ip().ok_or("No loopback address")?;
    let token = entropy()?;
    let access = Arc::new(Access {
        host: address.to_string(),
        origin: format!("http://{address}"),
        cookie: format!("workbench_{}", address.port()),
        token,
    });
    println!(
        "Open {}/?token={} · Workbench Lab. Only run notebooks and kernels you trust.",
        access.origin, access.token
    );
    let shared = Arc::new(Shared {
        lab: Mutex::new(lab),
        running: Mutex::default(),
    });
    // Let sessions release private worker directories on ordinary shutdown.
    let stopping = Arc::new(AtomicBool::new(false));
    let signal = stopping.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::SeqCst))
        .map_err(|e| format!("Could not install the local shutdown handler: {e}"))?;
    let server = Arc::new(server);
    let workers: Vec<_> = (0..THREADS)
        .map(|_| {
            let (server, shared, access, stopping) = (
                server.clone(),
                shared.clone(),
                access.clone(),
                stopping.clone(),
            );
            std::thread::spawn(move || {
                while !stopping.load(Ordering::SeqCst) {
                    match server.recv_timeout(Duration::from_millis(200)) {
                        Ok(Some(req)) => {
                            // A bug in one handler must not take the pool down.
                            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                handle(&shared, &access, req)
                            }));
                        }
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
            })
        })
        .collect();
    while !stopping.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
    }
    shared.interrupt_all();
    for worker in workers {
        let _ = worker.join();
    }
    Ok(())
}
