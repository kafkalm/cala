import { scopedKey } from '../../api/offline';
import type { Setting } from '../../shared/bot/useBotClient';

const voiceKey = () => scopedKey('bot.voice');
export const dictation: Setting = {
  get current() {
    return localStorage.getItem(voiceKey()) === 'on';
  },
  options: [true, false],
  set(value) {
    if (typeof value !== 'boolean') throw Error('Unavailable setting');
    localStorage.setItem(voiceKey(), value ? 'on' : 'off');
    window.dispatchEvent(new Event('cala:bot-settings'));
  },
};
