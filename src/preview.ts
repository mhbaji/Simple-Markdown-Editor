import MarkdownIt from "markdown-it";
import taskLists from "markdown-it-task-lists";
import DOMPurify from "dompurify";
import hljs from "highlight.js/lib/common";

const md = new MarkdownIt({
  html: true,
  linkify: true,
  highlight(code: string, lang: string): string {
    if (lang && hljs.getLanguage(lang)) {
      return `<pre><code class="hljs">${hljs.highlight(code, { language: lang }).value}</code></pre>`;
    }
    return "";
  },
}).use(taskLists);

// Simpan nomor baris sumber di tiap blok, dipakai untuk menyelaraskan gulir.
md.core.ruler.push("source_lines", (state) => {
  for (const t of state.tokens) {
    if (t.map && t.nesting >= 0) t.attrSet("data-line", String(t.map[0]));
  }
});

DOMPurify.addHook("uponSanitizeAttribute", (_node, data) => {
  // Hanya perataan kolom tabel yang boleh memakai style.
  if (data.attrName === "style" && !/^text-align:(left|right|center)$/.test(data.attrValue)) {
    data.keepAttr = false;
  }
});
DOMPurify.addHook("uponSanitizeElement", (node, data) => {
  // Satu-satunya input yang diizinkan adalah kotak centang daftar tugas.
  if (data.tagName === "input") {
    const el = node as HTMLInputElement;
    if (el.getAttribute("type") !== "checkbox") el.remove();
    else el.setAttribute("disabled", "");
  }
});

const escapeHtml = (s: string) => md.utils.escapeHtml(s);

export function toHtml(source: string): string {
  let body = source;
  let front = "";
  const m = /^---\n([\s\S]*?)\n---(?:\n|$)/.exec(source);
  if (m) {
    front = `<pre class="front-matter" data-line="0"><code>${escapeHtml(m[1])}</code></pre>`;
    // Ganti dengan baris kosong agar nomor baris tetap cocok.
    body = "\n".repeat(m[0].split("\n").length - 1) + source.slice(m[0].length);
  }
  return DOMPurify.sanitize(front + md.render(body), {
    FORBID_TAGS: ["style", "form", "button", "textarea", "select", "iframe", "object", "embed"],
  });
}

/** Beri id pada judul (untuk tautan #bagian dan daftar isi). */
export function addHeadingIds(root: HTMLElement): HTMLHeadingElement[] {
  const used = new Map<string, number>();
  const headings = [...root.querySelectorAll<HTMLHeadingElement>("h1,h2,h3,h4,h5,h6")];
  for (const h of headings) {
    const slug = slugify(h.textContent ?? "");
    const n = used.get(slug) ?? 0;
    used.set(slug, n + 1);
    h.id = `h-${slug}${n ? `-${n}` : ""}`;
  }
  return headings;
}

export function slugify(text: string): string {
  return text.trim().toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, "").replace(/\s/g, "-");
}
