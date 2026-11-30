# To Do — a small desktop to-do app in Rust

A beginner-friendly desktop to-do app built with [egui](https://github.com/emilk/egui)
(via `eframe`). Linux only, by choice — but the code itself is
cross-platform, so a Windows or macOS build is one `cargo build` away
on those machines.

## What it does

- Add a task (type it and press Enter, or click **Add**), with an
  optional due date (`YYYY-MM-DD`), a priority and a category
- **Edit** a task's title (Enter saves, Escape cancels)
- Tick the checkbox to mark a task done (done tasks are dimmed and
  crossed out)
- **Priorities** — High / Medium / Low, shown as a red / amber /
  green dot, changeable per task
- **Due dates** — overdue tasks (past date, not done) are highlighted
  in red, tasks due today in amber
- **Categories** — Work, Personal, Other, or any custom category you
  type; shown as a small tag on each task
- **Filter tabs** — All / Active / Done, with counts — plus a search
  box and a category filter
- **Sort** by priority (High first) or by due date (earliest first,
  tasks without a date last)
- Delete a task, and **Clear completed** removes all done tasks
  (greyed out when there is nothing to clear)
- A counter shows how many tasks are still open, e.g.
  `2 remaining · 1 done`

## Where tasks are saved

Tasks are saved to a JSON file on every change, so they survive
closing the app:

```
~/.local/share/todo-app/tasks.json
```

If that file is missing or broken, the app just starts with an
empty list. Files saved by v1 of the app (which only had a title
and a done flag) still load fine — the new fields get their
defaults (no due date, Medium priority, category "Other").

## How to run it

1. Install Rust (if you haven't yet) with rustup:

   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```

   Then restart your terminal (or run `. "$HOME/.cargo/env"`).

2. Run the app:

   ```sh
   cargo run
   ```

   The first build takes a few minutes — `eframe` pulls in a lot of
   crates. Later builds are fast. To keep temperatures down on a
   hot laptop, build with fewer jobs:

   ```sh
   cargo run -j 2
   ```

   For a faster, smaller binary, use `cargo run --release`.

3. Run the tests:

   ```sh
   cargo test
   ```

## The code

The code is split in two files:

- `src/task.rs` — the data model: `Task`, `Priority`, loading and
  saving the JSON file, due-date parsing, and two tests (a v1 file
  still loads; due dates parse correctly).
- `src/main.rs` — the app state and the window: the header with
  today's date, the new-task form, the filter/search/sort controls,
  and the task cards.

Good first things to try adding: a due-date picker instead of typing
the date, drag-to-reorder, or recurring tasks.
