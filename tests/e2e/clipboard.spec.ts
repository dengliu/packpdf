import { expect, test } from '@playwright/test';
import type { FileEntry } from '../../src/api';
import { emitNativeMenuPaste, getRecordedCalls, installMockBridge } from './helpers';

const pastedPhoto1: FileEntry = {
  path: '/tmp/packpdf-clipboard/clipboard-image-1.png',
  name: 'clipboard-image-1.png',
  size: 245_000,
  ext: '.png',
  format: 'png',
  category: 'image',
  label: 'PNG',
  supported: true,
  fromClipboard: true,
};

const pastedPhoto2: FileEntry = {
  path: '/tmp/packpdf-clipboard/clipboard-image-2.jpg',
  name: 'clipboard-image-2.jpg',
  size: 180_000,
  ext: '.jpg',
  format: 'jpeg',
  category: 'image',
  label: 'JPG',
  supported: true,
};

const finderCopiedPdf: FileEntry = {
  path: '/Users/test/Documents/receipt.pdf',
  name: 'receipt.pdf',
  size: 92_000,
  ext: '.pdf',
  format: 'pdf',
  category: 'pdf',
  label: 'PDF',
  supported: true,
};

test.describe('Clipboard Paste (Cmd+V / Ctrl+V / Edit -> Paste)', () => {
  test('pastes a photo via Cmd+V on Compress tab drop zone and compresses it', async ({ page }) => {
    await installMockBridge(page, {
      pasteQueue: [[pastedPhoto1]],
      savePath: '/Users/test/Downloads/pasted_compressed.pdf',
      compressResult: {
        outputPath: '/Users/test/Downloads/pasted_compressed.pdf',
        outputSize: 80_000,
        originalSize: 245_000,
        ratio: 67.3,
        pageCount: 1,
        engineUsed: 'ghostscript',
      },
    });
    await page.goto('/');

    // Drop zone hints at paste shortcut
    await expect(page.getByTestId('compress-drop-zone')).toContainText('paste');

    // Press Cmd+V
    await page.keyboard.press('Meta+v');

    await expect(page.getByTestId('compress-file-list-container')).toBeVisible();
    await expect(page.getByTestId('compress-file-count')).toHaveText('(1 file)');
    await expect(page.getByTestId('compress-file-item-0')).toContainText('clipboard-image-1.png');
    await expect(page.getByTestId('compress-file-item-0').locator('.file-item-icon')).toHaveText('PNG');
    await expect(page.getByTestId('toast-banner')).toHaveText('Pasted clipboard-image-1.png');

    // Compress the pasted photo
    await page.getByTestId('compress-btn').click();
    await expect(page.getByTestId('result-title')).toHaveText('Compression Complete!');

    const calls = await getRecordedCalls(page);
    expect(calls.pasteCount).toBe(1);
    expect(calls.chooseSavePath[0]).toEqual({
      title: 'Save Compressed PDF',
      defaultFileName: 'clipboard-image-1_compressed.pdf',
      defaultDir: undefined,
    });
    expect(calls.compressPdf[0].files).toEqual([pastedPhoto1.path]);
  });

  test('appends multiple pasted photos sequentially on Merge tab and merges them', async ({ page }) => {
    await installMockBridge(page, {
      pasteQueue: [[pastedPhoto1], [pastedPhoto2]],
      savePath: '/Users/test/Downloads/pasted_merged.pdf',
      mergeResult: {
        outputPath: '/Users/test/Downloads/pasted_merged.pdf',
        outputSize: 410_000,
        pageCount: 2,
        engineUsed: 'rust',
      },
    });
    await page.goto('/');

    await page.getByTestId('tab-merge').click();

    await page.keyboard.press('Control+v');
    await expect(page.getByTestId('merge-file-count')).toHaveText('(1 file)');
    await expect(page.getByTestId('toast-banner')).toHaveText('Pasted clipboard-image-1.png');

    await page.keyboard.press('Control+v');
    await expect(page.getByTestId('merge-file-count')).toHaveText('(2 files)');
    await expect(page.getByTestId('merge-file-item-1')).toContainText('clipboard-image-2.jpg');
    await expect(page.getByTestId('toast-banner')).toHaveText('Pasted clipboard-image-2.jpg');

    await page.getByTestId('merge-btn').click();
    await expect(page.getByTestId('result-title')).toHaveText('Merge Complete!');

    const calls = await getRecordedCalls(page);
    expect(calls.pasteCount).toBe(2);
    expect(calls.mergePdfs[0].files).toEqual([pastedPhoto1.path, pastedPhoto2.path]);
  });

  test('handles native macOS Edit -> Paste menu event and pastes Finder-copied files without double pasting', async ({ page }) => {
    await installMockBridge(page, {
      pasteQueue: [[pastedPhoto1, finderCopiedPdf], [pastedPhoto2]],
    });
    await page.goto('/');

    // Simulate macOS native menu Paste event + immediate racing keydown for the same Cmd+V
    await emitNativeMenuPaste(page);
    await page.keyboard.press('Meta+v');

    await expect(page.getByTestId('compress-file-count')).toHaveText('(2 files)');
    await expect(page.getByTestId('compress-file-item-0')).toContainText('clipboard-image-1.png');
    await expect(page.getByTestId('compress-file-item-1')).toContainText('receipt.pdf');
    await expect(page.getByTestId('toast-banner')).toHaveText('Pasted 2 files from clipboard');

    const calls = await getRecordedCalls(page);
    expect(calls.pasteCount).toBe(1);
  });

  test('shows non-destructive toast when clipboard is empty or has no image/file', async ({ page }) => {
    await installMockBridge(page, {
      selectFilesQueue: [[finderCopiedPdf]],
      pasteQueue: [[]],
    });
    await page.goto('/');

    await page.getByTestId('compress-select-btn').click();
    await expect(page.getByTestId('compress-file-count')).toHaveText('(1 file)');

    await page.keyboard.press('Meta+v');

    await expect(page.getByTestId('toast-banner')).toHaveText('No image or file found in clipboard');
    // Existing file list must remain intact
    await expect(page.getByTestId('compress-file-count')).toHaveText('(1 file)');
  });

  test('ignores Cmd+V while Settings modal is open', async ({ page }) => {
    await installMockBridge(page, {
      pasteQueue: [[pastedPhoto1]],
    });
    await page.goto('/');

    await page.getByTestId('settings-btn').click();
    await expect(page.getByTestId('settings-modal')).toBeVisible();

    await page.keyboard.press('Meta+v');
    await emitNativeMenuPaste(page);

    const calls = await getRecordedCalls(page);
    expect(calls.pasteCount).toBe(0);
    await expect(page.getByTestId('compress-drop-zone')).toBeVisible();
  });

  test('defaults compressed output to ~/Downloads for Finder-copied clipboard files and mixed lists with clipboard primary', async ({ page }) => {
    const regularFile: FileEntry = {
      path: '/Users/alice/Work/appendix.pdf',
      name: 'appendix.pdf',
      size: 64_000,
      ext: '.pdf',
      format: 'pdf',
      category: 'pdf',
      label: 'PDF',
      supported: true,
    };

    await installMockBridge(page, {
      pasteQueue: [[finderCopiedPdf]],
      selectFilesQueue: [[regularFile]],
    });
    await page.goto('/');

    // Paste a Finder-copied file via Cmd+V, then add a regular file from /Users/alice/Work
    await page.keyboard.press('Meta+v');
    await expect(page.getByTestId('compress-file-count')).toHaveText('(1 file)');

    await page.getByTestId('compress-add-more-btn').click();
    await expect(page.getByTestId('compress-file-count')).toHaveText('(2 files)');

    // Compress -> primary file is from clipboard, so defaultDir is undefined (resolves to ~/Downloads)
    await page.getByTestId('compress-btn').click();
    await expect(page.getByTestId('result-title')).toHaveText('Compression Complete!');

    const calls = await getRecordedCalls(page);
    expect(calls.chooseSavePath[0]).toEqual({
      title: 'Save Compressed PDF',
      defaultFileName: 'receipt_compressed.pdf',
      defaultDir: undefined,
    });
    expect(calls.compressPdf[0].outputPath).toBe('/Users/test/Downloads/receipt_compressed.pdf');
  });
});
