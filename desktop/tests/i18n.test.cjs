const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {transformSync} = require('esbuild');
const {currentLocale,selectLocale,supportsLocale,uiText} = require('../src/i18n/catalog.cjs');
const english = require('../src/i18n/locales/en.json');
const root = path.resolve(__dirname,'..');
const variables = text => (text.match(/\{\w+\}/g) ?? []).sort();

test('every locale has the same keys and interpolation fields', () => {
  const dir = path.join(root,'src/i18n/locales');
  for (const file of fs.readdirSync(dir).filter(f=>f.endsWith('.json'))) {
    const locale = path.basename(file,'.json');
    assert.ok(supportsLocale(locale), locale);
    const messages = require(path.join(dir,file));
    assert.equal(messages.taskLabel,messages.chatSession,locale);
    assert.equal(messages.radar,messages.radarLabel,locale);
    for (const key of ['mobileRadar','openRadar','pauseRadar','resumeRadar','addRadarSource','radarScannerConcurrency']) {
      assert.ok(messages[key].includes(messages.radarLabel),locale+' '+key);
    }
    // Task records are labelled Session. Recurring tasks can belong to a session.
    const jobLabels=new Set(['botCurrent','botDeliveredToJob','botEditSchedule','botFindJob','botNewSchedule','botPrompt','botSchedules',
      'scheduleFind','scheduleNoMatch','planEmpty','planProject']);
    for(const [key,value] of Object.entries(messages)){
      if(messages.radarLabel!=='Radar')assert.doesNotMatch(value,/radar/i,locale+' '+key);
      if(!jobLabels.has(key))assert.doesNotMatch(value,/\btasks?\b|任务|任務|タスク|\btareas?\b|\btâches?\b/i,locale+' '+key);
    }
    assert.deepEqual(Object.keys(messages).sort(),Object.keys(english).sort(),locale);
    for (const [key,source] of Object.entries(english)) {
      assert.ok(messages[key].trim(),locale+' '+key);
      assert.deepEqual(variables(messages[key]), variables(source),locale+' '+key);
    }
  }
});

test('cost estimates show two decimals without losing sub-cent usage', () => {
  const {formatCostEstimate} = require('../src/i18n/format.ts');
  const before = currentLocale();
  try {
    selectLocale('en');
    assert.equal(formatCostEstimate(null), undefined);
    assert.equal(formatCostEstimate(0), '$0.00');
    assert.equal(formatCostEstimate(0.004), '<$0.01');
    assert.equal(formatCostEstimate(0.01), '$0.01');
    assert.equal(formatCostEstimate(12.3456), '$12.35');
    assert.equal(formatCostEstimate(1000, true), '$1.00K');
    assert.equal(formatCostEstimate(1000), '$1,000.00');
    selectLocale('zh-CN');
    assert.equal(formatCostEstimate(12300, true), '$1.23万');
    assert.equal(formatCostEstimate(12.3), '$12.30');
  } finally { selectLocale(before); }
});

test('role labels, race actions and round change together without replacing user text', () => {
  const before = currentLocale();
  try {
    for (const [locale,commander,worker] of [
      ['zh-CN','指挥','执行'], ['zh-TW','指揮','執行'], ['en','Commander','Worker'],
      ['ja','指揮役','実行役'], ['ko','지휘','실행'], ['es','Coordinador','Ejecutor'], ['fr','Coordinateur','Exécutant'],
    ]) {
      selectLocale(locale);
      assert.equal(uiText('commanderRole'), commander);
      assert.equal(uiText('workerRole'), worker);
      for(const key of ['addEntry','stopEntry','chooseResult'])assert.ok(uiText(key,{value:'AA'}).includes('AA'));
      assert.ok(uiText('showRaceEntries',{value:12}).includes('12'));
      assert.ok(uiText('confirmBinding',{target:'T',name:'{target} $&'}).includes('{target} $&'));
    }
  } finally {selectLocale(before)}
});

test('UI copy lives in the catalogs, including buttons and accessible labels', () => {
  // Product names, protocol examples, keyboard shortcuts and data identifiers.
  const literals = new Set(['Cala','Cala Bot','⌘K','𝕏','API','API ·','Git','Slack','Whisper Base','cua-driver',
    'oc_…','C…','/ai','r/','https://…','https://github.com/owner/repo.git','https://','http://192.168.1.10:4318','user@host','/home/user/project',
    'xcode-select --install','tokenMetrics','workMetrics','pending']);
  const errors = [];
  for (const file of fs.readdirSync(path.join(root,'src'),{recursive:true})) {
    if (!/\.tsx?$/.test(file) || file.startsWith('i18n/') || file==='ui/LanguageMap.tsx') continue;
    const source = fs.readFileSync(path.join(root,'src',file),'utf8');
    if (/\p{Script=Han}|\p{Script=Hangul}|\p{Script=Hiragana}/u.test(source)) errors.push(file+' has inline translations');
    if (!file.endsWith('.tsx')) continue;
    // Inspect the JSX output so type arguments and comparison operators are not mistaken for text.
    const {code} = transformSync(source,{loader:'tsx',jsx:'automatic',charset:'utf8'});
    const fields = /(?:children|label|title|placeholder|"aria-label"|"aria-description"):\s*(?:\[\s*)?"([^"\n]+)"/g;
    for (const [,raw] of code.matchAll(fields)) {
      const text=raw.trim();
      if (/\p{L}/u.test(text) && !literals.has(text)) errors.push(file+' · '+text);
    }
  }
  assert.deepEqual(errors,[]);
});
