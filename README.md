# To Do — a small desktop to-do app in Rust

A beginner-friendly desktop to-do app built with [egui](https://github.com/emilk/egui)
(via `eframe`). Linux only, by choice — but the code itself is
cross-platform, so a Windows or macOS build is one `cargo build` away
on those machines.

## What it does

- Add a task (type it and press Enter, or click **Add**)
- Tick the checkbox to mark a task done (done tasks are dimmed and
  crossed out)
- Delete a task
- **Clear completed** removes all done tasks (greyed out when there
  is nothing to clear)
- A counter shows how many tasks are still open, e.g. `2 remaining`

## Where tasks are saved

Tasks are saved to a JSON file on every change, so they survive
closing the app:

```
~/.local/share/todo-app/tasks.json
```

If that file is missing or broken, the app just starts with an
empty list.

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
   crates. Later builds are fast.

   For a faster, smaller binary, use `cargo run --release`.

## The code

Everything lives in `src/main.rs` (one file, ~190 lines):

- `Task` — a task: a `title` and a `done` flag, saved with serde.
- `TodoApp` — the app state: the task list plus the text in the
  input box.
- `load_tasks()` / `save_tasks()` — read/write the JSON file.
- `impl eframe::App for TodoApp` — the `ui()` method draws the
  window: input row, task list, counter row.

Good first things to try adding: editing a task, due dates,
drag-to-reorder, or a filter (all / active / done).
