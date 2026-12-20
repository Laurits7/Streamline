//! Routines (series): creating their occurrence tasks, ending flexible windows, and
//! streak statistics (SPEC §6.3). The date logic lives in `domain::recurrence`.

use chrono::{Duration, NaiveDate};
use serde::Serialize;
use sqlx::SqliteConnection;
use streamline_domain::{
    order::key_after,
    recurrence::{Outcome, Schedule, Window, best_streak, plan_occurrences, streak, window_bounds},
};
use ts_rs::TS;

use crate::{
    AppState,
    db::next_rev,
    events::Change,
    models::{
        DayEntry, Series, Task, User, WorkflowTemplate, log_task_event, upsert_entry, upsert_task,
    },
    rollover::today_for,
    util::{new_id, now},
    workflows::{Assignee, RunOptions},
};

/// How far back occurrences are created when catching up after downtime.
const CATCH_UP_DAYS: i64 = 31;

pub fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

fn fmt(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn schedule(s: &Series) -> Option<Schedule> {
    match s.mode.as_str() {
        "flexible" => Some(Schedule::Flexible {
            times: s.times_per_window.unwrap_or(1).clamp(1, 31) as u32,
            window: Window::parse(s.window.as_deref()?)?,
        }),
        _ => Some(Schedule::Rule {
            rule: s.rrule.clone()?,
        }),
    }
}

/// Who an occurrence of a shared routine goes to (D-116): its default assignee, or with a
/// rotation, whose turn it is (turns count the routine's occurrences from its first day,
/// so they don't depend on when occurrences are created; a new version starts again).
pub async fn occurrence_assignee(
    conn: &mut SqliteConnection,
    s: &Series,
    key: &str,
    day: NaiveDate,
    week_start: u32,
) -> anyhow::Result<Option<String>> {
    let Some(g) = &s.owner_group_id else {
        return Ok(None);
    };
    if s.assignee_user_id.is_none() && s.rotation_user_ids.0.is_empty() {
        return Ok(None);
    }
    let members = crate::ownership::members(conn, g).await?;
    let mut turn = 0;
    if !s.rotation_user_ids.0.is_empty()
        && let (Some(sched), Some(dtstart)) = (schedule(s), date(&s.dtstart))
    {
        let until = s.until.as_deref().and_then(date);
        turn = streamline_domain::assign::turn_of(&sched, dtstart, until, key, day, week_start)
            .map_err(anyhow::Error::msg)?;
    }
    Ok(streamline_domain::assign::assignee_for(
        s.assignee_user_id.as_deref(),
        &s.rotation_user_ids.0,
        &members,
        turn,
    ))
}

/// Create the occurrences of one routine within `[from, to]` that don't exist yet
/// (including ones deleted on purpose). Returns the changes to broadcast.
pub async fn materialize_series(
    conn: &mut SqliteConnection,
    s: &Series,
    week_start: u32,
    today: NaiveDate,
    from: NaiveDate,
    to: NaiveDate,
) -> anyhow::Result<Vec<Change>> {
    let (Some(sched), Some(dtstart)) = (schedule(s), date(&s.dtstart)) else {
        return Ok(vec![]);
    };
    // Routines in an idea project wait until it's activated; the days in between are
    // skipped, not caught up on (D-72).
    if crate::routes::projects::is_idea(conn, s.project_id.as_deref()).await? {
        return Ok(vec![]);
    }
    let until = s.until.as_deref().and_then(date);
    // A routine that replaced an earlier version mid-window only adds what's still
    // missing in that first window (slots already done under the old version count).
    let mut credit: Option<(NaiveDate, u32)> = None;
    if let (Schedule::Flexible { window, .. }, Some(_)) = (&sched, &s.split_from) {
        let (ws, we) = window_bounds(dtstart, *window, week_start);
        let mut done = 0u32;
        for id in lineage(conn, s).await?.iter().skip(1) {
            let n: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM tasks WHERE series_id = ? AND deleted_at IS NULL AND status = 'done'
                   AND occurrence_date >= ? AND occurrence_date <= ?",
            )
            .bind(id)
            .bind(fmt(ws))
            .bind(fmt(we))
            .fetch_one(&mut *conn)
            .await?;
            done += n as u32;
        }
        credit = Some((ws, done));
    }
    let mut changes = vec![];
    for o in plan_occurrences(&sched, dtstart, until, from, to, week_start)
        .map_err(anyhow::Error::msg)?
    {
        if let (Some((ws, done)), Some(i)) = (credit, o.index)
            && o.date == ws
            && i <= done
        {
            continue;
        }
        // Routines that run a multi-step chore start each run on its day (D-51).
        if s.workflow_template_id.is_some() {
            if o.date > today {
                continue;
            }
            let exists: Option<String> = sqlx::query_scalar(
                "SELECT id FROM tasks WHERE series_id = ?1 AND (occurrence_key = ?2 OR occurrence_key LIKE ?2 || '/%') LIMIT 1",
            )
            .bind(&s.id)
            .bind(&o.key)
            .fetch_optional(&mut *conn)
            .await?;
            if exists.is_none() {
                changes.extend(start_run(conn, s, &o, week_start).await?);
            }
            continue;
        }
        let exists: Option<String> =
            sqlx::query_scalar("SELECT id FROM tasks WHERE series_id = ? AND occurrence_key = ?")
                .bind(&s.id)
                .bind(&o.key)
                .fetch_optional(&mut *conn)
                .await?;
        if exists.is_some() {
            continue;
        }
        let rev = next_rev(conn).await?;
        let ts = now();
        let mut t = occurrence_task(conn, s, &o, "open", rev).await?;
        t.assignee_user_id = occurrence_assignee(conn, s, &o.key, o.date, week_start).await?;
        upsert_task(conn, &t).await?;
        changes.push(Change::task(&t));
        // Fixed-time routines are planned on their day's timeline right away: on the
        // owner's, or for a shared routine on the assignee's or else every member's (each
        // gets their own entry).
        if s.mode == "anchored" {
            let people = planners(
                conn,
                s.owner_user_id.as_deref(),
                s.owner_group_id.as_deref(),
                t.assignee_user_id.as_deref(),
            )
            .await?;
            for user_id in people {
                let last: Option<String> = sqlx::query_scalar(
                    "SELECT MAX(position) FROM day_entries WHERE user_id = ? AND date = ? AND deleted_at IS NULL",
                )
                .bind(&user_id)
                .bind(fmt(o.date))
                .fetch_one(&mut *conn)
                .await?;
                let e = DayEntry {
                    id: new_id(),
                    user_id,
                    date: fmt(o.date),
                    task_id: t.id.clone(),
                    position: key_after(last.as_deref()),
                    start_time: s.start_time.clone(),
                    duration_min: s.duration_min,
                    created_at: ts.clone(),
                    updated_at: ts.clone(),
                    deleted_at: None,
                    rev,
                };
                upsert_entry(conn, &e).await?;
                changes.push(Change::entry(&e));
            }
        }
    }
    Ok(changes)
}

