// A desktop to-do app in Rust, built with egui (via eframe).
//
// The app is organised in two pages, switched with tabs at the top:
// - Tasks: the list, with a simple add form (name, description,
//   attach a file) and a filter bar. Everything else about a task
//   (due date, priority, category, reminder, repeat, sub-tasks,
//   attachments) is set in the Edit form on the task's card.
// - Settings: theme and defaults, data (export / clear all), and
//   About, all in one place.
//
// The code is split in two files:
// - `task.rs` — the data model (Task, Priority, Recurrence, SubTask,
//   Attachment, Settings) and loading/saving.
// - `main.rs` — this file: the app state and the window itself.

mod task;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use task::{
    attachments_dir, export_tasks, load_settings, load_tasks, now, parse_due_date,
    parse_reminder, save_settings, save_tasks, store_attachment, tasks_path, today, Attachment,
    Priority, Recurrence, Settings, SortMode, SubTask, Task, ThemeChoice, DEFAULT_CATEGORIES,
};

// Which tasks the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Filter {
    #[default]
    All,
    Active,
    Done,
}

// Which page the app is showing. The tabs at the top switch between
// them; there is no separate Settings or About button any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Tasks,
    Settings,
}

// SortMode lives in `task.rs`: it is part of the settings, so the
// model owns it.

// How often the app checks for due reminders.
const REMINDER_CHECK_EVERY: Duration = Duration::from_secs(30);

// The small monochrome icons used on buttons and tabs. They are drawn
// with the painter (a few line segments each), so they always render
// the same — egui's bundled font does not cover the Unicode symbols
// for these (gear, pencil, bin, paperclip), so text glyphs would show
// up as empty boxes instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Icon {
    Plus,
    Pencil,
    Trash,
    Gear,
    List,
    Paperclip,
}

// Draw one icon, centred in `rect`, in `color`. Keep the shapes
// simple: at 14–16 px, a few strokes read better than detail.
fn draw_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: egui::Color32) {
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    match icon {
        Icon::Plus => {
            painter.line_segment(
                [egui::pos2(rect.left(), c.y), egui::pos2(rect.right(), c.y)],
                egui::Stroke::new(2.0, color),
            );
            painter.line_segment(
                [egui::pos2(c.x, rect.top()), egui::pos2(c.x, rect.bottom())],
                egui::Stroke::new(2.0, color),
            );
        }
        Icon::Pencil => {
            // A diagonal pencil: a thick stroke with a point at the
            // bottom-left end and a short eraser line at the top.
            let tip = egui::pos2(rect.left() + w * 0.15, rect.bottom() - h * 0.15);
            let top = egui::pos2(rect.right() - w * 0.15, rect.top() + h * 0.15);
            painter.line_segment([tip, top], egui::Stroke::new(2.2, color));
            painter.circle_filled(tip, 1.6, color);
            painter.line_segment(
                [
                    egui::pos2(top.x - 3.0, top.y - 1.0),
                    egui::pos2(top.x + 1.0, top.y + 3.0),
                ],
                egui::Stroke::new(2.0, color),
            );
        }
        Icon::Trash => {
            // The lid, with a small handle on top.
            painter.line_segment(
                [
                    egui::pos2(rect.left() + 1.0, rect.top() + 3.5),
                    egui::pos2(rect.right() - 1.0, rect.top() + 3.5),
                ],
                egui::Stroke::new(1.8, color),
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - 2.0, rect.top() + 1.0),
                    egui::pos2(c.x + 2.0, rect.top() + 1.0),
                ],
                egui::Stroke::new(1.8, color),
            );
            // The bucket: a slightly tapered outline with two slats.
            let tl = egui::pos2(rect.left() + 2.5, rect.top() + 5.0);
            let tr = egui::pos2(rect.right() - 2.5, rect.top() + 5.0);
            let br = egui::pos2(rect.right() - 4.0, rect.bottom() - 1.0);
            let bl = egui::pos2(rect.left() + 4.0, rect.bottom() - 1.0);
            painter.line_segment([tl, bl], egui::Stroke::new(1.6, color));
            painter.line_segment([bl, br], egui::Stroke::new(1.6, color));
            painter.line_segment([br, tr], egui::Stroke::new(1.6, color));
            painter.line_segment(
                [
                    egui::pos2(c.x - 1.5, rect.top() + 6.0),
                    egui::pos2(c.x - 1.5, rect.bottom() - 2.0),
                ],
                egui::Stroke::new(1.2, color),
            );
            painter.line_segment(
                [
                    egui::pos2(c.x + 1.5, rect.top() + 6.0),
                    egui::pos2(c.x + 1.5, rect.bottom() - 2.0),
                ],
                egui::Stroke::new(1.2, color),
            );
        }
        Icon::Gear => {
            // A toothed wheel: a circle with eight short radial teeth.
            painter.circle_stroke(c, w * 0.22, egui::Stroke::new(1.8, color));
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let inner = egui::pos2(c.x + a.cos() * w * 0.28, c.y + a.sin() * w * 0.28);
                let outer = egui::pos2(c.x + a.cos() * w * 0.46, c.y + a.sin() * w * 0.46);
                painter.line_segment([inner, outer], egui::Stroke::new(1.8, color));
            }
        }
        Icon::List => {
            // Three lines: the Tasks tab.
            for i in 0..3 {
                let y = rect.top() + h * (0.25 + 0.25 * i as f32);
                painter.line_segment(
                    [
                        egui::pos2(rect.left() + 1.0, y),
                        egui::pos2(rect.right() - 1.0, y),
                    ],
                    egui::Stroke::new(1.8, color),
                );
            }
        }
        Icon::Paperclip => {
            // A paperclip: a tall loop, open at the top, with the
            // inner wire.
            let left = rect.left() + w * 0.28;
            let right = rect.right() - w * 0.28;
            let top = rect.top() + 1.0;
            let bottom = rect.bottom() - 1.0;
            painter.line_segment(
                [egui::pos2(left, top + 2.0), egui::pos2(left, bottom)],
                egui::Stroke::new(1.6, color),
            );
            painter.line_segment(
                [egui::pos2(left, bottom), egui::pos2(right, bottom)],
                egui::Stroke::new(1.6, color),
            );
            painter.line_segment(
                [egui::pos2(right, bottom), egui::pos2(right, top + 5.0)],
                egui::Stroke::new(1.6, color),
            );
            painter.line_segment(
                [egui::pos2(c.x, top + 5.0), egui::pos2(c.x, bottom - 3.0)],
                egui::Stroke::new(1.4, color),
            );
        }
    }
}

