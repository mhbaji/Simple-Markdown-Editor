import { Text } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { createEditor } from "./editor";
import { addHeadingIds, slugify, toHtml } from "./preview";
import * as files from "./files";
import "./style.css";

const $ = <T extends HTMLElement>(sel: string) => document.querySelector<T>(sel)!;
const preview = $("#preview");
const content = $("#content");
const toc = $("#toc");
const appWindow = getCurrentWindow();

type Mode = "read" | "split" | "edit";

let path: string | null = null;
let mtime: number | null = null;
let eol: "\r\n" | "\n" = "\r\n";
let bom = false;
let saved: Text = Text.of([""]);
let renderTimer = 0;
// Gambar lokal yang sudah dimuat, agar tidak dibaca ulang tiap kali mengetik.
const images = new Map<string, Promise<string>>();
let busy = false;

const editor = createEditor($("#editor"), () => {
  updateTitle();
  clearTimeout(renderTimer);
  // Dokumen besar dirender lebih jarang agar mengetik tetap lancar.
  renderTimer = window.setTimeout(render, editor.doc().length > 200_000 ? 600 : 120);
});

const mode = () => document.body.dataset.mode as Mode;
const isDirty = () => !editor.doc().eq(saved);
const baseName = (p: string) => p.split(/[\\/]/).pop()!;

function updateTitle() {
  const name = path ? baseName(path) : "Tanpa judul.md";
  const mark = isDirty() ? "• " : "";
  $("#filename").textContent = mark + name;
  $("#filename").title = path ?? "";
  appWindow.setTitle(`${mark}${name} - Simple Editor Markdown`).catch(() => {});
}

function notify(text: string) {
  $("#notice").textContent = text;
  setTimeout(() => { if ($("#notice").textContent === text) $("#notice").textContent = ""; }, 4000);
}

function render() {
  clearTimeout(renderTimer);
  renderTimer = 0;
  const source = editor.doc().toString();
  const words = source.match(/\S+/g)?.length ?? 0;
  $("#counts").textContent = `${words} kata, ${editor.doc().lines} baris`;
  $("#eol").textContent = eol === "\r\n" ? "CRLF" : "LF";


  // Gambar lokal ditahan dulu di template supaya WebView tidak memuatnya sendiri.
  const tpl = document.createElement("template");
  tpl.innerHTML = toHtml(source);
  const local: [HTMLImageElement, string][] = [];
  for (const img of tpl.content.querySelectorAll("img")) {
    img.removeAttribute("srcset");
    const src = img.getAttribute("src") ?? "";
    if (src && !/^(https?:|data:|\/\/)/i.test(src)) {
      img.removeAttribute("src");
      local.push([img, src]);
    }
  }
  tpl.content.querySelectorAll("source[srcset]").forEach((s) => s.remove());
  content.replaceChildren(tpl.content);
  buildToc();
  for (const [img, src] of local) loadImage(img, src);
}

function forgetImages() {
  for (const url of images.values()) url.then(URL.revokeObjectURL, () => {});
  images.clear();
}

async function fetchImage(base: string, rel: string): Promise<string> {
  const bytes = await files.readImage(base, rel);
  const type = /\.svg$/i.test(rel) ? "image/svg+xml" : "";
  return URL.createObjectURL(new Blob([bytes], { type }));
}

