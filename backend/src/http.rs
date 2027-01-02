use crate::{
    access_log,
    config::Config,
    hermes::Room,
    luna::ChatMessage,
    roster::{self, Agent},
    people::Visitor,
    runtime::{ApiError, ApiResult, Prepared, Runtime, emit},
    store::{Message, Phase, Task},
    supabase_sales::SalesSource,
};
use axum::{
    Json, Router,
    extract::{
        ConnectInfo, DefaultBodyLimit, Path, Query, Request, State, rejection::JsonRejection,
    },
    http::{HeaderMap, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::{
        Html, IntoResponse, Redirect, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{get, post},
};
use chrono::{FixedOffset, NaiveDate};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    convert::Infallible,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tokio::sync::mpsc;
use tokio_stream::{StreamExt, wrappers::ReceiverStream};
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
struct App {
    config: Arc<Config>,
    runtime: Arc<Runtime>,
    limits: Arc<Mutex<Limits>>,
    shelf: Arc<Mutex<crate::modules::Shelf>>,
}

/// PIN salah per alamat dalam rentang ini. Setelah itu PIN apa pun ditolak sampai rentangnya lewat. PIN-nya empat angka,
/// jadi tanpa batas ini seluruh kemungkinannya habis dicoba dalam hitungan detik.
const WRONG_PINS: usize = 20;
const PIN_WINDOW: Duration = Duration::from_secs(15 * 60);

struct Limits {
    visits: HashMap<IpAddr, VecDeque<Instant>>,
    refused: HashMap<IpAddr, VecDeque<Instant>>,
    prune_at: Instant,
    daily: Option<(NaiveDate, usize)>,
}

pub fn app(config: Config, runtime: Runtime, access: Option<access_log::Sink>) -> Router {
    let state = App {
        config: Arc::new(config),
        runtime: Arc::new(runtime),
        limits: Arc::new(Mutex::new(Limits {
            visits: HashMap::new(),
            refused: HashMap::new(),
            prune_at: Instant::now(),
            daily: None,
        })),
        shelf: Arc::default(),
    };
    let api = Router::new()
        .route("/config", get(config_endpoint))
        .route("/hermes/rooms/{room}/report", get(crate::hermes::report))
        .route("/office/rooms/{room}/report", get(office_report))
        .route("/office/briefing", get(open_briefing).post(refresh_briefing))
        .route("/office/briefing/{id}", get(briefing_version))
        .route("/office/sales-production", get(sales_production))
        .route("/office/notifications", get(notifications))
        .route("/office/feed", get(feed))
        .route("/office/modules/{id}", get(module))
        .route("/office/modules/{id}/{file}", get(module_file))
        .route("/office/reports", get(reports))
        .route("/office/reports/{id}", get(report))
        .route("/office/reports/{id}/{file}", get(report_file))
        .route("/pilot/linkedin/{brand}", get(pilot_linkedin))
        .route("/verify", get(verify))
        .route("/chat", post(chat))
        .route("/agents", get(agents))
        .route("/a2a/{agent}/agent-card.json", get(card))
        .route("/a2a/{agent}", post(rpc))
        .fallback(|| async { error(StatusCode::NOT_FOUND, "Endpoint tidak ditemukan.") });
    let router = Router::new()
        .nest("/api", api)
        .route("/.well-known/agent-card.json", get(coordinator_card))
        .nest(
            "/.well-known",
            Router::new().fallback(|| async {
                error(StatusCode::NOT_FOUND, "Dokumen discovery tidak ditemukan.")
            }),
        )
        .fallback_service(ServeDir::new("dist").fallback(ServeFile::new("dist/index.html")))
        .layer(DefaultBodyLimit::max(100 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), check_guesses))
        .layer(middleware::from_fn_with_state(state.clone(), record_access))
        .layer(middleware::from_fn_with_state(state.clone(), check_origin))
        .with_state(state);
    // Outermost, so the logged status is the one the client receives.
    access_log::wrap(router, access)
}

/// Alamat yang dibuka langsung di browser. Peramban tidak mengirim `Sec-Fetch-*` lewat HTTP biasa
/// di luar loopback, jadi `Accept` menjadi cadangan. `fetch` dan curl tidak termasuk.
fn browser_navigation(headers: &HeaderMap) -> bool {
    let value = |name| {
        headers
            .get(name)
            .and_then(|value: &HeaderValue| value.to_str().ok())
    };
    match value("sec-fetch-mode") {
        Some(mode) => mode == "navigate",
        None => value("accept").is_some_and(|accept| accept.starts_with("text/html,")),
    }
}

async fn pilot_linkedin(
    State(state): State<App>,
    Path(brand): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    use grun_ai_office::{linkedin, linkedin_export, linkedin_report};

    let Some(index) = linkedin_report::PAGES
        .iter()
        .position(|page| page.2 == brand)
    else {
        return error(StatusCode::NOT_FOUND, "Laporan pilot tidak ditemukan.");
    };
    // Laporan dibaca di Social Media pada halaman Koordinator; pemanggil API tetap menerima HTML yang sama.
    if browser_navigation(&headers) {
        let mut response =
            Redirect::temporary(&format!("/#ruang-koordinator/fungsi/social-media?platform=linkedin&brand={brand}")).into_response();
        response
            .headers_mut()
            .insert("cache-control", HeaderValue::from_static("no-store"));
        return response;
    }
    let render = |snapshot: Value| linkedin_report::render_reports(&serde_json::from_value(snapshot)?);
    let html = |reports: Vec<(String, String)>| {
        Html(reports.into_iter().nth(index).expect("laporan per merek").1).into_response()
    };
    // Fixture hanya untuk mode fixture. Data nyata yang gagal dibaca tidak diganti angka contoh.
    if crate::hermes::fixture_enabled() {
        return match linkedin_export::demo().and_then(render) {
            Ok(reports) => html(reports),
            Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Fixture laporan pilot tidak valid."),
        };
    }
    if let Some(response) = state.office_pin_error(&headers) {
        return response;
    }
    if let Some(id) = query.get("briefing") {
        return match stored_briefing(&state, id).await {
            Ok(stored) => stored_response(Ok(Ok(stored)), |stored| match stored.linkedin.map(render) {
                Some(Ok(reports)) => html(reports),
                _ => error(StatusCode::NOT_FOUND, "Briefing ini tidak memuat LinkedIn."),
            }),
            Err(response) => response,
        };
    }
    if linkedin::api_key().is_none() {
        return error(StatusCode::SERVICE_UNAVAILABLE, "Sumber LinkedIn belum terhubung.");
    }
    let read = tokio::task::spawn_blocking(|| {
        crate::sources::linkedin_snapshot(crate::sources::linkedin_week(crate::clock::now()))
    });
    let mut response = match read.await.map_err(anyhow::Error::from).and_then(|read| read).and_then(render) {
        Ok(reports) => html(reports),
        Err(cause) => {
            eprintln!("LinkedIn: {cause}");
            error(StatusCode::SERVICE_UNAVAILABLE, "Data LinkedIn belum dapat dibaca dari Windsor.ai.")
        }
    };
    response.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    response
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error": message}))).into_response()
}

async fn check_origin(State(state): State<App>, request: Request, next: Next) -> Response {
    let allowed = request.headers().get("origin").is_none_or(|header| {
        header
            .to_str()
            .is_ok_and(|origin| state.config.origins.contains(origin))
    });
    let mut response = if allowed {
        next.run(request).await
    } else {
        error(StatusCode::FORBIDDEN, "Origin ditolak.")
    };
    response.headers_mut().insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    response
        .headers_mut()
        .insert("referrer-policy", HeaderValue::from_static("same-origin"));
    response
}

/// Menahan tebakan PIN. Hanya permintaan yang membawa kode yang dihitung, jadi halaman yang belum masuk tidak ikut terkunci.
async fn check_guesses(State(state): State<App>, ConnectInfo(peer): ConnectInfo<SocketAddr>, request: Request, next: Next) -> Response {
    let guessing = request.headers().contains_key("x-access-code") || request.headers().contains_key("authorization");
    if !guessing {
        return next.run(request).await;
    }
    {
        let mut limits = state.limits.lock().expect("mutex batas penggunaan");
        let now = Instant::now();
        limits.refused.retain(|_, tries| {
            tries.retain(|at| now.duration_since(*at) < PIN_WINDOW);
            !tries.is_empty()
        });
        if limits.refused.get(&peer.ip()).is_some_and(|tries| tries.len() >= WRONG_PINS) {
            return error(StatusCode::TOO_MANY_REQUESTS, "Terlalu banyak PIN salah. Tunggu 15 menit, lalu coba lagi.");
        }
    }
    let response = next.run(request).await;
    if response.status() == StatusCode::UNAUTHORIZED {
        state.limits.lock().expect("mutex batas penggunaan").refused.entry(peer.ip()).or_default().push_back(Instant::now());
    }
    response
}

/// Mencatat siapa yang membuka laporan. Hanya bila kantor memakai kode per orang.
async fn record_access(State(state): State<App>, request: Request, next: Next) -> Response {
    let Some(people) = &state.config.people else {
        return next.run(request).await;
    };
    let (method, path, headers) = (request.method().clone(), request.uri().path().to_owned(), request.headers().clone());
    let response = next.run(request).await;
    // Halaman yang belum masuk tidak membawa kode, jadi bukan percobaan masuk.
    if let Some((action, target)) = crate::people::action(method.as_str(), &path).filter(|_| headers.contains_key("x-access-code") || headers.contains_key("authorization")) {
        people.record(state.visitor(&headers).as_ref(), action, target, response.status().as_u16());
    }
    response
}

impl App {
    fn authorization_error(&self, headers: &HeaderMap) -> Option<Response> {
        if self.config.access_code.is_empty() {
            return None;
        }
        self.office_pin_error(headers)
    }

    /// Pemegang PIN kantor atau kode pribadi. `None` bila kodenya salah atau tidak ada.
    fn visitor(&self, headers: &HeaderMap) -> Option<Visitor<'_>> {
        let stored = &self.config.access_code;
        let bearer = headers
            .get("authorization")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token);
        let token = headers
            .get("x-access-code")
            .and_then(|value| value.to_str().ok())
            .filter(|token| !token.is_empty())
            .or(bearer)
            .unwrap_or_default();
        if !stored.is_empty() && bool::from(stored.as_bytes().ct_eq(token.as_bytes())) {
            return Some(Visitor::Shared);
        }
        self.config.people.as_ref()?.find(token).map(Visitor::Known)
    }

    fn office_pin_error(&self, headers: &HeaderMap) -> Option<Response> {
        if self.visitor(headers).is_some() {
            return None;
        }
        let mut response = error(
            StatusCode::UNAUTHORIZED,
            "Kode akses salah atau belum diisi.",
        );
        response
            .headers_mut()
            .insert("www-authenticate", HeaderValue::from_static("Bearer"));
        Some(response)
    }

    fn rate_error(&self, ip: IpAddr) -> Option<Response> {
        let now = Instant::now();
        let minute = Duration::from_secs(60);
        let mut limits = self.limits.lock().expect("mutex batas penggunaan");
        if now >= limits.prune_at {
            limits.visits.retain(|_, visits| {
                visits
                    .back()
                    .is_some_and(|time| now.duration_since(*time) < minute)
            });
            limits.prune_at = now + Duration::from_secs(300);
        }
        let visits = limits.visits.entry(ip).or_default();
        while visits
            .front()
            .is_some_and(|time| now.duration_since(*time) >= minute)
        {
            visits.pop_front();
        }
        if visits.len() >= self.config.rate_limit {
            return Some(error(
                StatusCode::TOO_MANY_REQUESTS,
                "Terlalu cepat. Tunggu sebentar lalu coba lagi.",
            ));
        }
        visits.push_back(now);
        None
    }

    fn daily_error(&self) -> Option<Response> {
        let today = crate::clock::now()
            .with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap())
            .date_naive();
        let mut limits = self.limits.lock().expect("mutex batas penggunaan");
        let (day, count) = limits.daily.get_or_insert((today, 0));
        if *day != today {
            (*day, *count) = (today, 0);
        }
        if *count >= self.config.daily_limit {
            return Some(error(
                StatusCode::TOO_MANY_REQUESTS,
                "Batas pemakaian harian tercapai. Coba lagi besok.",
            ));
        }
        *count += 1;
        None
    }

    fn agent_card(&self, agent: &Agent) -> Value {
        let mut card = json!({
            "name": agent.name, "description": agent.focus, "version": "1.0.0",
            "provider": { "organization": roster::office_name(), "url": self.config.public_url },
            "supportedInterfaces": [{ "url": format!("{}/api/a2a/{}", self.config.public_url, agent.id),
                "protocolBinding": "JSONRPC", "protocolVersion": "1.0" }],
            "capabilities": {}, "defaultInputModes": ["text/plain"], "defaultOutputModes": ["text/plain"],
            "skills": agent.skills.iter().map(|skill| json!({
                "id": skill.id, "name": skill.name, "tags": skill.tags, "description": agent.focus, "examples": agent.quick,
            })).collect::<Vec<_>>()
        });
        if !self.config.access_code.is_empty() {
            card["securitySchemes"] =
                json!({ "token": { "httpAuthSecurityScheme": { "scheme": "Bearer" } } });
            card["securityRequirements"] = json!([{ "schemes": { "token": { "list": [] } } }]);
        }
        card
    }
}