/// Whose day plans something lands on: its owner's; for a shared one its assignee's, or
/// else every member's. Only people of this server: day plans stay on each person's server.
pub async fn planners(
    conn: &mut SqliteConnection,
    owner_user: Option<&str>,
    owner_group: Option<&str>,
    assignee: Option<&str>,
) -> sqlx::Result<Vec<String>> {
    if let Some(u) = owner_user {
        return Ok(vec![u.to_string()]);
    }
    let Some(g) = owner_group else {
        return Ok(vec![]);
    };
    sqlx::query_scalar(
        "SELECT m.user_id FROM group_members m JOIN users u ON u.id = m.user_id
          WHERE m.group_id = ?1 AND u.home IS NULL AND (?2 IS NULL OR m.user_id = ?2)",
    )
    .bind(g)
    .bind(assignee)
    .fetch_all(conn)
    .await
}

/// The task for one occurrence of a routine (not saved).
async fn occurrence_task(
    conn: &mut SqliteConnection,
    s: &Series,
    o: &streamline_domain::recurrence::Occurrence,
    status: &str,
    rev: i64,
) -> sqlx::Result<Task> {
    let ts = now();
    let last: Option<String> = sqlx::query_scalar(
        "SELECT MAX(position) FROM tasks WHERE owner_user_id IS ? AND project_id IS ? AND deleted_at IS NULL",
    )
    .bind(&s.owner_user_id)
    .bind(&s.project_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(Task {
        id: new_id(),
        owner_user_id: s.owner_user_id.clone(),
        owner_group_id: s.owner_group_id.clone(),
        assignee_user_id: None,
        project_id: s.project_id.clone(),
        title: s.title.clone(),
        notes: s.notes.clone(),
        status: status.into(),
        position: key_after(last.as_deref()),
        due_date: Some(fmt(o.window_end.unwrap_or(o.date))),
        estimate_min: s.estimate_min,
        difficulty: s.difficulty,
        importance: s.importance,
        urgency: s.urgency,
        actual_min: 0,
        task_type_id: s.task_type_id.clone(),
        carry_count: 0,
        started_at: None,
        completed_at: None,
        completed_by: None,
        ext_source: None,
        ext_id: None,
        ext_url: None,
        place_id: s.place_id.clone(),
        also_project_ids: sqlx::types::Json(vec![]),
        depends_on: sqlx::types::Json(vec![]),
        blocked: false,
        wait_min: None,
        ready_at: None,
        workflow_instance_id: None,
        workflow_step: None,
        workflow_steps: None,
        series_id: Some(s.id.clone()),
        occurrence_key: Some(o.key.clone()),
        occurrence_date: Some(fmt(o.date)),
        event_id: None,
        window_end: o.window_end.map(fmt),
        waiting_since: None,
        check_back_at: None,
        waiting_note: String::new(),
        waiting_by: None,
        checklist: sqlx::types::Json(crate::models::with_checklist(
            &s.checklist,
            streamline_domain::checklist::fresh,
        )),
        ongoing: false,
        start_date: None,
        worked_days: sqlx::types::Json(vec![]),
        created_at: ts.clone(),
        updated_at: ts,
        deleted_at: None,
        rev,
    })
}

/// Start the multi-step chore of a routine occurrence, unless the previous run still has
/// open steps (D-7): then the occurrence is recorded as skipped, with the reason.
async fn start_run(
    conn: &mut SqliteConnection,
    s: &Series,
    o: &streamline_domain::recurrence::Occurrence,
    week_start: u32,
) -> anyhow::Result<Vec<Change>> {
    let unfinished: Option<String> = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE series_id = ? AND workflow_instance_id IS NOT NULL AND status = 'open'
           AND deleted_at IS NULL LIMIT 1",
    )
    .bind(&s.id)
    .fetch_optional(&mut *conn)
    .await?;
    let tpl: Option<WorkflowTemplate> =
        sqlx::query_as("SELECT * FROM workflow_templates WHERE id = ? AND deleted_at IS NULL")
            .bind(&s.workflow_template_id)
            .fetch_optional(&mut *conn)
            .await?;
    // The chore must still belong to whoever owns the routine (it may have moved since).
    let tpl = tpl
        .filter(|w| (&w.owner_user_id, &w.owner_group_id) == (&s.owner_user_id, &s.owner_group_id));
    let (Some(tpl), None) = (&tpl, &unfinished) else {
        let rev = next_rev(conn).await?;
        let mut t = occurrence_task(conn, s, o, "skipped", rev).await?;
        let (notes, reason) = if unfinished.is_some() {
            (
                "Skipped: the previous run of this routine wasn't finished yet.",
                "previous run open",
            )
        } else {
            (
                "Skipped: its multi-step chore is gone or no longer shared like this routine.",
                "no chore",
            )
        };
        t.notes = notes.into();
        upsert_task(conn, &t).await?;
        log_task_event(
            conn,
            &t.id,
            None,
            "skipped",
            Some(serde_json::json!({ "reason": reason })),
        )
        .await?;
        return Ok(vec![Change::task(&t)]);
    };
    let day = fmt(o.date);
    // The routine's own assignment wins; without one, the chore's (D-116).
    let assignee = if s.assignee_user_id.is_some() || !s.rotation_user_ids.0.is_empty() {
        Assignee::Person(occurrence_assignee(conn, s, &o.key, o.date, week_start).await?)
    } else {
        Assignee::FromChore
    };
    let opts = RunOptions {
        owner: Some(crate::ownership::Owner {
            user: s.owner_user_id.clone(),
            group: s.owner_group_id.clone(),
        }),
        assignee,
        project_id: s.project_id.clone(),
        day: (s.mode == "anchored").then(|| day.clone()),
        start_time: s.start_time.clone().filter(|_| s.mode == "anchored"),
        occurrence: Some((s.id.clone(), o.key.clone(), day)),
        task_type_id: Some(s.task_type_id.clone()),
        place_id: s.place_id.clone(),
        due_date: Some(fmt(o.window_end.unwrap_or(o.date))),
    };
    let (_, changes) =
        crate::workflows::start(conn, None, tpl, &s.workflow_variant_ids.0, &opts).await?;
    Ok(changes)
}

