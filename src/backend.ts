// [Diubah oleh Gemini - 2026-11-29] Dipindahkan dari src/v6/backend.ts untuk menyatukan satu sumber kebenaran di src/.
// [Diubah oleh Gemini - 2026-12-01] Buang ./mock total pada build produksi Tauri (__GI_TAURI_BUILD__) tanpa top-level await agar QA browser tetap sinkron.
import { COMMANDS, EVENTS, type AppEntry, type BeatVisual, type DeviceConnection, type SystemHud, type AudioDevice, type Brightness, type MasterAudio, type ClipboardContent, type NotesDoc, type IslandShape, type IslandVisibility, type MediaAction, type MediaBeat, type MediaState, type NetworkStats, type NotificationItem, type NotifyAccess, type ShelfItem, type Settings, type Snapshot } from "./contract";
import type { FileOperation, FileOptions, FileResult } from "./file-tools";
import { t } from "./i18n";
import { MockBackend, mockKeys, scenarios } from "./mock";
import type { ClipboardAction, ClipboardItem } from "./clipboard-history";
import type { LyricLine } from "./lyrics";
import type { MixerSession } from "./contract";


export type Feed = Snapshot & { clipboardChange: null; beat: MediaBeat; visibility: IslandVisibility; openSettings: null; hud: SystemHud; deviceConnection: DeviceConnection; network: NetworkStats; notify: NotificationItem; shelf: ShelfItem[]; audioMaster: MasterAudio; audioDevices: AudioDevice[] };
export type Receive = <K extends keyof Feed>(key: K, value: Feed[K]) => void;
export type Unsubscribe = () => void;

/** Nama event dari src-tauri/src/drop_target.rs (FILE_DROP_EVENT). */
export const FILE_DROP_EVENT = "gi-file-drop";

export type FileDrop =
  | { type: "enter" | "drop"; position: { x: number; y: number }; paths: string[] }
  | { type: "over"; position: { x: number; y: number } }
  | { type: "leave" };

export interface Backend {
  lyricsGet(track: Pick<MediaState, "title" | "artist" | "album" | "durationMs">): Promise<LyricLine[]>;
  clipboardHistoryList(): Promise<ClipboardItem[]>;
  clipboardHistoryAction(action: ClipboardAction, id?: string): Promise<void>;
  mixerList(): Promise<MixerSession[]>;
  mixerSet(id: string, change: Partial<Pick<MixerSession, "volume" | "muted">>): Promise<void>;
  positionDrag(active: boolean): Promise<void>;

  connect(receive: Receive): Promise<Unsubscribe>;
  mediaControl(action: MediaAction): Promise<void>;
  mediaSeek(positionMs: number): Promise<void>;
  setAppVolume(pid: number, volume: number, muted: boolean): Promise<void>;
  appsList(refresh?: boolean): Promise<AppEntry[]>;
  appLaunch(id: string): Promise<void>;
  audioMasterGet(): Promise<MasterAudio>;
  audioMasterSet(change: Partial<Pick<MasterAudio, "volume" | "muted">>): Promise<MasterAudio>;
  audioDevices(): Promise<AudioDevice[]>;
  audioSetDefault(id: string): Promise<AudioDevice[]>;
  brightnessGet(): Promise<Brightness>;
  brightnessSet(value: number): Promise<Brightness>;
  setSettings(settings: Settings): Promise<Settings>;
  islandShape(shape: IslandShape): void;
  filePick(folder: boolean, filters: string[]): Promise<string[]>;
  fileRun(id: string, op: FileOperation, paths: string[], options: FileOptions, progress: (value: number) => void): Promise<FileResult>;
  fileCancel(id: string): Promise<void>;
  fileOpen(path: string, reveal: boolean): Promise<void>;
  fileDiscard(paths: string[]): Promise<number>;
  onFileDrop(receive: (event: FileDrop) => void): Promise<Unsubscribe>;
  notifyAccess(): Promise<NotifyAccess>;
  notesLoad(): Promise<NotesDoc>;
  notesSave(doc: NotesDoc): Promise<number>;
  notesImagePut(pngBase64: string): Promise<string>;
  notesImageGet(id: string): Promise<string>;
  notesImageDelete(ids: string[]): Promise<void>;
  clipboardRead(): Promise<ClipboardContent>;
  shelfList(): Promise<ShelfItem[]>;
  shelfAdd(paths: string[]): Promise<ShelfItem[]>;
  shelfRemove(ids: string[]): Promise<ShelfItem[]>;
  shelfClear(): Promise<ShelfItem[]>;
  shelfStartDrag(ids: string[]): Promise<void>;
  shelfReveal(id: string): Promise<void>;
  downloadsOpen(path: string): Promise<void>;
  downloadsStartDrag(path: string): Promise<void>;
}

