// A desktop to-do app in Rust, built with egui (via eframe).
//
// v3 adds: reminders (desktop notifications), recurring tasks,
// drag-to-reorder (Manual sort mode), and sub-tasks.
//
// The code is split in two files:
// - `task.rs` — the data model (Task, Priority, Recurrence, SubTask)
//   and loading/saving.
// - `main.rs` — this file: the app state and the window itself.

mod task;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use task::{
    export_tasks, load_settings, load_tasks, now, parse_due_date, parse_reminder, save_settings,
    save_tasks, tasks_path, today, Priority, Recurrence, Settings, SortMode, SubTask, Task,
    ThemeChoice, DEFAULT_CATEGORIES,
};

// Which tasks the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    All,
    Active,
    Done,
}

// SortMode lives in `task.rs` now: it is part of the settings, so the
// model owns it.

// How often the app checks for due reminders.
const REMINDER_CHECK_EVERY: Duration = Duration::from_secs(30);

// The whole application state.
struct TodoApp {
    tasks: Vec<Task>,
    settings: Settings,

    // --- the "new task" form ---
    input: String,              // title being typed
    new_due: String,            // due date being typed ("YYYY-MM-DD" or empty)
    new_priority: Priority,     // priority picked for the new task
    new_category: String,       // "Work", "Personal", "Other" or "Custom..."
    custom_category: String,    // typed when "Custom..." is picked
    new_reminder: String,       // reminder being typed ("YYYY-MM-DD HH:MM" or empty)
    new_recurrence: Recurrence, // recurrence picked for the new task
    date_error: bool,           // the due-date text was not a valid date
    reminder_error: bool,       // the reminder text was not a valid date+time

    // --- list controls ---
    filter: Filter,
    search: String,
    category_filter: String, // "All" or one category
    sort: SortMode,

    // --- editing: which task (by index) is being edited ---
    editing: Option<usize>,
    edit_text: String,

    // --- per-task text fields, keyed by task index ---
    // (Cleared whenever tasks are added, deleted or reordered, so a
    // stored text never ends up attached to the wrong task.)
    remind_inputs: HashMap<usize, String>,
    remind_error_task: Option<usize>, // the task whose reminder text is invalid
    subtask_inputs: HashMap<usize, String>,

    // --- drag-to-reorder ---
    dragging: Option<usize>, // the task (by index) currently being dragged

    // --- settings / about dialogs ---
    settings_open: bool,
    about_open: bool,
    // --- delete confirmation ---
    // (index, title): the title is kept so a stale index — the list
    // changed while the dialog was open — is caught, not deleted.
    pending_delete: Option<(usize, String)>,
    clear_all_confirm: bool,
    // Feedback shown in Settings after an export ("Exported to ...").
    export_message: Option<String>,

    // --- reminders ---
    last_reminder_check: Instant,
}

impl Default for TodoApp {
    fn default() -> Self {
        Self::new()
    }
}

impl TodoApp {
    fn new() -> Self {
        // Settings are loaded first: the form and the sort order
        // start from the saved defaults.
        let settings = load_settings();
        let new_priority = settings.default_priority;
        let new_category = settings.default_category.clone();
        let sort = settings.default_sort;
        Self {
            tasks: load_tasks(),
            settings,
            input: String::new(),
            new_due: String::new(),
            new_priority,
            new_category,
            custom_category: String::new(),
            new_reminder: String::new(),
            new_recurrence: Recurrence::None,
            date_error: false,
            reminder_error: false,
            filter: Filter::All,
            search: String::new(),
            category_filter: "All".to_string(),
            sort,
            editing: None,
            edit_text: String::new(),
            remind_inputs: HashMap::new(),
            remind_error_task: None,
            subtask_inputs: HashMap::new(),
            dragging: None,
            settings_open: false,
            about_open: false,
            pending_delete: None,
            clear_all_confirm: false,
            export_message: None,
            last_reminder_check: Instant::now(),
        }
    }

    fn save_tasks(&self) {
        save_tasks(&self.tasks);
    }

    fn save_settings(&self) {
        save_settings(&self.settings);
    }

    // Drop the per-task text fields. Called after any change that
    // moves tasks around, so no stored text points at the wrong task.
    fn clear_per_task_inputs(&mut self) {
        self.remind_inputs.clear();
        self.remind_error_task = None;
        self.subtask_inputs.clear();
    }

    // The category the new task gets: the picked one, or the typed
    // custom one (falling back to "Other" when it is empty).
    fn chosen_category(&self) -> String {
        let picked = if self.new_category == "Custom..." {
            let custom = self.custom_category.trim();
            if custom.is_empty() {
                "Other".to_string()
            } else {
                custom.to_string()
            }
        } else {
            self.new_category.clone()
        };
        // An empty default category (e.g. cleared in Settings) also
        // means "Other" — a task should never end up uncategorised.
        if picked.trim().is_empty() {
            "Other".to_string()
        } else {
            picked
        }
    }

