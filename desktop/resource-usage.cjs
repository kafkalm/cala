const os = require('node:os');
const {app, webContents} = require('electron');

// ps reports one fully used core as 100%. Normalize both sources against
// the whole machine so that process rows, totals and alerts share one scale.
const cores = os.cpus().length;
let previous = new Map();
function snapshot(processes) {
  const pages = new Set(webContents.getAllWebContents()
    .filter(page => page.getType() === 'webview').map(page => page.getOSProcessId()));
  const now = performance.now();
  const samples = new Map();
  const rows = new Map(processes.map(row => [row.pid, {...row, cpu: row.cpu / cores}]));
  for (const {pid, type, name, cpu, memory, creationTime} of app.getAppMetrics()) {
    const key = pid + ':' + creationTime;
    const last = previous.get(key);
    const seconds = cpu.cumulativeCPUUsage;
    const usage = last && seconds != null && now > last.at
      ? Math.max(0, seconds - last.seconds) * 100000 / (now - last.at) / cores
      : cpu.percentCPUUsage;
    if (seconds != null) samples.set(key, {at: now, seconds});
    const browser = pages.has(pid);
    rows.set(pid, {
      pid, group: browser ? 'browser' : 'cala', cpu: usage, rss_kib: memory.workingSetSize,
      name: browser ? 'WebView' : type === 'Browser' ? 'Cala' : name || type,
    });
  }
  previous = samples;
  return {processes: [...rows.values()], total_kib: os.totalmem() / 1024};
}

module.exports = {snapshot};
