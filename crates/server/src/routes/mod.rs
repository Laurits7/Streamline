pub(crate) mod account;
mod backups;
mod blocks;
mod calendar;
mod days;
mod federation;
pub mod focus;
mod forges;
mod goals;
pub mod groups;
mod log;
mod occasions;
pub mod places;
pub mod projects;
mod push;
mod series;
mod sync;
pub mod tasks;
mod templates;
mod tracking;
pub mod workflows;

use axum::http::{HeaderValue, header};
use axum::{
    Router,
    routing::{get, patch, post},
};
use tower_http::{
    compression::CompressionLayer, set_header::SetResponseHeaderLayer, trace::TraceLayer,
};

use crate::AppState;

/// The OpenAPI 3.1 description of `/api/v1`, generated from the handlers' annotations.
#[derive(utoipa::OpenApi)]
#[openapi(
    info(
        title = "Streamline API",
        description = "Self-hosted household todo and day planner. Authenticate with the session cookie or `Authorization: Bearer <token>` (create tokens in Settings). Ids are ULIDs; clients may supply their own when creating records. Every record has `rev`; `GET /sync?since=<rev>` returns what changed, including deletions (`deleted_at`). Updates made offline can send `base` (the values the edited fields had) and `edited_at`: the server merges them with newer changes field by field and lists any `conflicts` in the response.",
    ),
    servers((url = "/api/v1")),
    modifiers(&Security),
    security(("bearer" = []), ("cookie" = [])),
    paths(
        account::setup_status, account::setup, account::login, account::logout, account::me,
        account::patch_me, account::change_password, account::list_tokens, account::create_token,
        account::revoke_token, account::list_users, account::create_user, account::patch_user,
        account::delete_user,
        account::patch_prefs, crate::digest::preview, crate::print::create, crate::print::get, crate::print::complete, focus::get_focus, focus::post_focus,
        groups::list, groups::directory, groups::create, groups::patch, groups::delete, groups::add_member, groups::remove_member,
        workflows::list, workflows::create, workflows::patch, workflows::delete, workflows::start,
        places::list, places::create, places::patch, places::delete,
        series::list, series::all_stats, series::create, series::patch, series::delete,
        calendar::get_account, calendar::put_account, calendar::patch_account, calendar::delete_account, calendar::test, calendar::sync_now, calendar::patch_calendar, calendar::put_event_project,
        federation::create_invite, federation::remote_members, federation::remove_member, federation::join_here, federation::feed, federation::events, federation::forward, federation::leave_here, federation::list_joins, federation::create_join, federation::sync_join, federation::delete_join,
        forges::list, forges::test, forges::create, forges::patch, forges::sync_now, forges::delete,
        occasions::calendar, occasions::search, occasions::load, occasions::create_person, occasions::patch_person, occasions::delete_person, occasions::put_template,
        blocks::create_template, blocks::patch_template, blocks::delete_template, blocks::create_week, blocks::patch_week, blocks::delete_week, blocks::apply_template, blocks::create_block, blocks::patch_block, blocks::delete_block, blocks::suggest,
        tracking::put_record, tracking::put_health, tracking::delete_health, tracking::summary, tracking::day_streaks, tracking::glance, tracking::create_metric, tracking::patch_metric, tracking::delete_metric, tracking::create_entry, tracking::patch_entry, tracking::delete_entry, tracking::metric_csv, tracking::import_csv, tracking::export,
        goals::create, goals::patch, goals::delete, goals::put_check, goals::delete_check, goals::all_progress, goals::review, goals::reviews,
        push::key, push::subscribe, push::unsubscribe, push::test,
        backups::list, backups::create, backups::download,
        sync::sync, sync::events, sync::today, sync::task_types,
        projects::list, projects::create, projects::patch, projects::delete,
        tasks::list, tasks::create, tasks::get_one, tasks::patch, tasks::delete,
        templates::list, templates::create, templates::patch, templates::delete,
        days::get_day, log::get_log, days::add_entry, days::put_plan, days::delete_plan, days::patch_entry, days::delete_entry,
    ),
    tags(
        (name = "account", description = "Setup, sign-in, profile and API tokens"),
        (name = "users", description = "User management (admins)"),
        (name = "sync", description = "Change feed and live events"),
        (name = "projects", description = "Projects and subprojects"),
        (name = "tasks", description = "Tasks"),
        (name = "days", description = "The day plan"),
        (name = "focus", description = "Focus (Pomodoro) timer"),
        (name = "routines", description = "Recurring tasks and routines"),
        (name = "places", description = "Places where tasks are done"),
        (name = "workflows", description = "Multi-step workflow templates"),
        (name = "groups", description = "Groups and shared ownership"),
        (name = "calendar", description = "Calendar account (CalDAV) and calendars"),
        (name = "federation", description = "Sharing projects with people on other Streamline servers"),
        (name = "forges", description = "Tasks from GitHub, GitLab and Gitea/Forgejo"),
        (name = "occasions", description = "Nameday calendar, people, birthdays and namedays"),
        (name = "tracking", description = "Reflection, metrics, day summary and export (personal)"),
        (name = "goals", description = "Long-term goals, milestones and reviews"),
    )
)]
pub struct ApiDoc;

