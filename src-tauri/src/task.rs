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

#[allow(dead_code)]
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

    // The colour of the dot shown next to the task, as a CSS hex
    // string (the web UI colours the dot itself).
    pub fn color_hex(self) -> &'static str {
        match self {
            Priority::High => "#dc4646",   // red
            Priority::Medium => "#e6a028", // amber
            Priority::Low => "#46aa5a",    // green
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
impl ThemeChoice {
    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
            ThemeChoice::System => "System",
        }
    }
}

// The interface language. English is the source language; French has
// a complete translation in the page. Saved with the other settings so
// the choice survives restarts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    English,
    French,
}

#[allow(dead_code)]
impl Language {
    pub fn label(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::French => "French",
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
    // Focus sessions finished today (a Pomodoro work session that ran
    // to the end). The date is YYYY-MM-DD; when it is not today the
    // count belongs to another day and reads as 0.
    #[serde(default)]
    pub focus_today_date: Option<String>,
    #[serde(default)]
    pub focus_today_count: u32,
    // English or French for the page's labels. Old settings files have
    // no such field, so they load in English.
    pub language: Language,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            default_priority: Priority::Medium,
            default_category: "Work".to_string(),
            default_sort: SortMode::Priority,
            confirm_delete: true,
            focus_today_date: None,
            focus_today_count: 0,
            language: Language::English,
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

// A file attached to a task: a photo, a document, anything the user
// picked. The file itself is copied into the attachments folder, so
// the task still opens it even if the original file is moved or
// deleted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    // The file name inside the attachments folder.
    pub stored_name: String,
    // The file name the user picked (shown in the app).
    pub original_name: String,
}

#[allow(dead_code)]
impl Attachment {
    pub fn new(stored_name: String, original_name: String) -> Self {
        Self {
            stored_name,
            original_name,
        }
    }

    // Is this an image? Only images get a thumbnail; other files are
    // shown by name. Decided by the file extension.
    pub fn is_image(&self) -> bool {
        let name = self.original_name.to_lowercase();
        name.ends_with(".png")
            || name.ends_with(".jpg")
            || name.ends_with(".jpeg")
            || name.ends_with(".gif")
            || name.ends_with(".webp")
            || name.ends_with(".bmp")
    }

    // The full path of the stored copy, if the data folder is known.
    pub fn stored_path(&self) -> Option<PathBuf> {
        attachments_dir().map(|dir| dir.join(&self.stored_name))
    }
}

// Where attachments live: <data dir>/todo-app/attachments/
// (on Linux that is ~/.local/share/todo-app/attachments/).
pub fn attachments_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("todo-app").join("attachments"))
}

// Copy a picked file into the attachments folder and return the
// Attachment that describes it. The stored name is made unique (a
// timestamp is added) so two files with the same name do not
// overwrite each other. Returns None when the file cannot be read
// or the data folder is not known.
pub fn store_attachment(source: &std::path::Path) -> Option<Attachment> {
    let dir = attachments_dir()?;
    store_attachment_in(source, &dir)
}

// The same, but with the folder given — used by the tests so they
// can use a temporary folder instead of the real data folder.
pub fn store_attachment_in(source: &std::path::Path, dir: &std::path::Path) -> Option<Attachment> {
    let original = source.file_name()?.to_string_lossy().to_string();
    let stem = source.file_stem()?.to_string_lossy().to_string();
    let ext = source.extension().map(|e| e.to_string_lossy().to_string());
    let _ = fs::create_dir_all(dir);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis();
    // A counter covers the unlikely case of two files stored in the
    // same millisecond with the same name.
    let mut n = 0;
    let stored = loop {
        let candidate = match (&ext, n) {
            (Some(e), 0) => format!("{stem}-{millis}.{e}"),
            (Some(e), _) => format!("{stem}-{millis}-{n}.{e}"),
            (None, 0) => format!("{stem}-{millis}"),
            (None, _) => format!("{stem}-{millis}-{n}"),
        };
        if !dir.join(&candidate).exists() {
            break candidate;
        }
        n += 1;
    };
    fs::copy(source, dir.join(&stored)).ok()?;
    Some(Attachment::new(stored, original))
}

