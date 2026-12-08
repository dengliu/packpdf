import {
  getApi,
  type CompressionQuality,
  type EngineInfo,
  type FileEntry,
  type ProgressEvent,
  type ThemeMode,
} from './api';
import { ThemeManager } from './theme';

type TabMode = 'compress' | 'merge';

const api = getApi();
const themeManager = new ThemeManager();

const state: {
  merge: { files: FileEntry[] };
  compress: { files: FileEntry[]; quality: CompressionQuality };
  activeTab: TabMode;
  processing: boolean;
  lastResultPath: string | null;
} = {
  merge: { files: [] },
  compress: { files: [], quality: 'ebook' },
  activeTab: 'compress',
  processing: false,
  lastResultPath: null,
};

function requireEl<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) throw new Error(`Missing required element #${id}`);
  return el as T;
}

const els = {
  tabBtns: document.querySelectorAll<HTMLButtonElement>('.tab-btn'),
  tabContents: document.querySelectorAll<HTMLElement>('.tab-content'),
  // Merge
  mergeDropZone: requireEl<HTMLDivElement>('mergeDropZone'),
  mergeSelectBtn: requireEl<HTMLButtonElement>('mergeSelectBtn'),
  mergeFileListContainer: requireEl<HTMLDivElement>('mergeFileListContainer'),
  mergeFileList: requireEl<HTMLDivElement>('mergeFileList'),
  mergeFileCount: requireEl<HTMLSpanElement>('mergeFileCount'),
  mergeAddMoreBtn: requireEl<HTMLButtonElement>('mergeAddMoreBtn'),
  mergeClearBtn: requireEl<HTMLButtonElement>('mergeClearBtn'),
  mergeBtn: requireEl<HTMLButtonElement>('mergeBtn'),
  // Compress
  compressDropZone: requireEl<HTMLDivElement>('compressDropZone'),
  compressSelectBtn: requireEl<HTMLButtonElement>('compressSelectBtn'),
  compressFileListContainer: requireEl<HTMLDivElement>('compressFileListContainer'),
  compressFileList: requireEl<HTMLDivElement>('compressFileList'),
  compressFileCount: requireEl<HTMLSpanElement>('compressFileCount'),
  compressAddMoreBtn: requireEl<HTMLButtonElement>('compressAddMoreBtn'),
  compressClearBtn: requireEl<HTMLButtonElement>('compressClearBtn'),
  compressBtn: requireEl<HTMLButtonElement>('compressBtn'),
  qualityBtns: document.querySelectorAll<HTMLButtonElement>('.quality-btn'),
  // Status & Result
  statusBar: requireEl<HTMLDivElement>('statusBar'),
  statusText: requireEl<HTMLSpanElement>('statusText'),
  progressFill: requireEl<HTMLDivElement>('progressFill'),
  resultPanel: requireEl<HTMLDivElement>('resultPanel'),
  resultIcon: requireEl<HTMLDivElement>('resultIcon'),
  resultTitle: requireEl<HTMLParagraphElement>('resultTitle'),
  resultDetails: requireEl<HTMLParagraphElement>('resultDetails'),
  resultOpenBtn: requireEl<HTMLButtonElement>('resultOpenBtn'),
  // Header, Toast & Settings
  engineInfo: requireEl<HTMLDivElement>('engineInfo'),
  toastBanner: requireEl<HTMLDivElement>('toastBanner'),
  pasteShortcutLabels: document.querySelectorAll<HTMLElement>('.paste-shortcut-label'),
  settingsBtn: requireEl<HTMLButtonElement>('settingsBtn'),
  settingsModal: requireEl<HTMLDivElement>('settingsModal'),
  settingsCloseBtn: requireEl<HTMLButtonElement>('settingsCloseBtn'),
  themeOptions: document.querySelectorAll<HTMLButtonElement>('.theme-option'),
  themeDescription: requireEl<HTMLParagraphElement>('themeDescription'),
  settingsEngineDetails: requireEl<HTMLDivElement>('settingsEngineDetails'),
};

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function escapeHtml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function showStatus(text: string): void {
  els.statusBar.style.display = 'block';
  els.statusText.textContent = text;
  els.progressFill.style.width = '5%';
}

