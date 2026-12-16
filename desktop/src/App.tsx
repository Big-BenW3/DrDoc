import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import {
  ArrowClockwise,
  ArrowCounterClockwise,
  ArrowsDownUp,
  Check,
  Crop,
  DotsSixVertical,
  EyeSlash,
  FileImage,
  FilePdf,
  FolderOpen,
  GitMerge,
  House,
  Images,
  Lock,
  NotePencil,
  Plus,
  Scissors,
  SidebarSimple,
  Stamp,
  Signature,
  SquaresFour,
  TextAa,
  Trash,
  UploadSimple,
  WarningCircle,
  X,
} from "@phosphor-icons/react";
import {
  cancelCurrent,
  formatBytes,
  isTauri,
  onProgress,
  pickFiles,
  pickFolder,
  previewCompressionReport,
  runCommand,
  samplePages,
  samplePdf,
  sampleFormFields,
  sampleMetadata,
  type CompressionReport,
  type DocumentMetadata,
  type FileRef,
  type FormFieldInfo,
  type PageMeta,
  type ProgressEvent,
  type RedactionOutcome,
  type RotationEntry,
  type TextReplacementOutcome,
} from "./api";

import logoUrl from "./assets/logo.svg";

// --- Shared operation hook --------------------------------------------------

interface OpState {
  busy: boolean;
  progress: ProgressEvent | null;
  error: string | null;
  success: string | null;
  run: <T>(fn: () => Promise<T>) => Promise<T | null>;
  cancel: () => void;
  setSuccess: (s: string | null) => void;
  setError: (s: string | null) => void;
}

function useOperation(): OpState {
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);
  const previewCancelled = useRef(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onProgress((e) => setProgress(e)).then((u) => {
      unlisten = u;
    });
    return () => unlisten?.();
  }, []);

  async function run<T>(fn: () => Promise<T>): Promise<T | null> {
    previewCancelled.current = false;
    setBusy(true);
    setError(null);
    setSuccess(null);
    setProgress({ done: 0, total: 0, message: "Starting…" });
    let timer: number | undefined;
    if (!isTauri) {
      const messages = ["Reading your file", "Working on it : still on this PC", "Checking the result", "Finishing up"];
      let step = 0;
      timer = window.setInterval(() => {
        step += 1;
        setProgress({
          done: Math.min(step, 6),
          total: 6,
          message: messages[Math.min(step - 1, messages.length - 1)],
        });
      }, 220);
    }
    try {
      const result = await fn();
      if (previewCancelled.current) return null;
      return result;
    } catch (e) {
      const msg = String(e);
      setError(
        msg.toLowerCase().includes("cancel")
          ? "Cancelled : nothing was written."
          : msg,
      );
      return null;
    } finally {
      if (timer !== undefined) window.clearInterval(timer);
      setBusy(false);
      setProgress(null);
    }
  }

  function cancel() {
    previewCancelled.current = true;
    void cancelCurrent();
    setBusy(false);
    setProgress(null);
    setError("Cancelled : nothing was written.");
  }

  return { busy, progress, error, success, run, cancel, setSuccess, setError };
}

// --- Shared UI pieces -------------------------------------------------------

function DropZone({
  title,
  hint,
  onPaths,
  onClick,
}: {
  title: string;
  hint: string;
  onPaths: (paths: string[]) => void;
  onClick?: () => void;
}) {
  const [over, setOver] = useState(false);

  useEffect(() => {
    function handler(e: Event) {
      const detail = (e as CustomEvent<string[]>).detail;
      if (Array.isArray(detail) && detail.length > 0) onPaths(detail);
    }
    window.addEventListener("drdoc-drop", handler);
    return () => window.removeEventListener("drdoc-drop", handler);
  }, [onPaths]);

  return (
    <div
      role="button"
      aria-label={title}
      tabIndex={0}
      onClick={onClick}
      onKeyDown={(e) => {
        if (onClick && (e.key === "Enter" || e.key === " ")) {
          e.preventDefault();
          onClick();
        }
      }}
      onDragOver={(e) => {
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setOver(false);
        const names = Array.from(e.dataTransfer.files).map((f) => f.name);
        if (names.length > 0) onPaths(names);
      }}
      className={
        "flex cursor-pointer flex-col items-center justify-center gap-2 rounded-2xl border-2 border-dashed px-6 py-12 text-center transition-colors " +
        (over ? "border-accent bg-accent/5" : "border-line bg-panel hover:border-accent/60")
      }
    >
      <span className="flex h-12 w-12 items-center justify-center rounded-full bg-accent/10 text-accent">
        <UploadSimple size={22} weight="bold" />
      </span>
      <span className="font-display text-lg text-ink">{title}</span>
      <span className="text-sm text-ink-soft">{hint}</span>
    </div>
  );
}

function FileRow({
  file,
  onRemove,
  right,
}: {
  file: FileRef;
  onRemove?: () => void;
  right?: React.ReactNode;
}) {
  return (
    <div className="rise-in flex items-center gap-3 rounded-xl border border-line bg-panel px-4 py-3.5 shadow-[0_1px_2px_rgba(0,0,0,0.05)]">
      <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-accent/10 text-accent-deep">
        <FilePdf size={19} weight="fill" />
      </span>
      <div className="min-w-0 flex-1">
        <p className="truncate text-sm font-semibold text-ink">{file.name}</p>
        <p className="text-xs text-ink-soft">
          {[file.sizeBytes ? formatBytes(file.sizeBytes) : null, file.pages ? `${file.pages} pages` : null]
            .filter(Boolean)
            .join(" · ") || "PDF document"}
        </p>
      </div>
      {right}
      {onRemove && (
        <button
          type="button"
          onClick={onRemove}
          aria-label={"Remove " + file.name}
          className="rounded-md p-1.5 text-ink-soft transition-colors hover:bg-paper hover:text-accent-deep"
        >
          <X size={16} />
        </button>
      )}
    </div>
  );
}