class TauriBackend implements Backend {
  #core = import("@tauri-apps/api/core");
  #shapeFailed = false;

  async connect(receive: Receive): Promise<Unsubscribe> {
    const { listen } = await import("@tauri-apps/api/event");
    const { invoke } = await this.#core;
    const pending: (() => void)[] = [];
    let ready = false;
    const subscribe = <K extends keyof Feed>(key: K) =>
      listen<Feed[K]>(EVENTS[key], ({ payload }) => {
        if (ready) receive(key, payload);
        else pending.push(() => receive(key, payload));
      });
    const results = await Promise.allSettled(
      (Object.keys(EVENTS) as (keyof Feed)[]).filter(key => key !== "beat").map(subscribe),
    );
    const unlisten = results.flatMap(result => result.status === "fulfilled" ? [result.value] : []);
    const disconnect = () => unlisten.forEach(stop => stop());

    try {
      const failed = results.find(result => result.status === "rejected");
      if (failed) throw failed.reason;
      const initial = await invoke<Snapshot>(COMMANDS.snapshot);
      for (const key of Object.keys(initial) as (keyof Snapshot)[]) receive(key, initial[key]);
      ready = true;
      pending.splice(0).forEach(deliver => deliver());
      return disconnect;
    } catch (error) {
      disconnect();
      throw error;
    }
  }

