// Rasterise square SVGs to transparent PNGs with Playwright (used by brand.py and launcher.py when rsvg-convert is absent).
// Usage: node rasterize.js jobs.json    where jobs.json is [{"svg": "/abs/in.svg", "size": 48, "out": "/abs/out.png"}, ...]
const fs = require('fs');

function load() {
  for (const name of ['playwright', '/opt/node-tools/node_modules/playwright']) {
    try {
      return require(name);
    } catch (e) {
      // try the next location
    }
  }
  throw new Error('Playwright is not installed: install rsvg-convert or Playwright to rasterise the brand SVGs');
}

(async () => {
  const jobs = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
  const browser = await load().chromium.launch();
  const page = await browser.newPage();
  for (const { svg, size, out } of jobs) {
    const uri = 'data:image/svg+xml;base64,' + fs.readFileSync(svg).toString('base64');
    await page.setViewportSize({ width: size, height: size });
    await page.setContent(
      `<html><body style="margin:0;background:transparent"><img id="i" width="${size}" height="${size}" src="${uri}" style="display:block"></body></html>`
    );
    await page.waitForFunction(() => document.getElementById('i').complete);
    await page.screenshot({ path: out, omitBackground: true, clip: { x: 0, y: 0, width: size, height: size } });
  }
  await browser.close();
})();
