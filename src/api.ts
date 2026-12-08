export type ThemeMode = 'system' | 'light' | 'dark';
export type CompressionQuality = 'screen' | 'ebook' | 'printer';

export interface AppSettings {
  theme: ThemeMode;
}

export interface FileEntry {
  path: string;
  name: string;
  size: number;
  ext: string;
  format: string;
  category: 'pdf' | 'image' | 'document' | 'spreadsheet' | 'presentation' | 'text' | 'unknown';
  label: string;
  supported: boolean;
  fromClipboard?: boolean;
}

export interface EngineInfo {
  gsAvailable: boolean;
  gsVersion: string | null;
  gsPath: string | null;
  gsBundled: boolean;
  rustEngine: boolean;
}

export interface ProgressEvent {
  stage: string;
  current?: number;
  total?: number;
  file?: string;
  page?: number;
}

export interface MergeResult {
  outputPath: string;
  outputSize: number;
  pageCount: number;
  engineUsed: string;
}

export interface CompressResult {
  outputPath: string;
  outputSize: number;
  originalSize: number;
  ratio: number;
  pageCount: number;
  engineUsed: string;
}

export type DragDropPayload =
  | { type: 'enter' | 'over' }
  | { type: 'leave' }
  | { type: 'drop'; paths: string[] };

export interface PackPdfBridge {
  selectFiles(): Promise<FileEntry[]>;
  inspectFiles(paths: string[]): Promise<FileEntry[]>;
  pasteFromClipboard(): Promise<FileEntry[]>;
  chooseSavePath(title: string, defaultFileName: string, defaultDir?: string): Promise<string | null>;
  mergePdfs(files: string[], outputPath: string): Promise<MergeResult>;
  compressPdf(files: string[], outputPath: string, quality: CompressionQuality): Promise<CompressResult>;
  getSettings(): Promise<AppSettings>;
  setSettings(settings: AppSettings): Promise<AppSettings>;
  getEngineInfo(): Promise<EngineInfo>;
  revealInFinder(path: string): Promise<void>;
  onOperationProgress(callback: (event: ProgressEvent) => void): Promise<() => void>;
  onFileDrop(callback: (event: DragDropPayload) => void): Promise<() => void>;
  onClipboardPaste(callback: () => void): Promise<() => void>;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
    __PACKPDF_MOCK_API__?: PackPdfBridge;
  }
}

const LOCAL_SETTINGS_KEY = 'packpdf.settings.v2';

function joinPath(dir: string, fileName: string): string {
  if (!dir) return fileName;
  if (dir.endsWith('/') || dir.endsWith('\\')) {
    return `${dir}${fileName}`;
  }
  const sep = dir.includes('\\') && !dir.includes('/') ? '\\' : '/';
  return `${dir}${sep}${fileName}`;
}

function createBrowserFallbackBridge(): PackPdfBridge {
  return {
    async selectFiles() {
      return [];
    },
    async inspectFiles(paths: string[]) {
      return paths.map((p) => {
        const name = p.split(/[\\/]/).pop() || p;
        const dotIdx = name.lastIndexOf('.');
        const ext = dotIdx > 0 ? name.slice(dotIdx).toLowerCase() : '';
        return {
          path: p,
          name,
          size: 0,
          ext,
          format: ext === '.pdf' ? 'pdf' : 'plain-text',
          category: ext === '.pdf' ? 'pdf' : 'text',
          label: ext ? ext.slice(1).toUpperCase() : 'TXT',
          supported: true,
        };
      });
    },
    async pasteFromClipboard() {
      return [];
    },
    async chooseSavePath(_title, defaultFileName, defaultDir) {
      return joinPath(defaultDir ?? '/tmp', defaultFileName);
    },
    async mergePdfs() {
      throw new Error('Desktop backend not connected in browser preview mode');
    },
    async compressPdf() {
      throw new Error('Desktop backend not connected in browser preview mode');
    },
    async getSettings() {
      try {
        const raw = localStorage.getItem(LOCAL_SETTINGS_KEY);
        if (raw) {
          const parsed = JSON.parse(raw) as Partial<AppSettings>;
          if (parsed.theme === 'system' || parsed.theme === 'light' || parsed.theme === 'dark') {
            return { theme: parsed.theme };
          }
        }
      } catch {
        // Ignore storage errors
      }
      return { theme: 'system' };
    },
    async setSettings(settings) {
      try {
        localStorage.setItem(LOCAL_SETTINGS_KEY, JSON.stringify(settings));
      } catch {
        // Ignore storage errors
      }
      return settings;
    },
    async getEngineInfo() {
      return {
        gsAvailable: false,
        gsVersion: null,
        gsPath: null,
        gsBundled: false,
        rustEngine: true,
      };
    },
    async revealInFinder() {},
    async onOperationProgress() {
      return () => {};
    },
    async onFileDrop() {
      return () => {};
    },
    async onClipboardPaste() {
      return () => {};
    },
  };
}