// A small button that is just an icon (used for Edit and Delete on a
// card). Returns the response, so `.clicked()` works on it. The
// tooltip says what it does, since there is no text on it.
fn icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> egui::Response {
    let size = egui::vec2(24.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        if response.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(6),
                visuals.widgets.hovered.bg_fill,
            );
        }
        let color = if response.hovered() {
            visuals.text_color()
        } else {
            visuals.weak_text_color()
        };
        draw_icon(ui.painter(), rect.shrink(5.0), icon, color);
    }
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

// A button with an icon on the left and a text label (used for the
// tabs, Add and Attach). `selected` gives it the pressed look, for
// the active tab. Returns true when clicked.
fn icon_label_button(
    ui: &mut egui::Ui,
    icon: Icon,
    text: &str,
    selected: bool,
) -> bool {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        egui::FontId::default(),
        ui.visuals().text_color(),
    );
    let text_size = galley.size();
    let icon_size = 15.0;
    let gap = 6.0;
    let pad = egui::vec2(9.0, 5.0);
    let size = egui::vec2(
        icon_size + gap + text_size.x + pad.x * 2.0,
        text_size.y.max(icon_size) + pad.y * 2.0,
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let (bg, stroke, color) = if selected {
            (
                visuals.widgets.active.bg_fill,
                visuals.widgets.active.bg_stroke,
                visuals.strong_text_color(),
            )
        } else if response.hovered() {
            (
                visuals.widgets.hovered.bg_fill,
                visuals.widgets.hovered.bg_stroke,
                visuals.text_color(),
            )
        } else {
            (
                visuals.widgets.inactive.bg_fill,
                visuals.widgets.inactive.bg_stroke,
                visuals.text_color(),
            )
        };
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(6), bg);
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(6),
            stroke,
            egui::StrokeKind::Middle,
        );
        let icon_rect = egui::Rect::from_min_size(
            rect.min + egui::vec2(pad.x, (rect.height() - icon_size) / 2.0),
            egui::vec2(icon_size, icon_size),
        );
        draw_icon(ui.painter(), icon_rect, icon, color);
        let text_pos = rect.min
            + egui::vec2(pad.x + icon_size + gap, (rect.height() - text_size.y) / 2.0);
        ui.painter().galley(text_pos, galley, color);
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

// The task being edited, as a working copy. Everything in the Edit
// form edits this copy; Save writes it back to the task, Cancel
// throws it away. That way a half-edited task never leaks into the
// saved list.
struct EditState {
    index: usize,
    title: String,
    description: String,
    due: String, // "YYYY-MM-DD" or empty
    priority: Priority,
    category: String, // "Work", "Personal", "Other" or "Custom..."
    custom_category: String,
    reminder: String, // "YYYY-MM-DD HH:MM" or empty
    recurrence: Recurrence,
    subtasks: Vec<SubTask>,
    subtask_input: String,
    attachments: Vec<Attachment>, // stored attachments (working copy)
    attach_sources: Vec<PathBuf>, // newly picked files, not yet stored
    date_error: bool,
    reminder_error: bool,
}

// Open a file with the system default app (the photo viewer for a
// picture, the document app for a PDF, ...). Failures are ignored:
// the worst case is that nothing happens when clicked.
fn open_file(path: &std::path::Path) {
    let _ = open::that(path);
}

// The whole application state.
struct TodoApp {
    tasks: Vec<Task>,
    settings: Settings,
    page: Page,

    // --- the "new task" form ---
    input: String,                  // title being typed
    new_description: String,        // description being typed (optional)
    new_due: String,                // due date being typed ("YYYY-MM-DD" or empty)
    new_priority: Priority,         // priority picked for the new task
    new_category: String,           // "Work", "Personal", "Other" or "Custom..."
    custom_category: String,        // typed when "Custom..." is picked
    new_reminder: String,           // reminder being typed ("YYYY-MM-DD HH:MM" or empty)
    new_recurrence: Recurrence,     // recurrence picked for the new task
    new_attach_sources: Vec<PathBuf>, // files picked for the new task, not yet stored
    date_error: bool,               // the due-date text was not a valid date
    reminder_error: bool,           // the reminder text was not a valid date+time
    name_error: bool,               // Add was pressed with no task name typed

