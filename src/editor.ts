import { Compartment, EditorSelection, EditorState, Text } from "@codemirror/state";
import {
  EditorView, keymap, lineNumbers, highlightActiveLine, drawSelection, dropCursor,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { searchKeymap, search } from "@codemirror/search";
import { markdown, markdownKeymap, markdownLanguage } from "@codemirror/lang-markdown";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { tags } from "@lezer/highlight";

const highlight = HighlightStyle.define([
  { tag: tags.heading, fontWeight: "700", color: "var(--accent)" },
  { tag: tags.strong, fontWeight: "700" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: tags.strikethrough, textDecoration: "line-through" },
  { tag: [tags.link, tags.url], color: "var(--link)" },
  { tag: tags.monospace, color: "var(--code)" },
  { tag: [tags.processingInstruction, tags.quote, tags.comment], color: "var(--muted)" },
]);

/** Bungkus atau buka bungkus pilihan dengan penanda, mis. ** atau _. */
function wrap(mark: string) {
  return (view: EditorView) => {
    view.dispatch(view.state.changeByRange(({ from, to }) => {
      const doc = view.state.doc;
      const n = mark.length;
      if (doc.sliceString(from - n, from) === mark && doc.sliceString(to, to + n) === mark) {
        return {
          changes: [{ from: from - n, to: from }, { from: to, to: to + n }],
          range: EditorSelection.range(from - n, to - n),
        };
      }
      return {
        changes: [{ from, insert: mark }, { from: to, insert: mark }],
        range: EditorSelection.range(from + n, to + n),
      };
    }));
    return true;
  };
}

function link(view: EditorView) {
  view.dispatch(view.state.changeByRange(({ from, to }) => {
    const label = view.state.sliceDoc(from, to);
    const start = from + label.length + 3; // setelah "[label]("
    return {
      changes: { from, to, insert: `[${label}](url)` },
      range: EditorSelection.range(start, start + 3),
    };
  }));
  return true;
}

export function createEditor(parent: HTMLElement, onChange: () => void) {
  const wrapping = new Compartment();
  const extensions = [
    lineNumbers(),
    history(),
    drawSelection(),
    dropCursor(),
    highlightActiveLine(),
    search({ top: true }),
    markdown({ base: markdownLanguage }),
    syntaxHighlighting(highlight),
    wrapping.of(EditorView.lineWrapping),
    keymap.of([
      { key: "Mod-b", run: wrap("**") },
      { key: "Mod-i", run: wrap("_") },
      { key: "Mod-k", run: link },
      ...markdownKeymap, ...searchKeymap, ...historyKeymap, ...defaultKeymap, indentWithTab,
    ]),
    EditorView.contentAttributes.of({ "aria-label": "Editor Markdown", spellcheck: "false" }),
    EditorView.updateListener.of((u) => { if (u.docChanged) onChange(); }),
  ];
  const view = new EditorView({ parent, state: EditorState.create({ extensions }) });
  return {
    view,
    /** Ganti dokumen sekaligus membuang riwayat undo file sebelumnya. */
    load(text: string) { view.setState(EditorState.create({ doc: text, extensions })); },
    doc(): Text { return view.state.doc; },
  };
}
