import type { Page } from '@playwright/test';
import type {
  AppSettings,
  CompressionQuality,
  CompressResult,
  DragDropPayload,
  EngineInfo,
  FileEntry,
  MergeResult,
  ProgressEvent,
} from '../../src/api';

export interface MockConfig {
  initialSettings?: AppSettings;
  engineInfo?: EngineInfo;
  selectFilesQueue?: FileEntry[][];
  pasteQueue?: FileEntry[][];
  pasteError?: string;
  savePath?: string | null;
  mergeResult?: MergeResult;
  mergeError?: string;
  compressResult?: CompressResult;
  compressError?: string;
  progressSteps?: ProgressEvent[];
  inspectMap?: Record<string, FileEntry>;
}

export interface RecordedCalls {
  setSettings: AppSettings[];
  chooseSavePath: Array<{ title: string; defaultFileName: string; defaultDir?: string }>;
  mergePdfs: Array<{ files: string[]; outputPath: string }>;
  compressPdf: Array<{ files: string[]; outputPath: string; quality: CompressionQuality }>;
  revealInFinder: string[];
  pasteCount: number;
}

export async function installMockBridge(page: Page, config: MockConfig = {}): Promise<void> {
  await page.addInitScript((cfg: MockConfig) => {
    const STORAGE_KEY = '__packpdf_e2e_settings__';
    if (cfg.initialSettings && !sessionStorage.getItem(STORAGE_KEY)) {
      sessionStorage.setItem(STORAGE_KEY, JSON.stringify(cfg.initialSettings));
    }

    const calls: RecordedCalls = {
      setSettings: [],
      chooseSavePath: [],
      mergePdfs: [],
      compressPdf: [],
      revealInFinder: [],
      pasteCount: 0,
    };
    const progressListeners: Array<(ev: ProgressEvent) => void> = [];
    const dropListeners: Array<(ev: DragDropPayload) => void> = [];
    const pasteListeners: Array<() => void> = [];
    const selectQueue = [...(cfg.selectFilesQueue ?? [])];
    const pasteQueue = [...(cfg.pasteQueue ?? [])];

    (window as unknown as Record<string, unknown>).__PACKPDF_TEST_CALLS__ = calls;
    (window as unknown as Record<string, unknown>).__PACKPDF_EMIT_DROP__ = (ev: DragDropPayload) => {
      for (const cb of dropListeners) cb(ev);
    };
    (window as unknown as Record<string, unknown>).__PACKPDF_EMIT_MENU_PASTE__ = () => {
      for (const cb of pasteListeners) cb();
    };

    const emitProgressSteps = async () => {
      for (const step of cfg.progressSteps ?? []) {
        for (const cb of progressListeners) cb(step);
        await new Promise((r) => setTimeout(r, 15));
      }
    };

    window.__PACKPDF_MOCK_API__ = {
      async selectFiles() {
        return selectQueue.shift() ?? [];
      },
      async inspectFiles(paths: string[]) {
        return paths.map((p) => {
          if (cfg.inspectMap && cfg.inspectMap[p]) {
            return cfg.inspectMap[p];
          }
          const name = p.split('/').pop() || p;
          const dot = name.lastIndexOf('.');
          const ext = dot > 0 ? name.slice(dot).toLowerCase() : '';
          return {
            path: p,
            name,
            size: 1024,
            ext,
            format: ext === '.pdf' ? 'pdf' : 'plain-text',
            category: ext === '.pdf' ? 'pdf' : 'text',
            label: ext ? ext.slice(1).toUpperCase() : 'TXT',
            supported: true,
          };
        });
      },
      async pasteFromClipboard() {
        calls.pasteCount += 1;
        if (cfg.pasteError) {
          throw new Error(cfg.pasteError);
        }
        return pasteQueue.shift() ?? [];
      },
      async chooseSavePath(title: string, defaultFileName: string, defaultDir?: string) {
        calls.chooseSavePath.push({ title, defaultFileName, defaultDir });
        if ('savePath' in cfg) {
          return cfg.savePath ?? null;
        }
        return defaultDir ? `${defaultDir}/${defaultFileName}` : `/Users/test/Downloads/${defaultFileName}`;
      },
      async mergePdfs(files: string[], outputPath: string) {
        calls.mergePdfs.push({ files, outputPath });
        await emitProgressSteps();
        if (cfg.mergeError) {
          throw new Error(cfg.mergeError);
        }
        return (
          cfg.mergeResult ?? {
            outputPath,
            outputSize: 512_000,
            pageCount: files.length,
            engineUsed: 'rust',
          }
        );
      },
      async compressPdf(files: string[], outputPath: string, quality: CompressionQuality) {
        calls.compressPdf.push({ files, outputPath, quality });
        await emitProgressSteps();
        if (cfg.compressError) {
          throw new Error(cfg.compressError);
        }
        return (
          cfg.compressResult ?? {
            outputPath,
            outputSize: 420_000,
            originalSize: 1_200_000,
            ratio: 65.0,
            pageCount: files.length,
            engineUsed: 'ghostscript',
          }
        );
      },
      async getSettings() {
        const raw = sessionStorage.getItem(STORAGE_KEY);
        if (raw) {
          return JSON.parse(raw) as AppSettings;
        }
        return { theme: 'system' };
      },
      async setSettings(settings: AppSettings) {
        calls.setSettings.push(settings);
        sessionStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
        return settings;
      },
      async getEngineInfo() {
        return (
          cfg.engineInfo ?? {
            gsAvailable: true,
            gsVersion: '10.08.0',
            gsPath: '/Resources/bin/gs',
            gsBundled: true,
            rustEngine: true,
          }
        );
      },
      async revealInFinder(path: string) {
        calls.revealInFinder.push(path);
      },
      async onOperationProgress(cb: (ev: ProgressEvent) => void) {
        progressListeners.push(cb);
        return () => {};
      },
      async onFileDrop(cb: (ev: DragDropPayload) => void) {
        dropListeners.push(cb);
        return () => {};
      },
      async onClipboardPaste(cb: () => void) {
        pasteListeners.push(cb);
        return () => {};
      },
    };
  }, config);
}

export async function getRecordedCalls(page: Page): Promise<RecordedCalls> {
  return page.evaluate(
    () => (window as unknown as Record<string, RecordedCalls>).__PACKPDF_TEST_CALLS__
  );
}

export async function emitNativeFileDrop(page: Page, payload: DragDropPayload): Promise<void> {
  await page.evaluate((ev) => {
    const fn = (window as unknown as Record<string, (e: DragDropPayload) => void>).__PACKPDF_EMIT_DROP__;
    fn(ev);
  }, payload);
}

export async function emitNativeMenuPaste(page: Page): Promise<void> {
  await page.evaluate(() => {
    const fn = (window as unknown as Record<string, () => void>).__PACKPDF_EMIT_MENU_PASTE__;
    fn();
  });
}
