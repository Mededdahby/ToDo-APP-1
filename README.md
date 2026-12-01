# To Do

A small desktop to-do app. The data model is Rust; the window is a
web page (HTML, CSS, JavaScript) shown through Tauri — so the UI is a
real, designed interface instead of a drawn one, and the app stays
small and fast. Linux only, by choice — the code itself is
cross-platform, so a Windows or macOS build is one `cargo tauri
build` away on those machines.

The app has two pages, switched with the tabs at the top: Tasks and
Settings. About lives inside Settings.

## Tasks

Adding a task is simple: type a name, add a description if you want,
and press Add. The description field is always there under the name.
The rest — due date, priority, category, reminder, repeat,
attachments — live behind the "Details" link, so the form stays out
of the way and the task list is always visible.

- Add a task: name, optional description, optional attachments
- Attachments: pick a photo or any file. Photos show as a small
  thumbnail on the card, other files by name. Click one to open it
  with your usual app for that kind of file. Attached files are
  copied into the app's data folder, so they still open even if the
  original file is moved or deleted.
- Edit a task (the pencil on its card): one dialog with everything —
  name, description, due date, priority, category,
  reminder, repeat, sub-tasks, attachments. Due dates and reminders
  use the system date picker; the add form also has quick buttons for
  Today / Tomorrow / Next week.
- Tick a task done — done tasks are dimmed and crossed out
- Priorities: High / Medium / Low, shown as a red / amber / green dot
- Due dates: overdue tasks are highlighted in red, due today in amber
- Categories: Work, Personal, Other, or any custom one you type
- Reminders: set a date and time and the app pops a desktop
  notification when it comes due — but only while the app is open
- Recurring tasks: Daily / Weekly / Monthly. Ticking one done keeps it
  done and creates the next occurrence with the due date moved forward
- Drag a task by the grip on the left of its card to reorder the list
  (that switches the sort to Manual)
- Sub-tasks: break a task into steps, tick them off, see `2/3` on the card
- Filter by All / Active / Done, search (title and description),
  filter by category
- Keyboard: `/` focuses search, `n` starts a new task
- Sort by priority, by due date, or Manual (the order you dragged them into)
- Delete a task; Clear completed removes all done tasks
- A counter shows what is still open, e.g. `2 remaining · 1 done`

## Settings

The Settings tab holds the theme (Light, Dark, or follow the system),
the defaults for new tasks (priority, category, sort order), and
whether deleting a task asks first. It also shows where your tasks
and attachments live, exports your tasks as JSON, and can clear them
all (that one always asks first). The About section at the bottom of
the page shows the version and a link to the repo.

Settings are saved in `~/.local/share/todo-app/settings.json`, next to
the tasks file. If it is missing, the app just uses the defaults.

## Where tasks are saved

Tasks are saved as JSON on every change, so they survive closing the app:

```
~/.local/share/todo-app/tasks.json
```

Attachments are copied into:

```
~/.local/share/todo-app/attachments/
```

If the tasks file is missing or broken, the app just starts with an
empty list. Files saved by v1 (title and done flag only), v2 and v3
still load — the fields they don't have get their defaults: no due
date, Medium priority, category "Other", no description, no
attachments, no reminder, no repeat, no sub-tasks.

## How it is built

- `src/` — the window: `index.html`, `styles.css`, `app.js`. Plain
  HTML/CSS/JS, no framework. When the page is opened in a plain
  browser (no Tauri), a small mock in `app.js` answers the same
  commands with sample tasks, so the UI can be previewed and checked
  without building the app.
- `src-tauri/` — the Rust backend: `src/task.rs` (the data model —
  tasks, priorities, recurrence, sub-tasks, attachments, settings,
  JSON storage; 16 tests) and `src/main.rs` (the Tauri commands the
  page calls, plus the reminder thread). `tauri.conf.json` is the app
  config, `capabilities/default.json` the permissions.

## Run it

Install Rust with rustup if you haven't yet, then the system
libraries Tauri needs and the Tauri CLI:

```sh
sudo pacman -S webkit2gtk-4.1 gtk3 base-devel
cargo install tauri-cli --version 2
```

Then, from the repo root:

```sh
cargo tauri dev
```

The first build takes a few minutes, Tauri pulls in a lot of crates.
Later builds are fast. On a hot laptop, keep temperatures down with
fewer build jobs:

```sh
cargo tauri dev -j 2
```

The data model on its own (no window) has tests:

```sh
cd src-tauri && cargo test
```

## Install it

Build the release bundle and put the binary somewhere on your PATH.
The app icons are generated from the logo SVG first (the PNGs are
not stored in the repo):

```sh
cargo tauri icon packaging/todo-app.svg
cargo tauri build
cp src-tauri/target/release/todo-app ~/.local/bin/
```

Copy the launcher and the icon so it shows up in your app menu:

```sh
cp packaging/todo-app.desktop ~/.local/share/applications/
cp packaging/todo-app.svg ~/.local/share/icons/hicolor/scalable/apps/todo-app.svg
```

The launcher runs `/home/youss/.local/bin/todo-app`. If your username
is not `youss`, edit the `Exec=` line in the `.desktop` file to match.

## License

MIT — see [LICENSE](LICENSE).