async fn config_endpoint(State(state): State<App>) -> Json<Value> {
    Json(
        json!({"needsCode": !state.config.access_code.is_empty(), "personalCodes": state.config.people.is_some(), "provider": "openai", "model": crate::luna::MODEL, "configured": state.config.luna_configured()}),
    )
}

async fn verify(State(state): State<App>, headers: HeaderMap) -> Response {
    state
        .authorization_error(&headers)
        .unwrap_or_else(|| Json(json!({"ok": true})).into_response())
}

async fn office_report(
    State(state): State<App>,
    Path(id): Path<String>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Some(response) = state.office_pin_error(&headers).or_else(|| state.rate_error(peer.ip())) {
        return response;
    }
    let room = match Room::parse(&id) {
        Ok(room) => room,
        Err(status) => return error(status, "Akses ruang ditolak atau tidak tersedia."),
    };
    if !crate::hermes::fixture_enabled() {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            if room.id() == Room::Operations.id() { crate::hermes::OPERATIONS_UNAVAILABLE } else { "Laporan ruang belum tersedia." },
        );
    }
    let mut response = match tokio::task::spawn_blocking(move || room.chat_fixture()).await {
        Ok(Ok(report)) => Json(report).into_response(),
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"roomReport": {"room": room.id(), "status": "unavailable"}})),
        ).into_response(),
    };
    response.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    response
}