// The three built-in categories. The user can also type a custom one.
#[allow(dead_code)]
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
// reminder, recurrence or sub-tasks, and a v3 file has no description
// or attachments, so the missing fields are filled in with their
// defaults instead of failing to load.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub title: String,
    #[serde(default)]
    pub done: bool,
    // Whether the task is in progress. A done task is never doing —
    // the status rules in `set_status` enforce that. Old files have
    // no such field, so they load with false.
    #[serde(default)]
    pub doing: bool,
    #[serde(default)]
    pub due: Option<NaiveDate>,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default = "default_category")]
    pub category: String,
    // A longer note about the task. Optional; empty means none.
    #[serde(default)]
    pub description: String,
    // Files attached to the task (photos, documents). Stored as
    // copies in the attachments folder.
    #[serde(default)]
    pub attachments: Vec<Attachment>,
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
    // The day the task was completed, as a local date. Set when the
    // task is ticked done, cleared when it is unticked. Tasks that
    // were completed before this field existed have None here — they
    // count toward no day in the streaks and stats.
    #[serde(default)]
    pub completed_at: Option<NaiveDate>,
    // How long the task takes, in minutes. None means "no estimate":
    // the task contributes nothing to the day's load. Old files have
    // no such field, so they load with None.
    #[serde(default)]
    pub estimate_minutes: Option<u32>,
    // Labels on the task, e.g. ["groceries", "sems"]. Old files have
    // no such field, so they load with an empty list.
    #[serde(default)]
    pub tags: Vec<String>,
    // Whether the task is filed away in the Archive. Only a done
    // task can be archived — the status rules in `set_status`
    // enforce that. Old files have no such field, so they load with
    // false.
    #[serde(default)]
    pub archived: bool,
}

#[allow(dead_code)]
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
            doing: false,
            due,
            priority,
            category,
            description: String::new(),
            attachments: Vec::new(),
            reminder,
            reminder_fired: false,
            recurrence,
            subtasks: Vec::new(),
            completed_at: None,
            estimate_minutes: None,
            tags: Vec::new(),
            archived: false,
        }
    }

    // Which column of the board this task belongs to: "todo",
    // "doing" or "done". Done wins over doing — a done task is
    // never doing (see `set_status`).
    pub fn status(&self) -> &'static str {
        if self.done {
            "done"
        } else if self.doing {
            "doing"
        } else {
            "todo"
        }
    }

    // Set the task's status, keeping the fields consistent — this is
    // the one place the rules live:
    // - done: not doing, and the completion date is kept (or stamped
    //   today when it has none);
    // - doing: not done, no completion date;
    // - to do: neither done nor doing, no completion date — and not
    //   archived either, because only a done task can be archived.
    pub fn set_status(&mut self, done: bool, doing: bool, today: NaiveDate) {
        if done {
            self.done = true;
            self.doing = false;
            if self.completed_at.is_none() {
                self.completed_at = Some(today);
            }
        } else {
            self.done = false;
            self.doing = doing;
            self.completed_at = None;
            self.archived = false;
        }
    }

    // Tick the task done (or back to not done), and stamp the day it
    // was completed. Unticking clears the stamp, so a task only ever
    // counts toward the day it was actually finished on. A done task
    // is never doing, and unticking cannot start it.
    pub fn toggle_done(&mut self, today: NaiveDate) {
        self.set_status(!self.done, false, today);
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
    // reminder moved forward the same way, sub-tasks reset to undone,
    // and no completion date (it has not been done yet). The
    // completed task itself is left as it is.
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
            // A fresh occurrence has not been started yet.
            doing: false,
            due: Some(next_due),
            priority: self.priority,
            category: self.category.clone(),
            description: self.description.clone(),
            // The next occurrence refers to the same stored files:
            // the copies in the attachments folder are shared, and
            // removing an attachment from one task never deletes the
            // file itself.
            attachments: self.attachments.clone(),
            reminder: next_reminder,
            reminder_fired: false,
            recurrence: self.recurrence,
            subtasks: self
                .subtasks
                .iter()
                .map(|s| SubTask::new(s.title.clone()))
                .collect(),
            // Not done yet, so no completion date.
            completed_at: None,
            // The next occurrence takes the same time as this one.
            estimate_minutes: self.estimate_minutes,
            // The next occurrence keeps the same labels.
            tags: self.tags.clone(),
            // A fresh occurrence is not filed away.
            archived: false,
        })
    }
}

// A reusable task shape: the fields of a task, saved on their own so
// the user can create a new task from them again and again. Stored in
// templates.json next to tasks.json. The name is the template's key —
// saving a template with a name that already exists overwrites it.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Template {
    pub name: String,
    pub title: String,
    pub description: String,
    pub priority: Priority,
    pub category: String,
    pub tags: Vec<String>,
    pub estimate_minutes: Option<u32>,
    // Sub-task titles, all not-done when a task is created from the
    // template.
    pub subtasks: Vec<String>,
    pub recurrence: Recurrence,
    // Days from today when a task is created from the template
    // (7 = due next week). None means "no due date".
    pub due_offset_days: Option<i64>,
}

#[allow(dead_code)]
impl Template {
    // Build a template from a task: the template keeps the task's
    // shape, and the due date becomes "N days from today" so the
    // template stays reusable. A task due in the past counts as due
    // today (an overdue template would create overdue tasks).
    pub fn from_task(name: String, task: &Task, today: NaiveDate) -> Self {
        let due_offset_days = task.due.map(|due| (due - today).num_days().max(0));
        Self {
            name,
            title: task.title.clone(),
            description: task.description.clone(),
            priority: task.priority,
            category: task.category.clone(),
            tags: normalize_tags(&task.tags),
            estimate_minutes: task.estimate_minutes,
            subtasks: task.subtasks.iter().map(|s| s.title.clone()).collect(),
            recurrence: task.recurrence,
            due_offset_days,
        }
    }

