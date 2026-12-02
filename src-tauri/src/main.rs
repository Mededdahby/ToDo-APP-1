// The Tauri backend for the to-do app: the window is a web page
// (see src/index.html), and this file is the part that owns the data.
// It loads the tasks and settings from JSON, and the page calls these
// commands to read and change them. Every command that changes the
// list saves it and returns the new list, so the page always renders
// from the fresh state.

mod task;

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use task::{
    export_tasks as export_tasks_to_file, load_settings, load_tasks, load_templates,
    normalize_tags, parse_due_date, parse_reminder, save_settings as save_settings_to_disk,
    save_tasks, save_templates as save_templates_to_disk, store_attachment, Priority, Recurrence,
    Settings, Task, Template,
};
use tauri::State;

// The tasks, settings and templates, held behind a lock. The web
// page never touches the files directly — it goes through the
// commands below.
struct AppState {
    tasks: Vec<Task>,
    settings: Settings,
    templates: Vec<Template>,
}

type SharedState = Arc<Mutex<AppState>>;

impl AppState {
    fn load() -> Self {
        Self {
            tasks: load_tasks(),
            settings: load_settings(),
            templates: load_templates(),
        }
    }

    fn save_tasks(&self) {
        save_tasks(&self.tasks);
    }

    fn save_templates(&self) {
        save_templates_to_disk(&self.templates);
    }
}

// What `get_state` returns: the whole list plus the settings, so the
// page can render everything from one call.
#[derive(Serialize)]
struct StateDto {
    tasks: Vec<Task>,
    settings: Settings,
}

// Where the data files live, shown on the Settings page.
#[derive(Serialize)]
struct DataPaths {
    tasks: Option<String>,
    settings: Option<String>,
    attachments: Option<String>,
}

// The fields of the add form, as the page sends them. Dates and
// reminders arrive as text ("YYYY-MM-DD" / "YYYY-MM-DD HH:MM") and
// are parsed here, so a bad date comes back as a plain error message
// the page can show. The page sends camelCase (attachSources), so the
// struct renames its snake_case fields to match.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewTaskInput {
    title: String,
    due: String,
    priority: Priority,
    category: String,
    description: String,
    reminder: String,
    recurrence: Recurrence,
    // How long the task takes, in minutes. The page sends
    // `estimateMinutes`; absent or null means "no estimate".
    // Validated in `add_task` (1..=1440 minutes).
    #[serde(default)]
    estimate_minutes: Option<u32>,
    // Labels on the task. The page sends `tags`; absent means none.
    // Normalised in `add_task` (lowercase, '#' dropped, duplicates
    // dropped, at most 10).
    #[serde(default)]
    tags: Vec<String>,
    // Files the user picked with Attach, as full paths. They are
    // copied into the attachments folder here.
    attach_sources: Vec<String>,
}

#[tauri::command]
fn get_state(state: State<'_, SharedState>) -> StateDto {
    let state = state.lock().unwrap();
    StateDto {
        tasks: state.tasks.clone(),
        settings: state.settings.clone(),
    }
}

#[tauri::command]
fn get_data_paths() -> DataPaths {
    DataPaths {
        tasks: task::tasks_path().map(|p| p.to_string_lossy().to_string()),
        settings: task::settings_path().map(|p| p.to_string_lossy().to_string()),
        attachments: task::attachments_dir().map(|p| p.to_string_lossy().to_string()),
    }
}

#[tauri::command]
fn add_task(state: State<'_, SharedState>, input: NewTaskInput) -> Result<Vec<Task>, String> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err("Type a task name first.".to_string());
    }
    let due =
        parse_due_date(&input.due).map_err(|_| "Use YYYY-MM-DD for the due date.".to_string())?;
    let reminder = parse_reminder(&input.reminder)
        .map_err(|_| "Use YYYY-MM-DD HH:MM for the reminder.".to_string())?;
    let estimate = task::validate_estimate_minutes(input.estimate_minutes)
        .map_err(|_| "Estimate must be between 1 and 1440 minutes.".to_string())?;
    let category = if input.category.trim().is_empty() {
        "Other".to_string()
    } else {
        input.category.trim().to_string()
    };
    let mut new_task = Task::new(
        title,
        due,
        input.priority,
        category,
        reminder,
        input.recurrence,
    );
    new_task.description = input.description.trim().to_string();
    new_task.estimate_minutes = estimate;
    new_task.tags = normalize_tags(&input.tags);
    for source in &input.attach_sources {
        if let Some(att) = store_attachment(std::path::Path::new(source)) {
            new_task.attachments.push(att);
        }
    }
    let mut state = state.lock().unwrap();
    state.tasks.push(new_task);
    state.save_tasks();
    Ok(state.tasks.clone())
}

