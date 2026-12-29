// A row is one real sample. Never stack unrelated per-process medians.
export const footprintPanel = `<figure id="footprints" hidden>
  <div class="toolbar">
    <select name="scenario" aria-label="使用场景"></select>
    <select name="stage" aria-label="操作"></select>
    <select name="run" aria-label="采样轮次"></select>
  </div>
  <div class="by-app"></div>
  <div class="by-role" role="table" aria-label="各进程的物理占用，单位 MiB"></div>
  <figcaption><output></output>　Mac 实测，含 Core。中位样本按总占用排序，两端的具体轮次可能不同。</figcaption>
</figure>`;

export function processChart(groups) {
  const figure = document.querySelector('#footprints');
  const select = name => figure.querySelector('[name='+name+']');
  const source = select('scenario'), phase = select('stage'), run = select('run');
  const defaults = ['主进程', '网页', '独立 GPU', '辅助进程', 'Core'];
  const clients = ['Electron', 'GPUI'];
  const sum = row => row.bytes.reduce((a,b) => a+b, 0);
  const size = bytes => (bytes / 1048576).toFixed(1);
  function element(tag, label, style) {
    const node = document.createElement(tag);
    if (label !== undefined) node.textContent = label;
    if (style) node.className = style;
    return node;
  }
  function render() {
    const group = groups[source.selectedIndex];
    const roles = group.roles || defaults;
    const rows = group.stages[phase.selectedIndex].rows;
    const samples = clients.map(app => {
      const list = rows.filter(r => r.app === app).sort((a,b) => sum(a)-sum(b));
      return run.value === 'middle' ? list[Math.floor(list.length / 2)] : list.find(r => r.trial === +run.value);
    });
    const [e,g] = samples.map(sum);
    const bars = figure.querySelector('.by-app');
    bars.replaceChildren();
    for (const row of samples) {
      const header = element('div', undefined, 'foot-header');
      header.append(element('strong', row.app), element('small', '第 '+row.trial+' 轮'),
        element('b', size(sum(row))+' MiB'));
      const bar = element('div', undefined, 'foot-bar');
      bar.setAttribute('aria-hidden', 'true');
      row.bytes.forEach((n,i) => {
        const part = element('div', undefined, 'foot-'+i);
        part.title = roles[i]+'　'+size(n)+' MiB';
        part.style.width = 100 * n / Math.max(e,g) + '%';
        bar.append(part);
      });
      bars.append(header,bar);
    }
    const table = figure.querySelector('.by-role');
    table.replaceChildren();
    function addRow(label, values, role) {
      const node = element('div');
      node.setAttribute('role', 'row');
      for (const value of [label, ...values]) {
        const cell = element('span', value);
        cell.setAttribute('role', role);
        node.append(cell);
      }
      table.append(node);
    }
    addRow('MiB',clients,'columnheader');
    roles.forEach((label,i) => {
      addRow(label,samples.map(s => s.bytes[i] ? size(s.bytes[i]) : '—'), 'cell');
      const swatch = element('i',undefined,'foot-'+i);
      table.lastChild.firstChild.prepend(swatch);
    });
    figure.querySelector('output').textContent = 'GPUI '+(e >= g ? '少 ' : '多 ')+size(Math.abs(e-g))+' MiB';
  }
  function updateRun() {
    const saved = run.value;
    const {rows} = groups[source.selectedIndex].stages[phase.selectedIndex];
    const ids = [...new Set(rows.map(r => r.trial))].sort((a,b)=>a-b);
    run.replaceChildren();
    if (ids.length % 2) run.add(new Option('中位样本', 'middle'));
    for (const id of ids) run.add(new Option('第 '+id+' 轮', id));
    if ([...run.options].some(o=>o.value===saved)) run.value = saved;
    render();
  }
  function updatePhases() {
    const group = groups[source.selectedIndex];
    phase.replaceChildren();
    for (const p of group.stages) phase.add(new Option(p.label, p.name));
    if (group.name === 'chat' || group.name === 'foreground') phase.value = 'session';
    if (group.name === 'withDesktops') phase.value = 'sixActive';
    updateRun();
  }
  for (const g of groups) source.add(new Option(g.label,g.name));
  source.onchange = updatePhases;
  phase.onchange = updateRun;
  run.onchange = render;
  updatePhases();
  figure.hidden = false;
}