    // Check a template before it is stored: it needs a name, and the
    // estimate must be a positive amount of minutes, at most a day.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("Give the template a name.".to_string());
        }
        validate_estimate_minutes(self.estimate_minutes)
            .map_err(|_| "Estimate must be between 1 and 1440 minutes.".to_string())?;
        Ok(())
    }

    // Create a fresh task from this template. The due date is today
    // plus the offset (or none); the reminder is none; the task is
    // not done, not doing, and has no completion date or attachments.
    pub fn to_task(&self, today: NaiveDate) -> Task {
        let due = self
            .due_offset_days
            .and_then(|days| today.checked_add_days(chrono::Days::new(days.max(0) as u64)));
        let mut task = Task::new(
            self.title.clone(),
            due,
            self.priority,
            if self.category.trim().is_empty() {
                "Other".to_string()
            } else {
                self.category.trim().to_string()
            },
            None,
            self.recurrence,
        );
        task.description = self.description.clone();
        task.tags = normalize_tags(&self.tags);
        // A template saved by hand with a bad estimate still makes a
        // task — it just gets no estimate, instead of failing.
        task.estimate_minutes = validate_estimate_minutes(self.estimate_minutes).unwrap_or(None);
        task.subtasks = self
            .subtasks
            .iter()
            .map(|t| SubTask::new(t.clone()))
            .collect();
        task
    }
}

// Save a template: a template with the same name overwrites the one
// that is there (the name is the key); a new name appends it.
pub fn upsert_template(templates: &mut Vec<Template>, template: Template) {
    if let Some(existing) = templates.iter_mut().find(|t| t.name == template.name) {
        *existing = template;
    } else {
        templates.push(template);
    }
}

// Where the templates file lives: <data dir>/todo-app/templates.json
pub fn templates_path() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("todo-app").join("templates.json"))
}

// Load the templates. A missing or broken file just means "no
// templates yet".
pub fn load_templates() -> Vec<Template> {
    let Some(path) = templates_path() else {
        return Vec::new();
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&contents).unwrap_or_default()
}

// Write the templates to the JSON file.
pub fn save_templates(templates: &[Template]) {
    if let Some(path) = templates_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(templates) {
            let _ = fs::write(&path, json);
        }
    }
}

// The most tags a task may carry, and the longest a tag may be.
// Extra tags (or extra characters) are dropped, never an error.
pub const MAX_TAGS: usize = 10;
pub const MAX_TAG_LEN: usize = 30;

// Clean up tags before they are stored, the same way everywhere:
// trim, lowercase, drop a leading '#', keep only letters, digits,
// '-' and '_', drop empties and duplicates (first occurrence wins),
// at most 10 tags, each at most 30 characters. Never an error — a
// messy tag is tidied up, never rejected.
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in tags {
        let mut tag = raw.trim().to_lowercase();
        if let Some(stripped) = tag.strip_prefix('#') {
            tag = stripped.to_string();
        }
        let tag: String = tag
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let tag: String = tag.chars().take(MAX_TAG_LEN).collect();
        if tag.is_empty() || out.contains(&tag) {
            continue;
        }
        out.push(tag);
        if out.len() >= MAX_TAGS {
            break;
        }
    }
    out
}