    // --- list controls ---
    filter: Filter,
    search: String,
    category_filter: String, // "All" or one category
    sort: SortMode,

    // --- editing ---
    edit: Option<EditState>,
    // Tasks whose description is shown in full (the preview is cut
    // short otherwise). Cleared whenever tasks move around, so an
    // index never ends up pointing at the wrong task.
    expanded_desc: HashSet<usize>,

    // --- thumbnails: decoded images, cached by file path ---
    thumb_cache: HashMap<String, egui::TextureHandle>,
    // Paths that failed to decode, so they are not retried every frame.
    thumb_failed: HashSet<String>,

    // --- drag-to-reorder ---
    dragging: Option<usize>, // the task (by index) currently being dragged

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
            page: Page::Tasks,
            input: String::new(),
            new_description: String::new(),
            new_due: String::new(),
            new_priority,
            new_category,
            custom_category: String::new(),
            new_reminder: String::new(),
            new_recurrence: Recurrence::None,
            new_attach_sources: Vec::new(),
            date_error: false,
            reminder_error: false,
            name_error: false,
            filter: Filter::All,
            search: String::new(),
            category_filter: "All".to_string(),
            sort,
            edit: None,
            expanded_desc: HashSet::new(),
            thumb_cache: HashMap::new(),
            thumb_failed: HashSet::new(),
            dragging: None,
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

