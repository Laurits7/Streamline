//! Day streaks (D-124): whole days that went to plan. **Planned ahead**: the next day was
//! planned before it began. **All done**: every task planned for the day was done; a day
//! with nothing to count (nothing planned, or only skipped) neither adds nor breaks.

use chrono::{DateTime, Utc};

/// How one day counts towards a day streak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayMark {
    /// Counts.
    Hit,
    /// Breaks the streak.
    Miss,
    /// Doesn't count either way (nothing planned).
    Neutral,
    /// Today, still open: doesn't count yet and doesn't break.
    Open,
}

impl DayMark {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hit => "done",
            Self::Miss => "missed",
            Self::Neutral => "none",
            Self::Open => "open",
        }
    }
}

/// "All done" for a day: `done` planned tasks were done, `failed` were missed, left open or
/// carried on unfinished (skipped and won't-do ones aren't counted). Today counts as soon
/// as everything planned is done, and stays open until then.
pub fn all_done_mark(done: u32, failed: u32, is_today: bool) -> DayMark {
    match (done, failed, is_today) {
        (0, 0, true) => DayMark::Open,
        (0, 0, false) => DayMark::Neutral,
        (_, 0, _) => DayMark::Hit,
        (_, _, true) => DayMark::Open,
        _ => DayMark::Miss,
    }
}

/// "Planned ahead" for a day: the next day's plan was confirmed (`planned_at`) before the
/// next day began (`next_start`). Today stays open until tomorrow is planned.
pub fn planned_ahead_mark(
    planned_at: Option<DateTime<Utc>>,
    next_start: DateTime<Utc>,
    is_today: bool,
) -> DayMark {
    match planned_at {
        Some(at) if at < next_start => DayMark::Hit,
        _ if is_today => DayMark::Open,
        _ => DayMark::Miss,
    }
}

/// Current and best streak over days oldest first (the last one is today). Neutral and
/// open days are passed over; a miss resets.
pub fn streaks(marks: &[DayMark]) -> (u32, u32) {
    let (mut run, mut best) = (0u32, 0u32);
    for m in marks {
        match m {
            DayMark::Hit => {
                run += 1;
                best = best.max(run);
            }
            DayMark::Miss => run = 0,
            DayMark::Neutral | DayMark::Open => {}
        }
    }
    (run, best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use DayMark::*;
    use chrono::TimeZone;

    #[test]
    fn all_done_days() {
        assert_eq!(all_done_mark(3, 0, false), Hit);
        assert_eq!(all_done_mark(3, 1, false), Miss);
        assert_eq!(all_done_mark(0, 2, false), Miss);
        // Nothing planned doesn't count.
        assert_eq!(all_done_mark(0, 0, false), Neutral);
        // Today: counts once everything's done, open until then.
        assert_eq!(all_done_mark(2, 0, true), Hit);
        assert_eq!(all_done_mark(2, 1, true), Open);
        assert_eq!(all_done_mark(0, 0, true), Open);
    }

    #[test]
    fn planned_ahead_days() {
        let start = Utc.with_ymd_and_hms(2026, 12, 4, 0, 0, 0).unwrap();
        let before = Utc.with_ymd_and_hms(2026, 12, 3, 21, 0, 0).unwrap();
        let after = Utc.with_ymd_and_hms(2026, 12, 4, 7, 0, 0).unwrap();
        assert_eq!(planned_ahead_mark(Some(before), start, false), Hit);
        assert_eq!(planned_ahead_mark(Some(before), start, true), Hit);
        // Planned on the morning itself: too late.
        assert_eq!(planned_ahead_mark(Some(after), start, false), Miss);
        assert_eq!(planned_ahead_mark(None, start, false), Miss);
        assert_eq!(planned_ahead_mark(None, start, true), Open);
    }

    #[test]
    fn streak_runs() {
        assert_eq!(streaks(&[]), (0, 0));
        assert_eq!(streaks(&[Hit, Hit, Miss, Hit, Neutral, Hit, Open]), (2, 2));
        assert_eq!(streaks(&[Hit, Hit, Hit, Miss, Hit]), (1, 3));
        assert_eq!(streaks(&[Hit, Neutral, Neutral, Hit, Hit]), (3, 3));
        assert_eq!(streaks(&[Hit, Miss, Open]), (0, 1));
    }
}
