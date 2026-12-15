// Role: place notes on any page: right-click (desktop) or long-press (phone) anywhere opens a small
//   box at that point; the note is saved as an api/ui-notes.js record through the surface's own sink,
//   and a toggle shows every saved note as a numbered marker where it was left.
// Contract: installNotes({surface, build, view, save, list, onChange, root}) -> {toggle(show?), refresh(), count(), destroy()}.
//   save(record) and list() are async and supplied by the surface (the desk: note.add and note.list);
//   view() names the current screen; onChange(count) runs after a save or a refresh. Ctrl+right-click keeps the browser's own menu (spellcheck); on
//   a touch screen a long-press inside a text field keeps the native selection, and a two-finger
//   long-press leaves a note anywhere.
// Invariant: no storage and no network of its own; every note goes through save(). The box is a
//   labelled dialog that takes focus, closes on Escape and returns focus where it was.
"use strict";
import { makeRecord, validateRecord, NOTE_MAX } from "../api/ui-notes.js";

const HOLD_MS = 550;
const MOVE_PX = 10;
const editable = (el) => !!el && (el.isContentEditable || /^(textarea|input|select)$/i.test(el.tagName || ""));

const CSS = `
.uin-box{position:fixed;z-index:2147483000;width:min(22rem,90vw);padding:.6rem;background:var(--card-bg,#fff);color:var(--ink,#111);border:1px solid var(--line,#888);border-radius:var(--radius,8px);box-shadow:0 4px 18px rgba(0,0,0,.25);font:14px/1.4 system-ui,sans-serif}
.uin-box textarea{width:100%;min-height:5rem;box-sizing:border-box;font:inherit;color:inherit;background:transparent;border:1px solid var(--line,#888);border-radius:6px;padding:.4rem}
.uin-box .uin-row{display:flex;gap:.5rem;justify-content:flex-end;align-items:center;margin-top:.4rem}
.uin-box .uin-text{margin:0;white-space:pre-wrap}
.uin-box .uin-where{font-size:12px;color:var(--ink-muted,#555);margin:0 0 .3rem;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.uin-box button{font:inherit;color:inherit;background:transparent;border:1px solid var(--line,#888);border-radius:6px;padding:.2rem .6rem;cursor:pointer}
.uin-box :focus-visible{outline:2px solid var(--focus,#05c);outline-offset:2px}
.uin-dot{position:fixed;z-index:2147482999;transform:translate(-50%,-50%);min-width:1.4rem;height:1.4rem;border-radius:50%;border:2px solid var(--card-bg,#fff);background:var(--focus,#05c);color:#fff;font:700 12px/1.4rem system-ui,sans-serif;text-align:center;cursor:pointer;padding:0}
.uin-dot:focus-visible{outline:2px solid var(--ink,#111);outline-offset:2px}
.uin-ping{position:fixed;z-index:2147482998;width:.8rem;height:.8rem;border-radius:50%;background:var(--focus,#05c);transform:translate(-50%,-50%);pointer-events:none}
`;