// Check an estimate before it is stored: None means "no estimate",
// and a number must be a positive amount of minutes, at most a full
// day (1440). Anything else is rejected, so a bad value can never be
// saved on a task.
pub fn validate_estimate_minutes(value: Option<u32>) -> Result<Option<u32>, ()> {
    match value {
        None => Ok(None),
        Some(minutes) if (1..=1440).contains(&minutes) => Ok(Some(minutes)),
        Some(_) => Err(()),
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
        let json =
            r#"[{"title": "Buy milk", "done": false}, {"title": "Call Sara", "done": true}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].title, "Buy milk");
        assert!(!tasks[0].done);
        assert_eq!(tasks[0].due, None);
        assert_eq!(tasks[0].priority, Priority::Medium);
        assert_eq!(tasks[0].category, "Other");
        assert_eq!(tasks[0].description, "");
        assert!(tasks[0].attachments.is_empty());
        assert_eq!(tasks[0].reminder, None);
        assert!(!tasks[0].reminder_fired);
        assert_eq!(tasks[0].recurrence, Recurrence::None);
        assert!(tasks[0].subtasks.is_empty());
        // A v1 file has no completion date either.
        assert_eq!(tasks[0].completed_at, None);
        // And no time estimate either.
        assert_eq!(tasks[0].estimate_minutes, None);
        // And no tags either.
        assert!(tasks[0].tags.is_empty());
        // And not archived either.
        assert!(!tasks[0].archived);
        assert!(!tasks[1].archived);
        assert!(tasks[1].done);
        // And neither of them is doing.
        assert!(!tasks[0].doing);
        assert!(!tasks[1].doing);
    }

    // A file saved by v2 has due dates, priorities and categories but
    // no reminder, recurrence or sub-tasks. Those get their defaults.
    #[test]
    fn v2_file_still_loads() {
        let json = r#"[{"title": "Pay rent", "done": false, "due": "2026-12-01", "priority": "High", "category": "Personal"}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(
            tasks[0].due,
            Some(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap())
        );
        assert_eq!(tasks[0].priority, Priority::High);
        assert_eq!(tasks[0].category, "Personal");
        assert_eq!(tasks[0].description, "");
        assert!(tasks[0].attachments.is_empty());
        assert_eq!(tasks[0].reminder, None);
        assert_eq!(tasks[0].recurrence, Recurrence::None);
        assert!(tasks[0].subtasks.is_empty());
    }

    // A file saved by v3 has a description and attachments. One
    // saved by v1/v2 has neither — those get their defaults, and a
    // description round-trips when it is there.
    #[test]
    fn description_and_attachment_defaults() {
        let json = r#"[{"title": "Old task", "done": false}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks[0].description, "");
        assert!(tasks[0].attachments.is_empty());

        let json = r#"[{"title": "New task", "done": false, "description": "Bring the charger", "attachments": [{"stored_name": "photo-123.jpg", "original_name": "photo.jpg"}]}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks[0].description, "Bring the charger");
        assert_eq!(tasks[0].attachments.len(), 1);
        assert_eq!(tasks[0].attachments[0].original_name, "photo.jpg");
        assert_eq!(tasks[0].attachments[0].stored_name, "photo-123.jpg");
        // The round trip keeps both fields.
        let back: Vec<Task> =
            serde_json::from_str(&serde_json::to_string(&tasks).unwrap()).unwrap();
        assert_eq!(back[0].description, "Bring the charger");
        assert_eq!(back[0].attachments.len(), 1);
    }

    #[test]
    fn attachment_is_image() {
        let image = Attachment::new("a-1.jpg".to_string(), "Photo.JPG".to_string());
        assert!(image.is_image());
        let png = Attachment::new("b-2.png".to_string(), "scan.png".to_string());
        assert!(png.is_image());
        let doc = Attachment::new("c-3.pdf".to_string(), "notes.pdf".to_string());
        assert!(!doc.is_image());
        let plain = Attachment::new("d-4".to_string(), "README".to_string());
        assert!(!plain.is_image());
    }

    #[test]
    fn store_attachment_copies_the_file() {
        // A temporary folder stands in for the real attachments folder.
        let dir = std::env::temp_dir().join("todo-app-test-attachments");
        let _ = std::fs::remove_dir_all(&dir);
        let source = dir.join("source.txt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&source, "hello").unwrap();

        let stored = store_attachment_in(&source, &dir).unwrap();
        assert_eq!(stored.original_name, "source.txt");
        // The copy is in the folder, under a different (unique) name.
        assert_ne!(stored.stored_name, "source.txt");
        assert_eq!(
            std::fs::read_to_string(dir.join(&stored.stored_name)).unwrap(),
            "hello"
        );
        // Storing the same file again gives another, different name —
        // the first copy is not overwritten.
        let stored_again = store_attachment_in(&source, &dir).unwrap();
        assert_ne!(stored.stored_name, stored_again.stored_name);
        assert_eq!(
            std::fs::read_to_string(dir.join(&stored_again.stored_name)).unwrap(),
            "hello"
        );
        let _ = std::fs::remove_dir_all(&dir);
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
        task.description = "Use the green can".to_string();
        task.attachments.push(Attachment::new(
            "can-1.jpg".to_string(),
            "can.jpg".to_string(),
        ));

        let next = task.next_occurrence(today).unwrap();
        assert!(!next.done);
        assert_eq!(next.title, "Water the plants");
        // The description and the attachments carry over to the next
        // occurrence (the stored files are shared).
        assert_eq!(next.description, "Use the green can");
        assert_eq!(next.attachments.len(), 1);
        assert_eq!(next.attachments[0].original_name, "can.jpg");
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
    fn completed_at_round_trips() {
        // A task saved without the field loads with no completion date.
        let tasks: Vec<Task> =
            serde_json::from_str(r#"[{"title": "Old task", "done": true}]"#).unwrap();
        assert_eq!(tasks[0].completed_at, None);

        // One saved with the field keeps it through a round trip.
        let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let json = r#"[{"title": "Done task", "done": true, "completed_at": "2026-12-01"}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks[0].completed_at, Some(day));
        let back: Vec<Task> =
            serde_json::from_str(&serde_json::to_string(&tasks).unwrap()).unwrap();
        assert_eq!(back[0].completed_at, Some(day));
    }

    #[test]
    fn toggle_done_stamps_and_clears_completed_at() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let mut task = Task::new(
            "Buy milk".to_string(),
            None,
            Priority::Low,
            "Personal".to_string(),
            None,
            Recurrence::None,
        );
        assert!(!task.done);
        assert_eq!(task.completed_at, None);
        // Ticking it done stamps today.
        task.toggle_done(today);
        assert!(task.done);
        assert_eq!(task.completed_at, Some(today));
        // Unticking clears the stamp again.
        task.toggle_done(today);
        assert!(!task.done);
        assert_eq!(task.completed_at, None);
    }

    #[test]
    fn next_occurrence_clears_completed_at() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mut task = Task::new(
            "Water the plants".to_string(),
            Some(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()),
            Priority::Low,
            "Personal".to_string(),
            None,
            Recurrence::Daily,
        );
        // The completed task is stamped today.
        task.toggle_done(today);
        assert_eq!(task.completed_at, Some(today));
        // Its next occurrence starts fresh: not done, no stamp.
        let next = task.next_occurrence(today).unwrap();
        assert!(!next.done);
        assert_eq!(next.completed_at, None);
        // And the completed task keeps its stamp.
        assert_eq!(task.completed_at, Some(today));
    }

    #[test]
    fn doing_defaults_false() {
        // A file saved before the board existed has no `doing`
        // field: it loads as not doing, in the To do column.
        let tasks: Vec<Task> =
            serde_json::from_str(r#"[{"title": "Old task", "done": false}]"#).unwrap();
        assert!(!tasks[0].doing);
        assert_eq!(tasks[0].status(), "todo");

        // A fresh task is not doing either, and it round-trips.
        let task = Task::new(
            "New task".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        assert!(!task.doing);
        let back: Vec<Task> =
            serde_json::from_str(&serde_json::to_string(&vec![task]).unwrap()).unwrap();
        assert!(!back[0].doing);
        assert_eq!(back[0].status(), "todo");
    }

    #[test]
    fn toggle_done_clears_doing() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let mut task = Task::new(
            "Started task".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        task.doing = true;
        assert_eq!(task.status(), "doing");
        // Ticking a doing task done clears the doing flag and stamps it.
        task.toggle_done(today);
        assert!(task.done);
        assert!(!task.doing);
        assert_eq!(task.completed_at, Some(today));
        assert_eq!(task.status(), "done");
        // Unticking leaves it to do, still not doing.
        task.toggle_done(today);
        assert!(!task.done);
        assert!(!task.doing);
        assert_eq!(task.completed_at, None);
        assert_eq!(task.status(), "todo");
    }

    #[test]
    fn set_status_rules() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let mut task = Task::new(
            "Any task".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        // Doing: not done, no completion date.
        task.set_status(false, true, today);
        assert!(!task.done);
        assert!(task.doing);
        assert_eq!(task.completed_at, None);
        assert_eq!(task.status(), "doing");
        // Done wins over doing: a done task is never doing, and it is
        // stamped with today.
        task.set_status(true, true, today);
        assert!(task.done);
        assert!(!task.doing);
        assert_eq!(task.completed_at, Some(today));
        assert_eq!(task.status(), "done");
        // Back to to do: nothing set.
        task.set_status(false, false, today);
        assert!(!task.done);
        assert!(!task.doing);
        assert_eq!(task.completed_at, None);
        assert_eq!(task.status(), "todo");
        // A done task keeps the completion date it already has.
        let old_day = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        task.completed_at = Some(old_day);
        task.set_status(true, false, today);
        assert_eq!(task.completed_at, Some(old_day));
    }

    #[test]
    fn next_occurrence_starts_not_doing() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mut task = Task::new(
            "Water the plants".to_string(),
            Some(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()),
            Priority::Low,
            "Personal".to_string(),
            None,
            Recurrence::Daily,
        );
        // The started task's next occurrence has not been started yet.
        task.doing = true;
        let next = task.next_occurrence(today).unwrap();
        assert!(!next.doing);
        assert_eq!(next.status(), "todo");
        // The started task itself keeps its doing flag.
        assert!(task.doing);
    }

    #[test]
    fn estimate_round_trips() {
        // A file saved before estimates existed loads with no estimate.
        let tasks: Vec<Task> =
            serde_json::from_str(r#"[{"title": "Old task", "done": false}]"#).unwrap();
        assert_eq!(tasks[0].estimate_minutes, None);

        // One saved with an estimate keeps it through a round trip.
        let json = r#"[{"title": "Timed task", "done": false, "estimate_minutes": 45}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks[0].estimate_minutes, Some(45));
        let back: Vec<Task> =
            serde_json::from_str(&serde_json::to_string(&tasks).unwrap()).unwrap();
        assert_eq!(back[0].estimate_minutes, Some(45));

        // A fresh task has no estimate.
        let task = Task::new(
            "New task".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        assert_eq!(task.estimate_minutes, None);
    }

    #[test]
    fn estimate_validation() {
        // No estimate is fine, and so is any positive amount of
        // minutes up to a full day.
        assert_eq!(validate_estimate_minutes(None).unwrap(), None);
        assert_eq!(validate_estimate_minutes(Some(1)).unwrap(), Some(1));
        assert_eq!(validate_estimate_minutes(Some(30)).unwrap(), Some(30));
        assert_eq!(validate_estimate_minutes(Some(1440)).unwrap(), Some(1440));
        // Zero minutes and more than a day are rejected.
        assert!(validate_estimate_minutes(Some(0)).is_err());
        assert!(validate_estimate_minutes(Some(1441)).is_err());
    }

    #[test]
    fn next_occurrence_carries_estimate() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mut task = Task::new(
            "Water the plants".to_string(),
            Some(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()),
            Priority::Low,
            "Personal".to_string(),
            None,
            Recurrence::Daily,
        );
        // A recurring task takes the same time each time.
        task.estimate_minutes = Some(45);
        let next = task.next_occurrence(today).unwrap();
        assert_eq!(next.estimate_minutes, Some(45));
        // And one with no estimate stays that way.
        task.estimate_minutes = None;
        let next = task.next_occurrence(today).unwrap();
        assert_eq!(next.estimate_minutes, None);
    }

    #[test]
    fn tags_round_trip() {
        // A file saved before tags existed loads with an empty list.
        let tasks: Vec<Task> =
            serde_json::from_str(r#"[{"title": "Old task", "done": false}]"#).unwrap();
        assert!(tasks[0].tags.is_empty());

        // One saved with tags keeps them through a round trip.
        let json = r#"[{"title": "Tagged task", "done": false, "tags": ["groceries", "sems"]}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert_eq!(tasks[0].tags, vec!["groceries", "sems"]);
        let back: Vec<Task> =
            serde_json::from_str(&serde_json::to_string(&tasks).unwrap()).unwrap();
        assert_eq!(back[0].tags, vec!["groceries", "sems"]);

        // A fresh task has no tags.
        let task = Task::new(
            "New task".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        assert!(task.tags.is_empty());
    }

    #[test]
    fn tags_normalise() {
        let norm =
            |tags: &[&str]| normalize_tags(&tags.iter().map(|t| t.to_string()).collect::<Vec<_>>());
        // Trim, lowercase, drop a leading '#', drop duplicates.
        assert_eq!(
            norm(&[" Groceries ", "#URGENT", "groceries", "#", "", "  "]),
            vec!["groceries", "urgent"]
        );
        // Only letters, digits, '-' and '_' survive.
        assert_eq!(
            norm(&["a-b_c", "café!", "to do", "a/b"]),
            vec!["a-b_c", "café", "todo", "ab"]
        );
        // A tag longer than 30 characters is cut down, not rejected.
        let long = "x".repeat(35);
        assert_eq!(norm(&[&long]), vec!["x".repeat(30)]);
        // Nothing left after cleaning means no tag at all.
        assert!(norm(&["###", "!!!"]).is_empty());
    }

    #[test]
    fn tags_cap_at_ten() {
        let many: Vec<String> = (0..12).map(|i| format!("tag{i}")).collect();
        let normed = normalize_tags(&many);
        assert_eq!(normed.len(), 10);
        assert_eq!(normed[0], "tag0");
        assert_eq!(normed[9], "tag9");
    }

    #[test]
    fn next_occurrence_carries_tags() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mut task = Task::new(
            "Water the plants".to_string(),
            Some(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()),
            Priority::Low,
            "Personal".to_string(),
            None,
            Recurrence::Daily,
        );
        // A recurring task keeps its labels.
        task.tags = vec!["home".to_string(), "plants".to_string()];
        let next = task.next_occurrence(today).unwrap();
        assert_eq!(next.tags, vec!["home", "plants"]);
        // And one with no tags stays that way.
        task.tags = Vec::new();
        let next = task.next_occurrence(today).unwrap();
        assert!(next.tags.is_empty());
    }

    #[test]
    fn archived_defaults_false() {
        // A file saved before the archive existed has no `archived`
        // field: it loads as not archived.
        let tasks: Vec<Task> =
            serde_json::from_str(r#"[{"title": "Old task", "done": true}]"#).unwrap();
        assert!(!tasks[0].archived);

        // A fresh task is not archived either, and it round-trips.
        let task = Task::new(
            "New task".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        assert!(!task.archived);
        let back: Vec<Task> =
            serde_json::from_str(&serde_json::to_string(&vec![task]).unwrap()).unwrap();
        assert!(!back[0].archived);

        // One saved with the flag keeps it through a round trip,
        // with its completion date.
        let json = r#"[{"title": "Archived task", "done": true, "archived": true, "completed_at": "2026-12-01"}]"#;
        let tasks: Vec<Task> = serde_json::from_str(json).unwrap();
        assert!(tasks[0].archived);
        assert_eq!(
            tasks[0].completed_at,
            Some(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap())
        );
    }

    #[test]
    fn archive_and_restore_keeps_completed_at() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let old_day = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let mut task = Task::new(
            "Done task".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        // Finished a few days ago, then filed away.
        task.set_status(true, false, today);
        task.completed_at = Some(old_day);
        task.archived = true;
        assert!(task.done);
        assert!(task.archived);
        assert_eq!(task.completed_at, Some(old_day));
        // Restoring it brings it back done, with the completion
        // date it already had — not re-stamped as today.
        task.set_status(true, false, today);
        task.archived = false;
        assert!(task.done);
        assert!(!task.archived);
        assert_eq!(task.completed_at, Some(old_day));
    }

    #[test]
    fn archive_not_done_is_ignored() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let mut task = Task::new(
            "Open task".to_string(),
            None,
            Priority::Medium,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        // Archiving a task that is not done is ignored: going back
        // to to do clears the flag.
        task.archived = true;
        task.set_status(false, false, today);
        assert!(!task.done);
        assert!(!task.archived);
        // The same on the way back: unticking an archived done task
        // clears the flag along with the completion date.
        task.set_status(true, false, today);
        task.archived = true;
        assert!(task.done);
        assert!(task.archived);
        task.toggle_done(today);
        assert!(!task.done);
        assert!(!task.archived);
        assert_eq!(task.completed_at, None);
    }

    #[test]
    fn next_occurrence_starts_not_archived() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let mut task = Task::new(
            "Water the plants".to_string(),
            Some(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()),
            Priority::Low,
            "Personal".to_string(),
            None,
            Recurrence::Daily,
        );
        // The archived task's next occurrence is not filed away.
        task.set_status(true, false, today);
        task.archived = true;
        let next = task.next_occurrence(today).unwrap();
        assert!(!next.archived);
        assert_eq!(next.status(), "todo");
        // The archived task itself stays archived.
        assert!(task.archived);
    }

    #[test]
    fn template_round_trips() {
        // A template saved with all fields keeps them through a round trip.
        let json = r#"[{"name": "Weekly review", "title": "Weekly review", "description": "Look back at the week", "priority": "Medium", "category": "Work", "tags": ["review"], "estimate_minutes": 30, "subtasks": ["Wins", "Blockers"], "recurrence": "None", "due_offset_days": 7}]"#;
        let templates: Vec<Template> = serde_json::from_str(json).unwrap();
        assert_eq!(templates.len(), 1);
        let t = &templates[0];
        assert_eq!(t.name, "Weekly review");
        assert_eq!(t.title, "Weekly review");
        assert_eq!(t.description, "Look back at the week");
        assert_eq!(t.priority, Priority::Medium);
        assert_eq!(t.category, "Work");
        assert_eq!(t.tags, vec!["review"]);
        assert_eq!(t.estimate_minutes, Some(30));
        assert_eq!(t.subtasks, vec!["Wins", "Blockers"]);
        assert_eq!(t.recurrence, Recurrence::None);
        assert_eq!(t.due_offset_days, Some(7));
        let back: Vec<Template> =
            serde_json::from_str(&serde_json::to_string(&templates).unwrap()).unwrap();
        assert_eq!(back[0].name, "Weekly review");
        assert_eq!(back[0].subtasks, vec!["Wins", "Blockers"]);
        assert_eq!(back[0].due_offset_days, Some(7));

        // A partial template loads with defaults for the missing fields.
        let templates: Vec<Template> = serde_json::from_str(r#"[{"name": "Bare"}]"#).unwrap();
        assert_eq!(templates[0].title, "");
        assert_eq!(templates[0].priority, Priority::Medium);
        assert!(templates[0].tags.is_empty());
        assert_eq!(templates[0].estimate_minutes, None);
        assert_eq!(templates[0].due_offset_days, None);
    }

    #[test]
    fn template_to_task() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let template = Template {
            name: "Weekly review".to_string(),
            title: "Weekly review".to_string(),
            description: "Look back".to_string(),
            priority: Priority::High,
            category: "Work".to_string(),
            tags: vec!["review".to_string(), " #URGENT ".to_string()],
            estimate_minutes: Some(30),
            subtasks: vec!["Wins".to_string(), "Blockers".to_string()],
            recurrence: Recurrence::Weekly,
            due_offset_days: Some(7),
        };
        let task = template.to_task(today);
        assert_eq!(task.title, "Weekly review");
        assert_eq!(task.description, "Look back");
        assert_eq!(task.priority, Priority::High);
        assert_eq!(task.category, "Work");
        // Tags are cleaned up on the way in.
        assert_eq!(task.tags, vec!["review", "urgent"]);
        assert_eq!(task.estimate_minutes, Some(30));
        // Sub-tasks carry over as titles, all not done.
        assert_eq!(task.subtasks.len(), 2);
        assert_eq!(task.subtasks[0].title, "Wins");
        assert!(!task.subtasks[0].done);
        assert_eq!(task.subtasks[1].title, "Blockers");
        assert!(!task.subtasks[1].done);
        assert_eq!(task.recurrence, Recurrence::Weekly);
        // Due today + 7 days.
        assert_eq!(
            task.due,
            Some(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap())
        );
        // A fresh task: not done, not doing, no reminder, no stamp.
        assert!(!task.done);
        assert!(!task.doing);
        assert_eq!(task.reminder, None);
        assert_eq!(task.completed_at, None);
        assert!(task.attachments.is_empty());
    }

    #[test]
    fn template_to_task_no_offset() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let template = Template {
            name: "Quick note".to_string(),
            title: "Quick note".to_string(),
            ..Template::default()
        };
        let task = template.to_task(today);
        assert_eq!(task.due, None);
        // An empty category becomes "Other", like a new task.
        assert_eq!(task.category, "Other");
        assert_eq!(task.priority, Priority::Medium);
        assert!(task.subtasks.is_empty());
    }

    #[test]
    fn template_from_task() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let mut task = Task::new(
            "Prepare the deck".to_string(),
            Some(NaiveDate::from_ymd_opt(2026, 12, 4).unwrap()),
            Priority::High,
            "Work".to_string(),
            None,
            Recurrence::None,
        );
        task.description = "Slides".to_string();
        task.estimate_minutes = Some(45);
        task.tags = vec!["SEMS".to_string()];
        task.subtasks.push(SubTask::new("Outline".to_string()));
        task.subtasks.push(SubTask::new("Rehearse".to_string()));
        task.subtasks[0].done = true; // done-ness does not carry over

        let template = Template::from_task(task.title.clone(), &task, today);
        assert_eq!(template.name, "Prepare the deck");
        assert_eq!(template.title, "Prepare the deck");
        assert_eq!(template.description, "Slides");
        assert_eq!(template.estimate_minutes, Some(45));
        assert_eq!(template.tags, vec!["sems"]); // cleaned up
                                                 // Sub-tasks become titles only.
        assert_eq!(template.subtasks, vec!["Outline", "Rehearse"]);
        // Due in 3 days from today.
        assert_eq!(template.due_offset_days, Some(3));

        // A task with no due date makes a template with no offset.
        let task = Task::new(
            "No due".to_string(),
            None,
            Priority::Low,
            "Personal".to_string(),
            None,
            Recurrence::None,
        );
        let template = Template::from_task(task.title.clone(), &task, today);
        assert_eq!(template.due_offset_days, None);

        // A task due in the past counts as due today.
        let task = Task::new(
            "Overdue".to_string(),
            Some(NaiveDate::from_ymd_opt(2026, 11, 28).unwrap()),
            Priority::Low,
            "Personal".to_string(),
            None,
            Recurrence::None,
        );
        let template = Template::from_task(task.title.clone(), &task, today);
        assert_eq!(template.due_offset_days, Some(0));
    }

    #[test]
    fn template_upsert_replaces_by_name() {
        let mut list: Vec<Template> = Vec::new();
        let a = Template {
            name: "A".to_string(),
            title: "First".to_string(),
            ..Template::default()
        };
        upsert_template(&mut list, a);
        assert_eq!(list.len(), 1);
        let b = Template {
            name: "B".to_string(),
            title: "Second".to_string(),
            ..Template::default()
        };
        upsert_template(&mut list, b);
        assert_eq!(list.len(), 2);
        // Same name overwrites in place — no duplicate, order kept.
        let a2 = Template {
            name: "A".to_string(),
            title: "First, revised".to_string(),
            ..Template::default()
        };
        upsert_template(&mut list, a2);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "First, revised");
        assert_eq!(list[1].name, "B");
    }

    #[test]
    fn template_validate() {
        let ok = Template {
            name: "Weekly review".to_string(),
            estimate_minutes: Some(30),
            ..Template::default()
        };
        assert!(ok.validate().is_ok());
        // A template with no name is rejected.
        let no_name = Template {
            name: "   ".to_string(),
            ..Template::default()
        };
        assert!(no_name.validate().is_err());
        // A bad estimate is rejected.
        let bad_est = Template {
            name: "Bad".to_string(),
            estimate_minutes: Some(0),
            ..Template::default()
        };
        assert!(bad_est.validate().is_err());
        let bad_est = Template {
            name: "Bad".to_string(),
            estimate_minutes: Some(1441),
            ..Template::default()
        };
        assert!(bad_est.validate().is_err());
        // No estimate is fine.
        let no_est = Template {
            name: "No estimate".to_string(),
            ..Template::default()
        };
        assert!(no_est.validate().is_ok());
    }

    #[test]
    fn settings_defaults() {
        let s = Settings::default();
        assert_eq!(s.theme, ThemeChoice::System);
        assert_eq!(s.default_priority, Priority::Medium);
        assert_eq!(s.default_category, "Work");
        assert_eq!(s.default_sort, SortMode::Priority);
        assert!(s.confirm_delete);
        assert_eq!(s.focus_today_date, None);
        assert_eq!(s.focus_today_count, 0);
        assert_eq!(s.language, Language::English);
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
        assert_eq!(s.language, Language::English);
        // The language loads when the file has one.
        let fr = Settings::from_json(r#"{"language": "French"}"#);
        assert_eq!(fr.language, Language::French);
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
        s.focus_today_date = Some("2026-12-02".to_string());
        s.focus_today_count = 3;
        s.language = Language::French;
        let back = Settings::from_json(&s.to_json());
        assert_eq!(back, s);
    }
}
