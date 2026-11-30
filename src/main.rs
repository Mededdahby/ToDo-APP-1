// A desktop to-do app in Rust, built with egui (via eframe).
//
// v2 adds: editing tasks, due dates, priorities, filters + search,
// categories, sorting, and a polished card-based UI.
//
// The code is split in two files:
// - `task.rs` — the data model (Task, Priority) and loading/saving.
// - `main.rs` — this file: the app state and the window itself.

mod task;

use task::{load_tasks, parse_due_date, save_tasks, today, Priority, Task, DEFAULT_CATEGORIES};

// Which tasks the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    All,
    Active,
    Done,
}

// How the list is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SortMode {
    #[default]
    Priority,
    DueDate,
}

// The whole application state.
struct TodoApp {
    tasks: Vec<Task>,

    // --- the "new task" form ---
    input: String,           // title being typed
    new_due: String,         // due date being typed ("YYYY-MM-DD" or empty)
    new_priority: Priority,  // priority picked for the new task
    new_category: String,    // "Work", "Personal", "Other" or "Custom..."
    custom_category: String, // typed when "Custom..." is picked
    date_error: bool,        // the due-date text was not a valid date

    // --- list controls ---
    filter: Filter,
    search: String,
    category_filter: String, // "All" or one category
    sort: SortMode,

    // --- editing: which task (by index) is being edited ---
    editing: Option<usize>,
    edit_text: String,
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
            new_due: String::new(),
            new_priority: Priority::Medium,
            new_category: "Work".to_string(),
            custom_category: String::new(),
            date_error: false,
            filter: Filter::All,
            search: String::new(),
            category_filter: "All".to_string(),
            sort: SortMode::Priority,
            editing: None,
            edit_text: String::new(),
        }
    }

    fn save_tasks(&self) {
        save_tasks(&self.tasks);
    }

    // The category the new task gets: the picked one, or the typed
    // custom one (falling back to "Other" when it is empty).
    fn chosen_category(&self) -> String {
        if self.new_category == "Custom..." {
            let custom = self.custom_category.trim();
            if custom.is_empty() {
                "Other".to_string()
            } else {
                custom.to_string()
            }
        } else {
            self.new_category.clone()
        }
    }

    // Add the task from the form. Does nothing when the title is empty;
    // on a bad due date it just sets `date_error` so the UI can show
    // a hint.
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
        self.date_error = false;
        self.tasks.push(Task::new(
            title,
            due,
            self.new_priority,
            self.chosen_category(),
        ));
        // Clear the title and the date; keep priority and category so
        // adding several similar tasks in a row is quick.
        self.input.clear();
        self.new_due.clear();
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
    // deleting by index always point at the right task.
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
        }
        indices
    }
}

// This is where egui draws the window, once per frame.
impl eframe::App for TodoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let today = today();

        // If the category filter points at a category that no longer
        // exists (its last task was deleted), fall back to "All".
        if self.category_filter != "All" && !self.categories().contains(&self.category_filter) {
            self.category_filter = "All".to_string();
        }

        // ---------- Header: title + today's date ----------
        ui.horizontal(|ui| {
            ui.heading("To Do");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(today.format("%A, %d %B %Y").to_string()).weak());
            });
        });
        ui.add_space(6.0);
        ui.separator();

        // ---------- New-task form ----------
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.input)
                    .hint_text("New task...")
                    .desired_width(f32::INFINITY),
            );
            // Enter adds the task, like the Add button does.
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.add_task();
            }
            if ui.button("Add").clicked() {
                self.add_task();
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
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

        if self.date_error {
            ui.colored_label(
                egui::Color32::from_rgb(220, 70, 70),
                "Due date must look like YYYY-MM-DD — or leave it empty.",
            );
        }

        ui.add_space(6.0);
        ui.separator();

        // ---------- Filter tabs + search ----------
        ui.add_space(6.0);
        let total = self.tasks.len();
        let active = self.tasks.iter().filter(|t| !t.done).count();
        let done_count = total - active;
        ui.horizontal(|ui| {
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
        ui.horizontal(|ui| {
            ui.label("Sort by:");
            egui::ComboBox::from_id_salt("sort_by")
                .selected_text(match self.sort {
                    SortMode::Priority => "Priority",
                    SortMode::DueDate => "Due date",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.sort, SortMode::Priority, "Priority (High first)");
                    ui.selectable_value(&mut self.sort, SortMode::DueDate, "Due date (earliest first)");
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

        egui::ScrollArea::vertical().show(ui, |ui| {
            if visible.is_empty() {
                ui.add_space(8.0);
                if self.tasks.is_empty() {
                    ui.label("No tasks yet — add one above.");
                } else {
                    ui.label("Nothing matches the current filter.");
                }
            }

            for index in &visible {
                let index = *index;
                let overdue = self.tasks[index].is_overdue(today);

                // Overdue tasks get a faint red card; the rest get the
                // theme's subtle card colour.
                let (card_fill, card_stroke) = if overdue {
                    (
                        egui::Color32::from_rgb(72, 34, 34),
                        egui::Stroke::new(1.0, egui::Color32::from_rgb(200, 80, 80)),
                    )
                } else {
                    (
                        ui.visuals().faint_bg_color,
                        ui.visuals().widgets.noninteractive.bg_stroke,
                    )
                };

                egui::Frame::default()
                    .fill(card_fill)
                    .stroke(card_stroke)
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        // Row 1: checkbox, priority dot, title (or the
                        // edit field when this task is being edited).
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut self.tasks[index].done, "").changed() {
                                changed = true;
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
                                if ui.small_button("Save").clicked() {
                                    edit_save = true;
                                }
                                if ui.small_button("Cancel").clicked() {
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

                        // Row 2: category chip, due date, priority
                        // picker, Edit / Delete buttons.
                        ui.horizontal(|ui| {
                            // The category chip: a small rounded tag.
                            egui::Frame::default()
                                .fill(egui::Color32::from_rgb(58, 68, 92))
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
                            egui::ComboBox::from_id_salt(format!("task_priority_{index}"))
                                .selected_text(self.tasks[index].priority.label())
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.tasks[index].priority,
                                        Priority::High,
                                        "High",
                                    );
                                    ui.selectable_value(
                                        &mut self.tasks[index].priority,
                                        Priority::Medium,
                                        "Medium",
                                    );
                                    ui.selectable_value(
                                        &mut self.tasks[index].priority,
                                        Priority::Low,
                                        "Low",
                                    );
                                });

                            // Edit / Delete sit at the right-hand end.
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("Delete").clicked() {
                                        to_delete = Some(index);
                                    }
                                    if self.editing != Some(index)
                                        && ui.small_button("Edit").clicked()
                                    {
                                        self.editing = Some(index);
                                        self.edit_text = self.tasks[index].title.clone();
                                    }
                                },
                            );
                        });
                    });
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
        if let Some(index) = to_delete {
            self.tasks.remove(index);
            // The deleted task may have been the one being edited.
            if self.editing == Some(index) {
                self.editing = None;
            }
            changed = true;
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

        ui.horizontal(|ui| {
            ui.label(format!("{remaining} remaining · {done_count} done"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The button is greyed out when there is nothing to clear.
                if ui
                    .add_enabled(any_done, egui::Button::new("Clear completed"))
                    .clicked()
                {
                    self.tasks.retain(|t| !t.done);
                    self.editing = None;
                    self.save_tasks();
                }
            });
        });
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
