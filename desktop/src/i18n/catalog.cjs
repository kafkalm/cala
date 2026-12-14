// The renderer, Electron main process and remote operations share the same keys.
const catalogs = {
  en: require('./locales/en.json'),
  'zh-CN': require('./locales/zh-CN.json'),
  'zh-TW': require('./locales/zh-TW.json'),
  ja: require('./locales/ja.json'),
  ko: require('./locales/ko.json'),
  es: require('./locales/es.json'),
  fr: require('./locales/fr.json'),
};
let locale = 'en';
const currentLocale = () => locale;
const supportsLocale = value => Object.hasOwn(catalogs, value);
function selectLocale(value) {
  if (!supportsLocale(value) || value === locale) return false;
  locale = value;
  return true;
}
function uiText(key, values) {
  const text = catalogs[locale][key] ?? catalogs.en[key];
  if (!values) return text;
  return text.replace(/\{(\w+)\}/g, (token, name) =>
    Object.hasOwn(values, name) ? String(values[name]) : token
  );
}
module.exports = {currentLocale, supportsLocale, selectLocale, uiText};
