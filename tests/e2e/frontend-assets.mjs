import assert from 'node:assert/strict';
import { gzipSync } from 'node:zlib';

export async function initialFrontend(page) {
  // Snapshot before fetching bodies. Tauri serves embedded assets without HTTP gzip.
  const resources = await page.evaluate(async () => {
    const urls = [...new Set([
      location.href,
      ...performance.getEntriesByType('resource').map((entry) => entry.name),
    ])].filter((name) => new URL(name).origin === location.origin);
    return Promise.all(urls.map(async (url) => {
      const response = await fetch(url);
      if (!response.ok) throw new Error(`Failed to read initial asset ${url}: ${response.status}`);
      const asset = new URL(url).pathname;
      const bytes = new Uint8Array(await response.arrayBuffer());
      let binary = '';
      for (let i = 0; i < bytes.length; i += 8192) {
        binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
      }
      return { asset, data: btoa(binary) };
    }));
  });
  const assets = resources.map(({ asset, data }) => ({
    asset, gzipBytes: gzipSync(Buffer.from(data, 'base64')).length,
  }));
  const scripts = assets.filter(({ asset }) => /\.[cm]?js$/.test(asset));
  assert(scripts.length > 0, 'Expected embedded production JS in the initial asset set');
  const total = (entries) => entries.reduce((sum, asset) => sum + asset.gzipBytes, 0);
  return { gzipBytes: total(assets), jsGzipBytes: total(scripts), assets };
}
