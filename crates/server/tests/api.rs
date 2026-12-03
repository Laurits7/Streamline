//! End-to-end API tests against a real (temporary) SQLite database.

use std::net::SocketAddr;

use axum::{
    Router,
    body::Body,
    extract::ConnectInfo,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use streamline::{AppState, config::Config};
use tower::ServiceExt;

struct T {
    app: Router,
    state: AppState,
}

async fn setup() -> T {
    let dir = std::env::temp_dir().join(format!("streamline-test-{}", ulid::Ulid::new()));
    let (app, state) = streamline::build(Config::for_tests(dir)).await.unwrap();
    T { app, state }
}

impl T {
    async fn req(
        &self,
        method: &str,
        path: &str,
        auth: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value, Option<String>) {
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, "localhost:3000");
        if let Some(a) = auth {
            b = if a.starts_with("slt_") {
                b.header(header::AUTHORIZATION, format!("Bearer {a}"))
            } else {
                b.header(header::COOKIE, format!("sl_session={a}"))
            };
        }
        let body = match body {
            Some(v) => {
                b = b.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            }
            None => Body::empty(),
        };
        let mut req = b.body(body).unwrap();
        req.extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 9999))));
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let cookie = res
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .and_then(|c| c.split(';').next())
            .and_then(|kv| kv.strip_prefix("sl_session="))
            .map(String::from);
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json, cookie)
    }

    /// First-run setup; returns the admin's session token.
    async fn admin(&self) -> String {
        let (s, _, cookie) = self
            .req(
                "POST",
                "/api/v1/setup",
                None,
                Some(json!({"username": "admin", "password": "password123"})),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
        cookie.unwrap()
    }

    async fn user(&self, admin: &str, name: &str) -> String {
        let (s, _, _) = self
            .req(
                "POST",
                "/api/v1/users",
                Some(admin),
                Some(json!({"username": name, "password": "password123"})),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
        let (s, _, cookie) = self
            .req(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(json!({"username": name, "password": "password123"})),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
        cookie.unwrap()
    }
}

#[tokio::test]
async fn setup_login_and_me() {
    let t = setup().await;
    let (_, v, _) = t.req("GET", "/api/v1/setup", None, None).await;
    assert_eq!(v["needs_setup"], true);
    let admin = t.admin().await;
    let (s, v, _) = t.req("GET", "/api/v1/me", Some(&admin), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["username"], "admin");
    assert_eq!(v["is_admin"], true);
    // Setup can only run once.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/setup",
            None,
            Some(json!({"username": "x", "password": "password123"})),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // Wrong password.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({"username": "admin", "password": "nope-nope"})),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // Unauthenticated.
    let (s, _, _) = t.req("GET", "/api/v1/me", None, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // Logout invalidates the session.
    let (s, _, _) = t
        .req("POST", "/api/v1/auth/logout", Some(&admin), None)
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _, _) = t.req("GET", "/api/v1/me", Some(&admin), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn api_tokens() {
    let t = setup().await;
    let admin = t.admin().await;
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/tokens",
            Some(&admin),
            Some(json!({"name": "laptop"})),
        )
        .await;
    let token = v["token"].as_str().unwrap().to_string();
    let id = v["info"]["id"].as_str().unwrap().to_string();
    let (s, v, _) = t.req("GET", "/api/v1/me", Some(&token), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["username"], "admin");
    t.req(
        "DELETE",
        &format!("/api/v1/tokens/{id}"),
        Some(&admin),
        None,
    )
    .await;
    let (s, _, _) = t.req("GET", "/api/v1/me", Some(&token), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn cross_origin_writes_are_rejected() {
    let t = setup().await;
    let admin = t.admin().await;
    let mut req = Request::builder()
        .method("POST")
        .uri("/api/v1/tasks")
        .header(header::HOST, "localhost:3000")
        .header(header::ORIGIN, "http://evil.example")
        .header(header::COOKIE, format!("sl_session={admin}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"title": "x"}).to_string()))
        .unwrap();
    req.extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 1))));
    let res = t.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn projects_tasks_and_privacy() {
    let t = setup().await;
    let admin = t.admin().await;
    let bob = t.user(&admin, "bob").await;

    let (s, p, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&admin),
            Some(json!({"name": "House"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let pid = p["id"].as_str().unwrap();
    let (s, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Fix bike", "project_id": pid, "difficulty": 2})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let tid = task["id"].as_str().unwrap();
    assert_eq!(task["task_type_id"], "tt_carry_on");

    // Validation.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "x", "difficulty": 9})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "  "})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Complete, records who.
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&admin),
            Some(json!({"status": "done"})),
        )
        .await;
    assert_eq!(v["status"], "done");
    assert!(v["completed_by"].is_string());
    // Clearing a field with null.
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&admin),
            Some(json!({"difficulty": null})),
        )
        .await;
    assert!(v["difficulty"].is_null());

    // Bob sees nothing of admin's and cannot touch it.
    let (_, v, _) = t.req("GET", "/api/v1/sync", Some(&bob), None).await;
    assert_eq!(v["projects"].as_array().unwrap().len(), 0);
    assert_eq!(v["tasks"].as_array().unwrap().len(), 0);
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&bob),
            Some(json!({"title": "hacked"})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&bob),
            Some(json!({"title": "x", "project_id": pid})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Delta sync after deleting the project returns tombstones.
    let (_, v, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let rev = v["rev"].as_i64().unwrap();
    t.req(
        "DELETE",
        &format!("/api/v1/projects/{pid}"),
        Some(&admin),
        None,
    )
    .await;
    let (_, v, _) = t
        .req(
            "GET",
            &format!("/api/v1/sync?since={rev}"),
            Some(&admin),
            None,
        )
        .await;
    assert!(v["projects"][0]["deleted_at"].is_string());
    assert!(v["tasks"][0]["deleted_at"].is_string());
}

#[tokio::test]
async fn client_ids_are_idempotent() {
    let t = setup().await;
    let admin = t.admin().await;
    let id = ulid::Ulid::new().to_string();
    let body = json!({"id": id, "title": "Once"});
    let (s1, _, _) = t
        .req("POST", "/api/v1/tasks", Some(&admin), Some(body.clone()))
        .await;
    let (s2, _, _) = t
        .req("POST", "/api/v1/tasks", Some(&admin), Some(body))
        .await;
    assert_eq!((s1, s2), (StatusCode::OK, StatusCode::OK));
    let (_, v, _) = t.req("GET", "/api/v1/tasks", Some(&admin), None).await;
    assert_eq!(v.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn day_plan_and_rollover() {
    let t = setup().await;
    let admin = t.admin().await;
    let (_, v, _) = t.req("GET", "/api/v1/today", Some(&admin), None).await;
    let today = v["date"].as_str().unwrap().to_string();

    let (_, carry, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Call dentist", "day": today})),
        )
        .await;
    let (_, expire, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Vitamins", "day": today, "task_type_id": "tt_expires"})),
        )
        .await;
    let (_, day, _) = t
        .req("GET", &format!("/api/v1/days/{today}"), Some(&admin), None)
        .await;
    assert_eq!(day["entries"].as_array().unwrap().len(), 2);

    // Pretend both were planned 2 days ago and the rollover hasn't run since.
    sqlx::query("UPDATE day_entries SET date = date(?, '-2 day')")
        .bind(&today)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();

    let (_, day, _) = t
        .req("GET", &format!("/api/v1/days/{today}"), Some(&admin), None)
        .await;
    let entries = day["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "only the carry-on task moves to today");
    assert_eq!(entries[0]["task_id"], carry["id"]);
    let tasks = day["tasks"].as_array().unwrap();
    let c = tasks.iter().find(|x| x["id"] == carry["id"]).unwrap();
    assert_eq!(c["carry_count"], 2);
    let (_, e, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{}", expire["id"].as_str().unwrap()),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(e["status"], "missed");

    // Running again is a no-op.
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (_, day2, _) = t
        .req("GET", &format!("/api/v1/days/{today}"), Some(&admin), None)
        .await;
    assert_eq!(day2["entries"], day["entries"]);

    // Planning the task on another day moves its single entry (snooze).
    let tomorrow = (chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap()
        + chrono::Duration::days(1))
    .format("%Y-%m-%d")
    .to_string();
    let entry_id = entries[0]["id"].as_str().unwrap();
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/day-entries/{entry_id}"),
            Some(&admin),
            Some(json!({"date": tomorrow, "start_time": "09:30"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["start_time"], "09:30");
    let (_, day, _) = t
        .req("GET", &format!("/api/v1/days/{today}"), Some(&admin), None)
        .await;
    assert_eq!(day["entries"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn subprojects() {
    let t = setup().await;
    let admin = t.admin().await;
    let mk = |name: &'static str, parent: Option<String>| {
        let admin = admin.clone();
        let t = &t;
        async move {
            let (s, v, _) = t
                .req("POST", "/api/v1/projects", Some(&admin), Some(json!({"name": name, "parent_id": parent, "color": if parent.is_none() { Some("#16a34a") } else { None }})))
                .await;
            assert_eq!(s, StatusCode::OK, "{v}");
            v
        }
    };
    let paper = mk("Paper", None).await;
    let pid = paper["id"].as_str().unwrap().to_string();
    let writing = mk("Writing", Some(pid.clone())).await;
    let wid = writing["id"].as_str().unwrap().to_string();
    let draft = mk("Draft", Some(wid.clone())).await;
    let did = draft["id"].as_str().unwrap().to_string();
    assert_eq!(writing["parent_id"], pid);
    assert_eq!(draft["color"], "#16a34a", "subprojects inherit the colour");

    // No cycles: a project can't move under itself or a descendant.
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{pid}"),
            Some(&admin),
            Some(json!({"parent_id": did})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{pid}"),
            Some(&admin),
            Some(json!({"parent_id": pid})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Moving to the top level and back is fine.
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{did}"),
            Some(&admin),
            Some(json!({"parent_id": null})),
        )
        .await;
    assert!(v["parent_id"].is_null());
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{did}"),
            Some(&admin),
            Some(json!({"parent_id": wid})),
        )
        .await;
    assert_eq!(v["parent_id"], wid);

    // Another user's project can't be used as a parent.
    let bob = t.user(&admin, "bob").await;
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&bob),
            Some(json!({"name": "x", "parent_id": pid})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Archiving cascades down the tree.
    t.req(
        "PATCH",
        &format!("/api/v1/projects/{pid}"),
        Some(&admin),
        Some(json!({"archived": true})),
    )
    .await;
    let (_, v, _) = t.req("GET", "/api/v1/projects", Some(&admin), None).await;
    assert!(
        v.as_array()
            .unwrap()
            .iter()
            .all(|p| p["archived_at"].is_string())
    );
    t.req(
        "PATCH",
        &format!("/api/v1/projects/{pid}"),
        Some(&admin),
        Some(json!({"archived": false})),
    )
    .await;

    // Deleting removes the whole subtree and its tasks.
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Write intro", "project_id": did})),
        )
        .await;
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/projects/{pid}"),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v, _) = t.req("GET", "/api/v1/projects", Some(&admin), None).await;
    assert_eq!(v.as_array().unwrap().len(), 0);
    let (s, _, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{}", task["id"].as_str().unwrap()),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn profile_preferences() {
    let t = setup().await;
    let admin = t.admin().await;
    let (_, v, _) = t.req("GET", "/api/v1/me", Some(&admin), None).await;
    assert_eq!(
        (v["locale"].as_str(), v["week_start"].as_i64()),
        (Some(""), Some(1))
    );
    let (s, v, _) = t
        .req("PATCH", "/api/v1/me", Some(&admin), Some(json!({"locale": "et-EE", "week_start": 7, "timezone": "Europe/Tallinn", "day_end": "03:30"})))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["locale"], "et-EE");
    assert_eq!(v["week_start"], 7);
    for bad in [
        json!({"locale": "en_GB!"}),
        json!({"week_start": 0}),
        json!({"timezone": "Mars/Base"}),
        json!({"day_end": "25:00"}),
    ] {
        let (s, _, _) = t
            .req("PATCH", "/api/v1/me", Some(&admin), Some(bad.clone()))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }
}

#[tokio::test]
async fn openapi_document_covers_the_api() {
    let t = setup().await;
    // Public: no auth needed to read the API description.
    let (s, v, _) = t.req("GET", "/api/v1/openapi.json", None, None).await;
    assert_eq!(s, StatusCode::OK);
    assert!(v["openapi"].as_str().unwrap().starts_with("3."));
    let paths = v["paths"].as_object().unwrap();
    for p in [
        "/setup",
        "/auth/login",
        "/me",
        "/tokens",
        "/users/{id}",
        "/sync",
        "/events",
        "/today",
        "/projects",
        "/projects/{id}",
        "/tasks",
        "/tasks/{id}",
        "/days/{date}",
        "/days/{date}/entries",
        "/day-entries/{id}",
    ] {
        assert!(paths.contains_key(p), "missing {p}");
    }
    let schemas = v["components"]["schemas"].as_object().unwrap();
    for s in [
        "Task",
        "Project",
        "DayEntry",
        "SyncResponse",
        "CreateTask",
        "PatchProject",
        "Problem",
    ] {
        assert!(schemas.contains_key(s), "missing schema {s}");
    }
    assert!(v["components"]["securitySchemes"]["bearer"].is_object());
}

#[tokio::test]
async fn planning_state_and_free_time() {
    let t = setup().await;
    let admin = t.admin().await;
    let (_, me, _) = t.req("GET", "/api/v1/me", Some(&admin), None).await;
    assert_eq!(me["plan_mode"], "evening");
    assert_eq!(
        (
            me["day_window_start"].as_str(),
            me["day_window_end"].as_str()
        ),
        (Some("08:00"), Some("22:00"))
    );
    for bad in [
        json!({"plan_mode": "noon"}),
        json!({"plan_time_evening": "9pm"}),
        json!({"day_window_start": "22:00"}),
    ] {
        let (s, _, _) = t
            .req("PATCH", "/api/v1/me", Some(&admin), Some(bad.clone()))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }
    let (_, v, _) = t.req("GET", "/api/v1/today", Some(&admin), None).await;
    // Free time is measured on a future day (today only counts what's left of it).
    let day = (chrono::NaiveDate::parse_from_str(v["date"].as_str().unwrap(), "%Y-%m-%d").unwrap()
        + chrono::Duration::days(1))
    .format("%Y-%m-%d")
    .to_string();

    // Unplanned day: no plan, the whole 14 h window is free.
    let (_, dv, _) = t
        .req("GET", &format!("/api/v1/days/{day}"), Some(&admin), None)
        .await;
    assert!(dv["plan"].is_null());
    assert_eq!(dv["free_min"], 840);

    // A 90-min scheduled task takes free time; a 30-min unscheduled one counts as planned.
    let (_, a, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Meeting", "estimate_min": 90, "day": day})),
        )
        .await;
    t.req(
        "POST",
        "/api/v1/tasks",
        Some(&admin),
        Some(json!({"title": "Email", "estimate_min": 30, "day": day})),
    )
    .await;
    let (_, dv, _) = t
        .req("GET", &format!("/api/v1/days/{day}"), Some(&admin), None)
        .await;
    let entry = dv["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["task_id"] == a["id"])
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    t.req(
        "PATCH",
        &format!("/api/v1/day-entries/{entry}"),
        Some(&admin),
        Some(json!({"start_time": "10:00"})),
    )
    .await;
    let (_, dv, _) = t
        .req("GET", &format!("/api/v1/days/{day}"), Some(&admin), None)
        .await;
    assert_eq!(
        (dv["free_min"].as_i64(), dv["planned_min"].as_i64()),
        (Some(750), Some(30))
    );

    // Draft (wizard step 2) -> planned; going back into the wizard keeps it planned.
    let (s, p, _) = t
        .req(
            "PUT",
            &format!("/api/v1/days/{day}/plan"),
            Some(&admin),
            Some(json!({"status": "draft", "step": 2})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        (p["status"].as_str(), p["step"].as_i64()),
        (Some("draft"), Some(2))
    );
    let (_, p, _) = t
        .req(
            "PUT",
            &format!("/api/v1/days/{day}/plan"),
            Some(&admin),
            Some(json!({"status": "planned", "step": 4})),
        )
        .await;
    assert_eq!(p["status"], "planned");
    assert!(p["planned_at"].is_string());
    let (_, p, _) = t
        .req(
            "PUT",
            &format!("/api/v1/days/{day}/plan"),
            Some(&admin),
            Some(json!({"status": "draft", "step": 1})),
        )
        .await;
    assert_eq!(
        (p["status"].as_str(), p["step"].as_i64()),
        (Some("planned"), Some(1))
    );
    let (s, _, _) = t
        .req(
            "PUT",
            &format!("/api/v1/days/{day}/plan"),
            Some(&admin),
            Some(json!({"status": "done"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, sync, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    assert_eq!(sync["day_plans"][0]["status"], "planned");

    // Unplanning.
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/days/{day}/plan"),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, dv, _) = t
        .req("GET", &format!("/api/v1/days/{day}"), Some(&admin), None)
        .await;
    assert!(dv["plan"].is_null());
}

#[tokio::test]
async fn planning_reminders_fire_once_and_skip_planned_days() {
    let t = setup().await;
    let admin = t.admin().await;
    // Planning times equal to the day end are always in the past for the current logical day.
    let (_, me, _) = t
        .req("PATCH", "/api/v1/me", Some(&admin), Some(json!({"timezone": "UTC", "day_end": "04:00", "plan_mode": "both", "plan_time_morning": "04:00", "plan_time_evening": "04:00"})))
        .await;
    let user = streamline::auth::load_user(&t.state, me["id"].as_str().unwrap())
        .await
        .unwrap()
        .unwrap();
    let (_, v, _) = t.req("GET", "/api/v1/today", Some(&admin), None).await;
    let today = v["date"].as_str().unwrap().to_string();

    // Today is already planned: only the evening reminder (for tomorrow) goes out.
    t.req(
        "PUT",
        &format!("/api/v1/days/{today}/plan"),
        Some(&admin),
        Some(json!({"status": "planned"})),
    )
    .await;
    let mut events = t.state.bus.subscribe();
    let sent = streamline::reminders::run_for_user(&t.state, &user)
        .await
        .unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].kind, "plan_evening");
    assert!(sent[0].url.starts_with("/plan/") && !sent[0].url.ends_with(&today));
    // Delivery runs in the background (it also pushes to devices).
    let ev = tokio::time::timeout(std::time::Duration::from_secs(2), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ev.kind, "notification");
    assert_eq!(ev.audience, std::slice::from_ref(&user.id));

    // Never twice.
    assert!(
        streamline::reminders::run_for_user(&t.state, &user)
            .await
            .unwrap()
            .is_empty()
    );

    // An unplanned today gets its morning reminder.
    t.req(
        "DELETE",
        &format!("/api/v1/days/{today}/plan"),
        Some(&admin),
        None,
    )
    .await;
    let sent = streamline::reminders::run_for_user(&t.state, &user)
        .await
        .unwrap();
    assert_eq!(
        sent.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(),
        ["plan_morning"]
    );
}

#[tokio::test]
async fn focus_timer_lifecycle() {
    let t = setup().await;
    let admin = t.admin().await;
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Write report", "estimate_min": 60})),
        )
        .await;
    let tid = task["id"].as_str().unwrap().to_string();

    let (_, v, _) = t.req("GET", "/api/v1/focus", Some(&admin), None).await;
    assert_eq!(v["timer"]["phase"], "idle");
    assert!(v["server_now"].as_i64().unwrap() > 0);

    // Start: work runs; the task becomes "in progress".
    let (s, v, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&admin),
            Some(json!({"action": "start", "task_id": tid})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        (
            v["timer"]["phase"].as_str(),
            v["timer"]["length_min"].as_i64()
        ),
        (Some("work"), Some(25))
    );
    assert!(v["timer"]["running_since_ms"].is_number());
    let (_, task, _) = t
        .req("GET", &format!("/api/v1/tasks/{tid}"), Some(&admin), None)
        .await;
    assert!(task["started_at"].is_string());

    // Pretend 26 minutes passed: syncing completes the work interval and starts the break.
    sqlx::query("UPDATE focus_timers SET running_since = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-26 minutes')")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&admin),
            Some(json!({"action": "sync"})),
        )
        .await;
    assert_eq!(v["timer"]["phase"], "short_break");
    assert_eq!(v["timer"]["cycle_done"], 1);
    let (_, task, _) = t
        .req("GET", &format!("/api/v1/tasks/{tid}"), Some(&admin), None)
        .await;
    assert_eq!(
        task["actual_min"], 25,
        "completed work counts as actual time"
    );
    let (_, sync, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let sessions = sync["focus_sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(
        (
            sessions[0]["kind"].as_str(),
            sessions[0]["minutes"].as_i64(),
            sessions[0]["completed"].as_bool()
        ),
        (Some("work"), Some(25), Some(true))
    );
    assert_eq!(sync["focus_timer"]["phase"], "short_break");

    // Pause/resume/skip/stop.
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&admin),
            Some(json!({"action": "pause"})),
        )
        .await;
    assert!(v["timer"]["running_since_ms"].is_null());
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&admin),
            Some(json!({"action": "skip"})),
        )
        .await;
    assert_eq!(
        (
            v["timer"]["phase"].as_str(),
            v["timer"]["running_since_ms"].is_null()
        ),
        (Some("work"), true)
    );
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&admin),
            Some(json!({"action": "resume"})),
        )
        .await;
    assert!(v["timer"]["running_since_ms"].is_number());
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&admin),
            Some(json!({"action": "stop"})),
        )
        .await;
    assert_eq!(v["timer"]["phase"], "idle");

    // Validation and privacy.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&admin),
            Some(json!({"action": "dance"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let bob = t.user(&admin, "bob").await;
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&bob),
            Some(json!({"action": "start", "task_id": tid})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, v, _) = t.req("GET", "/api/v1/focus", Some(&bob), None).await;
    assert_eq!(v["timer"]["phase"], "idle", "each user has their own timer");
}

#[tokio::test]
async fn in_progress_prefs_and_focus_settings() {
    let t = setup().await;
    let admin = t.admin().await;
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Paint fence"})),
        )
        .await;
    let tid = task["id"].as_str().unwrap().to_string();
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&admin),
            Some(json!({"in_progress": true})),
        )
        .await;
    assert!(v["started_at"].is_string());
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{tid}"),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&admin),
            Some(json!({"status": "open"})),
        )
        .await;
    assert!(v["started_at"].is_null(), "reopening starts over");

    // Preferences merge by top-level key; null removes.
    t.req(
        "PATCH",
        "/api/v1/me/prefs",
        Some(&admin),
        Some(json!({"view:all": {"view": "board", "group": "status"}, "x": 1})),
    )
    .await;
    let (_, me, _) = t
        .req(
            "PATCH",
            "/api/v1/me/prefs",
            Some(&admin),
            Some(json!({"x": null, "view:inbox": {"view": "matrix"}})),
        )
        .await;
    assert_eq!(
        me["prefs"],
        json!({"view:all": {"view": "board", "group": "status"}, "view:inbox": {"view": "matrix"}})
    );
    let big = "x".repeat(70 * 1024);
    let (s, _, _) = t
        .req(
            "PATCH",
            "/api/v1/me/prefs",
            Some(&admin),
            Some(json!({"big": big})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Pomodoro settings.
    let (_, me, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&admin),
            Some(json!({"focus_work_min": 50, "focus_long_every": 3})),
        )
        .await;
    assert_eq!(
        (
            me["focus_work_min"].as_i64(),
            me["focus_long_every"].as_i64()
        ),
        (Some(50), Some(3))
    );
    let (s, _, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&admin),
            Some(json!({"focus_work_min": 0})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/focus",
            Some(&admin),
            Some(json!({"action": "start"})),
        )
        .await;
    assert_eq!(v["timer"]["length_min"], 50);
}

async fn today_of(t: &T, auth: &str) -> chrono::NaiveDate {
    let (_, v, _) = t.req("GET", "/api/v1/today", Some(auth), None).await;
    chrono::NaiveDate::parse_from_str(v["date"].as_str().unwrap(), "%Y-%m-%d").unwrap()
}
fn ymd(d: chrono::NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}
async fn occurrences(t: &T, auth: &str, series_id: &str) -> Vec<Value> {
    let (_, v, _) = t.req("GET", "/api/v1/tasks", Some(auth), None).await;
    let mut out: Vec<Value> = v
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["series_id"] == series_id)
        .cloned()
        .collect();
    out.sort_by_key(|x| x["occurrence_key"].as_str().unwrap().to_string());
    out
}

#[tokio::test]
async fn routines_create_occurrences_once() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let tomorrow = today + chrono::Duration::days(1);

    // Repeat daily: today and tomorrow exist (tomorrow so it can be planned tonight).
    let (s, daily, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&admin),
            Some(json!({"title": "Water plants", "mode": "repeat", "rrule": "FREQ=DAILY"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{daily}");
    assert_eq!(daily["task_type_id"], "tt_carry_on");
    let occ = occurrences(&t, &admin, daily["id"].as_str().unwrap()).await;
    assert_eq!(
        occ.iter()
            .map(|o| o["occurrence_date"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [ymd(today), ymd(tomorrow)]
    );
    assert_eq!(occ[0]["due_date"], ymd(today));

    // Syncing again doesn't duplicate; a deleted (skipped) occurrence never returns.
    t.req(
        "DELETE",
        &format!("/api/v1/tasks/{}", occ[1]["id"].as_str().unwrap()),
        Some(&admin),
        None,
    )
    .await;
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    sqlx::query("UPDATE series SET materialized_through = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    assert_eq!(
        occurrences(&t, &admin, daily["id"].as_str().unwrap())
            .await
            .len(),
        1
    );

    // Fixed time: planned on the timeline, "expires" by default.
    let (_, anchored, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Vitamins", "mode": "anchored", "rrule": "FREQ=DAILY", "start_time": "07:30", "duration_min": 5})))
        .await;
    assert_eq!(anchored["task_type_id"], "tt_expires");
    let (_, day, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{}", ymd(today)),
            Some(&admin),
            None,
        )
        .await;
    let vit = occurrences(&t, &admin, anchored["id"].as_str().unwrap()).await[0].clone();
    let entry = day["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["task_id"] == vit["id"])
        .expect("planned");
    assert_eq!(
        (entry["start_time"].as_str(), entry["duration_min"].as_i64()),
        (Some("07:30"), Some(5))
    );

    // N times per week: two slots for the current week, due at its end.
    let (_, laundry, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Laundry", "mode": "flexible", "times_per_window": 2, "window": "week"})))
        .await;
    assert_eq!(laundry["task_type_id"], "tt_window");
    let (ws, we) = streamline_domain::time::week_bounds(today, 1);
    let occ = occurrences(&t, &admin, laundry["id"].as_str().unwrap()).await;
    let this_week: Vec<_> = occ
        .iter()
        .filter(|o| o["occurrence_date"] == ymd(ws))
        .collect();
    assert_eq!(this_week.len(), 2);
    assert_eq!(this_week[0]["window_end"], ymd(we));
    assert_eq!(this_week[0]["due_date"], ymd(we));

    // Window progress counts the done slot, even after next week's slots were created
    // by viewing a day next week.
    t.req(
        "GET",
        &format!("/api/v1/days/{}", ymd(we + chrono::Duration::days(3))),
        Some(&admin),
        None,
    )
    .await;
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", this_week[0]["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    let (_, stats, _) = t
        .req("GET", "/api/v1/series/stats", Some(&admin), None)
        .await;
    let ls = stats
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["series_id"] == laundry["id"])
        .unwrap()
        .clone();
    assert_eq!(
        (ls["window_done"].as_i64(), ls["window_total"].as_i64()),
        (Some(1), Some(2)),
        "{ls}"
    );

    // A later day is filled in on demand when viewed.
    let later = today + chrono::Duration::days(10);
    let (_, day, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{}", ymd(later)),
            Some(&admin),
            None,
        )
        .await;
    assert!(
        day["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["series_id"] == daily["id"] && x["occurrence_date"] == ymd(later))
    );
    assert!(
        day["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["start_time"] == "07:30")
    );

    // Validation.
    for bad in [
        json!({"title": "x", "mode": "repeat", "rrule": "FREQ=HOURLY"}),
        json!({"title": "x", "mode": "repeat"}),
        json!({"title": "x", "mode": "anchored", "rrule": "FREQ=DAILY"}),
        json!({"title": "x", "mode": "flexible", "times_per_window": 2}),
        json!({"title": "x", "mode": "repeat", "rrule": "FREQ=DAILY", "dtstart": "2026-10-10", "until": "2026-10-01"}),
    ] {
        let (s, _, _) = t
            .req("POST", "/api/v1/series", Some(&admin), Some(bad.clone()))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }
}

#[tokio::test]
async fn routine_day_end_rules_and_streaks() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let yesterday = today - chrono::Duration::days(1);
    let (_, vit, _) = t.req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Vitamins", "mode": "repeat", "rrule": "FREQ=DAILY", "task_type_id": "tt_expires"}))).await;
    let (_, laundry, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Laundry", "mode": "flexible", "times_per_window": 1, "window": "week"})))
        .await;
    let vit_occ = occurrences(&t, &admin, vit["id"].as_str().unwrap()).await;
    let laundry_occ = occurrences(&t, &admin, laundry["id"].as_str().unwrap()).await;

    // Pretend today's vitamins were yesterday's and never planned, and the laundry week ended.
    sqlx::query("UPDATE tasks SET occurrence_date = ?1, due_date = ?1 WHERE id = ?2")
        .bind(ymd(yesterday))
        .bind(vit_occ[0]["id"].as_str().unwrap())
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE tasks SET window_end = ? WHERE id = ?")
        .bind(ymd(yesterday))
        .bind(laundry_occ[0]["id"].as_str().unwrap())
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let get = |id: &Value| {
        let id = id.as_str().unwrap().to_string();
        let t = &t;
        let admin = admin.clone();
        async move {
            t.req("GET", &format!("/api/v1/tasks/{id}"), Some(&admin), None)
                .await
                .1
        }
    };
    assert_eq!(
        get(&vit_occ[0]["id"]).await["status"],
        "missed",
        "an expiring routine missed without being planned"
    );
    assert_eq!(
        get(&laundry_occ[0]["id"]).await["status"],
        "missed",
        "window ended undone"
    );

    // With overflow = roll, an unfinished window task moves into the current window instead.
    sqlx::query("UPDATE task_types SET window_overflow = 'roll' WHERE id = 'tt_window'")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (_, other, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Vacuum", "mode": "flexible", "times_per_window": 1, "window": "week"})))
        .await;
    let vac = occurrences(&t, &admin, other["id"].as_str().unwrap()).await[0].clone();
    sqlx::query("UPDATE tasks SET window_end = ? WHERE id = ?")
        .bind(ymd(yesterday))
        .bind(vac["id"].as_str().unwrap())
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let v = get(&vac["id"]).await;
    assert_eq!(v["status"], "open");
    assert!(v["window_end"].as_str().unwrap() >= ymd(today).as_str());
    assert_eq!(v["carry_count"], 1);

    // Streaks: completing the next vitamins (moved to today) after yesterday's miss = 1.
    let tomorrow = today + chrono::Duration::days(1);
    let today_vit = occurrences(&t, &admin, vit["id"].as_str().unwrap())
        .await
        .into_iter()
        .find(|o| o["occurrence_date"] == ymd(tomorrow))
        .unwrap();
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{}", today_vit["id"].as_str().unwrap()),
            Some(&admin),
            Some(json!({"due_date": ymd(today), "status": "done"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, stats, _) = t
        .req("GET", "/api/v1/series/stats", Some(&admin), None)
        .await;
    let s = stats
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["series_id"] == vit["id"])
        .unwrap();
    assert_eq!(s["streak"], 1);
    assert_eq!(s["next_date"], ymd(today));
}

#[tokio::test]
async fn carry_on_routines_roll_on() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let start = today - chrono::Duration::days(14);
    let mk = |title: &'static str, ty: &'static str| {
        let (t, admin) = (&t, admin.clone());
        async move {
            t.req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": title, "mode": "repeat", "rrule": "FREQ=WEEKLY;BYDAY=MO,TH", "dtstart": ymd(start), "task_type_id": ty})))
                .await
                .1["id"]
                .as_str()
                .unwrap()
                .to_string()
        }
    };
    let chore = mk("Clean the bathroom", "tt_carry_on").await;
    let gym = mk("Gym", "tt_expires").await;
    // The past two weeks' Mondays and Thursdays, left undone (created by catching up).
    sqlx::query("UPDATE series SET materialized_through = ?")
        .bind(ymd(start - chrono::Duration::days(1)))
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET last_rollover_date = ?")
        .bind(ymd(today))
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let past = |occ: Vec<Value>| -> Vec<Value> {
        occ.into_iter()
            .filter(|o| o["occurrence_date"].as_str().unwrap() <= ymd(today).as_str())
            .collect()
    };
    let before = past(occurrences(&t, &admin, &chore).await);
    assert!(before.len() >= 3, "{before:?}");
    // The oldest was planned on its day and had been carried twice already.
    let oldest = before[0].clone();
    let oldest_day = oldest["occurrence_date"].as_str().unwrap().to_string();
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{oldest_day}/entries"),
            Some(&admin),
            Some(json!({"task_id": oldest["id"]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    sqlx::query("UPDATE tasks SET carry_count = 2 WHERE id = ?")
        .bind(oldest["id"].as_str().unwrap())
        .execute(&t.state.db.write)
        .await
        .unwrap();

    // Day start: one open occurrence is left, the latest one whose day has come.
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let after = past(occurrences(&t, &admin, &chore).await);
    let open: Vec<&Value> = after.iter().filter(|o| o["status"] == "open").collect();
    assert_eq!(open.len(), 1, "{after:?}");
    let newest = open[0];
    assert_eq!(newest["id"], after.last().unwrap()["id"]);
    assert!(
        after[..after.len() - 1]
            .iter()
            .all(|o| o["status"] == "skipped")
    );
    let rolled: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM task_events WHERE kind = 'rolled_on' AND json_extract(data, '$.to') = ?")
            .bind(newest["id"].as_str().unwrap())
            .fetch_one(&t.state.db.read)
            .await
            .unwrap();
    assert_eq!(rolled as usize, after.len() - 1);
    // The plan entry moved to it (and on to today), with the time it has been carried.
    let (_, day, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{}", ymd(today)),
            Some(&admin),
            None,
        )
        .await;
    assert!(
        day["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["task_id"] == newest["id"])
    );
    let first = chrono::NaiveDate::parse_from_str(&oldest_day, "%Y-%m-%d").unwrap();
    assert_eq!(newest["carry_count"], 2 + (today - first).num_days());

    // Done counts for the latest day; the rolled-on ones don't break the streak.
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", newest["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    let (_, stats, _) = t
        .req("GET", "/api/v1/series/stats", Some(&admin), None)
        .await;
    let st = stats
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["series_id"] == chore.as_str())
        .unwrap()
        .clone();
    assert_eq!(st["streak"], 1);

    // A routine that expires still goes missed, day by day.
    let gym = past(occurrences(&t, &admin, &gym).await);
    assert!(
        gym.iter()
            .filter(|o| o["occurrence_date"].as_str().unwrap() < ymd(today).as_str())
            .all(|o| o["status"] == "missed"),
        "{gym:?}"
    );
}

#[tokio::test]
async fn routine_not_done_before_its_day() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let tomorrow = today + chrono::Duration::days(1);
    let (_, s, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Stretch", "mode": "repeat", "rrule": "FREQ=DAILY", "task_type_id": "tt_expires", "checklist": [{"id": "a", "text": "Legs", "done": false}]})))
        .await;
    let occ = occurrences(&t, &admin, s["id"].as_str().unwrap()).await;
    let next = occ
        .iter()
        .find(|o| o["occurrence_date"] == ymd(tomorrow))
        .unwrap();
    let path = format!("/api/v1/tasks/{}", next["id"].as_str().unwrap());
    let (s, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"status": "done"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(
        v["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("can be done from"),
        "{v}"
    );
    // Ticking its last step ticks the step but doesn't complete it.
    let (s, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"checklist": [{"id": "a", "text": "Legs", "done": true}]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        (v["status"].as_str(), v["checklist"][0]["done"].as_bool()),
        (Some("open"), Some(true))
    );
    // Skipping it is fine (a routine; a chore can't be skipped, D-123).
    let (s, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"status": "skipped"})),
        )
        .await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("skipped")));
    t.req(
        "PATCH",
        &path,
        Some(&admin),
        Some(json!({"status": "open"})),
    )
    .await;
    // Moved to today, it can be done.
    let (s, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"due_date": ymd(today), "status": "done"})),
        )
        .await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("done")));
    // And once its day has come.
    let other = occ
        .iter()
        .find(|o| o["occurrence_date"] == ymd(today))
        .unwrap();
    sqlx::query("UPDATE tasks SET occurrence_date = ?1, due_date = ?1 WHERE id = ?2")
        .bind(ymd(tomorrow))
        .bind(other["id"].as_str().unwrap())
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let path = format!("/api/v1/tasks/{}", other["id"].as_str().unwrap());
    let (s, _, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"status": "done"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    sqlx::query("UPDATE tasks SET occurrence_date = ?1, due_date = ?1 WHERE id = ?2")
        .bind(ymd(today))
        .bind(other["id"].as_str().unwrap())
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (s, _, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"status": "done"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn routine_edits_this_one_vs_all_future() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let (_, s, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&admin),
            Some(json!({"title": "Stretch", "mode": "repeat", "rrule": "FREQ=DAILY"})),
        )
        .await;
    let sid = s["id"].as_str().unwrap().to_string();
    let occ = occurrences(&t, &admin, &sid).await;

    // "This one": editing the occurrence task only changes it.
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", occ[1]["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"title": "Stretch (long)"})),
    )
    .await;
    // "All future", content only: in place, open occurrences follow.
    let (_, s2, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{sid}"),
            Some(&admin),
            Some(json!({"title": "Stretching", "estimate_min": 10})),
        )
        .await;
    assert_eq!(s2["id"], sid);
    let occ = occurrences(&t, &admin, &sid).await;
    assert!(
        occ.iter()
            .all(|o| o["title"] == "Stretching" && o["estimate_min"] == 10)
    );

    // Do today's, then change the schedule: the routine splits; history stays with the old one.
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", occ[0]["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    let tomorrow = today + chrono::Duration::days(1);
    let (s, s3, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{sid}"),
            Some(&admin),
            Some(json!({"rrule": "FREQ=WEEKLY", "from": ymd(tomorrow)})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{s3}");
    assert_ne!(s3["id"], sid);
    assert_eq!(s3["dtstart"], ymd(tomorrow));
    let (_, list, _) = t.req("GET", "/api/v1/series", Some(&admin), None).await;
    let old = list
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == sid)
        .unwrap();
    assert_eq!(
        old["until"],
        ymd(today),
        "the old routine ends the day before"
    );
    let old_occ = occurrences(&t, &admin, &sid).await;
    assert_eq!(
        old_occ.len(),
        1,
        "only the done occurrence stays with the old routine"
    );
    assert_eq!(old_occ[0]["status"], "done");
    let new_occ = occurrences(&t, &admin, s3["id"].as_str().unwrap()).await;
    assert_eq!(
        new_occ
            .iter()
            .map(|o| o["occurrence_date"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [ymd(tomorrow)]
    );

    // Changing the schedule "from today" after today's is done doesn't create today's again.
    let (_, daily, _) = t.req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Floss", "mode": "anchored", "rrule": "FREQ=DAILY", "start_time": "21:00"}))).await;
    let did = daily["id"].as_str().unwrap().to_string();
    let first = occurrences(&t, &admin, &did).await[0].clone();
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", first["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    let (_, moved, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{did}"),
            Some(&admin),
            Some(json!({"start_time": "22:00"})),
        )
        .await;
    assert_eq!(moved["dtstart"], ymd(today + chrono::Duration::days(1)));
    let all: Vec<Value> = [
        occurrences(&t, &admin, &did).await,
        occurrences(&t, &admin, moved["id"].as_str().unwrap()).await,
    ]
    .concat();
    assert_eq!(
        all.iter()
            .filter(|o| o["occurrence_date"] == ymd(today))
            .count(),
        1,
        "no duplicate for today"
    );

    // Ending a routine removes open occurrences from today on, keeps history.
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/series/{}", s3["id"].as_str().unwrap()),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(
        occurrences(&t, &admin, s3["id"].as_str().unwrap())
            .await
            .is_empty()
    );
    assert_eq!(occurrences(&t, &admin, &sid).await.len(), 1);
}

#[tokio::test]
async fn tasks_in_several_projects() {
    let t = setup().await;
    let admin = t.admin().await;
    let mk = |name: &'static str| {
        let (t, admin) = (&t, admin.clone());
        async move {
            t.req(
                "POST",
                "/api/v1/projects",
                Some(&admin),
                Some(json!({"name": name})),
            )
            .await
            .1["id"]
                .as_str()
                .unwrap()
                .to_string()
        }
    };
    let (house, garden, cottage) = (mk("House").await, mk("Garden").await, mk("Cottage").await);
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Buy garden hose", "project_id": cottage})),
        )
        .await;
    let tid = task["id"].as_str().unwrap().to_string();
    assert_eq!(task["also_project_ids"], json!([]));

    // Duplicates and the main project are ignored; unknown projects rejected.
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&admin),
            Some(json!({"also_project_ids": [garden, house, garden, cottage]})),
        )
        .await;
    assert_eq!(v["also_project_ids"], json!([garden, house]));
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&admin),
            Some(json!({"also_project_ids": ["nope"]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Making an "also" project the main one removes it from the extra list.
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&admin),
            Some(json!({"project_id": garden})),
        )
        .await;
    assert_eq!(v["also_project_ids"], json!([house]));

    // Deleting a project the task is only also in just unlinks it.
    t.req(
        "DELETE",
        &format!("/api/v1/projects/{house}"),
        Some(&admin),
        None,
    )
    .await;
    let (s, v, _) = t
        .req("GET", &format!("/api/v1/tasks/{tid}"), Some(&admin), None)
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["also_project_ids"], json!([]));
}

#[tokio::test]
async fn daily_activity_log() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let (_, p, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&admin),
            Some(json!({"name": "House"})),
        )
        .await;
    let (_, a, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Fix tap", "project_id": p["id"]})),
        )
        .await;
    let (_, b, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Call bank"})),
        )
        .await;
    let (_, c, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Old idea"})),
        )
        .await;
    let id = |v: &Value| v["id"].as_str().unwrap().to_string();
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", id(&a)),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    // Completed then reopened: not logged as completed.
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", id(&b)),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", id(&b)),
        Some(&admin),
        Some(json!({"status": "open", "in_progress": true})),
    )
    .await;
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", id(&c)),
        Some(&admin),
        Some(json!({"status": "wont_do"})),
    )
    .await;
    // A focus interval (12 min, stopped early).
    t.req(
        "POST",
        "/api/v1/focus",
        Some(&admin),
        Some(json!({"action": "start", "task_id": id(&a)})),
    )
    .await;
    sqlx::query("UPDATE focus_timers SET running_since = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-12 minutes')").execute(&t.state.db.write).await.unwrap();
    t.req(
        "POST",
        "/api/v1/focus",
        Some(&admin),
        Some(json!({"action": "stop"})),
    )
    .await;
    // Planned tomorrow.
    let tomorrow = ymd(today + chrono::Duration::days(1));
    t.req(
        "PUT",
        &format!("/api/v1/days/{tomorrow}/plan"),
        Some(&admin),
        Some(json!({"status": "planned"})),
    )
    .await;

    let (s, log, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{}/log", ymd(today)),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let texts: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["text"].as_str().unwrap())
        .collect();
    assert!(texts.contains(&"Added “Fix tap” (House)"), "{texts:?}");
    assert!(texts.contains(&"Completed “Fix tap” (House)"), "{texts:?}");
    assert!(
        !texts.contains(&"Completed “Call bank”"),
        "reopened completions are left out: {texts:?}"
    );
    assert!(texts.contains(&"Started “Call bank”"), "{texts:?}");
    assert!(texts.contains(&"Decided not to do “Old idea”"), "{texts:?}");
    assert!(
        texts
            .iter()
            .any(|x| x.starts_with("Focused 12 min on “Fix tap”")),
        "{texts:?}"
    );
    assert!(
        texts.iter().any(|x| x.starts_with("Planned the next day")),
        "{texts:?}"
    );
    let ats: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["at"].as_str().unwrap())
        .collect();
    assert!(ats.windows(2).all(|w| w[0] <= w[1]), "in time order");

    // Another day is empty; another user sees nothing of it.
    let (_, other, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{tomorrow}/log"),
            Some(&admin),
            None,
        )
        .await;
    assert!(
        other
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["kind"] != "completed")
    );
    let bob = t.user(&admin, "bob").await;
    let (_, theirs, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{}/log", ymd(today)),
            Some(&bob),
            None,
        )
        .await;
    assert_eq!(theirs, json!([]));
}