function Segmented<T extends string>({
  value,
  onChange,
  options,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: string }[];
}) {
  return (
    <div className="inline-flex max-w-full rounded-full border border-line bg-panel p-1">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          aria-pressed={value === o.value}
          onClick={() => onChange(o.value)}
          className={
            "pressable-sm rounded-full px-3 py-1.5 text-[13px] font-medium " +
            (value === o.value ? "bg-ink text-paper" : "text-ink-soft hover:text-ink")
          }
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

function ProgressCard({ op }: { op: OpState }) {
  if (!op.busy) return null;
  const p = op.progress;
  const pct = p && p.total > 0 ? Math.round((p.done / p.total) * 100) : null;
  return (
    <div className="rounded-xl border border-line bg-panel px-4 py-3.5">
      <div className="flex items-center justify-between gap-3">
        <p aria-live="polite" className="text-sm font-medium text-ink">{p?.message ?? "Working…"}</p>
        <button
          type="button"
          onClick={op.cancel}
          className="rounded-lg border border-line px-3 py-1 text-xs font-semibold text-accent-deep transition-colors hover:bg-accent/5"
        >
          Cancel
        </button>
      </div>
      <div role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined} className="mt-2.5 h-1.5 overflow-hidden rounded-full bg-[#e8e8ed]">
        <div
          className="h-full w-full origin-left rounded-full bg-accent transition-transform duration-250 ease-[cubic-bezier(0.23,1,0.32,1)]"
          style={{ transform: "scaleX(" + (pct === null ? 0.35 : pct / 100) + ")" }}
        />
      </div>
      {pct !== null && <p className="mt-1.5 text-xs text-ink-soft">{pct}%</p>}
    </div>
  );
}

function ErrorBanner({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <div role="alert" className="flex items-start gap-2.5 rounded-xl border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-900">
      <WarningCircle size={18} weight="fill" className="mt-0.5 shrink-0 text-red-700" />
      <span>{message}</span>
    </div>
  );
}

function SuccessBanner({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <div role="status" className="rise-in flex items-start gap-2.5 rounded-xl border border-green-600/20 bg-green-50 px-4 py-3 text-sm text-green-950">
      <Check size={18} weight="bold" className="mt-0.5 shrink-0 text-green-600" />
      <span className="break-all">{message}</span>
    </div>
  );
}

function PrimaryButton({
  children,
  onClick,
  disabled,
  autoFocus,
}: {
  children: React.ReactNode;
  onClick: () => void;
  disabled?: boolean;
  autoFocus?: boolean;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      autoFocus={autoFocus}
      className="pressable inline-flex items-center gap-2 rounded-xl bg-accent px-5 py-3 text-sm font-semibold text-white shadow-[0_2px_10px_rgba(232,90,23,0.28)] hover:bg-accent-deep disabled:cursor-not-allowed disabled:opacity-40 disabled:shadow-none"
    >
      {children}
    </button>
  );
}

function ScreenHeading({ title, sub }: { title: string; sub: string }) {
  return (
    <div className="rise-in">
      <h1 className="font-display text-[32px] font-semibold leading-tight tracking-tight text-ink">{title}</h1>
      <p className="mt-2 max-w-[68ch] text-[15px] leading-relaxed text-ink-soft">{sub}</p>
    </div>
  );
}

function toRefs(paths: string[]): FileRef[] {
  return paths.map((p) => ({ path: p, name: p.split(/[\\/]/).pop() || p }));
}

function deriveName(path: string, suffix: string): string {
  return path.replace(/\.pdf$/i, "") + "-" + suffix + ".pdf";
}

// --- Compress ---------------------------------------------------------------

type Preset = "lossless" | "balanced" | "high";

const PRESETS: { value: Preset; label: string; desc: string; badge?: string }[] = [
  { value: "balanced", label: "Balanced", desc: "Crisp text, smaller photos. Best for most files.", badge: "Recommended" },
  { value: "high", label: "High compression", desc: "Smallest file : for email and upload limits." },
  { value: "lossless", label: "Lossless only", desc: "Tidies the file structure. Photo quality untouched." },
];

function CompressScreen() {
  const op = useOperation();
  const [files, setFiles] = useState<FileRef[]>(isTauri ? [] : [samplePdf]);
  const [preset, setPreset] = useState<Preset>("balanced");
  const [report, setReport] = useState<CompressionReport | null>(null);
  const [outputPath, setOutputPath] = useState<string | null>(null);

  async function addPaths(paths: string[]) {
    const picked = await pickFiles(["pdf"]);
    void picked;
    setFiles((prev) => [...prev, ...toRefs(paths)]);
  }

  async function browse() {
    const paths = await pickFiles(["pdf"]);
    if (paths.length > 0) setFiles((prev) => [...prev, ...toRefs(paths)]);
  }

  async function start() {
    if (files.length === 0) return;
    let lastReport: CompressionReport | null = null;
    let lastOutput = "";
    let doneCount = 0;
    for (const file of files) {
      const result = await op.run(() =>
        runCommand("cmd_compress_file", { input: file.path, output: null, preset }, () => ({
          report: previewCompressionReport(file.sizeBytes ?? samplePdf.sizeBytes ?? 1000000),
          output: deriveName(file.path, "compressed"),
        })),
      );
      if (!result) return;
      lastReport = result.report;
      lastOutput = result.output;
      doneCount += 1;
    }
    if (lastReport) {
      setReport(lastReport);
      setOutputPath(lastOutput);
      op.setSuccess(doneCount > 1 ? "Saved " + doneCount + " compressed files. Last: " + lastOutput : "Saved to " + lastOutput);
    }
  }

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading
        title="Shrink File Size"
        sub="Make a PDF smaller. The original stays untouched."
      />
      {files.length === 0 ? (
        <DropZone
          title="Drop a PDF here"
          hint="or click to browse : nothing leaves this PC"
          onPaths={addPaths}
          onClick={browse}
        />
      ) : (
        <div className="flex flex-col gap-2">
          {files.map((f, i) => (
            <FileRow
              key={f.path + i}
              file={f}
              onRemove={() => setFiles(files.filter((_, j) => j !== i))}
            />
          ))}
          <button
            type="button"
            onClick={browse}
            className="mt-1 inline-flex w-fit items-center gap-1.5 rounded-lg px-2 py-1 text-sm font-medium text-accent-deep hover:bg-accent/5"
          >
            <Plus size={15} weight="bold" /> Add another PDF
          </button>
        </div>
      )}

      <div>
        <p className="mb-2 text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">How much smaller?</p>
        <div className="grid gap-2 sm:grid-cols-3">
          {PRESETS.map((p) => (
            <button
              key={p.value}
              type="button"
              onClick={() => setPreset(p.value)}
              aria-pressed={preset === p.value}
              className={
                "card-hover rounded-xl border px-4 py-3 text-left " +
                (preset === p.value
                  ? "border-accent bg-accent/5 ring-1 ring-accent"
                  : "border-line bg-panel hover:border-accent/50")
              }
            >
              <span className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm font-semibold text-ink">
                {p.label}
                {p.badge && (
                  <span className="shrink-0 rounded-full bg-blue-accent px-2 py-0.5 text-[9px] font-bold uppercase tracking-wide text-white">
                    {p.badge}
                  </span>
                )}
              </span>
              <span className="mt-1 block text-[13px] leading-snug text-ink-soft">{p.desc}</span>
            </button>
          ))}
        </div>
      </div>

      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />

      <div className="flex items-center gap-3">
        <PrimaryButton onClick={start} disabled={files.length === 0 || op.busy}>
          <ArrowsDownUp size={17} weight="bold" />
          Shrink this file
        </PrimaryButton>
        <span className="text-sm text-ink-soft">Saved beside the original as <em className="font-display not-italic">…-compressed.pdf</em></span>
      </div>

      {report && (
        <section className="rise-in rounded-2xl border border-line bg-panel p-6">
          <div className="flex flex-wrap items-end justify-between gap-3">
            <div>
              <p className="text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">You save</p>
              <p className="font-display text-4xl text-blue-accent">{report.saved_percent.toFixed(0)}%</p>
            </div>
            <p className="text-sm text-ink-soft">
              {report.pages} pages · {report.images_downsampled} of {report.images_considered} images made smaller
            </p>
          </div>
          <div className="mt-4 flex flex-col gap-3">
            <div>
              <div className="flex justify-between text-xs text-ink-soft">
                <span>Before</span>
                <span className="font-semibold text-ink">{formatBytes(report.original_bytes)}</span>
              </div>
              <div className="mt-1 h-2.5 rounded-full bg-paper">
                <div className="h-full w-full rounded-full bg-ink/70" />
              </div>
            </div>
            <div>
              <div className="flex justify-between text-xs text-ink-soft">
                <span>After</span>
                <span className="font-semibold text-blue-accent">{formatBytes(report.compressed_bytes)}</span>
              </div>
              <div className="mt-1 h-2.5 rounded-full bg-paper">
                <div
                  className="bar-grow h-full rounded-full bg-blue-accent"
                  style={{ width: Math.max(4, (report.compressed_bytes / Math.max(1, report.original_bytes)) * 100) + "%" }}
                />
              </div>
            </div>
          </div>
          {outputPath && <p className="mt-4 break-all text-xs text-ink-soft">New file: {outputPath}</p>}
        </section>
      )}
    </div>
  );
}

// --- Merge ------------------------------------------------------------------

function MergeScreen() {
  const op = useOperation();
  const [files, setFiles] = useState<FileRef[]>(
    isTauri
      ? []
      : [
          samplePdf,
          { path: "invoices-september.pdf", name: "invoices-september.pdf", sizeBytes: 842_117, pages: 6 },
        ],
  );

  function move(i: number, dir: -1 | 1) {
    const j = i + dir;
    if (j < 0 || j >= files.length) return;
    const next = [...files];
    const tmp = next[i];
    next[i] = next[j];
    next[j] = tmp;
    setFiles(next);
  }

  async function browse() {
    const paths = await pickFiles(["pdf"]);
    if (paths.length > 0) setFiles((prev) => [...prev, ...toRefs(paths)]);
  }

  async function start() {
    const out = await op.run(() =>
      runCommand(
        "cmd_merge_files",
        { inputs: files.map((f) => f.path), output: null },
        () => deriveName(files[0].path, "merged"),
      ),
    );
    if (out) op.setSuccess("Combined file saved to " + String(out));
  }

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading
        title="Combine PDFs"
        sub="Combine PDFs into one file, in your order."
      />
      {files.length === 0 ? (
        <DropZone title="Drop PDFs here" hint="add them in the order they should appear" onPaths={(p) => setFiles((prev) => [...prev, ...toRefs(p)])} onClick={browse} />
      ) : (
        <div className="flex flex-col gap-2">
          {files.map((f, i) => (
            <div key={f.name + i} className="flex items-center gap-1.5">
              <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-ink font-display text-sm text-paper">
                {i + 1}
              </span>
              <div className="min-w-0 flex-1">
                <FileRow
                  file={f}
                  onRemove={() => setFiles(files.filter((_, j) => j !== i))}
                  right={
                    <span className="flex gap-0.5">
                      <button type="button" aria-label="Move up" onClick={() => move(i, -1)} className="rounded-md p-1.5 text-ink-soft hover:bg-paper hover:text-ink">↑</button>
                      <button type="button" aria-label="Move down" onClick={() => move(i, 1)} className="rounded-md p-1.5 text-ink-soft hover:bg-paper hover:text-ink">↓</button>
                    </span>
                  }
                />
              </div>
            </div>
          ))}
          <button type="button" onClick={browse} className="mt-1 inline-flex w-fit items-center gap-1.5 rounded-lg px-2 py-1 text-sm font-medium text-accent-deep hover:bg-accent/5">
            <Plus size={15} weight="bold" /> Add another PDF
          </button>
        </div>
      )}
      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />
      <div>
        <PrimaryButton onClick={start} disabled={files.length < 2 || op.busy}>
          <GitMerge size={17} weight="bold" /> Combine into one PDF
        </PrimaryButton>
        <p className="mt-2 text-sm text-ink-soft">Saved as <em className="font-display not-italic">…-merged.pdf</em> beside the first file.</p>
      </div>
    </div>
  );
}

// --- Split ------------------------------------------------------------------

function SplitScreen() {
  const op = useOperation();
  const [file, setFile] = useState<FileRef | null>(isTauri ? null : samplePdf);
  const [mode, setMode] = useState<"keep" | "burst">("keep");
  const [ranges, setRanges] = useState("1-3, 5");
  const [folder, setFolder] = useState("");

  async function browse() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) setFile(toRefs(paths)[0]);
  }

  async function start() {
    if (!file) return;
    if (mode === "burst") {
      const count = file.pages ?? 24;
      const names = Array.from({ length: count }, (_, i) => deriveName(file.path, "page-" + String(i + 1).padStart(3, "0")));
      const out = await op.run(() =>
        runCommand("cmd_split_file", { input: file.path, output: null, pages: null, burst: true, outDir: folder || null }, () => names),
      );
      if (out) op.setSuccess("Saved " + count + " single-page files" + (folder ? " into " + folder : "") + ".");
    } else {
      const out = await op.run(() =>
        runCommand("cmd_split_file", { input: file.path, output: null, pages: ranges, burst: false, outDir: null }, () => deriveName(file.path, "split")),
      );
      if (out) op.setSuccess("Saved the selected pages to " + String(out));
    }
  }

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading
        title="Split Pages"
        sub="Keep selected pages, or one file per page."
      />
      {file ? (
        <FileRow file={file} onRemove={() => setFile(null)} />
      ) : (
        <DropZone title="Drop a PDF here" hint="or click to browse" onPaths={(p) => setFile(toRefs(p)[0] ?? null)} onClick={browse} />
      )}
      <div className="flex flex-wrap items-center gap-3">
        <Segmented value={mode} onChange={setMode} options={[{ value: "keep", label: "Keep selected pages" }, { value: "burst", label: "One file per page" }]} />
      </div>
      {mode === "keep" ? (
        <label className="block max-w-lg">
          <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Pages to keep</span>
          <input
            value={ranges}
            onChange={(e) => setRanges(e.target.value)}
            placeholder="e.g. 1-3, 5, 8-10"
            className="w-full rounded-xl border border-line bg-panel px-4 py-3 font-display text-lg text-ink outline-none placeholder:text-ink/30 focus:border-accent"
          />
          <span className="mt-1.5 block text-xs text-ink-soft">Ranges are saved into one new PDF. The original file is unchanged.</span>
        </label>
      ) : (
        <label className="block max-w-lg">
          <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Save pages into folder</span>
          <span className="flex gap-2">
            <input value={folder} onChange={(e) => setFolder(e.target.value)} placeholder="Leave empty for a new folder beside the PDF" className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-accent" />
            <button type="button" onClick={async () => { const f = await pickFolder(); if (f) setFolder(f); }} className="inline-flex shrink-0 items-center gap-1.5 rounded-xl border border-line bg-panel px-3 text-sm font-medium text-ink hover:border-accent/60">
              <FolderOpen size={16} /> Browse
            </button>
          </span>
        </label>
      )}
      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />
      <div>
        <PrimaryButton onClick={start} disabled={!file || op.busy}>
          <Scissors size={17} weight="bold" /> {mode === "burst" ? "Split into single pages" : "Save selected pages"}
        </PrimaryButton>
      </div>
    </div>
  );
}

