// The data model for the to-do app: one task, plus loading and saving
// the list to a JSON file.
//
// This file has no window code in it — the window itself is drawn in
// `main.rs`. Keeping the model separate makes both files easier to read.

use std::fs;
use std::path::PathBuf;

use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

// How important a task is. High sorts before Medium, Medium before Low.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Priority {
    High,
    #[default]
    Medium,
    Low,
}

impl Priority {
    // A small number used for sorting: High (0) first, then Medium (1),
    // then Low (2).
    pub fn rank(self) -> u8 {
        match self {
            Priority::High => 0,
            Priority::Medium => 1,
            Priority::Low => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Priority::High => "High",
            Priority::Medium => "Medium",
            Priority::Low => "Low",
        }
    }

    // The colour of the dot shown next to the task.
    pub fn color(self) -> egui::Color32 {
        match self {
            Priority::High => egui::Color32::from_rgb(220, 70, 70), // red
            Priority::Medium => egui::Color32::from_rgb(230, 160, 40), // amber
            Priority::Low => egui::Color32::from_rgb(70, 170, 90), // green
        }
    }
}

// How the list is ordered. This lives here (not in `main.rs`)
// because it is part of the settings: the default sort order is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortMode {
    #[default]
    Priority,
    DueDate,
    // The order the tasks are stored in. This is the only mode where
    // drag-to-reorder makes sense: with Priority or DueDate sorting,
    // the list is re-sorted every frame anyway.
    Manual,
}

impl SortMode {
    pub fn label(self) -> &'static str {
        match self {
            SortMode::Priority => "Priority",
            SortMode::DueDate => "Due date",
            SortMode::Manual => "Manual",
        }
    }
}

// How often a task repeats. When a recurring task is ticked done, the
// app creates the next occurrence with the due date moved forward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Recurrence {
    #[default]
    None,
    Daily,
    Weekly,
    Monthly,
}

impl Recurrence {
    pub fn label(self) -> &'static str {
        match self {
            Recurrence::None => "None",
            Recurrence::Daily => "Daily",
            Recurrence::Weekly => "Weekly",
            Recurrence::Monthly => "Monthly",
        }
    }

    // Move a date forward by one interval. Monthly clamps to the last
    // day of the month when the day does not exist there
    // (31 January + 1 month = 28 February).
    pub fn advance_date(self, date: NaiveDate) -> Option<NaiveDate> {
        match self {
            Recurrence::None => None,
            Recurrence::Daily => date.checked_add_days(chrono::Days::new(1)),
            Recurrence::Weekly => date.checked_add_days(chrono::Days::new(7)),
            Recurrence::Monthly => date.checked_add_months(chrono::Months::new(1)),
        }
    }

    // Same as `advance_date`, but for a date and time: the time of day
    // stays the same, only the date moves.
    pub fn advance_datetime(self, dt: NaiveDateTime) -> Option<NaiveDateTime> {
        self.advance_date(dt.date())
            .map(|date| date.and_time(dt.time()))
    }
}

// Light, dark, or follow the system theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeChoice {
    Light,
    Dark,
    #[default]
    System,
}

impl ThemeChoice {
    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
            ThemeChoice::System => "System",
        }
    }
}

// App settings, saved as JSON next to the tasks file.
//
// `#[serde(default)]` on the struct is what makes a missing or partial
// settings file load cleanly: any field the file does not mention is
// filled in from `Default` instead of failing to load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    pub default_priority: Priority,
    pub default_category: String,
    pub default_sort: SortMode,
    // When true, deleting a task asks first. On by default.
    pub confirm_delete: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            default_priority: Priority::Medium,
            default_category: "Work".to_string(),
            default_sort: SortMode::Priority,
            confirm_delete: true,
        }
    }
}

impl Settings {
    // Parse settings from JSON text. A broken file just means the
    // defaults — the app never refuses to start over this.
    pub fn from_json(text: &str) -> Settings {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }
}

// One sub-task: a small step inside a task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubTask {
    pub title: String,
    #[serde(default)]
    pub done: bool,
}

impl SubTask {
    pub fn new(title: String) -> Self {
        Self { title, done: false }
    }
}

// The three built-in categories. The user can also type a custom one.
pub const DEFAULT_CATEGORIES: [&str; 3] = ["Work", "Personal", "Other"];

// What a task gets as its category when the file does not say
// (that is what happens with tasks saved by v1 of the app).
fn default_category() -> String {
    "Other".to_string()
}