    // Drop the transient per-task state. Called after any change that
    // moves tasks around, so no stored index points at the wrong task.
    fn clear_transient(&mut self) {
        self.expanded_desc.clear();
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

    // The same, for the task being edited.
    fn chosen_edit_category(edit: &EditState) -> String {
        let picked = if edit.category == "Custom..." {
            let custom = edit.custom_category.trim();
            if custom.is_empty() {
                "Other".to_string()
            } else {
                custom.to_string()
            }
        } else {
            edit.category.clone()
        };
        if picked.trim().is_empty() {
            "Other".to_string()
        } else {
            picked
        }
    }

    // Add the task from the form. Does nothing when the title is empty;
    // on a bad due date or reminder it just sets the matching error
    // flag so the UI can show a hint. Files picked for the new task
    // are copied into the attachments folder here.
    fn add_task(&mut self) {
        let title = self.input.trim().to_string();
        if title.is_empty() {
            self.name_error = true;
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
        self.name_error = false;
        self.date_error = false;
        self.reminder_error = false;
        let mut task = Task::new(
            title,
            due,
            self.new_priority,
            self.chosen_category(),
            reminder,
            self.new_recurrence,
        );
        task.description = self.new_description.trim().to_string();
        for source in &self.new_attach_sources {
            if let Some(attachment) = store_attachment(source) {
                task.attachments.push(attachment);
            }
        }
        self.tasks.push(task);
        // Clear the title, the description, the date, the reminder
        // and the picked files; keep priority, category and
        // recurrence so adding several similar tasks in a row is quick.
        self.input.clear();
        self.new_description.clear();
        self.new_due.clear();
        self.new_reminder.clear();
        self.new_attach_sources.clear();
        self.clear_transient();
        self.save_tasks();
    }

    // Open the Edit form for a task: copy everything into a working
    // copy, so Cancel can throw it away untouched.
    fn start_edit(&mut self, index: usize) {
        let task = &self.tasks[index];
        let (category, custom_category) =
            if DEFAULT_CATEGORIES.contains(&task.category.as_str()) {
                (task.category.clone(), String::new())
            } else {
                ("Custom...".to_string(), task.category.clone())
            };
        self.edit = Some(EditState {
            index,
            title: task.title.clone(),
            description: task.description.clone(),
            due: task.due.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            priority: task.priority,
            category,
            custom_category,
            reminder: task
                .reminder
                .map(|r| r.format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default(),
            recurrence: task.recurrence,
            subtasks: task.subtasks.clone(),
            subtask_input: String::new(),
            attachments: task.attachments.clone(),
            attach_sources: Vec::new(),
            date_error: false,
            reminder_error: false,
        });
    }

    // Finish editing a task: `save == true` writes the working copy
    // back (unless the title is empty or a date is invalid, then
    // editing just stays open), `save == false` (Cancel / Escape)
    // throws the copy away.
    fn finish_edit(&mut self, save: bool) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        if !save {
            return;
        }
        let title = edit.title.trim().to_string();
        if title.is_empty() {
            self.edit = Some(edit); // keep editing: a task needs a title
            return;
        }
        let due = match parse_due_date(&edit.due) {
            Ok(due) => due,
            Err(()) => {
                let mut edit = edit;
                edit.date_error = true;
                self.edit = Some(edit);
                return;
            }
        };
        let reminder = match parse_reminder(&edit.reminder) {
            Ok(reminder) => reminder,
            Err(()) => {
                let mut edit = edit;
                edit.reminder_error = true;
                self.edit = Some(edit);
                return;
            }
        };
        if edit.index < self.tasks.len() {
            let task = &mut self.tasks[edit.index];
            task.title = title;
            task.description = edit.description.trim().to_string();
            task.due = due;
            task.priority = edit.priority;
            task.category = Self::chosen_edit_category(&edit);
            task.reminder = reminder;
            // A changed reminder fires again.
            task.reminder_fired = false;
            task.recurrence = edit.recurrence;
            task.subtasks = edit.subtasks;
            task.attachments = edit.attachments;
            for source in &edit.attach_sources {
                if let Some(attachment) = store_attachment(source) {
                    task.attachments.push(attachment);
                }
            }
            self.clear_transient();
            self.save_tasks();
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
    // filtered by tab / search / category, then sorted. The search
    // looks at the title and the description.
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
            .filter(|(_, t)| {
                search.is_empty()
                    || t.title.to_lowercase().contains(&search)
                    || t.description.to_lowercase().contains(&search)
            })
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
        // A drag moves tasks around, so an open Edit form or an
        // expanded description could end up on the wrong task.
        self.edit = None;
        self.clear_transient();
        self.save_tasks();
    }

    // A small thumbnail for an image file, decoded and cached by path.
    // Returns None when the file is not an image or cannot be decoded
    // (the caller then shows the file name instead). Failures are
    // remembered, so a bad file is not decoded again every frame.
    fn thumbnail(
        &mut self,
        ctx: &egui::Context,
        path: &std::path::Path,
    ) -> Option<egui::TextureHandle> {
        let key = path.to_string_lossy().to_string();
        if let Some(handle) = self.thumb_cache.get(&key) {
            return Some(handle.clone());
        }
        if self.thumb_failed.contains(&key) {
            return None;
        }
        let handle = (|| {
            let img = image::open(path).ok()?;
            let thumb = img.thumbnail(96, 96);
            let rgba = thumb.to_rgba8();
            let (w, h) = (rgba.width(), rgba.height());
            let color =
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
            Some(ctx.load_texture(&key, color, egui::TextureOptions::LINEAR))
        })();
        match handle {
            Some(handle) => {
                self.thumb_cache.insert(key, handle.clone());
                Some(handle)
            }
            None => {
                self.thumb_failed.insert(key);
                None
            }
        }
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
                if self.edit.as_ref().map(|e| e.index) == Some(index) {
                    self.edit = None;
                }
                self.clear_transient();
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
            self.edit = None;
            self.pending_delete = None;
            self.clear_transient();
            self.save_tasks();
        }
        if confirmed || cancelled || !open {
            self.clear_all_confirm = false;
        }
    }
}

impl TodoApp {
    // The Tasks page: the add form, the filter bar, the task list,
    // and the footer.
    fn show_tasks_page(&mut self, ui: &mut egui::Ui, today: chrono::NaiveDate) {
        // ---------- Add form ----------
        egui::Frame::default()
            .fill(ui.visuals().faint_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                // Row 1: name, with Attach and Add task at the right.
                // The WHOLE row is right-to-left: the buttons are
                // added first so they land on the right, then the
                // name field takes the remaining space to the left.
                // (A right-to-left layout nested inside a horizontal
                // row eats the whole row and leaves the field with
                // zero width — that was the bug: no name field, and
                // Add silently did nothing.)
                ui.label("Task name:");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_label_button(ui, Icon::Plus, "Add task", false) {
                        self.add_task();
                    }
                    if icon_label_button(ui, Icon::Paperclip, "Attach", false) {
                        if let Some(path) = rfd::FileDialog::new().pick_file() {
                            self.new_attach_sources.push(path);
                        }
                    }
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.input)
                            .hint_text("New task...")
                            .desired_width(f32::INFINITY),
                    );
                    // Typing a name clears the "name first" message.
                    if response.changed() {
                        self.name_error = false;
                    }
                    // Enter adds the task, like the Add button does.
                    if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.add_task();
                    }
                });

                // Row 2: description, two lines, optional.
                ui.add_space(4.0);
                ui.label("Description:");
                ui.add(
                    egui::TextEdit::multiline(&mut self.new_description)
                        .hint_text("Description (optional)...")
                        .desired_rows(2),
                );

                // Row 3: due date, priority, category.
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
                            ui.selectable_value(
                                &mut self.new_category,
                                "Custom...".to_string(),
                                "Custom...",
                            );
                        });
                    if self.new_category == "Custom..." {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.custom_category)
                                .hint_text("Category name")
                                .desired_width(100.0),
                        );
                    }
                });

                // Row 4: reminder, repeat.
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

                // Files picked for the new task, shown as chips with
                // a remove button. They are only copied into the
                // attachments folder when the task is added.
                if !self.new_attach_sources.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut remove: Option<usize> = None;
                        for (i, source) in self.new_attach_sources.iter().enumerate() {
                            let name = source
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            // A small paperclip icon in front of the name.
                            let (icon_rect, _) = ui.allocate_exact_size(
                                egui::vec2(14.0, 14.0),
                                egui::Sense::hover(),
                            );
                            draw_icon(
                                ui.painter(),
                                icon_rect,
                                Icon::Paperclip,
                                ui.visuals().weak_text_color(),
                            );
                            ui.label(egui::RichText::new(name).small().weak());
                            if ui.small_button("×").clicked() {
                                remove = Some(i);
                            }
                        }
                        if let Some(i) = remove {
                            self.new_attach_sources.remove(i);
                        }
                    });
                }

                if self.name_error {
                    ui.colored_label(
                        egui::Color32::from_rgb(220, 70, 70),
                        "Type a task name first.",
                    );
                }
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
            });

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
        let mut edit_start: Option<usize> = None;
        // A recurring task ticked done this frame: its next occurrence
        // is created after the loop.
        let mut just_completed: Option<usize> = None;
        // Drag-to-reorder: the card rectangles, recorded as they are
        // drawn, so the drop target can be worked out from the pointer.
        let mut card_rects: Vec<(usize, egui::Rect)> = Vec::new();
        let mut drag_started: Option<usize> = None;
        let mut drag_stopped: Option<usize> = None;
        // Changes inside the Edit form, applied after the loop.
        let mut edit_subtask_to_delete: Option<usize> = None;
        let mut edit_attachment_to_remove: Option<usize> = None;
        let mut edit_attach_source_to_remove: Option<usize> = None;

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
                let is_editing = self.edit.as_ref().map(|e| e.index) == Some(index);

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
                        if is_editing {
                            self.show_edit_form(
                                ui,
                                index,
                                &mut edit_save,
                                &mut edit_cancel,
                                &mut edit_subtask_to_delete,
                                &mut edit_attachment_to_remove,
                                &mut edit_attach_source_to_remove,
                            );
                        } else {
                            self.show_card_view(
                                ui,
                                index,
                                today,
                                overdue,
                                dark,
                                &mut to_delete,
                                &mut edit_start,
                                &mut just_completed,
                                &mut changed,
                                &mut drag_started,
                                &mut drag_stopped,
                            );
                        }
                    });
                card_rects.push((index, frame_response.response.rect));
                ui.add_space(6.0);
            }
        });

        // --- Apply the changes the loop recorded ---
        if let Some(sub_index) = edit_subtask_to_delete {
            if let Some(edit) = self.edit.as_mut() {
                if sub_index < edit.subtasks.len() {
                    edit.subtasks.remove(sub_index);
                }
            }
        }
        if let Some(att_index) = edit_attachment_to_remove {
            if let Some(edit) = self.edit.as_mut() {
                if att_index < edit.attachments.len() {
                    edit.attachments.remove(att_index);
                }
            }
        }
        if let Some(src_index) = edit_attach_source_to_remove {
            if let Some(edit) = self.edit.as_mut() {
                if src_index < edit.attach_sources.len() {
                    edit.attach_sources.remove(src_index);
                }
            }
        }
        if edit_save {
            self.finish_edit(true);
        }
        if edit_cancel {
            self.finish_edit(false);
        }
        if let Some(index) = edit_start {
            self.start_edit(index);
        }
        if let Some(index) = to_delete {
            self.tasks.remove(index);
            if self.edit.as_ref().map(|e| e.index) == Some(index) {
                self.edit = None;
            }
            self.clear_transient();
            changed = true;
        }
        // A recurring task ticked done: create its next occurrence.
        // The completed task stays done.
        if let Some(index) = just_completed {
            if index < self.tasks.len() {
                if let Some(next) = self.tasks[index].next_occurrence(today) {
                    self.tasks.push(next);
                    self.clear_transient();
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

        // The counter on the left, Clear on the right. The
        // right-to-left layout goes LAST: anything after a nested
        // right-to-left layout gets zero width, so the counter
        // must come first (it was invisible before this fix).
        ui.horizontal(|ui| {
            ui.label(format!("{remaining} remaining · {done_count} done"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The button is greyed out when there is nothing to clear.
                if ui
                    .add_enabled(any_done, egui::Button::new("Clear completed"))
                    .clicked()
                {
                    self.tasks.retain(|t| !t.done);
                    self.edit = None;
                    self.clear_transient();
                    self.save_tasks();
                }
            });
        });
    }
}

impl TodoApp {
    // One task card, normal view: grip, checkbox, priority dot,
    // title, description preview, attachments, and a meta row. The
    // Edit / Delete icons sit at the right-hand end, laid out first
    // so they always keep their space.
    #[allow(clippy::too_many_arguments)]
    fn show_card_view(
        &mut self,
        ui: &mut egui::Ui,
        index: usize,
        today: chrono::NaiveDate,
        overdue: bool,
        dark: bool,
        to_delete: &mut Option<usize>,
        edit_start: &mut Option<usize>,
        just_completed: &mut Option<usize>,
        changed: &mut bool,
        drag_started: &mut Option<usize>,
        drag_stopped: &mut Option<usize>,
    ) {
        // Row 1: actions, grip, checkbox, dot, title. The WHOLE
        // row is right-to-left: the Edit/Delete icons are added
        // first so they land on the right, then grip, checkbox
        // and dot, then the title takes the remaining space.
        // (The old nested right-to-left layout ate the whole row
        // and left the title with zero width.)
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, Icon::Trash, "Delete this task").clicked() {
                if self.settings.confirm_delete {
                    self.pending_delete =
                        Some((index, self.tasks[index].title.clone()));
                } else {
                    *to_delete = Some(index);
                }
            }
            if icon_button(ui, Icon::Pencil, "Edit this task").clicked() {
                *edit_start = Some(index);
            }

            // The drag grip: three short lines drawn with the painter.
            // Dragging it reorders the task (see the drop handling).
            let (grip_rect, grip_response) =
                ui.allocate_exact_size(egui::vec2(14.0, 20.0), egui::Sense::drag());
            let grip_response = grip_response.on_hover_and_drag_cursor(egui::CursorIcon::Grab);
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
                *drag_started = Some(index);
            }
            if grip_response.drag_stopped() {
                *drag_stopped = Some(index);
            }

            if ui.checkbox(&mut self.tasks[index].done, "").changed() {
                *changed = true;
                // A recurring task ticked done spawns its next
                // occurrence (after the loop).
                if self.tasks[index].done
                    && self.tasks[index].recurrence != Recurrence::None
                {
                    *just_completed = Some(index);
                }
            }

            // The coloured priority dot.
            let (dot_rect, _) =
                ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(
                dot_rect.center(),
                5.0,
                self.tasks[index].priority.color(),
            );

            // Done tasks are shown dimmed and crossed out. The
            // title wraps in the space that is left, so a long
            // title never pushes the icons off the card.
            let title = if self.tasks[index].done {
                egui::RichText::new(&self.tasks[index].title)
                    .strikethrough()
                    .weak()
            } else {
                egui::RichText::new(&self.tasks[index].title)
            };
            ui.add(egui::Label::new(title).wrap());
        });

        // Description preview: the first lines, with a "more" button
        // when there is more to show.
        let desc = self.tasks[index].description.clone();
        if !desc.is_empty() {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                let expanded = self.expanded_desc.contains(&index);
                let show = if expanded || desc.chars().count() <= 140 {
                    desc.clone()
                } else {
                    let mut s: String = desc.chars().take(140).collect();
                    s.push('…');
                    s
                };
                ui.label(egui::RichText::new(show).small().weak());
                if desc.chars().count() > 140 {
                    if ui.small_button(if expanded { "less" } else { "more" }).clicked() {
                        if expanded {
                            self.expanded_desc.remove(&index);
                        } else {
                            self.expanded_desc.insert(index);
                        }
                    }
                }
            });
        }

        // Attachments: a thumbnail for images, the file name for
        // anything else. Clicking opens the file.
        if !self.tasks[index].attachments.is_empty() {
            ui.add_space(4.0);
            let attachments = self.tasks[index].attachments.clone();
            ui.horizontal_wrapped(|ui| {
                for att in &attachments {
                    let path = att.stored_path();
                    let mut opened = false;
                    if att.is_image() {
                        if let Some(path) = &path {
                            if let Some(handle) = self.thumbnail(ui.ctx(), path) {
                                let response = ui.add(
                                    egui::Image::new(&handle)
                                        .fit_to_exact_size(egui::vec2(48.0, 48.0))
                                        .sense(egui::Sense::click()),
                                );
                                if response.clicked() {
                                    opened = true;
                                }
                            } else if ui.small_button(&att.original_name).clicked() {
                                opened = true;
                            }
                        }
                    } else if ui.small_button(&att.original_name).clicked() {
                        opened = true;
                    }
                    if opened {
                        if let Some(path) = path {
                            open_file(&path);
                        }
                    }
                }
            });
        }

        // Meta row: category chip, due date, reminder, repeat,
        // sub-task progress. It wraps, so nothing runs off the edge.
        ui.horizontal_wrapped(|ui| {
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

            // Due date: red when overdue, amber when due today,
            // dimmed otherwise.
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
                    ui.label(egui::RichText::new(format!("Due {due}")).weak());
                }
            }

            // A reminder that already fired, or one still waiting.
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

            match self.tasks[index].recurrence {
                Recurrence::None => {}
                Recurrence::Daily => {
                    ui.label(egui::RichText::new("Repeats daily").small().weak());
                }
                Recurrence::Weekly => {
                    ui.label(egui::RichText::new("Repeats weekly").small().weak());
                }
                Recurrence::Monthly => {
                    ui.label(egui::RichText::new("Repeats monthly").small().weak());
                }
            }

            let (sub_done, sub_total) = self.tasks[index].subtask_progress();
            if sub_total > 0 {
                ui.label(format!("Sub-tasks: {sub_done}/{sub_total}"));
            }
        });
    }

    // The Edit form for a task: one tidy form with everything about
    // the task. It edits a working copy (`self.edit`); Save writes it
    // back, Cancel throws it away. The changes the form itself cannot
    // apply (a sub-task or an attachment removed) are recorded in the
    // flags and applied after the list loop.
    #[allow(clippy::too_many_arguments)]
    fn show_edit_form(
        &mut self,
        ui: &mut egui::Ui,
        _index: usize,
        edit_save: &mut bool,
        edit_cancel: &mut bool,
        edit_subtask_to_delete: &mut Option<usize>,
        edit_attachment_to_remove: &mut Option<usize>,
        edit_attach_source_to_remove: &mut Option<usize>,
    ) {
        // Row 1: Save / Cancel at the right, then the priority dot
        // and the title field. The WHOLE row is right-to-left:
        // the buttons are added first so they land on the right,
        // then the title field takes the remaining space.
        // (The old nested right-to-left layout ate the whole row
        // and left the title field with zero width.)
        ui.label("Task name:");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Cancel").clicked() {
                *edit_cancel = true;
            }
            if ui.small_button("Save").clicked() {
                *edit_save = true;
            }

            let (dot_rect, _) =
                ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(
                dot_rect.center(),
                5.0,
                self.edit.as_ref().unwrap().priority.color(),
            );

            let response = ui.add(
                egui::TextEdit::singleline(&mut self.edit.as_mut().unwrap().title)
                    .hint_text("Task name...")
                    .desired_width(f32::INFINITY),
            );
            // Enter saves, Escape cancels.
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                *edit_save = true;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                *edit_cancel = true;
            }
        });

        // Description.
        ui.add_space(4.0);
        ui.label("Description:");
        ui.add(
            egui::TextEdit::multiline(&mut self.edit.as_mut().unwrap().description)
                .hint_text("Description...")
                .desired_rows(3),
        );

        // Due date, priority, category.
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Due:");
            let due_response = ui.add(
                egui::TextEdit::singleline(&mut self.edit.as_mut().unwrap().due)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(95.0),
            );
            if due_response.changed() {
                self.edit.as_mut().unwrap().date_error = false;
            }

            ui.label("Priority:");
            egui::ComboBox::from_id_salt("edit_priority")
                .selected_text(self.edit.as_ref().unwrap().priority.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.edit.as_mut().unwrap().priority,
                        Priority::High,
                        "High",
                    );
                    ui.selectable_value(
                        &mut self.edit.as_mut().unwrap().priority,
                        Priority::Medium,
                        "Medium",
                    );
                    ui.selectable_value(
                        &mut self.edit.as_mut().unwrap().priority,
                        Priority::Low,
                        "Low",
                    );
                });

            ui.label("Category:");
            let selected = {
                let edit = self.edit.as_ref().unwrap();
                if edit.category == "Custom..." {
                    format!("Custom: {}", edit.custom_category)
                } else {
                    edit.category.clone()
                }
            };
            egui::ComboBox::from_id_salt("edit_category")
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    for cat in DEFAULT_CATEGORIES {
                        ui.selectable_value(
                            &mut self.edit.as_mut().unwrap().category,
                            cat.to_string(),
                            cat,
                        );
                    }
                    ui.selectable_value(
                        &mut self.edit.as_mut().unwrap().category,
                        "Custom...".to_string(),
                        "Custom...",
                    );
                });
            if self.edit.as_ref().unwrap().category == "Custom..." {
                ui.add(
                    egui::TextEdit::singleline(
                        &mut self.edit.as_mut().unwrap().custom_category,
                    )
                    .hint_text("Category name")
                    .desired_width(100.0),
                );
            }
        });

        // Reminder, repeat.
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Remind:");
            let remind_response = ui.add(
                egui::TextEdit::singleline(&mut self.edit.as_mut().unwrap().reminder)
                    .hint_text("YYYY-MM-DD HH:MM")
                    .desired_width(130.0),
            );
            if remind_response.changed() {
                self.edit.as_mut().unwrap().reminder_error = false;
            }

            ui.label("Repeat:");
            egui::ComboBox::from_id_salt("edit_recurrence")
                .selected_text(self.edit.as_ref().unwrap().recurrence.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut self.edit.as_mut().unwrap().recurrence,
                        Recurrence::None,
                        "None",
                    );
                    ui.selectable_value(
                        &mut self.edit.as_mut().unwrap().recurrence,
                        Recurrence::Daily,
                        "Daily",
                    );
                    ui.selectable_value(
                        &mut self.edit.as_mut().unwrap().recurrence,
                        Recurrence::Weekly,
                        "Weekly",
                    );
                    ui.selectable_value(
                        &mut self.edit.as_mut().unwrap().recurrence,
                        Recurrence::Monthly,
                        "Monthly",
                    );
                });
        });

        if self.edit.as_ref().unwrap().date_error {
            ui.colored_label(
                egui::Color32::from_rgb(220, 70, 70),
                "Due date must look like YYYY-MM-DD — or leave it empty.",
            );
        }
        if self.edit.as_ref().unwrap().reminder_error {
            ui.colored_label(
                egui::Color32::from_rgb(220, 70, 70),
                "Reminder must look like YYYY-MM-DD HH:MM — or leave it empty.",
            );
        }

        // Attachments: the stored ones first, then the files picked
        // in this edit (not stored until Save). A thumbnail for
        // images, the name for anything else; clicking opens the file.
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Attachments:").small().weak());
        let attachments = self.edit.as_ref().unwrap().attachments.clone();
        ui.horizontal_wrapped(|ui| {
            for (att_index, att) in attachments.iter().enumerate() {
                let path = att.stored_path();
                let mut opened = false;
                if att.is_image() {
                    if let Some(path) = &path {
                        if let Some(handle) = self.thumbnail(ui.ctx(), path) {
                            let response = ui.add(
                                egui::Image::new(&handle)
                                    .fit_to_exact_size(egui::vec2(48.0, 48.0))
                                    .sense(egui::Sense::click()),
                            );
                            if response.clicked() {
                                opened = true;
                            }
                        } else if ui.small_button(&att.original_name).clicked() {
                            opened = true;
                        }
                    }
                } else if ui.small_button(&att.original_name).clicked() {
                    opened = true;
                }
                if opened {
                    if let Some(path) = path {
                        open_file(&path);
                    }
                }
                if ui.small_button("×").clicked() {
                    *edit_attachment_to_remove = Some(att_index);
                }
            }
            let sources = self.edit.as_ref().unwrap().attach_sources.clone();
            for (src_index, source) in sources.iter().enumerate() {
                let name = source
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let mut opened = false;
                if let Some(handle) = self.thumbnail(ui.ctx(), source) {
                    let response = ui.add(
                        egui::Image::new(&handle)
                            .fit_to_exact_size(egui::vec2(48.0, 48.0))
                            .sense(egui::Sense::click()),
                    );
                    if response.clicked() {
                        opened = true;
                    }
                } else if ui.small_button(&name).clicked() {
                    opened = true;
                }
                if opened {
                    open_file(source);
                }
                if ui.small_button("×").clicked() {
                    *edit_attach_source_to_remove = Some(src_index);
                }
            }
            if icon_label_button(ui, Icon::Paperclip, "Attach", false) {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    self.edit.as_mut().unwrap().attach_sources.push(path);
                }
            }
        });

        // Sub-tasks: the working copy, with a progress count, a list
        // to tick or remove, and a row to add one.
        ui.add_space(4.0);
        let (sub_done, sub_total) = {
            let edit = self.edit.as_ref().unwrap();
            (
                edit.subtasks.iter().filter(|s| s.done).count(),
                edit.subtasks.len(),
            )
        };
        if sub_total > 0 {
            ui.label(format!("Sub-tasks: {sub_done}/{sub_total}"));
        }
        let sub_count = self.edit.as_ref().unwrap().subtasks.len();
        for sub_index in 0..sub_count {
            // Whole row is right-to-left: the "×" is added first
            // so it lands on the right, then the checkbox and the
            // title take the remaining space. (The old nested
            // right-to-left layout ate the whole row and left the
            // checkbox and title with zero width.)
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").clicked() {
                    *edit_subtask_to_delete = Some(sub_index);
                }
                if ui
                    .checkbox(
                        &mut self.edit.as_mut().unwrap().subtasks[sub_index].done,
                        "",
                    )
                    .changed()
                {
                    // Nothing to save yet: the working copy is only
                    // written back on Save.
                }
                let title = self
                    .edit
                    .as_ref()
                    .unwrap()
                    .subtasks[sub_index]
                    .title
                    .clone();
                let done = self.edit.as_ref().unwrap().subtasks[sub_index].done;
                let text = if done {
                    egui::RichText::new(title).strikethrough().weak()
                } else {
                    egui::RichText::new(title)
                };
                ui.add(egui::Label::new(text).wrap());
            });
        }
        // The Add button is added first, in a right-to-left row,
        // so it lands on the right and the text field takes the
        // remaining space. (The old nested right-to-left layout
        // ate the whole row and left the field with zero width.)
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut add_clicked = false;
            if ui.small_button("Add").clicked() {
                add_clicked = true;
            }
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.edit.as_mut().unwrap().subtask_input)
                    .hint_text("Add a sub-task...")
                    .desired_width(f32::INFINITY),
            );
            let enter_pressed =
                response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if add_clicked || enter_pressed {
                let text = self
                    .edit
                    .as_ref()
                    .unwrap()
                    .subtask_input
                    .trim()
                    .to_string();
                if !text.is_empty() {
                    self.edit.as_mut().unwrap().subtasks.push(SubTask::new(text));
                    self.edit.as_mut().unwrap().subtask_input.clear();
                }
            }
        });
    }
}

