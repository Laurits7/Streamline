//! Pure domain logic for Streamline: no IO, no database, no HTTP.
//! Everything here is deterministic and unit-tested.

pub mod assign;
pub mod calendar;
pub mod checklist;
pub mod conflicts;
pub mod daystreaks;
pub mod deps;
pub mod digest;
pub mod focus;
pub mod forge;
pub mod goals;
pub mod habits;
pub mod health;
pub mod marks;
pub mod merge;
pub mod occasions;
pub mod ongoing;
pub mod order;
pub mod planner;
pub mod planning;
pub mod print;
pub mod recurrence;
pub mod rollover;
pub mod templates;
pub mod time;
pub mod tracking;
pub mod tree;
pub mod workflow;
