import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface FileRef {
  path: string;
  name: string;
  sizeBytes?: number;
  pages?: number;
}

export interface PageMeta {
  index: number;
  widthPt: number;
  heightPt: number;
  rotation: number;
  snippet: string;
}

export interface CompressionReport {
  preset: "lossless" | "balanced" | "high";
  original_bytes: number;
  compressed_bytes: number;
  saved_bytes: number;
  saved_percent: number;
  pages: number;
  images_considered: number;
  images_downsampled: number;
  structural_fallback: boolean;
  images: unknown[];
}

export interface ProgressEvent {
  done: number;
  total: number;
  message: string;
}

export interface RotationEntry {
  page: number;
  degrees: number;
}

const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function runCommand<T>(
  cmd: string,
  args: Record<string, unknown>,
  makePreview: () => T,
): Promise<T> {
  if (isTauri) {
    return invoke<T>(cmd, args);
  }
  await delay(1100);
  return makePreview();
}

export async function cancelCurrent(): Promise<void> {
  if (isTauri) {
    await invoke("cmd_cancel_current");
  }
}

export async function onProgress(
  cb: (e: ProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauri) {
    return () => undefined;
  }
  return listen<ProgressEvent>("drdoc://progress", (event) => cb(event.payload));
}

function toStringArray(sel: unknown): string[] {
  if (typeof sel === "string") return [sel];
  if (Array.isArray(sel)) return sel.filter((s): s is string => typeof s === "string");
  return [];
}

export async function pickFiles(
  extensions: string[],
  multiple = true,
): Promise<string[]> {
  if (!isTauri) return [];
  const sel = await open({
    multiple,
    filters: [{ name: "Supported files", extensions }],
  });
  return toStringArray(sel);
}

export async function pickFolder(): Promise<string | null> {
  if (!isTauri) return null;
  const sel = await open({ directory: true, multiple: false });
  const arr = toStringArray(sel);
  return arr[0] ?? null;
}

export function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export interface FormFieldInfo {
  name: string;
  fieldType: string;
  value: string;
}

export interface DocumentMetadata {
  title: string | null;
  author: string | null;
  subject: string | null;
  keywords: string | null;
  creator: string | null;
  producer: string | null;
}

export interface RedactionOutcome {
  replacements: number;
  pagesAffected: number;
  output: string;
}

export interface TextReplacementOutcome {
  replacements: number;
  pagesAffected: number;
  output: string;
}

export const samplePdf: FileRef = {
  path: "Aldermore-Q3-report.pdf",
  name: "Aldermore-Q3-report.pdf",
  sizeBytes: 18432006,
  pages: 24,
};

export const samplePages: PageMeta[] = [
  { index: 1, widthPt: 595, heightPt: 842, rotation: 0, snippet: "Aldermore Quarterly Review : operating results, revenue up 12.4% year on year across all three regions." },
  { index: 2, widthPt: 595, heightPt: 842, rotation: 0, snippet: "Headcount grew to 1,204. Attrition held at 8.1%, our lowest since 2021." },
  { index: 3, widthPt: 595, heightPt: 842, rotation: 0, snippet: "Figure 2 : warehouse throughput by site. Leeds and Bristol both beat plan." },
  { index: 4, widthPt: 595, heightPt: 842, rotation: 0, snippet: "The board approved the Tilbury expansion. Phase one completes in March." },
  { index: 5, widthPt: 595, heightPt: 842, rotation: 0, snippet: "Cash reserves stand at £4.2m. No debt facilities drawn this quarter." },
  { index: 6, widthPt: 595, heightPt: 842, rotation: 90, snippet: "Appendix B : scanned signed minutes. This page is rotated in the original." },
];

export const sampleFormFields: FormFieldInfo[] = [
  { name: "full_name", fieldType: "text", value: "" },
  { name: "email", fieldType: "text", value: "" },
  { name: "agree_terms", fieldType: "checkbox", value: "Off" },
];

export const sampleMetadata: DocumentMetadata = {
  title: "Aldermore Quarterly Review",
  author: "Aldermore Group",
  subject: "Q3 operating results",
  keywords: "quarterly, operations",
  creator: "DrDoc desktop",
  producer: "DrDoc",
};

export function previewCompressionReport(original: number): CompressionReport {
  const compressed = Math.round(original * 0.28);
  const saved = original - compressed;
  return {
    preset: "balanced",
    original_bytes: original,
    compressed_bytes: compressed,
    saved_bytes: saved,
    saved_percent: (saved / original) * 100,
    pages: samplePdf.pages ?? 24,
    images_considered: 31,
    images_downsampled: 22,
    structural_fallback: false,
    images: [],
  };
}

export function formatBytes(n: number): string {
  if (n < 1024) return n + " B";
  const units = ["KB", "MB", "GB"];
  let v = n / 1024;
  let u = 0;
  while (v >= 1024 && u < units.length - 1) {
    v /= 1024;
    u += 1;
  }
  const decimals = u === 0 && v >= 100 ? 0 : 1;
  return v.toFixed(decimals) + " " + units[u];
}