// One task.
//
// The `#[serde(default)]` on the fields is what makes old files still
// load: a v1 file only has `title` and `done`, a v2 file has no
// reminder, recurrence or sub-tasks, so the missing fields are filled
// in with their defaults instead of failing to load.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub title: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub due: Option<NaiveDate>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default = "default_category")]
    pub category: String,
    // When to remind the user, as a local date and time.
    // Reminders only fire while the app is open.
    #[serde(default)]
    pub reminder: Option<NaiveDateTime>,
    // Whether the reminder for this task has already been shown.
    // (Set back to false whenever the reminder is changed.)
    #[serde(default)]
    pub reminder_fired: bool,
    #[serde(default)]
    pub recurrence: Recurrence,
    #[serde(default)]
    pub subtasks: Vec<SubTask>,
}

impl Task {
    pub fn new(
        title: String,
        due: Option<NaiveDate>,
        priority: Priority,
        category: String,
        reminder: Option<NaiveDateTime>,
        recurrence: Recurrence,
    ) -> Self {
        Self {
            title,
            done: false,
            due,
            priority,
            category,
            reminder,
            reminder_fired: false,
            recurrence,
            subtasks: Vec::new(),
        }
    }

    // Is this task overdue? A task is overdue when it has a due date
    // in the past and it is not done yet.
    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        !self.done && self.due.map_or(false, |due| due < today)
    }

    // How many sub-tasks are done, out of how many there are.
    // Returns (done, total), e.g. (2, 3) for "2/3 done".
    pub fn subtask_progress(&self) -> (usize, usize) {
        let total = self.subtasks.len();
        let done = self.subtasks.iter().filter(|s| s.done).count();
        (done, total)
    }

    // The next occurrence of this task, for when it is ticked done.
    // Returns None when the task does not repeat. The new task is a
    // fresh copy: not done, due date moved forward by one interval,
    // reminder moved forward the same way, sub-tasks reset to undone.
    // The completed task itself is left as it is.
    pub fn next_occurrence(&self, today: NaiveDate) -> Option<Task> {
        if self.recurrence == Recurrence::None {
            return None;
        }
        let base_due = self.due.unwrap_or(today);
        let next_due = self.recurrence.advance_date(base_due)?;
        let next_reminder = match self.reminder {
            Some(dt) => self.recurrence.advance_datetime(dt),
            None => None,
        };
        Some(Task {
            title: self.title.clone(),
            done: false,
            due: Some(next_due),
            priority: self.priority,
            category: self.category.clone(),
            reminder: next_reminder,
            reminder_fired: false,
            recurrence: self.recurrence,
            subtasks: self
                .subtasks
                .iter()
                .map(|s| SubTask::new(s.title.clone()))
                .collect(),
        })
    }
}

// Today's date (local time), used for the header and for "overdue".
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

// The current local date and time, used for reminders.
pub fn now() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

// Read a due date typed as "YYYY-MM-DD", e.g. "2026-12-05".
// - empty text means "no due date"       -> Ok(None)
// - a valid date                        -> Ok(Some(date))
// - anything else                       -> Err, the text is not a date
pub fn parse_due_date(text: &str) -> Result<Option<NaiveDate>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| ())
}

// Read a reminder typed as "YYYY-MM-DD HH:MM", e.g. "2026-12-01 09:30".
// - empty text means "no reminder"       -> Ok(None)
// - a valid date and time               -> Ok(Some(datetime))
// - anything else                       -> Err, the text is not a reminder
pub fn parse_reminder(text: &str) -> Result<Option<NaiveDateTime>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M")
        .map(Some)
        .map_err(|_| ())
}

// Where the tasks file lives: <data dir>/todo-app/tasks.json
// (on Linux that is ~/.local/share/todo-app/tasks.json).
pub fn tasks_path() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("todo-app").join("tasks.json"))
}

// Load the task list from the JSON file.
// A missing or broken file just means "start with an empty list".
pub fn load_tasks() -> Vec<Task> {
    let Some(path) = tasks_path() else {
        return Vec::new();
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&contents).unwrap_or_default()
}

// Write the current task list to the JSON file.
pub fn save_tasks(tasks: &[Task]) {
    if let Some(path) = tasks_path() {
        // Make sure the folder exists, e.g. ~/.local/share/todo-app/
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        // If writing fails we just ignore it: the app keeps working,
        // the tasks just won't be saved this time.
        if let Ok(json) = serde_json::to_string_pretty(tasks) {
            let _ = fs::write(&path, json);
        }
    }
}

