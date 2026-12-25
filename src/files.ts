// Satu-satunya tempat yang berbicara dengan sisi Rust.
import { invoke } from "@tauri-apps/api/core";
import { open, save, message } from "@tauri-apps/plugin-dialog";

export interface Loaded { content: string; mtime: number }

const filters = [
  { name: "Markdown", extensions: ["md", "markdown", "mdx", "txt"] },
];

export const pickOpen = () => open({ multiple: false, filters });
export const pickSave = (defaultPath: string) => save({ defaultPath, filters });
export const readFile = (path: string) => invoke<Loaded>("read_file", { path });
export const writeFile = (path: string, content: string, expected: number | null) =>
  invoke<number>("write_file", { path, content, expected });
export const readImage = (base: string, rel: string) =>
  invoke<ArrayBuffer>("read_image", { base, rel });
export const resolvePath = (base: string, rel: string) =>
  invoke<string>("resolve_path", { base, rel });
export const startupFile = () => invoke<string | null>("startup_file");

export const alertBox = (text: string) =>
  message(text, { title: "Simple Editor Markdown", kind: "error" });

export async function choose(text: string, yes: string, no: string): Promise<"yes" | "no" | "cancel"> {
  const r = await message(text, {
    title: "Simple Editor Markdown",
    kind: "warning",
    buttons: { yes, no, cancel: "Batal" },
  });
  return r === yes || r === "Yes" ? "yes" : r === no || r === "No" ? "no" : "cancel";
}
