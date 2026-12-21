// The capture box under a real IME commit (tests/browser.rs runs this).
//   node capture-ime.cjs ORIGIN PAIRING_LINK_FILE CHROMIUM
// Prints one JSON line of what it saw. Headless; touches no window.
const fs = require('fs');
const { chromium } = require('playwright');

(async () => {
  const [origin, linkFile, executablePath] = process.argv.slice(2);
  const link = fs.readFileSync(linkFile, 'utf8').trim();
  const browser = await chromium.launch({ executablePath, headless: true });
  const result = {};
  try {
    const context = await browser.newContext({ viewport: { width: 390, height: 844 } });
    const page = await context.newPage();
    let sends = 0;
    page.on('request', (r) => { if (r.method() === 'POST' && r.url().endsWith('/api/capture')) sends += 1; });
    await page.goto(link);
    await page.goto(origin + '/capture');
    const box = page.locator('#note');
    await box.click();
    const cdp = await context.newCDPSession(page);
    // Gboard's voice typing: the words arrive as a composition...
    await cdp.send('Input.imeSetComposition', { text: 'Ammonites went', selectionStart: 14, selectionEnd: 14 });
    // ...and an Enter in the middle of it must not send.
    await cdp.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 229, nativeVirtualKeyCode: 229 });
    await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 229, nativeVirtualKeyCode: 229 });
    await page.waitForTimeout(300);
    result.sentMidComposition = sends;
    // The commit: compositionend with the final words.
    await cdp.send('Input.insertText', { text: 'Ammonites went too' });
    await page.waitForTimeout(300);
    result.draftAfterCommit = await page.evaluate(() => {
      try { return localStorage.getItem('delve-web.capture.note'); } catch (e) { return 'storage failed: ' + e; }
    });
    await page.reload();
    result.draftAfterReload = await box.inputValue();
    await box.focus();
    await page.keyboard.press('End');
    // Enter is a new line, on a phone keyboard as anywhere: it doesn't send.
    await page.keyboard.press('Enter');
    await page.waitForTimeout(300);
    result.sentAfterEnter = sends;
    result.draftAfterEnter = await box.inputValue();
    // Ctrl+Enter (a hardware keyboard) saves, as the Save button does.
    const saved = page.waitForResponse((r) => r.url().endsWith('/api/capture'));
    await page.keyboard.press('Control+Enter');
    await saved;
    await page.waitForTimeout(300);
    result.sentAfterCtrlEnter = sends;
    result.draftAfterSave = await box.inputValue();
    // Link it here writes only the link: the rest of the note stays.
    await box.fill('Luis Alvarez\nHe found the iridium layer');
    await page.click('#save');
    await page.waitForSelector('#offer:not([hidden])');
    await page.click('#offer-link');
    await page.waitForSelector('#said.ok');
    result.draftAfterLink = await box.inputValue();
  } catch (e) {
    result.error = String(e);
  } finally {
    await browser.close();
  }
  console.log(JSON.stringify(result));
  process.exit(result.error ? 1 : 0);
})();