#[tauri::command]
fn update_task(
    state: State<'_, SharedState>,
    index: usize,
    task: Task,
) -> Result<Vec<Task>, String> {
    if task.title.trim().is_empty() {
        return Err("Type a task name first.".to_string());
    }
    let mut state = state.lock().unwrap();
    if index >= state.tasks.len() {
        return Err("That task is no longer there.".to_string());
    }
    // A changed reminder has not fired yet.
    let mut task = task;
    if task.reminder != state.tasks[index].reminder {
        task.reminder_fired = false;
    }
    // An edited estimate must be valid too — the same range as when
    // the task was added.
    task.estimate_minutes = task::validate_estimate_minutes(task.estimate_minutes)
        .map_err(|_| "Estimate must be between 1 and 1440 minutes.".to_string())?;
    // Edited tags get the same clean-up as new ones.
    task.tags = normalize_tags(&task.tags);
    // The status rules live on Task (one place): a done task is
    // never doing and keeps (or gains) its completion date; a task
    // that is not done has no completion date. The same call also
    // enforces the archive rule — only a done task can be archived,
    // so a task that arrives not done has its flag cleared there.
    task.set_status(task.done, task.doing, task::today());
    state.tasks[index] = task;
    state.save_tasks();
    Ok(state.tasks.clone())
}

#[tauri::command]
fn delete_task(state: State<'_, SharedState>, index: usize) -> Result<Vec<Task>, String> {
    let mut state = state.lock().unwrap();
    if index >= state.tasks.len() {
        return Err("That task is no longer there.".to_string());
    }
    state.tasks.remove(index);
    state.save_tasks();
    Ok(state.tasks.clone())
}

// Tick a task done (or back to not done). A recurring task that is
// ticked done spawns its next occurrence — but only once: if the
// next occurrence is already waiting (the task was ticked, unticked
// and ticked again), no second copy is made. Unticking takes back
// the pending occurrence the completion created, so a task never
// multiplies from being ticked back and forth. One task, one
// completion, one next occurrence.
#[tauri::command]
fn toggle_task(state: State<'_, SharedState>, index: usize) -> Result<Vec<Task>, String> {
    let mut state = state.lock().unwrap();
    if index >= state.tasks.len() {
        return Err("That task is no longer there.".to_string());
    }
    let today = task::today();
    let was_done = state.tasks[index].done;
    state.tasks[index].toggle_done(today);
    if state.tasks[index].done {
        // Ticked done: spawn the next occurrence, unless it is
        // already waiting (same title, same repeat, same next due
        // date, not done yet).
        if let Some(next) = state.tasks[index].next_occurrence(today) {
            let exists = state.tasks.iter().any(|t| {
                !t.done
                    && !t.archived
                    && t.title == next.title
                    && t.recurrence == next.recurrence
                    && t.due == next.due
            });
            if !exists {
                state.tasks.push(next);
            }
        }
    } else if was_done {
        // Unticked: take back the pending occurrence this completion
        // created, so the task is a single task again. Only the
        // still-pending one is removed — a completed or edited
        // occurrence is the user's own work and stays.
        if let Some(next) = state.tasks[index].next_occurrence(today) {
            if let Some(pos) = state.tasks.iter().position(|t| {
                !t.done
                    && !t.archived
                    && t.title == next.title
                    && t.recurrence == next.recurrence
                    && t.due == next.due
            }) {
                // Never remove the task itself.
                if pos != index {
                    state.tasks.remove(pos);
                }
            }
        }
    }
    state.save_tasks();
    Ok(state.tasks.clone())
}

#[tauri::command]
fn clear_completed(state: State<'_, SharedState>) -> Vec<Task> {
    let mut state = state.lock().unwrap();
    // Archived tasks are filed away on purpose — clearing the
    // completed list must not wipe the archive with it.
    state.tasks.retain(|t| !t.done || t.archived);
    state.save_tasks();
    state.tasks.clone()
}

#[tauri::command]
fn clear_all(state: State<'_, SharedState>) -> Vec<Task> {
    let mut state = state.lock().unwrap();
    state.tasks.clear();
    state.save_tasks();
    state.tasks.clone()
}

// Drag-to-reorder: take the task at `from` and put it at `to`.
#[tauri::command]
fn move_task(state: State<'_, SharedState>, from: usize, to: usize) -> Result<Vec<Task>, String> {
    let mut state = state.lock().unwrap();
    if from >= state.tasks.len() || to >= state.tasks.len() {
        return Err("That task is no longer there.".to_string());
    }
    let task = state.tasks.remove(from);
    state.tasks.insert(to, task);
    state.save_tasks();
    Ok(state.tasks.clone())
}

