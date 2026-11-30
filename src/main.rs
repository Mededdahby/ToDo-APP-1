// A small desktop to-do app built with egui (via eframe).
//
// How it works:
// - `TodoApp` holds the list of tasks and the text currently typed
//   into the "new task" input box.
// - Every time the list changes (add / toggle / delete / clear), the
//   tasks are saved to a JSON file, so they are still there next
//   time the app starts.
// - Tasks are stored at: <data dir>/todo-app/tasks.json
//   (on Linux that is ~/.local/share/todo-app/tasks.json).

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

// One task: a title and whether it is done.
// `Serialize` / `Deserialize` let serde_json turn a `Task` into JSON
// and back again.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Task {
    title: String,
    done: bool,
}

impl Task {
    fn new(title: String) -> Self {
        Self { title, done: false }
    }
}

// The whole application state.
struct TodoApp {
    tasks: Vec<Task>,
    input: String, // text currently typed in the "new task" box
}

impl Default for TodoApp {
    fn default() -> Self {
        Self::new()
    }
}

impl TodoApp {
    fn new() -> Self {
        Self {
            tasks: load_tasks(),
            input: String::new(),
        }
    }

    // Add the text from the input box as a new task (if it is not empty).
    fn add_task(&mut self) {
        let title = self.input.trim().to_string();
        if title.is_empty() {
            return;
        }
        self.tasks.push(Task::new(title));
        self.input.clear();
        self.save_tasks();
    }

    // Write the current task list to the JSON file.
    fn save_tasks(&self) {
        if let Some(path) = tasks_path() {
            // Make sure the folder exists, e.g. ~/.local/share/todo-app/
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            // If writing fails we just ignore it: the app keeps working,
            // the tasks just won't be saved this time.
            if let Ok(json) = serde_json::to_string_pretty(&self.tasks) {
                let _ = fs::write(&path, json);
            }
        }
    }
}

// Where the tasks file lives: <data dir>/todo-app/tasks.json
fn tasks_path() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("todo-app").join("tasks.json"))
}

// Load the task list from the JSON file.
// A missing or broken file just means "start with an empty list".
fn load_tasks() -> Vec<Task> {
    let Some(path) = tasks_path() else {
        return Vec::new();
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&contents).unwrap_or_default()
}

// This is where egui draws the window, once per frame.
// eframe creates the window and hands us a `Ui` to draw into.
impl eframe::App for TodoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.heading("To Do");
        ui.add_space(8.0);

        // --- New-task row: text input + Add button ---
        ui.horizontal(|ui| {
            // `singleline` is a one-line text box.
            // `lost_focus` + Enter key means "the user pressed Enter".
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.input)
                    .hint_text("New task...")
                    .desired_width(f32::INFINITY),
            );
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.add_task();
            }
            if ui.button("Add").clicked() {
                self.add_task();
            }
        });

        ui.separator();

        // --- The task list ---
        // We cannot delete from `self.tasks` while looping over it,
        // so we remember which row to delete and do it after the loop.
        let mut changed = false;
        let mut to_delete: Option<usize> = None;

        if self.tasks.is_empty() {
            ui.label("No tasks yet — add one above.");
        }

        for (index, task) in self.tasks.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                // The checkbox toggles `task.done`.
                if ui.checkbox(&mut task.done, "").changed() {
                    changed = true;
                }
                // Done tasks are shown dimmed and crossed out.
                if task.done {
                    ui.label(egui::RichText::new(&task.title).strikethrough().weak());
                } else {
                    ui.label(&task.title);
                }
                if ui.button("Delete").clicked() {
                    to_delete = Some(index);
                }
            });
        }

        if let Some(index) = to_delete {
            self.tasks.remove(index);
            changed = true;
        }
        // Toggling a checkbox changed a task, so save the list.
        if changed {
            self.save_tasks();
        }

        ui.separator();

        // --- Bottom row: counter + clear completed ---
        let remaining = self.tasks.iter().filter(|t| !t.done).count();
        let any_done = self.tasks.iter().any(|t| t.done);

        ui.horizontal(|ui| {
            ui.label(format!("{} remaining", remaining));
            // The button is greyed out when there is nothing to clear.
            if ui
                .add_enabled(any_done, egui::Button::new("Clear completed"))
                .clicked()
            {
                self.tasks.retain(|t| !t.done);
                self.save_tasks();
            }
        });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([420.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "To Do",
        options,
        Box::new(|_cc| Ok(Box::new(TodoApp::default()))),
    )
}
