// To Do — the page logic.
//
// The page talks to the Rust backend through Tauri commands
// (window.__TAURI__.core.invoke). When the page is opened in a plain
// browser instead — for a preview — there is no Tauri, so a small
// in-memory mock answers the same commands with sample tasks. The
// UI code below does not know which one it is talking to.

// If the page script itself fails while starting, every button would
// silently do nothing. Show the failure on the page instead, so it can
// be read without opening devtools.
window.addEventListener("error", (e) => {
  try {
    if (document.getElementById("todo-boot-error")) return;
    const bar = document.createElement("div");
    bar.id = "todo-boot-error";
    bar.textContent = "To Do could not start: " + (e.message || e.error || "unknown error");
    bar.style.cssText = "position:fixed;left:0;right:0;top:0;z-index:9999;background:#b91c1c;color:#fff;font:13px/1.4 sans-serif;padding:10px 14px;";
    (document.body || document.documentElement).appendChild(bar);
  } catch (_) { /* nothing left to try */ }
});

const $ = (id) => document.getElementById(id);

// ---------- Backend: Tauri, or the mock in a plain browser ----------
const isTauri =
  typeof window !== "undefined" &&
  window.__TAURI__ &&
  window.__TAURI__.core &&
  typeof window.__TAURI__.core.invoke === "function";

function invoke(cmd, args) {
  if (isTauri) return window.__TAURI__.core.invoke(cmd, args || {});
  return mockInvoke(cmd, args || {});
}

// ---------- State ----------
let tasks = [];
let settings = {
  theme: "System",
  default_priority: "Medium",
  default_category: "Work",
  default_sort: "Priority",
  confirm_delete: true,
};
let dataPaths = { tasks: null, settings: null, attachments: null };
let filter = "all"; // all | active | done
let searchText = "";
let sortMode = "Priority"; // Priority | DueDate | Manual
let categoryFilter = "All";
let pendingAttachments = []; // { path, name } picked for the new task
let editIndex = null; // index of the task open in the Edit dialog
let editAttachments = []; // working copy while editing
let editSubtasks = []; // working copy while editing
let expandedDesc = new Set(); // task indices showing the full description
let thumbnails = {}; // stored_name -> data URL (image attachments)