#[tauri::command]
fn add_subtask(
    state: State<'_, SharedState>,
    index: usize,
    title: String,
) -> Result<Vec<Task>, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("Type a step first.".to_string());
    }
    let mut state = state.lock().unwrap();
    if index >= state.tasks.len() {
        return Err("That task is no longer there.".to_string());
    }
    state.tasks[index].subtasks.push(task::SubTask::new(title));
    state.save_tasks();
    Ok(state.tasks.clone())
}

#[tauri::command]
fn toggle_subtask(
    state: State<'_, SharedState>,
    index: usize,
    sub_index: usize,
) -> Result<Vec<Task>, String> {
    let mut state = state.lock().unwrap();
    if index >= state.tasks.len() || sub_index >= state.tasks[index].subtasks.len() {
        return Err("That step is no longer there.".to_string());
    }
    let sub = &mut state.tasks[index].subtasks[sub_index];
    sub.done = !sub.done;
    state.save_tasks();
    Ok(state.tasks.clone())
}

#[tauri::command]
fn delete_subtask(
    state: State<'_, SharedState>,
    index: usize,
    sub_index: usize,
) -> Result<Vec<Task>, String> {
    let mut state = state.lock().unwrap();
    if index >= state.tasks.len() || sub_index >= state.tasks[index].subtasks.len() {
        return Err("That step is no longer there.".to_string());
    }
    state.tasks[index].subtasks.remove(sub_index);
    state.save_tasks();
    Ok(state.tasks.clone())
}

// Open the file picker and return the picked file's path. The file is
// not copied here — the page sends the path back with `add_task` (for
// a new task) or `attach_to_task` (for an existing one), and the copy
// happens there. Cancel returns null.
#[tauri::command]
fn pick_file() -> Option<String> {
    rfd::FileDialog::new()
        .pick_file()
        .map(|p| p.to_string_lossy().to_string())
}

// Copy a picked file into the attachments folder and attach it to a
// task (used by the Edit form).
#[tauri::command]
fn attach_to_task(
    state: State<'_, SharedState>,
    index: usize,
    source: String,
) -> Result<Vec<Task>, String> {
    let att = store_attachment(std::path::Path::new(&source))
        .ok_or_else(|| "Could not read that file.".to_string())?;
    let mut state = state.lock().unwrap();
    if index >= state.tasks.len() {
        return Err("That task is no longer there.".to_string());
    }
    state.tasks[index].attachments.push(att);
    state.save_tasks();
    Ok(state.tasks.clone())
}

#[tauri::command]
fn remove_attachment(
    state: State<'_, SharedState>,
    index: usize,
    att_index: usize,
) -> Result<Vec<Task>, String> {
    let mut state = state.lock().unwrap();
    if index >= state.tasks.len() || att_index >= state.tasks[index].attachments.len() {
        return Err("That attachment is no longer there.".to_string());
    }
    // The file itself stays in the attachments folder — removing it
    // from one task never deletes the copy.
    state.tasks[index].attachments.remove(att_index);
    state.save_tasks();
    Ok(state.tasks.clone())
}

// Open an attached file with the system's default app (xdg-open).
// The attachments folder path for a stored name. A stored name is
// a plain file name the backend made when the file was stored
// ("name-1234567890.png") — it never contains a folder. Anything
// with a separator or ".." in it is rejected, so a crafted task
// file (for example one loaded through Import) cannot make the app
// open or read a file outside the attachments folder.
fn attachment_path(stored_name: &str) -> Option<std::path::PathBuf> {
    if stored_name.is_empty()
        || stored_name.contains('/')
        || stored_name.contains('\\')
        || stored_name.contains("..")
    {
        return None;
    }
    task::attachments_dir().map(|d| d.join(stored_name))
}

#[tauri::command]
fn open_attachment(stored_name: String) -> Result<(), String> {
    let Some(path) = attachment_path(&stored_name) else {
        return Err("That attachment cannot be opened.".to_string());
    };
    open::that(path).map_err(|_| "Could not open that file.".to_string())
}

// A small thumbnail for an image attachment, as a base64 PNG data URL
// the page can put straight into an <img>. Other files return an
// error (the page shows those by name instead).
#[tauri::command]
fn attachment_thumbnail(stored_name: String) -> Result<String, String> {
    let Some(path) = attachment_path(&stored_name) else {
        return Err("That attachment cannot be read.".to_string());
    };
    let img = image::open(&path).map_err(|_| "Not an image.".to_string())?;
    let thumb = img.thumbnail(192, 192);
    let mut bytes: Vec<u8> = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut bytes);
    thumb
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|_| "Could not make a thumbnail.".to_string())?;
    use base64::Engine;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

#[tauri::command]
fn save_settings(state: State<'_, SharedState>, settings: Settings) -> Result<(), String> {
    let mut state = state.lock().unwrap();
    state.settings = settings;
    save_settings_to_disk(&state.settings);
    Ok(())
}

