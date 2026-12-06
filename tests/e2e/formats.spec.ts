import { expect, test } from '@playwright/test';
import type { FileEntry } from '../../src/api';
import { emitNativeFileDrop, getRecordedCalls, installMockBridge } from './helpers';

const mixedEntries: Record<string, FileEntry> = {
  '/docs/report.pdf': {
    path: '/docs/report.pdf',
    name: 'report.pdf',
    size: 204_800,
    ext: '.pdf',
    format: 'pdf',
    category: 'pdf',
    label: 'PDF',
    supported: true,
  },
  '/docs/photo.heic': {
    path: '/docs/photo.heic',
    name: 'photo.heic',
    size: 1_250_000,
    ext: '.heic',
    format: 'apple-image',
    category: 'image',
    label: 'HEIC',
    supported: true,
  },
  '/docs/logo.svg': {
    path: '/docs/logo.svg',
    name: 'logo.svg',
    size: 4_096,
    ext: '.svg',
    format: 'svg',
    category: 'image',
    label: 'SVG',
    supported: true,
  },
  '/docs/proposal.docx': {
    path: '/docs/proposal.docx',
    name: 'proposal.docx',
    size: 88_000,
    ext: '.docx',
    format: 'docx',
    category: 'document',
    label: 'DOCX',
    supported: true,
  },
  '/docs/budget.xlsx': {
    path: '/docs/budget.xlsx',
    name: 'budget.xlsx',
    size: 62_000,
    ext: '.xlsx',
    format: 'xlsx',
    category: 'spreadsheet',
    label: 'XLSX',
    supported: true,
  },
  '/docs/slides.pptx': {
    path: '/docs/slides.pptx',
    name: 'slides.pptx',
    size: 440_000,
    ext: '.pptx',
    format: 'pptx',
    category: 'presentation',
    label: 'PPTX',
    supported: true,
  },
  '/docs/notes.md': {
    path: '/docs/notes.md',
    name: 'notes.md',
    size: 2_560,
    ext: '.md',
    format: 'markdown',
    category: 'text',
    label: 'MD',
    supported: true,
  },
  '/docs/Makefile': {
    path: '/docs/Makefile',
    name: 'Makefile',
    size: 900,
    ext: '',
    format: 'plain-text',
    category: 'text',
    label: 'TXT',
    supported: true,
  },
  '/docs/<script>alert(1)</script>.txt': {
    path: '/docs/<script>alert(1)</script>.txt',
    name: '<script>alert(1)</script>.txt',
    size: 512,
    ext: '.txt',
    format: 'plain-text',
    category: 'text',
    label: 'TXT',
    supported: true,
  },
  '/docs/unknown.bin': {
    path: '/docs/unknown.bin',
    name: 'unknown.bin',
    size: 9_999,
    ext: '.bin',
    format: 'unsupported',
    category: 'unknown',
    label: 'BIN',
    supported: false,
  },
};

test.describe('Universal Input Formats & Native Drag-and-Drop', () => {
  test('accepts all format categories via native drag-and-drop and renders badges safely', async ({ page }) => {
    await installMockBridge(page, {
      inspectMap: mixedEntries,
    });
    await page.goto('/');

    // Native drag enter highlights drop zone, leave removes highlight
    await emitNativeFileDrop(page, { type: 'enter' });
    await expect(page.getByTestId('compress-drop-zone')).toHaveClass(/drag-over/);
    await emitNativeFileDrop(page, { type: 'leave' });
    await expect(page.getByTestId('compress-drop-zone')).not.toHaveClass(/drag-over/);

    // Drop diverse file formats onto Compress tab
    const paths = Object.keys(mixedEntries);
    await emitNativeFileDrop(page, { type: 'drop', paths });

    await expect(page.getByTestId('compress-file-count')).toHaveText(`(${paths.length} files)`);

    // Verify category icon classes & labels
    await expect(page.getByTestId('compress-file-item-0').locator('.file-item-icon')).toHaveClass(/pdf/);
    await expect(page.getByTestId('compress-file-item-1').locator('.file-item-icon')).toHaveClass(/image/);
    await expect(page.getByTestId('compress-file-item-1').locator('.file-item-icon')).toHaveText('HEIC');
    await expect(page.getByTestId('compress-file-item-2').locator('.file-item-icon')).toHaveText('SVG');
    await expect(page.getByTestId('compress-file-item-3').locator('.file-item-icon')).toHaveClass(/document/);
    await expect(page.getByTestId('compress-file-item-4').locator('.file-item-icon')).toHaveClass(/spreadsheet/);
    await expect(page.getByTestId('compress-file-item-5').locator('.file-item-icon')).toHaveClass(/presentation/);
    await expect(page.getByTestId('compress-file-item-6').locator('.file-item-icon')).toHaveClass(/text/);
    await expect(page.getByTestId('compress-file-item-7').locator('.file-item-icon')).toHaveText('TXT');

    // Verify XSS filename is rendered as escaped text, never executed as HTML
    const xssItem = page.getByTestId('compress-file-item-8');
    await expect(xssItem.locator('.file-item-name')).toHaveText('<script>alert(1)</script>.txt');
    await expect(xssItem.locator('script')).toHaveCount(0);

    // Verify unrecognized binary file displays warning indicator
    const binItem = page.getByTestId('compress-file-item-9');
    await expect(binItem).toHaveClass(/unsupported/);
    await expect(binItem).toContainText('Unrecognized binary');
  });

  test('merges dropped multi-format files in the Merge tab', async ({ page }) => {
    await installMockBridge(page, {
      inspectMap: mixedEntries,
      savePath: '/Users/test/Downloads/all_formats.pdf',
      mergeResult: {
        outputPath: '/Users/test/Downloads/all_formats.pdf',
        outputSize: 1_100_000,
        pageCount: 9,
        engineUsed: 'rust',
      },
    });
    await page.goto('/');

    await page.getByTestId('tab-merge').click();

    const dropPaths = [
      '/docs/report.pdf',
      '/docs/photo.heic',
      '/docs/logo.svg',
      '/docs/proposal.docx',
      '/docs/budget.xlsx',
      '/docs/slides.pptx',
      '/docs/notes.md',
    ];
    await emitNativeFileDrop(page, { type: 'drop', paths: dropPaths });

    await expect(page.getByTestId('merge-file-count')).toHaveText('(7 files)');
    await page.getByTestId('merge-btn').click();

    await expect(page.getByTestId('result-title')).toHaveText('Merge Complete!');
    await expect(page.getByTestId('result-details')).toContainText('7 files merged (9 pages)');

    const calls = await getRecordedCalls(page);
    expect(calls.mergePdfs[0].files).toEqual(dropPaths);
  });
});