// ---------- Small helpers ----------
function todayStr() {
  const d = new Date();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${m}-${day}`;
}
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
function fmtDay(dateStr) {
  if (!dateStr) return "";
  const [y, m, d] = dateStr.split("-").map(Number);
  return `${d} ${MONTHS[m - 1]}`;
}
function fmtReminder(iso) {
  if (!iso) return "";
  const [date, time] = iso.split("T");
  return `${fmtDay(date)}, ${time.slice(0, 5)}`;
}
function dueClass(due, done) {
  if (!due || done) return "";
  if (due < todayStr()) return "overdue";
  if (due === todayStr()) return "today";
  return "";
}
function dueLabel(due, done) {
  if (!due) return "";
  if (due === todayStr()) return done ? "Due today" : "Due today";
  if (due < todayStr()) return `Overdue · ${fmtDay(due)}`;
  return `Due ${fmtDay(due)}`;
}
function priorityRank(p) {
  return p === "High" ? 0 : p === "Medium" ? 1 : 2;
}
function priorityHex(p) {
  return p === "High" ? "#dc4646" : p === "Medium" ? "#e6a028" : "#46aa5a";
}
function esc(s) {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}
function showError(el, msg) {
  if (!msg) { el.hidden = true; el.textContent = ""; return; }
  el.hidden = false;
  el.textContent = msg;
}

// ---------- Theme ----------
// The system theme is a nice-to-have: never let it break the whole
// page if the webview does not offer matchMedia.
function systemPrefersDark() {
  try {
    return typeof window.matchMedia === "function" &&
      !!window.matchMedia("(prefers-color-scheme: dark)").matches;
  } catch (_) {
    return false;
  }
}
function applyTheme() {
  let theme = settings.theme || "System";
  if (theme === "System") {
    theme = systemPrefersDark() ? "Dark" : "Light";
  }
  document.documentElement.dataset.theme = theme.toLowerCase();
}
try {
  const mq = typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-color-scheme: dark)")
    : null;
  if (mq && typeof mq.addEventListener === "function") {
    mq.addEventListener("change", applyTheme);
  } else if (mq && typeof mq.addListener === "function") {
    mq.addListener(applyTheme);
  }
} catch (_) {
  // No live system-theme updates; the saved theme still applies.
}

// ---------- Rendering ----------
function visibleTasks() {
  let list = tasks.map((t, i) => ({ task: t, index: i }));
  if (filter === "active") list = list.filter(({ task }) => !task.done);
  if (filter === "done") list = list.filter(({ task }) => task.done);
  if (categoryFilter !== "All") list = list.filter(({ task }) => task.category === categoryFilter);
  if (searchText) {
    const q = searchText.toLowerCase();
    list = list.filter(({ task }) =>
      task.title.toLowerCase().includes(q) ||
      (task.description || "").toLowerCase().includes(q)
    );
  }
  if (sortMode === "Priority") {
    list.sort((a, b) => {
      const r = priorityRank(a.task.priority) - priorityRank(b.task.priority);
      if (r !== 0) return r;
      const da = a.task.due || "9999-99-99", db = b.task.due || "9999-99-99";
      return da < db ? -1 : da > db ? 1 : 0;
    });
  } else if (sortMode === "DueDate") {
    list.sort((a, b) => {
      const da = a.task.due || "9999-99-99", db = b.task.due || "9999-99-99";
      if (da !== db) return da < db ? -1 : 1;
      return priorityRank(a.task.priority) - priorityRank(b.task.priority);
    });
  }
  return list;
}

function render() {
  applyTheme();
  const total = tasks.length;
  const active = tasks.filter((t) => !t.done).length;
  const done = total - active;
  $("count-all").textContent = total;
  $("count-active").textContent = active;
  $("count-done").textContent = done;
  $("footer-counts").textContent = `${active} remaining · ${done} done`;

  // Category filter options (from the tasks that exist).
  const cats = [...new Set(tasks.map((t) => t.category))].sort();
  const sel = $("category-filter");
  const current = categoryFilter;
  sel.innerHTML = `<option value="All">All</option>` + cats.map((c) => `<option value="${esc(c)}">${esc(c)}</option>`).join("");
  sel.value = cats.includes(current) ? current : "All";
  categoryFilter = sel.value;

  $("sort-by").value = sortMode;
  $("drag-tip").style.display = sortMode === "Manual" ? "none" : "";

  const list = visibleTasks();
  const box = $("task-list");
  box.innerHTML = "";
  $("empty-state").hidden = list.length !== 0 || total !== 0;
  if (total === 0) $("empty-state").hidden = false;

  for (const { task, index } of list) {
    box.appendChild(taskCard(task, index));
  }
  loadThumbnails(list);
}

function taskCard(task, index) {
  const card = document.createElement("article");
  card.className = "task-card" + (task.done ? " done" : "");
  card.draggable = true;
  card.dataset.index = index;

  const grip = document.createElement("span");
  grip.className = "grip";
  grip.title = "Drag to reorder";
  grip.textContent = "⠿";
  card.appendChild(grip);

  const check = document.createElement("button");
  check.className = "check" + (task.done ? " on" : "");
  check.type = "button";
  check.setAttribute("aria-label", task.done ? "Mark as not done" : "Mark as done");
  check.innerHTML = task.done
    ? '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>'
    : "";
  check.addEventListener("click", async () => {
    try { tasks = await invoke("toggle_task", { index }); render(); }
    catch (e) { alert(String(e)); }
  });
  card.appendChild(check);

  const body = document.createElement("div");
  body.className = "task-body";

  const titleRow = document.createElement("div");
  titleRow.className = "task-title-row";
  const dot = document.createElement("span");
  dot.className = "priority-dot";
  dot.style.background = priorityHex(task.priority);
  dot.title = task.priority + " priority";
  titleRow.appendChild(dot);
  const title = document.createElement("span");
  title.className = "task-title";
  title.textContent = task.title;
  titleRow.appendChild(title);
  body.appendChild(titleRow);

  if (task.description) {
    const desc = document.createElement("p");
    desc.className = "task-desc";
    const full = task.description;
    const shown = expandedDesc.has(index) || full.length <= 140 ? full : full.slice(0, 140) + "…";
    desc.textContent = shown;
    if (full.length > 140) {
      const link = document.createElement("button");
      link.className = "more-link";
      link.type = "button";
      link.textContent = expandedDesc.has(index) ? "less" : "more";
      link.addEventListener("click", () => {
        if (expandedDesc.has(index)) expandedDesc.delete(index);
        else expandedDesc.add(index);
        render();
      });
      desc.appendChild(link);
    }
    body.appendChild(desc);
  }

  // Attachments: thumbnails for images, chips for the rest.
  const atts = task.attachments || [];
  if (atts.length) {
    const thumbs = document.createElement("div");
    thumbs.className = "task-thumbs";
    const files = document.createElement("div");
    files.className = "task-files";
    for (const att of atts) {
      if (isImageName(att.original_name)) {
        const img = document.createElement("img");
        img.alt = att.original_name;
        img.dataset.stored = att.stored_name;
        img.src = thumbnails[att.stored_name] || "";
        img.addEventListener("click", () => openAttachment(att.stored_name));
        thumbs.appendChild(img);
      } else {
        const chip = document.createElement("button");
        chip.className = "file-chip";
        chip.type = "button";
        chip.innerHTML = `<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg><span></span>`;
        chip.querySelector("span").textContent = att.original_name;
        chip.addEventListener("click", () => openAttachment(att.stored_name));
        files.appendChild(chip);
      }
    }
    if (thumbs.children.length) body.appendChild(thumbs);
    if (files.children.length) body.appendChild(files);
  }

  // One meta row: due, category, sub-task progress, reminder.
  const meta = document.createElement("div");
  meta.className = "task-meta";
  if (task.due) {
    const due = document.createElement("span");
    due.className = "meta-due " + dueClass(task.due, task.done);
    due.textContent = dueLabel(task.due, task.done);
    meta.appendChild(due);
  }
  const cat = document.createElement("span");
  cat.className = "meta-cat";
  cat.textContent = task.category;
  meta.appendChild(cat);
  const subs = task.subtasks || [];
  if (subs.length) {
    const doneCount = subs.filter((s) => s.done).length;
    const sub = document.createElement("span");
    sub.className = "meta-sub";
    sub.textContent = `${doneCount}/${subs.length} steps`;
    meta.appendChild(sub);
  }
  if (task.reminder) {
    const rem = document.createElement("span");
    rem.className = "meta-remind";
    rem.textContent = "⏰ " + fmtReminder(task.reminder);
    meta.appendChild(rem);
  }
  if (task.recurrence && task.recurrence !== "None") {
    const rec = document.createElement("span");
    rec.textContent = "↻ " + task.recurrence;
    meta.appendChild(rec);
  }
  if (meta.children.length) body.appendChild(meta);

  // Sub-tasks, tickable from the card.
  for (let si = 0; si < subs.length; si++) {
    const sub = subs[si];
    const line = document.createElement("label");
    line.className = "subtask-line" + (sub.done ? " done" : "");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = sub.done;
    box.addEventListener("change", async () => {
      try { tasks = await invoke("toggle_subtask", { index, sub_index: si }); render(); }
      catch (e) { alert(String(e)); }
    });
    line.appendChild(box);
    const span = document.createElement("span");
    span.textContent = sub.title;
    line.appendChild(span);
    body.appendChild(line);
  }

  card.appendChild(body);

  const actions = document.createElement("div");
  actions.className = "task-actions";
  const editBtn = document.createElement("button");
  editBtn.className = "icon-btn";
  editBtn.type = "button";
  editBtn.title = "Edit";
  editBtn.setAttribute("aria-label", "Edit task");
  editBtn.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z"/></svg>';
  editBtn.addEventListener("click", () => openEdit(index));
  actions.appendChild(editBtn);
  const delBtn = document.createElement("button");
  delBtn.className = "icon-btn danger";
  delBtn.type = "button";
  delBtn.title = "Delete";
  delBtn.setAttribute("aria-label", "Delete task");
  delBtn.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg>';
  delBtn.addEventListener("click", () => askDelete(index));
  actions.appendChild(delBtn);
  card.appendChild(actions);

  // Drag-to-reorder, only when the drag starts on the grip.
  card.addEventListener("dragstart", (e) => {
    if (!e.target.closest(".grip")) { e.preventDefault(); return; }
    e.dataTransfer.setData("text/plain", String(index));
    e.dataTransfer.effectAllowed = "move";
    card.classList.add("dragging");
  });
  card.addEventListener("dragend", () => card.classList.remove("dragging"));
  card.addEventListener("dragover", (e) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    card.classList.add("drop-target");
  });
  card.addEventListener("dragleave", () => card.classList.remove("drop-target"));
  card.addEventListener("drop", async (e) => {
    e.preventDefault();
    card.classList.remove("drop-target");
    const from = Number(e.dataTransfer.getData("text/plain"));
    const to = index;
    if (Number.isNaN(from) || from === to) return;
    try {
      tasks = await invoke("move_task", { from, to });
      sortMode = "Manual";
      render();
    } catch (err) { alert(String(err)); }
  });

  return card;
}

function isImageName(name) {
  const n = (name || "").toLowerCase();
  return n.endsWith(".png") || n.endsWith(".jpg") || n.endsWith(".jpeg") ||
    n.endsWith(".gif") || n.endsWith(".webp") || n.endsWith(".bmp");
}

async function loadThumbnails(list) {
  for (const { task } of list) {
    for (const att of task.attachments || []) {
      if (isImageName(att.original_name) && !thumbnails[att.stored_name]) {
        try {
          const data = await invoke("attachment_thumbnail", { stored_name: att.stored_name });
          thumbnails[att.stored_name] = data;
          const img = document.querySelector(`img[data-stored="${CSS.escape(att.stored_name)}"]`);
          if (img) img.src = data;
        } catch (_) { /* not an image after all — leave the chip out */ }
      }
    }
  }
}

async function openAttachment(storedName) {
  try { await invoke("open_attachment", { stored_name: storedName }); }
  catch (e) { alert(String(e)); }
}

// ---------- Add form ----------
function renderPendingAttachments() {
  const box = $("pending-attachments");
  box.innerHTML = "";
  box.hidden = pendingAttachments.length === 0;
  for (let i = 0; i < pendingAttachments.length; i++) {
    const chip = document.createElement("span");
    chip.className = "pending-chip";
    chip.textContent = pendingAttachments[i].name;
    const x = document.createElement("button");
    x.type = "button";
    x.textContent = "×";
    x.setAttribute("aria-label", "Remove attachment");
    x.addEventListener("click", () => {
      pendingAttachments.splice(i, 1);
      renderPendingAttachments();
    });
    chip.appendChild(x);
    box.appendChild(chip);
  }
}

async function submitAdd(e) {
  e.preventDefault();
  const title = $("new-title").value;
  const category = $("new-category").value === "__custom"
    ? $("new-custom-category").value
    : $("new-category").value;
  const input = {
    title,
    due: $("new-due").value,
    priority: $("new-priority").value,
    category,
    description: $("new-description").value,
    reminder: pickerToSpace($("new-reminder").value),
    recurrence: $("new-recurrence").value,
    attachSources: pendingAttachments.map((a) => a.path),
  };
  try {
    tasks = await invoke("add_task", { input });
    // Clear the form for the next task.
    $("new-title").value = "";
    $("new-description").value = "";
    $("new-due").value = "";
    $("new-reminder").value = "";
    $("new-custom-category").value = "";
    pendingAttachments = [];
    renderPendingAttachments();
    showError($("add-error"), null);
    showError($("add-date-error"), null);
    $("new-title").focus();
    render();
  } catch (err) {
    const msg = String(err);
    // Show it where it can be seen: the always-visible error line,
    // not the one inside the (possibly closed) Details panel.
    showError($("add-error"), msg);
    // If it is about a date, open Details so the date fields are visible.
    if (!msg.toLowerCase().includes("name")) {
      $("add-details").hidden = false;
      $("btn-details").setAttribute("aria-expanded", "true");
    }
  }
}

// ---------- Delete (with confirm when the setting says so) ----------
let pendingDeleteIndex = null;
function askDelete(index) {
  if (!settings.confirm_delete) { doDelete(index); return; }
  pendingDeleteIndex = index;
  $("confirm-text").textContent = `Delete "${tasks[index].title}"?`;
  $("confirm-dialog").showModal();
}
async function doDelete(index) {
  try { tasks = await invoke("delete_task", { index }); render(); }
  catch (e) { alert(String(e)); }
}

// ---------- Edit dialog ----------
// The reminder is stored as ISO ("2026-12-01T09:30:00"). The
// datetime-local picker wants "2026-12-01T09:30"; the add form sends
// the backend the space form "2026-12-01 09:30"; an edited task carries
// the ISO form. One helper per direction keeps them from drifting.
function isoToPicker(iso) {
  if (!iso) return "";
  return iso.slice(0, 16); // "2026-12-01T09:30"
}
function pickerToSpace(v) {
  const t = (v || "").trim();
  if (!t) return "";
  return t.replace("T", " "); // "2026-12-01 09:30"
}
function pickerToIso(v) {
  const t = (v || "").trim();
  if (!t) return null;
  return t + ":00"; // "2026-12-01T09:30:00"
}
// A date "YYYY-MM-DD" a number of days from today, in local time.
function dateOffset(days) {
  const d = new Date();
  d.setDate(d.getDate() + days);
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${m}-${day}`;
}