    // Add the task from the form. Does nothing when the title is empty;
    // on a bad due date or reminder it just sets the matching error
    // flag so the UI can show a hint.
    fn add_task(&mut self) {
        let title = self.input.trim().to_string();
        if title.is_empty() {
            return;
        }
        let due = match parse_due_date(&self.new_due) {
            Ok(due) => due,
            Err(()) => {
                self.date_error = true;
                return;
            }
        };
        let reminder = match parse_reminder(&self.new_reminder) {
            Ok(reminder) => reminder,
            Err(()) => {
                self.reminder_error = true;
                return;
            }
        };
        self.date_error = false;
        self.reminder_error = false;
        self.tasks.push(Task::new(
            title,
            due,
            self.new_priority,
            self.chosen_category(),
            reminder,
            self.new_recurrence,
        ));
        // Clear the title, the date and the reminder; keep priority,
        // category and recurrence so adding several similar tasks in
        // a row is quick.
        self.input.clear();
        self.new_due.clear();
        self.new_reminder.clear();
        self.clear_per_task_inputs();
        self.save_tasks();
    }

    // Finish editing a task: `save == true` stores the new title
    // (unless it is empty, then editing just stays open),
    // `save == false` (Cancel / Escape) throws the edit away.
    fn finish_edit(&mut self, save: bool) {
        if save {
            let title = self.edit_text.trim().to_string();
            if title.is_empty() {
                return; // keep editing: a task needs a title
            }
            if let Some(index) = self.editing {
                self.tasks[index].title = title;
            }
            self.editing = None;
            self.save_tasks();
        } else {
            self.editing = None;
        }
    }

    // Send a desktop notification for every reminder that has come
    // due since the last check. A reminder fires once: it is marked
    // as fired so it is not sent again. Done tasks never fire.
    // Notifications only work while the app is open.
    fn fire_due_reminders(&mut self) {
        let current = now();
        let mut changed = false;
        for task in &mut self.tasks {
            if task.done || task.reminder_fired {
                continue;
            }
            let Some(reminder) = task.reminder else {
                continue;
            };
            if reminder > current {
                continue;
            }
            let body = match task.due {
                Some(due) => format!("{} — due {due}", task.title),
                None => task.title.clone(),
            };
            let _ = notify_rust::Notification::new()
                .summary("To Do — reminder")
                .body(&body)
                .show();
            task.reminder_fired = true;
            changed = true;
        }
        if changed {
            self.save_tasks();
        }
    }

    // All categories used by current tasks, sorted, without duplicates.
    fn categories(&self) -> Vec<String> {
        let mut cats: Vec<String> = self.tasks.iter().map(|t| t.category.clone()).collect();
        cats.sort();
        cats.dedup();
        cats
    }

    // The tasks to show, as indices into `self.tasks`, in display order:
    // filtered by tab / search / category, then sorted.
    //
    // We sort indices (not the tasks themselves) so that editing and
    // deleting by index always point at the right task — except in
    // Manual mode, where the stored order *is* the display order and
    // dragging is what changes it.
    fn visible_indices(&self) -> Vec<usize> {
        let search = self.search.trim().to_lowercase();
        let mut indices: Vec<usize> = self
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| match self.filter {
                Filter::All => true,
                Filter::Active => !t.done,
                Filter::Done => t.done,
            })
            .filter(|(_, t)| search.is_empty() || t.title.to_lowercase().contains(&search))
            .filter(|(_, t)| self.category_filter == "All" || t.category == self.category_filter)
            .map(|(i, _)| i)
            .collect();