export function installNotes({ surface, build = null, view = () => null, save, list, onChange = () => {}, root = document }) {
  const doc = root.ownerDocument || root;
  const win = doc.defaultView;
  const style = doc.createElement("style");
  style.textContent = CSS;
  doc.head.appendChild(style);
  let box = null, ping = null, dots = [], shown = false, notes = [], hold = null, lastPointer = "mouse";

  function close() {
    if (!box) return;
    const back = box._back;
    box.remove(); box = null;
    if (ping) { ping.remove(); ping = null; }
    if (back && back.focus) back.focus();
  }

  function open(x, y, target) {
    close();
    const back = doc.activeElement;
    // the target's snippet is read now, before focus moves into the box
    const draft = { target, x, y, viewport: { w: win.innerWidth, h: win.innerHeight } };
    const snap = makeRecord({ surface, build, view: view(), ...draft, note: "-" });
    box = doc.createElement("form");
    box.className = "uin-box";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-label", "Leave a note here");
    box._back = back;
    box.innerHTML = `<p class="uin-where"></p><textarea maxlength="${NOTE_MAX}" aria-label="Note" placeholder="Note about this spot"></textarea>
      <div class="uin-row"><span class="uin-status" aria-live="polite"></span><button type="button" data-act="cancel">Cancel</button><button type="submit">Save</button></div>`;
    box.querySelector(".uin-where").textContent = snap.target ? `${snap.target.path}${snap.target.text ? ` · "${snap.target.text}"` : ""}` : "this spot";
    const left = Math.min(x + 8, win.innerWidth - Math.min(352, win.innerWidth * 0.9) - 8);
    const top = Math.min(y + 8, win.innerHeight - 190);
    box.style.left = `${Math.max(8, left)}px`;
    box.style.top = `${Math.max(8, top)}px`;
    ping = doc.createElement("span");
    ping.className = "uin-ping";
    ping.style.left = `${x}px`; ping.style.top = `${y}px`;
    doc.body.append(ping, box);
    const ta = box.querySelector("textarea");
    const status = box.querySelector(".uin-status");
    box.querySelector('[data-act="cancel"]').addEventListener("click", close);
    box.addEventListener("keydown", (e) => {
      if (e.key === "Escape") { e.preventDefault(); close(); }
      if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); box.requestSubmit(); }
    });
    box.addEventListener("submit", async (e) => {
      e.preventDefault();
      const rec = { ...snap, note: ta.value.trim() };
      const problems = validateRecord(rec);
      if (problems.length) { status.textContent = problems[0]; return; }
      status.textContent = "Saving…";
      try {
        const r = await save(rec);
        if (r && r.ok === false) { status.textContent = `Not saved: ${r.error || "refused"}`; return; }
        notes.push(rec);
        close();
        onChange(notes.length);
        if (shown) draw();
      } catch (err) { status.textContent = `Not saved: ${err.message}`; }
    });
    ta.focus();
  }

  // a marker opens its note to read (a phone has no hover title)
  function read(n, p, from) {
    close();
    box = doc.createElement("div");
    box.className = "uin-box";
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-label", "Note");
    box._back = from;
    box.innerHTML = `<p class="uin-where"></p><p class="uin-text"></p><div class="uin-row"><button type="button">Close</button></div>`;
    box.querySelector(".uin-where").textContent = `${n.at.slice(0, 16).replace("T", " ")}${n.target ? ` · ${n.target.path}` : ""}`;
    box.querySelector(".uin-text").textContent = n.note;
    box.style.left = `${Math.max(8, Math.min(p.x + 12, win.innerWidth - Math.min(352, win.innerWidth * 0.9) - 8))}px`;
    box.style.top = `${Math.max(8, Math.min(p.y + 12, win.innerHeight - 160))}px`;
    const b = box.querySelector("button");
    b.addEventListener("click", close);
    box.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.preventDefault(); close(); } });
    doc.body.appendChild(box);
    b.focus();
  }

  // where a saved note sits now: its element, if that still exists in this build, else its point
  function placeOf(n) {
    let el = null;
    if (n.target && n.target.path) { try { el = doc.querySelector(n.target.path); } catch { el = null; } }
    if (el) {
      const r = el.getBoundingClientRect();
      if (r.width || r.height) return { x: r.left + Math.min(r.width, 16), y: r.top + Math.min(r.height, 16) };
    }
    return { x: n.point.fx * win.innerWidth, y: n.point.fy * win.innerHeight };
  }

  function draw() {
    for (const d of dots) d.remove();
    dots = [];
    if (!shown) return;
    const here = view();
    const taken = [];
    notes.filter((n) => n.surface === surface && (here === null || n.view === null || n.view === here)).forEach((n, i) => {
      const p = placeOf(n);
      // notes left on one element sit side by side, never on top of each other
      while (taken.some((q) => Math.hypot(q.x - p.x, q.y - p.y) < 16)) p.x += 20;
      taken.push({ x: p.x, y: p.y });
      const d = doc.createElement("button");
      d.type = "button";
      d.className = "uin-dot";
      d.textContent = String(i + 1);
      d.title = `${n.note}\n${n.at}`;
      d.setAttribute("aria-label", `Note ${i + 1}: ${n.note}`);
      d.style.left = `${p.x}px`; d.style.top = `${p.y}px`;
      d.addEventListener("click", () => read(n, p, d));
      doc.body.appendChild(d);
      dots.push(d);
    });
  }

  async function refresh() {
    try { const r = await list(); notes = Array.isArray(r) ? r : []; } catch { notes = []; }
    if (shown) draw();
    onChange(notes.length);
    return notes.length;
  }

  const onContext = (e) => {
    if (e.ctrlKey || (box && box.contains(e.target))) return;
    if (lastPointer === "touch" && editable(e.target)) return;
    e.preventDefault();
    open(e.clientX || 0, e.clientY || 0, e.target);
  };
  const onPointer = (e) => { lastPointer = e.pointerType || "mouse"; };
  // iOS Safari sends no contextmenu on a long-press, so a touch hold is timed here too
  const onTouchStart = (e) => {
    clearTimeout(hold?.t);
    const t = e.touches[0];
    if (!t) return;
    const two = e.touches.length === 2;
    if (!two && (e.touches.length > 1 || editable(e.target))) { hold = null; return; }
    const target = e.target;
    hold = { x: t.clientX, y: t.clientY, t: setTimeout(() => { hold = null; open(t.clientX, t.clientY, target); }, HOLD_MS) };
  };
  const onTouchMove = (e) => {
    if (!hold) return;
    const t = e.touches[0];
    if (!t || Math.hypot(t.clientX - hold.x, t.clientY - hold.y) > MOVE_PX) { clearTimeout(hold.t); hold = null; }
  };
  const onTouchEnd = () => { if (hold) { clearTimeout(hold.t); hold = null; } };
  const onResize = () => { if (shown) draw(); };

  doc.addEventListener("contextmenu", onContext);
  doc.addEventListener("pointerdown", onPointer, true);
  doc.addEventListener("touchstart", onTouchStart, { passive: true });
  doc.addEventListener("touchmove", onTouchMove, { passive: true });
  doc.addEventListener("touchend", onTouchEnd);
  doc.addEventListener("touchcancel", onTouchEnd);
  win.addEventListener("resize", onResize);
  doc.addEventListener("scroll", onResize, true);

  return {
    toggle(show = !shown) { shown = !!show; draw(); return shown; },
    refresh,
    redraw: draw,
    count: () => notes.length,
    destroy() {
      close();
      shown = false; draw();
      style.remove();
      doc.removeEventListener("contextmenu", onContext);
      doc.removeEventListener("pointerdown", onPointer, true);
      doc.removeEventListener("touchstart", onTouchStart);
      doc.removeEventListener("touchmove", onTouchMove);
      doc.removeEventListener("touchend", onTouchEnd);
      doc.removeEventListener("touchcancel", onTouchEnd);
      win.removeEventListener("resize", onResize);
      doc.removeEventListener("scroll", onResize, true);
    },
  };
}