function openEdit(index) {
  editIndex = index;
  const task = tasks[index];
  editAttachments = (task.attachments || []).map((a) => ({ ...a }));
  editSubtasks = (task.subtasks || []).map((s) => ({ ...s }));
  $("edit-title").value = task.title;
  $("edit-description").value = task.description || "";
  $("edit-due").value = task.due || "";
  $("edit-priority").value = task.priority;
  $("edit-category").value = task.category;
  $("edit-reminder").value = isoToPicker(task.reminder);
  $("edit-recurrence").value = task.recurrence;
  $("edit-subtask-input").value = "";
  showError($("edit-error"), null);
  renderEditAttachments();
  renderEditSubtasks();
  $("edit-dialog").showModal();
  $("edit-title").focus();
}

function renderEditAttachments() {
  const box = $("edit-attachment-list");
  box.innerHTML = "";
  editAttachments.forEach((att, i) => {
    const row = document.createElement("div");
    row.className = "edit-attachment-row";
    if (isImageName(att.original_name) && thumbnails[att.stored_name]) {
      const img = document.createElement("img");
      img.src = thumbnails[att.stored_name];
      img.alt = att.original_name;
      row.appendChild(img);
    }
    const name = document.createElement("span");
    name.textContent = att.original_name;
    row.appendChild(name);
    const openBtn = document.createElement("button");
    openBtn.className = "btn btn-ghost btn-small";
    openBtn.type = "button";
    openBtn.textContent = "Open";
    openBtn.addEventListener("click", () => openAttachment(att.stored_name));
    row.appendChild(openBtn);
    const rm = document.createElement("button");
    rm.className = "btn btn-ghost btn-small";
    rm.type = "button";
    rm.textContent = "Remove";
    rm.addEventListener("click", () => {
      editAttachments.splice(i, 1);
      renderEditAttachments();
    });
    row.appendChild(rm);
    box.appendChild(row);
  });
}

