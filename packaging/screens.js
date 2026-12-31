// Draw the README screens from a synthetic profile. Needs Playwright with
// Chromium, ImageMagick and a debug build of the command line.
//
//   cargo build -p cli && node packaging/screens.js
const {chromium} = require('playwright');
const {execFileSync} = require('child_process');
const fs = require('fs'), os = require('os'), path = require('path');
const root = path.join(__dirname, '..');
const read = f => fs.readFileSync(path.join(root, f));
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'agentsweep-screens-'));

function page(lang) {
  const home = path.join(temp, lang);
  execFileSync('python3', [path.join(root, 'packaging/demo_home.py'), home, '--lang', lang]);
  const env = {...process.env, AGENTSWEEP_HOME: home};
  delete env.AGENTSWEEP_DATA;
  const slug = home.replace(/[^A-Za-z0-9]/g, '-');
  const cli = (...a) => JSON.parse(execFileSync(path.join(root, 'target/debug/agentsweep'), [...a, '--json'], {env, maxBuffer: 1e9, stdio: ['ignore', 'pipe', 'ignore']}).toString().split(home).join('/home/ana').split(slug).join('-home-ana'));
  const scan = cli('scan');
  cli('clean', '--agent', 'cursor', '--yes');
  cli('clean', '--deleted-projects', '--yes');
  const held = cli('quarantine'), after = cli('scan');
  const state = {lang, home: '/home/ana', separator: '/', agents: cli('agents').map(a => [a.agent, a.name]),
    clients: [{id: 'claude-code', name: 'Claude Code', file: null, text: 'claude mcp add --scope user agentsweep -- agentsweep mcp'}]};
  let html = read('crates/desktop/ui/index.html').toString();
  for (const [k, v] of [['STYLE', read('crates/desktop/ui/style.css')], ['FONT', read('crates/desktop/ui/geologica.woff2').toString('base64')],
    ['STRINGS', read('crates/engine/src/strings.json')], ['STATE', JSON.stringify(state).replace(/</g, '\\u003c')], ['SCRIPT', read('crates/desktop/ui/app.js')]]) html = html.split(`/*${k}*/`).join(v);
  const file = path.join(temp, lang + '.html');
  fs.writeFileSync(file, html);
  return {file, scan, held, after};
}
(async () => {
  const browser = await chromium.launch();
  for (const lang of ['pt', 'en']) {
    const {file, scan, held, after} = page(lang);
    const p = await browser.newPage({viewport: {width: 1240, height: 780}, deviceScaleFactor: 2});
    p.on('pageerror', e => { throw e; });
    await p.addInitScript(d => { window.ipc = {postMessage: s => { const m = JSON.parse(s); setTimeout(() => app.answer({id: m.id, data: m.op === 'scan' ? d : null}), 5); }}; }, {scan, held});
    await p.goto('file://' + file);
    await p.waitForTimeout(1500);
    const shot = async name => {
      await p.mouse.move(700, 4);
      const png = path.join(temp, 'shot.png');
      await p.screenshot({path: png});
      execFileSync('convert', [png, '-strip', '-colors', '200', `PNG8:${path.join(root, 'docs/images', `${name}-${lang}.png`)}`]);
    };
    await shot('all');
    await p.click('.stratum >> nth=1');
    await p.click('.what >> nth=1');
    await p.click('input[type=checkbox] >> nth=1');
    await shot('project');
    await p.click('[data-do=unpick]');
    await p.click('[data-project=all]');
    await p.fill('#query', lang === 'pt' ? 'prototipo' : 'prototype');
    await shot('deleted');
    await p.fill('#query', '');
    await p.click('[data-do=connect]');
    await p.evaluate(() => document.activeElement.blur());
    await shot('connect');
    await p.keyboard.press('Escape');
    await p.evaluate(s => app.state.scan = s, after);
    await p.click('[data-do=held]');
    await shot('quarantine');
    await p.close();
  }
  await browser.close();
  fs.rmSync(temp, {recursive: true, force: true});
})();