async fn open_briefing(state: State<App>, peer: ConnectInfo<SocketAddr>, headers: HeaderMap) -> Response {
    produce_briefing(state, peer, headers, false).await
}

async fn refresh_briefing(state: State<App>, peer: ConnectInfo<SocketAddr>, headers: HeaderMap) -> Response {
    produce_briefing(state, peer, headers, true).await
}

async fn produce_briefing(
    State(state): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    refresh: bool,
) -> Response {
    use crate::briefing::Collected;

    if let Some(response) = state.office_pin_error(&headers).or_else(|| state.rate_error(peer.ip())) {
        return response;
    }
    let Some(sources) = state.runtime.sources() else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "Briefing belum tersedia.");
    };
    let briefings = state.runtime.briefings.clone();
    if briefings.follows() {
        // Membuka atau memperbarui halaman hanya menyamakan salinan dengan briefing resmi.
        let sales = state.config.sales_source.clone();
        let result = tokio::task::spawn_blocking(move || {
            let direct = sales.as_deref().and_then(SalesSource::direct).and_then(|direct| crate::briefing::direct_item(direct, crate::clock::now().fixed_offset()));
            let chart = sales.as_deref().and_then(SalesSource::direct).and_then(|direct| crate::briefing::direct_chart(direct, crate::clock::now().fixed_offset()));
            Ok(briefings.followed(crate::clock::now())?.map(|(stored, official)| (stored, official, direct, chart)))
        }).await;
        return match result {
            Ok(Ok(Some((stored, official, direct, chart)))) => stored_response(Ok(Ok(stored)), |stored| {
                let mut public = stored.public();
                public["official"] = official;
                if let Some(direct) = &direct {
                    public["direct"] = json!(direct);
                    if let Some(chart) = chart {
                        public["charts"]["langsung"] = chart;
                    }
                }
                Json(public).into_response()
            }),
            Ok(Ok(None)) => error(StatusCode::NOT_FOUND, "Belum ada briefing resmi yang tersimpan."),
            Ok(Err(cause)) => stored_response(Ok(Err(cause)), |_| unreachable!("hanya galat")),
            Err(cause) => stored_response(Err(cause), |_| unreachable!("hanya galat")),
        };
    }
    let result = tokio::task::spawn_blocking(move || {
        let now = crate::clock::now().with_timezone(&crate::sales_production::WITA);
        let collect = |date| Collected::read(&sources, &briefings.snapshots, date, now);
        if refresh { briefings.refresh(now, collect) } else { briefings.open(now, collect) }
    });
    stored_response(result.await, |stored| Json(stored.public()).into_response())
}

/// Versi tersimpan yang sama untuk panel mana pun yang dibuka dari briefing.
async fn stored_briefing(state: &App, id: &str) -> Result<crate::briefing::Stored, Response> {
    if crate::briefing::ensure_id(id).is_err() {
        return Err(error(StatusCode::BAD_REQUEST, "ID briefing tidak valid."));
    }
    let (briefings, id) = (state.runtime.briefings.clone(), id.to_owned());
    match tokio::task::spawn_blocking(move || briefings.get(&id)).await {
        Ok(Ok(Some(stored))) => Ok(stored),
        Ok(Ok(None)) => Err(error(StatusCode::NOT_FOUND, "Versi briefing ini sudah tidak tersimpan.")),
        _ => Err(error(StatusCode::INTERNAL_SERVER_ERROR, "Briefing tidak dapat dibaca.")),
    }
}

fn stored_response(
    result: Result<anyhow::Result<crate::briefing::Stored>, tokio::task::JoinError>,
    render: impl FnOnce(crate::briefing::Stored) -> Response,
) -> Response {
    let mut response = match result {
        Ok(Ok(stored)) => render(stored),
        Ok(Err(cause)) => {
            eprintln!("Briefing: {cause:#}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "Briefing tidak dapat dibuat.")
        }
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Briefing tidak dapat dibuat."),
    };
    response.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    response
}

async fn briefing_version(
    State(state): State<App>,
    Path(id): Path<String>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Some(response) = state.office_pin_error(&headers).or_else(|| state.rate_error(peer.ip())) {
        return response;
    }
    match stored_briefing(&state, &id).await {
        Ok(stored) => stored_response(Ok(Ok(stored)), |stored| Json(stored.public()).into_response()),
        Err(response) => response,
    }
}

/// Pembacaan berkas tersimpan di balik PIN. Sumber data tidak dipanggil, jadi tidak ikut batas per menit.
async fn stored<T: Send + 'static>(
    state: &App,
    headers: &HeaderMap,
    read: impl FnOnce(Arc<Runtime>) -> anyhow::Result<T> + Send + 'static,
    render: impl FnOnce(T) -> Response,
) -> Response {
    if let Some(response) = state.office_pin_error(headers) {
        return response;
    }
    let runtime = state.runtime.clone();
    let mut response = match tokio::task::spawn_blocking(move || read(runtime)).await {
        Ok(Ok(found)) => render(found),
        cause => {
            if let Ok(Err(cause)) = cause {
                eprintln!("Penyimpanan laporan: {cause:#}");
            }
            error(StatusCode::INTERNAL_SERVER_ERROR, "Laporan tersimpan tidak dapat dibaca.")
        }
    };
    response.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    response
}