struct Security;

impl utoipa::Modify for Security {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        use utoipa::openapi::security::{
            ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme,
        };
        let c = openapi.components.get_or_insert_with(Default::default);
        c.add_security_scheme(
            "bearer",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
        );
        c.add_security_scheme(
            "cookie",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(
                crate::auth::SESSION_COOKIE,
            ))),
        );
    }
}

async fn openapi_json() -> axum::Json<utoipa::openapi::OpenApi> {
    axum::Json(<ApiDoc as utoipa::OpenApi>::openapi())
}

/// A small page rendering the OpenAPI document. The viewer comes from a CDN, pinned to
/// one version with an integrity hash; the page gets its own, looser CSP.
async fn api_docs() -> impl axum::response::IntoResponse {
    (
        [(
            axum::http::header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; script-src 'self' https://cdn.jsdelivr.net; style-src 'self' 'unsafe-inline' https:; font-src 'self' https: data:; img-src 'self' data: https:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'",
        )],
        axum::response::Html(
            r#"<!doctype html><html><head><meta charset="utf-8"><title>Streamline API</title>
<meta name="viewport" content="width=device-width, initial-scale=1"></head><body>
<script id="api-reference" data-url="/api/v1/openapi.json"></script>
<script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference@1.73.0/dist/browser/standalone.js" integrity="sha384-OKyMdsDX84ypSZEhVun8YElXk5c2GQaH3EXPOc6ItmVcLDUAvKHYwvDLvAgsqVtB" crossorigin="anonymous"></script>
</body></html>"#,
        ),
    )
}