/// The routine and the versions it replaced, newest first (ids).
pub async fn lineage(conn: &mut SqliteConnection, s: &Series) -> sqlx::Result<Vec<String>> {
    let mut out = vec![s.id.clone()];
    let mut prev = s.split_from.clone();
    while let Some(id) = prev.filter(|id| !out.contains(id) && out.len() < 50) {
        prev = sqlx::query_scalar("SELECT split_from FROM series WHERE id = ?")
            .bind(&id)
            .fetch_optional(&mut *conn)
            .await?
            .flatten();
        out.push(id);
    }
    Ok(out)
}

/// The routine that carries on from this one now (itself, unless its schedule was
/// changed since: then the newest version that replaced it).
pub async fn current_version(conn: &mut SqliteConnection, id: &str) -> sqlx::Result<String> {
    let mut id = id.to_string();
    for _ in 0..50 {
        let next: Option<String> = sqlx::query_scalar(
            "SELECT id FROM series WHERE split_from = ? ORDER BY created_at DESC LIMIT 1",
        )
        .bind(&id)
        .fetch_optional(&mut *conn)
        .await?;
        match next {
            Some(n) => id = n,
            None => break,
        }
    }
    Ok(id)
}

/// Bring a user's routines up to date: occurrences through tomorrow (so tomorrow can be
/// planned in the evening), catching up on missed days after downtime.
pub async fn materialize_user(state: &AppState, user: &User) -> anyhow::Result<()> {
    let today = today_for(user);
    let to = today + Duration::days(1);
    let series: Vec<Series> = sqlx::query_as(
        "SELECT * FROM series WHERE (owner_user_id = ?1 OR owner_group_id IN (SELECT group_id FROM group_members WHERE user_id = ?1)) AND deleted_at IS NULL AND (materialized_through IS NULL OR materialized_through < ?2)
           AND id NOT IN (SELECT item_id FROM fed_items)",
    )
    .bind(&user.id)
    .bind(fmt(to))
    .fetch_all(&state.db.read)
    .await?;
    if series.is_empty() {
        return Ok(());
    }
    let mut tx = state.db.write.begin().await?;
    let mut changes = vec![];
    for s in series {
        let after = s
            .materialized_through
            .as_deref()
            .and_then(date)
            .map(|d| d + Duration::days(1));
        let from = after
            .unwrap_or(today)
            .max(today - Duration::days(CATCH_UP_DAYS));
        changes.extend(
            materialize_series(&mut tx, &s, user.week_start as u32, today, from, to).await?,
        );
        sqlx::query("UPDATE series SET materialized_through = ? WHERE id = ?")
            .bind(fmt(to))
            .bind(&s.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    state.bus.publish(changes);
    Ok(())
}

/// Create occurrences for one specific (usually future) day being viewed or planned.
pub async fn materialize_day(state: &AppState, user: &User, day: NaiveDate) -> anyhow::Result<()> {
    let series: Vec<Series> =
        sqlx::query_as("SELECT * FROM series WHERE (owner_user_id = ?1 OR owner_group_id IN (SELECT group_id FROM group_members WHERE user_id = ?1)) AND deleted_at IS NULL")
            .bind(&user.id)
            .fetch_all(&state.db.read)
            .await?;
    let mut tx = state.db.write.begin().await?;
    let mut changes = vec![];
    for s in series {
        changes.extend(
            materialize_series(
                &mut tx,
                &s,
                user.week_start as u32,
                today_for(user),
                day,
                day,
            )
            .await?,
        );
    }
    tx.commit().await?;
    state.bus.publish(changes);
    Ok(())
}

pub async fn materialize_all(state: &AppState) -> anyhow::Result<()> {
    let users: Vec<User> = sqlx::query_as(
        "SELECT * FROM users WHERE deleted_at IS NULL AND home IS NULL AND (id IN (SELECT owner_user_id FROM series WHERE deleted_at IS NULL)
           OR id IN (SELECT m.user_id FROM group_members m JOIN series s ON s.owner_group_id = m.group_id AND s.deleted_at IS NULL))",
    )
    .fetch_all(&state.db.read)
    .await?;
    for u in users {
        if let Err(e) = materialize_user(state, &u).await {
            tracing::warn!("materializing routines failed for user {}: {e:#}", u.id);
        }
    }
    Ok(())
}

// ---- statistics ---------------------------------------------------------------------

#[derive(Debug, Serialize, TS, utoipa::ToSchema)]
#[ts(export)]
pub struct SeriesStats {
    pub series_id: String,
    /// Consecutive completed occurrences (or fully completed windows) up to now.
    pub streak: u32,
    /// Longest streak ever, across the routine's versions (D-123).
    pub best_streak: u32,
    /// Scheduled routines: each occurrence day in the last [`CHAIN_DAYS`] days up to today,
    /// oldest first, for the chain calendar (days without one are left out).
    pub chain: Vec<ChainDay>,
    /// Next occurrence date from today on (`YYYY-MM-DD`), if any.
    pub next_date: Option<String>,
    /// Flexible routines: completed / total in the current window.
    pub window_done: u32,
    pub window_total: u32,
    /// Scheduled routines: done this week / occurrences the schedule has this week
    /// (skipped, deleted or missed ones count as not done, e.g. "worked out 3 of 4").
    pub week_done: u32,
    pub week_total: u32,
}

/// How many days the chain calendar shows.
pub const CHAIN_DAYS: i64 = 28;

#[derive(Debug, Serialize, TS, utoipa::ToSchema)]
#[ts(export)]
pub struct ChainDay {
    /// `YYYY-MM-DD`
    pub date: String,
    /// `done`, `missed`, `skipped`, `open` (today or not decided yet), or for day streaks
    /// `none` (nothing to count).
    pub outcome: String,
}

/// Statuses of the task(s) of each occurrence day, in date order.
fn per_day(rows: &[(String, String, Option<String>)]) -> Vec<(NaiveDate, Vec<&str>)> {
    let mut out: Vec<(NaiveDate, Vec<&str>)> = vec![];
    for (status, d, _) in rows {
        let Some(d) = date(d) else { continue };
        match out.last_mut() {
            Some((last, v)) if *last == d => v.push(status),
            _ => out.push((d, vec![status])),
        }
    }
    out
}

/// One occurrence's result: done when all its steps are done (skipped steps aside),
/// missed if any step was missed, skipped if nothing was done and something was skipped.
fn day_outcome(statuses: &[&str], pending: bool) -> Outcome {
    let skipped = |s: &&str| matches!(*s, "skipped" | "wont_do");
    if statuses.contains(&"missed") {
        Outcome::Missed
    } else if statuses.iter().all(skipped) {
        Outcome::Skipped
    } else if statuses.iter().all(|s| *s == "done" || skipped(s)) {
        Outcome::Done
    } else {
        outcome("open", pending)
    }
}

/// A flexible routine's occurrence: its status and the end of its window.
type Slot = (String, Option<NaiveDate>);

fn outcome(status: &str, pending: bool) -> Outcome {
    match status {
        "done" => Outcome::Done,
        "missed" => Outcome::Missed,
        "skipped" | "wont_do" => Outcome::Skipped,
        _ if pending => Outcome::Pending,
        // Still open after its day (carry-on type): undecided, doesn't break the streak.
        _ => Outcome::Pending,
    }
}

/// Done and missed occurrences (one per day, a multi-step run counts once) of a routine
/// and its earlier versions over the `days` up to `today`, for a goal's progress (D-112).
/// Skipped and undecided ones don't count.
pub async fn recent_outcomes(
    conn: &mut SqliteConnection,
    s: &Series,
    today: NaiveDate,
    days: i64,
) -> sqlx::Result<(u32, u32)> {
    let ids = lineage(&mut *conn, s).await?;
    let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT status, occurrence_date, window_end FROM tasks
         WHERE series_id IN (SELECT value FROM json_each(?1)) AND deleted_at IS NULL
           AND occurrence_date BETWEEN ?2 AND ?3
         ORDER BY occurrence_date, occurrence_key",
    )
    .bind(serde_json::to_string(&ids).unwrap_or_default())
    .bind(fmt(today - Duration::days(days - 1)))
    .bind(fmt(today))
    .fetch_all(&mut *conn)
    .await?;
    let (mut done, mut missed) = (0, 0);
    for (d, sts) in per_day(&rows) {
        match day_outcome(&sts, d >= today) {
            Outcome::Done => done += 1,
            Outcome::Missed => missed += 1,
            _ => {}
        }
    }
    Ok((done, missed))
}

