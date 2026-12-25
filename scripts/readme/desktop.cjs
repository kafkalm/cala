const { _electron } = require('../../crates/cala-core/browser/node_modules/playwright-core');
const fs = require('node:fs'),
  path = require('node:path');
const electron = require('../../desktop/node_modules/electron');

async function addFeedback({ api, project, t, until }) {
  const root = 'projects/' + project,
    radar = root + '/radar';
  await api(root, { default_model: 'radar-codex' }, 'PATCH');
  const reports = [
    [t('应用内反馈', 'Support inbox'), t('保存草稿后闪退', 'Sign-in fails after switching projects.')],
    [
      t('用户群', 'Community'),
      t('切换项目后再点保存草稿，应用就闪退了。', 'When I switch projects I can’t log back in.'),
    ],
  ];
  for (const [i, [target, text]] of reports.entries()) {
    const { id } = await api(radar + '/sources', { kind: 'push', target });
    await api(radar + '/sources/' + id + '/messages', { external_id: 'report-' + i, text });
    await until(async () => (await api(radar)).findings.some((f) => f.evidence_count === i + 1));
  }
}

module.exports = async function captureDesktop(options) {
  const { tmp, dir, lang, base, token, t, themes } = options;
  const profile = path.join(dir, 'profile');
  fs.mkdirSync(profile);
  fs.writeFileSync(path.join(profile, 'setup-complete-v1'), '');
  const app = await _electron.launch({
    executablePath: electron,
    args: [path.resolve('desktop'), '--force-device-scale-factor=2', '--user-data-dir=' + profile],
    env: { ...process.env, CALA_URL: base, CALA_TOKEN: token },
  });
  try {
    const page = await app.firstWindow();
    page.setDefaultTimeout(10000);
    await page.waitForLoadState('domcontentloaded');
    const resize = (w, h) =>
      app.evaluate(
        ({ BrowserWindow }, size) => BrowserWindow.getAllWindows()[0].setContentSize(...size),
        [w, h],
      );
    const one = (sel) => page.locator(sel).first();
    const file = (theme, feature = '') =>
      path.join(tmp, lang + '-' + theme + (feature ? '-' + feature : '') + '.png');
    async function open(theme) {
      await page.evaluate(
        ({ lang, theme }) => {
          localStorage.setItem('cala.workspace.locale', lang);
          localStorage.setItem('cala.workspace.theme', theme);
        },
        { lang, theme },
      );
      await page.reload();
      await one('.board-new-topic:visible').waitFor();
      await page.mouse.move(6, 3);
    }
    async function shot(name, element) {
      await page.mouse.move(6, 3);
      await page.waitForTimeout(400);
      await element.screenshot({ path: name, animations: 'disabled' });
    }
    await resize(1320, 738);
    for (const theme of themes) {
      await open(theme);
      await page.locator('.race-cell').nth(4).waitFor();
      await page.locator('.execution-card [data-extension=git]:visible').nth(1).waitFor();
      await page.getByText(t('垂直布局', 'Stacked view'), { exact: true }).first().waitFor();
      await shot(file(theme), page);
      const toggle = one('.session-team .session-toggle');
      if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
      for (const [label, key] of [
        ['team', '.session-team'],
        ['race', '.race-grid'],
      ]) {
        const card = page
          .locator('.execution-card')
          .filter({ has: page.locator(key) })
          .first();
        await shot(file(theme, label), card);
      }
      await one('.notification-trigger').click();
      await page.locator('.merge-list .merge-row:visible').nth(1).waitFor();
      await shot(file(theme, 'merge'), one('.merge-list:visible'));
      await page.keyboard.press('Escape');
      await one('.bot-trigger').click();
      const input = one('.bot-compose textarea');
      await input.fill(
        t(
          '每周五把 Checkout 里还没合入的改动整理成一份清单。',
          'Every Friday, list the Checkout changes still waiting to merge.',
        ),
      );
      await input.blur();
      await one('.bot-hello').waitFor();
      await page.waitForTimeout(600);
      // Keep the greeting and the draft. The composer can move with the window.
      const hello = await one('.bot-hello').boundingBox(),
        compose = await one('.bot-compose').boundingBox();
      const x = Math.floor(compose.x - 12),
        y = Math.floor(hello.y - 15);
      await page.screenshot({
        clip: {
          x,
          y,
          width: Math.ceil(compose.width + 24),
          height: Math.ceil(compose.y + compose.height - y + 15),
        },
        animations: 'disabled',
        path: file(theme, 'bot'),
      });
      await page.keyboard.press('Escape');
      if (await one('.bot-sheet').isVisible()) await one('.bot-trigger').click();
      await one('.bot-sheet').waitFor({ state: 'hidden' });
    }
    // Populate Radar last so no pending finding changes the main board.
    await addFeedback(options);
    await resize(1260, 752);
    for (const theme of themes) {
      await open(theme);
      await page
        .locator('.project-name')
        .filter({ hasText: /^Cala$/ })
        .first()
        .click();
      await one('.board-radar:visible').click();
      await one('.radar-issue:visible').click();
      const detail = one('.radar-detail:visible');
      await detail
        .getByText(t('保存草稿后闪退', 'Sign-in fails after switching projects.'), { exact: true })
        .last()
        .waitFor();
      await shot(file(theme, 'radar'), detail);
    }
  } finally {
    await app.close();
  }
};
