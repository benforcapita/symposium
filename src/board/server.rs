use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc, Mutex},
};

use anyhow::{bail, Context, Result};
use axum::{
    body::Body,
    extract::Path as AxumPath,
    http::{header, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use include_dir::{include_dir, Dir};
use tokio::net::TcpListener;

use crate::board::{
    api, db::BoardDatabase, events::BoardEventHub, poll, run_control::RunCancellationRegistry,
};
use crate::http::ReqwestClient;

static FRONTEND_DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/frontend/board/dist");

/// Returns the embedded frontend entry HTML.
pub fn embedded_index_html() -> &'static str {
    include_str!("../../frontend/board/dist/index.html")
}

/// Builds the local board server router, including API and frontend routes.
pub fn router(db: Arc<Mutex<BoardDatabase>>) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/favicon.ico", get(favicon))
        .route("/assets/*path", get(asset))
        .merge(api::router(db))
}

/// Builds the local board server router using an existing event hub.
#[allow(clippy::too_many_arguments)]
pub fn router_with_events(
    db: Arc<Mutex<BoardDatabase>>,
    events: BoardEventHub,
    rerun_queue: Arc<Mutex<Vec<String>>>,
    run_cancellations: RunCancellationRegistry,
    marketplace_path: PathBuf,
    repo_path: PathBuf,
    tick_now: Arc<AtomicBool>,
    _http: Arc<dyn crate::http::HttpFetch>,
) -> Router {
    Router::new()
        .route("/", get(index))
        .route("/favicon.ico", get(favicon))
        .route("/assets/*path", get(asset))
        .merge(api::router_with_events(
            db,
            events,
            rerun_queue,
            run_cancellations,
            marketplace_path,
            repo_path,
            tick_now,
            Arc::new(ReqwestClient::new()),
        ))
}

/// Initializes the repository-local board database and returns its path.
pub fn init_board(repo_path: &Path) -> Result<PathBuf> {
    validate_repo_path(repo_path)?;
    let db_path = repo_path.join(".symposium").join("symposium.db");
    BoardDatabase::open_or_init(&db_path, repo_path)
        .with_context(|| format!("failed to initialize local board at {}", db_path.display()))?;
    Ok(db_path)
}

/// Starts the local board server on localhost, optionally running the orchestrator poll loop.
pub async fn serve(
    repo_path: &Path,
    port: u16,
    workflow_path: Option<PathBuf>,
) -> Result<SocketAddr> {
    let db_path = init_board(repo_path)?;
    let db = BoardDatabase::open_existing(&db_path)
        .with_context(|| format!("failed to open local board at {}", db_path.display()))?;
    let events = BoardEventHub::default();
    let db = Arc::new(Mutex::new(db));
    let rerun_queue = Arc::new(Mutex::new(Vec::new()));
    let run_cancellations = RunCancellationRegistry::default();
    let tick_now = Arc::new(AtomicBool::new(false));

    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind local board server at {addr}"))?;
    let bound_addr = listener.local_addr()?;

    let marketplace_path = resolve_marketplace_path();
    let app = router_with_events(
        db.clone(),
        events.clone(),
        rerun_queue.clone(),
        run_cancellations.clone(),
        marketplace_path,
        repo_path.to_path_buf(),
        tick_now.clone(),
        Arc::new(ReqwestClient::new()),
    );

    // Spawn the orchestrator poll loop in the background.
    let poll_db = db.clone();
    let poll_events = events.clone();
    let repo_path = repo_path.to_path_buf();
    let poll_rerun = rerun_queue.clone();
    tokio::spawn(async move {
        poll::run_poll_loop(
            poll_db,
            poll_events,
            &repo_path,
            workflow_path,
            poll_rerun,
            run_cancellations,
            tick_now,
        )
        .await;
    });

    axum::serve(listener, app).await?;
    Ok(bound_addr)
}

async fn index() -> Html<&'static str> {
    Html(embedded_index_html())
}

async fn favicon() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn asset(AxumPath(path): AxumPath<String>) -> Response {
    let Some(file) = FRONTEND_DIST.get_file(format!("assets/{path}")) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    let mut response = Body::from(file.contents()).into_response();
    if let Ok(value) = HeaderValue::from_str(mime.as_ref()) {
        response.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    response
}

fn resolve_marketplace_path() -> PathBuf {
    // Try current working directory first
    if let Ok(cwd) = std::env::current_dir() {
        let path = cwd.join("agents/marketplace");
        if path.is_dir() {
            return path;
        }
    }
    // Fallback to executable directory
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let path = exe_dir.join("agents/marketplace");
            if path.is_dir() {
                return path;
            }
            // Try two levels up (macOS .app bundle layout)
            let path = exe_dir.parent().map(|p| p.join("agents/marketplace"));
            if let Some(ref p) = path {
                if p.is_dir() {
                    return p.clone();
                }
            }
        }
    }
    // Final fallback: use CARGO_MANIFEST_DIR at compile time
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("agents/marketplace")
}

fn validate_repo_path(repo_path: &Path) -> Result<()> {
    if repo_path == Path::new("/path/to/project") || repo_path == Path::new("path/to/project") {
        bail!(
            "replace /path/to/project with a real project folder, for example: cargo run -- board --repo {} --port 7349 --no-open",
            std::env::current_dir()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|_| ".".into())
        );
    }

    Ok(())
}
