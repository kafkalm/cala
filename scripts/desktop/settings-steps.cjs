// The capture driver can look up buttons by name on macOS. Keep the same
// pointer gesture on platforms without its AppKit accessibility adapter.
const mac = process.platform === 'darwin';
const tap = (label, point) => mac ? 'tap=' + label.replaceAll(' ', '~') : 'click=' + point;
const button = (label, delay) => mac ? 'button=' + label.replaceAll(' ', '~') : 'wait=' + delay;
const primary = mac ? 'cmd' : 'ctrl';
const general = 'key=' + primary + '-, until=settings:0';
const settings = {
  general,
  shortcuts: general + ' ' + tap('快捷键', '326,238') + ' until=settings:1',
  agents: general + ' ' + tap('Agent', '339,402') + ' until=settings:4,agents_loaded:true',
  connections: general + ' ' + tap('连接', '331,328') + ' until=settings:2',
};
// Settings screenshots include the sidebar. Its initial Core request can
// outlive the board load and otherwise leave a spinner in the comparison.
const ready = 'until=connected:true,quota_loading:false';
module.exports = {ready, settings, tap, button, primary};
