#![forbid(unsafe_code)]
pub mod compose;
pub mod contract;
pub mod discovery;
pub mod sources;

use axum::{
    extract::{Path, Request, State},
    http::{header, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{
        sse::{Event, KeepAlive, Sse},
        Html, IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use compose::Manifest;
use contract::{Viewer, API};
use futures_util::stream;
use serde_json::{json, Value};
use std::{
    convert::Infallible,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::sync::watch;

pub struct Config {
    pub home: PathBuf,
    pub viewer: Viewer,
    pub live: bool,
    pub interval: Duration,
    pub checkpoint: PathBuf,
}

struct App {
    started: Instant,
    count: AtomicU64,
    last: AtomicU64,
    rss_kb: AtomicU64,
    port: u16,
    snapshots: watch::Sender<Arc<Manifest>>,
    mode: watch::Sender<&'static str>,
    paused: AtomicBool,
    checkpoint: PathBuf,
    save: tokio::sync::Mutex<()>,
}
type Shared = Arc<App>;

async fn gate(State(app): State<Shared>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if !["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .any(|h| host == format!("{h}:{}", app.port))
        || headers
            .get(header::ORIGIN)
            .is_some_and(|o| o != format!("http://{host}").as_str())
        || headers
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    app.count.fetch_add(1, Relaxed);
    if req.uri().path() != "/health" {
        app.last.store(app.started.elapsed().as_secs(), Relaxed);
        if app.paused.load(Relaxed) && !req.uri().path().starts_with("/lifecycle/") {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
    }
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static(
        "default-src 'none'; script-src 'self' blob:; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"));
    r
}

fn telemetry(app: &App) -> Value {
    let up = app.started.elapsed().as_secs();
    json!({"cell_id":API,"engine":"ui-emergent","version":env!("CARGO_PKG_VERSION"),
        "state":*app.mode.borrow(),"tier":"always_on_ui","uptime_s":up,"idle_s":up.saturating_sub(app.last.load(Relaxed)),
        "requests":app.count.load(Relaxed),"rss_mb":app.rss_kb.load(Relaxed) as f64 / 1024.,
        "revision":app.snapshots.borrow().revision,"streams":app.snapshots.receiver_count()})
}

async fn lifecycle(
    State(app): State<Shared>,
    Path(action): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    let mode = match action.as_str() {
        "drain" => "draining",
        "sleep" => "sleeping",
        "checkpoint" => *app.mode.borrow(),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let _guard = app.save.lock().await;
    let mut ckpt = telemetry(&app);
    ckpt["action"] = json!(action);
    ckpt["ok"] = json!(true);
    ckpt["state"] = json!(mode);
    ckpt["saved_at"] = json!(ui_chain::now_s());
    let temporary = app
        .checkpoint
        .with_extension(format!("{}.tmp", ui_chain::new_id()));
    tokio::fs::write(&temporary, ckpt.to_string())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    tokio::fs::rename(&temporary, &app.checkpoint)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if action != "checkpoint" {
        app.paused.store(true, Relaxed);
        app.mode.send_replace(mode);
    }
    Ok(Json(ckpt))
}

async fn events(State(app): State<Shared>) -> Response {
    let state = (
        app.snapshots.subscribe(),
        app.mode.subscribe(),
        None::<Arc<Manifest>>,
    );
    let changes = stream::unfold(state, |(mut rx, mut mode, previous)| async move {
        if *mode.borrow() != "healthy" {
            return None;
        }
        if previous.is_some() {
            tokio::select! {
                r = rx.changed() => r.ok()?,
                _ = mode.changed() => return None,
            }
        }
        let current = rx.borrow_and_update().clone();
        let event = Event::default().id(current.revision.to_string());
        let data = match previous {
            None => event.event("snapshot").json_data(&*current),
            Some(prev) => event.event("delta").json_data(current.delta(&prev)),
        }
        .ok()?;
        Some((Ok::<_, Infallible>(data), (rx, mode, Some(current))))
    });
    Sse::new(changes)
        .keep_alive(KeepAlive::default())
        .into_response()
}

async fn slot(
    State(app): State<Shared>,
    Path(id): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    app.snapshots
        .borrow()
        .slots
        .iter()
        .find(|s| s.id == id)
        .map(|s| Json(s.detail()))
        .ok_or(StatusCode::NOT_FOUND)
}

async fn bundle(
    State(app): State<Shared>,
    Path(file): Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    app.snapshots
        .borrow()
        .bundle(&format!("_c/{file}"))
        .map(|js| ([(header::CONTENT_TYPE, "text/javascript")], js))
        .ok_or(StatusCode::NOT_FOUND)
}

async fn assets(Path(file): Path<String>) -> Result<impl IntoResponse, StatusCode> {
    let (ty, bytes): (&str, &'static [u8]) = match file.as_str() {
        "host.js" => ("text/javascript", include_bytes!("../web/host.js")),
        "style.css" => ("text/css", include_bytes!("../web/style.css")),
        "tokens.css" => ("text/css", include_bytes!("../../../ts/kit/tokens.css")),
        "fonts/geist.woff2" => (
            "font/woff2",
            include_bytes!("../../../ts/kit/fonts/geist.woff2"),
        ),
        "fonts/jetbrainsmono.woff2" => (
            "font/woff2",
            include_bytes!("../../../ts/kit/fonts/jetbrainsmono.woff2"),
        ),
        "fonts/michroma.woff2" => (
            "font/woff2",
            include_bytes!("../../../ts/kit/fonts/michroma.woff2"),
        ),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    Ok(([(header::CONTENT_TYPE, ty)], bytes))
}

fn resolve(tree: &compose::Tree, viewer: &Viewer, rev: u64) -> Manifest {
    let caller = viewer.caller().unwrap_or_else(|_| ce_wire::Caller {
        name: String::new(),
        rights: vec![],
    });
    Manifest::resolve(tree, &caller, rev)
}

pub async fn serve(listener: tokio::net::TcpListener, cfg: Config) -> std::io::Result<()> {
    let addr = listener.local_addr()?;
    if !addr.ip().is_loopback() {
        return Err(std::io::Error::other("loopback only"));
    }
    let remote = sources::Remote::default();
    let client = cfg.live.then(sources::client);
    let paused = AtomicBool::new(false);
    let first = sources::collect(&cfg.home, &remote, client.as_ref()).await;
    let (mode, mut stop) = watch::channel("healthy");
    let app = Arc::new(App {
        port: addr.port(),
        started: Instant::now(),
        count: 0.into(),
        last: 0.into(),
        rss_kb: 0.into(),
        snapshots: watch::channel(Arc::new(resolve(&first, &cfg.viewer, 1))).0,
        mode,
        paused,
        checkpoint: cfg.checkpoint,
        save: tokio::sync::Mutex::new(()),
    });
    let service = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route("/assets/*file", get(assets))
        .route("/_c/:file", get(bundle))
        .route(
            "/health",
            get(|State(app): State<Shared>| async move { Json(telemetry(&app)) }),
        )
        .route(
            "/api/manifest",
            get(|State(app): State<Shared>| async move {
                Json(&**app.snapshots.borrow()).into_response()
            }),
        )
        .route("/api/slot/:id", get(slot))
        .route("/api/stream", get(events))
        .route("/lifecycle/:action", post(lifecycle))
        .layer(middleware::from_fn_with_state(app.clone(), gate))
        .with_state(app.clone());

    let refresh = tokio::spawn(async move {
        loop {
            if let Some(rss) = sources::rss_kb().await {
                app.rss_kb.store(rss, Relaxed);
            }
            tokio::time::sleep(cfg.interval).await;
            if app.paused.load(Relaxed) {
                break;
            }
            let tree = sources::collect(&cfg.home, &remote, client.as_ref()).await;
            let prev = app.snapshots.borrow().clone();
            let next = resolve(&tree, &cfg.viewer, prev.revision + 1);
            if prev.slots != next.slots {
                app.snapshots.send_replace(Arc::new(next));
            }
        }
    });
    let result = axum::serve(listener, service)
        .with_graceful_shutdown(async move {
            let _ = stop.wait_for(|state| *state == "sleeping").await;
        })
        .await;
    refresh.abort();
    result
}
