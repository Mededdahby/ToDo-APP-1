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
let filter = "all"; // all | active | done (All view only)
let searchText = "";
let sortMode = "Priority"; // Priority | DueDate | Manual
let categoryFilter = "All";
let tagFilter = null; // tag name (without #) or null: show only tasks carrying it
let pendingAttachments = []; // { path, name } picked for the new task
let editIndex = null; // index of the task open in the Edit dialog
let editAttachments = []; // working copy while editing
let editSubtasks = []; // working copy while editing
let expandedDesc = new Set(); // task indices showing the full description
let thumbnails = {}; // stored_name -> data URL (image attachments)
let view = "today"; // today | upcoming | overdue | all | completed | settings
let focusIndex = null; // index of the task in focus, or null
let viewBeforeFocus = "today"; // view to return to when focus closes
// Pomodoro timer (Focus view). Timestamp-based: when running, endAt is
// the moment the current session ends and the remaining time is computed
// from Date.now() on every tick, so a throttled tab cannot drift it.
// lengthMs is the session's length when it started (the ring's full
// circle); remainingMs is the leftover while paused.
let POMO_WORK_MS = 25 * 60 * 1000;
let POMO_BREAK_MS = 5 * 60 * 1000;
const POMO_ADD_MS = 5 * 60 * 1000;
const POMO_ROUNDS = 4;
const POMO_RING_C = 703.7; // 2 * PI * 112, the timer ring's circumference
let pomo = null; // { phase, session, lengthMs, remainingMs, endAt, running, note, taskIndex } or null
let lastShown = []; // { task, index } currently on screen (for thumbnails)
let draggedCard = null; // card being dragged (for same-group drops)
let draggedGroup = null; // its group container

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
// A duration in minutes, as a human would say it: 45 → "45 min",
// 60 → "1h", 90 → "1h 30m", 120 → "2h".
function fmtMinutes(mins) {
  if (mins == null) return "";
  if (mins < 60) return `${mins} min`;
  const h = Math.floor(mins / 60), m = mins % 60;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}
