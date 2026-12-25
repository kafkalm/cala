const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

module.exports = function captureIOS({ tmp, dir, lang, base, themes, t }) {
  const sim = (...args) => execFileSync('xcrun', ['simctl', ...args], { encoding: 'utf8' }).trim();
  const id = sim(
    'create',
    'Cala README ' + lang,
    'com.apple.CoreSimulator.SimDeviceType.iPhone-16-Pro',
    process.env.CALA_README_RUNTIME || 'com.apple.CoreSimulator.SimRuntime.iOS-18-3',
  );
  try {
    sim('boot', id);
    sim('bootstatus', id, '-b');
    sim(
      'status_bar',
      id,
      'override',
      '--time',
      '09:41',
      '--batteryState',
      'charged',
      '--batteryLevel',
      '100',
      '--wifiBars',
      '3',
      '--cellularBars',
      '4',
    );
    sim('ui', id, 'appearance', 'light');
    const result = path.join(dir, 'run.xcresult'),
      attachments = path.join(dir, 'shots');
    execFileSync(
      'xcodebuild',
      [
        '-quiet',
        '-project',
        'ios/Cala.xcodeproj',
        '-scheme',
        'Cala',
        '-configuration',
        'Debug',
        '-destination',
        'platform=iOS Simulator,id=' + id,
        '-derivedDataPath',
        path.join(tmp, 'build'),
        '-parallel-testing-enabled',
        'NO',
        'CODE_SIGN_IDENTITY=-',
        'CALA_UI_FIXTURE_ORIGIN=' + base,
        '-testLanguage',
        t('zh-Hans', 'en'),
        '-testRegion',
        t('CN', 'US'),
        '-only-testing:CalaUITests/WorkspaceTests/testReadmeBoard',
        '-resultBundlePath',
        result,
        'test',
      ],
      { stdio: 'inherit' },
    );
    execFileSync('xcrun', [
      'xcresulttool',
      'export',
      'attachments',
      '--path',
      result,
      '--output-path',
      attachments,
    ]);
    const shots = JSON.parse(fs.readFileSync(path.join(attachments, 'manifest.json'))).flatMap(
      (test) => test.attachments,
    );
    for (const theme of themes) {
      const shot = shots.find((a) => a.suggestedHumanReadableName.startsWith('Board-' + theme));
      if (!shot) throw Error('Missing simulator screenshot for ' + theme);
      fs.copyFileSync(
        path.join(attachments, shot.exportedFileName),
        path.join(tmp, lang + '-' + theme + '.png'),
      );
    }
  } finally {
    try {
      sim('shutdown', id);
    } finally {
      sim('delete', id);
    }
  }
};
