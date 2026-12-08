import { expect, test } from '@playwright/test';
import type { FileEntry } from '../../src/api';
import { getRecordedCalls, installMockBridge } from './helpers';

const samplePdf1: FileEntry = {
  path: '/tmp/chapter1.pdf',
  name: 'chapter1.pdf',
  size: 1_500_000,
  ext: '.pdf',
  format: 'pdf',
  category: 'pdf',
  label: 'PDF',
  supported: true,
};

const samplePdf2: FileEntry = {
  path: '/tmp/chapter2.pdf',
  name: 'chapter2.pdf',
  size: 750_000,
  ext: '.pdf',
  format: 'pdf',
  category: 'pdf',
  label: 'PDF',
  supported: true,
};

const samplePng: FileEntry = {
  path: '/tmp/diagram.png',
  name: 'diagram.png',
  size: 320_000,
  ext: '.png',
  format: 'png',
  category: 'image',
  label: 'PNG',
  supported: true,
};

test.describe('Core PackPDF Workflows (Compress, Merge, Reorder, Progress, Errors)', () => {
  test('displays hybrid engine badge and settings details', async ({ page }) => {
    await installMockBridge(page, {
      engineInfo: {
        gsAvailable: true,
        gsVersion: '10.08.0',
        gsPath: '/Resources/bin/gs',
        gsBundled: true,
        rustEngine: true,
      },
    });
    await page.goto('/');

    await expect(page.getByTestId('engine-info')).toHaveText('Rust + GS 10.08.0');

    await page.getByTestId('settings-btn').click();
    await expect(page.getByTestId('settings-engine-details')).toContainText(
      'Bundled Ghostscript 10.08.0'
    );
  });

  test('displays pure-Rust fallback engine badge when Ghostscript is absent', async ({ page }) => {
    await installMockBridge(page, {
      engineInfo: {
        gsAvailable: false,
        gsVersion: null,
        gsPath: null,
        gsBundled: false,
        rustEngine: true,
      },
    });
    await page.goto('/');

    await expect(page.getByTestId('engine-info')).toHaveText('Rust Engine');
    await page.getByTestId('settings-btn').click();
    await expect(page.getByTestId('settings-engine-details')).toContainText(
      'Pure-Rust engine active'
    );
  });

  test('compress workflow: select files, choose quality, stream progress, show result & reveal in Finder', async ({ page }) => {
    await installMockBridge(page, {
      selectFilesQueue: [[samplePdf1], [samplePng]],
      savePath: '/Users/test/Downloads/my_compressed.pdf',
      progressSteps: [
        { stage: 'converting', current: 1, total: 2, file: 'chapter1.pdf' },
        { stage: 'compressing', total: 2 },
        { stage: 'processing', page: 2 },
        { stage: 'done' },
      ],
      compressResult: {
        outputPath: '/Users/test/Downloads/my_compressed.pdf',
        outputSize: 450_000,
        originalSize: 1_820_000,
        ratio: 75.3,
        pageCount: 4,
        engineUsed: 'ghostscript',
      },
    });
    await page.goto('/');

    // Select first file, then Add More
    await page.getByTestId('compress-select-btn').click();
    await expect(page.getByTestId('compress-file-count')).toHaveText('(1 file)');

    await page.getByTestId('compress-add-more-btn').click();
    await expect(page.getByTestId('compress-file-count')).toHaveText('(2 files)');

    // Choose Maximum (72 DPI / screen) compression
    await page.getByTestId('quality-screen').click();
    await expect(page.getByTestId('quality-screen')).toHaveClass(/active/);

    // Run compression
    await page.getByTestId('compress-btn').click();

    await expect(page.getByTestId('result-panel')).toBeVisible();
    await expect(page.getByTestId('result-title')).toHaveText('Compression Complete!');
    await expect(page.getByTestId('result-details')).toContainText('Reduced by 75.3%');
    await expect(page.getByTestId('result-details')).toContainText('4 pages');

    // Click Show in Finder
    await page.getByTestId('result-open-btn').click();

    const calls = await getRecordedCalls(page);
    expect(calls.compressPdf).toEqual([
      {
        files: ['/tmp/chapter1.pdf', '/tmp/diagram.png'],
        outputPath: '/Users/test/Downloads/my_compressed.pdf',
        quality: 'screen',
      },
    ]);
    expect(calls.revealInFinder).toEqual(['/Users/test/Downloads/my_compressed.pdf']);
  });

  test('merge workflow: validates >= 2 files, supports drag-reorder, and merges in updated order', async ({ page }) => {
    await installMockBridge(page, {
      selectFilesQueue: [[samplePdf1], [samplePdf2, samplePng]],
      savePath: '/Users/test/Downloads/final_merged.pdf',
      mergeResult: {
        outputPath: '/Users/test/Downloads/final_merged.pdf',
        outputSize: 2_400_000,
        pageCount: 5,
        engineUsed: 'rust',
      },
    });
    await page.goto('/');

    // Switch to Merge tab
    await page.getByTestId('tab-merge').click();
    await expect(page.getByTestId('panel-merge')).toBeVisible();

    // Add 1 file and attempt merge -> shows validation error
    await page.getByTestId('merge-select-btn').click();
    await page.getByTestId('merge-btn').click();
    await expect(page.getByTestId('result-panel')).toHaveClass(/error/);
    await expect(page.getByTestId('result-title')).toHaveText('Need at least 2 files');

    // Add 2 more files -> now [chapter1.pdf, chapter2.pdf, diagram.png]
    await page.getByTestId('merge-add-more-btn').click();
    await expect(page.getByTestId('merge-file-count')).toHaveText('(3 files)');

    // Drag item 2 (diagram.png) onto item 0 (chapter1.pdf) -> [diagram.png, chapter1.pdf, chapter2.pdf]
    await page.getByTestId('merge-file-item-2').dragTo(page.getByTestId('merge-file-item-0'));

    await expect(page.getByTestId('merge-file-item-0')).toContainText('diagram.png');
    await expect(page.getByTestId('merge-file-item-1')).toContainText('chapter1.pdf');
    await expect(page.getByTestId('merge-file-item-2')).toContainText('chapter2.pdf');

    // Remove middle item (chapter1.pdf) -> [diagram.png, chapter2.pdf]
    await page.getByTestId('merge-remove-1').click();
    await expect(page.getByTestId('merge-file-count')).toHaveText('(2 files)');

    // Execute merge
    await page.getByTestId('merge-btn').click();
    await expect(page.getByTestId('result-title')).toHaveText('Merge Complete!');
    await expect(page.getByTestId('result-details')).toContainText('2 files merged (5 pages)');

    const calls = await getRecordedCalls(page);
    expect(calls.mergePdfs).toEqual([
      {
        files: ['/tmp/diagram.png', '/tmp/chapter2.pdf'],
        outputPath: '/Users/test/Downloads/final_merged.pdf',
      },
    ]);
  });

  test('handles save dialog cancellation, clear all, tab reset, and backend errors cleanly', async ({ page }) => {
    await installMockBridge(page, {
      selectFilesQueue: [[samplePdf1, samplePdf2]],
      savePath: null, // User cancels save dialog
    });
    await page.goto('/');

    await page.getByTestId('compress-select-btn').click();
    await page.getByTestId('compress-btn').click();

    await expect(page.getByTestId('status-bar')).toBeHidden();
    await expect(page.getByTestId('result-panel')).toBeHidden();

    // Clear all returns to drop zone
    await page.getByTestId('compress-clear-btn').click();
    await expect(page.getByTestId('compress-drop-zone')).toBeVisible();
    await expect(page.getByTestId('compress-file-list-container')).toBeHidden();
  });

  test('displays backend error message cleanly on failure and resets when switching tabs', async ({ page }) => {
    await installMockBridge(page, {
      selectFilesQueue: [[samplePdf1]],
      compressError: 'Unsupported binary file: video.mp4',
    });
    await page.goto('/');

    await page.getByTestId('compress-select-btn').click();
    await page.getByTestId('compress-btn').click();

    await expect(page.getByTestId('result-panel')).toBeVisible();
    await expect(page.getByTestId('result-panel')).toHaveClass(/error/);
    await expect(page.getByTestId('result-title')).toHaveText('Compression Failed');
    await expect(page.getByTestId('result-details')).toContainText('Unsupported binary file: video.mp4');
    await expect(page.getByTestId('result-open-btn')).toBeHidden();

    // Switching tab clears previous result banner
    await page.getByTestId('tab-merge').click();
    await expect(page.getByTestId('result-panel')).toBeHidden();
  });

  test('defaults compress save dialog to source directory and <filename>_compressed.pdf', async ({ page }) => {
    const pdfInDocs: FileEntry = {
      path: '/Users/alice/Documents/quarterly report.pdf',
      name: 'quarterly report.pdf',
      size: 900_000,
      ext: '.pdf',
      format: 'pdf',
      category: 'pdf',
      label: 'PDF',
      supported: true,
    };
    const multiDotDocx: FileEntry = {
      path: '/Users/alice/Work/v2.1.summary.docx',
      name: 'v2.1.summary.docx',
      size: 120_000,
      ext: '.docx',
      format: 'docx',
      category: 'document',
      label: 'DOCX',
      supported: true,
    };
    const extensionlessFile: FileEntry = {
      path: '/Users/alice/Project/Makefile',
      name: 'Makefile',
      size: 4_096,
      ext: '',
      format: 'plain-text',
      category: 'text',
      label: 'TXT',
      supported: true,
    };

    await installMockBridge(page, {
      selectFilesQueue: [[pdfInDocs], [multiDotDocx], [extensionlessFile]],
    });
    await page.goto('/');

    // 1. Standard PDF -> same folder, "<stem>_compressed.pdf"
    await page.getByTestId('compress-select-btn').click();
    await page.getByTestId('compress-btn').click();
    await expect(page.getByTestId('result-title')).toHaveText('Compression Complete!');

    // 2. Multi-dot non-PDF file -> preserves earlier dots in stem
    await page.getByTestId('compress-clear-btn').click();
    await page.getByTestId('compress-select-btn').click();
    await page.getByTestId('compress-btn').click();
    await expect(page.getByTestId('result-title')).toHaveText('Compression Complete!');

    // 3. Extensionless file -> "<name>_compressed.pdf"
    await page.getByTestId('compress-clear-btn').click();
    await page.getByTestId('compress-select-btn').click();
    await page.getByTestId('compress-btn').click();
    await expect(page.getByTestId('result-title')).toHaveText('Compression Complete!');

    const calls = await getRecordedCalls(page);
    expect(calls.chooseSavePath).toEqual([
      {
        title: 'Save Compressed PDF',
        defaultFileName: 'quarterly report_compressed.pdf',
        defaultDir: '/Users/alice/Documents',
      },
      {
        title: 'Save Compressed PDF',
        defaultFileName: 'v2.1.summary_compressed.pdf',
        defaultDir: '/Users/alice/Work',
      },
      {
        title: 'Save Compressed PDF',
        defaultFileName: 'Makefile_compressed.pdf',
        defaultDir: '/Users/alice/Project',
      },
    ]);
    expect(calls.compressPdf.map((c) => c.outputPath)).toEqual([
      '/Users/alice/Documents/quarterly report_compressed.pdf',
      '/Users/alice/Work/v2.1.summary_compressed.pdf',
      '/Users/alice/Project/Makefile_compressed.pdf',
    ]);
  });
});