function renderEditSubtasks() {
  const box = $("edit-subtask-list");
  box.innerHTML = "";
  editSubtasks.forEach((sub, i) => {
    const line = document.createElement("label");
    line.className = "subtask-line" + (sub.done ? " done" : "");
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = sub.done;
    cb.addEventListener("change", () => { sub.done = cb.checked; renderEditSubtasks(); });
    line.appendChild(cb);
    const span = document.createElement("span");
    span.textContent = sub.title;
    line.appendChild(span);
    const rm = document.createElement("button");
    rm.className = "icon-btn danger";
    rm.type = "button";
    rm.textContent = "×";
    rm.setAttribute("aria-label", "Delete step");
    rm.addEventListener("click", () => {
      editSubtasks.splice(i, 1);
      renderEditSubtasks();
    });
    line.appendChild(rm);
    box.appendChild(line);
  });
}

async function saveEdit(e) {
  e.preventDefault();
  const title = $("edit-title").value.trim();
  if (!title) { showError($("edit-error"), "Type a task name first."); return; }
  const due = $("edit-due").value.trim();
  const reminderPicker = $("edit-reminder").value.trim();
  const reminderSpace = pickerToSpace(reminderPicker);
  if (due && !/^\d{4}-\d{2}-\d{2}$/.test(due)) {
    showError($("edit-error"), "Use YYYY-MM-DD for the due date.");
    return;
  }
  if (reminderSpace && !/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}$/.test(reminderSpace)) {
    showError($("edit-error"), "Pick a valid reminder date and time.");
    return;
  }
  const old = tasks[editIndex];
  const task = {
    title,
    done: old.done,
    due: due || null,
    priority: $("edit-priority").value,
    category: $("edit-category").value.trim() || "Other",
    description: $("edit-description").value,
    attachments: editAttachments,
    reminder: pickerToIso(reminderPicker),
    reminder_fired: old.reminder_fired,
    recurrence: $("edit-recurrence").value,
    subtasks: editSubtasks,
  };
  try {
    tasks = await invoke("update_task", { index: editIndex, task });
    $("edit-dialog").close();
    render();
  } catch (err) {
    showError($("edit-error"), String(err));
  }
}