/// Defence in depth for the app (security review, D-67): only our own scripts run (no
/// inline scripts), no framing by other sites, no MIME sniffing, no referrer leaks.
const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; manifest-src 'self'; worker-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'";

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/setup", get(account::setup_status).post(account::setup))
        .route("/auth/login", post(account::login))
        .route("/auth/logout", post(account::logout))
        .route("/me", get(account::me).patch(account::patch_me))
        .route("/me/password", post(account::change_password))
        .route(
            "/tokens",
            get(account::list_tokens).post(account::create_token),
        )
        .route("/tokens/{id}", axum::routing::delete(account::revoke_token))
        .route(
            "/users",
            get(account::list_users).post(account::create_user),
        )
        .route(
            "/users/{id}",
            patch(account::patch_user).delete(account::delete_user),
        )
        .route("/me/prefs", patch(account::patch_prefs))
        .route("/me/digest", get(crate::digest::preview))
        .route("/print/sheets", post(crate::print::create))
        .route(
            "/reconcile/{token}",
            get(crate::print::get).post(crate::print::complete),
        )
        .route("/focus", get(focus::get_focus).post(focus::post_focus))
        .route("/groups", get(groups::list).post(groups::create))
        .route("/groups/{id}", patch(groups::patch).delete(groups::delete))
        .route("/groups/{id}/members", post(groups::add_member))
        .route(
            "/groups/{id}/members/{user_id}",
            axum::routing::delete(groups::remove_member),
        )
        .route("/users/directory", get(groups::directory))
        .route(
            "/task-templates",
            get(templates::list).post(templates::create),
        )
        .route(
            "/task-templates/{id}",
            patch(templates::patch).delete(templates::delete),
        )
        .route("/workflows", get(workflows::list).post(workflows::create))
        .route(
            "/workflows/{id}",
            patch(workflows::patch).delete(workflows::delete),
        )
        .route("/workflows/{id}/start", post(workflows::start))
        .route("/places", get(places::list).post(places::create))
        .route("/places/{id}", patch(places::patch).delete(places::delete))
        .route("/series", get(series::list).post(series::create))
        .route("/series/stats", get(series::all_stats))
        .route("/series/{id}", patch(series::patch).delete(series::delete))
        .route(
            "/calendar/account",
            get(calendar::get_account)
                .put(calendar::put_account)
                .patch(calendar::patch_account)
                .delete(calendar::delete_account),
        )
        .route("/calendar/test", post(calendar::test))
        .route("/calendar/sync", post(calendar::sync_now))
        .route("/calendars/{id}", patch(calendar::patch_calendar))
        .route("/projects/{id}/invites", post(federation::create_invite))
        .route(
            "/projects/{id}/remote-members",
            get(federation::remote_members),
        )
        .route("/federation/join", post(federation::join_here))
        .route(
            "/federation/joins",
            get(federation::list_joins).post(federation::create_join),
        )
        .route(
            "/federation/joins/{id}",
            axum::routing::delete(federation::delete_join),
        )
        .route("/federation/joins/{id}/sync", post(federation::sync_join))
        .route(
            "/federation/links/{id}",
            axum::routing::delete(federation::remove_member),
        )
        .route("/federation/links/{id}/feed", get(federation::feed))
        .route("/federation/links/{id}/events", get(federation::events))
        .route("/federation/links/{id}/forward", post(federation::forward))
        .route(
            "/federation/links/{id}/self",
            axum::routing::delete(federation::leave_here),
        )
        .route("/forges", get(forges::list).post(forges::create))
        .route("/forges/test", post(forges::test))
        .route("/forges/{id}", patch(forges::patch).delete(forges::delete))
        .route("/forges/{id}/sync", post(forges::sync_now))
        .route(
            "/calendar/event-projects",
            axum::routing::put(calendar::put_event_project),
        )
        .route("/namedays", get(occasions::calendar).post(occasions::load))
        .route("/namedays/search", get(occasions::search))
        .route("/people", post(occasions::create_person))
        .route(
            "/people/{id}",
            patch(occasions::patch_person).delete(occasions::delete_person),
        )
        .route(
            "/occasion-templates/{kind}",
            axum::routing::put(occasions::put_template),
        )
        .route("/day-templates", post(blocks::create_template))
        .route(
            "/day-templates/{id}",
            patch(blocks::patch_template).delete(blocks::delete_template),
        )
        .route("/week-templates", post(blocks::create_week))
        .route(
            "/week-templates/{id}",
            patch(blocks::patch_week).delete(blocks::delete_week),
        )
        .route("/days/{date}/apply-template", post(blocks::apply_template))
        .route("/days/{date}/blocks", post(blocks::create_block))
        .route("/days/{date}/suggest", post(blocks::suggest))
        .route(
            "/time-blocks/{id}",
            patch(blocks::patch_block).delete(blocks::delete_block),
        )
        .route(
            "/days/{date}/record",
            axum::routing::put(tracking::put_record),
        )
        .route(
            "/days/{date}/health",
            axum::routing::put(tracking::put_health).delete(tracking::delete_health),
        )
        .route("/days/{date}/summary", get(tracking::summary))
        .route("/day-streaks", get(tracking::day_streaks))
        .route("/summaries", get(tracking::glance))
        .route("/metrics", post(tracking::create_metric))
        .route(
            "/metrics/{id}",
            patch(tracking::patch_metric).delete(tracking::delete_metric),
        )
        .route("/metrics/{id}/entries", post(tracking::create_entry))
        .route("/metrics/{id}/csv", get(tracking::metric_csv))
        // CSV imports may be larger than the default 2 MB body limit.
        .route(
            "/metrics/{id}/import",
            post(tracking::import_csv).layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024)),
        )
        .route(
            "/metric-entries/{id}",
            patch(tracking::patch_entry).delete(tracking::delete_entry),
        )
        .route("/export", get(tracking::export))
        .route("/goals", post(goals::create))
        .route("/goals/progress", get(goals::all_progress))
        .route("/goals/review", post(goals::review))
        .route("/goals/{id}", patch(goals::patch).delete(goals::delete))
        .route("/goals/{id}/reviews", get(goals::reviews))
        .route(
            "/goals/{id}/checks/{date}",
            axum::routing::put(goals::put_check).delete(goals::delete_check),
        )
        .route("/push/key", get(push::key))
        .route("/push/subscriptions", post(push::subscribe))
        .route("/push/subscriptions/remove", post(push::unsubscribe))
        .route("/push/test", post(push::test))
        .route("/admin/backups", get(backups::list).post(backups::create))
        .route("/admin/backups/{name}", get(backups::download))
        .route("/sync", get(sync::sync))
        .route("/events", get(sync::events))
        .route("/today", get(sync::today))
        .route("/task-types", get(sync::task_types))
        .route("/projects", get(projects::list).post(projects::create))
        .route(
            "/projects/{id}",
            patch(projects::patch).delete(projects::delete),
        )
        .route("/tasks", get(tasks::list).post(tasks::create))
        .route(
            "/tasks/{id}",
            get(tasks::get_one)
                .patch(tasks::patch)
                .delete(tasks::delete),
        )
        .route("/days/{date}", get(days::get_day))
        .route("/days/{date}/entries", post(days::add_entry))
        .route("/days/{date}/log", get(log::get_log))
        .route(
            "/days/{date}/plan",
            axum::routing::put(days::put_plan).delete(days::delete_plan),
        )
        .route(
            "/day-entries/{id}",
            patch(days::patch_entry).delete(days::delete_entry),
        )
        .route("/openapi.json", get(openapi_json))
        // Edits to projects shared from another server go there (Phase 8).
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            crate::federation::forward_replica_writes,
        ));
    let _ = state.api.set(api.clone().with_state(state.clone()));

    Router::new()
        .nest("/api/v1", api)
        .route("/api/docs", get(api_docs))
        .route("/healthz", get(|| async { "ok" }))
        .fallback(crate::static_files::serve)
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(CSP),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ))
        // A bug that panics fails one request (500) instead of the whole server.
        .layer(tower_http::catch_panic::CatchPanicLayer::new())
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