// --- Organize ---------------------------------------------------------------

interface OrganizePage {
  meta: PageMeta;
  rotationDelta: number;
  deleted: boolean;
}

function OrganizeScreen() {
  const op = useOperation();
  const [file, setFile] = useState<FileRef | null>(isTauri ? null : samplePdf);
  const [pages, setPages] = useState<OrganizePage[]>(
    isTauri ? [] : samplePages.map((m) => ({ meta: m, rotationDelta: 0, deleted: false })),
  );
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [insertedFile, setInsertedFile] = useState<FileRef | null>(null);
  const [insertPos, setInsertPos] = useState("");

  async function loadPaths(paths: string[]) {
    const first = toRefs(paths)[0];
    if (!first) return;
    setFile(first);
    const metas = await runCommand<PageMeta[]>("cmd_inspect_pages", { path: first.path }, () => samplePages);
    setPages(metas.map((m) => ({ meta: m, rotationDelta: 0, deleted: false })));
  }

  async function browse() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) void loadPaths(paths);
  }

  function rotate(i: number) {
    setPages((prev) => prev.map((p, j) => (j === i ? { ...p, rotationDelta: (p.rotationDelta + 90) % 360 } : p)));
  }

  function toggleDelete(i: number) {
    setPages((prev) => prev.map((p, j) => (j === i ? { ...p, deleted: !p.deleted } : p)));
  }

  function reorder(from: number, to: number) {
    setPages((prev) => {
      const next = [...prev];
      const [moved] = next.splice(from, 1);
      next.splice(to, 0, moved);
      return next;
    });
  }

  async function pickInsert() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) setInsertedFile(toRefs(paths)[0]);
  }

  async function save() {
    if (!file) return;
    const order = pages.filter((p) => !p.deleted).map((p) => p.meta.index);
    const deletions = pages.filter((p) => p.deleted).map((p) => p.meta.index);
    const rotations: RotationEntry[] = pages
      .filter((p) => !p.deleted && p.rotationDelta !== 0)
      .map((p) => ({ page: p.meta.index, degrees: p.rotationDelta }));
    const out = await op.run(() =>
      runCommand<string>(
        "cmd_organize_file",
        {
          input: file.path,
          output: null,
          order,
          rotations,
          deletions,
          insertPath: insertedFile ? insertedFile.path : null,
          insertAt: insertedFile ? (insertPos.trim() === "" ? -1 : Math.max(0, parseInt(insertPos, 10) || 0)) : -1,
        },
        () => deriveName(file.path, "organized"),
      ),
    );
    if (out) op.setSuccess("Organized copy saved to " + out);
  }

  const kept = pages.filter((p) => !p.deleted).length;
  const rotatedCount = pages.filter((p) => !p.deleted && p.rotationDelta !== 0).length;
  const deletedCount = pages.length - kept;

  if (!file) {
    return (
      <div className="flex flex-col gap-8">
        <ScreenHeading title="Organize Pages" sub="Reorder, rotate and remove pages." />
        <DropZone title="Drop a PDF here" hint="or click to browse : pages appear below" onPaths={loadPaths} onClick={browse} />
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <ScreenHeading title="Organize Pages" sub="Drag to reorder. Turn or remove pages, then save." />
        <button type="button" onClick={() => { setFile(null); setPages([]); }} className="mt-2 rounded-lg border border-line bg-panel px-3 py-1.5 text-xs font-semibold text-ink-soft hover:border-accent/60 hover:text-ink">
          Choose a different file
        </button>
      </div>
      <FileRow file={{ ...file, pages: pages.length || file.pages }} />
      <div className="grid grid-cols-2 gap-5 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5">
        {pages.map((p, i) => {
          const totalRotation = (p.meta.rotation + p.rotationDelta) % 360;
          return (
            <div
              key={p.meta.index}
              draggable
              onDragStart={() => setDragIndex(i)}
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                if (dragIndex !== null) reorder(dragIndex, i);
                setDragIndex(null);
              }}
              className={
                "rise-in card-hover rounded-xl border bg-panel p-2.5 shadow-[0_1px_3px_rgba(0,0,0,0.07)] " +
                (dragIndex === i ? "scale-[0.98] opacity-60 " : "") +
                (p.deleted ? "border-line opacity-45" : "border-line hover:border-accent/50")
              }
              style={{ animationDelay: i * 40 + "ms" }}
            >
              <div className="relative overflow-hidden rounded-md bg-white shadow-[inset_0_0_0_1px_rgba(27,23,18,0.08)]" style={{ aspectRatio: "3 / 4" }}>
                <div
                  className="absolute inset-0 flex items-start justify-center p-3"
                  style={{ transform: totalRotation === 90 || totalRotation === 270 ? "rotate(90deg) scale(0.78)" : "none" }}
                >
                  <p className="font-doc text-[10px] leading-[1.5] text-ink/75 line-clamp-[8]">{p.meta.snippet}</p>
                </div>
                {p.deleted && (
                  <span className="absolute inset-0 flex items-center justify-center bg-paper/60 font-display text-lg italic text-accent-deep">removed</span>
                )}
                <span aria-hidden="true" className="absolute bottom-1.5 left-1.5 flex cursor-grab items-center rounded bg-ink/70 px-1 py-0.5 text-white active:cursor-grabbing">
                  <DotsSixVertical size={12} />
                </span>
              </div>
              <div className="mt-2 flex items-center justify-between">
                <span className="font-display text-sm text-ink">Page {p.meta.index}</span>
                <span className="text-[11px] text-ink-soft">{totalRotation}°</span>
              </div>
              <div className="mt-1.5 flex gap-1.5">
                <button type="button" onClick={() => rotate(i)} aria-label={"Rotate page " + p.meta.index} className="flex flex-1 items-center justify-center gap-1 rounded-md border border-line py-1.5 text-xs font-medium text-ink transition-colors hover:border-accent/60 hover:text-accent-deep">
                  <ArrowClockwise size={13} /> Turn
                </button>
                <button
                  type="button"
                  onClick={() => toggleDelete(i)}
                  aria-label={(p.deleted ? "Restore page " : "Remove page ") + p.meta.index}
                  className={
                    "flex flex-1 items-center justify-center gap-1 rounded-md border py-1.5 text-xs font-medium transition-colors " +
                    (p.deleted
                      ? "border-blue-accent/40 text-blue-accent hover:bg-teal-50"
                      : "border-line text-ink hover:border-red-300 hover:text-red-700")
                  }
                >
                  {p.deleted ? <ArrowCounterClockwise size={13} /> : <Trash size={13} />}
                  {p.deleted ? "Restore" : "Remove"}
                </button>
              </div>
            </div>
          );
        })}
      </div>
      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />
      {insertedFile && (
        <div className="flex flex-wrap items-center gap-3">
          <div className="min-w-0 flex-1">
            <FileRow file={insertedFile} onRemove={() => setInsertedFile(null)} />
          </div>
          <label className="flex items-center gap-2 text-sm text-ink-soft">
            Insert after page
            <input
              value={insertPos}
              onChange={(e) => setInsertPos(e.target.value)}
              placeholder="At end"
              inputMode="numeric"
              aria-label="Insert after page number"
              className="w-24 rounded-lg border border-line bg-panel px-3 py-2 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-accent"
            />
          </label>
        </div>
      )}
      <div className="flex flex-wrap items-center gap-4 rounded-2xl border border-line bg-panel px-6 py-5">
        <p className="text-sm text-ink-soft">
          <span className="font-semibold text-ink">{kept} pages</span> kept
          {rotatedCount > 0 ? " · " + rotatedCount + " rotated" : ""}
          {deletedCount > 0 ? " · " + deletedCount + " removed" : ""}
        </p>
        <button type="button" onClick={pickInsert} className="pressable-sm inline-flex items-center gap-1.5 rounded-lg border border-line px-3 py-2 text-sm font-medium text-ink hover:border-accent/60">
          <Plus size={15} weight="bold" /> Insert PDF pages
        </button>
        <span className="flex-1" />
        <PrimaryButton onClick={save} disabled={kept === 0 || op.busy}>
          <Check size={17} weight="bold" /> Save organized copy
        </PrimaryButton>
      </div>
    </div>
  );
}

// --- Watermark --------------------------------------------------------------

type Position = "center" | "header" | "footer";