pub async fn stats(state: &AppState, user: &User, s: &Series) -> anyhow::Result<SeriesStats> {
    let today = today_for(user);
    // Earlier versions of the routine count too (streaks survive schedule changes).
    let ids = lineage(&mut *state.db.read.acquire().await?, s).await?;
    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT status, occurrence_date, window_end FROM tasks
         WHERE series_id IN ({placeholders}) AND deleted_at IS NULL AND occurrence_date IS NOT NULL
         ORDER BY occurrence_date, occurrence_key"
    );
    let mut q = sqlx::query_as::<_, (String, String, Option<String>)>(&sql);
    for id in &ids {
        q = q.bind(id);
    }
    let rows = q.fetch_all(&state.db.read).await?;

    // This week's score for scheduled routines: total from the schedule (from the first
    // version's start), done from what was actually completed.
    let (mut week_done, mut week_total) = (0, 0);
    if s.mode != "flexible"
        && let Some(sched) = schedule(s)
    {
        let (ws, we) = week(today, user.week_start as u32);
        let mut first_start = date(&s.dtstart);
        for id in ids.iter().skip(1) {
            let d: Option<String> = sqlx::query_scalar("SELECT dtstart FROM series WHERE id = ?")
                .bind(id)
                .fetch_optional(&state.db.read)
                .await?;
            if let Some(d) = d.as_deref().and_then(date) {
                first_start = Some(first_start.map_or(d, |f| f.min(d)));
            }
        }
        if let Some(start) = first_start {
            week_total = plan_occurrences(
                &sched,
                start,
                s.until.as_deref().and_then(date),
                ws,
                we,
                user.week_start as u32,
            )
            .map(|o| o.len() as u32)
            .unwrap_or(0);
        }
        week_done = per_day(&rows)
            .iter()
            .filter(|(d, sts)| *d >= ws && *d <= we && day_outcome(sts, false) == Outcome::Done)
            .count() as u32;
    }
    let chain: Vec<ChainDay> = if s.mode == "flexible" {
        vec![]
    } else {
        let from = today - Duration::days(CHAIN_DAYS - 1);
        per_day(&rows)
            .iter()
            .filter(|(d, _)| *d >= from && *d <= today)
            .map(|(d, sts)| ChainDay {
                date: fmt(*d),
                outcome: match day_outcome(sts, *d >= today) {
                    Outcome::Done => "done",
                    Outcome::Missed => "missed",
                    Outcome::Skipped => "skipped",
                    Outcome::Pending => "open",
                }
                .into(),
            })
            .collect()
    };
    let (mut window_done, mut window_total) = (0, 0);
    let outcomes: Vec<Outcome> = if s.mode == "flexible" {
        // One outcome per window: done when every slot is done.
        let mut windows: Vec<(String, Vec<Slot>)> = vec![];
        for (status, start, end) in rows {
            let end = end.as_deref().and_then(date);
            match windows.last_mut() {
                Some((w, v)) if *w == start => v.push((status, end)),
                _ => windows.push((start, vec![(status, end)])),
            }
        }
        windows
            .iter()
            .map(|(start, slots)| {
                // The window containing today (later windows may already exist when a
                // future day was viewed).
                let current = date(start).is_some_and(|s| s <= today)
                    && slots.iter().any(|(_, e)| e.is_some_and(|e| e >= today));
                let done = slots.iter().filter(|(st, _)| st == "done").count() as u32;
                if current {
                    window_done = done;
                    window_total = slots.len() as u32;
                }
                if done == slots.len() as u32 {
                    Outcome::Done
                } else if slots.iter().any(|(st, _)| st == "missed") {
                    Outcome::Missed
                } else if current || slots.iter().any(|(st, _)| st == "open") {
                    Outcome::Pending
                } else {
                    Outcome::Skipped
                }
            })
            .collect()
    } else {
        // One outcome per occurrence day (a multi-step run has several step tasks).
        per_day(&rows)
            .iter()
            .map(|(d, sts)| day_outcome(sts, *d >= today))
            .collect()
    };
    let next_date = match (schedule(s), date(&s.dtstart)) {
        (Some(sched), Some(dtstart)) => plan_occurrences(
            &sched,
            dtstart,
            s.until.as_deref().and_then(date),
            today,
            today + Duration::days(400),
            user.week_start as u32,
        )
        .ok()
        .and_then(|o| o.first().map(|o| fmt(o.date.max(today)))),
        _ => None,
    };
    Ok(SeriesStats {
        series_id: s.id.clone(),
        streak: streak(&outcomes),
        best_streak: best_streak(&outcomes),
        chain,
        next_date,
        window_done,
        window_total,
        week_done,
        week_total,
    })
}

/// The week containing `day`.
pub fn week(day: NaiveDate, week_start: u32) -> (NaiveDate, NaiveDate) {
    window_bounds(day, Window::Week, week_start)
}

/// The window containing `today` for a flexible routine's window kind (for rolling over).
pub fn current_window(
    window: &str,
    today: NaiveDate,
    week_start: u32,
) -> Option<(NaiveDate, NaiveDate)> {
    Window::parse(window).map(|w| window_bounds(today, w, week_start))
}
