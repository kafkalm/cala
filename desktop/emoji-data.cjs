// Build once. The picker needs one set of icons and categories, plus just
// the label and search terms for the selected language in the same order.
const languages = { en: 'en', 'zh-CN': 'zh', 'zh-TW': 'zh-hant', ja: 'ja', ko: 'ko', es: 'es', fr: 'fr' };
function entries(language) {
  const rows = require('emojibase-data/' + language + '/compact.json').filter(
    (row) => row.group !== undefined,
  );
  return [...rows, ...rows.flatMap((row) => row.skins ?? [])];
}
const english = entries('en');
const terms = (row) => [row.label, (row.tags ?? []).join(' ')];
const groups = {},
  translations = {};
for (const [locale, language] of Object.entries(languages)) {
  groups[locale] = require('emojibase-data/' + language + '/messages.json').groups.map(
    ({ order, message }) => ({ order, message }),
  );
  if (language === 'en') continue;
  const byCode = new Map(entries(language).map((row) => [row.hexcode, terms(row)]));
  translations[locale] = JSON.stringify(english.map((row) => byCode.get(row.hexcode)));
}
// Strings avoid allocating thousands of objects before a picker even opens.
const icons = JSON.stringify(english.map((row) => [row.unicode, row.group, ...terms(row)]));
module.exports = { icons, translations, groups };
