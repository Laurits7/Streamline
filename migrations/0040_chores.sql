-- Chores (D-122): a default task marked as a chore, personal or for a group (its owner).
-- `series_id` is the routine that repeats it, if any.
ALTER TABLE task_templates ADD COLUMN chore INTEGER NOT NULL DEFAULT 0;
ALTER TABLE task_templates ADD COLUMN series_id TEXT;