function WatermarkScreen() {
  const op = useOperation();
  const [file, setFile] = useState<FileRef | null>(isTauri ? null : samplePdf);
  const [text, setText] = useState("DRAFT");
  const [position, setPosition] = useState<Position>("center");
  const [opacity, setOpacity] = useState(0.3);
  const [angle, setAngle] = useState(45);
  const [fontSize, setFontSize] = useState(48);
  const [pagesSpec, setPagesSpec] = useState("");
  const [mode, setMode] = useState<"stamp" | "numbers">("stamp");
  const [numFormat, setNumFormat] = useState<"plain" | "of" | "slash">("of");
  const [numPosition, setNumPosition] = useState<"bottom-center" | "bottom-right" | "top-center">("bottom-center");
  const [startAt, setStartAt] = useState("1");

  async function browse() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) setFile(toRefs(paths)[0]);
  }

  async function start() {
    if (!file) return;
    const pagesArg = pagesSpec.trim() ? pagesSpec : null;
    if (mode === "numbers") {
      const format = numFormat === "plain" ? "{page}" : numFormat === "of" ? "{page} of {pages}" : "{page} / {pages}";
      const out = await op.run(() =>
        runCommand(
          "cmd_page_numbers",
          { input: file.path, output: null, position: numPosition, format, startAt: Math.max(1, parseInt(startAt, 10) || 1), fontSize: Math.min(fontSize, 28), pages: pagesArg },
          () => deriveName(file.path, "numbered"),
        ),
      );
      if (out) op.setSuccess("Numbered copy saved to " + String(out));
      return;
    }
    const out = await op.run(() =>
      runCommand(
        "cmd_watermark_file",
        {
          input: file.path,
          output: null,
          text,
          opacity,
          angle,
          fontSize,
          position,
          pages: pagesArg,
        },
        () => deriveName(file.path, "watermarked"),
      ),
    );
    if (out) op.setSuccess("Watermarked copy saved to " + String(out));
  }

  const numberPreview =
    numFormat === "plain" ? String(Math.max(1, parseInt(startAt, 10) || 1)) : (Math.max(1, parseInt(startAt, 10) || 1) + (numFormat === "of" ? " of " : " / ") + (file?.pages ?? 24));

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading title="Add Watermark" sub="Stamp words or page numbers on your pages." />
      <div className="grid items-start gap-6 md:grid-cols-[minmax(0,1fr)_280px]">
        <div className="flex min-w-0 flex-col gap-5">
          <Segmented
            value={mode}
            onChange={(v) => {
              setMode(v);
              if (v === "numbers" && fontSize > 28) setFontSize(11);
            }}
            options={[{ value: "stamp", label: "Stamp text" }, { value: "numbers", label: "Page numbers" }]}
          />
          {file ? (
            <FileRow file={file} onRemove={() => setFile(null)} />
          ) : (
            <DropZone title="Drop a PDF here" hint="or click to browse" onPaths={(p) => setFile(toRefs(p)[0] ?? null)} onClick={browse} />
          )}
          {mode === "stamp" && (<>
          <label className="block max-w-md">
            <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Watermark words</span>
            <input value={text} onChange={(e) => setText(e.target.value)} className="w-full rounded-xl border border-line bg-panel px-4 py-3 font-display text-xl tracking-wide text-ink outline-none focus:border-accent" />
          </label>
          <div>
            <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Position</span>
            <Segmented value={position} onChange={setPosition} options={[{ value: "center", label: "Middle" }, { value: "header", label: "Top" }, { value: "footer", label: "Bottom" }]} />
          </div>
          <div className="grid max-w-md gap-5">
            <label className="block">
              <span className="mb-1 flex justify-between text-sm text-ink">Faintness <span className="text-ink-soft">{Math.round(opacity * 100)}% solid</span></span>
              <input type="range" min={5} max={100} value={Math.round(opacity * 100)} onChange={(e) => setOpacity(Number(e.target.value) / 100)} className="w-full" aria-label="Opacity" />
            </label>
            <label className="block">
              <span className="mb-1 flex justify-between text-sm text-ink">Angle <span className="text-ink-soft">{angle}°</span></span>
              <input type="range" min={0} max={90} value={angle} onChange={(e) => setAngle(Number(e.target.value))} disabled={position !== "center"} className="w-full disabled:opacity-40" aria-label="Angle" />
            </label>
            <label className="block">
              <span className="mb-1 flex justify-between text-sm text-ink">Letter size <span className="text-ink-soft">{fontSize} pt</span></span>
              <input type="range" min={18} max={96} value={fontSize} onChange={(e) => setFontSize(Number(e.target.value))} className="w-full" aria-label="Font size" />
            </label>
            <label className="block">
              <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Only on these pages (optional)</span>
              <input value={pagesSpec} onChange={(e) => setPagesSpec(e.target.value)} placeholder="Leave empty for every page" className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-accent" />
            </label>
          </div>
          </>)}
          {mode === "numbers" && (
          <div className="grid max-w-md gap-5">
            <div>
              <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Format</span>
              <Segmented value={numFormat} onChange={setNumFormat} options={[{ value: "plain", label: "Just number" }, { value: "of", label: "1 of 12" }, { value: "slash", label: "1 / 12" }]} />
            </div>
            <div>
              <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Position</span>
              <Segmented value={numPosition} onChange={setNumPosition} options={[{ value: "bottom-center", label: "Bottom middle" }, { value: "bottom-right", label: "Bottom right" }, { value: "top-center", label: "Top middle" }]} />
            </div>
            <label className="block">
              <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Start numbering at</span>
              <input type="number" min={1} value={startAt} onChange={(e) => setStartAt(e.target.value)} className="w-28 rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none focus:border-accent" />
            </label>
            <label className="block">
              <span className="mb-1 flex justify-between text-sm text-ink">Number size <span className="text-ink-soft">{Math.min(fontSize, 28)} pt</span></span>
              <input type="range" min={8} max={28} value={Math.min(fontSize, 28)} onChange={(e) => setFontSize(Number(e.target.value))} className="w-full" aria-label="Page number size" />
            </label>
          </div>
          )}
          <ProgressCard op={op} />
          <ErrorBanner message={op.error} />
          <SuccessBanner message={op.success} />
          <div>
            <PrimaryButton onClick={start} disabled={!file || (mode === "stamp" && text.trim() === "") || op.busy}>
              <Stamp size={17} weight="bold" /> {mode === "numbers" ? "Add page numbers" : "Add watermark"}
            </PrimaryButton>
          </div>
        </div>
        <div className="lg:sticky lg:top-0">
          <p className="mb-2 text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Live preview</p>
          <div className="relative overflow-hidden rounded-lg border border-line bg-white shadow-[0_10px_30px_rgba(60,45,25,0.12)]" style={{ aspectRatio: "3 / 4" }}>
            <div className="flex flex-col gap-2.5 p-5">
              <p className="font-doc text-[13px] font-bold text-ink/85">Aldermore Quarterly Review</p>
              {["h-2 w-11/12", "h-2 w-full", "h-2 w-10/12", "h-2 w-full", "h-2 w-7/12", "h-2 w-full", "h-2 w-9/12", "h-2 w-full"].map((cls, i) => (
                <div key={i} className={"rounded bg-ink/10 " + cls} />
              ))}
            </div>
            {mode === "stamp" && text.trim() !== "" && position === "center" && (
              <span
                className="absolute left-1/2 top-1/2 whitespace-nowrap font-doc font-bold text-ink"
                style={{
                  opacity,
                  fontSize: fontSize * 0.42,
                  transform: "translate(-50%, -50%) rotate(-" + angle + "deg)",
                }}
              >
                {text}
              </span>
            )}
            {mode === "stamp" && text.trim() !== "" && position === "header" && (
              <span className="absolute left-1/2 top-3 -translate-x-1/2 whitespace-nowrap font-doc font-bold text-ink" style={{ opacity, fontSize: fontSize * 0.4 }}>
                {text}
              </span>
            )}
            {mode === "numbers" && numPosition === "top-center" && (
              <span className="absolute left-1/2 top-3 -translate-x-1/2 whitespace-nowrap font-doc font-bold text-ink" style={{ opacity: 1, fontSize: fontSize * 0.85 }}>{numberPreview}</span>
            )}
            {mode === "numbers" && numPosition === "bottom-center" && (
              <span className="absolute bottom-3 left-1/2 -translate-x-1/2 whitespace-nowrap font-doc font-bold text-ink" style={{ opacity: 1, fontSize: fontSize * 0.85 }}>{numberPreview}</span>
            )}
            {mode === "numbers" && numPosition === "bottom-right" && (
              <span className="absolute bottom-3 right-4 whitespace-nowrap font-doc font-bold text-ink" style={{ opacity: 1, fontSize: fontSize * 0.85 }}>{numberPreview}</span>
            )}
            {mode === "stamp" && text.trim() !== "" && position === "footer" && (
              <span className="absolute bottom-3 left-1/2 -translate-x-1/2 whitespace-nowrap font-doc font-bold text-ink" style={{ opacity, fontSize: fontSize * 0.4 }}>
                {text}
              </span>
            )}
          </div>
          <p className="mt-2 text-xs leading-relaxed text-ink-soft">Saved on every chosen page.</p>
        </div>
      </div>
    </div>
  );
}

// --- Images to PDF ----------------------------------------------------------

const TILE_TINTS = ["bg-blue-accent", "bg-accent", "bg-[#8a6d2f]", "bg-[#4a5d23]"];