function updateStatus(text: string, progress?: number): void {
  els.statusBar.style.display = 'block';
  els.statusText.textContent = text;
  if (progress !== undefined) {
    els.progressFill.style.width = `${Math.max(0, Math.min(100, progress))}%`;
  }
}

function hideStatus(): void {
  els.statusBar.style.display = 'none';
}

function showResult(title: string, details: string, outputPath: string | null, isError = false): void {
  els.resultPanel.style.display = 'flex';
  els.resultPanel.className = `result-panel${isError ? ' error' : ''}`;
  els.resultIcon.textContent = isError ? '✕' : '✓';
  els.resultTitle.textContent = title;
  els.resultDetails.textContent = details;
  state.lastResultPath = outputPath;
  els.resultOpenBtn.style.display = outputPath ? 'inline-flex' : 'none';
}

function hideResult(): void {
  els.resultPanel.style.display = 'none';
  state.lastResultPath = null;
}

let toastTimer: number | null = null;

function showToast(message: string, variant: 'info' | 'success' | 'error' = 'info'): void {
  if (toastTimer !== null) {
    window.clearTimeout(toastTimer);
  }
  els.toastBanner.textContent = message;
  els.toastBanner.className = `toast-banner${variant === 'info' ? '' : ` ${variant}`}`;
  els.toastBanner.style.display = 'block';
  toastTimer = window.setTimeout(() => {
    els.toastBanner.style.display = 'none';
    toastTimer = null;
  }, 2800);
}

// Tab switching
els.tabBtns.forEach((btn) => {
  btn.addEventListener('click', () => {
    const tab = btn.dataset.tab as TabMode;
    state.activeTab = tab;

    els.tabBtns.forEach((b) => {
      const active = b === btn;
      b.classList.toggle('active', active);
      b.setAttribute('aria-selected', String(active));
    });

    els.tabContents.forEach((c) => c.classList.remove('active'));
    requireEl<HTMLElement>(`tab-${tab}`).classList.add('active');

    hideStatus();
    hideResult();
  });
});

// File list rendering & drag-to-reorder
function renderFileList(mode: TabMode): void {
  const files = state[mode].files;
  const listEl = mode === 'merge' ? els.mergeFileList : els.compressFileList;
  const containerEl = mode === 'merge' ? els.mergeFileListContainer : els.compressFileListContainer;
  const dropZone = mode === 'merge' ? els.mergeDropZone : els.compressDropZone;
  const countEl = mode === 'merge' ? els.mergeFileCount : els.compressFileCount;

  if (files.length === 0) {
    containerEl.style.display = 'none';
    dropZone.style.display = 'flex';
    return;
  }

  containerEl.style.display = 'flex';
  dropZone.style.display = 'none';
  countEl.textContent = `(${files.length} file${files.length === 1 ? '' : 's'})`;

  listEl.innerHTML = '';
  files.forEach((file, index) => {
    const item = document.createElement('div');
    item.className = `file-item${file.supported ? '' : ' unsupported'}`;
    item.draggable = true;
    item.dataset.index = String(index);
    item.dataset.testid = `${mode}-file-item-${index}`;

    const safeName = escapeHtml(file.name);
    const safeLabel = escapeHtml(file.label || 'FILE');
    const warnHtml = file.supported
      ? ''
      : '<span class="file-item-warn">Unrecognized binary</span>';

    item.innerHTML = `
      <span class="file-item-drag" aria-hidden="true">☰</span>
      <div class="file-item-icon ${escapeHtml(file.category)}">${safeLabel}</div>
      <div class="file-item-info">
        <div class="file-item-name" title="${safeName}">${safeName}</div>
        <div class="file-item-meta">
          <span>${formatSize(file.size)}</span>
          ${warnHtml}
        </div>
      </div>
      <button class="file-item-remove" data-index="${index}" data-testid="${mode}-remove-${index}" title="Remove" aria-label="Remove ${safeName}">×</button>
    `;

    item.querySelector<HTMLButtonElement>('.file-item-remove')?.addEventListener('click', (e) => {
      e.stopPropagation();
      state[mode].files.splice(index, 1);
      renderFileList(mode);
    });

    item.addEventListener('dragstart', (e) => {
      item.classList.add('dragging');
      if (e.dataTransfer) {
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', String(index));
      }
    });

    item.addEventListener('dragend', () => {
      item.classList.remove('dragging');
    });

    item.addEventListener('dragover', (e) => {
      e.preventDefault();
      if (e.dataTransfer) {
        e.dataTransfer.dropEffect = 'move';
      }
    });

    item.addEventListener('drop', (e) => {
      e.preventDefault();
      const rawIdx = e.dataTransfer?.getData('text/plain');
      if (rawIdx === undefined || rawIdx === '') return;
      const fromIndex = parseInt(rawIdx, 10);
      const toIndex = index;
      if (!Number.isNaN(fromIndex) && fromIndex !== toIndex) {
        const [moved] = state[mode].files.splice(fromIndex, 1);
        state[mode].files.splice(toIndex, 0, moved);
        renderFileList(mode);
      }
    });

    listEl.appendChild(item);
  });
}