async function loadImage(img: HTMLImageElement, src: string) {
  if (!path) return;
  try {
    const rel = decodeURIComponent(src.split(/[?#]/)[0]);
    let url = images.get(rel);
    if (!url) {
      url = fetchImage(path, rel);
      images.set(rel, url);
      url.catch(() => images.delete(rel));
    }
    img.src = await url;
  } catch {
    img.title = `Gambar tidak bisa dimuat: ${src}`;
  }
}

function buildToc() {
  toc.replaceChildren(...addHeadingIds(content).map((h) => {
    const a = document.createElement("a");
    a.textContent = h.textContent;
    a.className = `l${h.tagName[1]}`;
    a.href = `#${h.id}`;
    a.onclick = (e) => {
      e.preventDefault();
      if (mode() === "edit") {
        jumpEditor(Number(h.dataset.line ?? 0));
      } else h.scrollIntoView();
    };
    return a;
  }));
}

function jumpEditor(line: number) {
  const view = editor.view;
  const pos = view.state.doc.line(Math.min(line + 1, view.state.doc.lines)).from;
  view.dispatch({ selection: { anchor: pos }, effects: EditorView.scrollIntoView(pos, { y: "start" }) });
  view.focus();
}

// ---------- File ----------

/** true jika boleh lanjut membuang isi sekarang. */
async function confirmDiscard(): Promise<boolean> {
  if (!isDirty()) return true;
  const answer = await files.choose("Ada perubahan yang belum disimpan.", "Simpan", "Buang");
  if (answer === "yes") return saveFile(false);
  return answer === "no";
}

/** Cegah dua dialog berjalan bersamaan (mis. Ctrl+O ditekan dua kali). */
async function exclusive(task: () => Promise<unknown>) {
  if (busy) return;
  busy = true;
  try { await task(); }
  catch (e) { await files.alertBox(String(e)); }
  finally { busy = false; }
}

function setDocument(text: string) {
  editor.load(text);
  saved = editor.doc();
  forgetImages();
  updateTitle();
  render();
  preview.scrollTop = 0;
}

async function loadPath(p: string) {
  const file = await files.readFile(p);
  bom = file.content.startsWith("\uFEFF");
  const raw = bom ? file.content.slice(1) : file.content;
  eol = raw.includes("\r\n") ? "\r\n" : "\n";
  path = p;
  mtime = file.mtime;
  setDocument(raw.replace(/\r\n?/g, "\n"));
}

async function openFile(p?: string) {
  if (!(await confirmDiscard())) return;
  const target = p ?? (await files.pickOpen());
  if (target) await loadPath(target);
}

async function newFile() {
  if (!(await confirmDiscard())) return;
  path = null; mtime = null; bom = false; eol = "\r\n";
  setDocument("");
  if (mode() === "read") setMode("split");
  editor.view.focus();
}

async function saveFile(saveAs: boolean): Promise<boolean> {
  let target = path;
  let expected = mtime;
  if (saveAs || !target) {
    target = await files.pickSave(path ?? "Tanpa judul.md");
    if (!target) return false;
    expected = null;
  }
  const doc = editor.doc();
  const text = (bom ? "\uFEFF" : "") + doc.sliceString(0, doc.length, eol);
  try {
    mtime = await files.writeFile(target, text, expected);
  } catch (e) {
    if (String(e) !== "CHANGED") throw e;
    const answer = await files.choose(
      "File ini sudah diubah program lain sejak dibuka.", "Timpa", "Muat ulang");
    if (answer === "cancel") return false;
    if (answer === "no") { await loadPath(target); return false; }
    mtime = await files.writeFile(target, text, null);
  }
  const moved = path !== target;
  path = target;
  saved = doc;
  updateTitle();
  if (moved) { forgetImages(); render(); }
  notify("Tersimpan");
  return true;
}

// ---------- Tampilan ----------

function store(key: string, value: string) {
  try { localStorage.setItem(key, value); } catch { /* abaikan */ }
}
function recall(key: string): string | null {
  try { return localStorage.getItem(key); } catch { return null; }
}

function setMode(m: Mode) {
  document.body.dataset.mode = m;
  store("mode", m);
  document.querySelectorAll<HTMLButtonElement>("#modes button").forEach((b) =>
    b.setAttribute("aria-pressed", String(b.dataset.mode === m)));
  if (m === "read") preview.focus();
  else editor.view.requestMeasure();
}

function toggleTheme() {
  const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
  document.documentElement.dataset.theme = next;
  store("theme", next);
}

function toggleToc() {
  toc.hidden = !toc.hidden;
  store("toc", toc.hidden ? "0" : "1");
}

function print() {
  if (renderTimer) render();
  window.print();
}

// Gulir pratinjau mengikuti editor saat berdampingan.
editor.view.scrollDOM.addEventListener("scroll", () => {
  if (mode() !== "split") return;
  const view = editor.view;
  const scroller = view.scrollDOM;
  const max = scroller.scrollHeight - scroller.clientHeight;
  if (scroller.scrollTop <= 0) { preview.scrollTop = 0; return; }
  if (scroller.scrollTop >= max - 2) { preview.scrollTop = preview.scrollHeight; return; }
  const top = view.lineBlockAtHeight(scroller.scrollTop);
  const line = view.state.doc.lineAt(top.from).number - 1;
  let before: HTMLElement | null = null;
  let after: HTMLElement | null = null;
  for (const el of content.querySelectorAll<HTMLElement>("[data-line]")) {
    if (Number(el.dataset.line) <= line) before = el;
    else { after = el; break; }
  }
  if (!before) return;
  const y = (el: HTMLElement) =>
    el.getBoundingClientRect().top - preview.getBoundingClientRect().top + preview.scrollTop;
  const a = Number(before.dataset.line);
  const b = after ? Number(after.dataset.line) : a;
  const ratio = b > a ? (line - a) / (b - a) : 0;
  preview.scrollTop = y(before) + (after ? (y(after) - y(before)) * ratio : 0);
});

// ---------- Tautan di pratinjau ----------

async function followLink(href: string) {
  if (/^(https?:|mailto:)/i.test(href)) return openUrl(href);
  if (href.startsWith("#")) {
    const id = `h-${slugify(decodeURIComponent(href.slice(1)))}`;
    content.querySelector(`[id="${CSS.escape(id)}"]`)?.scrollIntoView();
    return;
  }
  const rel = decodeURIComponent(href.split(/[?#]/)[0]);
  // Hanya dokumen teks yang dibuka. File lain (mis. .exe) sengaja diabaikan.
  if (path && /\.(md|markdown|mdx|txt)$/i.test(rel)) {
    const target = await files.resolvePath(path, rel);
    await exclusive(() => openFile(target));
  } else notify("Jenis tautan ini tidak dibuka");
}

for (const type of ["click", "auxclick"] as const) {
  content.addEventListener(type, (e) => {
    const a = (e.target as Element).closest("a, area");
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href");
    if (href && type === "click") followLink(href).catch((err) => files.alertBox(String(err)));
  });
}

// ---------- Tombol dan pintasan ----------

$("#btn-new").onclick = () => exclusive(newFile);
$("#btn-open").onclick = () => exclusive(() => openFile());
$("#btn-save").onclick = () => exclusive(() => saveFile(false));
$("#btn-toc").onclick = toggleToc;
$("#btn-print").onclick = print;
$("#btn-theme").onclick = toggleTheme;
document.querySelectorAll<HTMLButtonElement>("#modes button").forEach((b) => {
  b.onclick = () => setMode(b.dataset.mode as Mode);
});

window.addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
  const key = e.key.toLowerCase();
  const actions: Record<string, () => void> = {
    n: () => exclusive(newFile),
    o: e.shiftKey ? toggleToc : () => exclusive(() => openFile()),
    s: () => exclusive(() => saveFile(e.shiftKey)),
    p: print,
    "1": () => setMode("read"),
    "2": () => setMode("split"),
    "3": () => setMode("edit"),
  };
  if (actions[key]) {
    e.preventDefault();
    e.stopPropagation();
    actions[key]();
  }
}, true);

// ---------- Mulai ----------

async function start() {
  const dark = matchMedia("(prefers-color-scheme: dark)").matches;
  document.documentElement.dataset.theme = recall("theme") ?? (dark ? "dark" : "light");
  toc.hidden = recall("toc") !== "1";
  setMode((recall("mode") as Mode | null) ?? "split");
  setDocument("");

  await appWindow.onCloseRequested(async (event) => {
    if (busy) { event.preventDefault(); return; }
    if (!isDirty()) return;
    busy = true;
    try {
      if (!(await confirmDiscard())) event.preventDefault();
    } catch (e) {
      event.preventDefault();
      await files.alertBox(String(e));
    } finally { busy = false; }
  });

  await appWindow.onDragDropEvent((event) => {
    if (event.payload.type !== "drop") return;
    const file = event.payload.paths.find((p) => /\.(md|markdown|mdx|txt)$/i.test(p));
    if (file) exclusive(() => openFile(file));
    else notify("Hanya file .md, .markdown, .mdx, atau .txt");
  });

  const initial = await files.startupFile();
  if (initial) {
    await exclusive(async () => {
      await loadPath(initial);
      setMode("read"); // klik dua kali file: langsung mode baca
    });
  }
}

start().catch((e) => files.alertBox(String(e)));