// ---------- Settings ----------
function renderSettings() {
  $("set-theme").value = settings.theme;
  $("set-default-priority").value = settings.default_priority;
  $("set-default-category").value = settings.default_category;
  $("set-default-sort").value = settings.default_sort;
  $("set-confirm-delete").checked = settings.confirm_delete;
  $("path-tasks").textContent = dataPaths.tasks || "—";
  $("path-settings").textContent = dataPaths.settings || "—";
  $("path-attachments").textContent = dataPaths.attachments || "—";
}

async function saveSettingsFromForm() {
  settings = {
    theme: $("set-theme").value,
    default_priority: $("set-default-priority").value,
    default_category: $("set-default-category").value.trim() || "Work",
    default_sort: $("set-default-sort").value,
    confirm_delete: $("set-confirm-delete").checked,
  };
  try {
    await invoke("save_settings", { settings });
    applyTheme();
  } catch (e) { alert(String(e)); }
}

// ---------- Tabs ----------
function showView(name) {
  $("view-tasks").hidden = name !== "tasks";
  $("view-settings").hidden = name !== "settings";
  $("tab-tasks").classList.toggle("active", name === "tasks");
  $("tab-settings").classList.toggle("active", name === "settings");
  if (name === "settings") renderSettings();
}

// ---------- Mock backend (plain browser only) ----------
function mockStore() {
  if (window.__mock) return window.__mock;
  const d = (offset) => {
    const dt = new Date();
    dt.setDate(dt.getDate() + offset);
    return dt.toISOString().slice(0, 10);
  };
  window.__mock = {
    tasks: [
      {
        title: "Prepare the SEMS soutenance deck",
        done: false, due: d(4), priority: "High", category: "Work",
        description: "15 minutes, decision-support first: the dashboard is the cockpit. Keep the payroll numbers from November (brute 31 700, nette 26 928,09) on one slide.",
        attachments: [{ stored_name: "deck-notes-1.png", original_name: "deck-notes.png" }],
        reminder: null, reminder_fired: false, recurrence: "None",
        subtasks: [
          { title: "Outline: problem, decision-support, demo", done: true },
          { title: "Payroll slide with the November figures", done: false },
          { title: "Rehearse once out loud", done: false },
        ],
      },
      {
        title: "Review BD Chapter 1 before class",
        done: false, due: d(0), priority: "Medium", category: "Work",
        description: "BD vs SGBD, the 7 functions, Sara's file-based example. The trap: WHERE never filters an aggregate.",
        attachments: [], reminder: null, reminder_fired: false, recurrence: "None",
        subtasks: [],
      },
      {
        title: "Water the plants",
        done: false, due: d(0), priority: "Low", category: "Personal",
        description: "Use the green can.",
        attachments: [], reminder: d(0) + "T08:00:00", reminder_fired: false, recurrence: "Daily",
        subtasks: [{ title: "Balcony", done: false }],
      },
      {
        title: "Buy milk",
        done: true, due: null, priority: "Low", category: "Personal",
        description: "", attachments: [], reminder: null, reminder_fired: false,
        recurrence: "None", subtasks: [],
      },
    ],
    settings: {
      theme: "System", default_priority: "Medium", default_category: "Work",
      default_sort: "Priority", confirm_delete: true,
    },
  };
  return window.__mock;
}