// Where the settings file lives: <data dir>/todo-app/settings.json
pub fn settings_path() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("todo-app").join("settings.json"))
}

// Load the settings. A missing or broken file just means the defaults.
pub fn load_settings() -> Settings {
    let Some(path) = settings_path() else {
        return Settings::default();
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return Settings::default();
    };
    Settings::from_json(&contents)
}

// Write the settings to the JSON file.
pub fn save_settings(settings: &Settings) {
    if let Some(path) = settings_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, settings.to_json());
    }
}

// Where an export goes: <data dir>/todo-app/tasks-export.json
pub fn export_path() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("todo-app").join("tasks-export.json"))
}

// Write all tasks to the export file. Returns the path on success,
// so the app can tell the user where the file went.
pub fn export_tasks(tasks: &[Task]) -> Option<PathBuf> {
    let path = export_path()?;
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(tasks).ok()?;
    fs::write(&path, json).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A file saved by v1 of the app only has `title` and `done`.
    // It must still load, with the new fields filled in by default.
    #[test]
    fn v1_file_still_loads() {
        let json = r#"[{"title": "Buy milk", "done": false}, {"title": "Call Sara", "done": true}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].title, "Buy milk");
        assert!(!tasks[0].done);
        assert_eq!(tasks[0].due, None);
        assert_eq!(tasks[0].priority, Priority::Medium);
        assert_eq!(tasks[0].category, "Other");
        assert_eq!(tasks[0].reminder, None);
        assert!(!tasks[0].reminder_fired);
        assert_eq!(tasks[0].recurrence, Recurrence::None);
        assert!(tasks[0].subtasks.is_empty());
        assert!(tasks[1].done);
    }

    // A file saved by v2 has due dates, priorities and categories but
    // no reminder, recurrence or sub-tasks. Those get their defaults.
    #[test]
    fn v2_file_still_loads() {
        let json = r#"[{"title": "Pay rent", "done": false, "due": "2026-12-01", "priority": "High", "category": "Personal"}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].due, Some(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()));
        assert_eq!(tasks[0].priority, Priority::High);
        assert_eq!(tasks[0].category, "Personal");
        assert_eq!(tasks[0].reminder, None);
        assert_eq!(tasks[0].recurrence, Recurrence::None);
        assert!(tasks[0].subtasks.is_empty());
    }

    #[test]
    fn due_date_parsing() {
        assert_eq!(
            parse_due_date("2026-12-05").unwrap(),
            Some(NaiveDate::from_ymd_opt(2026, 12, 5).unwrap())
        );
        assert_eq!(parse_due_date("").unwrap(), None);
        assert_eq!(parse_due_date("  ").unwrap(), None);
        assert!(parse_due_date("05/12/2026").is_err());
        assert!(parse_due_date("2026-13-01").is_err());
    }

    #[test]
    fn reminder_parsing() {
        assert_eq!(
            parse_reminder("2026-12-01 09:30").unwrap(),
            Some(
                NaiveDate::from_ymd_opt(2026, 12, 1)
                    .unwrap()
                    .and_hms_opt(9, 30, 0)
                    .unwrap()
            )
        );
        assert_eq!(parse_reminder("").unwrap(), None);
        assert_eq!(parse_reminder("  ").unwrap(), None);
        // A date on its own is not a reminder: it needs a time too.
        assert!(parse_reminder("2026-12-01").is_err());
        assert!(parse_reminder("2026-12-01 25:00").is_err());
        assert!(parse_reminder("tomorrow 9am").is_err());
    }

    #[test]
    fn recurrence_advances_dates() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(
            Recurrence::Daily.advance_date(day),
            Some(NaiveDate::from_ymd_opt(2026, 12, 2).unwrap())
        );
        assert_eq!(
            Recurrence::Weekly.advance_date(day),
            Some(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap())
        );
        assert_eq!(
            Recurrence::Monthly.advance_date(day),
            Some(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap())
        );
        // No recurrence means no next date.
        assert_eq!(Recurrence::None.advance_date(day), None);
        // 31 January + 1 month clamps to the last day of February.
        let jan31 = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        assert_eq!(
            Recurrence::Monthly.advance_date(jan31),
            Some(NaiveDate::from_ymd_opt(2026, 2, 28).unwrap())
        );
    }

    #[test]
    fn recurrence_advances_datetimes_keeping_time() {
        let dt = NaiveDate::from_ymd_opt(2026, 12, 1)
            .unwrap()
            .and_hms_opt(9, 30, 0)
            .unwrap();
        let next = Recurrence::Daily.advance_datetime(dt).unwrap();
        assert_eq!(next.date(), NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());
        assert_eq!(next.time(), dt.time()); // still 09:30
    }

    #[test]
    fn next_occurrence_moves_forward() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mut task = Task::new(
            "Water the plants".to_string(),
            Some(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()),
            Priority::Low,
            "Personal".to_string(),
            Some(
                NaiveDate::from_ymd_opt(2026, 11, 30)
                    .unwrap()
                    .and_hms_opt(8, 0, 0)
                    .unwrap(),
            ),
            Recurrence::Daily,
        );
        task.subtasks.push(SubTask::new("Balcony".to_string()));
        task.subtasks[0].done = true;
        task.done = true;

        let next = task.next_occurrence(today).unwrap();
        assert!(!next.done);
        assert_eq!(next.title, "Water the plants");
        assert_eq!(
            next.due,
            Some(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap())
        );
        // The reminder moves forward by the same interval, same time.
        assert_eq!(
            next.reminder,
            Some(
                NaiveDate::from_ymd_opt(2026, 12, 1)
                    .unwrap()
                    .and_hms_opt(8, 0, 0)
                    .unwrap()
            )
        );
        assert!(!next.reminder_fired);
        assert_eq!(next.recurrence, Recurrence::Daily);
        // Sub-tasks carry over, but reset to undone.
        assert_eq!(next.subtasks.len(), 1);
        assert_eq!(next.subtasks[0].title, "Balcony");
        assert!(!next.subtasks[0].done);
    }

    #[test]
    fn next_occurrence_without_recurrence_is_none() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let task = Task::new(
            "One-off".to_string(),
            None,
            Priority::Medium,
            "Other".to_string(),
            None,
            Recurrence::None,
        );
        assert!(task.next_occurrence(today).is_none());
    }

    #[test]
    fn next_occurrence_without_due_date_uses_today() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let task = Task::new(
            "Weekly report".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::Weekly,
        );
        let next = task.next_occurrence(today).unwrap();
        assert_eq!(
            next.due,
            Some(NaiveDate::from_ymd_opt(2026, 12, 7).unwrap())
        );
    }

    #[test]
    fn subtask_defaults() {
        // A sub-task saved without a `done` flag loads as not done.
        let sub: SubTask = serde_json::from_str(r#"{"title": "Step one"}"#).unwrap();
        assert_eq!(sub.title, "Step one");
        assert!(!sub.done);

        let task = Task::new(
            "With steps".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        assert_eq!(task.subtask_progress(), (0, 0));
        let mut task = task;
        task.subtasks.push(SubTask::new("A".to_string()));
        task.subtasks.push(SubTask::new("B".to_string()));
        task.subtasks.push(SubTask::new("C".to_string()));
        task.subtasks[0].done = true;
        task.subtasks[2].done = true;
        assert_eq!(task.subtask_progress(), (2, 3));
    }

    #[test]
    fn settings_defaults() {
        let s = Settings::default();
        assert_eq!(s.theme, ThemeChoice::System);
        assert_eq!(s.default_priority, Priority::Medium);
        assert_eq!(s.default_category, "Work");
        assert_eq!(s.default_sort, SortMode::Priority);
        assert!(s.confirm_delete);
    }

    #[test]
    fn settings_load_from_json() {
        // An empty file means all defaults.
        assert_eq!(Settings::from_json("{}"), Settings::default());
        // A partial file fills in just what it says, the rest defaults.
        let s = Settings::from_json(r#"{"theme": "Dark", "confirm_delete": false}"#);
        assert_eq!(s.theme, ThemeChoice::Dark);
        assert!(!s.confirm_delete);
        assert_eq!(s.default_priority, Priority::Medium);
        assert_eq!(s.default_category, "Work");
        assert_eq!(s.default_sort, SortMode::Priority);
        // A broken file means defaults, not a crash.
        assert_eq!(Settings::from_json("not json at all"), Settings::default());
        // An unknown theme value also falls back to defaults.
        assert_eq!(
            Settings::from_json(r#"{"theme": "Neon"}"#),
            Settings::default()
        );
    }

    #[test]
    fn settings_round_trip() {
        let mut s = Settings::default();
        s.theme = ThemeChoice::Light;
        s.default_priority = Priority::High;
        s.default_category = "Personal".to_string();
        s.default_sort = SortMode::DueDate;
        s.confirm_delete = false;
        let back = Settings::from_json(&s.to_json());
        assert_eq!(back, s);
    }
}