// One tag, cleaned up the same way the Rust backend does it: trim,
// lowercase, drop a leading '#', keep only letters, digits, '-' and
// '_', at most 30 characters. Returns "" for a tag with nothing left.
function normalizeTag(raw) {
  let tag = String(raw ?? "").trim().toLowerCase();
  if (tag.startsWith("#")) tag = tag.slice(1);
  tag = [...tag].filter((c) => /[\p{L}\p{N}_-]/u.test(c)).join("");
  return [...tag].slice(0, 30).join("");
}
// A list of raw tags, normalised: empties and duplicates dropped
// (first occurrence wins), at most 10.
function normalizeTags(list) {
  const out = [];
  for (const raw of list || []) {
    const tag = normalizeTag(raw);
    if (!tag || out.includes(tag)) continue;
    out.push(tag);
    if (out.length >= 10) break;
  }
  return out;
}
// Split a tags field ("groceries, urgent" or "#groceries #urgent")
// into normalised tags.
function parseTagsField(value) {
  return normalizeTags(String(value || "").split(/[,\s]+/));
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
function greeting() {
  const h = new Date().getHours();
  if (h >= 5 && h < 12) return "Good morning";
  if (h >= 12 && h < 18) return "Good afternoon";
  if (h >= 18 && h < 23) return "Good evening";
  return "Good night";
}
// One stable colour per category, for the sidebar list dots.
const CAT_COLORS = ["#0f766e", "#d9930d", "#7c6bb3", "#2f9e57", "#3b82c4", "#c4537a"];
function catColor(name) {
  let h = 0;
  for (const ch of String(name)) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return CAT_COLORS[h % CAT_COLORS.length];
}

// ---------- Task groups (smart views) ----------
// "Today" means: due today or overdue. Overdue is a subset of it.
function isOverdue(t) { return !t.done && !!t.due && t.due < todayStr(); }
function isDueToday(t) { return !!t.due && t.due === todayStr(); }
function isUpcoming(t) { return !t.done && !!t.due && t.due > todayStr(); }
function allIndexed() { return tasks.map((task, index) => ({ task, index })); }
function todayScope() {
  return allIndexed().filter(({ task }) => task.due && task.due <= todayStr());
}
// Today's estimated load, in minutes: the estimates of the not-done
// tasks due today or overdue. A task with no estimate contributes 0 —
// no time is invented for it.
function dayLoadMinutes() {
  const today = todayStr();
  let total = 0;
  for (const t of tasks) {
    if (!t.done && t.due && t.due <= today && t.estimate_minutes) {
      total += t.estimate_minutes;
    }
  }
  return total;
}
function sortedByPriorityThenDue(list) {
  return [...list].sort((a, b) => {
    const r = priorityRank(a.task.priority) - priorityRank(b.task.priority);
    if (r !== 0) return r;
    const da = a.task.due || "9999-99-99", db = b.task.due || "9999-99-99";
    return da < db ? -1 : da > db ? 1 : 0;
  });
}
// The single most important task right now: highest priority among the
// not-done tasks that are overdue or due today.
function bigOne() {
  const cands = allIndexed().filter(({ task }) => !task.done && task.due && task.due <= todayStr());
  return sortedByPriorityThenDue(cands)[0] || null;
}
// The next task after the focused one, for the "Next up" line.
function nextUp(excludeIndex) {
  const cands = allIndexed().filter(({ task, index }) =>
    !task.done && index !== excludeIndex && task.due && task.due <= todayStr());
  const sorted = sortedByPriorityThenDue(cands);
  if (sorted.length) return sorted[0];
  const any = allIndexed().filter(({ task, index }) => !task.done && index !== excludeIndex);
  return sortedByPriorityThenDue(any)[0] || null;
}

// ---------- Streaks & stats ----------
// A task counts toward a day only if its completed_at equals that
// day. Tasks done before this field existed have completed_at null
// and count toward no day — they are not silently counted as today.
function completionCounts() {
  const counts = {};
  for (const t of tasks) {
    if (t.done && t.completed_at) {
      counts[t.completed_at] = (counts[t.completed_at] || 0) + 1;
    }
  }
  return counts;
}
// The last 7 days, oldest first: { date, label, count }.
function weekCounts() {
  const counts = completionCounts();
  const out = [];
  for (let i = 6; i >= 0; i--) {
    const ds = dateOffset(-i);
    // Noon avoids DST edges when finding the weekday.
    const weekday = new Date(ds + "T12:00:00").getDay();
    out.push({ date: ds, label: "SMTWTFS"[weekday], count: counts[ds] || 0 });
  }
  return out;
}
// Consecutive days with at least one completion, ending today — or
// yesterday, if nothing is done yet today (the streak is still alive).
function computeStreak() {
  const counts = completionCounts();
  let cursor = counts[todayStr()] ? 0 : (counts[dateOffset(-1)] ? -1 : null);
  if (cursor === null) return 0;
  let streak = 0;
  while (counts[dateOffset(cursor)]) { streak++; cursor--; }
  return streak;
}
function renderStats() {
  const counts = completionCounts();
  let doneWeek = 0;
  for (let i = 0; i < 7; i++) doneWeek += counts[dateOffset(-i)] || 0;
  const streak = computeStreak();

  const line = $("streak-line");
  line.innerHTML = "";
  if (streak > 0) {
    line.appendChild(document.createTextNode("🔥 "));
    const b = document.createElement("b");
    b.textContent = `${streak}-day streak`;
    line.appendChild(b);
    line.appendChild(document.createTextNode(" — keep it going."));
  } else {
    line.textContent = "No streak yet — finish one task today.";
  }

  const week = weekCounts();
  const max = Math.max(1, ...week.map((w) => w.count));
  const chart = $("week-chart");
  chart.innerHTML = "";
  week.forEach((w, i) => {
    const col = document.createElement("div");
    col.className = "week-col";
    const bar = document.createElement("div");
    bar.className = "week-bar" + (i === week.length - 1 ? " today" : "");
    // A 0 day is a flat baseline, not a missing bar.
    bar.style.height = Math.max(3, Math.round((w.count / max) * 26)) + "px";
    bar.title = `${w.count} done · ${fmtDay(w.date)}`;
    col.appendChild(bar);
    const lab = document.createElement("div");
    lab.className = "week-lbl";
    lab.textContent = w.label;
    col.appendChild(lab);
    chart.appendChild(col);
  });
  $("week-cap").textContent = `Done this week: ${doneWeek}`;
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
// Only the tasks carrying the active tag filter (all of them when
// no tag filter is set). Used by every view, not just All.
function tagged(list) {
  if (!tagFilter) return list;
  return list.filter(({ task }) => (task.tags || []).includes(tagFilter));
}

function visibleTasks() {
  let list = allIndexed();
  if (filter === "active") list = list.filter(({ task }) => !task.done);
  if (filter === "done") list = list.filter(({ task }) => task.done);
  if (categoryFilter !== "All") list = list.filter(({ task }) => task.category === categoryFilter);
  list = tagged(list);
  if (searchText) {
    const q = searchText.toLowerCase();
    list = list.filter(({ task }) =>
      task.title.toLowerCase().includes(q) ||
      (task.description || "").toLowerCase().includes(q)
    );
  }
  if (sortMode === "Priority") {
    list = sortedByPriorityThenDue(list);
  } else if (sortMode === "DueDate") {
    list = [...list].sort((a, b) => {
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
  // Filter-tab counts (All view).
  $("count-all").textContent = total;
  $("count-active").textContent = active;
  $("count-done").textContent = done;
  $("footer-counts").textContent = `${active} remaining · ${done} done`;

  // Sidebar counts.
  $("side-count-today").textContent = tasks.filter(isDueToday).length;
  $("side-count-upcoming").textContent = tasks.filter(isUpcoming).length;
  $("side-count-overdue").textContent = tasks.filter(isOverdue).length;
  $("side-count-all").textContent = total;
  $("side-count-done").textContent = done;

  // Category filter options (from the tasks that exist).
  const cats = [...new Set(tasks.map((t) => t.category))].sort();
  const sel = $("category-filter");
  const current = categoryFilter;
  sel.innerHTML = `<option value="All">All</option>` + cats.map((c) => `<option value="${esc(c)}">${esc(c)}</option>`).join("");
  sel.value = cats.includes(current) ? current : "All";
  categoryFilter = sel.value;

  renderSideLists();
  renderRing();
  renderStats();
  renderHeader();
  // Tag filter bar: shown when a tag filter is active, in every view.
  const tagBar = $("tag-filter-bar");
  if (tagFilter) {
    tagBar.hidden = false;
    $("tag-filter-label").textContent = "#" + tagFilter;
  } else {
    tagBar.hidden = true;
  }
  renderActiveView();
  if (focusIndex !== null) renderFocus();
  loadThumbnails(lastShown);
}

function renderSideLists() {
  const box = $("side-lists");
  box.innerHTML = "";
  const counts = {};
  for (const t of tasks) counts[t.category] = (counts[t.category] || 0) + 1;
  const cats = Object.keys(counts).sort();
  if (!cats.length) {
    const p = document.createElement("p");
    p.className = "side-empty";
    p.textContent = "No lists yet.";
    box.appendChild(p);
    return;
  }
  for (const c of cats) {
    const b = document.createElement("button");
    b.className = "side-item" + (view === "all" && categoryFilter === c ? " active" : "");
    b.type = "button";
    const dot = document.createElement("span");
    dot.className = "side-cat-dot";
    dot.style.background = catColor(c);
    b.appendChild(dot);
    const lbl = document.createElement("span");
    lbl.className = "lbl";
    lbl.textContent = c;
    b.appendChild(lbl);
    const n = document.createElement("span");
    n.className = "count";
    n.textContent = counts[c];
    b.appendChild(n);
    b.addEventListener("click", () => {
      categoryFilter = c;
      setView("all");
    });
    box.appendChild(b);
  }
}

// The "Today" ring: how much of what's due today (or overdue) is done.
function renderRing() {
  const scope = todayScope();
  const doneN = scope.filter(({ task }) => task.done).length;
  const total = scope.length;
  const pct = total === 0 ? 0 : Math.round((doneN / total) * 100);
  const C = 150.8; // 2 * PI * 24
  $("ring-arc").style.strokeDashoffset = String(C * (1 - pct / 100));
  $("ring-pct").textContent = pct + "%";
  $("ring-num").textContent = `${doneN} of ${total}`;
  $("ring-lbl").innerHTML = total === 0
    ? "Nothing due today."
    : `done today —<br><b>${total - doneN} to go.</b>`;
}

function renderHeader() {
  const now = new Date();
  $("head-date").textContent = now.toLocaleDateString("en-GB", {
    weekday: "long", day: "numeric", month: "long", year: "numeric",
  }).toUpperCase();
  const overdueN = tasks.filter(isOverdue).length;
  const todayN = tasks.filter(isDueToday).length;
  const upcomingN = tasks.filter(isUpcoming).length;
  const total = tasks.length;
  const done = tasks.filter((t) => t.done).length;
  const head = $("head-title");
  const sub = $("head-sub");
  const prog = $("head-progress");
  head.classList.remove("overdue-title");
  if (view === "today") {
    head.textContent = `${greeting()}, Youness.`;
    if (overdueN === 0 && todayN === 0) {
      sub.textContent = "Nothing due today — you're all clear.";
    } else {
      const big = bigOne();
      let html = `You have <b>${todayN} task${todayN === 1 ? "" : "s"} today</b> and <b>${overdueN} overdue</b>.`;
      if (big) {
        const title = big.task.title.length > 48
          ? big.task.title.slice(0, 48) + "…"
          : big.task.title;
        html += ` The big one is <b>${esc(title)}</b> — it goes first.`;
      }
      sub.innerHTML = html;
    }
    const scope = todayScope();
    const doneN = scope.filter(({ task }) => task.done).length;
    const scopeTotal = scope.length;
    const pct = scopeTotal === 0 ? 0 : Math.round((doneN / scopeTotal) * 100);
    prog.hidden = false;
    $("head-progress-num").innerHTML = `${doneN}<span> / ${scopeTotal}</span>`;
    $("head-progress-bar").style.width = pct + "%";
    $("head-progress-cap").textContent = `${pct}% of today done`;
  } else if (view === "upcoming") {
    head.textContent = "Upcoming";
    sub.textContent = upcomingN === 0
      ? "Nothing scheduled after today."
      : `${upcomingN} task${upcomingN === 1 ? "" : "s"} scheduled after today.`;
    prog.hidden = true;
  } else if (view === "overdue") {
    head.textContent = "Overdue";
    head.classList.add("overdue-title");
    sub.textContent = overdueN === 0
      ? "Nothing overdue — nice."
      : `${overdueN} overdue task${overdueN === 1 ? "" : "s"} — oldest first.`;
    prog.hidden = true;
  } else if (view === "all") {
    head.textContent = "All tasks";
    sub.textContent = `${total} task${total === 1 ? "" : "s"} · ${done} done.`;
    prog.hidden = true;
  } else if (view === "completed") {
    head.textContent = "Completed";
    sub.textContent = done === 0
      ? "Nothing completed yet."
      : `${done} done task${done === 1 ? "" : "s"}.`;
    prog.hidden = true;
  }
  // Day load: only on the Today view, and only when at least one
  // task today carries an estimate. It is re-rendered with every
  // state change, so it stays live as tasks are added, ticked or edited.
  const load = dayLoadMinutes();
  const loadEl = $("head-load");
  if (view === "today" && load > 0) {
    loadEl.hidden = false;
    loadEl.innerHTML = `Today's load: <b>${fmtMinutes(load)}</b>`;
  } else {
    loadEl.hidden = true;
  }
}

function renderActiveView() {
  $("view-today").hidden = view !== "today";
  $("view-upcoming").hidden = view !== "upcoming";
  $("view-overdue").hidden = view !== "overdue";
  $("view-all").hidden = view !== "all";
  $("view-completed").hidden = view !== "completed";
  $("view-tasks-shell").hidden = view === "settings";
  $("view-settings").hidden = view !== "settings";
  lastShown = [];
  if (view === "today") renderToday();
  else if (view === "upcoming") renderUpcoming();
  else if (view === "overdue") renderOverdue();
  else if (view === "all") renderAll();
  else if (view === "completed") renderCompleted();
  else if (view === "settings") renderSettings();
}

function emptyNote(text) {
  const p = document.createElement("p");
  p.className = "empty-note";
  p.textContent = text;
  return p;
}

// One group: a heading row + a stack of cards.
function groupSection(title, countText, isOverdueGroup, items, withFocusBtn) {
  const sec = document.createElement("section");
  sec.className = "group";
  const head = document.createElement("div");
  head.className = "group-head" + (isOverdueGroup ? " overdue" : "");
  const h = document.createElement("h2");
  h.textContent = title;
  head.appendChild(h);
  const n = document.createElement("span");
  n.className = "n";
  n.textContent = countText;
  head.appendChild(n);
  const spacer = document.createElement("span");
  spacer.className = "spacer";
  head.appendChild(spacer);
  if (withFocusBtn && items.length) {
    const fb = document.createElement("button");
    fb.className = "focus-btn";
    fb.type = "button";
    fb.textContent = "▶ Focus this one";
    fb.addEventListener("click", () => openFocus(items[0].index));
    head.appendChild(fb);
  }
  sec.appendChild(head);
  const cards = document.createElement("div");
  cards.className = "cards";
  for (const { task, index } of items) {
    cards.appendChild(taskCard(task, index));
    lastShown.push({ task, index });
  }
  sec.appendChild(cards);
  return sec;
}

function renderToday() {
  const box = $("view-today");
  box.innerHTML = "";
  const overdue = tagged(allIndexed().filter(({ task }) => isOverdue(task)));
  const today = tagged(allIndexed().filter(({ task }) => isDueToday(task)));
  const upcoming = tagged(allIndexed().filter(({ task }) => isUpcoming(task)));
  const noDue = tagged(allIndexed().filter(({ task }) => !task.due));
  if (overdue.length) {
    box.appendChild(groupSection("Overdue", `${overdue.length} task${overdue.length === 1 ? "" : "s"}`, true, sortedByPriorityThenDue(overdue), true));
  }
  const doneToday = today.filter(({ task }) => task.done).length;
  // The Today group always shows — except when a tag filter leaves
  // it empty, where a "0 tasks" heading would just be noise.
  if (today.length || !tagFilter) {
    box.appendChild(groupSection(
      "Today",
      `${today.length} task${today.length === 1 ? "" : "s"} · ${doneToday} done`,
      false, sortedByPriorityThenDue(today), false));
  }
  if (upcoming.length) {
    box.appendChild(groupSection("Upcoming", `${upcoming.length} task${upcoming.length === 1 ? "" : "s"}`, false, sortedByPriorityThenDue(upcoming), false));
  }
  if (noDue.length) {
    box.appendChild(groupSection("No due date", `${noDue.length} task${noDue.length === 1 ? "" : "s"}`, false, sortedByPriorityThenDue(noDue), false));
  }
  if (!overdue.length && !today.length && !upcoming.length && !noDue.length) {
    box.appendChild(emptyNote(tagFilter
      ? `No tasks with #${tagFilter} here.`
      : "Nothing due — add a task above and it will show up here."));
  }
}

function renderUpcoming() {
  const box = $("view-upcoming");
  box.innerHTML = "";
  const list = tagged(allIndexed().filter(({ task }) => isUpcoming(task)));
  if (!list.length) {
    box.appendChild(emptyNote(tagFilter
      ? `No tasks with #${tagFilter} scheduled after today.`
      : "Nothing scheduled after today."));
    return;
  }
  const byDate = {};
  for (const item of list) (byDate[item.task.due] = byDate[item.task.due] || []).push(item);
  for (const d of Object.keys(byDate).sort()) {
    const items = sortedByPriorityThenDue(byDate[d]);
    const label = new Date(d + "T12:00:00").toLocaleDateString("en-GB", {
      weekday: "long", day: "numeric", month: "short",
    });
    box.appendChild(groupSection(label, `${items.length} task${items.length === 1 ? "" : "s"}`, false, items, false));
  }
}

function renderOverdue() {
  const box = $("view-overdue");
  box.innerHTML = "";
  const list = sortedByPriorityThenDue(tagged(allIndexed().filter(({ task }) => isOverdue(task))));
  if (!list.length) {
    box.appendChild(emptyNote(tagFilter
      ? `No overdue tasks with #${tagFilter}.`
      : "Nothing overdue — nice."));
    return;
  }
  const cards = document.createElement("div");
  cards.className = "cards";
  for (const { task, index } of list) {
    cards.appendChild(taskCard(task, index));
    lastShown.push({ task, index });
  }
  box.appendChild(cards);
}

function renderAll() {
  $("sort-by").value = sortMode;
  $("drag-tip").style.display = sortMode === "Manual" ? "none" : "";
  const list = visibleTasks();
  const box = $("task-list");
  box.innerHTML = "";
  $("empty-state").hidden = list.length !== 0 || tasks.length !== 0;
  if (tasks.length === 0) $("empty-state").hidden = false;
  if (!list.length && tasks.length) {
    box.appendChild(emptyNote(tagFilter
      ? `No tasks with #${tagFilter} match.`
      : "No tasks match this filter."));
  }
  for (const { task, index } of list) {
    box.appendChild(taskCard(task, index));
    lastShown.push({ task, index });
  }
}

function renderCompleted() {
  const box = $("view-completed");
  box.innerHTML = "";
  const list = tagged(allIndexed().filter(({ task }) => task.done));
  if (!list.length) {
    box.appendChild(emptyNote(tagFilter
      ? `No completed tasks with #${tagFilter}.`
      : "Nothing completed yet."));
    return;
  }
  const cards = document.createElement("div");
  cards.className = "cards";
  for (const { task, index } of list) {
    cards.appendChild(taskCard(task, index));
    lastShown.push({ task, index });
  }
  box.appendChild(cards);
  const foot = document.createElement("div");
  foot.className = "view-foot";
  const btn = document.createElement("button");
  btn.className = "btn btn-ghost btn-small";
  btn.type = "button";
  btn.textContent = "Clear completed";
  btn.addEventListener("click", async () => {
    try { tasks = await invoke("clear_completed", {}); render(); }
    catch (e) { alert(String(e)); }
  });
  foot.appendChild(btn);
  box.appendChild(foot);
}

// One row of chips: due, category, priority, estimate, tags,
// reminder, recurrence.
function buildChips(task) {
  const chips = document.createElement("div");
  chips.className = "chips";
  if (task.due) {
    const due = document.createElement("span");
    const dc = dueClass(task.due, task.done);
    due.className = "chip" + (dc === "overdue" ? " chip-overdue" : dc === "today" ? " chip-today" : "");
    due.textContent = dueLabel(task.due, task.done);
    chips.appendChild(due);
  }
  const cat = document.createElement("span");
  cat.className = "chip chip-cat";
  cat.textContent = task.category;
  chips.appendChild(cat);
  const prio = document.createElement("span");
  prio.className = "chip";
  const dot = document.createElement("span");
  dot.className = "dot";
  dot.style.background = priorityHex(task.priority);
  prio.appendChild(dot);
  prio.appendChild(document.createTextNode(task.priority));
  chips.appendChild(prio);
  if (task.estimate_minutes) {
    const est = document.createElement("span");
    est.className = "chip";
    est.textContent = "~" + fmtMinutes(task.estimate_minutes);
    chips.appendChild(est);
  }
  // Tag chips: clicking one filters the list to that tag (clicking
  // the active one again clears it). A lighter outline than the
  // category chip, with the '#' prefix.
  for (const tag of task.tags || []) {
    const t = document.createElement("button");
    t.className = "chip chip-tag" + (tagFilter === tag ? " active" : "");
    t.type = "button";
    t.textContent = "#" + tag;
    t.title = tagFilter === tag ? "Clear the tag filter" : `Show only #${tag} tasks`;
    t.setAttribute("aria-label", `Filter by tag ${tag}`);
    t.addEventListener("click", () => {
      tagFilter = tagFilter === tag ? null : tag;
      render();
    });
    chips.appendChild(t);
  }
  if (task.reminder) {
    const rem = document.createElement("span");
    rem.className = "chip";
    rem.textContent = "⏰ " + fmtReminder(task.reminder);
    chips.appendChild(rem);
  }
  if (task.recurrence && task.recurrence !== "None") {
    const rec = document.createElement("span");
    rec.className = "chip";
    rec.textContent = "↻ " + task.recurrence;
    chips.appendChild(rec);
  }
  return chips;
}

function taskCard(task, index) {
  const card = document.createElement("article");
  card.className = "task-card prio-" + task.priority.toLowerCase() + (task.done ? " done" : "");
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

  body.appendChild(buildChips(task));

  // Sub-task progress: "2/3 steps" + a mini bar + "1 left".
  const subs = task.subtasks || [];
  if (subs.length) {
    const doneCount = subs.filter((s) => s.done).length;
    const line = document.createElement("div");
    line.className = "sub";
    const a = document.createElement("span");
    a.textContent = `${doneCount}/${subs.length} steps`;
    line.appendChild(a);
    const bar = document.createElement("span");
    bar.className = "bar";
    const fill = document.createElement("i");
    fill.style.width = Math.round((doneCount / subs.length) * 100) + "%";
    bar.appendChild(fill);
    line.appendChild(bar);
    const b = document.createElement("span");
    b.textContent = subs.length - doneCount === 0 ? "all done" : `${subs.length - doneCount} left`;
    line.appendChild(b);
    body.appendChild(line);
  }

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
  const focusBtn = document.createElement("button");
  focusBtn.className = "icon-btn";
  focusBtn.type = "button";
  focusBtn.title = "Focus on this task";
  focusBtn.setAttribute("aria-label", "Focus on this task");
  focusBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><path d="M8 5v14l11-7z"/></svg>';
  focusBtn.addEventListener("click", () => openFocus(index));
  actions.appendChild(focusBtn);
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

  // Drag-to-reorder, only when the drag starts on the grip, and only
  // within the same group (a card cannot be dropped into another group).
  card.addEventListener("dragstart", (e) => {
    if (!e.target.closest(".grip")) { e.preventDefault(); return; }
    e.dataTransfer.setData("text/plain", String(index));
    e.dataTransfer.effectAllowed = "move";
    card.classList.add("dragging");
    draggedCard = card;
    draggedGroup = card.closest(".cards, .task-list");
  });
  card.addEventListener("dragend", () => {
    card.classList.remove("dragging");
    draggedCard = null;
    draggedGroup = null;
  });
  card.addEventListener("dragover", (e) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    card.classList.add("drop-target");
  });
  card.addEventListener("dragleave", () => card.classList.remove("drop-target"));
  card.addEventListener("drop", async (e) => {
    e.preventDefault();
    card.classList.remove("drop-target");
    if (draggedGroup !== card.closest(".cards, .task-list")) return;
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

// ---------- Focus view + Pomodoro timer ----------
// A full-screen view for one task with a real Pomodoro timer: 25-minute
// work sessions, 5-minute breaks, 4 sessions per round. Exiting focus
// pauses the timer (remaining time, session and phase stay in memory);
// re-entering the same task resumes it paused; a different task resets
// it to session 1, 25:00, paused.
function pomoReset() {
  pomo = {
    phase: "work", session: 1,
    lengthMs: POMO_WORK_MS, remainingMs: POMO_WORK_MS,
    endAt: null, running: false, note: "", taskIndex: null,
  };
}
function pomoRemainingMs() {
  if (!pomo) return 0;
  if (pomo.running && pomo.endAt !== null) return Math.max(0, pomo.endAt - Date.now());
  return pomo.remainingMs;
}
function fmtMs(ms) {
  const total = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}
function updateTimerDisplay() {
  if (!pomo) return;
  const remaining = pomoRemainingMs();
  const done = pomo.phase === "done";
  const num = $("timer-num"), lbl = $("timer-lbl"), arc = $("timer-arc");
  if (done) {
    num.textContent = "Done";
    lbl.textContent = "round complete";
    arc.style.strokeDashoffset = String(POMO_RING_C);
    $("focus-eyebrow").textContent = "ALL 4 SESSIONS DONE";
  } else {
    num.textContent = fmtMs(remaining);
    lbl.textContent = pomo.phase === "break" ? "break — breathe" : "left in this session";
    const frac = pomo.lengthMs > 0
      ? Math.min(1, Math.max(0, remaining / pomo.lengthMs))
      : 0;
    arc.style.strokeDashoffset = String(POMO_RING_C * (1 - frac));
    $("focus-eyebrow").textContent = pomo.phase === "break"
      ? `BREAK · POMODORO ${pomo.session} OF ${POMO_ROUNDS} DONE`
      : `FOCUS · POMODORO ${pomo.session} OF ${POMO_ROUNDS}`;
  }
  const pauseBtn = $("timer-pause");
  pauseBtn.disabled = done;
  pauseBtn.textContent = pomo.running ? "❚❚ Pause" : "▶ Resume";
  $("timer-add").disabled = done;
  const skipBtn = $("timer-skip");
  skipBtn.disabled = done || pomo.phase !== "break";
  skipBtn.title = pomo.phase === "break" ? "" : "Only during a break";
  $("timer-restart").hidden = !done;
  const note = $("timer-note");
  if (pomo.note) {
    note.hidden = false;
    note.textContent = pomo.note;
  } else {
    note.hidden = true;
  }
  $("focus-timer-svg").setAttribute("aria-label", done
    ? "Pomodoro round complete"
    : `${fmtMs(remaining)} left in this session`);
}
// One tick (every 250 ms): refresh the display, and move to the next
// phase when the current session runs out.
function pomoTick() {
  if (!pomo || !pomo.running) return;
  if (pomoRemainingMs() > 0) { updateTimerDisplay(); return; }
  if (pomo.phase === "work") {
    if (pomo.session >= POMO_ROUNDS) {
      pomo.phase = "done";
      pomo.running = false;
      pomo.endAt = null;
      pomo.remainingMs = 0;
      pomo.note = "Round complete — nice work.";
    } else {
      pomo.phase = "break";
      pomo.lengthMs = POMO_BREAK_MS;
      pomo.remainingMs = POMO_BREAK_MS;
      pomo.endAt = Date.now() + POMO_BREAK_MS;
      pomo.running = true;
      pomo.note = "Session done — take a 5-minute break.";
    }
  } else {
    pomo.session += 1;
    pomo.phase = "work";
    pomo.lengthMs = POMO_WORK_MS;
    pomo.remainingMs = POMO_WORK_MS;
    pomo.endAt = Date.now() + POMO_WORK_MS;
    pomo.running = true;
    pomo.note = "Break over — back to it.";
  }
  updateTimerDisplay();
}
function pomoPause() {
  if (!pomo || pomo.phase === "done" || !pomo.running) return;
  pomo.remainingMs = pomoRemainingMs();
  pomo.endAt = null;
  pomo.running = false;
  updateTimerDisplay();
}
function pomoResume() {
  if (!pomo || pomo.phase === "done" || pomo.running) return;
  pomo.endAt = Date.now() + pomo.remainingMs;
  pomo.running = true;
  updateTimerDisplay();
}
function pomoToggle() {
  if (!pomo) return;
  if (pomo.running) pomoPause();
  else pomoResume();
}
function pomoAddFive() {
  if (!pomo || pomo.phase === "done") return;
  if (pomo.running) {
    pomo.endAt += POMO_ADD_MS;
    pomo.remainingMs = pomo.endAt - Date.now();
  } else {
    pomo.remainingMs += POMO_ADD_MS;
  }
  updateTimerDisplay();
}
function pomoSkipBreak() {
  if (!pomo || pomo.phase !== "break") return;
  pomo.session += 1;
  pomo.phase = "work";
  pomo.lengthMs = POMO_WORK_MS;
  pomo.remainingMs = POMO_WORK_MS;
  pomo.endAt = pomo.running ? Date.now() + POMO_WORK_MS : null;
  pomo.note = "Break over — back to it.";
  updateTimerDisplay();
}
function pomoRestartRound() {
  pomoReset();
  updateTimerDisplay();
}

function openFocus(index) {
  if (!tasks[index]) return;
  viewBeforeFocus = view;
  if (!pomo || pomo.taskIndex !== index) pomoReset();
  pomo.taskIndex = index;
  focusIndex = index;
  $("app").classList.add("focusing");
  $("view-focus").hidden = false;
  renderFocus();
  window.scrollTo(0, 0);
}
function closeFocus() {
  pomoPause(); // keep remaining time, session and phase for re-entry
  focusIndex = null;
  $("app").classList.remove("focusing");
  $("view-focus").hidden = true;
  render();
}
function renderFocus() {
  const task = tasks[focusIndex];
  if (!task) { closeFocus(); return; }
  const box = $("focus-task");
  box.innerHTML = "";
  const h = document.createElement("h1");
  h.textContent = task.title;
  box.appendChild(h);
  if (task.description) {
    const p = document.createElement("p");
    p.textContent = task.description;
    box.appendChild(p);
  }
  const chips = buildChips(task);
  if (chips.children.length) box.appendChild(chips);
  const subs = task.subtasks || [];
  if (subs.length) {
    const ul = document.createElement("ul");
    ul.className = "steps";
    subs.forEach((sub, si) => {
      const li = document.createElement("li");
      li.className = sub.done ? "done" : "";
      const b = document.createElement("button");
      b.className = "box" + (sub.done ? " on" : "");
      b.type = "button";
      b.textContent = sub.done ? "✓" : "";
      b.setAttribute("aria-label", sub.done ? "Mark step as not done" : "Mark step as done");
      b.addEventListener("click", async () => {
        try { tasks = await invoke("toggle_subtask", { index: focusIndex, sub_index: si }); render(); }
        catch (e) { alert(String(e)); }
      });
      li.appendChild(b);
      const span = document.createElement("span");
      span.className = "t";
      span.textContent = sub.title;
      li.appendChild(span);
      ul.appendChild(li);
    });
    box.appendChild(ul);
  }
  const doneBtn = document.createElement("button");
  doneBtn.className = "done-btn";
  doneBtn.type = "button";
  doneBtn.textContent = task.done ? "✓ Mark not done" : "✓ Mark done";
  doneBtn.addEventListener("click", async () => {
    try {
      tasks = await invoke("toggle_task", { index: focusIndex });
      pomo = null; // marking the focused task done stops and resets the timer
      closeFocus();
    } catch (e) { alert(String(e)); }
  });
  box.appendChild(doneBtn);
  const next = nextUp(focusIndex);
  $("focus-next").innerHTML = next
    ? `Next up: <b>${esc(next.task.title)}</b>`
    : "Nothing next — you're clear.";
  updateTimerDisplay();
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

// --- quick-add parser (pure; also used by the node test harness) ---
// Pulls date/time words out of typed text: "Call mom tomorrow 9am"
// becomes { title: "Call mom", due: "2026-12-02",
// reminder: "2026-12-02 09:00", priority: null, tags: [] }.
// "#word" tokens become tags: "Buy milk #groceries tomorrow" gives
// tags ["groceries"] and the token is stripped from the title.
// Pure: no DOM, no Tauri. "Today" is the local date at call time.
// Rules: matching is case-insensitive and word-boundary aware, so
// "tomorrow" inside "tomorrowland" never matches and "may" only
// matches as a month next to a day number ("may 5"); the FIRST date
// in the text wins; a time with no date means today; a time sets the
// reminder to that time on the parsed date; if stripping leaves the
// title empty, the whole text is the title and the date is ignored
// (never drop a task, never error).
function parseQuickAdd(text) {
  const original = (text || "").trim();
  if (!original) return { title: "", due: "", reminder: "", priority: null, tags: [] };
  const lower = original.toLowerCase();

  // --- local date helpers ---
  const pad2 = (n) => String(n).padStart(2, "0");
  const fmtDate = (d) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;
  const addDays = (d, n) => { const c = new Date(d); c.setDate(c.getDate() + n); return c; };
  const isRealDate = (y, m, day) => {
    if (m < 1 || m > 12 || day < 1 || day > 31) return false;
    const d = new Date(y, m - 1, day);
    return d.getFullYear() === y && d.getMonth() === m - 1 && d.getDate() === day;
  };
  const nextMonthDate = (d) => {
    const ty = d.getFullYear() + Math.floor((d.getMonth() + 1) / 12);
    const tm = (d.getMonth() + 1) % 12;
    const last = new Date(ty, tm + 1, 0).getDate();
    return new Date(ty, tm, Math.min(d.getDate(), last));
  };
  const nextWeekdayDate = (d, target) => {
    let diff = (target - d.getDay() + 7) % 7;
    if (diff === 0) diff = 7; // today IS that weekday -> next week
    return addDays(d, diff);
  };

  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());

  // Month names: English and French, short and full, with and
  // without accents. A month only ever matches next to a day number.
  const MONTHS = {
    jan: 0, january: 0, janv: 0, janvier: 0,
    feb: 1, february: 1, "févr": 1, fevr: 1, "février": 1, fevrier: 1,
    mar: 2, march: 2, mars: 2,
    apr: 3, april: 3, avr: 3, avril: 3,
    may: 4, mai: 4,
    jun: 5, june: 5, juin: 5,
    jul: 6, july: 6, juil: 6, juillet: 6,
    aug: 7, august: 7, "août": 7, aout: 7,
    sep: 8, sept: 8, september: 8, septembre: 8,
    oct: 9, october: 9, octobre: 9,
    nov: 10, november: 10, novembre: 10,
    dec: 11, december: 11, "déc": 11, "décembre": 11, decembre: 11,
  };
  const escRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const monthAlt = Object.keys(MONTHS)
    .sort((a, b) => b.length - a.length)
    .map(escRe)
    .join("|");
  const WEEKDAYS = {
    sunday: 0, monday: 1, tuesday: 2, wednesday: 3, thursday: 4, friday: 5, saturday: 6,
    dimanche: 0, lundi: 1, mardi: 2, mercredi: 3, jeudi: 4, vendredi: 5, samedi: 6,
  };
  const weekdayAlt = Object.keys(WEEKDAYS)
    .sort((a, b) => b.length - a.length)
    .join("|");
  const TIME_OF_DAY = { morning: [9, 0], afternoon: [14, 0], evening: [18, 0], night: [21, 0] };

  // --- collect date candidates (first in the text wins) ---
  const dateCands = [];
  const pushDate = (date, start, end) => { if (date) dateCands.push({ date, start, end }); };
  let m;
  const isoRe = /\b(\d{4})-(\d{2})-(\d{2})\b/g;
  while ((m = isoRe.exec(lower))) {
    const y = +m[1], mo = +m[2], d = +m[3];
    if (isRealDate(y, mo, d)) pushDate(new Date(y, mo - 1, d), m.index, m.index + m[0].length);
  }
  const slashRe = /\b(\d{1,2})\/(\d{1,2})(?:\/(\d{2,4}))?\b/g;
  while ((m = slashRe.exec(lower))) {
    const d = +m[1], mo = +m[2];
    let y = today.getFullYear();
    if (m[3]) { y = +m[3]; if (m[3].length === 2) y += 2000; }
    if (isRealDate(y, mo, d)) pushDate(new Date(y, mo - 1, d), m.index, m.index + m[0].length);
  }
  const dayMonthRe = new RegExp(`\\b(\\d{1,2})\\s+(${monthAlt})(?:\\s*,?\\s*(\\d{4}))?\\b`, "g");
  while ((m = dayMonthRe.exec(lower))) {
    const d = +m[1], mo = MONTHS[m[2]];
    const y = m[3] ? +m[3] : today.getFullYear();
    if (isRealDate(y, mo + 1, d)) pushDate(new Date(y, mo, d), m.index, m.index + m[0].length);
  }
  const monthDayRe = new RegExp(`\\b(${monthAlt})\\s+(\\d{1,2})(?:\\s*,?\\s*(\\d{4}))?\\b`, "g");
  while ((m = monthDayRe.exec(lower))) {
    const mo = MONTHS[m[1]], d = +m[2];
    const y = m[3] ? +m[3] : today.getFullYear();
    if (isRealDate(y, mo + 1, d)) pushDate(new Date(y, mo, d), m.index, m.index + m[0].length);
  }
  const relRes = [
    [/\bnext\s+week\b/g, () => addDays(today, 7)],
    [/\bnext\s+month\b/g, () => nextMonthDate(today)],
    [/\bin\s+(\d{1,2})\s+days?\b/g, (mm) => addDays(today, +mm[1])],
    [/\btomorrow\b/g, () => addDays(today, 1)],
    [/\bdemain\b/g, () => addDays(today, 1)],
    [/\btoday\b/g, () => today],
    [/\btonight\b/g, () => today],
    [/\baujourd['\u2019]hui\b/g, () => today],
  ];
  for (const [re, fn] of relRes) {
    while ((m = re.exec(lower))) pushDate(fn(m), m.index, m.index + m[0].length);
  }
  const weekdayRe = new RegExp(`\\b(${weekdayAlt})\\b`, "g");
  while ((m = weekdayRe.exec(lower))) {
    pushDate(nextWeekdayDate(today, WEEKDAYS[m[1]]), m.index, m.index + m[0].length);
  }
  dateCands.sort((a, b) => a.start - b.start);
  const chosenDate = dateCands[0] || null;

  // --- collect time candidates (first in the text wins) ---
  const timeCands = [];
  const pushTime = (h, mm, start, end) => {
    if (h >= 0 && h <= 23 && mm >= 0 && mm <= 59) timeCands.push({ h, m: mm, start, end });
  };
  const to12 = (h, ap) => (ap === "am" ? (h === 12 ? 0 : h) : (h === 12 ? 12 : h + 12));
  const colonRe = /\b(\d{1,2}):(\d{2})\s*(am|pm)?\b/g;
  while ((m = colonRe.exec(lower))) {
    const h = +m[1], mm = +m[2], ap = m[3];
    if (ap) { if (h >= 1 && h <= 12) pushTime(to12(h, ap), mm, m.index, m.index + m[0].length); }
    else pushTime(h, mm, m.index, m.index + m[0].length);
  }
  const hRe = /\b(\d{1,2})h(\d{2})?\b/g;
  while ((m = hRe.exec(lower))) {
    pushTime(+m[1], m[2] ? +m[2] : 0, m.index, m.index + m[0].length);
  }
  const ampmRe = /\b(\d{1,2})\s*(am|pm)\b/g;
  while ((m = ampmRe.exec(lower))) {
    const h = +m[1];
    if (h >= 1 && h <= 12) pushTime(to12(h, m[2]), 0, m.index, m.index + m[0].length);
  }
  const todRe = /\b(morning|afternoon|evening|night)\b/g;
  while ((m = todRe.exec(lower))) {
    const [h, mm] = TIME_OF_DAY[m[1]];
    pushTime(h, mm, m.index, m.index + m[0].length);
  }
  timeCands.sort((a, b) => a.start - b.start);
  const chosenTime = timeCands[0] || null;

  // --- priority word (first wins) ---
  const prioRe = /\b(urgent|important|low|later)\b/g;
  let chosenPrio = null;
  if ((m = prioRe.exec(lower))) {
    chosenPrio = {
      value: m[1] === "urgent" || m[1] === "important" ? "High" : "Low",
      start: m.index,
      end: m.index + m[0].length,
    };
  }

  // --- #tags ("#groceries") ---
  // The '#' must start the word (start of text or after a space), so
  // "item#2" is not a tag. Every token is taken, not just the first.
  const tagRe = /(^|\s)#([\p{L}\p{N}_-]+)/gu;
  const tagCands = [];
  while ((m = tagRe.exec(lower))) {
    tagCands.push({
      tag: normalizeTag(m[2]),
      start: m.index + m[1].length,
      end: m.index + m[0].length,
    });
  }

  // --- build the result ---
  let dueDate = chosenDate ? chosenDate.date : null;
  if (!dueDate && chosenTime) dueDate = today; // a time with no date means today
  const due = dueDate ? fmtDate(dueDate) : "";
  const reminder = chosenTime
    ? `${fmtDate(dueDate)} ${pad2(chosenTime.h)}:${pad2(chosenTime.m)}`
    : "";
  const priority = chosenPrio ? chosenPrio.value : null;
  const tags = normalizeTags(tagCands.map((c) => c.tag));

  // --- strip the matched words from the title ---
  const spans = [];
  if (chosenDate) {
    // Also strip a "this"/"next" directly before the date
    // ("this Friday", "next Friday").
    let start = chosenDate.start;
    const before = lower.slice(0, start).replace(/\s+$/, "");
    const w = before.match(/\b(this|next)$/);
    if (w) start = before.length - w[1].length;
    spans.push([start, chosenDate.end]);
  }
  if (chosenTime) spans.push([chosenTime.start, chosenTime.end]);
  if (chosenPrio) spans.push([chosenPrio.start, chosenPrio.end]);
  for (const c of tagCands) spans.push([c.start, c.end]);
  spans.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
  const kept = [];
  for (const s of spans) {
    if (kept.length && s[0] < kept[kept.length - 1][1]) continue; // overlaps the previous span
    kept.push(s);
  }
  let title = "";
  let pos = 0;
  for (const [s, e] of kept) { title += original.slice(pos, s); pos = e; }
  title += original.slice(pos);
  title = title
    .replace(/\s+/g, " ")
    .replace(/,\s*,/g, ",")
    .replace(/^[\s,.]+/, "")
    .replace(/[\s,.]+$/, "");
  if (!title) return { title: original, due: "", reminder: "", priority: null, tags: [] };
  return { title, due, reminder, priority, tags };
}
// --- end quick-add parser ---

// A short label for a due date in the quick-add preview.
function quickDueLabel(due) {
  if (!due) return "";
  if (due === todayStr()) return "today";
  if (due === dateOffset(1)) return "tomorrow";
  return fmtDay(due);
}

// The live hint under the add bar: what the quick-add parser
// understood ("→ Due tomorrow · Reminder 09:00 · #groceries"). Only
// shown when the parser found a date, a time, a priority word or a tag.
function updateQuickPreview() {
  const el = $("quick-preview");
  if (!el) return;
  const parsed = parseQuickAdd($("new-title").value);
  const parts = [];
  if (parsed.due) parts.push("Due " + quickDueLabel(parsed.due));
  if (parsed.reminder) parts.push("Reminder " + parsed.reminder.slice(11));
  if (parsed.priority) parts.push(parsed.priority + " priority");
  if (parsed.tags && parsed.tags.length) parts.push(parsed.tags.map((t) => "#" + t).join(" "));
  if (!parts.length) { el.hidden = true; el.textContent = ""; return; }
  el.hidden = false;
  el.textContent = "→ " + parts.join(" · ");
}

async function submitAdd(e) {
  e.preventDefault();
  const rawTitle = $("new-title").value;
  const parsed = parseQuickAdd(rawTitle);
  const category = $("new-category").value === "__custom"
    ? $("new-custom-category").value
    : $("new-category").value;
  const estVal = $("new-estimate").value;
  // Hand-set values win over parsed words: the Due/Reminder fields
  // hold the user's deliberate choice (set in Details or with a
  // quick button). The title still gets the date words stripped.
  const handDue = $("new-due").value.trim();
  const handReminder = $("new-reminder").value.trim();
  // Same for tags: the Details field wins; when it is empty, the
  // #tags from the add bar are used.
  const handTags = $("new-tags").value.trim();
  const tags = handTags ? parseTagsField(handTags) : (parsed.tags || []);
  const input = {
    title: parsed.title,
    due: handDue || parsed.due,
    priority: parsed.priority || $("new-priority").value,
    category,
    description: $("new-description").value,
    reminder: handReminder ? pickerToSpace(handReminder) : parsed.reminder,
    recurrence: $("new-recurrence").value,
    // The select holds "" for "No estimate"; the backend takes null.
    estimateMinutes: estVal === "" ? null : Number(estVal),
    tags,
    attachSources: pendingAttachments.map((a) => a.path),
  };
  try {
    tasks = await invoke("add_task", { input });
    // Clear the form for the next task.
    $("new-title").value = "";
    $("new-description").value = "";
    $("new-due").value = "";
    $("new-reminder").value = "";
    $("new-estimate").value = "";
    $("new-tags").value = "";
    $("new-custom-category").value = "";
    pendingAttachments = [];
    renderPendingAttachments();
    showError($("add-error"), null);
    showError($("add-date-error"), null);
    updateQuickPreview();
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
// Set an estimate <select> from a task's stored value. A value that
// is not one of the presets (e.g. set by an older version) is added
// as its own option, so saving the dialog can never silently drop it.
function setEstimateSelect(sel, value) {
  if (value == null) { sel.value = ""; return; }
  const v = String(value);
  if ([...sel.options].some((o) => o.value === v)) { sel.value = v; return; }
  const opt = document.createElement("option");
  opt.value = v;
  opt.textContent = fmtMinutes(value);
  opt.selected = true;
  sel.appendChild(opt);
}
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
  setEstimateSelect($("edit-estimate"), task.estimate_minutes);
  $("edit-tags").value = (task.tags || []).join(", ");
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
  const editEst = $("edit-estimate").value;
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
    // The estimate, or null when the select says "No estimate".
    estimate_minutes: editEst === "" ? null : Number(editEst),
    // Tags, normalised the same way as on add.
    tags: parseTagsField($("edit-tags").value),
    // Carry the completion date through, like done: the Edit dialog
    // does not change it, and dropping it would re-stamp an old
    // completion as today. (The backend still stamps a done task
    // that arrives with no date.)
    completed_at: old.completed_at || null,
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

// ---------- Views ----------
function setView(name) {
  view = name;
  document.querySelectorAll(".side-item[data-view]").forEach((b) => {
    b.classList.toggle("active", b.dataset.view === name);
  });
  render();
}

// ---------- Mock backend (plain browser only) ----------
function mockStore() {
  if (window.__mock) return window.__mock;
  // Local dates ("YYYY-MM-DD", N days from today) — the same basis
  // the page's todayStr()/dateOffset() use, so due dates and
  // completion dates line up with the stats.
  const d = (offset) => dateOffset(offset);
  window.__mock = {
    tasks: [
      {
        title: "Prepare the SEMS soutenance deck",
        // Due today (not in 4 days) so its 45-minute estimate counts
        // toward the day's load in the preview: 45 + 30 = 1h 15m.
        done: false, due: d(0), priority: "High", category: "Work",
        description: "15 minutes, decision-support first: the dashboard is the cockpit. Keep the payroll numbers from November (brute 31 700, nette 26 928,09) on one slide.",
        attachments: [{ stored_name: "deck-notes-1.png", original_name: "deck-notes.png" }],
        reminder: null, reminder_fired: false, recurrence: "None",
        completed_at: null, estimate_minutes: 45, tags: ["sems"],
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
        completed_at: null, estimate_minutes: 30, tags: [],
        subtasks: [],
      },
      {
        title: "Water the plants",
        done: false, due: d(0), priority: "Low", category: "Personal",
        description: "Use the green can.",
        attachments: [], reminder: d(0) + "T08:00:00", reminder_fired: false, recurrence: "Daily",
        completed_at: null, estimate_minutes: null, tags: [],
        subtasks: [{ title: "Balcony", done: false }],
      },
      {
        title: "Buy milk",
        done: true, due: null, priority: "Low", category: "Personal",
        description: "", attachments: [], reminder: null, reminder_fired: false,
        recurrence: "None", subtasks: [],
        // Finished today, so the stats have something to show.
        completed_at: d(0), estimate_minutes: null, tags: ["groceries"],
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
      // Same range as the Rust backend: a positive number of minutes,
      // at most a full day; absent means no estimate.
      let est = null;
      if (inp.estimateMinutes !== null && inp.estimateMinutes !== undefined && inp.estimateMinutes !== "") {
        const n = Number(inp.estimateMinutes);
        if (!Number.isInteger(n) || n < 1 || n > 1440) fail("Estimate must be between 1 and 1440 minutes.");
        est = n;
      }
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
        completed_at: null, estimate_minutes: est,
        // Same clean-up as the Rust backend.
        tags: normalizeTags(inp.tags || []),
      };
      m.tasks.push(task);
      return ok(m.tasks);
    }
    case "update_task": {
      if (!args.task.title.trim()) fail("Type a task name first.");
      // Same rule as the Rust backend: an edited estimate must be in
      // range too.
      const t = args.task;
      if (t.estimate_minutes !== null && t.estimate_minutes !== undefined) {
        const n = Number(t.estimate_minutes);
        if (!Number.isInteger(n) || n < 1 || n > 1440) fail("Estimate must be between 1 and 1440 minutes.");
      }
      // Same rule as the Rust backend: edited tags get cleaned up too.
      t.tags = normalizeTags(t.tags || []);
      // Same rule as the Rust backend: a done task with no date was
      // finished today; a task that is not done has no date.
      if (t.done && !t.completed_at) t.completed_at = todayStr();
      else if (!t.done) t.completed_at = null;
      m.tasks[args.index] = t;
      return ok(m.tasks);
    }
    case "delete_task":
      m.tasks.splice(args.index, 1);
      return ok(m.tasks);
    case "toggle_task": {
      const t = m.tasks[args.index];
      t.done = !t.done;
      // Stamp the day it was finished; unticking clears the stamp.
      if (t.done) t.completed_at = todayStr();
      else t.completed_at = null;
      if (t.done && t.recurrence !== "None") {
        const next = JSON.parse(JSON.stringify(t));
        next.done = false;
        next.reminder_fired = false;
        // The new occurrence has not been done yet.
        next.completed_at = null;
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
  $("add-form").addEventListener("submit", submitAdd);
  $("btn-details").addEventListener("click", () => {
    const details = $("add-details");
    const open = details.hidden;
    details.hidden = !open;
    $("btn-details").setAttribute("aria-expanded", String(open));
  });
  $("new-title").addEventListener("input", () => {
    showError($("add-error"), null);
    updateQuickPreview();
  });
  $("new-due").addEventListener("input", () => { showError($("add-date-error"), null); showError($("add-error"), null); });
  $("new-reminder").addEventListener("input", () => { showError($("add-date-error"), null); showError($("add-error"), null); });
  // Quick due dates: Today / Tomorrow / Next week (both the quick row
  // under the add bar and the ones inside Details).
  document.querySelectorAll("[data-due-days]").forEach((btn) => {
    btn.addEventListener("click", () => {
      $("new-due").value = dateOffset(Number(btn.dataset.dueDays));
      showError($("add-date-error"), null);
    });
  });
  // Quick: set the new task's priority to High.
  $("quick-high").addEventListener("click", () => {
    $("new-priority").value = "High";
    $("quick-high").classList.add("on");
  });
  $("new-priority").addEventListener("change", () => {
    $("quick-high").classList.toggle("on", $("new-priority").value === "High");
  });
  // Quick: open Details and put the cursor in the reminder field.
  $("quick-remind").addEventListener("click", () => {
    $("add-details").hidden = false;
    $("btn-details").setAttribute("aria-expanded", "true");
    $("new-reminder").focus();
  });
  // Keyboard shortcuts: / focuses search, n starts a new task.
  // Ignored while typing in any field.
  document.addEventListener("keydown", (e) => {
    const tag = (e.target.tagName || "").toLowerCase();
    if (tag === "input" || tag === "textarea" || tag === "select" || e.target.isContentEditable) return;
    if (e.key === "/") {
      e.preventDefault();
      if (view !== "all") setView("all");
      $("search").focus();
    }
    if (e.key === "n") {
      e.preventDefault();
      if (view === "settings") setView("today");
      if (focusIndex !== null) closeFocus();
      $("new-title").focus();
    }
    if (e.key === "Escape" && focusIndex !== null) closeFocus();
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
  // Clear the tag filter (the ✕ in the bar above the task list).
  $("tag-filter-clear").addEventListener("click", () => { tagFilter = null; render(); });
  $("btn-clear-completed").addEventListener("click", async () => {
    try { tasks = await invoke("clear_completed", {}); render(); }
    catch (e) { alert(String(e)); }
  });

  // Sidebar views.
  document.querySelectorAll(".side-item[data-view]").forEach((btn) => {
    btn.addEventListener("click", () => setView(btn.dataset.view));
  });

  // Focus view.
  $("focus-exit").addEventListener("click", closeFocus);

  // Pomodoro timer controls (Focus view).
  $("timer-pause").addEventListener("click", pomoToggle);
  $("timer-add").addEventListener("click", pomoAddFive);
  $("timer-skip").addEventListener("click", pomoSkipBreak);
  $("timer-restart").addEventListener("click", pomoRestartRound);
  setInterval(pomoTick, 250);
["set-theme","set-default-priority","set-default-category","set-default-sort","set-confirm-delete"]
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