impl TodoApp {
    // The Settings page, in sections: General (theme and defaults),
    // Data (where tasks live, export, clear all), and About. Changes
    // save as soon as they are made, so there is no separate "Save"
    // button to forget.
    fn show_settings_page(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Settings");
            ui.add_space(8.0);

            ui.heading("General");
            ui.horizontal_wrapped(|ui| {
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
            if ui
                .checkbox(&mut self.settings.confirm_delete, "Ask before deleting a task")
                .changed()
            {
                changed = true;
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            ui.heading("Data");
            match tasks_path() {
                Some(path) => {
                    ui.label(format!("Tasks are saved in: {}", path.display()));
                }
                None => {
                    ui.label("Tasks file location unavailable.");
                }
            }
            match attachments_dir() {
                Some(path) => {
                    ui.label(format!("Attachments are saved in: {}", path.display()));
                }
                None => {
                    ui.label("Attachments folder unavailable.");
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

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            ui.heading("About");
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
        if changed {
            self.save_settings();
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

        // A clear outer margin around the whole page, on top of
        // the central panel's own padding, so no text or control
        // ever touches the window edge.
        egui::Frame::default()
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                // ---------- Top bar: title on the left, date on the right ----------
                ui.horizontal(|ui| {
                    ui.heading("To Do");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(today.format("%A, %d %B %Y").to_string()).weak());
                    });
                });
                ui.add_space(4.0);

                // ---------- Page tabs: Tasks / Settings ----------
                ui.horizontal(|ui| {
                    if icon_label_button(ui, Icon::List, "Tasks", self.page == Page::Tasks) {
                        self.page = Page::Tasks;
                    }
                    if icon_label_button(ui, Icon::Gear, "Settings", self.page == Page::Settings) {
                        self.page = Page::Settings;
                    }
                });
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);

                // ---------- The page ----------
                match self.page {
                    Page::Tasks => self.show_tasks_page(ui, today),
                    Page::Settings => self.show_settings_page(ui),
                }
            });

        // ---------- Dialogs: delete confirmation, clear-all ----------
        self.show_delete_confirm_window(ui.ctx());
        self.show_clear_all_window(ui.ctx());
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
