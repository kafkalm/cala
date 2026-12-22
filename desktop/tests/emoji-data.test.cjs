const test = require('node:test');
const assert = require('node:assert/strict');
const { icons, translations, groups } = require('../emoji-data.cjs');

test('deferred emoji data keeps skin variants and search terms aligned in every locale', () => {
  const languages = { en: 'en', 'zh-CN': 'zh', 'zh-TW': 'zh-hant', ja: 'ja', ko: 'ko', es: 'es', fr: 'fr' };
  const base = JSON.parse(icons);
  assert.ok(base.some(([icon]) => icon.includes('🏽')));
  for (const [locale, language] of Object.entries(languages)) {
    const entries = require('emojibase-data/' + language + '/compact.json').filter(
      (e) => e.group !== undefined,
    );
    const source = new Map(entries.flatMap((e) => [e, ...(e.skins ?? [])]).map((e) => [e.unicode, e]));
    const local = translations[locale] && JSON.parse(translations[locale]);
    const categories = new Set(groups[locale].map((g) => g.order));
    assert.equal(base.length, source.size);
    for (const [index, [icon, group, label, tags]] of base.entries()) {
      const row = source.get(icon);
      assert.equal(group, row.group);
      assert.ok(categories.has(group));
      assert.deepEqual(local?.[index] ?? [label, tags], [row.label, (row.tags ?? []).join(' ')]);
    }
  }
});