async fn notifications(State(state): State<App>, headers: HeaderMap) -> Response {
    let sales = state.config.sales_source.clone();
    let read = move |runtime: Arc<Runtime>| {
        let mut found = crate::briefing::notices(&runtime.briefings.recent()?);
        found.extend(sales.as_deref().and_then(SalesSource::direct).map(crate::vhp::Direct::notices).unwrap_or_default());
        found.extend(runtime.reports.list()?.iter().take(30).map(crate::reports::Document::notice));
        found.sort_by_key(|notice| std::cmp::Reverse(notice.at));
        found.truncate(60);
        Ok(found)
    };
    stored(&state, &headers, read, |found| Json(json!({"notifications": found})).into_response()).await
}

async fn reports(State(state): State<App>, headers: HeaderMap) -> Response {
    let read = |runtime: Arc<Runtime>| Ok(runtime.reports.list()?.iter().map(crate::reports::Document::card).collect::<Vec<_>>());
    stored(&state, &headers, read, |found| Json(json!({"reports": found})).into_response()).await
}

/// Isi halaman Koordinator: Morning Board, hasil terjadwal setiap agen, dan laporan yang diminta, terbaru
/// lebih dulu. Hanya dari berkas tersimpan. Penjadwal dan agen tetap satu-satunya yang membaca sumber.
async fn feed(State(state): State<App>, headers: HeaderMap) -> Response {
    let read = |runtime: Arc<Runtime>| {
        let recent = runtime.briefings.recent()?;
        let mut documents: Vec<_> = crate::briefing::outcomes(&recent).into_iter().map(|found| {
            let entry = found.document.entry(found.agent, Some(found.checked_at));
            (found.document, entry)
        }).collect();
        documents.extend(runtime.reports.list()?.into_iter().map(|document| {
            let entry = document.entry(document.agent(), None);
            (document, entry)
        }));
        documents.sort_by_key(|(document, _)| std::cmp::Reverse(document.created_at()));
        let reports: Vec<_> = documents.iter().map(|(_, entry)| entry).collect();
        let all: Vec<_> = documents.iter().map(|(document, _)| document).collect();
        let kept = runtime.sources().and_then(|sources| crate::modules::local(&sources, crate::clock::now().fixed_offset()));
        let local: Vec<_> = kept.iter().map(|(document, at)| (crate::modules::OPERATIONS, document, document.entry("operations-desk", Some(*at)))).collect();
        let functions = crate::reports::functions(&all, &local, &crate::modules::reasons());
        let tasks = runtime.last_tasks()?;
        let agents: Vec<_> = roster::agents().filter(|agent| agent.id != "coordinator").map(|agent| {
            let id = agent.id.as_str();
            // Reporting Desk menerbitkan laporan yang diminta, dari agen mana pun datanya.
            let mine = |entry: &&&Value| if id == crate::reporting::DESK { entry["scheduled"] == false } else { entry["agent"] == id };
            let latest = reports.iter().find(mine);
            let reason = latest.is_none().then(|| crate::briefing::unavailable(&recent, id).or_else(|| crate::reports::unavailable(id).map(str::to_owned)));
            json!({"agent": id, "report": latest.map(|entry| &entry["id"]), "reason": reason, "task": tasks.get(id)})
        }).collect();
        Ok(json!({"reports": reports, "agents": agents, "functions": functions, "archive": crate::reports::archive(&all), "checked_at": recent.first().map(|stored| stored.checked_at)}))
    };
    stored(&state, &headers, read, |found| Json(found).into_response()).await
}

/// Laporan yang diterbitkan Reporting Desk, atau hasil terjadwal dari versi briefing tersimpan.
fn stored_document(runtime: &Runtime, id: &str) -> anyhow::Result<Option<crate::reports::Document>> {
    match runtime.reports.get(id)? {
        Some(document) => Ok(Some(document)),
        None => runtime.briefings.document(id),
    }
}

const NO_REPORT: &str = "Laporan tidak ditemukan.";

async fn report(State(state): State<App>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let read = move |runtime: Arc<Runtime>| Ok(stored_document(&runtime, &id)?.map(|document| {
        let mut public = document.public();
        public["decisions"] = json!(runtime.decisions.marks(&document));
        public["accuracy"] = json!(runtime.decisions.accuracy(&document, crate::clock::now().fixed_offset()));
        public
    }));
    stored(&state, &headers, read, |found| match found {
        Some(public) => Json(public).into_response(),
        None => error(StatusCode::NOT_FOUND, NO_REPORT),
    })
    .await
}

fn file_kind(file: &str) -> Option<(&'static str, &'static str)> {
    match file {
        "laporan.pdf" => Some(("application/pdf", "pdf")),
        "laporan.html" => Some(("text/html; charset=utf-8", "html")),
        _ => None,
    }
}

fn rendered(document: &crate::reports::Document, extension: &str) -> Vec<u8> {
    if extension == "pdf" { crate::reports::pdf(document) } else { crate::reports::html(document).into_bytes() }
}

fn download(kind: &'static str, name: &str, body: Vec<u8>) -> Response {
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert("content-type", HeaderValue::from_static(kind));
    headers.insert("content-security-policy", HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; sandbox"));
    if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        headers.insert("content-disposition", value);
    }
    response
}

/// `laporan.pdf` atau `laporan.html`, dirender dari dokumen tersimpan yang sama.
async fn report_file(State(state): State<App>, Path((id, file)): Path<(String, String)>, headers: HeaderMap) -> Response {
    let Some((kind, extension)) = file_kind(&file) else { return error(StatusCode::NOT_FOUND, NO_REPORT) };
    let read = move |runtime: Arc<Runtime>| Ok(stored_document(&runtime, &id)?.map(|document| (document.file_name(extension), rendered(&document, extension))));
    stored(&state, &headers, read, |found| match found {
        Some((name, body)) => download(kind, &name, body),
        None => error(StatusCode::NOT_FOUND, NO_REPORT),
    })
    .await
}