function appendFiles(mode: TabMode, files: FileEntry[]): void {
  if (files.length === 0) return;
  state[mode].files.push(...files);
  renderFileList(mode);
  hideResult();
}

async function selectFilesForMode(mode: TabMode): Promise<void> {
  const files = await api.selectFiles();
  appendFiles(mode, files);
}

// Click & DOM drag-drop handlers
function setupDropZone(dropZone: HTMLElement, mode: TabMode): void {
  dropZone.addEventListener('click', (e) => {
    if ((e.target as HTMLElement).tagName !== 'BUTTON') {
      void selectFilesForMode(mode);
    }
  });

  dropZone.addEventListener('dragover', (e) => {
    e.preventDefault();
    dropZone.classList.add('drag-over');
  });

  dropZone.addEventListener('dragleave', () => {
    dropZone.classList.remove('drag-over');
  });

  dropZone.addEventListener('drop', (e) => {
    e.preventDefault();
    dropZone.classList.remove('drag-over');
  });
}

setupDropZone(els.mergeDropZone, 'merge');
setupDropZone(els.compressDropZone, 'compress');

els.mergeSelectBtn.addEventListener('click', (e) => {
  e.stopPropagation();
  void selectFilesForMode('merge');
});
els.compressSelectBtn.addEventListener('click', (e) => {
  e.stopPropagation();
  void selectFilesForMode('compress');
});
els.mergeAddMoreBtn.addEventListener('click', () => void selectFilesForMode('merge'));
els.compressAddMoreBtn.addEventListener('click', () => void selectFilesForMode('compress'));

els.mergeClearBtn.addEventListener('click', () => {
  state.merge.files = [];
  renderFileList('merge');
  hideResult();
});

els.compressClearBtn.addEventListener('click', () => {
  state.compress.files = [];
  renderFileList('compress');
  hideResult();
});

// Quality selector
els.qualityBtns.forEach((btn) => {
  btn.addEventListener('click', () => {
    els.qualityBtns.forEach((b) => b.classList.remove('active'));
    btn.classList.add('active');
    state.compress.quality = btn.dataset.quality as CompressionQuality;
  });
});

// Reveal output in Finder
els.resultOpenBtn.addEventListener('click', () => {
  if (state.lastResultPath) {
    void api.revealInFinder(state.lastResultPath);
  }
});

// Merge action
els.mergeBtn.addEventListener('click', async () => {
  if (state.processing) return;

  if (state.merge.files.length < 2) {
    showResult(
      'Need at least 2 files',
      'Add at least one more file to merge, or use the Compress tab for single-file conversion.',
      null,
      true
    );
    return;
  }

  const outputPath = await api.chooseSavePath('Save Merged PDF', 'merged.pdf');
  if (!outputPath) return;

  state.processing = true;
  els.mergeBtn.disabled = true;
  hideResult();
  showStatus('Starting merge...');

  try {
    const filePaths = state.merge.files.map((f) => f.path);
    const result = await api.mergePdfs(filePaths, outputPath);
    hideStatus();
    showResult(
      'Merge Complete!',
      `Output: ${formatSize(result.outputSize)} — ${state.merge.files.length} files merged (${result.pageCount} page${result.pageCount === 1 ? '' : 's'})`,
      result.outputPath
    );
  } catch (err) {
    hideStatus();
    const message = err instanceof Error ? err.message : String(err);
    showResult('Merge Failed', message, null, true);
  } finally {
    state.processing = false;
    els.mergeBtn.disabled = false;
  }
});

