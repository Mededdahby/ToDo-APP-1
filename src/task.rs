// The data model for the to-do app: one task, plus loading and saving
// the list to a JSON file.
//
// This file has no window code in it — the window itself is drawn in
// `main.rs`. Keeping the model separate makes both files easier to read.

use std::fs;
use std::path::PathBuf;

use chrono::NaiveDate;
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

// The three built-in categories. The user can also type a custom one.
pub const DEFAULT_CATEGORIES: [&str; 3] = ["Work", "Personal", "Other"];

// What a task gets as its category when the file does not say
// (that is what happens with tasks saved by v1 of the app).
fn default_category() -> String {
    "Other".to_string()
}

// One task.
//
// The `#[serde(default)]` on the new fields is what makes old v1 files
// still load: a v1 file only has `title` and `done`, so the missing
// fields are filled in with their defaults (no due date, Medium
// priority, category "Other") instead of failing to load.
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
}

impl Task {
    pub fn new(title: String, due: Option<NaiveDate>, priority: Priority, category: String) -> Self {
        Self {
            title,
            done: false,
            due,
            priority,
            category,
        }
    }

    // Is this task overdue? A task is overdue when it has a due date
    // in the past and it is not done yet.
    pub fn is_overdue(&self, today: NaiveDate) -> bool {
        !self.done && self.due.map_or(false, |due| due < today)
    }
}

// Today's date (local time), used for the header and for "overdue".
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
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
        assert!(tasks[1].done);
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
}