#[tokio::test]
async fn changing_when_a_task_was_done() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let yesterday = today - chrono::Duration::days(1);
    let mk = |title: &'static str| {
        let (t, admin) = (&t, admin.clone());
        async move {
            t.req(
                "POST",
                "/api/v1/tasks",
                Some(&admin),
                Some(json!({"title": title})),
            )
            .await
            .1["id"]
                .as_str()
                .unwrap()
                .to_string()
        }
    };
    let (tap, bank) = (mk("Fix tap").await, mk("Call bank").await);
    let log = |day: chrono::NaiveDate| {
        let (t, admin) = (&t, admin.clone());
        async move {
            let (_, v, _) = t
                .req(
                    "GET",
                    &format!("/api/v1/days/{}/log", ymd(day)),
                    Some(&admin),
                    None,
                )
                .await;
            v.as_array()
                .unwrap()
                .iter()
                .map(|x| x["text"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        }
    };
    // Not on an open task.
    let noon = format!("{}T12:00:00.000Z", ymd(yesterday));
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tap}"),
            Some(&admin),
            Some(json!({"completed_at": noon})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Done today, then moved to yesterday: logged on yesterday instead.
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{tap}"),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    assert!(
        log(today)
            .await
            .contains(&"Completed “Fix tap”".to_string())
    );
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tap}"),
            Some(&admin),
            Some(json!({"completed_at": noon})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["completed_at"], noon);
    assert!(
        !log(today)
            .await
            .contains(&"Completed “Fix tap”".to_string())
    );
    assert!(
        log(yesterday)
            .await
            .contains(&"Completed “Fix tap”".to_string())
    );
    // Done on an earlier day in one go, as from a past day's page.
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{bank}"),
            Some(&admin),
            Some(json!({"status": "done", "completed_at": noon})),
        )
        .await;
    assert_eq!(
        (s, v["completed_at"].as_str()),
        (StatusCode::OK, Some(noon.as_str()))
    );
    assert!(
        log(yesterday)
            .await
            .contains(&"Completed “Call bank”".to_string())
    );
    // Not in the future.
    let later = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tap}"),
            Some(&admin),
            Some(json!({"completed_at": later})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn changing_how_often_mid_week_tops_up_this_week() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let (ws, we) = streamline_domain::time::week_bounds(today, 1);
    let (_, old, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Laundry", "mode": "flexible", "times_per_window": 2, "window": "week", "dtstart": ymd(ws)})))
        .await;
    let oid = old["id"].as_str().unwrap().to_string();
    let this_week = |v: Vec<Value>| {
        v.into_iter()
            .filter(|o| o["occurrence_date"] == ymd(ws))
            .collect::<Vec<_>>()
    };
    let slots = this_week(occurrences(&t, &admin, &oid).await);
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", slots[0]["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;

    // Twice -> three times a week, from today: one done, so two more this week.
    let (s, new, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{oid}"),
            Some(&admin),
            Some(json!({"times_per_window": 3})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{new}");
    let nid = new["id"].as_str().unwrap().to_string();
    assert_eq!(new["split_from"], oid);
    assert_eq!(
        new["dtstart"],
        ymd(today),
        "takes effect now, not next week"
    );
    let old_now = this_week(occurrences(&t, &admin, &oid).await);
    assert_eq!(
        old_now
            .iter()
            .map(|o| o["status"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["done"],
        "old open slot replaced"
    );
    let new_now = this_week(occurrences(&t, &admin, &nid).await);
    assert_eq!(new_now.len(), 2, "tops up: 3 wanted - 1 done");
    assert!(
        new_now
            .iter()
            .all(|o| o["status"] == "open" && o["window_end"] == ymd(we))
    );

    // Progress and streak count across both versions.
    let (_, stats, _) = t
        .req("GET", "/api/v1/series/stats", Some(&admin), None)
        .await;
    let st = stats
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["series_id"] == nid)
        .unwrap()
        .clone();
    assert_eq!(
        (st["window_done"].as_i64(), st["window_total"].as_i64()),
        (Some(1), Some(3)),
        "{st}"
    );

    // Next week gets the full three (viewing a day there creates them).
    let next_ws = ws + chrono::Duration::days(7);
    t.req(
        "GET",
        &format!("/api/v1/days/{}", ymd(next_ws + chrono::Duration::days(1))),
        Some(&admin),
        None,
    )
    .await;
    let next = occurrences(&t, &admin, &nid)
        .await
        .into_iter()
        .filter(|o| o["occurrence_date"] == ymd(next_ws))
        .count();
    assert_eq!(next, 3);

    // Doing everything this week completes the window and keeps the streak going.
    for o in &new_now {
        t.req(
            "PATCH",
            &format!("/api/v1/tasks/{}", o["id"].as_str().unwrap()),
            Some(&admin),
            Some(json!({"status": "done"})),
        )
        .await;
    }
    let (_, stats, _) = t
        .req("GET", "/api/v1/series/stats", Some(&admin), None)
        .await;
    let st = stats
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["series_id"] == nid)
        .unwrap()
        .clone();
    assert_eq!(
        (st["window_done"].as_i64(), st["streak"].as_i64()),
        (Some(3), Some(1)),
        "{st}"
    );
}

#[tokio::test]
async fn places() {
    let t = setup().await;
    let admin = t.admin().await;
    let (s, cottage, _) = t
        .req(
            "POST",
            "/api/v1/places",
            Some(&admin),
            Some(json!({"name": "Cottage", "lat": 58.38, "lon": 26.72, "radius_m": 300})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{cottage}");
    let (_, town, _) = t
        .req(
            "POST",
            "/api/v1/places",
            Some(&admin),
            Some(json!({"name": "Town"})),
        )
        .await;
    let (cid, tid) = (
        cottage["id"].as_str().unwrap().to_string(),
        town["id"].as_str().unwrap().to_string(),
    );
    for bad in [
        json!({"name": ""}),
        json!({"name": "x", "lat": 10.0}),
        json!({"name": "x", "lat": 95.0, "lon": 0.0}),
        json!({"name": "x", "radius_m": 5}),
    ] {
        let (s, _, _) = t
            .req("POST", "/api/v1/places", Some(&admin), Some(bad.clone()))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }

    // A project's default place goes to new tasks in it; a task's own place wins.
    let (_, p, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&admin),
            Some(json!({"name": "Cottage chores", "default_place_id": cid})),
        )
        .await;
    let (_, a, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Mow the lawn", "project_id": p["id"]})),
        )
        .await;
    assert_eq!(a["place_id"], cid);
    let (_, b, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Buy garden hose", "project_id": p["id"], "place_id": tid})),
        )
        .await;
    assert_eq!(b["place_id"], tid);
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{}", a["id"].as_str().unwrap()),
            Some(&admin),
            Some(json!({"place_id": null})),
        )
        .await;
    assert!(v["place_id"].is_null());
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{}", a["id"].as_str().unwrap()),
            Some(&admin),
            Some(json!({"place_id": "nope"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Routines give their place to each occurrence.
    let (_, r, _) = t.req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Water plants", "mode": "repeat", "rrule": "FREQ=DAILY", "place_id": cid}))).await;
    let occ = occurrences(&t, &admin, r["id"].as_str().unwrap()).await;
    assert!(!occ.is_empty() && occ.iter().all(|o| o["place_id"] == cid));

    // Other users can't use my places.
    let bob = t.user(&admin, "bob").await;
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&bob),
            Some(json!({"title": "x", "place_id": cid})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Deleting a place makes its tasks, projects and routines "anywhere".
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/places/{cid}"),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, sync, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    assert_eq!(sync["places"].as_array().unwrap().len(), 1);
    assert!(
        sync["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["place_id"] != cid)
    );
    assert!(sync["projects"][0]["default_place_id"].is_null());
    assert!(sync["series"][0]["place_id"].is_null());
}

#[tokio::test]
async fn prerequisites_block_and_unblock() {
    let t = setup().await;
    let admin = t.admin().await;
    let mk = |title: &'static str| {
        let (t, admin) = (&t, admin.clone());
        async move {
            t.req(
                "POST",
                "/api/v1/tasks",
                Some(&admin),
                Some(json!({"title": title})),
            )
            .await
            .1["id"]
                .as_str()
                .unwrap()
                .to_string()
        }
    };
    let get = |id: String| {
        let (t, admin) = (&t, admin.clone());
        async move {
            t.req("GET", &format!("/api/v1/tasks/{id}"), Some(&admin), None)
                .await
                .1
        }
    };
    let patch = |id: String, body: Value| {
        let (t, admin) = (&t, admin.clone());
        async move {
            t.req(
                "PATCH",
                &format!("/api/v1/tasks/{id}"),
                Some(&admin),
                Some(body),
            )
            .await
        }
    };
    let (wash, dry, fold) = (mk("Wash").await, mk("Dry").await, mk("Fold").await);

    let (s, v, _) = patch(dry.clone(), json!({"depends_on": [wash], "wait_min": 60})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["blocked"], true);
    patch(fold.clone(), json!({"depends_on": [dry]})).await;

    // Cycles and self-references are refused.
    let (s, _, _) = patch(wash.clone(), json!({"depends_on": [fold]})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = patch(wash.clone(), json!({"depends_on": [wash]})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Blocked tasks can't be planned.
    let (_, today, _) = t.req("GET", "/api/v1/today", Some(&admin), None).await;
    let day = today["date"].as_str().unwrap();
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{day}/entries"),
            Some(&admin),
            Some(json!({"task_id": dry})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Washing unblocks drying, which then waits its hour; folding stays blocked.
    patch(wash.clone(), json!({"status": "done"})).await;
    let d = get(dry.clone()).await;
    assert_eq!(d["blocked"], false);
    assert!(d["ready_at"].as_str().unwrap() > now_iso().as_str());
    assert_eq!(get(fold.clone()).await["blocked"], true);

    // When the wait is over the job releases it and tells the owner.
    sqlx::query("UPDATE tasks SET ready_at = '2000-01-01T00:00:00.000Z' WHERE id = ?")
        .bind(&dry)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let mut events = t.state.bus.subscribe();
    streamline::deps::release_waiting(&t.state).await.unwrap();
    assert!(get(dry.clone()).await["ready_at"].is_null());
    let mut kinds = vec![];
    while let Ok(e) = events.try_recv() {
        kinds.push((e.kind, e.data["title"].as_str().unwrap_or("").to_string()));
    }
    assert!(
        kinds
            .iter()
            .any(|(k, title)| *k == "notification" && title == "“Dry” is ready"),
        "{kinds:?}"
    );

    // Reopening a prerequisite blocks again; dropping it (won't do / delete) unblocks (D-6).
    patch(wash.clone(), json!({"status": "open"})).await;
    assert_eq!(get(dry.clone()).await["blocked"], true);
    patch(wash.clone(), json!({"status": "wont_do"})).await;
    assert_eq!(get(dry.clone()).await["blocked"], false);
    t.req(
        "DELETE",
        &format!("/api/v1/tasks/{dry}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(
        get(fold.clone()).await["blocked"],
        false,
        "deleted prerequisite unblocks"
    );
}

#[tokio::test]
async fn blocked_tasks_do_not_miss() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let (_, gate, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Buy pills"})),
        )
        .await;
    let (_, r, _) = t.req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Take pills", "mode": "repeat", "rrule": "FREQ=DAILY", "task_type_id": "tt_expires"}))).await;
    let occ = occurrences(&t, &admin, r["id"].as_str().unwrap()).await[0].clone();
    let oid = occ["id"].as_str().unwrap().to_string();
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{oid}"),
        Some(&admin),
        Some(json!({"depends_on": [gate["id"]]})),
    )
    .await;
    sqlx::query("UPDATE tasks SET occurrence_date = ? WHERE id = ?")
        .bind(ymd(today - chrono::Duration::days(1)))
        .bind(&oid)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let (_, v, _) = t
        .req("GET", &format!("/api/v1/tasks/{oid}"), Some(&admin), None)
        .await;
    assert_eq!(
        v["status"], "open",
        "blocked while its day passed: not missed"
    );
}

fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[tokio::test]
async fn workflow_templates_start_chains() {
    let t = setup().await;
    let admin = t.admin().await;
    let laundry = json!({
        "name": "Laundry",
        "steps": [
            {"id": "wash", "title": "Wash", "wait_min": 60, "estimate_min": 5},
            {"id": "dry", "title": "Dry", "wait_min": 45},
            {"id": "iron", "title": "Iron"},
            {"id": "fold", "title": "Fold"}
        ],
        "variants": [
            {"id": "whites", "name": "Whites", "skip": []},
            {"id": "delicates", "name": "Delicates", "skip": ["dry", "iron"]},
            {"id": "towels", "name": "Towels", "skip": ["iron"]}
        ]
    });
    let (s, w, _) = t
        .req(
            "POST",
            "/api/v1/workflows",
            Some(&admin),
            Some(laundry.clone()),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{w}");
    let wid = w["id"].as_str().unwrap().to_string();

    // Validation.
    for bad in [
        json!({"name": "x", "steps": []}),
        json!({"name": "x", "steps": [{"id": "a", "title": "A"}, {"id": "a", "title": "B"}]}),
        json!({"name": "x", "steps": [{"id": "a", "title": "A"}], "variants": [{"id": "v", "name": "V", "skip": ["zzz"]}]}),
        json!({"name": "x", "steps": [{"id": "a", "title": "A"}], "variants": [{"id": "v", "name": "V", "skip": ["a"]}]}),
    ] {
        let (s, _, _) = t
            .req("POST", "/api/v1/workflows", Some(&admin), Some(bad.clone()))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }

    // Two loads: delicates (wash -> fold) and towels (wash -> dry -> fold), first steps planned today.
    let today = ymd(today_of(&t, &admin).await);
    let (s, tasks, _) = t
        .req(
            "POST",
            &format!("/api/v1/workflows/{wid}/start"),
            Some(&admin),
            Some(json!({"variant_ids": ["delicates", "towels"], "day": today})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{tasks}");
    let tasks = tasks.as_array().unwrap();
    let titles: Vec<&str> = tasks.iter().map(|x| x["title"].as_str().unwrap()).collect();
    assert_eq!(
        titles,
        [
            "Wash (Delicates)",
            "Fold (Delicates)",
            "Wash (Towels)",
            "Dry (Towels)",
            "Fold (Towels)"
        ]
    );
    assert_eq!(
        tasks
            .iter()
            .map(|x| x["blocked"].as_bool().unwrap())
            .collect::<Vec<_>>(),
        [false, true, false, true, true]
    );
    assert_eq!(tasks[1]["depends_on"], json!([tasks[0]["id"]]));
    assert_eq!(
        tasks[1]["wait_min"], 60,
        "fold waits for the wash to finish"
    );
    assert_eq!(tasks[4]["wait_min"], 45, "after the dryer");
    assert_eq!(
        (
            tasks[3]["workflow_step"].as_i64(),
            tasks[3]["workflow_steps"].as_i64()
        ),
        (Some(2), Some(3))
    );
    assert_ne!(
        tasks[0]["workflow_instance_id"], tasks[2]["workflow_instance_id"],
        "one run per load"
    );
    let (_, day, _) = t
        .req("GET", &format!("/api/v1/days/{today}"), Some(&admin), None)
        .await;
    assert_eq!(
        day["entries"].as_array().unwrap().len(),
        2,
        "the first step of each load is planned"
    );

    // Washing the delicates makes folding them ready after the hour.
    let wash = tasks[0]["id"].as_str().unwrap();
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{wash}"),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    let (_, fold, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{}", tasks[1]["id"].as_str().unwrap()),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(fold["blocked"], false);
    assert!(fold["ready_at"].is_string());

    // Without variants chosen, the whole template runs once.
    let (_, all, _) = t
        .req(
            "POST",
            &format!("/api/v1/workflows/{wid}/start"),
            Some(&admin),
            Some(json!({})),
        )
        .await;
    assert_eq!(all.as_array().unwrap().len(), 4);
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/workflows/{wid}/start"),
            Some(&admin),
            Some(json!({"variant_ids": ["nope"]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn routine_week_score_and_rescheduling() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let (ws, _) = streamline_domain::time::week_bounds(today, 1);
    // Every day this week: 7 planned by the schedule.
    let (_, r, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Work out", "mode": "repeat", "rrule": "FREQ=DAILY", "dtstart": ymd(ws), "task_type_id": "tt_expires"})))
        .await;
    let rid = r["id"].as_str().unwrap().to_string();
    let score = || {
        let (t, admin, rid) = (&t, admin.clone(), rid.clone());
        async move {
            let (_, stats, _) = t
                .req("GET", "/api/v1/series/stats", Some(&admin), None)
                .await;
            let s = stats
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["series_id"] == rid)
                .unwrap()
                .clone();
            (
                s["week_done"].as_i64().unwrap(),
                s["week_total"].as_i64().unwrap(),
            )
        }
    };
    assert_eq!(score().await, (0, 7));
    let occ = occurrences(&t, &admin, &rid).await;
    let today_occ = occ
        .iter()
        .find(|o| o["occurrence_date"] == ymd(today))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{today_occ}"),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    assert_eq!(score().await, (1, 7));
    // Deleting (or skipping) an occurrence doesn't shrink the week: still out of 7.
    if let Some(next) = occ.iter().find(|o| o["occurrence_date"] != ymd(today)) {
        t.req(
            "DELETE",
            &format!("/api/v1/tasks/{}", next["id"].as_str().unwrap()),
            Some(&admin),
            None,
        )
        .await;
    }
    assert_eq!(score().await.1, 7);

    // An "expires" occurrence moved to a later day isn't missed on its original day.
    let (_, other, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Swim", "mode": "repeat", "rrule": "FREQ=DAILY", "task_type_id": "tt_expires"})))
        .await;
    let swim = occurrences(&t, &admin, other["id"].as_str().unwrap()).await[0].clone();
    let sid = swim["id"].as_str().unwrap().to_string();
    let tomorrow = ymd(today + chrono::Duration::days(1));
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{sid}"),
        Some(&admin),
        Some(json!({"due_date": tomorrow})),
    )
    .await;
    sqlx::query("UPDATE tasks SET occurrence_date = ? WHERE id = ?")
        .bind(ymd(today - chrono::Duration::days(1)))
        .bind(&sid)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let (_, v, _) = t
        .req("GET", &format!("/api/v1/tasks/{sid}"), Some(&admin), None)
        .await;
    assert_eq!(
        v["status"], "open",
        "moved to tomorrow: not missed yesterday"
    );
}

#[tokio::test]
async fn workflows_belong_to_their_project_owner() {
    // D-115: a multi-step chore in a shared project is the group's; anyone in it can start it.
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let cid = t.user(&admin, "cid").await;
    let id_of = |v: &Value| v["id"].as_str().unwrap().to_string();
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    let gid = id_of(&fam);
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/groups/{gid}/members"),
            Some(&anna),
            Some(json!({"user_id": id_of(&me_ben)})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, house, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "House"})),
        )
        .await;
    let house_id = id_of(&house);
    let (_, mine, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Mine"})),
        )
        .await;
    let workflow_names = |v: &Value| -> Vec<String> {
        let mut out: Vec<String> = v["workflows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w["deleted_at"].is_null())
            .map(|w| w["name"].as_str().unwrap().to_string())
            .collect();
        out.sort();
        out
    };

    // Made in a personal project: Anna's alone.
    let (s, laundry, _) = t
        .req(
            "POST",
            "/api/v1/workflows",
            Some(&anna),
            Some(json!({"name": "Laundry", "project_id": house_id,
                "steps": [{"id": "wash", "title": "Wash"}, {"id": "fold", "title": "Fold"}]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{laundry}");
    let wid = id_of(&laundry);
    assert!(laundry["owner_group_id"].is_null());
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert!(workflow_names(&b).is_empty());
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/workflows/{wid}/start"),
            Some(&ben),
            Some(json!({})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // A routine in the same project, to check it's shared along (its owner used to stay).
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&anna),
            Some(json!({"title": "Hoover", "mode": "repeat", "rrule": "FREQ=WEEKLY", "project_id": house_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);

    // Sharing the project shares the chore with it.
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{house_id}"),
            Some(&anna),
            Some(json!({"owner_group_id": gid})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(workflow_names(&b), ["Laundry"]);
    assert_eq!(b["workflows"][0]["owner_group_id"], gid);
    assert!(
        b["series"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["title"] == "Hoover" && r["owner_group_id"] == gid),
        "routines in the project are shared too"
    );
    let (_, c, _) = t.req("GET", "/api/v1/sync", Some(&cid), None).await;
    assert!(workflow_names(&c).is_empty(), "non-members don't see it");

    // Ben starts it; the steps are the group's.
    let (s, steps, _) = t
        .req(
            "POST",
            &format!("/api/v1/workflows/{wid}/start"),
            Some(&ben),
            Some(json!({})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{steps}");
    assert!(
        steps
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["owner_group_id"] == gid)
    );
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/workflows/{wid}/start"),
            Some(&cid),
            Some(json!({})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Made straight in a shared project: the group's from the start.
    let (_, bins, _) = t
        .req(
            "POST",
            "/api/v1/workflows",
            Some(&ben),
            Some(json!({"name": "Bins", "project_id": house_id,
                "steps": [{"id": "out", "title": "Out"}, {"id": "in", "title": "In"}]})),
        )
        .await;
    assert_eq!(bins["owner_group_id"], gid);
    assert!(bins["owner_user_id"].is_null());

    // Moving it to a personal project (or none) makes it that person's.
    let (s, moved, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/workflows/{wid}"),
            Some(&anna),
            Some(json!({"project_id": mine["id"]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{moved}");
    assert!(moved["owner_group_id"].is_null());
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(workflow_names(&b), ["Bins"]);
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/workflows/{}", id_of(&bins)),
            Some(&ben),
            Some(json!({"project_id": null})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, a, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(workflow_names(&a), ["Laundry"]);

    // Someone else's personal project can't be used.
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/workflows/{}", id_of(&bins)),
            Some(&ben),
            Some(json!({"project_id": mine["id"]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn household_chores_can_be_assigned() {
    // D-116: a shared chore can go to one member, by hand, by default or taking turns.
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let cid = t.user(&admin, "cid").await;
    let id_of = |v: &Value| v["id"].as_str().unwrap().to_string();
    let me = |v: Value| id_of(&v);
    let anna_id = me(t.req("GET", "/api/v1/me", Some(&anna), None).await.1);
    let ben_id = me(t.req("GET", "/api/v1/me", Some(&ben), None).await.1);
    let cid_id = me(t.req("GET", "/api/v1/me", Some(&cid), None).await.1);
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    let gid = id_of(&fam);
    t.req(
        "POST",
        &format!("/api/v1/groups/{gid}/members"),
        Some(&anna),
        Some(json!({"user_id": ben_id})),
    )
    .await;
    let (_, house, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "House", "owner_group_id": gid})),
        )
        .await;
    let house_id = id_of(&house);
    let today = today_of(&t, &anna).await;
    let tomorrow = today + chrono::Duration::days(1);

    // 13.2: a task by hand. Only people in the group, and only shared tasks.
    let (s, bins, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Bins out", "project_id": house_id, "due_date": ymd(today), "assignee_user_id": ben_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{bins}");
    assert_eq!(bins["assignee_user_id"], ben_id);
    let bins_id = id_of(&bins);
    for (auth, body) in [
        (
            &anna,
            json!({"title": "x", "project_id": house_id, "assignee_user_id": cid_id}),
        ),
        (&anna, json!({"title": "x", "assignee_user_id": anna_id})),
    ] {
        let (s, _, _) = t
            .req("POST", "/api/v1/tasks", Some(auth), Some(body.clone()))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{body}");
    }
    // Everyone sees it; it's due on Ben's day only.
    let day = |auth: &str| {
        let auth = auth.to_string();
        let t = &t;
        async move {
            let (_, v, _) = t
                .req(
                    "GET",
                    &format!("/api/v1/days/{}", ymd(today)),
                    Some(&auth),
                    None,
                )
                .await;
            v["tasks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["title"].as_str().unwrap().to_string())
                .collect::<Vec<_>>()
        }
    };
    assert!(day(&ben).await.contains(&"Bins out".to_string()));
    assert!(!day(&anna).await.contains(&"Bins out".to_string()));
    let (s, v, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{bins_id}"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    // Back to anyone, and anyone can still complete an assigned one.
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{bins_id}"),
            Some(&ben),
            Some(json!({"assignee_user_id": null})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert!(v["assignee_user_id"].is_null());
    assert!(day(&anna).await.contains(&"Bins out".to_string()));

    // 13.3: a routine's default assignee; a fixed-time one lands on their timeline only.
    let (s, walk, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&anna),
            Some(json!({"title": "Walk the dog", "mode": "anchored", "rrule": "FREQ=DAILY", "start_time": "07:30",
                "project_id": house_id, "assignee_user_id": ben_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{walk}");
    let occ = occurrences(&t, &anna, &id_of(&walk)).await;
    assert!(!occ.is_empty() && occ.iter().all(|o| o["assignee_user_id"] == ben_id));
    let planned_for = |sync: &Value, task: &str| {
        sync["day_entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["task_id"] == task && e["deleted_at"].is_null())
    };
    let first = id_of(&occ[0]);
    let (_, a, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert!(planned_for(&b, &first) && !planned_for(&a, &first));
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&anna),
            Some(json!({"title": "x", "mode": "repeat", "rrule": "FREQ=DAILY", "assignee_user_id": ben_id})),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "a personal routine can't be assigned"
    );

    // 13.4: taking turns, one occurrence each, from the routine's first day.
    let (s, dishes, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&anna),
            Some(json!({"title": "Dishes", "mode": "repeat", "rrule": "FREQ=DAILY", "project_id": house_id,
                "rotation_user_ids": [anna_id, ben_id]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{dishes}");
    let turns = |occ: Vec<Value>| {
        let mut v: Vec<(String, String)> = occ
            .iter()
            .map(|o| {
                (
                    o["occurrence_date"].as_str().unwrap().to_string(),
                    o["assignee_user_id"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        turns(occurrences(&t, &anna, &id_of(&dishes)).await),
        [
            (ymd(today), anna_id.clone()),
            (ymd(tomorrow), ben_id.clone())
        ]
    );
    // Changing the turns re-assigns the open ones.
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{}", id_of(&dishes)),
            Some(&anna),
            Some(json!({"rotation_user_ids": [ben_id, anna_id]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        turns(occurrences(&t, &anna, &id_of(&dishes)).await),
        [
            (ymd(today), ben_id.clone()),
            (ymd(tomorrow), anna_id.clone())
        ]
    );
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{}", id_of(&dishes)),
            Some(&anna),
            Some(json!({"rotation_user_ids": [ben_id, cid_id]})),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "only people in the group take turns"
    );

    // Multi-step chores: one person per run, all steps; turns move on per run.
    let (s, laundry, _) = t
        .req(
            "POST",
            "/api/v1/workflows",
            Some(&anna),
            Some(json!({"name": "Laundry", "project_id": house_id, "rotation_user_ids": [ben_id, anna_id],
                "steps": [{"id": "wash", "title": "Wash"}, {"id": "fold", "title": "Fold"}]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{laundry}");
    let wid = id_of(&laundry);
    let start = |body: Value| {
        let t = &t;
        let anna = anna.clone();
        let wid = wid.clone();
        async move {
            let (s, v, _) = t
                .req(
                    "POST",
                    &format!("/api/v1/workflows/{wid}/start"),
                    Some(&anna),
                    Some(body),
                )
                .await;
            assert_eq!(s, StatusCode::OK, "{v}");
            let who: Vec<Value> = v
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x["assignee_user_id"].clone())
                .collect();
            assert!(
                who.windows(2).all(|w| w[0] == w[1]),
                "every step to the same person"
            );
            who[0].clone()
        }
    };
    assert_eq!(start(json!({})).await, ben_id);
    assert_eq!(start(json!({})).await, anna_id);
    assert_eq!(start(json!({"assignee_user_id": null})).await, Value::Null);
    assert_eq!(
        start(json!({})).await,
        ben_id,
        "a run for anyone doesn't use a turn"
    );
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/workflows/{wid}/start"),
            Some(&anna),
            Some(json!({"assignee_user_id": cid_id})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // A shared routine that starts a multi-step chore runs it (it used to be skipped),
    // for the routine's assignee.
    let (s, wash, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&ben),
            Some(json!({"title": "Laundry", "mode": "repeat", "rrule": "FREQ=DAILY", "project_id": house_id,
                "workflow_template_id": wid, "assignee_user_id": anna_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{wash}");
    let run = occurrences(&t, &ben, &id_of(&wash)).await;
    assert_eq!(run.len(), 2, "{run:?}");
    assert!(run.iter().all(|o| o["status"] == "open"
        && o["owner_group_id"] == gid
        && o["assignee_user_id"] == anna_id));

    // A routine and its chore must be shared alike.
    let (_, mine, _) = t
        .req(
            "POST",
            "/api/v1/workflows",
            Some(&anna),
            Some(json!({"name": "Mine", "steps": [{"id": "a", "title": "A"}]})),
        )
        .await;
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&anna),
            Some(json!({"title": "x", "mode": "repeat", "rrule": "FREQ=DAILY", "project_id": house_id,
                "workflow_template_id": mine["id"]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // A replayed create of a shared chore gets the record (D-79).
    let (s, again, _) = t
        .req(
            "POST",
            "/api/v1/workflows",
            Some(&ben),
            Some(json!({"id": wid, "name": "Laundry", "project_id": house_id, "steps": [{"id": "wash", "title": "Wash"}]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{again}");

    // Giving the fixed-time walk to Anna moves it from Ben's timeline to hers.
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{}", id_of(&walk)),
            Some(&anna),
            Some(json!({"assignee_user_id": anna_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, a, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert!(planned_for(&a, &first) && !planned_for(&b, &first));
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{}", id_of(&walk)),
            Some(&anna),
            Some(json!({"assignee_user_id": ben_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);

    // Ben leaves: what was his goes back to anyone, and he's out of the turns.
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{bins_id}"),
            Some(&anna),
            Some(json!({"assignee_user_id": ben_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/groups/{gid}/members/{ben_id}"),
            Some(&ben),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{bins_id}"),
            Some(&anna),
            None,
        )
        .await;
    assert!(v["assignee_user_id"].is_null());
    let (_, a, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    let find = |key: &str, id: &str| {
        a[key]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .cloned()
            .unwrap()
    };
    assert!(find("series", &id_of(&walk))["assignee_user_id"].is_null());
    assert_eq!(
        find("series", &id_of(&dishes))["rotation_user_ids"],
        json!([anna_id])
    );
    assert_eq!(
        find("workflows", &wid)["rotation_user_ids"],
        json!([anna_id])
    );

    // Deleting someone does the same.
    t.req(
        "POST",
        &format!("/api/v1/groups/{gid}/members"),
        Some(&anna),
        Some(json!({"user_id": cid_id})),
    )
    .await;
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{bins_id}"),
            Some(&anna),
            Some(json!({"assignee_user_id": cid_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/users/{cid_id}"),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{bins_id}"),
            Some(&anna),
            None,
        )
        .await;
    assert!(v["assignee_user_id"].is_null());
}

#[tokio::test]
async fn routines_start_workflow_runs() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let yesterday = today - chrono::Duration::days(1);
    let (_, w, _) = t
        .req("POST", "/api/v1/workflows", Some(&admin), Some(json!({"name": "Laundry", "steps": [{"id": "wash", "title": "Wash", "wait_min": 60}, {"id": "fold", "title": "Fold"}]})))
        .await;
    // A daily laundry routine that started yesterday (as if the server had been running).
    let (s, r, _) = t
        .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": "Laundry", "mode": "repeat", "rrule": "FREQ=DAILY", "dtstart": ymd(yesterday), "workflow_template_id": w["id"]})))
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let rid = r["id"].as_str().unwrap().to_string();
    sqlx::query("UPDATE series SET materialized_through = ? WHERE id = ?")
        .bind(ymd(yesterday - chrono::Duration::days(1)))
        .bind(&rid)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    // Remove what creation made for today, to replay yesterday -> today in order.
    sqlx::query("DELETE FROM tasks WHERE series_id = ?")
        .bind(&rid)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;

    let occ = occurrences(&t, &admin, &rid).await;
    let on = |d: chrono::NaiveDate| {
        occ.iter()
            .filter(|o| o["occurrence_date"] == ymd(d))
            .cloned()
            .collect::<Vec<_>>()
    };
    let y = on(yesterday);
    assert_eq!(
        y.iter()
            .map(|o| o["title"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Wash", "Fold"],
        "yesterday's run"
    );
    assert_eq!(y[1]["depends_on"], json!([y[0]["id"]]));
    let td = on(today);
    assert_eq!(td.len(), 1);
    assert_eq!(
        td[0]["status"], "skipped",
        "previous run unfinished: today's is skipped (D-7)"
    );
    assert!(td[0]["notes"].as_str().unwrap().contains("wasn't finished"));
    // Runs start on their day, not the day before.
    assert!(on(today + chrono::Duration::days(1)).is_empty());

    // Finishing yesterday's run: that day counts as done.
    for o in &y {
        t.req(
            "PATCH",
            &format!("/api/v1/tasks/{}", o["id"].as_str().unwrap()),
            Some(&admin),
            Some(json!({"status": "done"})),
        )
        .await;
    }
    let (_, stats, _) = t
        .req("GET", "/api/v1/series/stats", Some(&admin), None)
        .await;
    let st = stats
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["series_id"] == rid)
        .unwrap()
        .clone();
    assert_eq!(st["streak"], 1, "{st}");
}

/// Phase 4 gate: who sees what. Anna owns the Family group, Ben is a member, Cid isn't,
/// and the admin isn't a member either (admins manage accounts, not other people's tasks).
#[tokio::test]
async fn group_visibility_matrix() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let cid = t.user(&admin, "cid").await;
    let id_of = |v: &Value| v["id"].as_str().unwrap().to_string();
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;
    let ben_id = id_of(&me_ben);

    // Group + members.
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    let gid = id_of(&fam);
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/groups/{gid}/members"),
            Some(&ben),
            Some(json!({"user_id": ben_id})),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::NOT_FOUND,
        "non-members can't manage the group"
    );
    let (s, g, _) = t
        .req(
            "POST",
            &format!("/api/v1/groups/{gid}/members"),
            Some(&anna),
            Some(json!({"user_id": ben_id})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(g["members"].as_array().unwrap().len(), 2);
    let (_, me_cid, _) = t.req("GET", "/api/v1/me", Some(&cid), None).await;
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/groups/{gid}/members"),
            Some(&ben),
            Some(json!({"user_id": id_of(&me_cid)})),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN, "members can't add people");

    // Shared and personal things.
    let (_, house, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "House", "owner_group_id": gid})),
        )
        .await;
    assert_eq!(house["owner_group_id"], gid);
    let (_, sub, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Kitchen", "parent_id": house["id"]})),
        )
        .await;
    assert_eq!(
        sub["owner_group_id"], gid,
        "subprojects follow their parent"
    );
    let (_, chore, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Take out garbage", "project_id": sub["id"]})),
        )
        .await;
    assert_eq!(chore["owner_group_id"], gid);
    let (_, diary, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Diary"})),
        )
        .await;
    let (_, private, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Write diary", "project_id": diary["id"]})),
        )
        .await;
    let (_, loose, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Buy milk", "owner_group_id": gid})),
        )
        .await;
    assert_eq!(loose["owner_group_id"], gid);
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&cid),
            Some(json!({"title": "x", "owner_group_id": gid})),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "only members can share with a group"
    );
    let (_, bins, _) = t.req("POST", "/api/v1/series", Some(&anna), Some(json!({"title": "Bins out", "mode": "repeat", "rrule": "FREQ=DAILY", "project_id": house["id"]}))).await;
    assert_eq!(bins["owner_group_id"], gid);

    let titles = |v: &Value, key: &str| -> Vec<String> {
        let mut out: Vec<String> = v[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                x[if key == "projects" { "name" } else { "title" }]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        out.sort();
        out
    };
    let (_, a, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    let (_, c, _) = t.req("GET", "/api/v1/sync", Some(&cid), None).await;
    let (_, adm, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    assert_eq!(titles(&a, "projects"), ["Diary", "House", "Kitchen"]);
    assert_eq!(
        titles(&b, "projects"),
        ["House", "Kitchen"],
        "member sees group projects only"
    );
    assert!(titles(&c, "projects").is_empty() && titles(&adm, "projects").is_empty());
    assert!(
        titles(&b, "tasks").contains(&"Take out garbage".to_string())
            && titles(&b, "tasks").contains(&"Buy milk".to_string())
    );
    assert!(!titles(&b, "tasks").contains(&"Write diary".to_string()));
    assert!(titles(&c, "tasks").is_empty() && titles(&adm, "tasks").is_empty());
    assert_eq!(b["series"].as_array().unwrap().len(), 1);
    assert_eq!(b["groups"][0]["name"], "Family");
    assert!(c["groups"].as_array().unwrap().is_empty());
    assert_eq!(
        adm["groups"].as_array().unwrap().len(),
        1,
        "admins see groups to manage them"
    );

    // The recurring group chore has one occurrence per day for everyone.
    let bins_today = |v: &Value| {
        v["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["series_id"] == bins["id"])
            .count()
    };
    assert_eq!(bins_today(&a), bins_today(&b));
    assert!(bins_today(&a) >= 1);

    // Direct access by non-members fails.
    for (who, path) in [
        (&cid, format!("/api/v1/tasks/{}", id_of(&chore))),
        (&admin, format!("/api/v1/tasks/{}", id_of(&chore))),
        (&ben, format!("/api/v1/tasks/{}", id_of(&private))),
    ] {
        let (s, _, _) = t.req("GET", &path, Some(who), None).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{path}");
    }
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{}", id_of(&chore)),
            Some(&cid),
            Some(json!({"status": "done"})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Both members can put the group task on their own day plan; plans stay private.
    let day = a["today"].as_str().unwrap().to_string();
    for who in [&anna, &ben] {
        let (s, _, _) = t
            .req(
                "POST",
                &format!("/api/v1/days/{day}/entries"),
                Some(who),
                Some(json!({"task_id": id_of(&chore)})),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
    }
    let (_, b2, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(
        b2["day_entries"].as_array().unwrap().len(),
        1,
        "only Ben's own entry"
    );

    // Any member completes it, and who did is recorded.
    let (s, done, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{}", id_of(&chore)),
            Some(&ben),
            Some(json!({"status": "done"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(done["completed_by"], ben_id);
    let (_, seen, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{}", id_of(&chore)),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(
        (seen["status"].as_str(), seen["completed_by"].as_str()),
        (Some("done"), Some(ben_id.as_str()))
    );

    // Personal data stays personal: Ben's log has his completion, Anna's doesn't show it as hers.
    let (_, blog, _) = t
        .req("GET", &format!("/api/v1/days/{day}/log"), Some(&ben), None)
        .await;
    assert!(
        blog.as_array()
            .unwrap()
            .iter()
            .any(|x| x["kind"] == "completed")
    );
    assert!(
        !blog
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["title"] == "Write diary")
    );
    let (_, focus_b, _) = t.req("GET", "/api/v1/focus", Some(&ben), None).await;
    assert_eq!(focus_b["timer"]["phase"], "idle");

    // Unsharing takes it away from Ben; a group with content can't be deleted.
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/groups/{gid}"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{}", id_of(&sub)),
            Some(&anna),
            Some(json!({"owner_group_id": null})),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "subprojects are shared with their top-level project"
    );
    t.req(
        "PATCH",
        &format!("/api/v1/projects/{}", id_of(&house)),
        Some(&anna),
        Some(json!({"owner_group_id": null})),
    )
    .await;
    let (_, b3, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert!(titles(&b3, "projects").is_empty());
    assert_eq!(titles(&b3, "tasks"), ["Buy milk"]);
    let (_, a3, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert!(
        a3["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["project_id"] == sub["id"])
            .all(|x| x["owner_user_id"].is_string())
    );

    // Leaving the group: Ben no longer sees the shared inbox task.
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/groups/{gid}/members/{ben_id}"),
            Some(&ben),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, b4, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert!(titles(&b4, "tasks").is_empty());
    assert!(b4["groups"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn group_changes_stream_to_members_only() {
    use http_body_util::BodyExt;
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let cid = t.user(&admin, "cid").await;
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    let gid = fam["id"].as_str().unwrap().to_string();
    t.req(
        "POST",
        &format!("/api/v1/groups/{gid}/members"),
        Some(&anna),
        Some(json!({"user_id": me_ben["id"]})),
    )
    .await;

    // Open event streams for Ben (member) and Cid (not).
    let open = |who: String| {
        let app = t.app.clone();
        async move {
            let mut req = Request::builder()
                .uri("/api/v1/events")
                .header(header::HOST, "localhost:3000")
                .header(header::COOKIE, format!("sl_session={who}"))
                .body(Body::empty())
                .unwrap();
            req.extensions_mut()
                .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 1))));
            app.oneshot(req).await.unwrap().into_body()
        }
    };
    let mut ben_stream = open(ben.clone()).await;
    let mut cid_stream = open(cid.clone()).await;
    // Anna adds a group chore.
    let (_, chore, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Take out garbage", "owner_group_id": gid})),
        )
        .await;
    let id = chore["id"].as_str().unwrap().to_string();

    async fn read_until(body: &mut Body, needle: &str) -> bool {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(800);
        let mut seen = String::new();
        while let Ok(Some(Ok(frame))) = tokio::time::timeout_at(deadline, body.frame()).await {
            if let Some(data) = frame.data_ref() {
                seen.push_str(&String::from_utf8_lossy(data));
                if seen.contains(needle) {
                    return true;
                }
            }
        }
        false
    }
    assert!(
        read_until(&mut ben_stream, &id).await,
        "the member hears about it live"
    );
    assert!(
        !read_until(&mut cid_stream, &id).await,
        "a non-member doesn't"
    );
}

#[tokio::test]
async fn shared_fixed_time_routines_land_on_every_members_timeline() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    let gid = fam["id"].as_str().unwrap().to_string();
    t.req(
        "POST",
        &format!("/api/v1/groups/{gid}/members"),
        Some(&anna),
        Some(json!({"user_id": me_ben["id"]})),
    )
    .await;
    let (_, walk, _) = t
        .req("POST", "/api/v1/series", Some(&anna), Some(json!({"title": "Walk the dog", "mode": "anchored", "rrule": "FREQ=DAILY", "start_time": "07:30", "owner_group_id": gid})))
        .await;
    let (_, today, _) = t.req("GET", "/api/v1/today", Some(&anna), None).await;
    let day = today["date"].as_str().unwrap().to_string();
    let entry_of = |v: &Value| {
        v["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["start_time"] == "07:30")
            .cloned()
    };
    let (_, a_day, _) = t
        .req("GET", &format!("/api/v1/days/{day}"), Some(&anna), None)
        .await;
    let (_, b_day, _) = t
        .req("GET", &format!("/api/v1/days/{day}"), Some(&ben), None)
        .await;
    let (a, b) = (
        entry_of(&a_day).expect("on Anna's timeline"),
        entry_of(&b_day).expect("on Ben's timeline"),
    );
    assert_eq!(a["task_id"], b["task_id"], "one shared occurrence");
    assert_ne!(a["id"], b["id"], "each member has their own entry");
    assert!(
        b_day["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["series_id"] == walk["id"])
    );
    // Ben walks the dog: done for both.
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", a["task_id"].as_str().unwrap()),
        Some(&ben),
        Some(json!({"status": "done"})),
    )
    .await;
    let (_, task, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{}", a["task_id"].as_str().unwrap()),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(task["status"], "done");
    assert_eq!(task["completed_by"], me_ben["id"]);
}

// ----- Calendar (Phase 5): a mock CalDAV server -----

#[derive(Default)]
struct Dav {
    ctag: u32,
    /// href → (etag, ics)
    objects: std::collections::BTreeMap<String, (String, String)>,
    requests: Vec<String>,
}

type DavState = std::sync::Arc<std::sync::Mutex<Dav>>;

async fn dav_handler(
    axum::extract::State(dav): axum::extract::State<DavState>,
    method: axum::http::Method,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
    body: String,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    // anna:secret
    if headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        != Some("Basic YW5uYTpzZWNyZXQ=")
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut d = dav.lock().unwrap();
    let path = uri.path().to_string();
    let kind = [
        "current-user-principal",
        "calendar-home-set",
        "calendar-multiget",
        "calendar-query",
        "resourcetype",
    ]
    .into_iter()
    .find(|k| body.contains(k))
    .unwrap_or("?");
    d.requests.push(format!("{method} {path} {kind}"));
    let ms = |inner: String| {
        (
            StatusCode::MULTI_STATUS,
            [(header::CONTENT_TYPE, "application/xml")],
            format!(r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav" xmlns:cs="http://calendarserver.org/ns/">{inner}</d:multistatus>"#),
        )
            .into_response()
    };
    let ok = |href: &str, props: &str| {
        format!(
            "<d:response><d:href>{href}</d:href><d:propstat><d:prop>{props}</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
        )
    };
    match (method.as_str(), path.as_str(), kind) {
        ("PROPFIND", "/dav/", "resourcetype") => ms(ok(
            "/dav/",
            "<d:resourcetype><d:collection/></d:resourcetype>",
        )),
        ("PROPFIND", "/dav/", "current-user-principal") => ms(ok(
            "/dav/",
            "<d:current-user-principal><d:href>/dav/anna/</d:href></d:current-user-principal>",
        )),
        ("PROPFIND", "/dav/anna/", "calendar-home-set") => ms(ok(
            "/dav/anna/",
            "<c:calendar-home-set><d:href>/dav/anna/</d:href></c:calendar-home-set>",
        )),
        ("PROPFIND", "/dav/anna/", "resourcetype") => ms(ok(
            "/dav/anna/",
            "<d:resourcetype><d:collection/></d:resourcetype>",
        ) + &ok(
            "/dav/anna/work/",
            &format!(
                "<d:resourcetype><d:collection/><c:calendar/></d:resourcetype><d:displayname>Work</d:displayname><cs:getctag>{}</cs:getctag>",
                d.ctag
            ),
        )),
        ("REPORT", "/dav/anna/work/", "calendar-query") => ms(d
            .objects
            .iter()
            .map(|(h, (e, _))| ok(h, &format!("<d:getetag>{e}</d:getetag>")))
            .collect()),
        ("REPORT", "/dav/anna/work/", "calendar-multiget") => ms(d
            .objects
            .iter()
            .filter(|(h, _)| body.contains(&format!("<d:href>{h}</d:href>")))
            .map(|(h, (e, ics))| {
                ok(
                    h,
                    &format!(
                        "<d:getetag>{e}</d:getetag><c:calendar-data>{}</c:calendar-data>",
                        ics.replace('&', "&amp;").replace('<', "&lt;")
                    ),
                )
            })
            .collect()),
        // Calendar write-back (7.7): store and remove events.
        ("PUT", p, _) if p.starts_with("/dav/anna/work/") => {
            d.ctag += 1;
            let etag = format!("\"w{}\"", d.ctag);
            d.objects.insert(p.to_string(), (etag, body));
            StatusCode::CREATED.into_response()
        }
        ("DELETE", p, _) => {
            if d.objects.remove(p).is_some() {
                d.ctag += 1;
                StatusCode::NO_CONTENT.into_response()
            } else {
                StatusCode::NOT_FOUND.into_response()
            }
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn mock_dav() -> (String, DavState) {
    let dav = DavState::default();
    let app = Router::new().fallback(dav_handler).with_state(dav.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/dav/"), dav)
}

fn vevent(uid: &str, start: chrono::DateTime<chrono::Utc>, extra: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//test//EN\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:20260101T000000Z\r\nDTSTART:{}\r\nDURATION:PT1H\r\n{extra}END:VEVENT\r\nEND:VCALENDAR\r\n",
        start.format("%Y%m%dT%H%M%SZ")
    )
}

#[tokio::test]
async fn calendar_account_sync_and_privacy() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let (url, dav) = mock_dav().await;
    let tomorrow = (chrono::Utc::now() + chrono::Duration::days(1))
        .date_naive()
        .and_hms_opt(9, 0, 0)
        .unwrap()
        .and_utc();
    {
        let mut d = dav.lock().unwrap();
        d.ctag = 1;
        d.objects.insert(
            "/dav/anna/work/a.ics".into(),
            (
                "\"1\"".into(),
                vevent("a", tomorrow, "SUMMARY:Dentist & checkup\r\n"),
            ),
        );
        d.objects.insert(
            "/dav/anna/work/b.ics".into(),
            (
                "\"1\"".into(),
                vevent(
                    "b",
                    tomorrow,
                    "SUMMARY:Standup\r\nRRULE:FREQ=DAILY;COUNT=3\r\n",
                ),
            ),
        );
    }

    // Test connection first: nothing saved.
    let (s, v, _) = t
        .req(
            "POST",
            "/api/v1/calendar/test",
            Some(&anna),
            Some(json!({"url": url, "username": "anna", "password": "wrong"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["ok"], false);
    assert!(v["error"].as_str().unwrap().contains("rejected"), "{v}");
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/calendar/test",
            Some(&anna),
            Some(json!({"url": url, "username": "anna", "password": "secret"})),
        )
        .await;
    assert_eq!(v["calendars"], json!(["Work"]));
    let (_, v, _) = t
        .req("GET", "/api/v1/calendar/account", Some(&anna), None)
        .await;
    assert_eq!(v, Value::Null);

    // Credentials in the URL are split off; the password is never returned.
    let with_creds = url.replace("http://", "http://anna:secret@");
    let (s, acc, _) = t
        .req(
            "PUT",
            "/api/v1/calendar/account",
            Some(&anna),
            Some(json!({"url": with_creds})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{acc}");
    assert_eq!(acc["status"], "ok", "{acc}");
    assert_eq!(acc["url"], url);
    assert_eq!(acc["username"], "anna");
    assert_eq!(acc["has_password"], true);
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert!(!full.to_string().contains("secret"));
    assert_eq!(full["calendar_account"]["status"], "ok");
    assert_eq!(full["calendars"].as_array().unwrap().len(), 1);
    let events = full["events"].as_array().unwrap();
    assert_eq!(events.len(), 4, "one dentist + three standups: {events:?}");
    let dentist = events.iter().find(|e| e["uid"] == "a").unwrap();
    assert_eq!(dentist["title"], "Dentist & checkup");
    assert_eq!(
        dentist["start_at"],
        tomorrow.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    );
    let rev = full["rev"].as_i64().unwrap();

    // The day view lists the day's events, and busy events reduce free time (overlaps once).
    let day = |d: chrono::DateTime<chrono::Utc>| format!("/api/v1/days/{}", d.format("%Y-%m-%d"));
    let (_, with, _) = t.req("GET", &day(tomorrow), Some(&anna), None).await;
    let (_, without, _) = t
        .req(
            "GET",
            &day(tomorrow + chrono::Duration::days(5)),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(with["events"].as_array().unwrap().len(), 2);
    assert_eq!(without["events"], json!([]));
    assert_eq!(
        without["free_min"].as_i64().unwrap() - with["free_min"].as_i64().unwrap(),
        60
    );

    // Nothing changed (same ctag): no listing or fetching.
    dav.lock().unwrap().requests.clear();
    t.req("POST", "/api/v1/calendar/sync", Some(&anna), None)
        .await;
    let (_, delta, _) = t
        .req(
            "GET",
            &format!("/api/v1/sync?since={rev}"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(
        delta["events"].as_array().unwrap().len(),
        0,
        "a forced sync rewrites nothing that didn't change"
    );

    // A task scheduled on top of an event: the next sync tells the user, once.
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Gym", "estimate_min": 30})),
        )
        .await;
    t.req(
        "POST",
        &format!("/api/v1/days/{}/entries", tomorrow.format("%Y-%m-%d")),
        Some(&anna),
        Some(json!({"task_id": task["id"], "start_time": tomorrow.format("%H:%M").to_string()})),
    )
    .await;
    let mut rx = t.state.bus.subscribe();
    t.req("POST", "/api/v1/calendar/sync", Some(&anna), None)
        .await;
    t.req("POST", "/api/v1/calendar/sync", Some(&anna), None)
        .await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let mut notes = vec![];
    while let Ok(c) = rx.try_recv() {
        if c.kind == "notification" {
            notes.push(c.data.clone());
        }
    }
    // Gym overlaps both 09:00 events; the second sync repeats nothing.
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(
        notes
            .iter()
            .all(|n| n["kind"] == "conflict" && n["body"].as_str().unwrap().contains("Gym"))
    );
    t.req(
        "DELETE",
        &format!("/api/v1/tasks/{}", task["id"].as_str().unwrap()),
        Some(&anna),
        None,
    )
    .await;

    // One event edited, the series deleted: only the edited one is fetched.
    {
        let mut d = dav.lock().unwrap();
        d.ctag = 2;
        d.objects.insert(
            "/dav/anna/work/a.ics".into(),
            (
                "\"2\"".into(),
                vevent("a", tomorrow, "SUMMARY:Dentist (moved)\r\n"),
            ),
        );
        d.objects.remove("/dav/anna/work/b.ics");
        d.requests.clear();
    }
    t.req("POST", "/api/v1/calendar/sync", Some(&anna), None)
        .await;
    let multiget = dav
        .lock()
        .unwrap()
        .requests
        .iter()
        .filter(|r| r.contains("multiget"))
        .count();
    assert_eq!(multiget, 1);
    let (_, delta, _) = t
        .req(
            "GET",
            &format!("/api/v1/sync?since={rev}"),
            Some(&anna),
            None,
        )
        .await;
    let ev = delta["events"].as_array().unwrap();
    assert_eq!(ev.len(), 4, "{ev:?}");
    assert_eq!(
        ev.iter().find(|e| e["uid"] == "a").unwrap()["title"],
        "Dentist (moved)"
    );
    assert_eq!(
        ev.iter()
            .filter(|e| e["uid"] == "b" && e["deleted_at"].is_string())
            .count(),
        3
    );

    // Other people see nothing of it.
    let ben = t.user(&admin, "ben").await;
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(b["events"], json!([]));
    assert_eq!(b["calendar_account"], Value::Null);
    let cal_id = full["calendars"][0]["id"].as_str().unwrap().to_string();
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/calendars/{cal_id}"),
            Some(&ben),
            Some(json!({"enabled": false})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // A failing server keeps the last known events and shows the error.
    let (_, acc, _) = t
        .req(
            "PUT",
            "/api/v1/calendar/account",
            Some(&anna),
            Some(json!({"url": url, "username": "anna", "password": "nope"})),
        )
        .await;
    assert_eq!(acc["status"], "error");
    assert!(acc["last_error"].as_str().unwrap().contains("rejected"));
    let (_, now_full, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(now_full["events"].as_array().unwrap().len(), 1);

    // Back to the right password (leaving it out keeps the stored one).
    t.req(
        "PUT",
        "/api/v1/calendar/account",
        Some(&anna),
        Some(json!({"url": url, "username": "anna", "password": "secret"})),
    )
    .await;
    let (_, acc, _) = t
        .req(
            "PUT",
            "/api/v1/calendar/account",
            Some(&anna),
            Some(json!({"url": url, "username": "anna"})),
        )
        .await;
    assert_eq!(acc["status"], "ok", "{acc}");

    // Hiding a calendar removes its events; disconnecting removes everything.
    let (_, c, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/calendars/{cal_id}"),
            Some(&anna),
            Some(json!({"enabled": false, "user_color": "#ff0000"})),
        )
        .await;
    assert_eq!(c["enabled"], false);
    assert_eq!(c["user_color"], "#ff0000");
    let (_, f, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(f["events"], json!([]));
    let (s, _, _) = t
        .req("DELETE", "/api/v1/calendar/account", Some(&anna), None)
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, f, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(f["calendar_account"], Value::Null);
    assert_eq!(f["calendars"], json!([]));
}

#[tokio::test]
async fn namedays_people_and_occasion_tasks() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let (_, today, _) = t.req("GET", "/api/v1/today", Some(&anna), None).await;
    let today =
        chrono::NaiveDate::parse_from_str(today["date"].as_str().unwrap(), "%Y-%m-%d").unwrap();
    let md = |days: i64| {
        (today + chrono::Duration::days(days))
            .format("%m-%d")
            .to_string()
    };
    let ymd = |days: i64| {
        (today + chrono::Duration::days(days))
            .format("%Y-%m-%d")
            .to_string()
    };

    // Only admins load the calendar; everyone reads it.
    let list = format!("# test\n{} Testa, Tõnu\n{} Kaarel\n", md(3), md(40));
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/namedays",
            Some(&anna),
            Some(json!({"text": list})),
        )
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, src, _) = t
        .req(
            "POST",
            "/api/v1/namedays",
            Some(&admin),
            Some(json!({"text": list, "label": "Test"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{src}");
    assert_eq!(src["count"], 3);
    let (_, cal, _) = t.req("GET", "/api/v1/namedays", Some(&anna), None).await;
    assert_eq!(cal["source"]["label"], "Test");
    assert_eq!(cal["days"].as_array().unwrap().len(), 2);
    let (_, found, _) = t
        .req("GET", "/api/v1/namedays/search?q=tonu", Some(&anna), None)
        .await;
    assert_eq!(
        found,
        json!([{"name": "Tõnu", "dates": [md(3)]}]),
        "accents are optional"
    );
    let (_, found, _) = t
        .req("GET", "/api/v1/namedays/search?q=a", Some(&anna), None)
        .await;
    assert_eq!(found.as_array().unwrap().len(), 2);

    // A nameday 3 days away: the greeting task exists (it appears a week ahead).
    let (s, mari, _) = t
        .req(
            "POST",
            "/api/v1/people",
            Some(&anna),
            Some(json!({"name": "Mari", "nameday_name": "testa"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{mari}");
    // A birthday in 5 days with a known year: present 2 days before, then the greeting.
    let born = format!("1990-{}", md(5));
    let (s, jaan, _) = t
        .req(
            "POST",
            "/api/v1/people",
            Some(&anna),
            Some(json!({"name": "Jaan", "birthday": born})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{jaan}");
    // Nameday 40 days away: nothing yet.
    t.req(
        "POST",
        "/api/v1/people",
        Some(&anna),
        Some(json!({"name": "Kaarel", "nameday_name": "Kaarel"})),
    )
    .await;

    let occasion_tasks = |v: &Value| -> Vec<Value> {
        v["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["ext_source"] == "occasion" && t["deleted_at"].is_null())
            .cloned()
            .collect()
    };
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    let tasks = occasion_tasks(&full);
    let titles: Vec<_> = tasks
        .iter()
        .map(|t| {
            (
                t["title"].as_str().unwrap(),
                t["due_date"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(tasks.len(), 3, "{titles:?}");
    assert!(titles.contains(&("Wish Mari a happy nameday", ymd(3).as_str())));
    let present = tasks
        .iter()
        .find(|t| t["title"] == "Buy a present for Jaan")
        .unwrap();
    let greet = tasks
        .iter()
        .find(|t| t["title"] == "Wish Jaan a happy birthday")
        .unwrap();
    assert_eq!(present["due_date"], ymd(3));
    assert_eq!(present["task_type_id"], "tt_deadline");
    assert_eq!(greet["due_date"], ymd(5));
    assert_eq!(greet["task_type_id"], "tt_expires");
    assert_eq!(greet["blocked"], true, "waits for the present");
    let age = (today + chrono::Duration::days(5))
        .format("%Y")
        .to_string()
        .parse::<i32>()
        .unwrap()
        - 1990;
    assert!(
        greet["notes"]
            .as_str()
            .unwrap()
            .contains(&format!("turns {age}")),
        "{}",
        greet["notes"]
    );
    assert_eq!(full["occasion_templates"].as_array().unwrap().len(), 2);
    assert_eq!(full["people"].as_array().unwrap().len(), 3);

    // Buying the present unblocks the greeting.
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", present["id"].as_str().unwrap()),
        Some(&anna),
        Some(json!({"status": "done"})),
    )
    .await;
    let (_, g, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{}", greet["id"].as_str().unwrap()),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(g["blocked"], false);

    // No duplicates, even after deleting one.
    t.req(
        "DELETE",
        &format!("/api/v1/tasks/{}", greet["id"].as_str().unwrap()),
        Some(&anna),
        None,
    )
    .await;
    let (_, again, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(occasion_tasks(&again).len(), 2);

    // Bad input.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/people",
            Some(&anna),
            Some(json!({"name": "X", "birthday": "31.12"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req("PUT", "/api/v1/occasion-templates/birthday", Some(&anna), Some(json!({"steps": [{"title": "x", "offset_days": -90, "task_type_id": "tt_expires"}]})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, tpl, _) = t
        .req(
            "PUT",
            "/api/v1/occasion-templates/nameday",
            Some(&anna),
            Some(json!({"enabled": false})),
        )
        .await;
    assert_eq!((s, &tpl["enabled"]), (StatusCode::OK, &json!(false)));

    // Removing Mari removes her upcoming greeting; other people's lists are their own.
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/people/{}", mari["id"].as_str().unwrap()),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, after, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert!(
        !occasion_tasks(&after)
            .iter()
            .any(|t| t["title"] == "Wish Mari a happy nameday")
    );
    let ben = t.user(&admin, "ben").await;
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(b["people"], json!([]));
    let (_, bc, _) = t.req("GET", "/api/v1/namedays", Some(&ben), None).await;
    assert_eq!(
        bc["days"].as_array().unwrap().len(),
        2,
        "the calendar is shared"
    );
}

#[tokio::test]
async fn day_templates_blocks_conflicts_and_suggestions() {
    let t = setup().await;
    let admin = t.admin().await;
    let a = t.user(&admin, "anna").await;
    let (_, today, _) = t.req("GET", "/api/v1/today", Some(&a), None).await;
    let today =
        chrono::NaiveDate::parse_from_str(today["date"].as_str().unwrap(), "%Y-%m-%d").unwrap();
    let day = |n: i64| {
        (today + chrono::Duration::days(n))
            .format("%Y-%m-%d")
            .to_string()
    };

    let blocks = json!([
        {"title": "Deep work", "start": "08:00", "end": "12:00", "energy": "hard"},
        {"title": "Admin", "start": "13:00", "end": "15:00", "energy": "easy"}
    ]);
    let (s, _, _) = t
        .req("POST", "/api/v1/day-templates", Some(&a), Some(json!({"name": "Bad", "blocks": [{"title": "x", "start": "12:00", "end": "11:00", "energy": null}]})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, work, _) = t
        .req(
            "POST",
            "/api/v1/day-templates",
            Some(&a),
            Some(json!({"name": "Workday", "weekdays": [1, 2, 3, 4, 5, 6, 7], "blocks": blocks})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{work}");
    // A weekend template takes Saturday and Sunday away from "Workday".
    let (_, weekend, _) = t
        .req("POST", "/api/v1/day-templates", Some(&a), Some(json!({"name": "Weekend", "weekdays": [6, 7], "blocks": [{"title": "Chores", "start": "10:00", "end": "12:00", "energy": null}]})))
        .await;
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&a), None).await;
    let tpls = full["day_templates"].as_array().unwrap();
    assert_eq!(
        tpls.iter().find(|x| x["id"] == work["id"]).unwrap()["weekdays"],
        json!([1, 2, 3, 4, 5])
    );
    let blocks_on = |v: &Value, d: &str| -> Vec<Value> {
        v["time_blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["date"] == d && b["deleted_at"].is_null())
            .cloned()
            .collect()
    };
    // The next 8 days got their weekday's blocks.
    for n in 0..8 {
        let d = today + chrono::Duration::days(n);
        let expected = if chrono::Datelike::weekday(&d).number_from_monday() >= 6 {
            1
        } else {
            2
        };
        assert_eq!(blocks_on(&full, &day(n)).len(), expected, "day {n}");
    }
    let _ = weekend;

    // Edits stick: a deleted block doesn't come back.
    let first = blocks_on(&full, &day(1))[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    t.req(
        "DELETE",
        &format!("/api/v1/time-blocks/{first}"),
        Some(&a),
        None,
    )
    .await;
    let (_, again, _) = t.req("GET", "/api/v1/sync", Some(&a), None).await;
    assert_eq!(
        blocks_on(&again, &day(1)).len(),
        blocks_on(&full, &day(1)).len() - 1
    );

    // Applying: clear, re-apply, and applying the same template again changes nothing.
    let d3 = day(3);
    let (_, none, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{d3}/apply-template"),
            Some(&a),
            Some(json!({"template_id": null})),
        )
        .await;
    assert_eq!(none, json!([]));
    let (_, b1, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{d3}/apply-template"),
            Some(&a),
            Some(json!({"template_id": work["id"]})),
        )
        .await;
    let (_, b2, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{d3}/apply-template"),
            Some(&a),
            Some(json!({"template_id": work["id"]})),
        )
        .await;
    assert_eq!(b1.as_array().unwrap().len(), 2);
    assert_eq!(b1, b2, "idempotent");

    // Conflicts: two tasks overlapping each other on day 3; a task inside a block is fine.
    let mk = |title: &str, extra: Value| {
        let mut body = json!({"title": title});
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        body
    };
    let (_, ta, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&a),
            Some(mk("Write", json!({"estimate_min": 60}))),
        )
        .await;
    let (_, tb, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&a),
            Some(mk("Call", json!({}))),
        )
        .await;
    t.req(
        "POST",
        &format!("/api/v1/days/{d3}/entries"),
        Some(&a),
        Some(json!({"task_id": ta["id"], "start_time": "09:00"})),
    )
    .await;
    let (_, eb, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{d3}/entries"),
            Some(&a),
            Some(json!({"task_id": tb["id"], "start_time": "09:30", "duration_min": 30})),
        )
        .await;
    let (_, dv, _) = t
        .req("GET", &format!("/api/v1/days/{d3}"), Some(&a), None)
        .await;
    assert_eq!(dv["blocks"].as_array().unwrap().len(), 2);
    let c = dv["conflicts"].as_array().unwrap();
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(
        (
            c[0]["a_kind"].as_str(),
            c[0]["b_kind"].as_str(),
            c[0]["minutes"].as_i64()
        ),
        (Some("task"), Some("task"), Some(30))
    );
    assert_eq!(c[0]["b"], eb["id"]);

    // Suggest times for the unscheduled planned tasks: hard → deep work, easy → admin.
    let (_, hard, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&a),
            Some(mk("Design", json!({"difficulty": 3, "estimate_min": 60}))),
        )
        .await;
    let (_, easy, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&a),
            Some(mk("Email", json!({"difficulty": 1, "estimate_min": 30}))),
        )
        .await;
    for id in [&hard["id"], &easy["id"]] {
        t.req(
            "POST",
            &format!("/api/v1/days/{d3}/entries"),
            Some(&a),
            Some(json!({"task_id": id})),
        )
        .await;
    }
    let (s, plan, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{d3}/suggest"),
            Some(&a),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{plan}");
    let sug = plan["suggestions"].as_array().unwrap();
    let of = |id: &Value| sug.iter().find(|s| &s["task_id"] == id).unwrap().clone();
    // 08:00 is free (Write/Call are 09:00–10:00): Design fits 08:00–09:00.
    assert_eq!(of(&hard["id"])["start_time"], "08:00");
    assert!(
        of(&hard["id"])["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["code"] == "hard_in_hard_block")
    );
    assert_eq!(of(&easy["id"])["start_time"], "13:00");
    assert_eq!(plan["unplaced"], json!([]));
    // Nothing was saved.
    let (_, dv2, _) = t
        .req("GET", &format!("/api/v1/days/{d3}"), Some(&a), None)
        .await;
    assert_eq!(
        dv2["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["start_time"].is_null())
            .count(),
        2
    );
}

#[tokio::test]
async fn template_blocks_plan_routines_and_tasks() {
    let t = setup().await;
    let admin = t.admin().await;
    let a = t.user(&admin, "anna").await;
    let (_, today, _) = t.req("GET", "/api/v1/today", Some(&a), None).await;
    let today =
        chrono::NaiveDate::parse_from_str(today["date"].as_str().unwrap(), "%Y-%m-%d").unwrap();
    let day = |n: i64| {
        (today + chrono::Duration::days(n))
            .format("%Y-%m-%d")
            .to_string()
    };
    let (_, vit, _) = t
        .req("POST", "/api/v1/series", Some(&a), Some(json!({"title": "Vitamins", "mode": "repeat", "rrule": "FREQ=DAILY", "estimate_min": 15})))
        .await;
    let (_, laundry, _) = t
        .req("POST", "/api/v1/series", Some(&a), Some(json!({"title": "Laundry", "mode": "flexible", "times_per_window": 2, "window": "week", "estimate_min": 60})))
        .await;
    // Something already scheduled in the block on day 2.
    let (_, write, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&a),
            Some(json!({"title": "Write", "estimate_min": 30})),
        )
        .await;
    t.req(
        "POST",
        &format!("/api/v1/days/{}/entries", day(2)),
        Some(&a),
        Some(json!({"task_id": write["id"], "start_time": "09:00"})),
    )
    .await;
    let item = |v: Value| {
        let mut v = v;
        v["id"] = json!(ulid::Ulid::new().to_string());
        v
    };
    let plan_item = item(
        json!({"kind": "task", "title": "Plan the day", "estimate_min": 30, "notes": "Look at the week"}),
    );
    let block = |items: Vec<Value>| json!([{"title": "Deep work", "start": "09:00", "end": "11:00", "energy": "hard", "items": items}]);
    let items = vec![
        item(json!({"kind": "routine", "series_id": vit["id"]})),
        plan_item.clone(),
        item(json!({"kind": "routine", "series_id": laundry["id"]})),
    ];

    // Validation.
    for bad in [
        json!({"kind": "routine", "series_id": ulid::Ulid::new().to_string()}),
        json!({"kind": "task", "title": " "}),
        json!({"kind": "chore"}),
    ] {
        let (s, _, _) = t
            .req(
                "POST",
                "/api/v1/day-templates",
                Some(&a),
                Some(json!({"name": "Bad", "blocks": block(vec![item(bad)])})),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }
    let many: Vec<Value> = (0..21)
        .map(|_| item(json!({"kind": "task", "title": "x"})))
        .collect();
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/day-templates",
            Some(&a),
            Some(json!({"name": "Bad", "blocks": block(many)})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Another user's routine isn't allowed.
    let b = t.user(&admin, "ben").await;
    let (s, _, _) = t
        .req("POST", "/api/v1/day-templates", Some(&b), Some(json!({"name": "Mine", "blocks": block(vec![item(json!({"kind": "routine", "series_id": vit["id"]}))])})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, work, _) = t
        .req("POST", "/api/v1/day-templates", Some(&a), Some(json!({"name": "Workday", "weekdays": [1, 2, 3, 4, 5, 6, 7], "blocks": block(items)})))
        .await;
    assert_eq!(s, StatusCode::OK, "{work}");
    assert_eq!(work["blocks"][0]["items"][1]["title"], "Plan the day");

    // (title, start time) of the day's entries.
    let plan_of = async |d: &str| -> Vec<(String, Option<String>)> {
        let (_, v, _) = t
            .req("GET", &format!("/api/v1/days/{d}"), Some(&a), None)
            .await;
        let mut out: Vec<(String, Option<String>)> = v["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let task = v["tasks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|t| t["id"] == e["task_id"])
                    .unwrap();
                (
                    task["title"].as_str().unwrap().to_string(),
                    e["start_time"].as_str().map(String::from),
                )
            })
            .collect();
        out.sort();
        out
    };
    let p = |title: &str, at: Option<&str>| (title.to_string(), at.map(String::from));
    // Today: one after another from the block's start.
    assert_eq!(
        plan_of(&day(0)).await,
        vec![
            p("Laundry", Some("09:45")),
            p("Plan the day", Some("09:15")),
            p("Vitamins", Some("09:00")),
        ]
    );
    // Day 2: around "Write"; Laundry no longer fits the block (or none is left this week).
    let d2 = plan_of(&day(2)).await;
    assert!(d2.contains(&p("Vitamins", Some("09:30"))), "{d2:?}");
    assert!(d2.contains(&p("Plan the day", Some("09:45"))), "{d2:?}");
    assert!(d2.contains(&p("Write", Some("09:00"))), "{d2:?}");
    assert!(
        !d2.iter().any(|(t, at)| t == "Laundry" && at.is_some()),
        "{d2:?}"
    );
    // A week's two laundry slots are planned once each, on different days.
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&a), None).await;
    let laundry_tasks: Vec<&Value> = full["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["series_id"] == laundry["id"])
        .collect();
    for lt in &laundry_tasks {
        let n = full["day_entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["task_id"] == lt["id"] && e["deleted_at"].is_null())
            .count();
        assert!(n <= 1, "{lt}");
    }

    // Setting up again (sync) doesn't add anything.
    let before = plan_of(&day(5)).await;
    t.req("GET", "/api/v1/sync", Some(&a), None).await;
    assert_eq!(plan_of(&day(5)).await, before);
    assert_eq!(
        before.iter().filter(|(t, _)| t == "Plan the day").count(),
        1
    );

    // A one-off task that was deleted (or moved away) isn't made again when the template
    // changes; a routine occurrence the user planned stays where it is; a day changed by
    // hand gets nothing new.
    let (_, today_view, _) = t
        .req("GET", &format!("/api/v1/days/{}", day(0)), Some(&a), None)
        .await;
    let plan_task = today_view["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["title"] == "Plan the day")
        .unwrap()["id"]
        .clone();
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/tasks/{}", plan_task.as_str().unwrap()),
            Some(&a),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, stretch, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&a),
            Some(json!({"title": "Stretch", "mode": "repeat", "rrule": "FREQ=DAILY"})),
        )
        .await;
    let (_, d3, _) = t
        .req("GET", &format!("/api/v1/days/{}", day(3)), Some(&a), None)
        .await;
    let occ = d3["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["series_id"] == stretch["id"] && x["occurrence_date"] == json!(day(3)))
        .unwrap()["id"]
        .clone();
    t.req(
        "POST",
        &format!("/api/v1/days/{}/entries", day(3)),
        Some(&a),
        Some(json!({"task_id": occ, "start_time": "18:00"})),
    )
    .await;
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{}/apply-template", day(4)),
            Some(&a),
            Some(json!({"template_id": null})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let d4_before = plan_of(&day(4)).await;
    let mut blocks = work["blocks"].clone();
    blocks[0]["items"]
        .as_array_mut()
        .unwrap()
        .push(item(json!({"kind": "routine", "series_id": stretch["id"]})));
    let (s, patched, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/day-templates/{}", work["id"].as_str().unwrap()),
            Some(&a),
            Some(json!({"blocks": blocks})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{patched}");
    let d0 = plan_of(&day(0)).await;
    assert!(!d0.iter().any(|(t, _)| t == "Plan the day"), "{d0:?}");
    assert!(d0.contains(&p("Vitamins", Some("09:00"))), "{d0:?}");
    // Stretch takes the first free half hour (where the deleted task was).
    assert!(d0.contains(&p("Stretch", Some("09:15"))), "{d0:?}");
    assert_eq!(
        plan_of(&day(3))
            .await
            .iter()
            .filter(|(t, _)| t == "Stretch")
            .collect::<Vec<_>>(),
        vec![&p("Stretch", Some("18:00"))]
    );
    let d4 = plan_of(&day(4)).await;
    assert!(!d4.iter().any(|(t, _)| t == "Stretch"), "{d4:?}");
    assert_eq!(d4.len(), d4_before.len());
    // The block itself followed the template change on days set up automatically.
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&a), None).await;
    let blocks_on = |d: &str| {
        full["time_blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["date"] == d && b["deleted_at"].is_null())
            .count()
    };
    assert_eq!(blocks_on(&day(1)), 1);
    assert_eq!(blocks_on(&day(4)), 0);
    // A task made from the template remembers where it came from.
    assert!(
        full["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["title"] == "Plan the day"
                && x["ext_source"] == "template"
                && x["notes"] == "Look at the week")
    );
}

#[tokio::test]
async fn week_templates_default_alternate_and_ranges() {
    use chrono::Datelike;
    let t = setup().await;
    let admin = t.admin().await;
    let a = t.user(&admin, "anna").await;
    let (_, today, _) = t.req("GET", "/api/v1/today", Some(&a), None).await;
    let today =
        chrono::NaiveDate::parse_from_str(today["date"].as_str().unwrap(), "%Y-%m-%d").unwrap();
    let date = |n: i64| today + chrono::Duration::days(n);
    let day = |n: i64| date(n).format("%Y-%m-%d").to_string();
    let monday = |d: chrono::NaiveDate| {
        d - chrono::Duration::days(d.weekday().num_days_from_monday() as i64)
    };
    let tpl = async |name: &str, weekdays: Value, title: &str| {
        let (s, v, _) = t
            .req("POST", "/api/v1/day-templates", Some(&a), Some(json!({"name": name, "weekdays": weekdays, "blocks": [{"title": title, "start": "08:00", "end": "12:00", "energy": null}]})))
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        v["id"].as_str().unwrap().to_string()
    };
    let work = tpl("Workday", json!([1, 2, 3, 4, 5]), "Deep work").await;
    let office = tpl("Office", json!([]), "Office").await;
    let free = tpl("Free", json!([]), "Garden").await;

    // The weekday assignments are the default week.
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&a), None).await;
    let weeks = full["week_templates"].as_array().unwrap().clone();
    assert_eq!(weeks.len(), 1);
    assert_eq!(weeks[0]["mode"], "default");
    let usual = weeks[0]["id"].as_str().unwrap().to_string();
    assert_eq!(
        weeks[0]["days"],
        json!([work, work, work, work, work, null, null])
    );
    // ...and the other way round: Saturday becomes "Free" in the old weekday lists too.
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/week-templates/{usual}"),
            Some(&a),
            Some(json!({"days": [work, work, work, work, work, free, null]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&a), None).await;
    let weekdays = |v: &Value, id: &str| {
        v["day_templates"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .unwrap()["weekdays"]
            .clone()
    };
    assert_eq!(weekdays(&full, &free), json!([6]));
    assert_eq!(weekdays(&full, &work), json!([1, 2, 3, 4, 5]));

    // Validation.
    let this_week = monday(today).format("%Y-%m-%d").to_string();
    for (body, why) in [
        (json!({"name": "Second", "mode": "default"}), "one default"),
        (json!({"name": "B", "mode": "alternate"}), "start week"),
        (
            json!({"name": "Hol", "mode": "range", "start_date": day(3), "end_date": day(2)}),
            "order",
        ),
        (
            json!({"name": "Hol", "mode": "range", "start_date": day(3)}),
            "end",
        ),
        (json!({"name": "X", "mode": "weekly"}), "mode"),
        (
            json!({"name": "X", "mode": "range", "start_date": day(1), "end_date": day(2), "days": [null]}),
            "7 days",
        ),
        (
            json!({"name": "X", "mode": "range", "start_date": day(1), "end_date": day(2), "days": [ulid::Ulid::new().to_string(), null, null, null, null, null, null]}),
            "unknown template",
        ),
        (
            json!({"name": " ", "mode": "range", "start_date": day(1), "end_date": day(2)}),
            "name",
        ),
    ] {
        let (s, _, _) = t
            .req("POST", "/api/v1/week-templates", Some(&a), Some(body))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{why}");
    }
    // Every other week from this one: the office; a holiday on days 2–3 with no blocks.
    let (s, alt, _) = t
        .req("POST", "/api/v1/week-templates", Some(&a), Some(json!({"name": "Office week", "mode": "alternate", "start_date": this_week, "days": [office, office, office, office, office, office, office]})))
        .await;
    assert_eq!(s, StatusCode::OK, "{alt}");
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/week-templates",
            Some(&a),
            Some(json!({"name": "Another", "mode": "alternate", "start_date": this_week})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "one alternate");
    let (s, hol, _) = t
        .req("POST", "/api/v1/week-templates", Some(&a), Some(json!({"name": "Holiday", "mode": "range", "start_date": day(2), "end_date": day(3)})))
        .await;
    assert_eq!(s, StatusCode::OK, "{hol}");

    let titles = async |n: i64| -> Vec<String> {
        let (_, v, _) = t
            .req("GET", &format!("/api/v1/days/{}", day(n)), Some(&a), None)
            .await;
        v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["title"].as_str().unwrap().to_string())
            .collect()
    };
    let usual_day = |d: chrono::NaiveDate| -> Vec<String> {
        match d.weekday().number_from_monday() {
            1..=5 => vec!["Deep work".into()],
            6 => vec!["Garden".into()],
            _ => vec![],
        }
    };
    for n in 0..8 {
        let want: Vec<String> = if (2..=3).contains(&n) {
            vec![]
        } else if monday(date(n)) == monday(today) {
            vec!["Office".into()]
        } else {
            usual_day(date(n))
        };
        assert_eq!(titles(n).await, want, "day {n}");
    }

    // Without the alternating week, days follow the default again; a deleted day
    // template leaves the weeks.
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/week-templates/{}", alt["id"].as_str().unwrap()),
            Some(&a),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/day-templates/{free}"),
            Some(&a),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    for n in [0, 1, 4, 5, 6, 7] {
        let mut want = usual_day(date(n));
        want.retain(|x| x != "Garden");
        assert_eq!(titles(n).await, want, "day {n}");
    }
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&a), None).await;
    let usual_now = full["week_templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == usual.as_str())
        .unwrap()
        .clone();
    assert_eq!(usual_now["days"][5], Value::Null);
    // Days set up are listed (the Week view previews the others): those of the next 8 that
    // have a template, or had one.
    let set_up = full["set_up_days"]["dates"].as_array().unwrap();
    for n in 0..8 {
        assert_eq!(
            set_up.contains(&json!(day(n))),
            !usual_day(date(n)).is_empty()
                || (2..=3).contains(&n)
                || monday(date(n)) == monday(today),
            "day {n}"
        );
    }
    assert!(!set_up.contains(&json!(day(8))));
    // Weekday toggles of older clients keep working through the default week.
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/day-templates/{office}"),
            Some(&a),
            Some(json!({"weekdays": [7]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&a), None).await;
    let usual_now = full["week_templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == usual.as_str())
        .unwrap()
        .clone();
    assert_eq!(usual_now["days"][6], json!(office));
    // Week templates are personal.
    let b = t.user(&admin, "ben").await;
    let (_, bs, _) = t.req("GET", "/api/v1/sync", Some(&b), None).await;
    assert_eq!(bs["week_templates"], json!([]));
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/week-templates/{usual}"),
            Some(&b),
            Some(json!({"name": "Mine"})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let _ = hol;
}

#[tokio::test]
async fn tracking_summary_export_and_privacy() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let (_, me_anna, _) = t.req("GET", "/api/v1/me", Some(&anna), None).await;
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;
    // Anna and Ben share a group: tracking must still stay private.
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    t.req(
        "POST",
        &format!("/api/v1/groups/{}/members", fam["id"].as_str().unwrap()),
        Some(&anna),
        Some(json!({"user_id": me_ben["id"]})),
    )
    .await;
    let mut rx = t.state.bus.subscribe();

    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    let metrics = full["metrics"].as_array().unwrap().clone();
    let id_of = |key: &str| {
        metrics.iter().find(|m| m["key"] == key).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (mood, weight) = (id_of("mood"), id_of("weight"));
    let today = full["today"].as_str().unwrap().to_string();

    // Several moods a day average; weight keeps the latest.
    for v in [4, 2] {
        let (s, _, _) = t
            .req(
                "POST",
                &format!("/api/v1/metrics/{mood}/entries"),
                Some(&anna),
                Some(json!({"value": v})),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
    }
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/metrics/{mood}/entries"),
            Some(&anna),
            Some(json!({"value": 9})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "outside the 1-5 scale");
    t.req(
        "POST",
        &format!("/api/v1/metrics/{weight}/entries"),
        Some(&anna),
        Some(json!({"value": 73.0})),
    )
    .await;
    t.req(
        "POST",
        &format!("/api/v1/metrics/{weight}/entries"),
        Some(&anna),
        Some(json!({"value": 72.5})),
    )
    .await;

    // Custom metrics.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/metrics",
            Some(&anna),
            Some(json!({"name": "Energy", "kind": "scale", "scale_min": 5, "scale_max": 1})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, gym, _) = t
        .req(
            "POST",
            "/api/v1/metrics",
            Some(&anna),
            Some(json!({"name": "Went to the gym", "kind": "yes_no"})),
        )
        .await;
    assert_eq!(
        (s, gym["aggregate"].as_str()),
        (StatusCode::OK, Some("max"))
    );
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/metrics/{}/entries", gym["id"].as_str().unwrap()),
            Some(&anna),
            Some(json!({"value": 2})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/metrics/{mood}"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "built-ins are archived, not deleted"
    );

    // Reflection: partial saves keep the other fields.
    t.req(
        "PUT",
        &format!("/api/v1/days/{today}/record"),
        Some(&anna),
        Some(json!({"journal": "Long day.", "went_well": "Finished the report"})),
    )
    .await;
    let (_, rec, _) = t
        .req(
            "PUT",
            &format!("/api/v1/days/{today}/record"),
            Some(&anna),
            Some(json!({"tomorrow": "Rest"})),
        )
        .await;
    assert_eq!(
        (
            rec["journal"].as_str(),
            rec["went_well"].as_str(),
            rec["tomorrow"].as_str()
        ),
        (Some("Long day."), Some("Finished the report"), Some("Rest"))
    );

    // Summary: planned vs done.
    let (_, a, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "A", "estimate_min": 30})),
        )
        .await;
    let (_, b, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "B"})),
        )
        .await;
    for x in [&a, &b] {
        t.req(
            "POST",
            &format!("/api/v1/days/{today}/entries"),
            Some(&anna),
            Some(json!({"task_id": x["id"]})),
        )
        .await;
    }
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", a["id"].as_str().unwrap()),
        Some(&anna),
        Some(json!({"status": "done"})),
    )
    .await;
    let (s, sum, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{today}/summary"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{sum}");
    assert_eq!(
        (
            sum["planned"].as_i64(),
            sum["done"].as_i64(),
            sum["open"].as_i64()
        ),
        (Some(2), Some(1), Some(1))
    );
    assert_eq!(sum["completion_rate"], 0.5);
    assert_eq!(sum["completed_total"], 1);
    assert_eq!(sum["estimated_min"], 30);
    assert_eq!(sum["record"]["tomorrow"], "Rest");
    let mv = |id: &str| {
        sum["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["metric_id"] == id)
            .unwrap()["value"]
            .as_f64()
            .unwrap()
    };
    assert_eq!(mv(&mood), 3.0);
    assert_eq!(mv(&weight), 72.5);
    let (_, days, _) = t
        .req(
            "GET",
            &format!("/api/v1/summaries?from={today}&to={today}"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(
        days[0],
        json!({"date": today, "planned": 2, "done": 1, "mood": 3.0, "journal": true})
    );

    // CSV in and out.
    let (s, imp, _) = t
        .req(
            "POST",
            &format!("/api/v1/metrics/{weight}/import"),
            Some(&anna),
            Some(json!({"text": "Kuupäev;Kaal\n01.01.2026;80,5\n2026-01-08;79.9"})),
        )
        .await;
    assert_eq!((s, imp["imported"].as_i64()), (StatusCode::OK, Some(2)));
    let req = Request::builder()
        .uri(format!("/api/v1/metrics/{weight}/csv"))
        .header(header::COOKIE, format!("sl_session={anna}"))
        .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 9999))))
        .body(Body::empty())
        .unwrap();
    let res = t.app.clone().oneshot(req).await.unwrap();
    let csv =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(
        csv.starts_with("date,value,note,logged_at\n2026-01-01,80.5,"),
        "{csv}"
    );
    assert_eq!(csv.lines().count(), 5);

    // Export: all of Anna's data, none of Ben's.
    t.req(
        "POST",
        "/api/v1/tasks",
        Some(&ben),
        Some(json!({"title": "Ben's secret"})),
    )
    .await;
    let (s, ex, _) = t.req("GET", "/api/v1/export", Some(&anna), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ex["day_records"][0]["journal"], "Long day.");
    assert_eq!(ex["metric_entries"].as_array().unwrap().len(), 6);
    assert!(!ex.to_string().contains("Ben's secret"));

    // Privacy: Ben (a co-member) sees nothing of it, anywhere.
    let (_, bs, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert!(bs["metric_entries"].as_array().unwrap().is_empty());
    assert!(bs["day_records"].as_array().unwrap().is_empty());
    assert!(
        bs["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["owner_user_id"] == me_ben["id"])
    );
    let (_, bsum, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{today}/summary"),
            Some(&ben),
            None,
        )
        .await;
    assert_eq!(
        (bsum["record"].clone(), bsum["metrics"].clone()),
        (Value::Null, json!([]))
    );
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/metrics/{mood}"),
            Some(&ben),
            Some(json!({"name": "x"})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/metrics/{mood}/entries"),
            Some(&ben),
            Some(json!({"value": 1})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let mut seen = 0;
    while let Ok(c) = rx.try_recv() {
        if ["day_record", "metric", "metric_entry"].contains(&c.kind)
            && c.data["user_id"]
                .as_str()
                .or(c.data["owner_user_id"].as_str())
                == me_anna["id"].as_str()
        {
            assert_eq!(
                c.audience,
                vec![me_anna["id"].as_str().unwrap().to_string()],
                "{} went to {:?}",
                c.kind,
                c.audience
            );
            seen += 1;
        }
    }
    assert!(seen >= 8, "saw {seen} tracking events");
}

#[tokio::test]
async fn tracking_water_emoji_and_quick_amounts() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let (_, me, _) = t.req("GET", "/api/v1/me", Some(&anna), None).await;
    let uid = me["id"].as_str().unwrap().to_string();
    let water_rows = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM metric_definitions WHERE owner_user_id = ? AND key = 'water'",
        )
        .bind(&uid)
        .fetch_one(&t.state.db.read)
        .await
        .unwrap()
    };

    // A new user gets water with mood and weight, once however often they sync.
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(water_rows().await, 1);
    let metrics = full["metrics"].as_array().unwrap().clone();
    let water = metrics
        .iter()
        .find(|m| m["key"] == "water")
        .unwrap()
        .clone();
    assert_eq!(
        (
            &water["emoji"],
            &water["unit"],
            &water["aggregate"],
            &water["presets"]
        ),
        (
            &json!("💧"),
            &json!("ml"),
            &json!("sum"),
            &json!([100.0, 200.0, 1000.0])
        )
    );
    let mood = metrics.iter().find(|m| m["key"] == "mood").unwrap();
    assert_eq!(mood["emoji"], "🙂");
    let wid = water["id"].as_str().unwrap().to_string();

    // An existing user (from before water) gets it on their next sync, as a change.
    sqlx::query("DELETE FROM metric_definitions WHERE id = ?")
        .bind(&wid)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let rev = full["rev"].as_i64().unwrap();
    let (_, inc, _) = t
        .req(
            "GET",
            &format!("/api/v1/sync?since={rev}"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(water_rows().await, 1);
    let water = inc["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["key"] == "water")
        .expect("water in the incremental sync")
        .clone();
    let wid = water["id"].as_str().unwrap().to_string();

    // Water sums over the day; its unit stays ml.
    for v in [200.0, 200.0, 1000.0] {
        let (s, _, _) = t
            .req(
                "POST",
                &format!("/api/v1/metrics/{wid}/entries"),
                Some(&anna),
                Some(json!({"value": v})),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
    }
    let today = full["today"].as_str().unwrap();
    let (_, sum, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{today}/summary"),
            Some(&anna),
            None,
        )
        .await;
    let day = sum["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["metric_id"] == wid.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        (day["value"].as_f64(), day["entries"].as_i64()),
        (Some(1400.0), Some(3))
    );
    let (s, w, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/metrics/{wid}"),
            Some(&anna),
            Some(json!({"unit": "oz", "presets": [250, 500], "archived": true})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        (&w["unit"], &w["presets"], &w["archived"]),
        (&json!("ml"), &json!([250.0, 500.0]), &json!(true))
    );

    // Custom metrics take an emoji and quick amounts.
    let (s, sleep, _) = t
        .req(
            "POST",
            "/api/v1/metrics",
            Some(&anna),
            Some(json!({"name": "Sleep", "kind": "number", "unit": "h", "emoji": " 😴 ", "presets": [7, 8]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{sleep}");
    assert_eq!(
        (&sleep["emoji"], &sleep["presets"]),
        (&json!("😴"), &json!([7.0, 8.0]))
    );
    let sid = sleep["id"].as_str().unwrap();
    let (s, p, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/metrics/{sid}"),
            Some(&anna),
            Some(json!({"emoji": "🛌", "presets": [], "position": "a5"})),
        )
        .await;
    assert_eq!(
        (s, &p["emoji"], &p["presets"], &p["position"]),
        (StatusCode::OK, &json!("🛌"), &json!([]), &json!("a5"))
    );
    for bad in [
        json!({"presets": [1, 2, 3, 4, 5, 6, 7]}),
        json!({"presets": [0]}),
        json!({"presets": [2e6]}),
        json!({"emoji": "x".repeat(40)}),
        json!({"emoji": "a\nb"}),
    ] {
        let (s, _, _) = t
            .req(
                "PATCH",
                &format!("/api/v1/metrics/{sid}"),
                Some(&anna),
                Some(bad.clone()),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/metrics",
            Some(&anna),
            Some(json!({"name": "Energy", "kind": "scale", "presets": [1]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "quick amounts are for numbers");
}

#[tokio::test]
async fn goals_progress_sharing_and_reviews() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;

    // A project with a subproject: 4 tasks, 1 done, 1 won't do (doesn't count).
    let (_, house, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Renovation"})),
        )
        .await;
    let (_, kitchen, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Kitchen", "parent_id": house["id"]})),
        )
        .await;
    let mut ids = vec![];
    for (title, pid) in [
        ("Plan", &house["id"]),
        ("Paint", &house["id"]),
        ("Tiles", &kitchen["id"]),
        ("Sink", &kitchen["id"]),
    ] {
        let (_, x, _) = t
            .req(
                "POST",
                "/api/v1/tasks",
                Some(&anna),
                Some(json!({"title": title, "project_id": pid})),
            )
            .await;
        ids.push(x["id"].as_str().unwrap().to_string());
    }
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", ids[0]),
        Some(&anna),
        Some(json!({"status": "done"})),
    )
    .await;
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", ids[3]),
        Some(&anna),
        Some(json!({"status": "wont_do"})),
    )
    .await;
    let (_, loose, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Ask for quotes"})),
        )
        .await;

    let (s, goal, _) = t
        .req(
            "POST",
            "/api/v1/goals",
            Some(&anna),
            Some(json!({
                "title": "Finish the renovation", "target_date": "2027-06-01",
                "milestones": [{"id": "m1", "title": "Kitchen done", "due_date": null, "done": true}, {"id": "m2", "title": "Move back in", "due_date": null, "done": false}],
                "project_ids": [house["id"]], "task_ids": [loose["id"]]
            })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{goal}");
    let gid = goal["id"].as_str().unwrap().to_string();
    let progress_of = |v: &Value| {
        v.as_array()
            .unwrap()
            .iter()
            .find(|p| p["goal_id"] == gid.as_str())
            .unwrap()
            .clone()
    };
    let (_, p, _) = t
        .req("GET", "/api/v1/goals/progress", Some(&anna), None)
        .await;
    let p = progress_of(&p);
    // Milestones 1/2, tasks 1/4 (Plan done of Plan, Paint, Tiles + the loose one).
    assert_eq!(
        (
            p["milestones_done"].as_i64(),
            p["milestones"].as_i64(),
            p["tasks_done"].as_i64(),
            p["tasks"].as_i64()
        ),
        (Some(1), Some(2), Some(1), Some(4))
    );
    assert_eq!(p["progress"], 2.0 / 6.0);

    // Manual override wins; null goes back to derived.
    t.req(
        "PATCH",
        &format!("/api/v1/goals/{gid}"),
        Some(&anna),
        Some(json!({"progress_override": 0.8})),
    )
    .await;
    let (_, p, _) = t
        .req("GET", "/api/v1/goals/progress", Some(&anna), None)
        .await;
    assert_eq!(
        (
            progress_of(&p)["progress"].as_f64(),
            progress_of(&p)["derived"].as_f64()
        ),
        (Some(0.8), Some(2.0 / 6.0))
    );
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/goals/{gid}"),
            Some(&anna),
            Some(json!({"progress_override": 1.5})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Links must be visible to you.
    let (_, bens, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&ben),
            Some(json!({"name": "Ben's"})),
        )
        .await;
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/goals/{gid}"),
            Some(&anna),
            Some(json!({"project_ids": [bens["id"]]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Shared with the family: Ben sees it; unsharing takes it away again.
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    t.req(
        "POST",
        &format!("/api/v1/groups/{}/members", fam["id"].as_str().unwrap()),
        Some(&anna),
        Some(json!({"user_id": me_ben["id"]})),
    )
    .await;
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(b["goals"], json!([]));
    t.req(
        "PATCH",
        &format!("/api/v1/goals/{gid}"),
        Some(&anna),
        Some(json!({"owner_group_id": fam["id"]})),
    )
    .await;
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(b["goals"][0]["title"], "Finish the renovation");
    let mut rx = t.state.bus.subscribe();
    t.req(
        "PATCH",
        &format!("/api/v1/goals/{gid}"),
        Some(&anna),
        Some(json!({"owner_group_id": null})),
    )
    .await;
    let mut removed_for_ben = false;
    while let Ok(c) = rx.try_recv() {
        if c.kind == "goal"
            && c.audience.iter().any(|a| a.starts_with("g:"))
            && c.data["deleted_at"].is_string()
        {
            removed_for_ben = true;
        }
    }
    assert!(removed_for_ben, "the group hears it's gone");
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/goals/{gid}"),
            Some(&ben),
            Some(json!({"title": "x"})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Review: a note per goal, and the review counts as done.
    let (_, me, _) = t.req("GET", "/api/v1/me", Some(&anna), None).await;
    assert_eq!(
        (me["review_cadence"].as_str(), &me["last_review_date"]),
        (Some("weekly"), &Value::Null)
    );
    let (s, me, _) = t
        .req(
            "POST",
            "/api/v1/goals/review",
            Some(&anna),
            Some(json!({"notes": [{"goal_id": gid, "note": "Kitchen is nearly there"}]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{me}");
    assert!(me["last_review_date"].is_string());
    let (_, revs, _) = t
        .req(
            "GET",
            &format!("/api/v1/goals/{gid}/reviews"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(revs[0]["note"], "Kitchen is nearly there");
    assert_eq!(revs[0]["progress"], 0.8);
    let (s, _, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&anna),
            Some(json!({"review_cadence": "daily"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn goal_tree_routines_and_rules() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;
    let today = today_of(&t, &anna).await;
    let goal = |body: Value| {
        let t = &t;
        let anna = anna.clone();
        async move {
            let (s, g, _) = t
                .req("POST", "/api/v1/goals", Some(&anna), Some(body))
                .await;
            assert_eq!(s, StatusCode::OK, "{g}");
            g["id"].as_str().unwrap().to_string()
        }
    };
    let patch = |id: String, body: Value, who: String| {
        let t = &t;
        async move {
            t.req(
                "PATCH",
                &format!("/api/v1/goals/{id}"),
                Some(&who),
                Some(body),
            )
            .await
        }
    };
    let progress = |who: String| {
        let t = &t;
        async move {
            let (_, v, _) = t
                .req("GET", "/api/v1/goals/progress", Some(&who), None)
                .await;
            v.as_array()
                .unwrap()
                .iter()
                .map(|p| (p["goal_id"].as_str().unwrap().to_string(), p.clone()))
                .collect::<std::collections::HashMap<_, _>>()
        }
    };

    // A routine with one done and one missed run in the last four weeks.
    let (_, run, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&anna),
            Some(json!({"title": "Go running", "mode": "repeat", "rrule": "FREQ=DAILY"})),
        )
        .await;
    let occ = occurrences(&t, &anna, run["id"].as_str().unwrap()).await;
    for (o, days_ago, status) in [(&occ[0], 3, "done"), (&occ[1], 2, "missed")] {
        sqlx::query("UPDATE tasks SET occurrence_date = ?, status = ? WHERE id = ?")
            .bind(ymd(today - chrono::Duration::days(days_ago)))
            .bind(status)
            .bind(o["id"].as_str().unwrap())
            .execute(&t.state.db.write)
            .await
            .unwrap();
    }

    // Have a good life > Earn good money (1 of 4 milestones), Have good health (+ running).
    let life = goal(json!({"title": "Have a good life"})).await;
    let ms = |done: [bool; 4]| {
        json!(done.iter().enumerate().map(|(i, d)| json!({"id": format!("m{i}"), "title": "Step", "due_date": null, "done": d})).collect::<Vec<_>>())
    };
    let money = goal(json!({"title": "Earn good money", "parent_id": life, "milestones": ms([true, false, false, false])})).await;
    let health =
        goal(json!({"title": "Have good health", "parent_id": life, "series_ids": [run["id"]]}))
            .await;
    // A rule under health: no daily question, no progress.
    let (s, junk, _) = t
        .req(
            "POST",
            "/api/v1/goals",
            Some(&anna),
            Some(json!({"title": "Eat less junk", "kind": "rule", "parent_id": health})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{junk}");
    assert_eq!(junk["start_date"], ymd(today));
    let junk = junk["id"].as_str().unwrap().to_string();
    let (s, _, _) = t
        .req(
            "PUT",
            &format!("/api/v1/goals/{junk}/checks/{}", ymd(today)),
            Some(&anna),
            Some(json!({"result": "yes"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "rules aren't answered per day");

    let p = progress(anna.clone()).await;
    assert_eq!(p[&health]["routines"][0]["done"], 1);
    assert_eq!(p[&health]["routines"][0]["missed"], 1);
    assert_eq!(p[&health]["progress"], 0.5);
    assert_eq!(p[&money]["progress"], 0.25);
    assert_eq!(p[&life]["progress"], (0.25 + 0.5) / 2.0);
    assert_eq!(p[&junk]["progress"], Value::Null);

    // No cycles, and rules have no sub-goals.
    let (s, _, _) = patch(life.clone(), json!({"parent_id": health}), anna.clone()).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = patch(life.clone(), json!({"parent_id": life}), anna.clone()).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/goals",
            Some(&anna),
            Some(json!({"title": "x", "parent_id": junk})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = patch(health.clone(), json!({"kind": "rule"}), anna.clone()).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "it has a sub-goal");

    // Sharing the top-level goal shares the tree; a goal moved under it joins the group.
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    t.req(
        "POST",
        &format!("/api/v1/groups/{}/members", fam["id"].as_str().unwrap()),
        Some(&anna),
        Some(json!({"user_id": me_ben["id"]})),
    )
    .await;
    let (s, _, _) = patch(
        life.clone(),
        json!({"owner_group_id": fam["id"]}),
        anna.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(b["goals"].as_array().unwrap().len(), 4);
    let (s, _, _) = patch(money.clone(), json!({"owner_group_id": null}), anna.clone()).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "shared with its tree");
    let side = goal(json!({"title": "Side gig"})).await;
    let (s, g, _) = patch(side.clone(), json!({"parent_id": money}), anna.clone()).await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert_eq!(
        (&g["owner_group_id"], &g["owner_user_id"]),
        (&fam["id"], &Value::Null)
    );
    // Ben doesn't see Anna's routine: for him health has nothing to measure.
    let p = progress(ben.clone()).await;
    assert_eq!(p[&health]["progress"], Value::Null);
    assert_eq!(p[&money]["progress"], 0.25);

    // A linked task that's deleted later doesn't block edits; a new unknown one does.
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Ask for a raise"})),
        )
        .await;
    let (s, _, _) = patch(
        money.clone(),
        json!({"task_ids": [task["id"]]}),
        anna.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    t.req(
        "DELETE",
        &format!("/api/v1/tasks/{}", task["id"].as_str().unwrap()),
        Some(&anna),
        None,
    )
    .await;
    let (s, _, _) = patch(money.clone(), json!({"title": "Earn well"}), ben.clone()).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = patch(
        money.clone(),
        json!({"task_ids": [task["id"], "01JUNKJUNKJUNKJUNKJUNKJUNK"]}),
        anna.clone(),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = patch(money.clone(), json!({"series_ids": ["nope"]}), ben.clone()).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "unknown routine");

    // Deleting a goal moves its sub-goals up to its parent.
    t.req(
        "DELETE",
        &format!("/api/v1/goals/{health}"),
        Some(&anna),
        None,
    )
    .await;
    let (_, all, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    let rule = all["goals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == junk.as_str())
        .unwrap()
        .clone();
    assert_eq!(rule["parent_id"], life.as_str());

    // Unsharing the tree takes it all away from Ben.
    patch(life.clone(), json!({"owner_group_id": null}), anna.clone()).await;
    let (_, b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(b["goals"], json!([]));

    // The export has your goals.
    let (_, ex, _) = t.req("GET", "/api/v1/export", Some(&anna), None).await;
    let titles: Vec<&str> = ex["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["title"].as_str().unwrap())
        .collect();
    assert!(titles.contains(&"Have a good life") && titles.contains(&"Eat less junk"));
    assert!(!titles.contains(&"Have good health"), "deleted");
    assert!(ex["goal_reviews"].is_array() && ex["habit_checks"].is_array());
}

// ----- Web Push (Phase 6.2): a mock push service that decrypts what it receives -----

#[tokio::test]
async fn web_push_reaches_devices_and_respects_settings() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    type Got = std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>;
    let got: Got = Default::default();
    let gone = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let app = {
        let (got, gone) = (got.clone(), gone.clone());
        Router::new().fallback(
            move |headers: axum::http::HeaderMap, body: axum::body::Bytes| {
                let (got, gone) = (got.clone(), gone.clone());
                async move {
                    let auth = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_string();
                    got.lock().unwrap().push((auth, body.to_vec()));
                    if gone.load(std::sync::atomic::Ordering::SeqCst) {
                        StatusCode::GONE
                    } else {
                        StatusCode::CREATED
                    }
                }
            },
        )
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}/push/device1", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    // The device's keys, as a browser would create them.
    let ua_secret = p256::SecretKey::random(&mut rand::rngs::OsRng);
    let p256dh = B64.encode(ua_secret.public_key().to_encoded_point(false).as_bytes());
    let auth_secret = [7u8; 16];
    let (_, key, _) = t.req("GET", "/api/v1/push/key", Some(&anna), None).await;
    let (s, _, _) = t
        .req("POST", "/api/v1/push/subscriptions", Some(&anna), Some(json!({"endpoint": "http://example.com/x", "keys": {"p256dh": p256dh, "auth": B64.encode(auth_secret)}})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "push services are HTTPS");
    let (s, _, _) = t
        .req("POST", "/api/v1/push/subscriptions", Some(&anna), Some(json!({"endpoint": endpoint, "keys": {"p256dh": p256dh, "auth": B64.encode(auth_secret)}})))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    let wait = |n: usize| {
        let got = got.clone();
        async move {
            for _ in 0..100 {
                if got.lock().unwrap().len() >= n {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            }
            panic!("no push arrived");
        }
    };
    let (_, st, _) = t.req("POST", "/api/v1/push/test", Some(&anna), None).await;
    assert_eq!(st["devices"], 1);
    wait(1).await;
    let (auth, body) = got.lock().unwrap()[0].clone();
    assert!(
        auth.starts_with("vapid t=")
            && auth.ends_with(&format!("k={}", key["public_key"].as_str().unwrap())),
        "{auth}"
    );
    let plain = web_push_native::decrypt(
        body,
        &ua_secret,
        &web_push_native::Auth::clone_from_slice(&auth_secret),
    )
    .unwrap();
    let n: Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(
        (n["title"].as_str(), n["url"].as_str()),
        (Some("Streamline"), Some("/settings"))
    );

    // Kinds the user turned off aren't sent (here: a task becoming ready).
    let (s, me, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&anna),
            Some(json!({"notify_off": ["ready"]})),
        )
        .await;
    assert_eq!(
        (s, me["notify_off"].clone()),
        (StatusCode::OK, json!(["ready"]))
    );
    let (s, _, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&anna),
            Some(json!({"notify_off": ["bogus"]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, a, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Wash"})),
        )
        .await;
    t.req(
        "POST",
        "/api/v1/tasks",
        Some(&anna),
        Some(json!({"title": "Dry", "depends_on": [a["id"]]})),
    )
    .await;
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", a["id"].as_str().unwrap()),
        Some(&anna),
        Some(json!({"status": "done"})),
    )
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        got.lock().unwrap().len(),
        1,
        "the 'ready' notification was off"
    );

    // A device that's gone (410) is forgotten.
    gone.store(true, std::sync::atomic::Ordering::SeqCst);
    t.req("POST", "/api/v1/push/test", Some(&anna), None).await;
    wait(2).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let (_, st, _) = t.req("POST", "/api/v1/push/test", Some(&anna), None).await;
    assert_eq!(st["devices"], 0);
}

#[tokio::test]
async fn backups_for_admins() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    t.req(
        "POST",
        "/api/v1/tasks",
        Some(&anna),
        Some(json!({"title": "Keep me safe"})),
    )
    .await;
    let (s, _, _) = t
        .req("POST", "/api/v1/admin/backups", Some(&anna), None)
        .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let mut names = vec![];
    for _ in 0..4 {
        let (s, b, _) = t
            .req("POST", "/api/v1/admin/backups", Some(&admin), None)
            .await;
        assert_eq!(s, StatusCode::OK, "{b}");
        names.push(b["name"].as_str().unwrap().to_string());
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await; // names have seconds
    }
    let (_, list, _) = t
        .req("GET", "/api/v1/admin/backups", Some(&admin), None)
        .await;
    assert_eq!(
        list.as_array().unwrap().len(),
        3,
        "keeps the newest 3 (test config)"
    );
    assert_eq!(list[0]["name"].as_str().unwrap(), names[3]);
    // The copy is a working database with the data in it.
    let path = t.state.config.data_dir.join("backups").join(&names[3]);
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=ro", path.display()))
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE title = 'Keep me safe'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
    let (s, _, _) = t
        .req(
            "GET",
            "/api/v1/admin/backups/..%2Fstreamline.db",
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

// ----- Security review fixes (D-67) -----

#[tokio::test]
async fn security_review_regressions() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;

    // Security headers on app and API responses.
    let req = Request::builder()
        .uri("/")
        .header(header::HOST, "localhost:3000")
        .body(Body::empty())
        .unwrap();
    let res = t.app.clone().oneshot(req).await.unwrap();
    let h = res.headers();
    assert!(
        h.get("content-security-policy")
            .unwrap()
            .to_str()
            .unwrap()
            .contains("script-src 'self'")
    );
    assert_eq!(h.get("x-frame-options").unwrap(), "DENY");
    assert_eq!(h.get("x-content-type-options").unwrap(), "nosniff");

    // A password change revokes API tokens.
    let (_, tok, _) = t
        .req(
            "POST",
            "/api/v1/tokens",
            Some(&anna),
            Some(json!({"name": "script"})),
        )
        .await;
    let token = tok["token"].as_str().unwrap().to_string();
    assert_eq!(
        t.req("GET", "/api/v1/me", Some(&token), None).await.0,
        StatusCode::OK
    );
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/me/password",
            Some(&anna),
            Some(json!({"current_password": "password123", "new_password": "another-pass-1"})),
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(
        t.req("GET", "/api/v1/me", Some(&token), None).await.0,
        StatusCode::UNAUTHORIZED
    );

    // Outbound addresses: cloud metadata and link-local are refused.
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/calendar/test",
            Some(&anna),
            Some(
                json!({"url": "http://169.254.169.254/latest/", "username": "a", "password": "b"}),
            ),
        )
        .await;
    assert_eq!(v["ok"], false);
    let (s, _, _) = t
        .req("POST", "/api/v1/push/subscriptions", Some(&anna), Some(json!({"endpoint": "https://169.254.169.254/x", "keys": {"p256dh": "a", "auth": "b"}})))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&anna),
            Some(json!({"ntfy_url": "http://[fe80::1]/topic"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Colours are colours (they end up in other members' CSS).
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "X", "color": "url(https://evil/x)"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // A known id can't overwrite another user's day entry.
    let d1 = ymd(today_of(&t, &ben).await + chrono::Duration::days(2));
    let d2 = ymd(today_of(&t, &anna).await + chrono::Duration::days(3));
    let (_, bt, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&ben),
            Some(json!({"title": "Ben's"})),
        )
        .await;
    let (_, be, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{d1}/entries"),
            Some(&ben),
            Some(json!({"task_id": bt["id"], "start_time": "09:00"})),
        )
        .await;
    let (_, at, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Anna's"})),
        )
        .await;
    t.req(
        "POST",
        &format!("/api/v1/days/{d2}/entries"),
        Some(&anna),
        Some(json!({"id": be["id"], "task_id": at["id"], "start_time": "18:00"})),
    )
    .await;
    let (_, day, _) = t
        .req("GET", &format!("/api/v1/days/{d1}"), Some(&ben), None)
        .await;
    let e = day["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == be["id"])
        .cloned()
        .expect("Ben's entry is still there");
    assert_eq!(
        (e["start_time"].as_str(), e["task_id"].clone()),
        (Some("09:00"), bt["id"].clone())
    );

    // A shared goal doesn't reveal a member's private work.
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    t.req(
        "POST",
        &format!("/api/v1/groups/{}/members", fam["id"].as_str().unwrap()),
        Some(&anna),
        Some(json!({"user_id": me_ben["id"]})),
    )
    .await;
    let (_, private, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Private"})),
        )
        .await;
    t.req(
        "POST",
        "/api/v1/tasks",
        Some(&anna),
        Some(json!({"title": "secret", "project_id": private["id"]})),
    )
    .await;
    let (_, g, _) = t
        .req(
            "POST",
            "/api/v1/goals",
            Some(&anna),
            Some(json!({"title": "Shared", "project_ids": [private["id"]]})),
        )
        .await;
    t.req(
        "PATCH",
        &format!("/api/v1/goals/{}", g["id"].as_str().unwrap()),
        Some(&anna),
        Some(json!({"owner_group_id": fam["id"]})),
    )
    .await;
    let of = |v: &Value| {
        v.as_array()
            .unwrap()
            .iter()
            .find(|p| p["goal_id"] == g["id"])
            .unwrap()["tasks"]
            .as_i64()
    };
    let (_, pa, _) = t
        .req("GET", "/api/v1/goals/progress", Some(&anna), None)
        .await;
    let (_, pb, _) = t
        .req("GET", "/api/v1/goals/progress", Some(&ben), None)
        .await;
    assert_eq!((of(&pa), of(&pb)), (Some(1), Some(0)));
}

#[tokio::test]
async fn parallel_login_bursts_are_throttled() {
    let t = setup().await;
    let admin = t.admin().await;
    t.user(&admin, "anna").await;
    let attempts = (0..15).map(|_| {
        t.req(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({"username": "anna", "password": "wrong-password"})),
        )
    });
    let results = futures_util::future::join_all(attempts).await;
    let limited = results
        .iter()
        .filter(|r| r.0 == StatusCode::TOO_MANY_REQUESTS)
        .count();
    assert!(
        limited >= 5,
        "only {limited} of 15 parallel attempts were throttled"
    );
    // The right password is refused too while throttled.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/auth/login",
            None,
            Some(json!({"username": "anna", "password": "password123"})),
        )
        .await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn calendar_events_link_to_tasks_and_projects() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let (url, dav) = mock_dav().await;
    let tomorrow = (chrono::Utc::now() + chrono::Duration::days(1))
        .date_naive()
        .and_hms_opt(9, 0, 0)
        .unwrap()
        .and_utc();
    {
        let mut d = dav.lock().unwrap();
        d.ctag = 1;
        d.objects.insert(
            "/dav/anna/work/b.ics".into(),
            (
                "\"1\"".into(),
                vevent(
                    "b",
                    tomorrow,
                    "SUMMARY:Team meeting\r\nRRULE:FREQ=WEEKLY;COUNT=3\r\n",
                ),
            ),
        );
    }
    let (s, _, _) = t
        .req(
            "PUT",
            "/api/v1/calendar/account",
            Some(&anna),
            Some(json!({"url": url, "username": "anna", "password": "secret"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    let events = full["events"].as_array().unwrap();
    assert_eq!(events.len(), 3);
    let cal = events[0]["calendar_id"].as_str().unwrap().to_string();
    let first = events
        .iter()
        .min_by_key(|e| e["start_at"].as_str().unwrap().to_string())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (_, project, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Team"})),
        )
        .await;
    let pid = project["id"].as_str().unwrap();

    // The whole series goes into the project; it syncs to anna only.
    let put = |auth: String, body: Value| {
        let t = &t;
        async move {
            t.req(
                "PUT",
                "/api/v1/calendar/event-projects",
                Some(&auth),
                Some(body),
            )
            .await
        }
    };
    let (s, _, _) = put(
        anna.clone(),
        json!({"calendar_id": cal, "uid": "b", "project_id": null}),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "nothing to clear");
    let (s, _, _) = put(
        anna.clone(),
        json!({"calendar_id": cal, "uid": "b", "project_id": "nope"}),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "unknown project");
    let (s, link, _) = put(
        anna.clone(),
        json!({"calendar_id": cal, "uid": "b", "project_id": pid}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{link}");
    assert_eq!(link["project_id"], pid);
    let (s, _, _) = put(
        ben.clone(),
        json!({"calendar_id": cal, "uid": "b", "project_id": null}),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "not ben's event");
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(full["event_projects"][0]["id"], link["id"]);
    let (_, bens, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert_eq!(bens["event_projects"], json!([]));

    // A todo for one meeting; only the event's owner can link to it.
    let (s, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Prepare agenda", "project_id": pid, "event_id": first})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{task}");
    assert_eq!(task["event_id"], first.as_str());
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&ben),
            Some(json!({"title": "Snoop", "event_id": first})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let tid = task["id"].as_str().unwrap();
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{tid}"),
            Some(&anna),
            Some(json!({"event_id": null})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["event_id"], Value::Null);

    // Taking the series out of the project arrives as a tombstone; moving it back revives it.
    let rev = full["rev"].as_i64().unwrap();
    let (s, v, _) = put(
        anna.clone(),
        json!({"calendar_id": cal, "uid": "b", "project_id": null}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(v["deleted_at"].is_string());
    let (_, delta, _) = t
        .req(
            "GET",
            &format!("/api/v1/sync?since={rev}"),
            Some(&anna),
            None,
        )
        .await;
    assert!(delta["event_projects"][0]["deleted_at"].is_string());
    let (_, v, _) = put(
        anna.clone(),
        json!({"calendar_id": cal, "uid": "b", "project_id": pid}),
    )
    .await;
    assert_eq!(v["id"], link["id"]);
    assert_eq!(v["deleted_at"], Value::Null);

    // Disconnecting the calendar drops its project assignments.
    let (s, _, _) = t
        .req("DELETE", "/api/v1/calendar/account", Some(&anna), None)
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(full["event_projects"], json!([]));
}

#[tokio::test]
async fn project_ideas_ask_for_no_attention() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let post = |path: &'static str, body: Value| {
        let (t, admin) = (&t, &admin);
        async move { t.req("POST", path, Some(admin), Some(body)).await }
    };

    // An idea with a description; its subprojects are ideas too.
    let (s, idea, _) = post(
        "/api/v1/projects",
        json!({"name": "Greenhouse", "status": "idea", "description": "Small one by the shed.\nhttps://example.org/kits"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{idea}");
    assert_eq!(idea["status"], "idea");
    assert_eq!(
        idea["description"],
        "Small one by the shed.\nhttps://example.org/kits"
    );
    let idea_id = idea["id"].as_str().unwrap().to_string();
    let (_, sub, _) = post(
        "/api/v1/projects",
        json!({"name": "Kits", "parent_id": idea_id}),
    )
    .await;
    assert_eq!(sub["status"], "idea");
    let (s, _, _) = post(
        "/api/v1/projects",
        json!({"name": "X", "status": "someday"}),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Its tasks can be written down but not planned.
    let (_, kit, _) = post(
        "/api/v1/tasks",
        json!({"title": "Compare kits", "project_id": sub["id"]}),
    )
    .await;
    let (s, _, _) = post(
        "/api/v1/tasks",
        json!({"title": "Measure", "project_id": idea_id, "day": ymd(today)}),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, v, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{}/entries", ymd(today)),
            Some(&admin),
            Some(json!({"task_id": kit["id"]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert!(v["detail"].as_str().unwrap().contains("activate"), "{v}");

    // A routine in an idea makes no occurrences.
    let (s, routine, _) = post(
        "/api/v1/series",
        json!({"title": "Water seedlings", "mode": "repeat", "rrule": "FREQ=DAILY", "project_id": idea_id}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{routine}");
    let routine_id = routine["id"].as_str().unwrap().to_string();
    assert!(occurrences(&t, &admin, &routine_id).await.is_empty());

    // An active project turned back into an idea: its plan from today on is cleared,
    // earlier days are left alone and never roll over or miss.
    let (_, garden, _) = post("/api/v1/projects", json!({"name": "Garden"})).await;
    let garden_id = garden["id"].as_str().unwrap().to_string();
    let (_, garden_sub, _) = post(
        "/api/v1/projects",
        json!({"name": "Beds", "parent_id": garden_id}),
    )
    .await;
    let (_, today_task, _) = post(
        "/api/v1/tasks",
        json!({"title": "Dig", "project_id": garden_sub["id"], "day": ymd(today)}),
    )
    .await;
    let (_, old_task, _) = post(
        "/api/v1/tasks",
        json!({"title": "Sow", "project_id": garden_id, "day": ymd(today), "task_type_id": "tt_expires"}),
    )
    .await;
    sqlx::query("UPDATE day_entries SET date = date(?, '-2 day') WHERE task_id = ?")
        .bind(ymd(today))
        .bind(old_task["id"].as_str().unwrap())
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{garden_id}"),
            Some(&admin),
            Some(json!({"status": "idea", "description": "Next spring"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let project = |id: &str| {
        full["projects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        project(garden_sub["id"].as_str().unwrap())["status"],
        "idea"
    );
    assert_eq!(project(&garden_id)["description"], "Next spring");
    let (_, day, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{}", ymd(today)),
            Some(&admin),
            None,
        )
        .await;
    assert!(
        day["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["task_id"] != today_task["id"]),
        "today's plan no longer has the idea's task"
    );
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (_, day, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{}", ymd(today)),
            Some(&admin),
            None,
        )
        .await;
    assert!(
        day["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["task_id"] != old_task["id"]),
        "not carried"
    );
    let (_, v, _) = t
        .req(
            "GET",
            &format!("/api/v1/tasks/{}", old_task["id"].as_str().unwrap()),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(v["status"], "open", "not missed");

    // Moving a planned task into an idea takes it off today's plan too.
    let (_, inbox, _) = post(
        "/api/v1/tasks",
        json!({"title": "Buy seeds", "day": ymd(today)}),
    )
    .await;
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", inbox["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"project_id": idea_id})),
    )
    .await;
    let (_, day, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{}", ymd(today)),
            Some(&admin),
            None,
        )
        .await;
    assert!(
        day["entries"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["task_id"] != inbox["id"])
    );

    // Activating the idea: subprojects follow, tasks can be planned, the routine starts today
    // (it began three days ago, while the project was an idea).
    sqlx::query("UPDATE series SET dtstart = date(?, '-3 day') WHERE id = ?")
        .bind(ymd(today))
        .bind(&routine_id)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    assert!(occurrences(&t, &admin, &routine_id).await.is_empty());
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{idea_id}"),
            Some(&admin),
            Some(json!({"status": "active"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, full, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let sub_now = full["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == sub["id"])
        .unwrap()
        .clone();
    assert_eq!(sub_now["status"], "active");
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{}/entries", ymd(today)),
            Some(&admin),
            Some(json!({"task_id": kit["id"]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let occ = occurrences(&t, &admin, &routine_id).await;
    assert_eq!(
        occ.iter()
            .map(|o| o["occurrence_date"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [ymd(today), ymd(today + chrono::Duration::days(1))],
        "no catching up on the days it was an idea"
    );
}

#[tokio::test]
async fn projects_get_distinct_marks() {
    let t = setup().await;
    let admin = t.admin().await;
    let create = |body: Value| {
        let (t, admin) = (&t, &admin);
        async move {
            t.req("POST", "/api/v1/projects", Some(admin), Some(body))
                .await
                .1
        }
    };
    let house = create(json!({"name": "House"})).await;
    let garden = create(json!({"name": "Garden"})).await;
    assert_eq!(
        (&house["color"], &house["shape"]),
        (&json!("#dc2626"), &json!("circle"))
    );
    assert_eq!(
        (&garden["color"], &garden["shape"]),
        (&json!("#1e66cc"), &json!("square"))
    );
    // Subprojects keep the parent's colour with a shape of their own.
    let beds = create(json!({"name": "Beds", "parent_id": garden["id"]})).await;
    let shed = create(json!({"name": "Shed", "parent_id": garden["id"]})).await;
    assert_eq!(beds["color"], garden["color"]);
    assert_eq!(
        (&beds["shape"], &shed["shape"]),
        (&json!("circle"), &json!("triangle"))
    );
    // Chosen marks are kept; shapes are checked.
    let mine = create(json!({"name": "Mine", "color": "#16a34a", "shape": "star"})).await;
    assert_eq!(
        (&mine["color"], &mine["shape"]),
        (&json!("#16a34a"), &json!("star"))
    );
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&admin),
            Some(json!({"name": "X", "shape": "blob"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/projects/{}", house["id"].as_str().unwrap()),
            Some(&admin),
            Some(json!({"shape": "hexagon"})),
        )
        .await;
    assert_eq!((s, &v["shape"]), (StatusCode::OK, &json!("hexagon")));
    // Another user's projects don't count: they start from the first pair.
    let anna = t.user(&admin, "anna").await;
    let (_, a, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Work"})),
        )
        .await;
    assert_eq!(
        (&a["color"], &a["shape"]),
        (&json!("#dc2626"), &json!("circle"))
    );
}

#[tokio::test]
async fn waiting_for_results() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Train the model", "task_type_id": "tt_expires", "day": ymd(today)})),
        )
        .await;
    let id = task["id"].as_str().unwrap().to_string();
    let path = format!("/api/v1/tasks/{id}");
    let patch = |body: Value| {
        let (t, admin, path) = (&t, &admin, &path);
        async move { t.req("PATCH", path, Some(admin), Some(body)).await }
    };

    // Bad input.
    let (s, _, _) = patch(json!({"waiting": true, "check_back_at": "at four"})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = patch(json!({"waiting_note": "loss curve"})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Start waiting: in progress, with a check-back time (stored in UTC) and a note.
    let (s, v, _) = patch(json!({"waiting": true, "check_back_at": "2099-01-01T12:00:00+02:00", "waiting_note": " loss curve "})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["waiting_since"].is_string());
    assert!(v["started_at"].is_string());
    assert_eq!(v["check_back_at"], "2099-01-01T10:00:00.000Z");
    assert_eq!(v["waiting_note"], "loss curve");

    // The planner leaves it alone.
    let (_, plan, _) = t
        .req(
            "POST",
            &format!(
                "/api/v1/days/{}/suggest",
                ymd(today + chrono::Duration::days(1))
            ),
            Some(&admin),
            None,
        )
        .await;
    let mentions = |plan: &Value| plan.to_string().contains(&id);
    assert!(!mentions(&plan));

    // Its day passes: an "expires" task that is waiting carries on instead of missing.
    sqlx::query("UPDATE day_entries SET date = ? WHERE task_id = ?")
        .bind(ymd(today - chrono::Duration::days(1)))
        .bind(&id)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let (_, v, _) = t.req("GET", &path, Some(&admin), None).await;
    assert_eq!(v["status"], "open");
    assert_eq!(v["carry_count"], 1);
    let date: String = sqlx::query_scalar("SELECT date FROM day_entries WHERE task_id = ?")
        .bind(&id)
        .fetch_one(&t.state.db.read)
        .await
        .unwrap();
    assert_eq!(date, ymd(today));

    // Check-back time comes: waiting ends once (in progress, "check back now").
    sqlx::query("UPDATE tasks SET check_back_at = '2000-01-01T00:00:00.000Z' WHERE id = ?")
        .bind(&id)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    streamline::waiting::check_back(&t.state).await.unwrap();
    streamline::waiting::check_back(&t.state).await.unwrap();
    let (_, v, _) = t.req("GET", &path, Some(&admin), None).await;
    assert!(v["waiting_since"].is_null());
    assert_eq!(v["check_back_at"], "2000-01-01T00:00:00.000Z");
    assert!(v["started_at"].is_string());
    let checks: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM task_events WHERE task_id = ? AND kind = 'check_back'",
    )
    .bind(&id)
    .fetch_one(&t.state.db.read)
    .await
    .unwrap();
    assert_eq!(checks, 1);

    // Waiting again without a time: the used-up check-back is dropped.
    let (_, v, _) = patch(json!({"waiting": true})).await;
    assert!(v["waiting_since"].is_string());
    assert!(v["check_back_at"].is_null());
    assert_eq!(v["waiting_note"], "loss curve");

    // Completing clears waiting; a finished task can't wait.
    let (_, v, _) = patch(json!({"status": "done"})).await;
    assert!(v["waiting_since"].is_null());
    assert_eq!(v["waiting_note"], "");
    let (s, _, _) = patch(json!({"waiting": true})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Ending a wait by hand keeps the task in progress.
    let (_, other, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Reply from the bank"})),
        )
        .await;
    let opath = format!("/api/v1/tasks/{}", other["id"].as_str().unwrap());
    t.req(
        "PATCH",
        &opath,
        Some(&admin),
        Some(json!({"waiting": true})),
    )
    .await;
    let (_, v, _) = t
        .req(
            "PATCH",
            &opath,
            Some(&admin),
            Some(json!({"waiting": false})),
        )
        .await;
    assert!(v["waiting_since"].is_null());
    assert!(v["started_at"].is_string());
}

#[tokio::test]
async fn checklists_on_tasks_and_routines() {
    let t = setup().await;
    let admin = t.admin().await;
    let item = |id: &str, text: &str, done: bool| json!({"id": id, "text": text, "done": done});

    let (s, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Do laundry", "checklist": [item("a", " Sort ", false), item("b", "Wash", false), item("x", "  ", false)]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{task}");
    assert_eq!(
        task["checklist"],
        json!([item("a", "Sort", false), item("b", "Wash", false)])
    );
    let path = format!("/api/v1/tasks/{}", task["id"].as_str().unwrap());
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"checklist": [item("b", "Wash", true), item("a", "Sort", true)]})),
        )
        .await;
    assert_eq!(v["checklist"][0]["id"], "b");
    assert_eq!(v["checklist"][1]["done"], true);
    for bad in [
        json!([item("a", "x", false), item("a", "y", false)]),
        json!([item("has space", "x", false)]),
        json!(
            (0..51)
                .map(|i| item(&i.to_string(), "x", false))
                .collect::<Vec<_>>()
        ),
    ] {
        let (s, _, _) = t
            .req(
                "PATCH",
                &path,
                Some(&admin),
                Some(json!({"checklist": bad})),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }

    // A routine's occurrences start with its checklist, unticked.
    let (s, r, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&admin),
            Some(json!({"title": "Laundry", "mode": "repeat", "rrule": "FREQ=DAILY", "checklist": [item("s", "Sort", true), item("w", "Wash", false)]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let rid = r["id"].as_str().unwrap().to_string();
    let occ = occurrences(&t, &admin, &rid).await;
    assert!(!occ.is_empty());
    assert_eq!(
        occ[0]["checklist"],
        json!([item("s", "Sort", false), item("w", "Wash", false)])
    );

    // Tick one, then change the routine's list: ticks of items still there are kept.
    let oid = occ[0]["id"].as_str().unwrap().to_string();
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{oid}"),
        Some(&admin),
        Some(json!({"checklist": [item("s", "Sort", true), item("w", "Wash", false)]})),
    )
    .await;
    let today = today_of(&t, &admin).await;
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/series/{rid}"),
            Some(&admin),
            Some(json!({"from": ymd(today - chrono::Duration::days(1)), "checklist": [item("s", "Sort", false), item("h", "Hang", false)]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, o, _) = t
        .req("GET", &format!("/api/v1/tasks/{oid}"), Some(&admin), None)
        .await;
    let kept: Vec<(Value, Value)> = o["checklist"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["id"].clone(), i["done"].clone()))
        .collect();
    assert_eq!(
        kept,
        vec![(json!("s"), json!(true)), (json!("h"), json!(false))]
    );
    // The tick keeps its record (D-84).
    assert!(o["checklist"][0]["done_at"].is_string());
}

#[tokio::test]
async fn checklist_steps_show_in_the_day_log_on_the_day_they_were_done() {
    // D-84: wash on one day, fold on the next; each day's log shows its step.
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let yesterday = ymd(today - chrono::Duration::days(1));
    let item = |id: &str, done: bool| json!({"id": id, "text": id, "done": done});
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Do laundry", "checklist": [item("Wash", false), item("Fold", false)]})),
        )
        .await;
    let path = format!("/api/v1/tasks/{}", task["id"].as_str().unwrap());
    // Washed yesterday (an offline tick replayed now carries its own time).
    let washed = format!("{yesterday}T12:00:00.000Z");
    let mut wash = item("Wash", true);
    wash["done_at"] = json!(washed);
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"checklist": [wash, item("Fold", false)]})),
        )
        .await;
    assert_eq!(v["checklist"][0]["done_at"], washed.as_str());
    assert!(v["checklist"][1].get("done_at").is_none());
    // Folded today: the server stamps it, and keeps the earlier tick as it was.
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"checklist": [item("Wash", true), item("Fold", true)]})),
        )
        .await;
    assert_eq!(v["status"], "done");
    assert_eq!(v["checklist"][0]["done_at"], washed.as_str());
    assert!(v["checklist"][1]["done_at"].is_string());
    assert_eq!(v["checklist"][1]["done_by"], v["completed_by"]);

    let log = |date: String| {
        let t = &t;
        let admin = admin.clone();
        async move {
            let (_, v, _) = t
                .req(
                    "GET",
                    &format!("/api/v1/days/{date}/log"),
                    Some(&admin),
                    None,
                )
                .await;
            v.as_array()
                .unwrap()
                .iter()
                .map(|i| {
                    (
                        i["kind"].as_str().unwrap().to_string(),
                        i["text"].as_str().unwrap().to_string(),
                    )
                })
                .collect::<Vec<_>>()
        }
    };
    let y = log(yesterday.clone()).await;
    assert!(
        y.contains(&("step".into(), "Did “Wash” of “Do laundry”".into())),
        "{y:?}"
    );
    assert!(!y.iter().any(|(k, x)| k == "step" && x.contains("Fold")));
    let d = log(ymd(today)).await;
    assert!(
        d.contains(&("step".into(), "Did “Fold” of “Do laundry”".into())),
        "{d:?}"
    );
    assert!(d.iter().any(|(k, _)| k == "completed"));
    // Unticking takes the step out of the log again.
    t.req(
        "PATCH",
        &path,
        Some(&admin),
        Some(json!({"checklist": [item("Wash", true), item("Fold", false)]})),
    )
    .await;
    let d = log(ymd(today)).await;
    assert!(!d.iter().any(|(k, _)| k == "step"), "{d:?}");
}

#[tokio::test]
async fn checklist_completes_and_reopens_its_task() {
    let t = setup().await;
    let admin = t.admin().await;
    let item = |id: &str, done: bool| json!({"id": id, "text": id, "done": done});
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Do laundry", "checklist": [item("a", false), item("b", false)]})),
        )
        .await;
    let path = format!("/api/v1/tasks/{}", task["id"].as_str().unwrap());
    let patch = |body: Value| t.req("PATCH", &path, Some(&admin), Some(body));

    let (_, v, _) = patch(json!({"checklist": [item("a", true), item("b", false)]})).await;
    assert_eq!(v["status"], "open");
    // Ticking the last item completes the task (D-80).
    let (_, v, _) = patch(json!({"checklist": [item("a", true), item("b", true)]})).await;
    assert_eq!(v["status"], "done");
    assert!(v["completed_by"].is_string());
    // Unticking one reopens it.
    let (_, v, _) = patch(json!({"checklist": [item("a", true), item("b", false)]})).await;
    assert_eq!(v["status"], "open");
    assert!(v["completed_at"].is_null());
    // A status in the same request wins.
    let (_, v, _) =
        patch(json!({"checklist": [item("a", true), item("b", true)], "status": "open"})).await;
    assert_eq!(v["status"], "open");
    // Reopened by hand with everything ticked: editing a text doesn't complete it again.
    let (_, v, _) = patch(
        json!({"checklist": [item("a", true), json!({"id": "b", "text": "Wash", "done": true})]}),
    )
    .await;
    assert_eq!(v["status"], "open");
    // Skipped tasks aren't touched.
    patch(json!({"status": "skipped", "checklist": [item("a", false), item("b", false)]})).await;
    let (_, v, _) = patch(json!({"checklist": [item("a", true), item("b", true)]})).await;
    assert_eq!(v["status"], "skipped");
}

#[tokio::test]
async fn default_tasks() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;
    let id_of = |v: &Value| v["id"].as_str().unwrap().to_string();

    // A personal default task: the checklist is stored unticked.
    let (s, tpl, _) = t
        .req(
            "POST",
            "/api/v1/task-templates",
            Some(&anna),
            Some(json!({"title": " Do laundry ", "estimate_min": 20, "checklist": [{"id": "s", "text": "Sort", "done": true}, {"id": "w", "text": "Wash", "done": false}]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{tpl}");
    assert_eq!(tpl["title"], "Do laundry");
    assert_eq!(tpl["checklist"][0]["done"], false);
    let tid = id_of(&tpl);
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/task-templates",
            Some(&anna),
            Some(json!({"title": "x", "difficulty": 9})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/task-templates",
            Some(&anna),
            Some(json!({"title": "x", "task_type_id": "nope"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Synced to its owner only.
    let (_, sync_a, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(sync_a["task_templates"].as_array().unwrap().len(), 1);
    let (_, sync_b, _) = t.req("GET", "/api/v1/sync", Some(&ben), None).await;
    assert!(sync_b["task_templates"].as_array().unwrap().is_empty());
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/task-templates/{tid}"),
            Some(&ben),
            Some(json!({"title": "Mine"})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Shared with a group: members see and edit it.
    let (_, fam, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&anna),
            Some(json!({"name": "Family"})),
        )
        .await;
    let gid = id_of(&fam);
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;
    t.req(
        "POST",
        &format!("/api/v1/groups/{gid}/members"),
        Some(&anna),
        Some(json!({"user_id": id_of(&me_ben)})),
    )
    .await;
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/task-templates/{tid}"),
            Some(&anna),
            Some(json!({"owner_group_id": gid})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v, _) = t
        .req("PATCH", &format!("/api/v1/task-templates/{tid}"), Some(&ben), Some(json!({"estimate_min": null, "checklist": [{"id": "w", "text": "Wash", "done": true}]})))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(v["estimate_min"].is_null());
    assert_eq!(
        v["checklist"],
        json!([{"id": "w", "text": "Wash", "done": false}])
    );
    let (_, list, _) = t
        .req("GET", "/api/v1/task-templates", Some(&ben), None)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    // Deleted: gone from the list and the feed.
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/task-templates/{tid}"),
            Some(&ben),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, list, _) = t
        .req("GET", "/api/v1/task-templates", Some(&anna), None)
        .await;
    assert!(list.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn health_check_in() {
    let t = setup().await;
    let admin = t.admin().await;
    let other = t.user(&admin, "anna").await;
    let today = today_of(&t, &admin).await;
    let path = |d: chrono::NaiveDate| format!("/api/v1/days/{}/health", ymd(d));

    let (s, h, _) = t
        .req(
            "PUT",
            &path(today),
            Some(&admin),
            Some(json!({"status": "sick", "kind": "flu", "note": " fever at night "})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{h}");
    assert_eq!(h["note"], "fever at night");
    // One answer per day: setting it again changes the same record.
    let (_, h2, _) = t
        .req(
            "PUT",
            &path(today),
            Some(&admin),
            Some(json!({"status": "unwell"})),
        )
        .await;
    assert_eq!(h2["id"], h["id"]);
    assert!(h2["kind"].is_null());
    assert_eq!(h2["note"], "");
    // Past days can be filled in; future days and bad pairs can't.
    let (s, _, _) = t
        .req(
            "PUT",
            &path(today - chrono::Duration::days(3)),
            Some(&admin),
            Some(json!({"status": "injured", "kind": "back"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    for (d, body) in [
        (
            today + chrono::Duration::days(1),
            json!({"status": "great"}),
        ),
        (today, json!({"status": "great", "kind": "flu"})),
        (today, json!({"status": "sick", "kind": "back"})),
        (today, json!({"status": "tired"})),
        (today, json!({"status": "ok", "note": "x".repeat(201)})),
    ] {
        let (s, _, _) = t.req("PUT", &path(d), Some(&admin), Some(body)).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }

    // Personal: synced to its owner only, and in the export.
    let (_, mine, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    assert_eq!(mine["health_days"].as_array().unwrap().len(), 2);
    let (_, theirs, _) = t.req("GET", "/api/v1/sync", Some(&other), None).await;
    assert!(theirs["health_days"].as_array().unwrap().is_empty());
    let (_, export, _) = t.req("GET", "/api/v1/export", Some(&admin), None).await;
    assert_eq!(export["health"].as_array().unwrap().len(), 2);

    // Cleared.
    let (s, _, _) = t.req("DELETE", &path(today), Some(&admin), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, mine, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    assert_eq!(mine["health_days"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn offline_edits_merge_by_field() {
    // D-79: an edit carries the values it was based on and when it was made.
    let t = setup().await;
    let admin = t.admin().await;
    let item = |id: &str, done: bool| json!({"id": id, "text": id, "done": done});
    let old = "2020-01-01T00:00:00Z";
    let (_, task, _) = t
        .req("POST", "/api/v1/tasks", Some(&admin), Some(json!({"title": "Laundry", "notes": "", "checklist": [item("a", false), item("b", false)]})))
        .await;
    let path = format!("/api/v1/tasks/{}", task["id"].as_str().unwrap());
    // Online: renamed, and step a ticked.
    let (_, v, _) = t
        .req("PATCH", &path, Some(&admin), Some(json!({"title": "Laundry (online)", "checklist": [item("a", true), item("b", false)]})))
        .await;
    assert!(v.get("conflicts").is_none(), "{v}");

    // An older offline edit: rename, notes, tick b, add c.
    let base =
        json!({"title": "Laundry", "notes": "", "checklist": [item("a", false), item("b", false)]});
    let (s, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({
                "title": "Laundry (offline)", "notes": "40°",
                "checklist": [item("a", false), item("b", true), item("c", false)],
                "base": base, "edited_at": old,
            })),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["title"], "Laundry (online)", "the newer change stays");
    assert_eq!(v["notes"], "40°", "a field only one side changed applies");
    let ticks: Vec<(&str, bool)> = v["checklist"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["id"].as_str().unwrap(), i["done"].as_bool().unwrap()))
        .collect();
    assert_eq!(ticks, vec![("a", true), ("b", true), ("c", false)]);
    assert_eq!(v["status"], "open");
    assert_eq!(
        v["conflicts"],
        json!([{"field": "title", "item": null, "kept": "server", "server": "Laundry (online)", "client": "Laundry (offline)"}])
    );

    // A newer offline edit wins, and says what it overwrote.
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"title": "Laundry (newest)", "base": {"title": "Laundry"}})),
        )
        .await;
    assert_eq!(v["title"], "Laundry (newest)");
    assert_eq!(v["conflicts"][0]["kept"], "client");
    assert_eq!(v["conflicts"][0]["server"], "Laundry (online)");
    // Bad merge info is refused.
    for bad in [
        json!({"title": "x", "base": 3}),
        json!({"title": "x", "base": {}, "edited_at": "soon"}),
    ] {
        let (s, _, _) = t.req("PATCH", &path, Some(&admin), Some(bad)).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }
    // Oversized checklists are refused before the (pairwise) checklist merge runs.
    let many: Vec<Value> = (0..51).map(|i| item(&format!("x{i}"), false)).collect();
    for body in [
        json!({"checklist": many.clone(), "base": {"checklist": []}}),
        json!({"checklist": [], "base": {"checklist": many}}),
    ] {
        let (s, _, _) = t.req("PATCH", &path, Some(&admin), Some(body)).await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }
    // A deletion beats an edit.
    t.req("DELETE", &path, Some(&admin), None).await;
    let (s, _, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"title": "Too late", "base": {"title": "Laundry"}, "edited_at": old})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Projects, routines, day entries and metric entries take the same merge.
    let (_, p, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&admin),
            Some(json!({"name": "House"})),
        )
        .await;
    let ppath = format!("/api/v1/projects/{}", p["id"].as_str().unwrap());
    t.req("PATCH", &ppath, Some(&admin), Some(json!({"name": "Home"})))
        .await;
    let (_, v, _) = t
        .req("PATCH", &ppath, Some(&admin), Some(json!({"name": "Flat", "description": "Rent", "base": {"name": "House", "description": ""}, "edited_at": old})))
        .await;
    assert_eq!(
        (v["name"].as_str(), v["description"].as_str()),
        (Some("Home"), Some("Rent")),
        "{v}"
    );
    assert_eq!(v["conflicts"][0]["field"], "name");

    let (_, r, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&admin),
            Some(json!({"title": "Vitamins", "mode": "repeat", "rrule": "FREQ=DAILY"})),
        )
        .await;
    let rpath = format!("/api/v1/series/{}", r["id"].as_str().unwrap());
    t.req(
        "PATCH",
        &rpath,
        Some(&admin),
        Some(json!({"title": "Vitamin D"})),
    )
    .await;
    let (_, v, _) = t
        .req(
            "PATCH",
            &rpath,
            Some(&admin),
            Some(json!({"title": "Vitamin C", "base": {"title": "Vitamins"}, "edited_at": old})),
        )
        .await;
    assert_eq!(v["title"], "Vitamin D", "{v}");

    let (_, task2, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Call plumber"})),
        )
        .await;
    let today = today_of(&t, &admin).await;
    let (_, e, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{}/entries", ymd(today)),
            Some(&admin),
            Some(json!({"task_id": task2["id"], "start_time": "09:00"})),
        )
        .await;
    let epath = format!("/api/v1/day-entries/{}", e["id"].as_str().unwrap());
    t.req(
        "PATCH",
        &epath,
        Some(&admin),
        Some(json!({"start_time": "10:00"})),
    )
    .await;
    let (_, v, _) = t
        .req("PATCH", &epath, Some(&admin), Some(json!({"start_time": "11:00", "duration_min": 45, "base": {"start_time": "09:00", "duration_min": null}, "edited_at": old})))
        .await;
    assert_eq!(
        (v["start_time"].as_str(), v["duration_min"].as_i64()),
        (Some("10:00"), Some(45)),
        "{v}"
    );

    let (_, m, _) = t
        .req(
            "POST",
            "/api/v1/metrics",
            Some(&admin),
            Some(json!({"name": "Steps", "kind": "number"})),
        )
        .await;
    let (_, me, _) = t
        .req(
            "POST",
            &format!("/api/v1/metrics/{}/entries", m["id"].as_str().unwrap()),
            Some(&admin),
            Some(json!({"value": 1000})),
        )
        .await;
    let mpath = format!("/api/v1/metric-entries/{}", me["id"].as_str().unwrap());
    t.req("PATCH", &mpath, Some(&admin), Some(json!({"value": 2000})))
        .await;
    let (_, v, _) = t
        .req(
            "PATCH",
            &mpath,
            Some(&admin),
            Some(json!({"value": 1500, "base": {"value": 1000}, "edited_at": old})),
        )
        .await;
    assert_eq!(v["value"], 2000.0, "{v}");
}

#[tokio::test]
async fn offline_edits_of_day_records() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = ymd(today_of(&t, &admin).await);
    let old = "2020-01-01T00:00:00Z";
    // Reflection: fields merge one by one; a record that didn't exist takes the edit.
    let rec = format!("/api/v1/days/{today}/record");
    let (_, v, _) = t
        .req(
            "PUT",
            &rec,
            Some(&admin),
            Some(json!({"journal": "offline", "base": {"journal": ""}, "edited_at": old})),
        )
        .await;
    assert_eq!(v["journal"], "offline");
    t.req(
        "PUT",
        &rec,
        Some(&admin),
        Some(json!({"journal": "online"})),
    )
    .await;
    let (_, v, _) = t
        .req("PUT", &rec, Some(&admin), Some(json!({"journal": "offline 2", "went_well": "sun", "base": {"journal": "offline", "went_well": ""}, "edited_at": old})))
        .await;
    assert_eq!(
        (v["journal"].as_str(), v["went_well"].as_str()),
        (Some("online"), Some("sun")),
        "{v}"
    );

    // Health: the kind goes with whichever status was kept, so the pair stays valid.
    let health = format!("/api/v1/days/{today}/health");
    t.req("PUT", &health, Some(&admin), Some(json!({"status": "ok"})))
        .await;
    t.req(
        "PUT",
        &health,
        Some(&admin),
        Some(json!({"status": "sick", "kind": "cold"})),
    )
    .await;
    let (s, v, _) = t
        .req("PUT", &health, Some(&admin), Some(json!({"status": "injured", "kind": "back", "note": "lifting", "base": {"status": "ok", "kind": null, "note": ""}, "edited_at": old})))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        (v["status"].as_str(), v["kind"].as_str(), v["note"].as_str()),
        (Some("sick"), Some("cold"), Some("lifting"))
    );
    let (_, v, _) = t
        .req("PUT", &health, Some(&admin), Some(json!({"status": "injured", "kind": "back", "base": {"status": "ok", "kind": null}})))
        .await;
    assert_eq!(
        (v["status"].as_str(), v["kind"].as_str()),
        (Some("injured"), Some("back"))
    );
    // A cleared check-in stays cleared.
    t.req("DELETE", &health, Some(&admin), None).await;
    let (s, _, _) = t
        .req(
            "PUT",
            &health,
            Some(&admin),
            Some(json!({"status": "great", "base": {"status": "injured"}, "edited_at": old})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn replayed_creates_return_the_record() {
    // An outbox may send a create twice; shared records too (D-79).
    let t = setup().await;
    let admin = t.admin().await;
    let (_, g, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&admin),
            Some(json!({"name": "Family"})),
        )
        .await;
    let body = json!({"id": "01JC00000000000000000000AA", "title": "Shared chore", "owner_group_id": g["id"]});
    let (s1, a, _) = t
        .req("POST", "/api/v1/tasks", Some(&admin), Some(body.clone()))
        .await;
    let (s2, b, _) = t
        .req("POST", "/api/v1/tasks", Some(&admin), Some(body))
        .await;
    assert_eq!((s1, s2), (StatusCode::OK, StatusCode::OK), "{a} {b}");
    assert_eq!(a["id"], b["id"]);
    let body =
        json!({"id": "01JC00000000000000000000AB", "name": "Garden", "owner_group_id": g["id"]});
    let (_, a, _) = t
        .req("POST", "/api/v1/projects", Some(&admin), Some(body.clone()))
        .await;
    let (s, b, _) = t
        .req("POST", "/api/v1/projects", Some(&admin), Some(body))
        .await;
    assert_eq!((s, &a["id"]), (StatusCode::OK, &b["id"]));
}

#[tokio::test]
async fn default_tasks_have_kinds() {
    // D-86: Laundry → linen, colours; each kind with its own steps (stored unticked).
    let t = setup().await;
    let admin = t.admin().await;
    let item = |text: &str, done: bool| json!({"id": text.split(' ').next().unwrap(), "text": text, "done": done});
    let (s, v, _) = t
        .req("POST", "/api/v1/task-templates", Some(&admin), Some(json!({
            "title": "Laundry", "checklist": [item("Wash", false), item("Fold", false)],
            "kinds": [
                {"id": "linen", "name": " Linen ", "checklist": [item("Wash at 60°", true), item("Iron", false)]},
                {"id": "colours", "name": "Colours"},
                {"id": "x", "name": " "},
            ],
        })))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        v["kinds"],
        json!([
            {"id": "linen", "name": "Linen", "checklist": [item("Wash at 60°", false), item("Iron", false)]},
            {"id": "colours", "name": "Colours", "checklist": []},
        ])
    );
    let path = format!("/api/v1/task-templates/{}", v["id"].as_str().unwrap());
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"kinds": [{"id": "whites", "name": "Whites"}]})),
        )
        .await;
    assert_eq!(v["kinds"][0]["name"], "Whites");
    let (s, _, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"kinds": [{"id": "a", "name": "A"}, {"id": "a", "name": "B"}]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, sync, _) = t
        .req("GET", "/api/v1/sync?since=0", Some(&admin), None)
        .await;
    assert_eq!(sync["task_templates"][0]["kinds"][0]["id"], "whites");
}

#[tokio::test]
async fn focus_options_are_kept_with_the_timer() {
    // D-82: chosen at start, changed while focusing, reset when stopped; synced to every device.
    let t = setup().await;
    let admin = t.admin().await;
    let focus = |body: Value| t.req("POST", "/api/v1/focus", Some(&admin), Some(body));
    let (_, v, _) = focus(json!({"action": "start"})).await;
    assert_eq!(
        (v["timer"]["mute"].as_bool(), v["timer"]["screens"].as_str()),
        (Some(false), Some("off")),
        "off by default"
    );
    let (_, v, _) =
        focus(json!({"action": "start", "mute": true, "screens": "fullscreen_breaks"})).await;
    assert_eq!(
        (v["timer"]["mute"].as_bool(), v["timer"]["screens"].as_str()),
        (Some(true), Some("fullscreen_breaks"))
    );
    let (_, v, _) = focus(json!({"action": "options", "screens": "overlay"})).await;
    assert_eq!(
        (v["timer"]["mute"].as_bool(), v["timer"]["screens"].as_str()),
        (Some(true), Some("overlay")),
        "mute kept"
    );
    let (_, sync, _) = t
        .req("GET", "/api/v1/sync?since=0", Some(&admin), None)
        .await;
    assert_eq!(sync["focus_timer"]["screens"], "overlay");
    let (s, _, _) = focus(json!({"action": "options", "screens": "huge"})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, v, _) = focus(json!({"action": "stop"})).await;
    assert_eq!(
        (v["timer"]["mute"].as_bool(), v["timer"]["screens"].as_str()),
        (Some(false), Some("off"))
    );
    // Nothing to change while idle.
    let (_, v, _) = focus(json!({"action": "options", "mute": true})).await;
    assert_eq!(v["timer"]["mute"], false);
}

#[tokio::test]
async fn step_log_only_shows_tasks_still_visible() {
    // Security review: after leaving a group, its tasks' steps leave your day log too.
    let t = setup().await;
    let admin = t.admin().await;
    let ben = t.user(&admin, "ben").await;
    let (_, me_ben, _) = t.req("GET", "/api/v1/me", Some(&ben), None).await;
    let ben_id = me_ben["id"].as_str().unwrap().to_string();
    let (_, g, _) = t
        .req(
            "POST",
            "/api/v1/groups",
            Some(&admin),
            Some(json!({"name": "Home"})),
        )
        .await;
    let gid = g["id"].as_str().unwrap().to_string();
    t.req(
        "POST",
        &format!("/api/v1/groups/{gid}/members"),
        Some(&admin),
        Some(json!({"user_id": ben_id})),
    )
    .await;
    let (_, task, _) = t
        .req("POST", "/api/v1/tasks", Some(&admin), Some(json!({"title": "Laundry", "owner_group_id": gid, "checklist": [{"id": "w", "text": "Wash", "done": false}, {"id": "f", "text": "Fold", "done": false}]})))
        .await;
    let path = format!("/api/v1/tasks/{}", task["id"].as_str().unwrap());
    let (s, _, _) = t
        .req("PATCH", &path, Some(&ben), Some(json!({"checklist": [{"id": "w", "text": "Wash", "done": true}, {"id": "f", "text": "Fold", "done": false}]})))
        .await;
    assert_eq!(s, StatusCode::OK);
    let today = ymd(today_of(&t, &ben).await);
    let steps = |log: Value| {
        log.as_array()
            .unwrap()
            .iter()
            .filter(|i| i["kind"] == "step")
            .count()
    };
    let (_, log, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{today}/log"),
            Some(&ben),
            None,
        )
        .await;
    assert_eq!(steps(log), 1);
    t.req(
        "DELETE",
        &format!("/api/v1/groups/{gid}/members/{ben_id}"),
        Some(&admin),
        None,
    )
    .await;
    let (_, log, _) = t
        .req(
            "GET",
            &format!("/api/v1/days/{today}/log"),
            Some(&ben),
            None,
        )
        .await;
    assert_eq!(steps(log), 0);
}

#[tokio::test]
async fn morning_digest() {
    // 10.6: off by default; a time turns it on; the preview shows the day ahead; the job
    // sends it once a day within two hours of the time.
    let t = setup().await;
    let admin = t.admin().await;
    let (_, me, _) = t.req("GET", "/api/v1/me", Some(&admin), None).await;
    assert!(me["digest_time"].is_null(), "off by default");
    let (s, _, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&admin),
            Some(json!({"digest_time": "7:30am"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let today = today_of(&t, &admin).await;
    let d = ymd(today);
    let mk = |body: Value| t.req("POST", "/api/v1/tasks", Some(&admin), Some(body));
    let (_, a, _) = mk(json!({"title": "Laundry"})).await;
    let (_, b, _) = mk(json!({"title": "Dentist"})).await;
    mk(json!({"title": "Pay bill", "due_date": ymd(today - chrono::Duration::days(2))})).await;
    let (_, w, _) = mk(json!({"title": "Parcel"})).await;
    t.req(
        "POST",
        &format!("/api/v1/days/{d}/entries"),
        Some(&admin),
        Some(json!({"task_id": a["id"]})),
    )
    .await;
    t.req(
        "POST",
        &format!("/api/v1/days/{d}/entries"),
        Some(&admin),
        Some(json!({"task_id": b["id"], "start_time": "09:30"})),
    )
    .await;
    let soon = (chrono::Utc::now() + chrono::Duration::hours(1))
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", w["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"waiting": true, "check_back_at": soon})),
    )
    .await;

    let (s, p, _) = t.req("GET", "/api/v1/me/digest", Some(&admin), None).await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert_eq!(p["title"], "Good morning: 3 things today");
    let body = p["body"].as_str().unwrap();
    for part in [
        "At set times: 09:30 Dentist",
        "Planned: Laundry",
        "Due: Pay bill (overdue)",
    ] {
        assert!(body.contains(part), "{body}");
    }

    // The job: a time that has just passed sends once; one hours ago doesn't.
    let last = || async {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT last_digest_date FROM users WHERE username = 'admin'",
        )
        .fetch_one(&t.state.db.read)
        .await
        .unwrap()
    };
    let hhmm = |offset_min: i64| {
        (chrono::Utc::now() - chrono::Duration::minutes(offset_min))
            .format("%H:%M")
            .to_string()
    };
    t.req(
        "PATCH",
        "/api/v1/me",
        Some(&admin),
        Some(json!({"digest_time": hhmm(300)})),
    )
    .await;
    streamline::digest::run_all(&t.state).await.unwrap();
    assert_eq!(last().await, None, "five hours late: skipped");
    let (_, me, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&admin),
            Some(json!({"digest_time": hhmm(5)})),
        )
        .await;
    assert!(me["digest_time"].is_string());
    streamline::digest::run_all(&t.state).await.unwrap();
    let first = last().await;
    assert!(first.is_some(), "sent");
    streamline::digest::run_all(&t.state).await.unwrap();
    assert_eq!(last().await, first, "once a day");
    let (_, me, _) = t
        .req(
            "PATCH",
            "/api/v1/me",
            Some(&admin),
            Some(json!({"digest_time": null})),
        )
        .await;
    assert!(me["digest_time"].is_null());
}

#[tokio::test]
async fn printed_sheet_and_reconcile_link() {
    // 7.3, D-14: print a day; the QR link completes only that sheet's open items, without
    // signing in, for 48 hours; completions are marked as coming from paper.
    let t = setup().await;
    let admin = t.admin().await;
    let d = ymd(today_of(&t, &admin).await);
    let mk = |title: &str| {
        t.req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": title, "day": d})),
        )
    };
    let (_, a, _) = mk("Laundry").await;
    let (_, b, _) = mk("Dishes").await;
    let (_, other, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Not printed"})),
        )
        .await;

    let (s, sheet, _) = t
        .req(
            "POST",
            "/api/v1/print/sheets",
            Some(&admin),
            Some(json!({"date": d})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{sheet}");
    assert_eq!(sheet["items"].as_array().unwrap().len(), 2);
    let url = sheet["url"].as_str().unwrap();
    assert!(url.starts_with("http://localhost:3000/r/"), "{url}");
    assert!(sheet["qr_svg"].as_str().unwrap().starts_with("<?xml"));
    let token = url.rsplit('/').next().unwrap();

    // No sign-in needed to read it.
    let (s, r, _) = t
        .req("GET", &format!("/api/v1/reconcile/{token}"), None, None)
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let titles: Vec<&str> = r["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, vec!["Laundry", "Dishes"]);
    let code_a = r["items"][0]["code"].as_str().unwrap().to_string();

    // Completing: only codes on the sheet count.
    let (s, r, _) = t
        .req(
            "POST",
            &format!("/api/v1/reconcile/{token}"),
            None,
            Some(json!({"codes": [code_a, "NOPE"]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert_eq!(
        (
            r["items"][0]["done"].as_bool(),
            r["items"][1]["done"].as_bool()
        ),
        (Some(true), Some(false))
    );
    let status = |id: &Value| {
        let id = id["id"].as_str().unwrap().to_string();
        let t = &t;
        let admin = admin.clone();
        async move {
            t.req("GET", &format!("/api/v1/tasks/{id}"), Some(&admin), None)
                .await
                .1["status"]
                .clone()
        }
    };
    assert_eq!(status(&a).await, "done");
    assert_eq!(status(&b).await, "open");
    assert_eq!(status(&other).await, "open");
    let source: Option<String> =
        sqlx::query_scalar("SELECT data FROM task_events WHERE task_id = ? AND kind = 'completed'")
            .bind(a["id"].as_str().unwrap())
            .fetch_one(&t.state.db.read)
            .await
            .unwrap();
    assert_eq!(source.as_deref(), Some(r#"{"source":"print"}"#));

    // Wrong or expired links don't work.
    let (s, _, _) = t
        .req("GET", "/api/v1/reconcile/not-a-token", None, None)
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    sqlx::query("UPDATE print_sheets SET expires_at = '2000-01-01T00:00:00.000Z'")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/reconcile/{token}"),
            None,
            Some(json!({"codes": []})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn calendar_write_back() {
    // 7.7, D-98: timed tasks go to the chosen calendar as busy events, follow changes, are
    // taken back when unscheduled or when write-back is turned off, and aren't read back in.
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let (url, dav) = mock_dav().await;
    let (s, v, _) = t
        .req(
            "PUT",
            "/api/v1/calendar/account",
            Some(&anna),
            Some(json!({"url": url, "username": "anna", "password": "secret"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, sync, _) = t
        .req("GET", "/api/v1/sync?since=0", Some(&anna), None)
        .await;
    let cal = sync["calendars"][0]["id"].as_str().unwrap().to_string();

    let d = ymd(today_of(&t, &anna).await);
    let (_, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&anna),
            Some(json!({"title": "Call plumber", "estimate_min": 45})),
        )
        .await;
    let (_, entry, _) = t
        .req(
            "POST",
            &format!("/api/v1/days/{d}/entries"),
            Some(&anna),
            Some(json!({"task_id": task["id"], "start_time": "10:00"})),
        )
        .await;
    let entry_path = format!("/api/v1/day-entries/{}", entry["id"].as_str().unwrap());
    let written = || {
        let d = dav.lock().unwrap();
        d.objects
            .iter()
            .filter(|(h, _)| h.contains("streamline-"))
            .map(|(_, (_, ics))| ics.clone())
            .collect::<Vec<_>>()
    };

    // Off by default: nothing written.
    streamline::writeback::run_all(&t.state).await.unwrap();
    assert!(written().is_empty());
    let (s, _, _) = t
        .req(
            "PATCH",
            "/api/v1/calendar/account",
            Some(&anna),
            Some(json!({"write_calendar_id": "nope"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, v, _) = t
        .req(
            "PATCH",
            "/api/v1/calendar/account",
            Some(&anna),
            Some(json!({"write_calendar_id": cal})),
        )
        .await;
    assert_eq!(v["write_calendar_id"], cal.as_str());
    streamline::writeback::run_all(&t.state).await.unwrap();
    let w = written();
    assert_eq!(w.len(), 1);
    assert!(
        w[0].contains("SUMMARY:Call plumber\r\n") && w[0].contains("UID:streamline-entry-"),
        "{}",
        w[0]
    );

    // Not read back in as a calendar event.
    t.req("POST", "/api/v1/calendar/sync", Some(&anna), None)
        .await;
    let (_, sync, _) = t
        .req("GET", "/api/v1/sync?since=0", Some(&anna), None)
        .await;
    assert!(
        !sync["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["title"] == "Call plumber"),
        "{}",
        sync["events"]
    );

    // Nothing changed: nothing sent again.
    let before = dav.lock().unwrap().requests.len();
    streamline::writeback::run_all(&t.state).await.unwrap();
    assert_eq!(dav.lock().unwrap().requests.len(), before);

    // Moved: rewritten; titles off: "Busy".
    t.req(
        "PATCH",
        &entry_path,
        Some(&anna),
        Some(json!({"start_time": "15:30"})),
    )
    .await;
    t.req(
        "PATCH",
        "/api/v1/calendar/account",
        Some(&anna),
        Some(json!({"write_titles": false})),
    )
    .await;
    streamline::writeback::run_all(&t.state).await.unwrap();
    let w = written();
    assert_eq!(w.len(), 1);
    assert!(w[0].contains("SUMMARY:Busy\r\n"), "{}", w[0]);
    assert!(!w[0].contains("T100000"), "moved away from 10:00: {}", w[0]);

    // Unscheduled: taken back.
    t.req(
        "PATCH",
        &entry_path,
        Some(&anna),
        Some(json!({"start_time": null})),
    )
    .await;
    streamline::writeback::run_all(&t.state).await.unwrap();
    assert!(written().is_empty());

    // Scheduled again, then write-back off: taken back too.
    t.req(
        "PATCH",
        &entry_path,
        Some(&anna),
        Some(json!({"start_time": "11:00"})),
    )
    .await;
    streamline::writeback::run_all(&t.state).await.unwrap();
    assert_eq!(written().len(), 1);
    t.req(
        "PATCH",
        "/api/v1/calendar/account",
        Some(&anna),
        Some(json!({"write_calendar_id": null})),
    )
    .await;
    streamline::writeback::run_all(&t.state).await.unwrap();
    assert!(written().is_empty());
}

// ----- Tasks from GitHub, GitLab and Gitea (7.6): a mock forge with recorded answers -----

/// What the mock forge currently shows. Answers follow the shapes the real APIs send
/// (trimmed to the fields that matter plus a few neighbours).
#[derive(Default)]
struct ForgeMock {
    /// GitHub: (repo, number, title, is_pr, reasons as `q` qualifiers it matches).
    github: Vec<(&'static str, u64, &'static str, bool, Vec<&'static str>)>,
    incomplete: bool,
    requests: Vec<String>,
}

type ForgeState = std::sync::Arc<std::sync::Mutex<ForgeMock>>;

async fn forge_handler(
    axum::extract::State(f): axum::extract::State<ForgeState>,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let mut f = f.lock().unwrap();
    let path = uri.path().to_string();
    let query: std::collections::HashMap<String, String> =
        reqwest::Url::parse(&format!("http://mock{uri}"))
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
    f.requests.push(uri.to_string());
    let auth = |h: &str| {
        headers
            .get(h)
            .and_then(|v| v.to_str().ok())
            .map(String::from)
    };
    let json = |v: Value| Json(v).into_response();
    use axum::Json;
    match path.as_str() {
        // ---- GitHub Enterprise layout (/api/v3) ----
        p if p.starts_with("/api/v3/") => {
            if auth("authorization").as_deref() != Some("Bearer ghp_test") {
                return (StatusCode::UNAUTHORIZED, Json(json!({"message": "Bad credentials", "documentation_url": "https://docs.github.com/rest", "status": "401"}))).into_response();
            }
            match p {
                "/api/v3/user" => {
                    json(json!({"login": "anna", "id": 1, "type": "User", "site_admin": false}))
                }
                "/api/v3/search/issues" => {
                    let q = query.get("q").cloned().unwrap_or_default();
                    let is_issue = q.contains("is:issue");
                    let is_pr = q.contains("is:pr");
                    let reason = ["assignee:", "user-review-requested:", "mentions:"]
                        .into_iter()
                        .find(|r| q.contains(r))
                        .unwrap();
                    let items: Vec<Value> = f
                        .github
                        .iter()
                        .filter(|(_, _, _, pr, reasons)| {
                            (!is_issue || !pr) && (!is_pr || *pr) && reasons.contains(&reason)
                        })
                        .map(|(repo, n, title, pr, _)| {
                            let mut v = json!({
                                "url": format!("https://ghe.test/api/v3/repos/{repo}/issues/{n}"),
                                "repository_url": format!("https://ghe.test/api/v3/repos/{repo}"),
                                "html_url": format!("https://ghe.test/{repo}/{}/{n}", if *pr { "pull" } else { "issues" }),
                                "number": n, "title": title, "state": "open", "locked": false,
                                "user": {"login": "someone"}, "labels": [], "comments": 0,
                                "created_at": "2026-10-01T10:00:00Z", "updated_at": "2026-10-10T10:00:00Z",
                            });
                            if *pr {
                                v["pull_request"] = json!({"url": format!("https://ghe.test/api/v3/repos/{repo}/pulls/{n}"), "merged_at": null});
                            }
                            v
                        })
                        .collect();
                    json(
                        json!({"total_count": items.len(), "incomplete_results": f.incomplete, "items": items}),
                    )
                }
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        }
        // ---- GitLab (/api/v4) ----
        p if p.starts_with("/api/v4/") => {
            if auth("private-token").as_deref() != Some("glpat-test") {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({"message": "401 Unauthorized"})),
                )
                    .into_response();
            }
            let issue = |iid: u64, full: &str, title: &str, mr: bool| {
                let (proj, _) = full.rsplit_once(['#', '!']).unwrap();
                json!({
                    "id": 1000 + iid, "iid": iid, "project_id": 42, "title": title, "state": "opened",
                    "web_url": format!("https://gitlab.test/{proj}/-/{}/{iid}", if mr { "merge_requests" } else { "issues" }),
                    "references": {"short": full.trim_start_matches(proj), "relative": full.trim_start_matches(proj), "full": full},
                    "author": {"username": "someone"}, "labels": [],
                })
            };
            match (
                p,
                query.get("scope").map(String::as_str),
                query.get("action").map(String::as_str),
            ) {
                ("/api/v4/user", _, _) => {
                    json(json!({"id": 7, "username": "anna", "name": "Anna", "state": "active"}))
                }
                ("/api/v4/issues", Some("assigned_to_me"), _) => {
                    json(json!([issue(4, "grp/sub/app#4", "Crash on start", false)]))
                }
                ("/api/v4/merge_requests", Some("assigned_to_me"), _) => json(json!([])),
                ("/api/v4/merge_requests", Some("all"), _)
                    if query.get("reviewer_username").map(String::as_str) == Some("anna") =>
                {
                    json(json!([issue(2, "grp/sub/app!2", "Faster build", true)]))
                }
                ("/api/v4/todos", _, Some("mentioned")) => json(json!([
                    {"id": 1, "action_name": "mentioned", "target_type": "Issue", "state": "pending",
                     "project": {"path_with_namespace": "grp/other"}, "target": issue(9, "grp/other#9", "Question for Anna", false)},
                    {"id": 2, "action_name": "mentioned", "target_type": "Issue", "state": "pending",
                     "project": {"path_with_namespace": "grp/other"}, "target": {"state": "closed", "iid": 8, "title": "Old", "references": {"full": "grp/other#8"}}},
                    {"id": 3, "action_name": "mentioned", "target_type": "Commit", "state": "pending", "target": {"id": "abc"}},
                ])),
                ("/api/v4/todos", _, Some("directly_addressed")) => json(json!([])),
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        }
        // ---- Gitea / Forgejo (/api/v1) ----
        p if p.starts_with("/api/v1/") => {
            if auth("authorization").as_deref() != Some("token gitea-test") {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({"message": "token is required"})),
                )
                    .into_response();
            }
            match p {
                "/api/v1/user" => json(json!({"id": 3, "login": "anna", "full_name": "Anna"})),
                "/api/v1/repos/issues/search" => {
                    let assigned_issues = query.get("type").map(String::as_str) == Some("issues")
                        && query.get("assigned").map(String::as_str) == Some("true");
                    json(if assigned_issues {
                        json!([{"id": 55, "number": 5, "title": "Write notes", "state": "open",
                                "html_url": "https://codeberg.test/anna/notes/issues/5", "pull_request": null,
                                "repository": {"id": 9, "name": "notes", "owner": "anna", "full_name": "anna/notes"}}])
                    } else {
                        json!([])
                    })
                }
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn mock_forge() -> (String, ForgeState) {
    let f = ForgeState::default();
    let app = Router::new().fallback(forge_handler).with_state(f.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), f)
}

async fn forge_tasks(t: &T, auth: &str) -> Vec<Value> {
    let (_, v, _) = t.req("GET", "/api/v1/tasks", Some(auth), None).await;
    v.as_array()
        .unwrap()
        .iter()
        .filter(|t| t["ext_source"] == "forge")
        .cloned()
        .collect()
}

fn by_url<'a>(tasks: &'a [Value], url_end: &str) -> &'a Value {
    tasks
        .iter()
        .find(|t| t["ext_url"].as_str().unwrap().ends_with(url_end))
        .unwrap_or_else(|| panic!("no task for {url_end}"))
}

#[tokio::test]
async fn github_items_become_tasks_and_complete_upstream() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let bob = t.user(&admin, "bob").await;
    let (url, f) = mock_forge().await;
    {
        let mut m = f.lock().unwrap();
        m.github = vec![
            (
                "acme/web",
                1,
                "Fix the header",
                false,
                vec!["assignee:", "mentions:"],
            ),
            (
                "acme/api",
                7,
                "Add rate limits",
                true,
                vec!["user-review-requested:"],
            ),
            (
                "me/dotfiles",
                3,
                "Did you see this?",
                false,
                vec!["mentions:"],
            ),
        ];
    }
    let (_, project, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "Work"})),
        )
        .await;
    let work = project["id"].as_str().unwrap();

    // A wrong token is reported, not saved.
    let (s, v, _) = t
        .req(
            "POST",
            "/api/v1/forges/test",
            Some(&anna),
            Some(json!({"kind": "github", "url": url, "token": "nope"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["ok"], false);
    assert!(v["error"].as_str().unwrap().contains("refused"), "{v}");
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/forges",
            Some(&anna),
            Some(json!({"kind": "github", "url": url, "token": "nope"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, v, _) = t
        .req(
            "POST",
            "/api/v1/forges/test",
            Some(&anna),
            Some(json!({"kind": "github", "url": url, "token": "ghp_test"})),
        )
        .await;
    assert_eq!(v["login"], "anna");

    // Connect: everything that's anna's arrives in the inbox, once per item.
    let (s, acc, _) = t
        .req(
            "POST",
            "/api/v1/forges",
            Some(&anna),
            Some(json!({"kind": "github", "url": format!("{url}/"), "token": "ghp_test"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{acc}");
    assert_eq!(acc["status"], "ok", "{acc}");
    assert_eq!(acc["login"], "anna");
    assert_eq!(acc["url"], url.as_str());
    assert!(acc.get("token").is_none() && acc.get("secret").is_none());
    let id = acc["id"].as_str().unwrap().to_string();
    let tasks = forge_tasks(&t, &anna).await;
    assert_eq!(tasks.len(), 3);
    let header = by_url(&tasks, "/acme/web/issues/1");
    assert_eq!(header["title"], "Fix the header");
    assert_eq!(header["project_id"], Value::Null);
    assert!(
        header["notes"]
            .as_str()
            .unwrap()
            .contains("acme/web#1 on GitHub: assigned issue, you were mentioned")
    );
    assert_eq!(
        by_url(&tasks, "/acme/api/pull/7")["title"],
        "Review: Add rate limits"
    );
    // Only anna's: other people see nothing of it.
    assert!(forge_tasks(&t, &bob).await.is_empty());
    let (s, _, _) = t
        .req(
            "POST",
            &format!("/api/v1/forges/{id}/sync"),
            Some(&bob),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Polling again changes nothing.
    t.req(
        "POST",
        &format!("/api/v1/forges/{id}/sync"),
        Some(&anna),
        None,
    )
    .await;
    assert_eq!(forge_tasks(&t, &anna).await.len(), 3);

    // Repository rules: new acme items go to the project.
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/forges/{id}"),
            Some(&anna),
            Some(json!({"rules": [{"repo": "acme/*", "project_id": work}]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, _, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/forges/{id}"),
            Some(&anna),
            Some(json!({"rules": [{"repo": "x/*", "project_id": "nope"}]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    f.lock()
        .unwrap()
        .github
        .push(("acme/web", 2, "Footer too", false, vec!["assignee:"]));
    t.req(
        "POST",
        &format!("/api/v1/forges/{id}/sync"),
        Some(&anna),
        None,
    )
    .await;
    let tasks = forge_tasks(&t, &anna).await;
    assert_eq!(by_url(&tasks, "/acme/web/issues/2")["project_id"], work);

    // Closed upstream (gone from every list): the task is done. A cut-off answer
    // completes nothing.
    f.lock().unwrap().github.retain(|i| i.1 != 1);
    f.lock().unwrap().incomplete = true;
    t.req(
        "POST",
        &format!("/api/v1/forges/{id}/sync"),
        Some(&anna),
        None,
    )
    .await;
    assert_eq!(
        by_url(&forge_tasks(&t, &anna).await, "/acme/web/issues/1")["status"],
        "open"
    );
    f.lock().unwrap().incomplete = false;
    t.req(
        "POST",
        &format!("/api/v1/forges/{id}/sync"),
        Some(&anna),
        None,
    )
    .await;
    let tasks = forge_tasks(&t, &anna).await;
    assert_eq!(by_url(&tasks, "/acme/web/issues/1")["status"], "done");
    assert_eq!(by_url(&tasks, "/acme/api/pull/7")["status"], "open");

    // Mentions switched off: the mention-only task isn't "done", it just stays.
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/forges/{id}"),
            Some(&anna),
            Some(json!({"mentions": false})),
        )
        .await;
    assert_eq!(v["mentions"], false);
    t.req(
        "POST",
        &format!("/api/v1/forges/{id}/sync"),
        Some(&anna),
        None,
    )
    .await;
    assert!(
        !f.lock()
            .unwrap()
            .requests
            .last()
            .unwrap()
            .contains("mentions")
    );
    assert_eq!(
        by_url(&forge_tasks(&t, &anna).await, "/me/dotfiles/issues/3")["status"],
        "open"
    );

    // A deleted task isn't brought back.
    let review = by_url(&forge_tasks(&t, &anna).await, "/acme/api/pull/7")["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/tasks/{review}"),
            Some(&anna),
            None,
        )
        .await;
    assert!(s.is_success());
    t.req(
        "POST",
        &format!("/api/v1/forges/{id}/sync"),
        Some(&anna),
        None,
    )
    .await;
    assert!(
        forge_tasks(&t, &anna)
            .await
            .iter()
            .all(|t| !t["ext_url"].as_str().unwrap().ends_with("/pull/7"))
    );

    // A token that stops working shows as an error; tasks stay as they were.
    sqlx::query("UPDATE forge_accounts SET secret = ? WHERE id = ?")
        .bind(t.state.secrets.encrypt("revoked"))
        .bind(&id)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (_, v, _) = t
        .req(
            "POST",
            &format!("/api/v1/forges/{id}/sync"),
            Some(&anna),
            None,
        )
        .await;
    assert_eq!(v["status"], "error");
    assert!(v["last_error"].as_str().unwrap().contains("refused"));
    let open = forge_tasks(&t, &anna)
        .await
        .iter()
        .filter(|t| t["status"] == "open")
        .count();
    assert_eq!(open, 2);

    // Removing the account removes its open tasks; finished ones stay as history.
    let (s, _, _) = t
        .req("DELETE", &format!("/api/v1/forges/{id}"), Some(&anna), None)
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v, _) = t.req("GET", "/api/v1/forges", Some(&anna), None).await;
    assert_eq!(v, json!([]));
    let left = forge_tasks(&t, &anna).await;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0]["status"], "done");
}

#[tokio::test]
async fn gitlab_and_gitea_items() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let (url, _f) = mock_forge().await;
    let (_, project, _) = t
        .req(
            "POST",
            "/api/v1/projects",
            Some(&anna),
            Some(json!({"name": "App"})),
        )
        .await;
    let app = project["id"].as_str().unwrap();

    let (s, acc, _) = t
        .req(
            "POST",
            "/api/v1/forges",
            Some(&anna),
            Some(json!({"kind": "gitlab", "url": url, "token": "glpat-test"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{acc}");
    assert_eq!(acc["status"], "ok", "{acc}");
    let id = acc["id"].as_str().unwrap();
    t.req(
        "PATCH",
        &format!("/api/v1/forges/{id}"),
        Some(&anna),
        Some(json!({"rules": [{"repo": "grp/*", "project_id": app}]})),
    )
    .await;
    // The rule only applies to what arrives later; the first items are in the inbox.
    let tasks = forge_tasks(&t, &anna).await;
    assert_eq!(tasks.len(), 3, "{tasks:?}");
    assert_eq!(
        by_url(&tasks, "/grp/sub/app/-/issues/4")["title"],
        "Crash on start"
    );
    assert_eq!(
        by_url(&tasks, "/grp/sub/app/-/merge_requests/2")["title"],
        "Review: Faster build"
    );
    let q = by_url(&tasks, "/grp/other/-/issues/9");
    assert!(
        q["notes"]
            .as_str()
            .unwrap()
            .starts_with("grp/other#9 on GitLab: you were mentioned")
    );

    // Connecting the same account twice is refused.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/forges",
            Some(&anna),
            Some(json!({"kind": "gitlab", "url": url, "token": "glpat-test"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, acc, _) = t
        .req(
            "POST",
            "/api/v1/forges",
            Some(&anna),
            Some(json!({"kind": "gitea", "url": url, "token": "gitea-test"})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{acc}");
    assert_eq!(acc["status"], "ok", "{acc}");
    let tasks = forge_tasks(&t, &anna).await;
    let notes = by_url(&tasks, "/anna/notes/issues/5");
    assert_eq!(notes["title"], "Write notes");
    assert!(notes["ext_id"].as_str().unwrap().ends_with(":anna/notes#5"));

    // Gitea needs an address; link-local ones are refused.
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/forges/test",
            Some(&anna),
            Some(json!({"kind": "gitea", "url": "", "token": "x"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/forges/test",
            Some(&anna),
            Some(json!({"kind": "gitea", "url": "http://169.254.169.254", "token": "x"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn ongoing_tasks_are_worked_on_not_carried() {
    let t = setup().await;
    let admin = t.admin().await;
    let (_, v, _) = t.req("GET", "/api/v1/today", Some(&admin), None).await;
    let today = v["date"].as_str().unwrap().to_string();
    let (s, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Keep reading Dune", "ongoing": true, "start_date": today, "day": today,
                "checklist": [{"id": "a", "text": "Part one", "done": false}]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{task}");
    assert_eq!(task["ongoing"], true);
    let id = task["id"].as_str().unwrap().to_string();
    let path = format!("/api/v1/tasks/{id}");

    // Worked on it today (twice is still once), then on another day; unmark one.
    for _ in 0..2 {
        let (s, v, _) = t
            .req(
                "PATCH",
                &path,
                Some(&admin),
                Some(json!({"worked": {"date": today, "worked": true}})),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"worked": {"date": "2026-01-02", "worked": true}})),
        )
        .await;
    assert_eq!(v["worked_days"], json!(["2026-01-02", today]));
    assert_eq!(v["status"], "open");
    assert!(v["started_at"].is_string());
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"worked": {"date": "2026-01-02", "worked": false}})),
        )
        .await;
    assert_eq!(v["worked_days"], json!([today]));
    let (s, _, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"worked": {"date": "tomorrow", "worked": true}})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // Ticking its last step doesn't finish it; finishing is by hand.
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"checklist": [{"id": "a", "text": "Part one", "done": true}]})),
        )
        .await;
    assert_eq!(v["status"], "open");

    // At day end it isn't carried over (no carry count); it shows every day anyway.
    sqlx::query("UPDATE day_entries SET date = date(?, '-2 day')")
        .bind(&today)
        .execute(&t.state.db.write)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET last_rollover_date = NULL")
        .execute(&t.state.db.write)
        .await
        .unwrap();
    let (_, day, _) = t
        .req("GET", &format!("/api/v1/days/{today}"), Some(&admin), None)
        .await;
    assert_eq!(day["entries"].as_array().unwrap().len(), 0);
    let (_, v, _) = t.req("GET", &path, Some(&admin), None).await;
    assert_eq!(v["carry_count"], 0);
    assert_eq!(v["status"], "open");

    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"status": "done"})),
        )
        .await;
    assert_eq!(v["status"], "done");
    // Turning it back into a normal task.
    let (_, v, _) = t
        .req(
            "PATCH",
            &path,
            Some(&admin),
            Some(json!({"ongoing": false, "start_date": null})),
        )
        .await;
    assert_eq!(v["ongoing"], false);
    assert!(v["start_date"].is_null());
}

#[tokio::test]
async fn habit_goals_are_answered_per_day_and_reviewed() {
    let t = setup().await;
    let admin = t.admin().await;
    let bob = t.user(&admin, "bob").await;
    let (_, v, _) = t.req("GET", "/api/v1/today", Some(&admin), None).await;
    let today = v["date"].as_str().unwrap().to_string();
    let day = |n: i64| {
        (chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap() - chrono::Duration::days(n))
            .format("%Y-%m-%d")
            .to_string()
    };
    let (s, g, _) = t
        .req(
            "POST",
            "/api/v1/goals",
            Some(&admin),
            Some(json!({"title": "Eat less junk", "kind": "habit", "start_date": day(10)})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert_eq!(g["kind"], "habit");
    let id = g["id"].as_str().unwrap().to_string();
    let (_, outcome, _) = t
        .req(
            "POST",
            "/api/v1/goals",
            Some(&admin),
            Some(json!({"title": "Run a 10k"})),
        )
        .await;
    assert_eq!(outcome["kind"], "outcome");
    assert!(outcome["start_date"].is_null());

    for (n, r) in [(3, "yes"), (2, "yes"), (1, "partly"), (0, "no")] {
        let (s, c, _) = t
            .req(
                "PUT",
                &format!("/api/v1/goals/{id}/checks/{}", day(n)),
                Some(&admin),
                Some(
                    json!({"result": r, "note": if r == "no" { "chips at the party" } else { "" }}),
                ),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{c}");
    }
    // Answering again changes the day's answer.
    let (_, c, _) = t
        .req(
            "PUT",
            &format!("/api/v1/goals/{id}/checks/{}", day(0)),
            Some(&admin),
            Some(json!({"result": "yes"})),
        )
        .await;
    assert_eq!(c["result"], "yes");
    let (s, _, _) = t
        .req(
            "PUT",
            &format!("/api/v1/goals/{id}/checks/{}", day(0)),
            Some(&admin),
            Some(json!({"result": "maybe"})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _, _) = t
        .req(
            "PUT",
            &format!(
                "/api/v1/goals/{}/checks/{}",
                outcome["id"].as_str().unwrap(),
                day(0)
            ),
            Some(&admin),
            Some(json!({"result": "yes"})),
        )
        .await;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "outcomes aren't answered per day"
    );
    let (s, _, _) = t
        .req(
            "PUT",
            &format!("/api/v1/goals/{id}/checks/{}", day(0)),
            Some(&bob),
            Some(json!({"result": "yes"})),
        )
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "someone else's habit");

    // Progress: share of good days (partly = half), the streak of yeses up to today.
    let (_, all, _) = t
        .req("GET", "/api/v1/goals/progress", Some(&admin), None)
        .await;
    let p = all
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["goal_id"] == id.as_str())
        .unwrap();
    assert_eq!(p["habit"]["yes"], 3);
    assert_eq!(p["habit"]["partly"], 1);
    assert_eq!(p["habit"]["streak"], 1);
    assert_eq!(p["habit"]["unanswered"], 7);
    assert!((p["progress"].as_f64().unwrap() - 3.5 / 4.0).abs() < 1e-9);

    // Clearing a day; the answers sync to the user's devices only.
    let (s, _, _) = t
        .req(
            "DELETE",
            &format!("/api/v1/goals/{id}/checks/{}", day(3)),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    assert_eq!(v["habit_checks"].as_array().unwrap().len(), 3);
    let (_, v, _) = t.req("GET", "/api/v1/sync", Some(&bob), None).await;
    assert_eq!(v["habit_checks"], json!([]));

    // The weekly review keeps a verdict per habit.
    let (s, _, _) = t
        .req("POST", "/api/v1/goals/review", Some(&admin), Some(json!({"notes": [{"goal_id": id, "note": "better than last week", "verdict": "partly"}]})))
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, reviews, _) = t
        .req(
            "GET",
            &format!("/api/v1/goals/{id}/reviews"),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(reviews[0]["verdict"], "partly");
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/goals/review",
            Some(&admin),
            Some(json!({"notes": [{"goal_id": id, "verdict": "great"}]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn chores_cant_be_skipped_and_stats_have_best_streak_and_chain() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let mk = |title: &'static str, tt: &'static str| {
        let (t, admin) = (&t, admin.clone());
        async move {
            let (_, s, _) = t
                .req("POST", "/api/v1/series", Some(&admin), Some(json!({"title": title, "mode": "repeat", "rrule": "FREQ=DAILY", "task_type_id": tt})))
                .await;
            s["id"].as_str().unwrap().to_string()
        }
    };
    let chore = mk("Walk the dog", "tt_carry_on").await;
    let routine = mk("Pushups", "tt_expires").await;
    let todays = |occ: Vec<Value>| {
        occ.into_iter()
            .find(|o| o["occurrence_date"] == ymd(today))
            .unwrap()
    };

    // A chore (carries on until done) can't be skipped or dropped (D-123).
    let walk = todays(occurrences(&t, &admin, &chore).await);
    let path = format!("/api/v1/tasks/{}", walk["id"].as_str().unwrap());
    for status in ["skipped", "wont_do"] {
        let (s, v, _) = t
            .req(
                "PATCH",
                &path,
                Some(&admin),
                Some(json!({"status": status})),
            )
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{status}: {v}");
        assert!(
            v["detail"].as_str().unwrap_or_default().contains("chore"),
            "{v}"
        );
    }
    // A routine can.
    let push = todays(occurrences(&t, &admin, &routine).await);
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/tasks/{}", push["id"].as_str().unwrap()),
            Some(&admin),
            Some(json!({"status": "skipped"})),
        )
        .await;
    assert_eq!((s, v["status"].as_str()), (StatusCode::OK, Some("skipped")));
    // Done, then the stats show the streak, the best one and today in the chain.
    t.req(
        "PATCH",
        &format!("/api/v1/tasks/{}", push["id"].as_str().unwrap()),
        Some(&admin),
        Some(json!({"status": "done"})),
    )
    .await;
    let (_, stats, _) = t
        .req("GET", "/api/v1/series/stats", Some(&admin), None)
        .await;
    let st = stats
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["series_id"] == routine.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        (st["streak"].as_u64(), st["best_streak"].as_u64()),
        (Some(1), Some(1))
    );
    let chain = st["chain"].as_array().unwrap();
    assert_eq!(chain.last().unwrap()["date"], ymd(today));
    assert_eq!(chain.last().unwrap()["outcome"], "done");
}

#[tokio::test]
async fn chores_are_default_tasks_with_a_routine() {
    let t = setup().await;
    let admin = t.admin().await;
    let anna = t.user(&admin, "anna").await;
    let ben = t.user(&admin, "ben").await;

    // Ben's routine: Anna can't link it to her chore.
    let (_, bens, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&ben),
            Some(json!({"title": "Mine", "mode": "repeat", "rrule": "FREQ=DAILY"})),
        )
        .await;
    let (s, _, _) = t
        .req(
            "POST",
            "/api/v1/task-templates",
            Some(&anna),
            Some(json!({"title": "Walk the dog", "chore": true, "series_id": bens["id"]})),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // A personal chore, then repeated by a routine of her own.
    let (s, chore, _) = t
        .req(
            "POST",
            "/api/v1/task-templates",
            Some(&anna),
            Some(json!({"title": "Walk the dog", "chore": true})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{chore}");
    assert_eq!(chore["chore"], true);
    assert!(chore["series_id"].is_null());
    let id = chore["id"].as_str().unwrap();
    let (_, routine, _) = t
        .req(
            "POST",
            "/api/v1/series",
            Some(&anna),
            Some(json!({"title": "Walk the dog", "mode": "repeat", "rrule": "FREQ=DAILY"})),
        )
        .await;
    let (s, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/task-templates/{id}"),
            Some(&anna),
            Some(json!({"series_id": routine["id"]})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["series_id"], routine["id"]);
    let (_, sync, _) = t.req("GET", "/api/v1/sync", Some(&anna), None).await;
    assert_eq!(sync["task_templates"][0]["chore"], true);
    assert_eq!(sync["task_templates"][0]["series_id"], routine["id"]);

    // Stops repeating, and stops being a chore; plain default tasks aren't chores.
    let (_, v, _) = t
        .req(
            "PATCH",
            &format!("/api/v1/task-templates/{id}"),
            Some(&anna),
            Some(json!({"series_id": null, "chore": false})),
        )
        .await;
    assert!(v["series_id"].is_null());
    assert_eq!(v["chore"], false);
    let (_, plain, _) = t
        .req(
            "POST",
            "/api/v1/task-templates",
            Some(&anna),
            Some(json!({"title": "Pack bag"})),
        )
        .await;
    assert_eq!(plain["chore"], false);
}

#[tokio::test]
async fn day_streaks_planned_ahead_and_all_done() {
    let t = setup().await;
    let admin = t.admin().await;
    let today = today_of(&t, &admin).await;
    let day = |n: i64| ymd(today - chrono::Duration::days(n));
    let streaks = || async {
        t.req("GET", "/api/v1/day-streaks", Some(&admin), None)
            .await
            .1
    };

    // Nothing yet: no history, no streaks.
    let v = streaks().await;
    assert_eq!(v["all_done"]["current"], 0);
    assert_eq!(v["planned_ahead"]["current"], 0);

    // Three days ago: one left undone. Two days ago: nothing planned. Yesterday: all done.
    let add = |title: &str, d: String, done: bool| {
        let (t, admin) = (&t, admin.clone());
        let title = title.to_string();
        async move {
            let (s, task, _) = t
                .req(
                    "POST",
                    "/api/v1/tasks",
                    Some(&admin),
                    Some(json!({"title": title, "day": d})),
                )
                .await;
            assert_eq!(s, StatusCode::OK, "{task}");
            if done {
                let id = task["id"].as_str().unwrap();
                t.req(
                    "PATCH",
                    &format!("/api/v1/tasks/{id}"),
                    Some(&admin),
                    Some(json!({"status": "done"})),
                )
                .await;
            }
        }
    };
    add("Left undone", day(3), false).await;
    add("Done 1", day(3), true).await;
    add("Done 2", day(1), true).await;
    add("Done 3", day(1), true).await;
    let v = streaks().await;
    let chain: Vec<&str> = v["all_done"]["chain"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["outcome"].as_str().unwrap())
        .collect();
    // The undone task is still open on its day (or carried on): it failed that day.
    assert_eq!(chain, ["missed", "none", "done", "open"], "{v}");
    assert_eq!(v["all_done"]["current"], 1);
    assert_eq!(v["all_done"]["best"], 1);
    assert_eq!(v["all_done"]["chain"][0]["date"], day(3));
    // Today counts once everything planned for it is done.
    add("Today's", day(0), true).await;
    let v = streaks().await;
    assert_eq!(v["all_done"]["current"], 2);

    // Planning tomorrow now is ahead of time; planning yesterday now is too late.
    let tomorrow = ymd(today + chrono::Duration::days(1));
    for d in [tomorrow, day(1)] {
        let (s, _, _) = t
            .req(
                "PUT",
                &format!("/api/v1/days/{d}/plan"),
                Some(&admin),
                Some(json!({"status": "planned"})),
            )
            .await;
        assert_eq!(s, StatusCode::OK);
    }
    let v = streaks().await;
    let chain: Vec<&str> = v["planned_ahead"]["chain"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(chain, ["missed", "missed", "missed", "done"], "{v}");
    assert_eq!(v["planned_ahead"]["current"], 1);
}

#[tokio::test]
async fn create_task_at_a_time_drawn_on_the_timeline() {
    let t = setup().await;
    let admin = t.admin().await;
    let day = ymd(today_of(&t, &admin).await);
    let (s, task, _) = t
        .req(
            "POST",
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({"title": "Drawn", "day": day, "day_start_time": "10:15", "day_duration_min": 45})),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{task}");
    let (_, sync, _) = t.req("GET", "/api/v1/sync", Some(&admin), None).await;
    let e = sync["day_entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["task_id"] == task["id"])
        .unwrap()
        .clone();
    assert_eq!(
        (e["start_time"].as_str(), e["duration_min"].as_i64()),
        (Some("10:15"), Some(45))
    );
    for bad in [
        json!({"day_start_time": "25:00"}),
        json!({"day_duration_min": 0}),
    ] {
        let mut body = json!({"title": "Bad", "day": day});
        body.as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        let (s, _, _) = t
            .req("POST", "/api/v1/tasks", Some(&admin), Some(body))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST);
    }
}
