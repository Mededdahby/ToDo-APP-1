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
- Filter by All / Active / Done, search, filter by category
- Sort by priority or by due date
- Delete a task; Clear completed removes all done tasks
- A counter shows what is still open, e.g. `2 remaining · 1 done`

## Where tasks are saved

Tasks are saved as JSON on every change, so they survive closing the app:

```
~/.local/share/todo-app/tasks.json
```

If the file is missing or broken, the app just starts with an empty list.
Files saved by v1 (title and done flag only) still load — the new fields
get their defaults: no due date, Medium priority, category "Other".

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

- `src/task.rs` — the data model: `Task`, `Priority`, loading and saving
  the JSON file, due-date parsing, and two tests.
- `src/main.rs` — the app state and the window: header, new-task form,
  filter/search/sort controls, and the task cards.
