import { shortcutLabel, useShortcuts } from '../../shared/shortcuts';
import { useEffect, useState } from 'react';
import { Switch } from '@base-ui/react/switch';
import { uiText as t } from '../../i18n';
import { scopedKey } from '../../api/offline';
import type { Setting } from '../../shared/bot/useBotClient';

const voiceKey = () => scopedKey('bot.voice');
export const dictation: Setting = {
  get current() {
    return localStorage.getItem(voiceKey()) !== 'off';
  },
  options: [true, false],
  set(value) {
    if (typeof value !== 'boolean') throw Error('Unavailable setting');
    localStorage.setItem(voiceKey(), value ? 'on' : 'off');
    window.dispatchEvent(new Event('cala:bot-settings'));
  },
};
export function ShortcutSetting() {
  const { bot } = useShortcuts();
  const [voice, set] = useState(dictation.current === true);
  const [global, key] = useState(true);
  useEffect(() => {
    const update = () => set(dictation.current === true);
    window.addEventListener('cala:bot-settings', update);
    void window.calaBotShortcutAvailable?.().then(key, () => key(false));
    return () => window.removeEventListener('cala:bot-settings', update);
  }, [bot]);
  return (
    <>
      <div className="bot-section-heading">
        <label htmlFor="bot-dictation">
          {t('botVoice')} <small>{shortcutLabel(bot)}</small>
        </label>
        <Switch.Root
          className="topic-switch"
          id="bot-dictation"
          checked={voice}
          onCheckedChange={(value) => dictation.set(value)}
        >
          <Switch.Thumb />
        </Switch.Root>
      </div>
      {bot && !global && <small>{t('botShortcutLocal')}</small>}
    </>
  );
}
