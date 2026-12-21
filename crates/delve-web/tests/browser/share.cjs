// The installed app's share target and Chrome's install check (tests/browser.rs runs this).
//   node share.cjs ORIGIN PAIRING_LINK_FILE CHROMIUM PROFILE_DIR
// Prints one JSON line of what it saw. Headless; touches no window.
const fs = require('fs');
const { chromium } = require('playwright');

(async () => {
  const [origin, linkFile, executablePath, profile] = process.argv.slice(2);
  const link = fs.readFileSync(linkFile, 'utf8').trim();
  // A persistent profile: Chrome won't install from an incognito-like context.
  const context = await chromium.launchPersistentContext(profile, { executablePath, headless: true, viewport: { width: 390, height: 844 } });
  const result = {};
  try {
    const page = context.pages()[0] || await context.newPage();
    await page.goto(link);
    await page.goto(origin + '/');
    // The worker takes over, then Chrome's own install check.
    result.worker = await page.evaluate(async () => {
      const reg = await navigator.serviceWorker.ready;
      return reg.active ? reg.active.scriptURL : null;
    });
    await page.reload();
    const cdp = await context.newCDPSession(page);
    const manifest = await cdp.send('Page.getAppManifest');
    result.manifestErrors = manifest.errors.map((e) => e.message);
    const install = await cdp.send('Page.getInstallabilityErrors');
    result.installErrors = install.installabilityErrors.map((e) => e.errorId);

    // The last capture went under another page; a share still goes to the Inbox.
    await page.evaluate(() => localStorage.setItem('delve-web.capture.parent', JSON.stringify({ id: 'luis-alvarez', title: 'Luis Alvarez' })));
    // X's Share: the post's words and link arrive as the share target's
    // query; its title is also inside its text, so it's said once.
    await page.goto(origin + '/capture?share_title=' + encodeURIComponent('Worth a look') + '&share_text=' + encodeURIComponent('Worth a look https://x.com/someone/status/1') + '&share_url=');
    result.boxAfterShare = await page.locator('#note').inputValue();
    result.parentAfterShare = await page.locator('#parent-name').textContent();
    result.addressAfterShare = new URL(page.url()).search;
    // A reload doesn't paste it twice.
    await page.reload();
    result.boxAfterReload = await page.locator('#note').inputValue();
    // A second share joins what's already in the box; nothing is lost.
    await page.goto(origin + '/capture?share_title=' + encodeURIComponent('An article') + '&share_url=' + encodeURIComponent('https://example.org/a'));
    result.boxAfterSecondShare = await page.locator('#note').inputValue();
  } catch (e) {
    result.error = String(e);
  } finally {
    await context.close();
  }
  console.log(JSON.stringify(result));
  process.exit(result.error ? 1 : 0);
})();
