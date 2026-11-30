# To Do

A small desktop to-do app in Rust, built with egui (via eframe).
Linux only, by choice — the code itself is cross-platform, so a
Windows or macOS build is one `cargo build` away on those machines.

## What it does

- Add a task, with an optional due date (`YYYY-MM-DD`), priority and category
- Edit a task's title (Enter saves, Escape cancels)
- Tick a task done — done tasks are dimmed and crossed out
- Priorities: High / Medium / Low, shown as a red / amber / green dot
- Due dates: overdue tasks are highlighted in red, due today in amber
- Categories: Work, Personal, Other, or any custom one you type
- Reminders: set a date and time (`YYYY-MM-DD HH:MM`) and the app pops a
  desktop notification when it comes due — but only while the app is open
- Recurring tasks: Daily / Weekly / Monthly. Ticking one done keeps it done
  and creates the next occurrence with the due date moved forward
- Drag a task by the grip on the left of its card to reorder the list
  (that switches the sort to Manual)
- Sub-tasks: break a task into steps, tick them off, see `2/3` on the card
- Filter by All / Active / Done, search, filter by category
- Sort by priority, by due date, or Manual (the order you dragged them into)
- Delete a task; Clear completed removes all done tasks
- A counter shows what is still open, e.g. `2 remaining · 1 done`
- Settings (top right): theme, defaults for new tasks, confirm-before-
  delete, export and clear-all
- About (top right): version and a link to the repo

## Settings & About

The Settings button (top right) holds the theme (Light, Dark, or follow
the system), the defaults for new tasks (priority, category, sort
order), and whether deleting a task asks first. It also shows where
your tasks live, exports them as JSON, and can clear them all (that
one always asks first).

The About button shows the version and a link to the repo.

Settings are saved in `~/.local/share/todo-app/settings.json`, next to
the tasks file. If it is missing, the app just uses the defaults.

## Where tasks are saved

Tasks are saved as JSON on every change, so they survive closing the app:

```
~/.local/share/todo-app/tasks.json
```

If the file is missing or broken, the app just starts with an empty list.
Files saved by v1 (title and done flag only) and v2 still load — the
fields they don't have get their defaults: no due date, Medium priority,
category "Other", no reminder, no repeat, no sub-tasks.

## Run it

Install Rust with rustup if you haven't yet, then:

```sh
cargo run
```

The first build takes a few minutes, eframe pulls in a lot of crates.
Later builds are fast. On a hot laptop, keep temperatures down with
fewer build jobs:

```sh
cargo run -j 2
```

For a faster, smaller binary:

```sh
cargo run --release
```

Tests:

```sh
cargo test
```

## Install it

Build the release binary and put it somewhere on your PATH:

```sh
cargo build --release
cp target/release/todo-app ~/.local/bin/
```

Copy the launcher and the icon so it shows up in your app menu:

```sh
cp packaging/todo-app.desktop ~/.local/share/applications/
cp packaging/todo-app.svg ~/.local/share/icons/hicolor/scalable/apps/todo-app.svg
```

The launcher runs `/home/youss/.local/bin/todo-app`. If your username
is different, edit the `Exec=` line in the `.desktop` file to match.

## The code

Two files:

- `src/task.rs` — the data model: `Task`, `Priority`, `Recurrence`,
  `SubTask`, `SortMode`, `Settings`, loading and saving the JSON
  files, date and reminder parsing, and the tests.
- `src/main.rs` — the app state and the window: top bar, new-task form,
  filter/search/sort controls, the task cards, reminders, drag
  reordering, and the Settings and About dialogs.

Thirteen tests cover the model: loading v1 and v2 files, date and
reminder parsing, recurrence dates, next occurrences, sub-task
defaults, and settings defaults, loading and round-trips.