function getParentDir(filePath: string): string | undefined {
  const lastSlash = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'));
  if (lastSlash < 0) return undefined;
  if (lastSlash === 0) return filePath[0];
  // Preserve Windows drive root like "C:\"
  if (lastSlash === 2 && filePath[1] === ':') {
    return filePath.slice(0, 3);
  }
  return filePath.slice(0, lastSlash);
}

function getFileStem(fileName: string): string {
  const dotIdx = fileName.lastIndexOf('.');
  return dotIdx > 0 ? fileName.slice(0, dotIdx) : fileName;
}

function getCompressSaveDefaults(files: FileEntry[]): {
  defaultFileName: string;
  defaultDir?: string;
} {
  const primary = files[0];
  if (!primary) {
    return { defaultFileName: 'compressed.pdf' };
  }

  const stem = getFileStem(primary.name).trim();
  const defaultFileName = stem ? `${stem}_compressed.pdf` : 'compressed.pdf';

  // Clipboard-pasted files always default to ~/Downloads (resolved by chooseSavePath)
  const defaultDir = primary.fromClipboard ? undefined : getParentDir(primary.path);

  return { defaultFileName, defaultDir };
}

// Compress action
els.compressBtn.addEventListener('click', async () => {
  if (state.processing || state.compress.files.length === 0) return;

  const { defaultFileName, defaultDir } = getCompressSaveDefaults(state.compress.files);
  const outputPath = await api.chooseSavePath('Save Compressed PDF', defaultFileName, defaultDir);
  if (!outputPath) return;

  state.processing = true;
  els.compressBtn.disabled = true;
  hideResult();
  showStatus('Starting compression...');

  try {
    const filePaths = state.compress.files.map((f) => f.path);
    const result = await api.compressPdf(filePaths, outputPath, state.compress.quality);
    hideStatus();
    const ratioText =
      result.ratio > 0 ? `Reduced by ${result.ratio.toFixed(1)}%` : 'File size unchanged';
    showResult(
      'Compression Complete!',
      `${formatSize(result.originalSize)} → ${formatSize(result.outputSize)} (${ratioText}, ${result.pageCount} page${result.pageCount === 1 ? '' : 's'})`,
      result.outputPath
    );
  } catch (err) {
    hideStatus();
    const message = err instanceof Error ? err.message : String(err);
    showResult('Compression Failed', message, null, true);
  } finally {
    state.processing = false;
    els.compressBtn.disabled = false;
  }
});

// Settings modal & Theme selection
function renderThemeControls(preference: ThemeMode): void {
  els.themeOptions.forEach((btn) => {
    const active = btn.dataset.themeValue === preference;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-checked', String(active));
  });
  els.themeDescription.textContent = themeManager.getDescription(preference);
}

themeManager.onChange((pref) => {
  renderThemeControls(pref);
});

function openSettingsModal(): void {
  els.settingsModal.style.display = 'flex';
}

function closeSettingsModal(): void {
  els.settingsModal.style.display = 'none';
}

els.settingsBtn.addEventListener('click', openSettingsModal);
els.settingsCloseBtn.addEventListener('click', closeSettingsModal);
els.settingsModal.addEventListener('click', (e) => {
  if (e.target === els.settingsModal) {
    closeSettingsModal();
  }
});
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && els.settingsModal.style.display !== 'none') {
    closeSettingsModal();
    return;
  }

  if (
    (e.metaKey || e.ctrlKey) &&
    !e.altKey &&
    e.key.toLowerCase() === 'v' &&
    !isEditableTarget(e.target)
  ) {
    e.preventDefault();
    void handleClipboardPaste('keydown');
  }
});

document.addEventListener('paste', (e) => {
  if (isEditableTarget(e.target)) return;
  e.preventDefault();
  void handleClipboardPaste('dom-paste');
});

type PasteSource = 'menu' | 'keydown' | 'dom-paste';
let pasteInFlight = false;
let lastPasteSource: PasteSource | null = null;
let lastPasteAt = 0;

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || target.isContentEditable;
}