        // Stable sort: tasks that tie keep the order they were added in.
        match self.sort {
            SortMode::Priority => {
                indices.sort_by_key(|&i| self.tasks[i].priority.rank());
            }
            SortMode::DueDate => {
                indices.sort_by(|&a, &b| match (self.tasks[a].due, self.tasks[b].due) {
                    // Both have a date: earliest first.
                    (Some(x), Some(y)) => x.cmp(&y),
                    // A dated task comes before an undated one.
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    // Neither has a date: keep their order.
                    (None, None) => std::cmp::Ordering::Equal,
                });
            }
            SortMode::Manual => {
                // Stored order already is the display order.
            }
        }
        indices
    }

    // Move the dragged task to where the pointer was released.
    // `visible` is the display order and `rects` holds each visible
    // card's rectangle, both from the frame the drag ended in.
    // The drop target is the first card (other than the dragged one)
    // whose middle is below the pointer; dropping below every card
    // puts the task after the last visible one.
    fn drop_dragged(&mut self, dragged: usize, pointer_y: f32, visible: &[usize], rects: &[(usize, egui::Rect)]) {
        // The other visible tasks, in display order.
        let others: Vec<usize> = visible.iter().copied().filter(|&i| i != dragged).collect();
        if others.is_empty() {
            return;
        }
        // Which task should come right after the dropped one?
        let mut insert_before: Option<usize> = None;
        for &i in &others {
            if let Some((_, rect)) = rects.iter().find(|(idx, _)| *idx == i) {
                if pointer_y < rect.center().y {
                    insert_before = Some(i);
                    break;
                }
            }
        }
        // The last visible task, for the "dropped below everything" case.
        let last_visible = *others.last().unwrap();

        let task = self.tasks.remove(dragged);
        // Positions in `self.tasks` shift by one after the removal for
        // every task that was stored after the dragged one.
        let shifted = |pos: usize| if pos > dragged { pos - 1 } else { pos };
        let insert_at = match insert_before {
            Some(target) => shifted(target),
            None => shifted(last_visible) + 1,
        };
        // Dropping a task exactly where it already is just puts it
        // back in the same place, which is harmless.
        self.tasks.insert(insert_at, task);
        // Dropping switches to Manual sort, so the new order sticks
        // instead of being re-sorted on the next frame.
        self.sort = SortMode::Manual;
        self.clear_per_task_inputs();
        self.save_tasks();
    }

    // The "Delete this task?" confirmation window. The window itself
    // only records what the user picked; the removal happens here,
    // after it, so nothing is deleted while the window is being drawn.
    fn show_delete_confirm_window(&mut self, ctx: &egui::Context) {
        let Some((index, title)) = self.pending_delete.clone() else {
            return;
        };
        let mut confirmed = false;
        let mut cancelled = false;
        let mut open = true;
        egui::Window::new("Delete task?")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(format!("Delete \"{title}\"?"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Delete").clicked() {
                        confirmed = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancelled = true;
                    }
                });
            });
        if confirmed {
            // Only delete if the task is still there and still the
            // same one: the list may have changed while the dialog
            // was open.
            if index < self.tasks.len() && self.tasks[index].title == title {
                self.tasks.remove(index);
                if self.editing == Some(index) {
                    self.editing = None;
                }
                self.clear_per_task_inputs();
                self.save_tasks();
            }
            self.pending_delete = None;
        } else if cancelled || !open {
            self.pending_delete = None;
        }
    }

    // The "Clear all tasks?" confirmation window. Clearing all always
    // asks, whatever the confirm-before-delete setting says.
    fn show_clear_all_window(&mut self, ctx: &egui::Context) {
        if !self.clear_all_confirm {
            return;
        }
        let mut confirmed = false;
        let mut cancelled = false;
        let mut open = true;
        egui::Window::new("Clear all tasks?")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label("This deletes every task. There is no undo.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Clear all").clicked() {
                        confirmed = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancelled = true;
                    }
                });
            });
        if confirmed {
            self.tasks.clear();
            self.editing = None;
            self.pending_delete = None;
            self.clear_per_task_inputs();
            self.save_tasks();
        }
        if confirmed || cancelled || !open {
            self.clear_all_confirm = false;
        }
    }

    // The Settings window. Changes save as soon as they are made, so
    // there is no separate "Save" button to forget.
    fn show_settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = true;
        let mut changed = false;
        egui::Window::new("Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(430.0)
            .show(ctx, |ui| {
                ui.heading("Appearance");
                ui.horizontal(|ui| {
                    ui.label("Theme:");
                    if ui
                        .radio_value(
                            &mut self.settings.theme,
                            ThemeChoice::Light,
                            ThemeChoice::Light.label(),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .radio_value(
                            &mut self.settings.theme,
                            ThemeChoice::Dark,
                            ThemeChoice::Dark.label(),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .radio_value(
                            &mut self.settings.theme,
                            ThemeChoice::System,
                            ThemeChoice::System.label(),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });
                ui.add_space(8.0);
                ui.separator();

                ui.heading("New tasks");
                ui.horizontal(|ui| {
                    ui.label("Default priority:");
                    egui::ComboBox::from_id_salt("settings_default_priority")
                        .selected_text(self.settings.default_priority.label())
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut self.settings.default_priority,
                                    Priority::High,
                                    "High",
                                )
                                .changed()
                            {
                                changed = true;
                                self.new_priority = self.settings.default_priority;
                            }
                            if ui
                                .selectable_value(
                                    &mut self.settings.default_priority,
                                    Priority::Medium,
                                    "Medium",
                                )
                                .changed()
                            {
                                changed = true;
                                self.new_priority = self.settings.default_priority;
                            }
                            if ui
                                .selectable_value(
                                    &mut self.settings.default_priority,
                                    Priority::Low,
                                    "Low",
                                )
                                .changed()
                            {
                                changed = true;
                                self.new_priority = self.settings.default_priority;
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Default category:");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.settings.default_category)
                                .hint_text("Work")
                                .desired_width(120.0),
                        )
                        .changed()
                    {
                        changed = true;
                        self.new_category = self.settings.default_category.clone();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Default sort:");
                    egui::ComboBox::from_id_salt("settings_default_sort")
                        .selected_text(self.settings.default_sort.label())
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_value(
                                    &mut self.settings.default_sort,
                                    SortMode::Priority,
                                    "Priority (High first)",
                                )
                                .changed()
                            {
                                changed = true;
                                self.sort = self.settings.default_sort;
                            }
                            if ui
                                .selectable_value(
                                    &mut self.settings.default_sort,
                                    SortMode::DueDate,
                                    "Due date (earliest first)",
                                )
                                .changed()
                            {
                                changed = true;
                                self.sort = self.settings.default_sort;
                            }
                            if ui
                                .selectable_value(
                                    &mut self.settings.default_sort,
                                    SortMode::Manual,
                                    "Manual (drag to reorder)",
                                )
                                .changed()
                            {
                                changed = true;
                                self.sort = self.settings.default_sort;
                            }
                        });
                });
                ui.add_space(8.0);
                ui.separator();

                ui.heading("Deleting");
                if ui
                    .checkbox(&mut self.settings.confirm_delete, "Ask before deleting a task")
                    .changed()
                {
                    changed = true;
                }
                ui.add_space(8.0);
                ui.separator();

                ui.heading("Data");
                match tasks_path() {
                    Some(path) => {
                        ui.label(format!("Tasks are saved in: {}", path.display()));
                    }
                    None => {
                        ui.label("Tasks file location unavailable.");
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Export tasks as JSON").clicked() {
                        match export_tasks(&self.tasks) {
                            Some(path) => {
                                self.export_message =
                                    Some(format!("Exported to {}", path.display()));
                            }
                            None => {
                                self.export_message = Some("Export failed.".to_string());
                            }
                        }
                    }
                    if ui.button("Clear all tasks").clicked() {
                        self.clear_all_confirm = true;
                    }
                });
                if let Some(message) = &self.export_message {
                    ui.label(egui::RichText::new(message).small().weak());
                }
            });
        if changed {
            self.save_settings();
        }
        if !open {
            self.settings_open = false;
            // A fresh export message is only shown while Settings is open.
            self.export_message = None;
        }
    }

    // The About window: name, version, what it is, who made it.
    fn show_about_window(&mut self, ctx: &egui::Context) {
        if !self.about_open {
            return;
        }
        let mut open = true;
        egui::Window::new("About")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("To Do");
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.add_space(4.0);
                ui.label("A small desktop to-do app.");
                ui.label("Built with Rust and egui.");
                ui.label("By Youness Eddahby");
                ui.add_space(4.0);
                ui.hyperlink_to(
                    "github.com/younesseddahby/ToDo-APP",
                    "https://github.com/younesseddahby/ToDo-APP",
                );
            });
        if !open {
            self.about_open = false;
        }
    }
}