const NO_MODULE: &str = "Fungsi ini tidak dikenal.";

/// Satu analisis menurut filternya. Hasil yang masih baru dipakai lagi tanpa membaca sumber.
async fn analysis(state: &App, id: &str, query: HashMap<String, String>, download: bool, ip: IpAddr) -> Result<Arc<crate::modules::Module>, Response> {
    use crate::modules::{self, Shelf};

    let key = Shelf::key(id, &query);
    if let Some(found) = state.shelf.lock().expect("mutex analisis").get(&key, download) {
        return Ok(found);
    }
    let now = crate::clock::now().fixed_offset();
    let found = if let Some(version) = query.get("versi").filter(|_| id == "sales-pick-up") {
        let briefing = stored_briefing(state, version).await?;
        tokio::task::spawn_blocking(move || Ok(Some(modules::stored(&briefing, now)))).await
    } else {
        if let Some(response) = state.rate_error(ip) {
            return Err(response);
        }
        let Some(sources) = state.runtime.sources() else {
            return Err(error(StatusCode::SERVICE_UNAVAILABLE, "Analisis belum tersedia."));
        };
        let id = id.to_owned();
        tokio::task::spawn_blocking(move || modules::read(&sources, &id, &query, now)).await
    };
    let found = match found.map_err(anyhow::Error::from).and_then(|found| found) {
        Ok(Some(found)) => Arc::new(found),
        Ok(None) => return Err(error(StatusCode::NOT_FOUND, NO_MODULE)),
        Err(cause) => {
            eprintln!("Analisis {id}: {cause:#}");
            return Err(error(StatusCode::INTERNAL_SERVER_ERROR, "Analisis tidak dapat dibuat."));
        }
    };
    if let Some(document) = found.document() {
        // Angka yang tampil di layar dikenali sebelum pesan manajer dikirim ke Luna.
        for source in &document.sources {
            state.runtime.remember_panel(document.markdown(true), *source);
        }
    }
    state.shelf.lock().expect("mutex analisis").put(key, found.clone());
    Ok(found)
}