function createTauriBridge(): PackPdfBridge {
  return {
    async selectFiles() {
      const { open } = await import('@tauri-apps/plugin-dialog');
      const { invoke } = await import('@tauri-apps/api/core');

      const selected = await open({
        multiple: true,
        directory: false,
        title: 'Select Files to Process',
        filters: [
          { name: 'All Files', extensions: ['*'] },
          { name: 'PDF Files', extensions: ['pdf'] },
          {
            name: 'Images',
            extensions: [
              'jpg', 'jpeg', 'png', 'webp', 'svg', 'gif', 'bmp', 'tiff', 'tif',
              'heic', 'heif', 'ico', 'avif', 'psd', 'tga', 'qoi',
            ],
          },
          {
            name: 'Documents & Spreadsheets',
            extensions: ['docx', 'doc', 'xlsx', 'xls', 'ods', 'pptx', 'rtf', 'odt', 'html', 'htm', 'md', 'csv', 'tsv', 'txt'],
          },
        ],
      });

      if (!selected) return [];
      const paths = Array.isArray(selected) ? selected : [selected];
      if (paths.length === 0) return [];
      return invoke<FileEntry[]>('inspect_files', { paths });
    },

    async inspectFiles(paths: string[]) {
      const { invoke } = await import('@tauri-apps/api/core');
      return invoke<FileEntry[]>('inspect_files', { paths });
    },

    async pasteFromClipboard() {
      const { invoke } = await import('@tauri-apps/api/core');
      return invoke<FileEntry[]>('paste_from_clipboard');
    },

    async chooseSavePath(title: string, defaultFileName: string, defaultDir?: string) {
      const { save } = await import('@tauri-apps/plugin-dialog');
      const { invoke } = await import('@tauri-apps/api/core');

      const dir = defaultDir ?? (await invoke<string | null>('get_default_save_dir'));
      const defaultPath = dir ? joinPath(dir, defaultFileName) : defaultFileName;

      const selected = await save({
        title,
        defaultPath,
        filters: [{ name: 'PDF Files', extensions: ['pdf'] }],
      });
      return selected ?? null;
    },

    async mergePdfs(files: string[], outputPath: string) {
      const { invoke } = await import('@tauri-apps/api/core');
      return invoke<MergeResult>('merge_pdfs', { files, outputPath });
    },

    async compressPdf(files: string[], outputPath: string, quality: CompressionQuality) {
      const { invoke } = await import('@tauri-apps/api/core');
      return invoke<CompressResult>('compress_pdf', { files, outputPath, quality });
    },

    async getSettings() {
      const { invoke } = await import('@tauri-apps/api/core');
      return invoke<AppSettings>('get_settings');
    },

    async setSettings(settings: AppSettings) {
      const { invoke } = await import('@tauri-apps/api/core');
      return invoke<AppSettings>('set_settings', { settings });
    },

    async getEngineInfo() {
      const { invoke } = await import('@tauri-apps/api/core');
      return invoke<EngineInfo>('get_engine_info');
    },

    async revealInFinder(path: string) {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke<void>('reveal_in_finder', { path });
    },

    async onOperationProgress(callback) {
      const { listen } = await import('@tauri-apps/api/event');
      const unlisten = await listen<ProgressEvent>('operation-progress', (event) => {
        callback(event.payload);
      });
      return unlisten;
    },

    async onFileDrop(callback) {
      const { getCurrentWebview } = await import('@tauri-apps/api/webview');
      const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === 'enter' || payload.type === 'over') {
          callback({ type: payload.type });
        } else if (payload.type === 'leave') {
          callback({ type: 'leave' });
        } else if (payload.type === 'drop') {
          callback({ type: 'drop', paths: payload.paths });
        }
      });
      return unlisten;
    },

    async onClipboardPaste(callback) {
      const { listen } = await import('@tauri-apps/api/event');
      const unlisten = await listen('clipboard-paste', () => {
        callback();
      });
      return unlisten;
    },
  };
}

export function getApi(): PackPdfBridge {
  if (typeof window !== 'undefined' && window.__PACKPDF_MOCK_API__) {
    return window.__PACKPDF_MOCK_API__;
  }
  if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
    return createTauriBridge();
  }
  return createBrowserFallbackBridge();
}