function ImagesScreen() {
  const op = useOperation();
  const [files, setFiles] = useState<string[]>(
    isTauri ? [] : ["warehouse-photo-01.png", "loading-dock.jpg"],
  );
  const [pageSize, setPageSize] = useState<"a4" | "letter" | "fit">("a4");
  const [margin, setMargin] = useState(36);

  async function browse() {
    const paths = await pickFiles(["png", "jpg", "jpeg", "webp"]);
    if (paths.length > 0) setFiles((prev) => [...prev, ...paths.map((p) => baseNameSafe(p))]);
  }

  async function start() {
    const out = await op.run(() =>
      runCommand(
        "cmd_images_to_pdf",
        { inputs: files, output: null, pageSize, margin },
        () => (files[0] ? files[0].replace(/\.[^.]+$/, "") + "-images.pdf" : "images.pdf"),
      ),
    );
    if (out) op.setSuccess("PDF saved to " + String(out) + " : one page per image.");
  }

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading title="Images to PDF" sub="Turn images into one PDF, one per page." />
      {files.length === 0 ? (
        <DropZone title="Drop images here" hint="PNG, JPG or WEBP : or click to browse" onPaths={(p) => setFiles((prev) => [...prev, ...p.map(baseNameSafe)])} onClick={browse} />
      ) : (
        <div className="flex flex-col gap-2">
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4">
            {files.map((name, i) => (
              <div key={name + i} className="card-hover group relative overflow-hidden rounded-xl border border-line bg-panel">
                <div className={"flex h-28 items-center justify-center " + TILE_TINTS[i % TILE_TINTS.length]}>
                  <FileImage size={34} className="text-white/90" weight="thin" />
                </div>
                <p className="truncate px-3 py-2 text-xs font-medium text-ink">{name}</p>
                <button
                  type="button"
                  aria-label={"Remove " + name}
                  onClick={() => setFiles(files.filter((_, j) => j !== i))}
                  className="absolute right-1.5 top-1.5 rounded-full bg-ink/70 p-1 text-white opacity-0 transition-opacity group-hover:opacity-100"
                >
                  <X size={12} />
                </button>
                <span className="absolute left-1.5 top-1.5 rounded-full bg-ink/70 px-1.5 py-0.5 text-[10px] font-bold text-white">{i + 1}</span>
              </div>
            ))}
          </div>
          <button type="button" onClick={browse} className="mt-1 inline-flex w-fit items-center gap-1.5 rounded-lg px-2 py-1 text-sm font-medium text-accent-deep hover:bg-accent/5">
            <Plus size={15} weight="bold" /> Add more images
          </button>
        </div>
      )}
      <div className="flex flex-wrap items-end gap-6">
        <div>
          <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Page size</span>
          <Segmented value={pageSize} onChange={setPageSize} options={[{ value: "a4", label: "A4" }, { value: "letter", label: "Letter" }, { value: "fit", label: "Fit image" }]} />
        </div>
        {pageSize !== "fit" && (
          <label className="block w-56">
            <span className="mb-1 flex justify-between text-sm text-ink">Margin <span className="text-ink-soft">{margin} pt</span></span>
            <input type="range" min={0} max={72} value={margin} onChange={(e) => setMargin(Number(e.target.value))} className="w-full" aria-label="Margin" />
          </label>
        )}
      </div>
      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />
      <div>
        <PrimaryButton onClick={start} disabled={files.length === 0 || op.busy}>
          <Images size={17} weight="bold" /> Make PDF from images
        </PrimaryButton>
        <p className="mt-2 text-sm text-ink-soft">Saved beside the first image as <em className="font-display not-italic">…-images.pdf</em></p>
      </div>
    </div>
  );
}

function baseNameSafe(p: string): string {
  const parts = p.split(/[\\/]/);
  return parts[parts.length - 1] || p;
}

// --- Edit text --------------------------------------------------------------

function EditTextScreen() {
  const op = useOperation();
  const [file, setFile] = useState<FileRef | null>(isTauri ? null : samplePdf);
  const [find, setFind] = useState("");
  const [replace, setReplace] = useState("");
  const [pagesSpec, setPagesSpec] = useState("");
  const [result, setResult] = useState<TextReplacementOutcome | null>(null);

  async function browse() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) setFile(toRefs(paths)[0]);
  }

  async function start() {
    if (!file) return;
    const out = await op.run(() =>
      runCommand<TextReplacementOutcome>(
        "cmd_replace_text",
        { input: file.path, output: null, search: find, replacement: replace, pages: pagesSpec.trim() ? pagesSpec : null },
        () => ({ replacements: 3, pagesAffected: 2, output: deriveName(file.path, "edited-text") }),
      ),
    );
    if (out) {
      setResult(out);
      op.setSuccess("Replaced " + out.replacements + " occurrence(s) on " + out.pagesAffected + " page(s). Saved to " + out.output);
    }
  }

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading
        title="Edit Text"
        sub="Find words and change them in place."
      />
      {file ? (
        <FileRow file={file} onRemove={() => setFile(null)} />
      ) : (
        <DropZone title="Drop a PDF here" hint="or click to browse" onPaths={(p) => setFile(toRefs(p)[0] ?? null)} onClick={browse} />
      )}
      <div className="grid max-w-xl gap-5">
        <label className="block">
          <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Find this text</span>
          <input value={find} onChange={(e) => setFind(e.target.value)} placeholder="e.g. Aldermore" className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-accent" />
        </label>
        <label className="block">
          <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Replace it with</span>
          <input value={replace} onChange={(e) => setReplace(e.target.value)} placeholder="e.g. Bramwell" className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-accent" />
        </label>
        <label className="block">
          <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Only on these pages (optional)</span>
          <input value={pagesSpec} onChange={(e) => setPagesSpec(e.target.value)} placeholder="Leave empty for every page" className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-accent" />
        </label>
      </div>
      <p className="max-w-xl text-sm leading-relaxed text-ink-soft">
        Longer replacements may shift following words. Check the result.
      </p>
      {result && (
        <div className="rise-in max-w-xl rounded-2xl border border-line bg-panel px-6 py-5 text-sm text-ink">
          Replaced <span className="font-semibold">{result.replacements} occurrence(s)</span> on{" "}
          <span className="font-semibold">{result.pagesAffected} page(s)</span>.
          <span className="mt-1 block break-all text-xs text-ink-soft">{result.output}</span>
        </div>
      )}
      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />
      <div>
        <PrimaryButton onClick={start} disabled={!file || find.trim() === "" || op.busy}>
          <TextAa size={17} weight="bold" /> Replace text and save
        </PrimaryButton>
      </div>
    </div>
  );
}

// --- Sign PDF ---------------------------------------------------------------

function SignScreen() {
  const op = useOperation();
  const [file, setFile] = useState<FileRef | null>(isTauri ? null : samplePdf);
  const [color, setColor] = useState<"black" | "blue">("black");
  const [position, setPosition] = useState<"bottom-right" | "bottom-left" | "top-right" | "center">("bottom-right");
  const [widthPt, setWidthPt] = useState(160);
  const [pagesSpec, setPagesSpec] = useState("");
  const [hasDrawing, setHasDrawing] = useState(false);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const drawing = useRef(false);
  const lastPos = useRef<{ x: number; y: number } | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (canvas && ctx) {
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
    }
  }, []);

  async function browse() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) setFile(toRefs(paths)[0]);
  }

  function pointFromEvent(e: ReactPointerEvent<HTMLCanvasElement>) {
    const canvas = canvasRef.current;
    if (!canvas) return { x: 0, y: 0 };
    const rect = canvas.getBoundingClientRect();
    return {
      x: (e.clientX - rect.left) * (canvas.width / rect.width),
      y: (e.clientY - rect.top) * (canvas.height / rect.height),
    };
  }

  function strokeTo(p: { x: number; y: number }) {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || !lastPos.current) return;
    ctx.strokeStyle = color === "black" ? "#141414" : "#1d4ed8";
    ctx.lineWidth = 3;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.beginPath();
    ctx.moveTo(lastPos.current.x, lastPos.current.y);
    ctx.lineTo(p.x, p.y);
    ctx.stroke();
    lastPos.current = p;
  }

  function onDown(e: ReactPointerEvent<HTMLCanvasElement>) {
    const canvas = canvasRef.current;
    if (!canvas) return;
    try {
      canvas.setPointerCapture(e.pointerId);
    } catch {
      // Synthetic or already-released pointers: drawing still works.
    }
    drawing.current = true;
    const p = pointFromEvent(e);
    lastPos.current = p;
    strokeTo({ x: p.x + 0.1, y: p.y + 0.1 });
    setHasDrawing(true);
  }

  function onMove(e: ReactPointerEvent<HTMLCanvasElement>) {
    if (!drawing.current) return;
    strokeTo(pointFromEvent(e));
  }

  function onUp() {
    if (!drawing.current) return;
    drawing.current = false;
    lastPos.current = null;
    const canvas = canvasRef.current;
    if (canvas) setPreviewUrl(canvas.toDataURL("image/png"));
  }

  function clearPad() {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (canvas && ctx) {
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
    }
    setHasDrawing(false);
    setPreviewUrl(null);
  }

  async function start() {
    if (!file || !canvasRef.current) return;
    // Export with transparency: the pad is white, so convert near-white
    // pixels to transparent and keep the ink as the alpha channel.
    const pad = canvasRef.current;
    const exportCanvas = document.createElement("canvas");
    exportCanvas.width = pad.width;
    exportCanvas.height = pad.height;
    const exportCtx = exportCanvas.getContext("2d");
    if (!exportCtx) return;
    exportCtx.drawImage(pad, 0, 0);
    const pixels = exportCtx.getImageData(0, 0, exportCanvas.width, exportCanvas.height);
    for (let i = 0; i < pixels.data.length; i += 4) {
      const r = pixels.data[i];
      const g = pixels.data[i + 1];
      const b = pixels.data[i + 2];
      pixels.data[i + 3] = 255 - Math.min(r, g, b);
    }
    exportCtx.putImageData(pixels, 0, 0);
    const base64 = exportCanvas.toDataURL("image/png").split(",")[1] ?? "";
    const out = await op.run(() =>
      runCommand(
        "cmd_sign_pdf",
        { input: file.path, output: null, pngBase64: base64, position, widthPt, pages: pagesSpec.trim() ? pagesSpec : null },
        () => deriveName(file.path, "signed"),
      ),
    );
    if (out) op.setSuccess("Signed copy saved to " + String(out));
  }

  const widthPct = Math.round((widthPt / 612) * 100) + "%";

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading
        title="Sign PDF"
        sub="Draw your signature, place it, save the signed copy."
      />
      {file ? (
        <FileRow file={file} onRemove={() => setFile(null)} />
      ) : (
        <DropZone title="Drop a PDF here" hint="or click to browse" onPaths={(p) => setFile(toRefs(p)[0] ?? null)} onClick={browse} />
      )}
      <div className="grid items-start gap-8 md:grid-cols-[minmax(0,1fr)_280px]">
        <div className="flex min-w-0 flex-col gap-6">
          <div>
            <div className="mb-2 flex flex-wrap items-center gap-3">
              <span className="text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Signature pad</span>
              <span className="flex-1" />
              <Segmented value={color} onChange={setColor} options={[{ value: "black", label: "Black ink" }, { value: "blue", label: "Blue ink" }]} />
              <button type="button" onClick={clearPad} className="pressable-sm inline-flex items-center gap-1.5 rounded-lg border border-line px-3 py-1.5 text-sm font-medium text-ink hover:border-accent/60">
                <Trash size={14} /> Clear pad
              </button>
            </div>
            <div className="rounded-2xl border border-line bg-white p-2 shadow-[0_1px_3px_rgba(0,0,0,0.07)]">
              <canvas
                ref={canvasRef}
                width={720}
                height={250}
                onPointerDown={onDown}
                onPointerMove={onMove}
                onPointerUp={onUp}
                onPointerLeave={onUp}
                className="block h-[210px] w-full cursor-crosshair touch-none rounded-xl bg-white"
                aria-label="Signature drawing pad"
              />
            </div>
            <p className="mt-1.5 text-xs text-ink-soft">Draw with a mouse, pen or touch.</p>
          </div>
          <div>
            <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Place it</span>
            <Segmented value={position} onChange={setPosition} options={[{ value: "bottom-right", label: "Bottom right" }, { value: "bottom-left", label: "Bottom left" }, { value: "top-right", label: "Top right" }, { value: "center", label: "Center" }]} />
          </div>
          <label className="block max-w-md">
            <span className="mb-1 flex justify-between text-sm text-ink">Signature width <span className="text-ink-soft">{widthPt} pt</span></span>
            <input type="range" min={80} max={260} value={widthPt} onChange={(e) => setWidthPt(Number(e.target.value))} className="w-full" aria-label="Signature width" />
          </label>
          <label className="block max-w-md">
            <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Only on these pages (optional)</span>
            <input value={pagesSpec} onChange={(e) => setPagesSpec(e.target.value)} placeholder="Leave empty for every page" className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-accent" />
          </label>
          <ProgressCard op={op} />
          <ErrorBanner message={op.error} />
          <SuccessBanner message={op.success} />
          <div className="flex flex-wrap items-center gap-3">
            <PrimaryButton onClick={start} disabled={!file || !hasDrawing || op.busy}>
              <Signature size={17} weight="bold" /> Sign this PDF
            </PrimaryButton>
            {!hasDrawing && <span className="text-sm text-ink-soft">Draw a signature on the pad first</span>}
          </div>
        </div>
        <div>
          <p className="mb-2 text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Live preview</p>
          <div className="relative overflow-hidden rounded-lg border border-line bg-white shadow-[0_10px_30px_rgba(0,0,0,0.10)]" style={{ aspectRatio: "3 / 4" }}>
            <div className="flex flex-col gap-2.5 p-5">
              <p className="font-doc text-[13px] font-bold text-ink/85">Aldermore Quarterly Review</p>
              {["h-2 w-11/12", "h-2 w-full", "h-2 w-10/12", "h-2 w-full", "h-2 w-7/12", "h-2 w-full", "h-2 w-9/12", "h-2 w-full"].map((cls, i) => (
                <div key={i} className={"rounded bg-ink/10 " + cls} />
              ))}
            </div>
            {previewUrl && (
              <img
                src={previewUrl}
                alt="Your signature"
                className="pointer-events-none absolute"
                style={position === "bottom-right" ? { right: "6%", bottom: "6%", width: widthPct } : position === "bottom-left" ? { left: "6%", bottom: "6%", width: widthPct } : position === "top-right" ? { right: "6%", top: "6%", width: widthPct } : { left: "50%", top: "50%", transform: "translate(-50%, -50%)", width: widthPct }}
              />
            )}
          </div>
          <p className="mt-2 text-xs leading-relaxed text-ink-soft">Shown at the saved size and position.</p>
        </div>
      </div>
    </div>
  );
}