async fn module(
    State(state): State<App>,
    Path(id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Some(response) = state.office_pin_error(&headers) {
        return response;
    }
    let mut response = match analysis(&state, &id, query, false, peer.ip()).await {
        Ok(found) => {
            let mut public = found.public(&id);
            if let Some(document) = found.document() {
                public["document"]["decisions"] = json!(state.runtime.decisions.marks(document));
                public["document"]["accuracy"] = json!(state.runtime.decisions.accuracy(document, crate::clock::now().fixed_offset()));
            }
            Json(public).into_response()
        }
        Err(response) => response,
    };
    response.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    response
}

/// PDF atau HTML dari dokumen yang sedang tampil, dengan filter yang sama.
async fn module_file(
    State(state): State<App>,
    Path((id, file)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Some(response) = state.office_pin_error(&headers) {
        return response;
    }
    let Some((kind, extension)) = file_kind(&file) else { return error(StatusCode::NOT_FOUND, NO_REPORT) };
    let mut response = match analysis(&state, &id, query, true, peer.ip()).await {
        Ok(found) => match found.document() {
            Some(document) => download(kind, &document.file_name(extension), rendered(document, extension)),
            None => error(StatusCode::NOT_FOUND, "Analisis ini belum punya data untuk diunduh."),
        },
        Err(response) => response,
    };
    response.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    response
}

/// Selisih harga tampil properti yang dipilih, dari laporan harga yang sama dengan agen Rate Parity.
fn price_chart(prices: Option<&crate::google_hotels::PriceCheck>, property: Option<&str>) -> Option<Value> {
    let today = crate::clock::now().with_timezone(&crate::sales_production::WITA).date_naive();
    prices?.document(None, today)?.chart_named(property?.trim_start_matches("GRÜN "))
}

/// Blok Sales Production untuk panel Reporting Desk, dengan cakupan dan perhitungan yang sama dengan chat.
async fn sales_production(
    State(state): State<App>,
    Query(query): Query<HashMap<String, String>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    use crate::sales_blocks::{self, Blocks};

    if let Some(response) = state.office_pin_error(&headers).or_else(|| state.rate_error(peer.ip())) {
        return response;
    }
    if let Some(id) = query.get("briefing") {
        return match stored_briefing(&state, id).await {
            Ok(stored) => stored_response(Ok(Ok(stored)), |stored| match stored.sales {
                Some(mut report) => {
                    let chart = price_chart(stored.prices.as_ref().and_then(crate::google_hotels::PriceCheck::stored).as_ref(), report["property"].as_str());
                    report["charts"] = sales_blocks::charts::panel(&report);
                    report["charts"]["prices"] = chart.into();
                    report["prices"] = stored.prices.into();
                    Json(report).into_response()
                }
                None => error(StatusCode::NOT_FOUND, "Briefing ini tidak memuat Sales Production."),
            }),
            Err(response) => response,
        };
    }
    let value = |name| query.get(name).map_or("", String::as_str);
    let now = crate::clock::now().with_timezone(&crate::sales_production::WITA);
    let (property, range) = match sales_blocks::panel_selection(value("property"), value("period"))
        .and_then(|selection| {
            selection.range(now).map(|range| (selection.property, range)).ok_or("Periode Sales Production tidak valid.")
        }) {
        Ok(selected) => selected,
        Err(message) => return error(StatusCode::BAD_REQUEST, message),
    };
    let source = state.config.sales_source.clone();
    let hotels = state.config.google_hotels_snapshots.clone();
    let report = tokio::task::spawn_blocking(move || {
        // Price check memakai tanggal inap malam ini, tidak mengikuti periode booking yang dipilih.
        let prices = hotels.and_then(|directory| crate::google_hotels::PriceCheck::read(&directory, now.date_naive()));
        (sales_blocks::read(source.as_deref(), property, range, now, Blocks::ALL), prices)
    });
    let mut response = match report.await {
        Ok((report, prices)) => {
            if let Some(text) = report.shown() {
                state.runtime.remember_panel(text, crate::consent::Source::Vhp);
            }
            if let Some(prices) = &prices {
                state.runtime.remember_panel(prices.figures(), crate::consent::Source::GoogleHotels);
            }
            let mut report = json!(report);
            report["charts"] = sales_blocks::charts::panel(&report);
            report["charts"]["prices"] = price_chart(prices.as_ref(), Some(property.label())).into();
            report["prices"] = json!(prices);
            Json(report).into_response()
        }
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Laporan Sales Production tidak dapat dibuat."),
    };
    response.headers_mut().insert("cache-control", HeaderValue::from_static("no-store"));
    response
}

async fn card(State(state): State<App>, Path(agent): Path<String>) -> Response {
    match roster::find(&agent) {
        Some(agent) => Json(state.agent_card(agent)).into_response(),
        None => error(StatusCode::NOT_FOUND, "Agen tidak ditemukan."),
    }
}

async fn coordinator_card(State(state): State<App>) -> Response {
    card(State(state), Path("coordinator".into())).await
}

async fn agents(
    State(state): State<App>,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    let skill = query
        .get("skill")
        .map_or("", String::as_str)
        .chars()
        .take(100)
        .collect::<String>();
    let agents = roster::discover(&skill)
        .map(|agent| {
            json!({
                "id": agent.id, "division": agent.division, "card": state.agent_card(agent),
            })
        })
        .collect::<Vec<_>>();
    Json(json!({ "agents": agents }))
}

fn body_error(rejection: JsonRejection) -> Response {
    let status = if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        StatusCode::PAYLOAD_TOO_LARGE
    } else {
        StatusCode::BAD_REQUEST
    };
    error(status, "Format permintaan tidak valid atau terlalu besar.")
}

fn clean_messages(raw: &Value) -> Vec<ChatMessage> {
    let Some(raw) = raw.as_array() else {
        return Vec::new();
    };
    let mut messages = raw
        .iter()
        .rev()
        .filter_map(|item| {
            let role = item["role"].as_str()?;
            let text = item["content"].as_str()?.trim();
            (!text.is_empty() && matches!(role, "user" | "assistant"))
                .then(|| ChatMessage::new(role, text.chars().take(4000).collect()))
        })
        .take(20)
        .collect::<Vec<_>>();
    while messages.last().is_some_and(|m| m.role != "user") {
        messages.pop();
    }
    messages.reverse();
    messages
}

/// Laporan yang sedang dibuka pengirim: versi tersimpan menurut ID, atau analisis fungsi menurut filternya.
/// `Err` berisi alasan fungsi itu belum punya data.
async fn open_document(state: &App, body: &Value, ip: IpAddr) -> Option<Result<crate::reports::Document, String>> {
    let context = &body["context"];
    if let Some(id) = context["report"].as_str().or_else(|| body["report"].as_str()) {
        let (runtime, id) = (state.runtime.clone(), id.to_owned());
        let found = tokio::task::spawn_blocking(move || stored_document(&runtime, &id)).await.ok()?;
        return found.inspect_err(|error| eprintln!("Laporan yang dibahas: {error:#}")).ok()?.map(Ok);
    }
    let id = context["module"].as_str()?;
    let query = reqwest::Url::parse(&format!("http://filter/?{}", context["query"].as_str().unwrap_or_default())).ok()?;
    let query: HashMap<String, String> = query.query_pairs().into_owned().take(6).collect();
    let found = analysis(state, id, query, true, ip).await.ok()?;
    found.reason().map(|reason| Err(reason.to_owned())).or_else(|| found.document().cloned().map(Ok))
}

async fn chat(
    State(state): State<App>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<Value>, JsonRejection>,
) -> Response {
    // Authorization identifies a Hermes room request. The browser sends only the office PIN.
    let office_room = !headers.contains_key("authorization")
        && body.as_ref().is_ok_and(|Json(body)| body.get("room").is_some());
    let denied = if office_room {
        state.office_pin_error(&headers)
    } else {
        state.authorization_error(&headers)
    };
    if let Some(response) = denied.or_else(|| state.rate_error(peer.ip())) {
        return response;
    }
    let Json(body) = match body {
        Ok(body) => body,
        Err(cause) => return body_error(cause),
    };
    let Some(agent) = body["agentId"].as_str().and_then(roster::find) else {
        return error(StatusCode::BAD_REQUEST, "Agen tidak ditemukan.");
    };
    let mut messages = clean_messages(&body["messages"]);
    // Sumber perusahaan hanya dibaca di belakang PIN kantor, juga sebagai konteks pertanyaan.
    let subject = match agent.id == "coordinator" && body.get("taskId").is_none() && state.office_pin_error(&headers).is_none() {
        true => open_document(&state, &body, peer.ip()).await,
        false => None,
    };
    // Pertanyaan lintas fungsi dibaca ulang dari semua sumbernya, bukan dijawab dari satu laporan yang sedang terbuka.
    let study = messages.last().filter(|m| m.role == "user" && agent.id == "coordinator" && body.get("taskId").is_none() && body.get("room").is_none())
        .and_then(|m| crate::studies::Study::asked(&m.content));
    if study.as_ref().is_some_and(|study| !study.names_property())
        && let (Some(Ok(document)), Some(last)) = (&subject, messages.last_mut())
        && crate::sales_scope::Property::ALL.iter().any(|property| property.label() == document.property)
    {
        last.content = format!("{} ({})", last.content, document.property);
    }
    let subject = subject.filter(|_| study.is_none());
    let mut known: Option<Prepared> = None;
    let subject = match subject {
        Some(Err(reason)) => {
            // Pertanyaan tentang fungsi yang belum punya data dijawab dengan alasannya, bukan dengan dugaan.
            known = messages.last().filter(|m| m.role == "user" && crate::reports::asks_here(&m.content)).map(|_| (format!("Data untuk tampilan ini belum tersedia. {reason}"), Vec::new()).into());
            None
        }
        found => found.and_then(Result::ok),
    };
    // Keputusan atas rekomendasi dicatat di belakang PIN kantor, dari laporan yang sedang dibuka atau menurut kodenya.
    let decision = messages.last().filter(|m| m.role == "user" && agent.id == "coordinator" && body.get("taskId").is_none() && body.get("room").is_none())
        .and_then(|m| crate::decisions::Ask::parse(&m.content));
    if let Some(people) = state.config.people.as_ref().filter(|_| agent.id == "coordinator" && body.get("taskId").is_none() && body.get("room").is_none())
        && messages.last().is_some_and(|m| m.role == "user" && crate::people::asks_trail(&m.content))
    {
        if let Some(response) = state.office_pin_error(&headers) {
            return response;
        }
        let text = match state.visitor(&headers).is_some_and(|visitor| visitor.administrator()) {
            true => people.trail(crate::clock::now().fixed_offset()).unwrap_or_else(|cause| {
                eprintln!("{cause:#}");
                "Jejak akses tidak dapat dibaca.".into()
            }),
            false => "Jejak akses hanya dapat dibaca administrator.".into(),
        };
        known = Some(Prepared { text, sources: Vec::new(), closed: true });
    }
    if let Some(ask) = decision {
        if let Some(response) = state.office_pin_error(&headers) {
            return response;
        }
        let by = state.visitor(&headers).and_then(|visitor| visitor.manager().map(str::to_owned));
        // Dengan kode per orang, keputusan harus punya nama. Daftarnya tetap boleh dibaca siapa pun yang masuk.
        let refused = state.config.people.is_some() && by.is_none() && !ask.reads();
        let (ledger, document) = (state.runtime.decisions.clone(), subject.clone());
        let found = if refused {
            Ok(Ok(("Keputusan rekomendasi dicatat atas nama manager. Masuk dengan kode pribadi manager, lalu ulangi.".to_owned(), Vec::new())))
        } else {
            tokio::task::spawn_blocking(move || ledger.answer(&ask, document.as_ref(), by, crate::clock::now().fixed_offset())).await
        };
        let (text, sources) = match found.map_err(anyhow::Error::from).and_then(|found| found) {
            Ok(found) => found,
            Err(cause) => {
                eprintln!("Keputusan rekomendasi: {cause:#}");
                return error(StatusCode::INTERNAL_SERVER_ERROR, "Keputusan tidak dapat disimpan atau dibaca. Coba lagi.");
            }
        };
        known = Some(Prepared { text, sources, closed: true });
    }
    if let Some(document) = subject.as_ref().filter(|_| known.as_ref().is_none_or(|known| !known.closed))
        && let Some(last) = messages.last_mut().filter(|m| m.role == "user")
    {
        let now = crate::clock::now().fixed_offset();
        match crate::reports::Request::revision(document, &last.content, now) {
            Some(request) => last.content = request,
            None if !document.is_briefing() => known = document.answer(&last.content, now).map(|text| (text, document.sources.clone()).into()),
            None => {}
        }
    }
    let Some(last) = messages.last().filter(|m| m.role == "user") else {
        return error(StatusCode::BAD_REQUEST, "Pesan kosong.");
    };
    if let Some(room) = body.get("room") {
        let Some(room) = room.as_str() else {
            return error(StatusCode::BAD_REQUEST, "Ruang tidak valid.");
        };
        let authorized = if office_room {
            Room::parse(room)
        } else {
            crate::hermes::authorize_room(room, &headers)
        };
        let room = match authorized {
            Ok(room) => room,
            Err(status) => return error(status, "Akses ruang ditolak atau tidak tersedia."),
        };
        if !crate::hermes::fixture_enabled()
            || state.config.luna_key.is_some()
            || state.config.luna_url.scheme() != "http"
        {
            return error(StatusCode::SERVICE_UNAVAILABLE, "Chat ruang memerlukan fixture dan mock lokal.");
        }
        if body.get("taskId").is_some() {
            return error(StatusCode::BAD_REQUEST, "Chat fixture ruang tidak memakai tugas tersimpan.");
        }
        if let Some(response) = state.daily_error() {
            return response;
        }
        let (tx, rx) = mpsc::channel(32);
        tokio::spawn(async move {
            let cancel = tokio_util::sync::CancellationToken::new();
            let events = Some(tx.clone());
            let room_id = room.id();
            let report = tokio::task::spawn_blocking(move || room.chat_fixture()).await;
            let (context, status) = match report {
                Ok(Ok(value)) => (
                    json!({"room": room_id, "status": "available", "report": value}),
                    "available",
                ),
                _ => (json!({"room": room_id, "status": "unavailable"}), "unavailable"),
            };
            emit(&events, json!({"roomReport": {"room": room_id, "status": status}})).await;
            if status == "available" {
                emit(&events, json!({"reportEvidence": &context})).await;
            }
            let result = tokio::select! {
                _ = tx.closed() => {
                    cancel.cancel();
                    return;
                }
                result = state.runtime.chat_with_room_report(room, &messages, &context, &events, &cancel) => result,
            };
            let terminal = match result {
                Ok(_) => json!({"done": true}),
                Err(_) => json!({"error": "Jawaban mock untuk chat ruang tidak tersedia."}),
            };
            emit(&events, terminal).await;
        });
        return chat_stream(rx);
    }
    let price_check = last.content.split_whitespace().next() == Some("/harga-tampil");
    let now = crate::clock::now().fixed_offset();
    let document = agent.id == "coordinator" && crate::reports::Request::parse(&last.content, now).is_some();
    let asks_report = agent.id == "coordinator" && body.get("taskId").is_none()
        && (document || price_check || study.is_some() || crate::coordinator_report::ReportQuestion::parse(&last.content).is_some());
    // Tanpa PIN kantor yang terpasang, sumber perusahaan tidak dibaca sama sekali.
    if asks_report
        && let Some(response) = state.office_pin_error(&headers)
    {
        return response;
    }
    let mut message = Message::new("ROLE_USER", last.content.clone());
    if let Some(id) = body.get("taskId") {
        let Some(text) = id.as_str().filter(|text| text.chars().count() <= 128) else {
            return error(StatusCode::BAD_REQUEST, "ID tugas tidak valid.");
        };
        if !text.is_empty() {
            message.task_id = Some(text.into());
        }
    }
    if let Some(response) = state.daily_error() {
        return response;
    }
    // Pertanyaan lanjutan memakai versi briefing yang terakhir tampil di percakapan pengirim.
    let briefing = subject.as_ref().filter(|document| document.is_briefing()).map(|document| document.id()).or(body["briefing"].as_str());
    let prepared = match briefing {
        _ if known.is_some() => known,
        _ if study.is_some() => None,
        Some(id) if agent.id == "coordinator" && message.task_id.is_none() && !document => {
            let (briefings, id, request) =
                (state.runtime.briefings.clone(), id.to_owned(), last.content.clone());
            let found = tokio::task::spawn_blocking(move || {
                let stored = briefings.get(&id)?;
                let latest = briefings.recent()?.into_iter().next();
                let now = crate::clock::now().with_timezone(&crate::sales_production::WITA);
                anyhow::Ok(stored.zip(latest).and_then(|(stored, latest)| {
                    stored.b2b_answer(&request).or_else(|| stored
                        .briefing
                        .answer(&latest.briefing, &request))
                        .or_else(|| stored.report(&request, now))
                }))
            });
            found.await.ok().and_then(|found| {
                found.inspect_err(|error| eprintln!("Briefing: {error:#}")).ok()
            }).flatten().map(Prepared::from)
        }
        _ => None,
    };
    // Luna hanya diberi tahu judul, periode, dan versi yang sedang dibuka, tanpa isinya.
    if let Some(document) = subject.as_ref().filter(|_| prepared.is_none()) {
        messages.insert(messages.len() - 1, ChatMessage::new("user", format!("Laporan yang sedang saya buka: {}.", document.subject())));
    }
    let (tx, rx) = mpsc::channel(32);
    let events = Some(tx);
    let task = match state
        .runtime
        .submit(agent, message, Some(messages), prepared, events.clone())
    {
        Ok(task) => task,
        Err(ApiError(code, text)) => {
            return error(
                match code {
                    -32001 => StatusCode::NOT_FOUND,
                    -32602 => StatusCode::CONFLICT,
                    _ => StatusCode::SERVICE_UNAVAILABLE,
                },
                text,
            );
        }
    };
    tokio::spawn(async move {
        let value = match task.done.await {
            Ok(Ok(task)) if matches!(task.status.state, Phase::Failed | Phase::Canceled) => {
                json!({"error": task.output()})
            }
            Ok(Ok(_)) => json!({"done": true}),
            _ => json!({"error": "Status tugas tidak dapat disimpan atau dipulihkan."}),
        };
        emit(&events, value).await;
    });
    chat_stream(rx)
}

fn chat_stream(rx: mpsc::Receiver<Value>) -> Response {
    let stream = ReceiverStream::new(rx)
        .map(|value| Ok::<_, Infallible>(Event::default().data(value.to_string())));
    let mut response = Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response();
    response.headers_mut().insert(
        "cache-control",
        HeaderValue::from_static("no-cache, no-transform"),
    );
    response
        .headers_mut()
        .insert("x-accel-buffering", HeaderValue::from_static("no"));
    response
}

async fn rpc(
    State(state): State<App>,
    Path(agent): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<Value>, JsonRejection>,
) -> Response {
    if let Some(response) = state.authorization_error(&headers).or_else(|| state.rate_error(peer.ip())) {
        return response;
    }
    let Some(agent) = roster::find(&agent) else {
        return error(StatusCode::NOT_FOUND, "Agen tidak ditemukan.");
    };
    let Json(body) = match body {
        Ok(body) => body,
        Err(cause) => return body_error(cause),
    };
    let id = body["id"]
        .as_str()
        .map(|_| &body["id"])
        .or_else(|| body["id"].is_number().then_some(&body["id"]));
    let reply = |result: ApiResult<Value>| {
        Json(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(ApiError(code, message)) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
            }
        })
        .into_response()
    };
    let Some(method) = body["method"]
        .as_str()
        .filter(|_| body["jsonrpc"] == "2.0" && id.is_some())
    else {
        return reply(Err(ApiError(-32600, "Permintaan JSON-RPC tidak valid.")));
    };
    let version = headers
        .get("a2a-version")
        .and_then(|value| value.to_str().ok())
        .or_else(|| query.get("A2A-Version").map(String::as_str));
    if version != Some("1.0") {
        return reply(Err(ApiError(-32009, "Gunakan header A2A-Version: 1.0.")));
    }
    let defaults = json!({});
    let params = body.get("params").unwrap_or(&defaults);
    if !params.is_object() {
        return reply(Err(ApiError(-32602, "params harus objek.")));
    }
    if method == "SendMessage" {
        if params["configuration"]
            .get("pushNotificationConfig")
            .is_some_and(|config| !config.is_null())
        {
            return reply(Err(ApiError(-32003, "Push notifications tidak tersedia.")));
        }
        let message = match serde_json::from_value::<Message>(params["message"].clone()) {
            Ok(message) if message.valid_user_message() => message,
            _ => {
                return reply(Err(ApiError(
                    -32602,
                    "Kirim messageId, role ROLE_USER, dan parts teks hingga 4.000 karakter.",
                )));
            }
        };
        if let Some(response) = state.daily_error() {
            return response;
        }
        let task = match state.runtime.submit(agent, message, None, None, None) {
            Ok(task) => task,
            Err(cause) => return reply(Err(cause)),
        };
        if params["configuration"]["returnImmediately"] == true {
            return reply(Ok(json!({"task": task.task})));
        }
        return reply(
            task.done
                .await
                .map_err(|_| ApiError(-32603, "Pemrosesan permintaan gagal."))
                .and_then(|result| result)
                .map(|task| json!({"task": task})),
        );
    }

    let history = params["historyLength"].as_u64().unwrap_or_default().min(19) as usize;
    let task_id = params["id"].as_str().unwrap_or_default();
    let runtime = state.runtime;
    let response = match method {
        "GetTask" => runtime
            .get(&agent.id, task_id)
            .map(|task| response_task(task, history)),
        "CancelTask" => runtime.cancel(&agent.id, task_id).map(|task| json!(task)),
        "ListTasks" => list_tasks(&runtime, agent, params, history),
        _ => Err(ApiError(-32601, "Metode tidak didukung.")),
    };
    reply(response)
}