// This is where egui draws the window, once per frame.
impl eframe::App for TodoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Apply the saved theme every frame, so changing it in
        // Settings takes effect at once. "System" follows the OS:
        // egui reads that from the windowing system itself.
        let theme = match self.settings.theme {
            ThemeChoice::Light => egui::ThemePreference::Light,
            ThemeChoice::Dark => egui::ThemePreference::Dark,
            ThemeChoice::System => egui::ThemePreference::System,
        };
        ui.ctx().set_theme(theme);

        let today = today();

        // Wake up every 30 seconds so reminders can fire while the
        // app is open, even when nothing else is happening.
        ui.ctx().request_repaint_after(REMINDER_CHECK_EVERY);
        if self.last_reminder_check.elapsed() >= REMINDER_CHECK_EVERY {
            self.last_reminder_check = Instant::now();
            self.fire_due_reminders();
        }

        // If the category filter points at a category that no longer
        // exists (its last task was deleted), fall back to "All".
        if self.category_filter != "All" && !self.categories().contains(&self.category_filter) {
            self.category_filter = "All".to_string();
        }

        // ---------- Top bar: title on the left, date, Settings and
        // About on the right ----------
        ui.horizontal(|ui| {
            ui.heading("To Do");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("About").clicked() {
                    self.about_open = true;
                }
                if ui.button("Settings").clicked() {
                    self.settings_open = true;
                }
                ui.label(egui::RichText::new(today.format("%A, %d %B %Y").to_string()).weak());
            });
        });
        ui.add_space(6.0);
        ui.separator();

        // ---------- New-task form ----------
        ui.add_space(6.0);
        // The Add button is laid out first, from the right edge: a
        // text field that asks for all the remaining width would
        // otherwise push the button off the edge of the window.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Add").clicked() {
                    self.add_task();
                }
            });
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.input)
                    .hint_text("New task...")
                    .desired_width(f32::INFINITY),
            );
            // Enter adds the task, like the Add button does.
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.add_task();
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Due:");
            let due_response = ui.add(
                egui::TextEdit::singleline(&mut self.new_due)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(95.0),
            );
            // Typing a new date clears the old error message.
            if due_response.changed() {
                self.date_error = false;
            }

            ui.label("Priority:");
            egui::ComboBox::from_id_salt("new_priority")
                .selected_text(self.new_priority.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.new_priority, Priority::High, "High");
                    ui.selectable_value(&mut self.new_priority, Priority::Medium, "Medium");
                    ui.selectable_value(&mut self.new_priority, Priority::Low, "Low");
                });

            ui.label("Category:");
            egui::ComboBox::from_id_salt("new_category")
                .selected_text(if self.new_category == "Custom..." {
                    format!("Custom: {}", self.custom_category)
                } else {
                    self.new_category.clone()
                })
                .show_ui(ui, |ui| {
                    for cat in DEFAULT_CATEGORIES {
                        ui.selectable_value(&mut self.new_category, cat.to_string(), cat);
                    }
                    ui.selectable_value(&mut self.new_category, "Custom...".to_string(), "Custom...");
                });
            if self.new_category == "Custom..." {
                ui.add(
                    egui::TextEdit::singleline(&mut self.custom_category)
                        .hint_text("Category name")
                        .desired_width(100.0),
                );
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Remind:");
            let remind_response = ui.add(
                egui::TextEdit::singleline(&mut self.new_reminder)
                    .hint_text("YYYY-MM-DD HH:MM")
                    .desired_width(130.0),
            );
            if remind_response.changed() {
                self.reminder_error = false;
            }

            ui.label("Repeat:");
            egui::ComboBox::from_id_salt("new_recurrence")
                .selected_text(self.new_recurrence.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.new_recurrence, Recurrence::None, "None");
                    ui.selectable_value(&mut self.new_recurrence, Recurrence::Daily, "Daily");
                    ui.selectable_value(&mut self.new_recurrence, Recurrence::Weekly, "Weekly");
                    ui.selectable_value(&mut self.new_recurrence, Recurrence::Monthly, "Monthly");
                });
        });

        if self.date_error {
            ui.colored_label(
                egui::Color32::from_rgb(220, 70, 70),
                "Due date must look like YYYY-MM-DD — or leave it empty.",
            );
        }
        if self.reminder_error {
            ui.colored_label(
                egui::Color32::from_rgb(220, 70, 70),
                "Reminder must look like YYYY-MM-DD HH:MM — or leave it empty.",
            );
        }

        ui.add_space(6.0);
        ui.separator();

        // ---------- Filter tabs + search ----------
        ui.add_space(6.0);
        let total = self.tasks.len();
        let active = self.tasks.iter().filter(|t| !t.done).count();
        let done_count = total - active;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(self.filter == Filter::All, format!("All ({total})"))
                .clicked()
            {
                self.filter = Filter::All;
            }
            if ui
                .selectable_label(self.filter == Filter::Active, format!("Active ({active})"))
                .clicked()
            {
                self.filter = Filter::Active;
            }
            if ui
                .selectable_label(self.filter == Filter::Done, format!("Done ({done_count})"))
                .clicked()
            {
                self.filter = Filter::Done;
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search...")
                    .desired_width(f32::INFINITY),
            );
        });

        // ---------- Sort + category filter ----------
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Sort by:");
            egui::ComboBox::from_id_salt("sort_by")
                .selected_text(self.sort.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.sort, SortMode::Priority, "Priority (High first)");
                    ui.selectable_value(&mut self.sort, SortMode::DueDate, "Due date (earliest first)");
                    ui.selectable_value(&mut self.sort, SortMode::Manual, "Manual (drag to reorder)");
                });

            ui.label("Category:");
            let mut cats = vec!["All".to_string()];
            cats.extend(self.categories());
            egui::ComboBox::from_id_salt("category_filter")
                .selected_text(self.category_filter.clone())
                .show_ui(ui, |ui| {
                    for cat in &cats {
                        ui.selectable_value(&mut self.category_filter, cat.clone(), cat);
                    }
                });
        });
        if self.sort != SortMode::Manual {
            ui.label(
                egui::RichText::new("Tip: drag a task by its grip (the lines on the left) to reorder it — that switches the sort to Manual.")
                    .small()
                    .weak(),
            );
        }

        ui.add_space(6.0);
        ui.separator();

        // ---------- The task list ----------
        // We cannot delete from `self.tasks` while looping over it, and
        // we cannot save while a task is borrowed for drawing, so the
        // loop only records what to do — the changes happen below it.
        let visible = self.visible_indices();
        let mut changed = false;
        let mut to_delete: Option<usize> = None;
        let mut edit_save = false;
        let mut edit_cancel = false;
        // A recurring task ticked done this frame: its next occurrence
        // is created after the loop.
        let mut just_completed: Option<usize> = None;
        // Drag-to-reorder: the card rectangles, recorded as they are
        // drawn, so the drop target can be worked out from the pointer.
        let mut card_rects: Vec<(usize, egui::Rect)> = Vec::new();
        let mut drag_started: Option<usize> = None;
        let mut drag_stopped: Option<usize> = None;
        // A sub-task deleted from its card this frame.
        let mut subtask_to_delete: Option<(usize, usize)> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            if visible.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    if self.tasks.is_empty() {
                        ui.heading("No tasks yet");
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Add your first one above.").weak());
                    } else {
                        ui.label("Nothing matches the current filter.");
                    }
                });
            }

            for index in &visible {
                let index = *index;
                let overdue = self.tasks[index].is_overdue(today);

                // Colours that follow the theme: the hardcoded dark
                // reds and blues would look wrong in light mode.
                let dark = ui.visuals().dark_mode;
                let (card_fill, card_stroke) = if self.dragging == Some(index) {
                    (
                        ui.visuals().faint_bg_color,
                        egui::Stroke::new(
                            2.0,
                            if dark {
                                egui::Color32::from_rgb(120, 160, 230)
                            } else {
                                egui::Color32::from_rgb(70, 120, 210)
                            },
                        ),
                    )
                } else if overdue {
                    (
                        if dark {
                            egui::Color32::from_rgb(72, 34, 34)
                        } else {
                            egui::Color32::from_rgb(255, 232, 232)
                        },
                        egui::Stroke::new(
                            1.0,
                            if dark {
                                egui::Color32::from_rgb(200, 80, 80)
                            } else {
                                egui::Color32::from_rgb(210, 70, 70)
                            },
                        ),
                    )
                } else {
                    (
                        ui.visuals().faint_bg_color,
                        ui.visuals().widgets.noninteractive.bg_stroke,
                    )
                };

                let frame_response = egui::Frame::default()
                    .fill(card_fill)
                    .stroke(card_stroke)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        // Row 1: drag grip, checkbox, priority dot,
                        // title (or the edit field when this task is
                        // being edited), and the Edit / Delete buttons
                        // at the right-hand end.
                        //
                        // The buttons are laid out first, from the
                        // right edge: that is what keeps them visible.
                        // Before this, the title and the controls on
                        // the left were laid out first and could take
                        // all the width, pushing the buttons off the
                        // edge of the window — even in fullscreen.
                        // Now the buttons keep their space and the
                        // title wraps in whatever is left.
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.editing == Some(index) {
                                        // Cancel first: in a
                                        // right-to-left layout the
                                        // first widget sits furthest
                                        // right, so this reads
                                        // "Save  Cancel" left to right.
                                        if ui.small_button("Cancel").clicked() {
                                            edit_cancel = true;
                                        }
                                        if ui.small_button("Save").clicked() {
                                            edit_save = true;
                                        }
                                    } else {
                                        // Delete first, for the same
                                        // reason: this reads
                                        // "Edit  Delete" left to right.
                                        if ui.small_button("Delete").clicked() {
                                            if self.settings.confirm_delete {
                                                self.pending_delete = Some((
                                                    index,
                                                    self.tasks[index].title.clone(),
                                                ));
                                            } else {
                                                to_delete = Some(index);
                                            }
                                        }
                                        if ui.small_button("Edit").clicked() {
                                            self.editing = Some(index);
                                            self.edit_text = self.tasks[index].title.clone();
                                        }
                                    }
                                },
                            );

                            // The drag grip: three short lines drawn
                            // with the painter. Dragging it reorders
                            // the task (see the drop handling below).
                            let (grip_rect, grip_response) = ui.allocate_exact_size(
                                egui::vec2(14.0, 20.0),
                                egui::Sense::drag(),
                            );
                            let grip_response = grip_response
                                .on_hover_and_drag_cursor(egui::CursorIcon::Grab);
                            let painter = ui.painter();
                            for i in 0..3 {
                                let y = grip_rect.top() + 5.0 + i as f32 * 5.0;
                                painter.line_segment(
                                    [
                                        egui::pos2(grip_rect.left() + 2.0, y),
                                        egui::pos2(grip_rect.right() - 2.0, y),
                                    ],
                                    egui::Stroke::new(1.5, ui.visuals().weak_text_color()),
                                );
                            }
                            if grip_response.drag_started() {
                                drag_started = Some(index);
                            }
                            if grip_response.drag_stopped() {
                                drag_stopped = Some(index);
                            }

                            if ui.checkbox(&mut self.tasks[index].done, "").changed() {
                                changed = true;
                                // A recurring task ticked done spawns
                                // its next occurrence (below the loop).
                                if self.tasks[index].done
                                    && self.tasks[index].recurrence != Recurrence::None
                                {
                                    just_completed = Some(index);
                                }
                            }

                            // The coloured priority dot.
                            let (dot_rect, _) = ui.allocate_exact_size(
                                egui::vec2(10.0, 10.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().circle_filled(
                                dot_rect.center(),
                                5.0,
                                self.tasks[index].priority.color(),
                            );

                            if self.editing == Some(index) {
                                let response = ui.add(
                                    egui::TextEdit::singleline(&mut self.edit_text)
                                        .desired_width(f32::INFINITY),
                                );
                                // Enter saves, Escape cancels.
                                if response.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    edit_save = true;
                                }
                                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                    edit_cancel = true;
                                }
                            } else {
                                // Done tasks are shown dimmed and crossed out.
                                if self.tasks[index].done {
                                    ui.label(
                                        egui::RichText::new(&self.tasks[index].title)
                                            .strikethrough()
                                            .weak(),
                                    );
                                } else {
                                    ui.label(&self.tasks[index].title);
                                }
                            }
                        });

                        // Row 2: category chip, due date and priority
                        // picker. It wraps: on a narrow window the
                        // controls flow onto a second line instead of
                        // running off the edge. (Edit / Delete moved
                        // up to row 1.)
                        ui.horizontal_wrapped(|ui| {
                            // The category chip: a small rounded tag,
                            // in a shade that fits the current theme.
                            let chip_fill = if dark {
                                egui::Color32::from_rgb(58, 68, 92)
                            } else {
                                egui::Color32::from_rgb(222, 230, 242)
                            };
                            egui::Frame::default()
                                .fill(chip_fill)
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(&self.tasks[index].category)
                                            .small()
                                            .strong(),
                                    );
                                });

                            // Due date: red when overdue, amber when due
                            // today, dimmed otherwise.
                            if let Some(due) = self.tasks[index].due {
                                if overdue {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(240, 90, 90),
                                        format!("Overdue · {due}"),
                                    );
                                } else if due == today {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(230, 160, 40),
                                        "Due today",
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new(format!("Due {due}")).weak(),
                                    );
                                }
                            }

                            ui.label("Priority:");
                            let mut prio_changed = false;
                            egui::ComboBox::from_id_salt(format!("task_priority_{index}"))
                                .selected_text(self.tasks[index].priority.label())
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut self.tasks[index].priority,
                                            Priority::High,
                                            "High",
                                        )
                                        .changed()
                                    {
                                        prio_changed = true;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut self.tasks[index].priority,
                                            Priority::Medium,
                                            "Medium",
                                        )
                                        .changed()
                                    {
                                        prio_changed = true;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut self.tasks[index].priority,
                                            Priority::Low,
                                            "Low",
                                        )
                                        .changed()
                                    {
                                        prio_changed = true;
                                    }
                                });
                            if prio_changed {
                                changed = true;
                            }
                        });

                        // Row 3: reminder + recurrence. It wraps, like
                        // row 2, so nothing runs off the edge.
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Remind:");
                            // The field starts with the task's current
                            // reminder, or empty when there is none.
                            if !self.remind_inputs.contains_key(&index) {
                                let initial = self.tasks[index]
                                    .reminder
                                    .map(|r| r.format("%Y-%m-%d %H:%M").to_string())
                                    .unwrap_or_default();
                                self.remind_inputs.insert(index, initial);
                            }
                            ui.add(
                                egui::TextEdit::singleline(
                                    self.remind_inputs.get_mut(&index).unwrap(),
                                )
                                .hint_text("YYYY-MM-DD HH:MM")
                                .desired_width(130.0),
                            );
                            if ui.small_button("Set").clicked() {
                                let text = self
                                    .remind_inputs
                                    .get(&index)
                                    .cloned()
                                    .unwrap_or_default();
                                match parse_reminder(&text) {
                                    Ok(reminder) => {
                                        self.tasks[index].reminder = reminder;
                                        self.tasks[index].reminder_fired = false;
                                        self.remind_error_task = None;
                                        changed = true;
                                    }
                                    Err(()) => {
                                        self.remind_error_task = Some(index);
                                    }
                                }
                            }
                            if self.tasks[index].reminder.is_some()
                                && ui.small_button("Clear").clicked()
                            {
                                self.tasks[index].reminder = None;
                                self.tasks[index].reminder_fired = false;
                                self.remind_inputs.insert(index, String::new());
                                self.remind_error_task = None;
                                changed = true;
                            }

                            ui.label("Repeat:");
                            let mut recur_changed = false;
                            egui::ComboBox::from_id_salt(format!("task_recurrence_{index}"))
                                .selected_text(self.tasks[index].recurrence.label())
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_value(
                                            &mut self.tasks[index].recurrence,
                                            Recurrence::None,
                                            "None",
                                        )
                                        .changed()
                                    {
                                        recur_changed = true;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut self.tasks[index].recurrence,
                                            Recurrence::Daily,
                                            "Daily",
                                        )
                                        .changed()
                                    {
                                        recur_changed = true;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut self.tasks[index].recurrence,
                                            Recurrence::Weekly,
                                            "Weekly",
                                        )
                                        .changed()
                                    {
                                        recur_changed = true;
                                    }
                                    if ui
                                        .selectable_value(
                                            &mut self.tasks[index].recurrence,
                                            Recurrence::Monthly,
                                            "Monthly",
                                        )
                                        .changed()
                                    {
                                        recur_changed = true;
                                    }
                                });
                            if recur_changed {
                                changed = true;
                            }
                        });
                        if self.remind_error_task == Some(index) {
                            ui.colored_label(
                                egui::Color32::from_rgb(220, 70, 70),
                                "Reminder must look like YYYY-MM-DD HH:MM — or leave it empty.",
                            );
                        }
                        // A reminder that already fired, or one still
                        // waiting, shown as a quiet note.
                        if let Some(reminder) = self.tasks[index].reminder {
                            if self.tasks[index].reminder_fired {
                                ui.label(
                                    egui::RichText::new(format!("Reminder sent · {reminder}"))
                                        .small()
                                        .weak(),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(format!("Reminds {reminder}"))
                                        .small()
                                        .weak(),
                                );
                            }
                        }

                        // Row 4: sub-tasks.
                        let (sub_done, sub_total) = self.tasks[index].subtask_progress();
                        if sub_total > 0 {
                            ui.label(format!("Sub-tasks: {sub_done}/{sub_total}"));
                        }
                        for sub_index in 0..self.tasks[index].subtasks.len() {
                            // The delete button first, from the right
                            // edge, so a long sub-task title cannot
                            // push it off the card.
                            ui.horizontal(|ui| {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.small_button("×").clicked() {
                                            subtask_to_delete = Some((index, sub_index));
                                        }
                                    },
                                );
                                if ui
                                    .checkbox(
                                        &mut self.tasks[index].subtasks[sub_index].done,
                                        "",
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                                if self.tasks[index].subtasks[sub_index].done {
                                    ui.label(
                                        egui::RichText::new(
                                            &self.tasks[index].subtasks[sub_index].title,
                                        )
                                        .strikethrough()
                                        .weak(),
                                    );
                                } else {
                                    ui.label(&self.tasks[index].subtasks[sub_index].title);
                                }
                            });
                        }
                        // The Add button is laid out first, from the
                        // right edge: the text field asks for all the
                        // remaining width and would otherwise push the
                        // button off the card.
                        ui.horizontal(|ui| {
                            let mut add_clicked = false;
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Add").clicked() {
                                        add_clicked = true;
                                    }
                                },
                            );
                            if !self.subtask_inputs.contains_key(&index) {
                                self.subtask_inputs.insert(index, String::new());
                            }
                            let response = ui.add(
                                egui::TextEdit::singleline(
                                    self.subtask_inputs.get_mut(&index).unwrap(),
                                )
                                .hint_text("Add a sub-task...")
                                .desired_width(f32::INFINITY),
                            );
                            let enter_pressed = response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if add_clicked || enter_pressed {
                                let text = self
                                    .subtask_inputs
                                    .get(&index)
                                    .map(|s| s.trim().to_string())
                                    .unwrap_or_default();
                                if !text.is_empty() {
                                    self.tasks[index].subtasks.push(SubTask::new(text));
                                    self.subtask_inputs.get_mut(&index).map(|s| s.clear());
                                    changed = true;
                                }
                            }
                        });
                    });
                card_rects.push((index, frame_response.response.rect));
                ui.add_space(6.0);
            }
        });

        // --- Apply the changes the loop recorded ---
        if edit_save {
            self.finish_edit(true);
        }
        if edit_cancel {
            self.finish_edit(false);
        }
        if let Some((index, sub_index)) = subtask_to_delete {
            self.tasks[index].subtasks.remove(sub_index);
            changed = true;
        }
        if let Some(index) = to_delete {
            self.tasks.remove(index);
            // The deleted task may have been the one being edited.
            if self.editing == Some(index) {
                self.editing = None;
            }
            self.clear_per_task_inputs();
            changed = true;
        }
        // A recurring task ticked done: create its next occurrence.
        // The completed task stays done.
        if let Some(index) = just_completed {
            if index < self.tasks.len() {
                if let Some(next) = self.tasks[index].next_occurrence(today) {
                    self.tasks.push(next);
                    self.clear_per_task_inputs();
                    changed = true;
                }
            }
        }
        // Drag-to-reorder: a drag that started marks the card; a drag
        // that ended moves the task to where the pointer was released.
        if let Some(index) = drag_started {
            self.dragging = Some(index);
        }
        if let Some(dragged) = drag_stopped {
            self.dragging = None;
            if let Some(pointer_y) = ui.input(|i| i.pointer.interact_pos()).map(|p| p.y) {
                self.drop_dragged(dragged, pointer_y, &visible, &card_rects);
            }
        }
        if changed {
            self.save_tasks();
        }

        ui.separator();

        // ---------- Bottom row: counter + clear completed ----------
        // Counts are computed here, after the list, so they include
        // any checkbox toggled during this frame.
        let remaining = self.tasks.iter().filter(|t| !t.done).count();
        let done_count = self.tasks.len() - remaining;
        let any_done = done_count > 0;

        // The Clear button is laid out first, from the right edge,
        // so it can never be pushed off the window.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The button is greyed out when there is nothing to clear.
                if ui
                    .add_enabled(any_done, egui::Button::new("Clear completed"))
                    .clicked()
                {
                    self.tasks.retain(|t| !t.done);
                    self.editing = None;
                    self.clear_per_task_inputs();
                    self.save_tasks();
                }
            });
            ui.label(format!("{remaining} remaining · {done_count} done"));
        });

        // ---------- Dialogs: delete confirmation, clear-all, Settings, About ----------
        self.show_delete_confirm_window(ui.ctx());
        self.show_clear_all_window(ui.ctx());
        self.show_settings_window(ui.ctx());
        self.show_about_window(ui.ctx());
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([620.0, 700.0]),
        ..Default::default()
    };
    eframe::run_native(
        "To Do",
        options,
        Box::new(|_cc| Ok(Box::new(TodoApp::default()))),
    )
}