async function handleClipboardPaste(source: PasteSource): Promise<void> {
  if (state.processing || els.settingsModal.style.display !== 'none') {
    return;
  }

  const now = Date.now();
  // Deduplicate cross-source triggers (e.g., native menu + keydown firing for a single Cmd+V)
  if (lastPasteSource && lastPasteSource !== source && now - lastPasteAt < 120) {
    return;
  }
  if (pasteInFlight) {
    return;
  }

  lastPasteSource = source;
  lastPasteAt = now;
  pasteInFlight = true;

  try {
    const rawEntries = await api.pasteFromClipboard();
    if (rawEntries.length === 0) {
      showToast('No image or file found in clipboard', 'info');
      return;
    }

    const entries = rawEntries.map((entry) => ({ ...entry, fromClipboard: true }));
    appendFiles(state.activeTab, entries);
    if (entries.length === 1) {
      showToast(`Pasted ${entries[0].name}`, 'success');
    } else {
      showToast(`Pasted ${entries.length} files from clipboard`, 'success');
    }
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    showToast(`Paste failed: ${message}`, 'error');
  } finally {
    pasteInFlight = false;
  }
}

els.themeOptions.forEach((btn) => {
  btn.addEventListener('click', async () => {
    const nextTheme = btn.dataset.themeValue as ThemeMode;
    themeManager.setPreference(nextTheme);
    try {
      await api.setSettings({ theme: nextTheme });
    } catch {
      // Keep UI responsive even if persistence fails
    }
  });
});

// Progress event listener
function handleProgress(data: ProgressEvent): void {
  if (data.stage === 'converting') {
    const cur = data.current ?? 1;
    const tot = data.total ?? 1;
    updateStatus(`Converting ${data.file ?? 'file'} (${cur}/${tot})...`, (cur / tot) * 50);
  } else if (data.stage === 'merging') {
    updateStatus('Merging PDFs...', 65);
  } else if (data.stage === 'compressing') {
    updateStatus('Compressing PDF...', 65);
  } else if (data.page) {
    updateStatus(`Processing page ${data.page}...`, 80);
  } else if (data.stage === 'done') {
    updateStatus('Finishing up...', 96);
  }
}

function setDropHighlight(active: boolean): void {
  const dropZone = state.activeTab === 'merge' ? els.mergeDropZone : els.compressDropZone;
  const fileList = state.activeTab === 'merge' ? els.mergeFileList : els.compressFileList;
  dropZone.classList.toggle('drag-over', active);
  fileList.classList.toggle('drag-over', active);
}

function renderEngineInfo(info: EngineInfo): void {
  if (info.gsAvailable && info.gsVersion) {
    els.engineInfo.textContent = `Rust + GS ${info.gsVersion}`;
    const source = info.gsBundled ? 'Bundled' : 'System';
    els.settingsEngineDetails.textContent = `Hybrid engine active — Pure Rust for format conversion & lossless merging; ${source} Ghostscript ${info.gsVersion} for PDF compression.`;
  } else {
    els.engineInfo.textContent = 'Rust Engine';
    els.settingsEngineDetails.textContent =
      'Pure-Rust engine active for format conversion, merging, and compression. Run "npm run setup" to bundle Ghostscript for maximum PDF compression ratios.';
  }
}

// Bootstrap application
async function init(): Promise<void> {
  const isMac = /mac/i.test(navigator.platform || navigator.userAgent);
  const shortcutLabel = isMac ? '⌘V' : 'Ctrl+V';
  els.pasteShortcutLabels.forEach((el) => {
    el.textContent = shortcutLabel;
  });

  try {
    const settings = await api.getSettings();
    themeManager.setPreference(settings.theme ?? 'system');
  } catch {
    themeManager.setPreference('system');
  }

  try {
    const info = await api.getEngineInfo();
    renderEngineInfo(info);
  } catch {
    els.engineInfo.textContent = 'Rust Engine';
  }

  await api.onOperationProgress(handleProgress);

  await api.onClipboardPaste(() => {
    void handleClipboardPaste('menu');
  });

  await api.onFileDrop(async (event) => {
    if (event.type === 'enter' || event.type === 'over') {
      setDropHighlight(true);
    } else if (event.type === 'leave') {
      setDropHighlight(false);
    } else if (event.type === 'drop') {
      setDropHighlight(false);
      if (event.paths.length > 0) {
        const entries = await api.inspectFiles(event.paths);
        appendFiles(state.activeTab, entries);
      }
    }
  });
}

void init();