// --- Fill form --------------------------------------------------------------

function FillFormScreen() {
  const op = useOperation();
  const [file, setFile] = useState<FileRef | null>(isTauri ? null : samplePdf);
  const [fields, setFields] = useState<FormFieldInfo[]>(isTauri ? [] : sampleFormFields);

  async function loadPaths(paths: string[]) {
    const first = toRefs(paths)[0];
    if (!first) return;
    setFile(first);
    const found = await runCommand<FormFieldInfo[]>("cmd_list_form_fields", { path: first.path }, () => sampleFormFields);
    setFields(found);
  }

  async function browse() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) void loadPaths(paths);
  }

  function updateField(i: number, value: string) {
    setFields((prev) => prev.map((f, j) => (j === i ? { ...f, value } : f)));
  }

  async function start() {
    if (!file) return;
    const values = fields.filter((f) => f.value.trim() !== "").map((f) => ({ name: f.name, value: f.value }));
    const out = await op.run(() =>
      runCommand("cmd_fill_form", { input: file.path, output: null, values }, () => deriveName(file.path, "filled")),
    );
    if (out) op.setSuccess("Filled copy saved to " + String(out));
  }

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading
        title="Fill Form"
        sub="Fill the form fields in this PDF."
      />
      {file ? (
        <FileRow file={file} onRemove={() => { setFile(null); setFields([]); }} />
      ) : (
        <DropZone title="Drop a form PDF here" hint="or click to browse" onPaths={loadPaths} onClick={browse} />
      )}
      {file && fields.length === 0 && (
        <div className="rounded-xl border border-line bg-panel px-4 py-3.5 text-sm text-ink-soft">
          No fillable form fields were found in this PDF. It may be a scanned form: those are pictures of fields, not real fields.
        </div>
      )}
      {fields.length > 0 && (
        <div className="grid max-w-xl gap-5">
          {fields.map((f, i) => (
            <label key={f.name} className="block">
              <span className="mb-1.5 block font-mono text-[13px] font-medium text-ink">{f.name}</span>
              {f.fieldType === "checkbox" ? (
                <select
                  value={f.value || "Off"}
                  onChange={(e) => updateField(i, e.target.value)}
                  className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none focus:border-accent"
                >
                  <option value="Off">Not ticked</option>
                  <option value="Yes">Ticked</option>
                </select>
              ) : (
                <input
                  value={f.value}
                  onChange={(e) => updateField(i, e.target.value)}
                  placeholder={"Type the answer for " + f.name}
                  className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-accent"
                />
              )}
            </label>
          ))}
        </div>
      )}
      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />
      <div>
        <PrimaryButton onClick={start} disabled={!file || fields.length === 0 || op.busy}>
          <NotePencil size={17} weight="bold" /> Save filled copy
        </PrimaryButton>
      </div>
    </div>
  );
}

// --- True redact ------------------------------------------------------------

function RedactScreen() {
  const op = useOperation();
  const [file, setFile] = useState<FileRef | null>(isTauri ? null : samplePdf);
  const [search, setSearch] = useState("");
  const [pagesSpec, setPagesSpec] = useState("");
  const [understood, setUnderstood] = useState(false);
  const [result, setResult] = useState<RedactionOutcome | null>(null);

  async function browse() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) setFile(toRefs(paths)[0]);
  }

  async function start() {
    if (!file) return;
    const out = await op.run(() =>
      runCommand<RedactionOutcome>(
        "cmd_redact_text",
        { input: file.path, output: null, searchText: search, pages: pagesSpec.trim() ? pagesSpec : null },
        () => ({ replacements: 2, pagesAffected: 1, output: deriveName(file.path, "redacted") }),
      ),
    );
    if (out) {
      setResult(out);
      op.setSuccess("Removed " + out.replacements + " occurrence(s) from " + out.pagesAffected + " page(s). Saved to " + out.output);
    }
  }

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading
        title="True Redact"
        sub="Delete matching text for good from a copy."
      />
      {file ? (
        <FileRow file={file} onRemove={() => setFile(null)} />
      ) : (
        <DropZone title="Drop a PDF here" hint="or click to browse" onPaths={(p) => setFile(toRefs(p)[0] ?? null)} onClick={browse} />
      )}
      <div className="grid max-w-xl gap-5">
        <label className="block">
          <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Text to remove forever</span>
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="e.g. jane@example.com or 07700 900461"
            className="w-full rounded-xl border border-line bg-panel px-4 py-3 font-mono text-sm text-ink outline-none placeholder:text-ink/40 focus:border-red-400"
          />
        </label>
        <label className="block">
          <span className="mb-1.5 block text-xs font-semibold uppercase tracking-[0.14em] text-ink-soft">Only on these pages (optional)</span>
          <input
            value={pagesSpec}
            onChange={(e) => setPagesSpec(e.target.value)}
            placeholder="Leave empty for every page"
            className="w-full rounded-xl border border-line bg-panel px-4 py-3 text-sm text-ink outline-none placeholder:text-ink/40 focus:border-red-400"
          />
        </label>
      </div>
      <div className="flex max-w-xl items-start gap-3 rounded-2xl border border-red-200 bg-red-50 px-4 py-3.5">
        <WarningCircle size={20} weight="fill" className="mt-0.5 shrink-0 text-red-700" />
        <div className="text-sm leading-relaxed text-red-950">
          <p className="font-semibold">This cannot be undone.</p>
          <p className="mt-0.5 text-red-900/80">Matching text is deleted from the copy and scrubbed from the file.</p>
        </div>
      </div>
      <label className="flex cursor-pointer items-center gap-2.5 text-sm text-ink">
        <input type="checkbox" checked={understood} onChange={(e) => setUnderstood(e.target.checked)} className="h-4 w-4 accent-red-700" />
        I understand this permanently removes the text from the copy
      </label>
      {result && (
        <div className="rise-in max-w-xl rounded-2xl border border-line bg-panel px-6 py-5 text-sm text-ink">
          Removed <span className="font-semibold">{result.replacements} occurrence(s)</span> from{" "}
          <span className="font-semibold">{result.pagesAffected} page(s)</span>.
          <span className="mt-1 block break-all text-xs text-ink-soft">{result.output}</span>
        </div>
      )}
      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />
      <div>
        <button
          type="button"
          onClick={start}
          disabled={!file || search.trim() === "" || !understood || op.busy}
          className="pressable inline-flex items-center gap-2 rounded-xl bg-red-700 px-5 py-3 text-sm font-semibold text-white shadow-[0_2px_10px_rgba(185,28,28,0.28)] transition-colors hover:bg-red-800 disabled:cursor-not-allowed disabled:opacity-40 disabled:shadow-none"
        >
          <EyeSlash size={17} weight="bold" /> Remove this text permanently
        </button>
      </div>
    </div>
  );
}