async function mockInvoke(cmd, args) {
  const m = mockStore();
  const ok = (v) => v;
  const fail = (msg) => { throw new Error(msg); };
  switch (cmd) {
    case "get_state":
      return ok({ tasks: m.tasks, settings: m.settings });
    case "get_data_paths":
      return ok({
        tasks: "/home/youss/.local/share/todo-app/tasks.json",
        settings: "/home/youss/.local/share/todo-app/settings.json",
        attachments: "/home/youss/.local/share/todo-app/attachments",
      });
    case "add_task": {
      const inp = args.input;
      if (!inp.title.trim()) fail("Type a task name first.");
      if (inp.due && !/^\d{4}-\d{2}-\d{2}$/.test(inp.due.trim())) fail("Use YYYY-MM-DD for the due date.");
      if (inp.reminder && !/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}$/.test(inp.reminder.trim())) fail("Use YYYY-MM-DD HH:MM for the reminder.");
      const task = {
        title: inp.title.trim(), done: false,
        due: inp.due.trim() || null, priority: inp.priority,
        category: inp.category.trim() || "Other",
        description: inp.description.trim(),
        attachments: (inp.attachSources || []).map((p) => ({
          stored_name: p.split("/").pop(), original_name: p.split("/").pop(),
        })),
        reminder: inp.reminder.trim() ? inp.reminder.trim().replace(" ", "T") + ":00" : null,
        reminder_fired: false, recurrence: inp.recurrence, subtasks: [],
      };
      m.tasks.push(task);
      return ok(m.tasks);
    }
    case "update_task": {
      if (!args.task.title.trim()) fail("Type a task name first.");
      m.tasks[args.index] = args.task;
      return ok(m.tasks);
    }
    case "delete_task":
      m.tasks.splice(args.index, 1);
      return ok(m.tasks);
    case "toggle_task": {
      const t = m.tasks[args.index];
      t.done = !t.done;
      if (t.done && t.recurrence !== "None") {
        const next = JSON.parse(JSON.stringify(t));
        next.done = false;
        next.reminder_fired = false;
        next.subtasks = next.subtasks.map((s) => ({ title: s.title, done: false }));
        const base = next.due ? new Date(next.due + "T12:00:00") : new Date();
        if (next.recurrence === "Daily") base.setDate(base.getDate() + 1);
        if (next.recurrence === "Weekly") base.setDate(base.getDate() + 7);
        if (next.recurrence === "Monthly") base.setMonth(base.getMonth() + 1);
        next.due = base.toISOString().slice(0, 10);
        m.tasks.push(next);
      }
      return ok(m.tasks);
    }
    case "clear_completed":
      m.tasks = m.tasks.filter((t) => !t.done);
      return ok(m.tasks);
    case "clear_all":
      m.tasks = [];
      return ok(m.tasks);
    case "move_task": {
      const [t] = m.tasks.splice(args.from, 1);
      m.tasks.splice(args.to, 0, t);
      return ok(m.tasks);
    }
    case "add_subtask":
      m.tasks[args.index].subtasks.push({ title: args.title, done: false });
      return ok(m.tasks);
    case "toggle_subtask": {
      const s = m.tasks[args.index].subtasks[args.sub_index];
      s.done = !s.done;
      return ok(m.tasks);
    }
    case "delete_subtask":
      m.tasks[args.index].subtasks.splice(args.sub_index, 1);
      return ok(m.tasks);
    case "pick_file":
      return ok("/home/youss/Pictures/note.png");
    case "attach_to_task":
      m.tasks[args.index].attachments.push({
        stored_name: args.source.split("/").pop(),
        original_name: args.source.split("/").pop(),
      });
      return ok(m.tasks);
    case "remove_attachment":
      m.tasks[args.index].attachments.splice(args.att_index, 1);
      return ok(m.tasks);
    case "open_attachment":
      return ok(null);
    case "attachment_thumbnail": {
      // A small teal placeholder so the preview shows a thumbnail.
      const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='96' height='96'><rect width='96' height='96' rx='12' fill='#0f766e'/><path d='M28 52l14 14 28-30' stroke='white' stroke-width='8' fill='none' stroke-linecap='round' stroke-linejoin='round'/></svg>`;
      return ok("data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg));
    }
    case "save_settings":
      m.settings = args.settings;
      return ok(null);
    case "export_tasks":
      return ok("/home/youss/.local/share/todo-app/tasks-export.json");
    default:
      fail("Unknown command: " + cmd);
  }
}

// ---------- Wire up ----------
function init() {
  // Today's date in the header.
  const now = new Date();
  $("today-date").textContent = now.toLocaleDateString("en-GB", {
    weekday: "long", day: "numeric", month: "long",
  });

  $("add-form").addEventListener("submit", submitAdd);
  $("btn-details").addEventListener("click", () => {
    const details = $("add-details");
    const open = details.hidden;
    details.hidden = !open;
    $("btn-details").setAttribute("aria-expanded", String(open));
  });
  $("new-title").addEventListener("input", () => showError($("add-error"), null));
  $("new-due").addEventListener("input", () => { showError($("add-date-error"), null); showError($("add-error"), null); });
  $("new-reminder").addEventListener("input", () => { showError($("add-date-error"), null); showError($("add-error"), null); });
  // Quick due dates: Today / Tomorrow / Next week.
  document.querySelectorAll("[data-due-days]").forEach((btn) => {
    btn.addEventListener("click", () => {
      $("new-due").value = dateOffset(Number(btn.dataset.dueDays));
      showError($("add-date-error"), null);
    });
  });
  // Keyboard shortcuts: / focuses search, n starts a new task.
  // Ignored while typing in any field.
  document.addEventListener("keydown", (e) => {
    const tag = (e.target.tagName || "").toLowerCase();
    if (tag === "input" || tag === "textarea" || tag === "select" || e.target.isContentEditable) return;
    if (e.key === "/") { e.preventDefault(); $("search").focus(); }
    if (e.key === "n") { e.preventDefault(); $("new-title").focus(); }
  });
  $("new-category").addEventListener("change", () => {
    $("custom-category-wrap").hidden = $("new-category").value !== "__custom";
    if ($("new-category").value === "__custom") $("new-custom-category").focus();
  });
  $("btn-attach").addEventListener("click", async () => {
    try {
      const path = await invoke("pick_file", {});
      if (!path) return;
      pendingAttachments.push({ path, name: path.split("/").pop() });
      renderPendingAttachments();
    } catch (e) { alert(String(e)); }
  });

  document.querySelectorAll(".filter-tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".filter-tab").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      filter = btn.dataset.filter;
      render();
    });
  });
  $("search").addEventListener("input", (e) => { searchText = e.target.value; render(); });
  $("sort-by").addEventListener("change", (e) => { sortMode = e.target.value; render(); });
  $("category-filter").addEventListener("change", (e) => { categoryFilter = e.target.value; render(); });
  $("btn-clear-completed").addEventListener("click", async () => {
    try { tasks = await invoke("clear_completed", {}); render(); }
    catch (e) { alert(String(e)); }
  });

  $("tab-tasks").addEventListener("click", () => showView("tasks"));
  $("tab-settings").addEventListener("click", () => showView("settings"));

  ["set-theme", "set-default-priority", "set-default-category", "set-default-sort", "set-confirm-delete"]
    .forEach((id) => $(id).addEventListener("change", saveSettingsFromForm));
  $("btn-export").addEventListener("click", async () => {
    try {
      const path = await invoke("export_tasks", {});
      const note = $("export-note");
      note.hidden = false;
      note.textContent = "Exported to " + path;
    } catch (e) { alert(String(e)); }
  });
  $("btn-clear-all").addEventListener("click", async () => {
    if (!window.confirm("Delete every task? This cannot be undone.")) return;
    try { tasks = await invoke("clear_all", {}); render(); }
    catch (e) { alert(String(e)); }
  });

  $("edit-form").addEventListener("submit", saveEdit);
  $("edit-cancel").addEventListener("click", () => $("edit-dialog").close());
  $("edit-attach").addEventListener("click", async () => {
    try {
      const path = await invoke("pick_file", {});
      if (!path) return;
      if (isTauri) {
        tasks = await invoke("attach_to_task", { index: editIndex, source: path });
        const task = tasks[editIndex];
        editAttachments = (task.attachments || []).map((a) => ({ ...a }));
      } else {
        editAttachments.push({
          stored_name: path.split("/").pop(),
          original_name: path.split("/").pop(),
        });
      }
      renderEditAttachments();
    } catch (e) { alert(String(e)); }
  });
  $("edit-subtask-add").addEventListener("click", () => {
    const title = $("edit-subtask-input").value.trim();
    if (!title) return;
    editSubtasks.push({ title, done: false });
    $("edit-subtask-input").value = "";
    renderEditSubtasks();
  });
  $("edit-subtask-input").addEventListener("keydown", (e) => {
    if (e.key === "Enter") { e.preventDefault(); $("edit-subtask-add").click(); }
  });

  $("confirm-yes").addEventListener("click", () => {
    if (pendingDeleteIndex !== null) doDelete(pendingDeleteIndex);
    pendingDeleteIndex = null;
  });

  // Load the real state, then render.
  (async () => {
    try {
      const state = await invoke("get_state", {});
      tasks = state.tasks || [];
      settings = { ...settings, ...(state.settings || {}) };
      sortMode = settings.default_sort || "Priority";
      try { dataPaths = await invoke("get_data_paths", {}); } catch (_) {}
    } catch (e) {
      tasks = [];
    }
    render();
  })();
  window.__todoReady = true;
}

// The page is parsed by the time this script runs, but be safe: if the
// event already fired, start now instead of waiting for one that
// never comes.
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", init);
} else {
  init();
}