#[tauri::command]
fn export_tasks(state: State<'_, SharedState>) -> Result<String, String> {
    let state = state.lock().unwrap();
    export_tasks_to_file(&state.tasks)
        .map(|p| p.to_string_lossy().to_string())
        .ok_or_else(|| "Could not write the export file.".to_string())
}

// Import tasks from a JSON file (the same shape Export writes). The
// imported tasks are ADDED to the list — nothing is wiped, so a
// backup can be restored on top of the current tasks, or after
// Clear all for a clean restore. A file that is not a task list, or
// a task with an empty title, is rejected with a plain error.
#[tauri::command]
fn import_tasks(state: State<'_, SharedState>, path: String) -> Result<Vec<Task>, String> {
    // A task list is small. Refuse anything absurd before reading it
    // into memory, so a huge or wrong file cannot stall the app.
    const MAX_IMPORT_BYTES: u64 = 10 * 1024 * 1024;
    let meta = std::fs::metadata(&path).map_err(|_| "Could not read that file.".to_string())?;
    if meta.len() > MAX_IMPORT_BYTES {
        return Err("That file is too large to be a task list.".to_string());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|_| "Could not read that file.".to_string())?;
    let mut imported: Vec<Task> =
        serde_json::from_str(&text).map_err(|_| "That file is not a task list.".to_string())?;
    imported.retain(|t| !t.title.trim().is_empty());
    if imported.is_empty() {
        return Err("No tasks found in that file.".to_string());
    }
    let mut state = state.lock().unwrap();
    state.tasks.append(&mut imported);
    state.save_tasks();
    Ok(state.tasks.clone())
}

// Templates: reusable task shapes, stored in templates.json next to
// tasks.json. The name is the template's key.
#[tauri::command]
fn get_templates(state: State<'_, SharedState>) -> Vec<Template> {
    state.lock().unwrap().templates.clone()
}

#[tauri::command]
fn save_template(
    state: State<'_, SharedState>,
    template: Template,
) -> Result<Vec<Template>, String> {
    let mut template = template;
    // A template needs a name, and the estimate must be valid.
    template.validate()?;
    template.name = template.name.trim().to_string();
    // Tags get the same clean-up as on a task.
    template.tags = normalize_tags(&template.tags);
    let mut state = state.lock().unwrap();
    // Same name overwrites the template that is there; a new name
    // appends it.
    task::upsert_template(&mut state.templates, template);
    state.save_templates();
    Ok(state.templates.clone())
}

#[tauri::command]
fn delete_template(state: State<'_, SharedState>, name: String) -> Vec<Template> {
    let mut state = state.lock().unwrap();
    state.templates.retain(|t| t.name != name);
    state.save_templates();
    state.templates.clone()
}

// Create a task from a template: the new task appears in the list,
// due today plus the template's offset. Returns the task list, like
// add_task does.
#[tauri::command]
fn use_template(state: State<'_, SharedState>, name: String) -> Result<Vec<Task>, String> {
    let mut state = state.lock().unwrap();
    let template = state
        .templates
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| "That template is no longer there.".to_string())?;
    let task = template.to_task(task::today());
    state.tasks.push(task);
    state.save_tasks();
    Ok(state.tasks.clone())
}

// Reminders only fire while the app is open: a thread checks every 30
// seconds for tasks whose reminder time has come and shows a desktop
// notification for each, once.
fn start_reminder_thread(state: SharedState) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(30));
        let now = task::now();
        let mut due: Vec<String> = Vec::new();
        {
            let mut state = state.lock().unwrap();
            for t in state.tasks.iter_mut() {
                if !t.done && !t.reminder_fired {
                    if let Some(when) = t.reminder {
                        if when <= now {
                            due.push(t.title.clone());
                            t.reminder_fired = true;
                        }
                    }
                }
            }
            if !due.is_empty() {
                state.save_tasks();
            }
        }
        for title in due {
            let _ = notify_rust::Notification::new()
                .summary("To Do — reminder")
                .body(&title)
                .show();
        }
    });
}

fn main() {
    let state: SharedState = Arc::new(Mutex::new(AppState::load()));
    start_reminder_thread(Arc::clone(&state));
    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_data_paths,
            add_task,
            update_task,
            delete_task,
            toggle_task,
            clear_completed,
            clear_all,
            move_task,
            add_subtask,
            toggle_subtask,
            delete_subtask,
            pick_file,
            attach_to_task,
            remove_attachment,
            open_attachment,
            attachment_thumbnail,
            save_settings,
            export_tasks,
            import_tasks,
            get_templates,
            save_template,
            delete_template,
            use_template
        ])
        .run(tauri::generate_context!())
        .expect("error while running the To Do app");
}