// --- Crop & details ---------------------------------------------------------

const EMPTY_METADATA: DocumentMetadata = {
  title: null,
  author: null,
  subject: null,
  keywords: null,
  creator: null,
  producer: null,
};

function DetailsScreen() {
  const op = useOperation();
  const [file, setFile] = useState<FileRef | null>(isTauri ? null : samplePdf);
  const [meta, setMeta] = useState<DocumentMetadata>(isTauri ? EMPTY_METADATA : sampleMetadata);
  const [pagesSpec, setPagesSpec] = useState("");
  const [crop, setCrop] = useState({ left: 0, bottom: 0, right: 0, top: 0 });

  const META_FIELDS: { key: keyof DocumentMetadata; label: string; placeholder: string }[] = [
    { key: "title", label: "Title", placeholder: "e.g. Aldermore Quarterly Review" },
    { key: "author", label: "Author", placeholder: "Who wrote it" },
    { key: "subject", label: "Subject", placeholder: "What it is about" },
    { key: "keywords", label: "Keywords", placeholder: "separated by commas" },
    { key: "creator", label: "Creator", placeholder: "App that created the file" },
    { key: "producer", label: "Producer", placeholder: "Tool that made the PDF" },
  ];

  function setField(key: keyof DocumentMetadata, value: string) {
    setMeta((prev) => ({ ...prev, [key]: value === "" ? null : value } as DocumentMetadata));
  }

  async function loadPaths(paths: string[]) {
    const first = toRefs(paths)[0];
    if (!first) return;
    setFile(first);
    const m = await runCommand<DocumentMetadata>("cmd_get_metadata", { path: first.path }, () => sampleMetadata);
    setMeta(m);
  }

  async function browse() {
    const paths = await pickFiles(["pdf"], false);
    if (paths[0]) void loadPaths(paths);
  }

  async function saveDetails() {
    if (!file) return;
    const out = await op.run(() =>
      runCommand("cmd_set_metadata", { input: file.path, output: null, ...meta }, () => deriveName(file.path, "edited")),
    );
    if (out) op.setSuccess("Document details saved to " + String(out));
  }

  async function saveCrop() {
    if (!file) return;
    const out = await op.run(() =>
      runCommand(
        "cmd_crop",
        { input: file.path, output: null, pages: pagesSpec.trim() ? pagesSpec : null, left: crop.left, bottom: crop.bottom, right: crop.right, top: crop.top },
        () => deriveName(file.path, "cropped"),
      ),
    );
    if (out) op.setSuccess("Cropped copy saved to " + String(out));
  }

  return (
    <div className="flex flex-col gap-8">
      <ScreenHeading
        title="Crop & Details"
        sub="Trim page edges and set the document details."
      />
      {file ? (
        <FileRow file={file} onRemove={() => { setFile(null); setMeta(EMPTY_METADATA); }} />
      ) : (
        <DropZone title="Drop a PDF here" hint="or click to browse" onPaths={loadPaths} onClick={browse} />
      )}
      <div className="grid items-start gap-5 lg:grid-cols-2">
        <section className="card-hover rounded-2xl border border-line bg-panel p-6">
          <h2 className="font-display text-lg font-semibold text-ink">Document details</h2>
          <p className="mt-1 text-sm text-ink-soft">Shown by readers and file explorers. Clearing a field removes it.</p>
          <div className="mt-4 grid gap-3.5">
            {META_FIELDS.map((f) => (
              <label key={f.key} className="block">
                <span className="mb-1 block text-xs font-semibold uppercase tracking-[0.12em] text-ink-soft">{f.label}</span>
                <input
                  value={meta[f.key] ?? ""}
                  onChange={(e) => setField(f.key, e.target.value)}
                  placeholder={f.placeholder}
                  className="w-full rounded-xl border border-line bg-paper px-3.5 py-2.5 text-sm text-ink outline-none placeholder:text-ink/35 focus:border-accent"
                />
              </label>
            ))}
          </div>
          <div className="mt-5">
            <PrimaryButton onClick={saveDetails} disabled={!file || op.busy}>Save details</PrimaryButton>
          </div>
        </section>
        <section className="card-hover rounded-2xl border border-line bg-panel p-6">
          <h2 className="font-display text-lg font-semibold text-ink">Trim page edges</h2>
          <p className="mt-1 text-sm text-ink-soft">36 points is about 12 millimetres. Content outside the trim is hidden, not deleted.</p>
          <label className="mt-4 block">
            <span className="mb-1 block text-xs font-semibold uppercase tracking-[0.12em] text-ink-soft">Only on these pages (optional)</span>
            <input value={pagesSpec} onChange={(e) => setPagesSpec(e.target.value)} placeholder="Leave empty for every page" className="w-full rounded-xl border border-line bg-paper px-3.5 py-2.5 text-sm text-ink outline-none placeholder:text-ink/35 focus:border-accent" />
          </label>
          <div className="mt-3.5 grid grid-cols-2 gap-3">
            {(["left", "right", "top", "bottom"] as const).map((side) => (
              <label key={side} className="block">
                <span className="mb-1 block text-xs font-semibold uppercase tracking-[0.12em] text-ink-soft">{side} edge</span>
                <input
                  type="number"
                  min={0}
                  value={crop[side]}
                  onChange={(e) => setCrop({ ...crop, [side]: Math.max(0, Number(e.target.value) || 0) })}
                  className="w-full rounded-xl border border-line bg-paper px-3.5 py-2.5 text-sm text-ink outline-none focus:border-accent"
                />
              </label>
            ))}
          </div>
          <div className="mt-5">
            <PrimaryButton onClick={saveCrop} disabled={!file || op.busy}>Save cropped copy</PrimaryButton>
          </div>
        </section>
      </div>
      <ProgressCard op={op} />
      <ErrorBanner message={op.error} />
      <SuccessBanner message={op.success} />
    </div>
  );
}

// --- App shell --------------------------------------------------------------

type ToolId =
  | "compress"
  | "merge"
  | "split"
  | "organize"
  | "watermark"
  | "fillform"
  | "redact"
  | "details"
  | "edittext"
  | "sign"
  | "images";

const TOOLS: { id: ToolId; label: string; icon: typeof FilePdf; blurb: string; tour: string }[] = [
  { id: "compress", label: "Shrink File Size", icon: ArrowsDownUp, blurb: "Compress PDF", tour: "Shrink a PDF and see the saving before you keep it." },
  { id: "merge", label: "Combine PDFs", icon: GitMerge, blurb: "Merge files", tour: "Combine several PDFs into one ordered document." },
  { id: "split", label: "Split Pages", icon: Scissors, blurb: "Ranges or burst", tour: "Keep selected pages, or save one file per page." },
  { id: "organize", label: "Organize Pages", icon: SquaresFour, blurb: "Reorder & turn", tour: "Drag pages to reorder, turn or remove them, and insert pages from another PDF." },
  { id: "watermark", label: "Add Watermark", icon: Stamp, blurb: "Stamp DRAFT etc.", tour: "Stamp words or page numbers on your pages." },
  { id: "edittext", label: "Edit Text", icon: TextAa, blurb: "Find and replace words", tour: "Find words in the PDF and change them in place." },
  { id: "sign", label: "Sign PDF", icon: Signature, blurb: "Draw and place signature", tour: "Draw on the white pad and place your signature on the page." },
  { id: "fillform", label: "Fill Form", icon: NotePencil, blurb: "Type into fields", tour: "Type into real form fields and save a completed copy." },
  { id: "redact", label: "True Redact", icon: EyeSlash, blurb: "Remove text forever", tour: "Delete matching text forever from a copy." },
  { id: "details", label: "Crop & Details", icon: Crop, blurb: "Trim and metadata", tour: "Trim page edges and set title, author and other details." },
  { id: "images", label: "Images to PDF", icon: Images, blurb: "PNG · JPG · WEBP", tour: "Turn PNG, JPG or WEBP images into a multi-page PDF." },
];

function WelcomeScreen({
  onDone,
  onPick,
  onTour,
}: {
  onDone: (dontShow: boolean) => void;
  onPick: (tool: ToolId, dontShow: boolean) => void;
  onTour: () => void;
}) {
  const [dontShow, setDontShow] = useState(true);
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") onDone(dontShow);
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [dontShow, onDone]);
  return (
    <div
      className="fixed inset-0 z-50 overflow-y-auto bg-ink/35 backdrop-blur-[6px]"
      onClick={() => onDone(dontShow)}
      role="presentation"
    >
      <div className="flex min-h-full items-center justify-center p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Welcome to DrDoc"
        aria-labelledby="welcome-title"
        onClick={(e) => e.stopPropagation()}
        className="welcome-in my-auto w-[min(620px,calc(100vw-32px))] rounded-[24px] bg-white p-5 shadow-[0_24px_70px_rgba(0,0,0,0.28)] sm:p-6"
      >
        <img src={logoUrl} alt="DrDoc logo" className="mx-auto h-11 w-11" />
        <h2 id="welcome-title" className="mt-2 text-center font-display text-[28px] font-bold leading-tight tracking-tight text-ink">
          Welcome to DrDoc
        </h2>
        <p className="mx-auto mt-2 max-w-[46ch] text-center text-[15px] leading-relaxed text-ink-soft">
          Your private offline PDF studio.
        </p>
        <div className="mt-4 grid grid-cols-3 gap-2">
          {TOOLS.map((t) => {
            const Icon = t.icon;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => onPick(t.id, dontShow)}
                className="card-hover pressable-sm flex flex-col items-center gap-1.5 rounded-2xl border border-line bg-panel px-3 py-2.5 text-center"
              >
                <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-accent/10 text-accent">
                  <Icon size={16} weight="fill" />
                </span>
                <span className="min-w-0">
                  <span className="block text-[13px] font-semibold leading-tight text-ink">{t.label}</span>
                  <span className="block text-[11px] leading-snug text-ink-soft">{t.blurb}</span>
                </span>
              </button>
            );
          })}
        </div>
        <div className="mt-5 flex flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-x-5 gap-y-2">
            <label className="flex cursor-pointer items-center gap-2 text-sm text-ink-soft">
              <input
                type="checkbox"
                checked={dontShow}
                onChange={(e) => setDontShow(e.target.checked)}
                className="h-4 w-4 accent-[#e85a17]"
              />
              Don't show this on startup
            </label>
            <span className="flex items-center gap-1.5 text-sm text-ink-soft">
              <Lock size={15} weight="fill" className="text-green-600" />
              Everything stays on this PC
            </span>
          </div>
          <div className="flex items-center justify-end gap-2.5">
            <button type="button" onClick={onTour} className="pressable-sm rounded-xl border border-line bg-white px-4 py-2.5 text-sm font-semibold text-ink hover:border-accent/60">
              Take a tour
            </button>
            <PrimaryButton onClick={() => onDone(dontShow)}>Get started</PrimaryButton>
          </div>
        </div>
      </div>
      </div>
    </div>
  );
}