fn response_task(mut task: Task, count: usize) -> Value {
    task.history
        .drain(..task.history.len().saturating_sub(count));
    let mut value = json!(task);
    if count == 0 {
        value
            .as_object_mut()
            .expect("tugas berupa objek")
            .remove("history");
    }
    value
}

fn list_tasks(
    runtime: &Runtime,
    agent: &Agent,
    params: &Value,
    history: usize,
) -> ApiResult<Value> {
    let keys = runtime.list(&agent.id, params)?;
    let size = params["pageSize"].as_u64().unwrap_or(25).clamp(1, 100) as usize;
    let cursor = match params["pageToken"]
        .as_str()
        .filter(|token| !token.is_empty())
    {
        Some(token) => {
            keys.iter()
                .position(|(_, id)| id == token)
                .ok_or(ApiError(-32602, "pageToken tidak valid."))?
                + 1
        }
        None => 0,
    };
    let end = cursor.saturating_add(size).min(keys.len());
    let items = keys[cursor..end]
        .iter()
        .map(|(_, id)| {
            runtime
                .get(&agent.id, id)
                .map(|task| response_task(task, history))
        })
        .collect::<ApiResult<Vec<_>>>()?;
    Ok(json!({
        "tasks": items, "totalSize": keys.len(), "pageSize": size,
        "nextPageToken": if end < keys.len() { &keys[end - 1].1 } else { "" },
    }))
}