  async lyricsGet({ title, artist, album, durationMs }: Pick<MediaState, "title" | "artist" | "album" | "durationMs">): Promise<LyricLine[]> {
    return (await this.#core).invoke(COMMANDS.lyricsGet, { title, artist, album, durationMs });
  }

  async clipboardHistoryList(): Promise<ClipboardItem[]> {
    return (await this.#core).invoke(COMMANDS.clipboardHistoryList);
  }

  async clipboardHistoryAction(action: ClipboardAction, id?: string): Promise<void> {
    return (await this.#core).invoke(COMMANDS.clipboardHistoryAction, { action, id });
  }

  async mixerList(): Promise<MixerSession[]> {
    return (await this.#core).invoke(COMMANDS.mixerList);
  }

  async mixerSet(id: string, change: Partial<Pick<MixerSession, "volume" | "muted">>): Promise<void> {
    return (await this.#core).invoke(COMMANDS.mixerSet, { id, ...change });
  }

  async positionDrag(active: boolean): Promise<void> {
    return (await this.#core).invoke(COMMANDS.positionDrag, { active });
  }

  beatVisual(visual: BeatVisual | null): Promise<void> {
    return this.#invoke(COMMANDS.beatVisual, { visual });
  }

  async mediaControl(action: MediaAction): Promise<void> {
    const { invoke } = await this.#core;
    return invoke(COMMANDS.mediaControl, { action });
  }

  async mediaSeek(positionMs: number): Promise<void> {
    const { invoke } = await this.#core;
    return invoke(COMMANDS.mediaSeek, { positionMs });
  }

  async setAppVolume(pid: number, volume: number, muted: boolean): Promise<void> {
    const { invoke } = await this.#core;
    return invoke(COMMANDS.setAppVolume, { pid, volume, muted });
  }

  async setSettings(settings: Settings): Promise<Settings> {
    const { invoke } = await this.#core;
    return invoke(COMMANDS.setSettings, { settings });
  }

  filePick(folder: boolean, filters: string[]): Promise<string[]> { return this.#invoke("file_pick", { folder, filters, label: t("file_choose") }); }
  #webpJobs = new Map<string, AbortController>();

  async #prepareWebp(id: string, path: string, quality: number): Promise<string> {
    const cancel = new AbortController();
    this.#webpJobs.set(id, cancel);
    let worker: Worker | undefined;
    try {
      const bytes = await this.#invoke<ArrayBuffer>("file_webp_input", { path });
      if (cancel.signal.aborted) throw "cancelled";
      worker = new Worker(new URL("./webp-worker.ts", import.meta.url), { type: "module" });
      const active = worker;
      return await new Promise<string>((resolve, reject) => {
        cancel.signal.addEventListener("abort", () => reject("cancelled"), { once: true });
        active.onmessage = ({ data }) => data.error ? reject(data.error) : resolve(data.encoded);
        active.onerror = () => reject("badInput");
        active.postMessage({ bytes, quality }, [bytes]);
      });
    } finally {
      worker?.terminate();
      this.#webpJobs.delete(id);
    }
  }

  async fileRun(id: string, op: FileOperation, paths: string[], options: FileOptions, progress: (value: number) => void): Promise<FileResult> {
    const { Channel } = await this.#core;
    const updates = new Channel<number>(progress);
    const webp = op === "compress" && paths.length === 1 && /\.webp$/i.test(paths[0])
      ? await this.#prepareWebp(id, paths[0], { light: .86, medium: .70, strong: .52 }[options.level]) : undefined;
    return this.#invoke("file_run", { id, op, paths, options, updates, webp });
  }
  fileCancel(id: string): Promise<void> {
    this.#webpJobs.get(id)?.abort();
    return this.#invoke("file_cancel", { id });
  }
  fileOpen(path: string, reveal: boolean): Promise<void> { return this.#invoke("file_open", { path, reveal }); }
  fileDiscard(paths: string[]): Promise<number> { return this.#invoke("file_discard", { paths }); }

  async onFileDrop(receive: (event: FileDrop) => void): Promise<Unsubscribe> {
    const { listen } = await import("@tauri-apps/api/event");
    return listen<FileDrop>(FILE_DROP_EVENT, ({ payload }) => receive(payload));
  }

  async #invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    const { invoke } = await this.#core;
    return invoke(command, args);
  }

  notesLoad(): Promise<NotesDoc> { return this.#invoke(COMMANDS.notesLoad); }
  notesSave(doc: NotesDoc): Promise<number> { return this.#invoke(COMMANDS.notesSave, { doc }); }
  notesImagePut(pngBase64: string): Promise<string> { return this.#invoke(COMMANDS.notesImagePut, { pngBase64 }); }
  notesImageGet(id: string): Promise<string> { return this.#invoke(COMMANDS.notesImageGet, { id }); }
  notesImageDelete(ids: string[]): Promise<void> { return this.#invoke(COMMANDS.notesImageDelete, { ids }); }
  clipboardRead(): Promise<ClipboardContent> { return this.#invoke(COMMANDS.clipboardRead); }

  appsList(refresh = false): Promise<AppEntry[]> { return this.#invoke(COMMANDS.appsList, { refresh }); }
  appLaunch(id: string): Promise<void> { return this.#invoke(COMMANDS.appLaunch, { id }); }
  audioMasterGet(): Promise<MasterAudio> { return this.#invoke(COMMANDS.audioMasterGet); }
  audioMasterSet(change: Partial<Pick<MasterAudio, "volume" | "muted">>): Promise<MasterAudio> { return this.#invoke(COMMANDS.audioMasterSet, change); }
  audioDevices(): Promise<AudioDevice[]> { return this.#invoke(COMMANDS.audioDevices); }
  audioSetDefault(id: string): Promise<AudioDevice[]> { return this.#invoke(COMMANDS.audioSetDefault, { id }); }
  brightnessGet(): Promise<Brightness> { return this.#invoke(COMMANDS.brightnessGet); }
  brightnessSet(value: number): Promise<Brightness> { return this.#invoke(COMMANDS.brightnessSet, { value }); }

  notifyAccess(): Promise<NotifyAccess> { return this.#invoke(COMMANDS.notifyAccess); }
  shelfList(): Promise<ShelfItem[]> { return this.#invoke(COMMANDS.shelfList); }
  shelfAdd(paths: string[]): Promise<ShelfItem[]> { return this.#invoke(COMMANDS.shelfAdd, { paths }); }
  shelfRemove(ids: string[]): Promise<ShelfItem[]> { return this.#invoke(COMMANDS.shelfRemove, { ids }); }
  shelfClear(): Promise<ShelfItem[]> { return this.#invoke(COMMANDS.shelfClear); }
  shelfStartDrag(ids: string[]): Promise<void> { return this.#invoke(COMMANDS.shelfStartDrag, { ids }); }
  shelfReveal(id: string): Promise<void> { return this.#invoke(COMMANDS.shelfReveal, { id }); }
  downloadsOpen(path: string): Promise<void> { return this.#invoke(COMMANDS.downloadsOpen, { path }); }
  downloadsStartDrag(path: string): Promise<void> { return this.#invoke(COMMANDS.downloadsStartDrag, { path }); }

  islandShape(shape: IslandShape): void {
    void this.#core.then(({ invoke }) => invoke(COMMANDS.islandShape, { ...shape }))
      .then(() => { this.#shapeFailed = false; })
      .catch(error => {
        if (!this.#shapeFailed) console.error("Gagal mengatur bentuk Drop Panels", error);
        this.#shapeFailed = true;
      });
  }
}

export const mock: MockBackend | null = __GI_TAURI_BUILD__ || "__TAURI_INTERNALS__" in window ? null : new MockBackend(location.search);
export const mockMeta = __GI_TAURI_BUILD__ || !mock ? null : { scenarios, mockKeys };
const native = mock ? null : new TauriBackend();
export const backend: Backend = mock ?? native!;
export function publishBeatVisual(visual: BeatVisual | null): void {
  void native?.beatVisual(visual).catch(error => console.error("Gagal mengatur denyut Drop Panels", error));
}
