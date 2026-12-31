// Plays dist/index.html in Chromium, on a computer and on a phone, with the ROM in roms/sor1.zip. Makes sure that the
// player walks, that it is heard, that it goes fast enough, and that the other rounds and a game for two begin too, and that
// somebody can come in later. Needs Playwright.
// Usage: tools/build_web.sh && node tools/check_web.js [DIRECTORY for the pictures]
const { chromium, devices } = require('playwright');
const path = require('path');

const root = path.join(__dirname, '..');
const pictures = process.argv[2] ?? path.join(root, 'dumps');

async function check(browser, name, options) {
  const page = await browser.newPage(options);
  const wrong = [];
  page.on('console', (message) => wrong.push(message.text()));
  page.on('pageerror', (error) => wrong.push(error.message));
  await page.addInitScript(() => {
    const connect = AudioNode.prototype.connect;
    AudioNode.prototype.connect = function (to, ...rest) {
      if (to === this.context.destination) connect.call(this, window.ear = this.context.createAnalyser());
      return connect.call(this, to, ...rest);
    };
    const start = WebAssembly.instantiate;
    WebAssembly.instantiate = async (...all) => {
      const made = await start(...all);
      window.core = made.instance.exports;
      return made;
    };
  });
  await page.goto(`file://${root}/dist/index.html`);
  await page.setInputFiles('#file', { name: 'other.bin', mimeType: 'x/x', buffer: Buffer.alloc(100) });
  await page.waitForFunction(() => document.getElementById('error').textContent);
  await page.setInputFiles('#file', path.join(root, 'roms/sor1.zip'));
  await page.waitForFunction(() => !document.getElementById('begin').disabled);
  await page.click('#begin');
  await page.waitForTimeout(3000);
  const look = () => page.evaluate(() => document.getElementById('picture').toDataURL());
  const before = await look();
  if (options.hasTouch) {
    const { x, y, width, height } = await page.locator('#pad').boundingBox();
    await page.mouse.move(x + width * 0.9, y + height / 2);
    await page.mouse.down();
  } else await page.keyboard.down('ArrowRight');
  await page.waitForTimeout(3000);
  await page.screenshot({ path: path.join(pictures, `web-${name}.png`) });
  if (before === await look()) wrong.push('nobody walks');
  const [loud, speed] = await page.evaluate(() => {
    const heard = new Float32Array(2048);
    window.ear.getFloatTimeDomainData(heard);
    const start = performance.now();
    let steps = 0;
    for (; performance.now() - start < 1000; steps++) {
      window.core.step(8);
      window.core.play();
      window.core.play();
    }
    return [Math.max(...heard.map(Math.abs)), steps];
  });
  // Each round can be begun, and its picture is another one.
  const seen = [before];
  for (const round of [2, 3, 4, 5, 6, 7]) {
    await page.reload();
    await page.setInputFiles('#file', path.join(root, 'roms/sor1.zip'));
    await page.waitForFunction(() => !document.getElementById('begin').disabled);
    await page.locator(`input[name=round][value="${round - 1}"] + span`).click();
    await page.click('#begin');
    await page.waitForTimeout(3000);
    await page.screenshot({ path: path.join(pictures, `web-${name}-${round}.png`) });
    const now = await look();
    if (seen.includes(now) || !await page.isVisible('#game')) wrong.push(`round ${round} does not begin`);
    seen.push(now);
  }
  // With two players the second one has other keys.
  await page.reload();
  await page.setInputFiles('#file', path.join(root, 'roms/sor1.zip'));
  await page.waitForFunction(() => !document.getElementById('begin').disabled);
  await page.locator('input[name=second][value="1"] + span').click();
  await page.locator('input[name=character][value="1"] + span').click();
  if (await page.locator('input[name=second]:checked').inputValue() !== '255') wrong.push('both can be the same');
  await page.locator('input[name=second][value="2"] + span').click();
  await page.click('#begin');
  // They come one after another, and all is still when nobody does anything.
  await page.waitForTimeout(4000);
  await page.keyboard.down('KeyS');
  await page.waitForTimeout(1000);
  await page.keyboard.up('KeyS');
  await page.keyboard.down('KeyD');
  await page.waitForTimeout(700);
  await page.screenshot({ path: path.join(pictures, `web-${name}-two.png`) });
  if (seen.includes(await look()) || !await page.isVisible('#game')) wrong.push('two do not begin');
  // In a game for one, somebody else can come in later.
  await page.reload();
  await page.setInputFiles('#file', path.join(root, 'roms/sor1.zip'));
  await page.waitForFunction(() => !document.getElementById('begin').disabled);
  await page.click('#begin');
  await page.waitForTimeout(3500);
  if (await page.evaluate(() => window.core.two())) wrong.push('there are two already');
  await page.keyboard.down('Digit2');
  await page.waitForTimeout(1000);
  await page.keyboard.up('Digit2');
  await page.waitForTimeout(1500);
  await page.screenshot({ path: path.join(pictures, `web-${name}-joined.png`) });
  if (!await page.evaluate(() => window.core.two())) wrong.push('nobody else comes in');
  if (loud < 0.01) wrong.push('it is not heard');
  if (speed < 60) wrong.push('it is slow');
  console.log(`${name}: ${speed} steps in a second, where 30 are needed; ${wrong.join('; ') || 'all right'}`);
  await page.close();
  return wrong.length === 0;
}

(async () => {
  const browser = await chromium.launch({ args: ['--autoplay-policy=no-user-gesture-required'] });
  const computer = await check(browser, 'computer', { viewport: { width: 1000, height: 760 } });
  const phone = await check(browser, 'phone', devices['iPhone 13']);
  await browser.close();
  process.exit(computer && phone ? 0 : 1);
})();