export default function App() {
  const [tool, setTool] = useState<ToolId>("compress");
  const [collapsed, setCollapsed] = useState<boolean>(() => {
    try {
      return localStorage.getItem("drdoc-sidebar-collapsed") === "1";
    } catch {
      return false;
    }
  });
  const [welcomeOpen, setWelcomeOpen] = useState<boolean>(() => {
    try {
      return localStorage.getItem("drdoc-welcomed") !== "1";
    } catch {
      return true;
    }
  });

  const [tourIndex, setTourIndex] = useState<number | null>(null);

  function startTour() {
    setWelcomeOpen(false);
    if (collapsed) toggleSidebar();
    setTourIndex(0);
    setTool(TOOLS[0].id);
  }

  function endTour() {
    setTourIndex(null);
  }

  function tourStep(delta: number) {
    if (tourIndex === null) return;
    const next = tourIndex + delta;
    if (next < 0) return;
    if (next >= TOOLS.length) {
      endTour();
      return;
    }
    setTourIndex(next);
    setTool(TOOLS[next].id);
  }

  function toggleSidebar() {
    const next = !collapsed;
    setCollapsed(next);
    try {
      localStorage.setItem("drdoc-sidebar-collapsed", next ? "1" : "0");
    } catch {
      // storage unavailable: collapse for this session only
    }
  }

  function closeWelcome(dontShow: boolean) {
    setWelcomeOpen(false);
    if (dontShow) {
      try {
        localStorage.setItem("drdoc-welcomed", "1");
      } catch {
        // ignore
      }
    }
  }

  return (
    <div className="flex h-full min-h-[100dvh] bg-paper text-ink">
      <a href="#main-content" className="sr-only focus:not-sr-only focus:absolute focus:left-4 focus:top-4 focus:z-[60] focus:rounded-lg focus:bg-ink focus:px-4 focus:py-2 focus:text-white">
        Skip to tools
      </a>
      <aside
        style={{ width: collapsed ? 88 : 238 }}
        className="relative z-20 flex shrink-0 flex-col border-r border-line bg-sidebar text-ink transition-[width] duration-300 ease-[cubic-bezier(0.23,1,0.32,1)]"
      >
        <div className={"flex items-center gap-3 pb-4 pt-5 " + (collapsed ? "flex-col items-center px-0" : "px-5")}>
          {collapsed ? (
            <button type="button" onClick={toggleSidebar} title="Expand sidebar" aria-label="Expand sidebar" className="pressable-sm shrink-0 rounded-[12px]">
              <img src={logoUrl} alt="DrDoc logo" className="h-11 w-11" />
            </button>
          ) : (
            <>
              <img src={logoUrl} alt="DrDoc logo" className="h-10 w-10 shrink-0" />
              <span className="min-w-0 flex-1 whitespace-nowrap">
                <span className="block font-display text-[24px] font-bold leading-none">DrDoc</span>
                <span className="mt-0.5 block text-[11px] leading-tight text-ink-soft">private offline PDF studio</span>
              </span>
              <button type="button" onClick={toggleSidebar} title="Collapse sidebar" aria-label="Collapse sidebar" className="pressable-sm shrink-0 rounded-lg p-2 text-ink-soft hover:bg-[#ececf0] hover:text-ink">
                <SidebarSimple size={18} />
              </button>
            </>
          )}
        </div>
        <nav className={"flex flex-col gap-1 overflow-y-auto " + (collapsed ? "items-center px-0" : "px-3")} aria-label="Tools">
          {TOOLS.map((t, i) => {
            const Icon = t.icon;
            const active = tool === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setTool(t.id)}
                aria-current={active ? "page" : undefined}
                aria-label={t.label}
                title={collapsed ? t.label : undefined}
                className={
                  "group pressable-sm relative flex h-10 items-center gap-3 rounded-xl px-3 text-left " + (collapsed ? "h-12 w-12 justify-center rounded-2xl px-0 " : "") +
                  (tourIndex === i ? "bg-[#ececf0] text-ink ring-2 ring-inset ring-accent " : "") + (active ? "bg-[#ececf0] text-ink" : "text-ink-soft hover:bg-[#f5f5f7] hover:text-ink")
                }
              >
                {active && <span className="absolute left-0 top-1/2 h-5 w-[3px] -translate-y-1/2 rounded-r bg-accent" />}
                <Icon size={collapsed ? 24 : 19} weight={collapsed || active ? "fill" : "regular"} className={active ? "text-accent" : ""} />
                {!collapsed && (
                  <span className="overflow-hidden whitespace-nowrap">
                    <span className="block text-[14px] font-semibold leading-tight">{t.label}</span>
                  </span>
                )}
              </button>
            );
          })}
        </nav>
        <div className={"mt-auto pb-4 " + (collapsed ? "px-0" : "px-4")}>
          <button
            type="button"
            onClick={() => setWelcomeOpen(true)}
            title="Welcome screen"
            aria-label="Open welcome screen"
            className={"pressable-sm mb-2.5 flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-sm font-medium text-ink-soft hover:bg-[#ececf0] hover:text-ink " + (collapsed ? "mx-auto h-12 w-12 justify-center rounded-2xl px-0" : "")}
          >
            <House size={collapsed ? 21 : 18} />
            <span className={"overflow-hidden whitespace-nowrap transition-[max-width,opacity] duration-200 " + (collapsed ? "hidden" : "max-w-[150px] opacity-100")}>Welcome</span>
          </button>
          {!collapsed && (
            <p className="mt-3 whitespace-nowrap px-1 text-[11px] text-ink-soft/70">DrDoc 0.1.0 · Your originals stay untouched</p>
          )}
        </div>
      </aside>
      <main id="main-content" tabIndex={-1} className="min-w-0 flex-1 overflow-y-auto outline-none">
        <div className="mx-auto max-w-[1070px] px-10 py-10">
          <div className="mb-6 flex items-center justify-between gap-3">
            <p className="text-[11px] font-semibold uppercase tracking-[0.18em] text-ink-soft">
              {TOOLS.find((t) => t.id === tool)?.label}
            </p>
            {!isTauri && (
              <span className="rounded-full border border-amber-300 bg-amber-100 px-3 py-1 text-[11px] font-semibold text-amber-900">
                Browser preview : the desktop app works on your real files
              </span>
            )}
          </div>
          <div key={tool} className="rise-in">
            {tool === "compress" && <CompressScreen />}
            {tool === "merge" && <MergeScreen />}
            {tool === "split" && <SplitScreen />}
            {tool === "organize" && <OrganizeScreen />}
            {tool === "watermark" && <WatermarkScreen />}
            {tool === "edittext" && <EditTextScreen />}
            {tool === "sign" && <SignScreen />}
            {tool === "fillform" && <FillFormScreen />}
            {tool === "redact" && <RedactScreen />}
            {tool === "details" && <DetailsScreen />}
            {tool === "images" && <ImagesScreen />}
          </div>
        </div>
      </main>
      {welcomeOpen && (
        <WelcomeScreen
          onTour={startTour}
          onDone={closeWelcome}
          onPick={(t, dontShow) => {
            setTool(t);
            closeWelcome(dontShow);
          }}
        />
      )}
      {tourIndex !== null && (
        <div role="dialog" aria-label="Guided tour" className="welcome-in fixed bottom-6 left-1/2 z-50 w-[min(420px,calc(100vw-32px))] -translate-x-1/2 rounded-2xl border border-line bg-white p-5 shadow-[0_18px_50px_rgba(0,0,0,0.22)]">
          <div className="flex items-start justify-between gap-3">
            <div>
              <p className="text-[11px] font-semibold uppercase tracking-[0.16em] text-ink-soft">Tour {tourIndex + 1} of {TOOLS.length}</p>
              <h3 className="mt-1 font-display text-xl font-semibold text-ink">{TOOLS[tourIndex].label}</h3>
            </div>
            <button type="button" onClick={endTour} aria-label="Close tour" className="pressable-sm rounded-lg p-1.5 text-ink-soft hover:bg-[#f5f5f7] hover:text-ink">
              <X size={16} />
            </button>
          </div>
          <p className="mt-2 text-sm leading-relaxed text-ink-soft">{TOOLS[tourIndex].tour}</p>
          <div className="mt-4 flex items-center gap-2">
            <button type="button" onClick={() => tourStep(-1)} disabled={tourIndex === 0} className="pressable-sm rounded-xl border border-line px-4 py-2 text-sm font-medium text-ink disabled:opacity-40">
              Back
            </button>
            <span className="flex-1" />
            <button type="button" onClick={() => tourStep(1)} className="pressable rounded-xl bg-accent px-4 py-2 text-sm font-semibold text-white hover:bg-accent-deep">
              {tourIndex === TOOLS.length - 1 ? "Done" : "Next"}
            </button>
          </div>
          <div className="mt-3 flex gap-1" aria-hidden="true">
            {TOOLS.map((entry, di) => (
              <span key={entry.id} className={"h-1.5 rounded-full transition-all duration-200 " + (di === tourIndex ? "w-5 bg-accent" : di < tourIndex ? "w-1.5 bg-accent/50" : "w-1.5 bg-line")} />
            ))}
          </div>
        </div>
      )}
    </div>
  );
}