// The offline viewer embeds only measured samples. Align each client at the
// final close, and keep each app's own sample timestamps visible on inspection.
export function memoryTrace(capacity) {
  const figure = document.getElementById('retention');
  const pick = name => figure.querySelector(name);
  const plot = pick('svg'), slider = pick('input');
  const group = pick('[name=volume]'), trial = pick('[name=trial]'), kind = pick('[name=quantity]');
  const counts = [...new Set(capacity.runs.map(r => r.count))].sort((a,b) => b-a);
  for (const count of counts) group.add(new Option(count.toLocaleString("zh-CN") + " 个事件", count));
  if (capacity.history) group.add(new Option(capacity.history.count+" 段不同会话", "history"));
  const median = values => {
    const a = values.sort((l,r) => l-r);
    return (a[Math.floor(a.length/2)] + a[Math.floor((a.length-1)/2)]) / 2;
  };
  const clients = ['Electron','GPUI'];
  let series, left, right, x, y, w;
  const height = 198, axis = 44;
  function prepare() {
    const different = group.value === "history";
    const dataset = different ? capacity.history : capacity;
    if (trial.options.length !== dataset.trials) {
      const previous = Math.max(1, +trial.value);
      trial.replaceChildren();
      for (let n = 1; n <= dataset.trials; n++) trial.add(new Option("第 " + n + " 轮", n));
      trial.value = String(Math.min(previous,dataset.trials));
    }
    pick("figcaption span").textContent = different ? "预热取首次走完所有会话后的 5 秒。" : "预热取首次返回看板后的客户端内存中位数。";
    series = clients.map(client => {
      const run = dataset.runs.find(r => (different || r.count === +group.value) && r.trial === +trial.value && r.client === client);
      const mks = run.markers;
      const {warm, repeat, closed} = different
        ? {warm: mks.start2 - 5000, repeat: mks.start2, closed: mks["closed" + dataset.passes]}
        : mks;
      const m = kind.value === 'change'
        ? median(run.samples.filter(s => warm <= s.ms && s.ms < repeat).map(s => s.current)) : 0;
      return run.samples.map(s => ({t:(s.ms - closed)/1000,
        v:(s.current - m + (kind.value === 'total' ? s.core : 0)) / 1048576}));
    });
    const all = series.flat();
    left = Math.floor(Math.min(...all.map(s=>s.t)));
    right = Math.ceil(Math.max(...all.map(s=>s.t)));
    slider.min = left;
    slider.max = right;
    slider.value = right;
    draw();
  }
  function draw() {
    if (!series) return;
    w = plot.clientWidth;
    const values = series.flat().map(s=>s.v);
    const unit = kind.value === 'change' ? 20 : 100;
    const low = Math.floor(Math.min(0,...values)/unit)*unit;
    const high = Math.ceil(Math.max(unit,...values)/unit)*unit;
    x = t => axis+(w-axis-20)*(t-left)/(right-left);
    y = v => height-(height-18)*(v-low)/(high-low);
    let svg = '<rect x="'+x(0)+'" y="18" width="'+(w-20-x(0))+'" height="180" fill="var(--accent)" opacity=".045"/>';
    function line(x1,y1,x2,y2,stroke='var(--line)') {
      return '<line x1="'+x1+'" y1="'+y1+'" x2="'+x2+'" y2="'+y2+'" stroke="'+stroke+'"/>';
    }
    function label(a,b,anchor,text) {
      return '<text fill="var(--muted)" x="'+a+'" y="'+b+'" text-anchor="'+anchor+'">'+text+'</text>';
    }
    for(let i=0;i<=4;i++){
      const v=low+(high-low)*i/4;
      svg += line(axis,y(v),w-20,y(v)) + label(axis-8,y(v)+4,'end',Math.round(v));
    }
    if (low < 0) svg += line(axis,y(0),w-20,y(0),'var(--muted)');
    svg += line(x(0),18,x(0),height,'var(--muted)');
    svg += label(axis-5,220,'start',left+' s') + label(w-18,220,'end','+'+right+' s');
    if (x(0)>axis+45 && x(0)<w-67) svg+=label(x(0),220,'middle','关闭');
    for (const [i,data] of series.entries()) {
      const points = data.map(p=>x(p.t).toFixed(2)+','+y(p.v).toFixed(2)).join(' ');
      svg += '<polyline points="'+points+'" fill="none" stroke="var(--c'+i+')" stroke-width="2.5" stroke-linejoin="round"/>';
    }
    plot.innerHTML = svg + '<g></g>';
    inspect();
  }
  function inspect() {
    const t = +slider.value;
    const stamp = v => (v>0?'+':'') + v.toFixed(1) + ' s';
    let svg = '<line x1="'+x(t)+'" x2="'+x(t)+'" y1="17" y2="'+height+'" stroke="var(--muted)" stroke-dasharray="3 3"/>';
    const readings = series.map((a,i) => {
      const p = a.reduce((near,s) => Math.abs(s.t-t)<Math.abs(near.t-t)?s:near);
      const visible = Math.abs(p.t-t) <= 1.5;
      if (visible) svg += '<circle cx="'+x(p.t)+'" cy="'+y(p.v)+'" r="4.5" stroke="var(--paper)" stroke-width="1.5" fill="var(--c'+i+')"/>';
      const value = visible ? p.v.toFixed(1)+' MiB' : '—';
      pick('[data-series="'+i+'"] strong').textContent = value;
      pick('[data-series="'+i+'"] small').textContent = visible ? stamp(p.t) : '';
      return clients[i]+' '+value;
    });
    plot.querySelector('g').innerHTML=svg;
    const label = t===0 ? '关闭时' : '关闭'+(t<0?'前 ':'后 ')+Math.abs(t)+' 秒';
    slider.setAttribute('aria-valuetext',label+'，'+readings.join('，'));
    pick('output').textContent=label;
  }
  for (const control of [group,trial,kind]) control.onchange=prepare;
  slider.oninput=inspect;
  plot.onpointermove = plot.onpointerdown = event => {
    slider.value = Math.round(left+(event.clientX-plot.getBoundingClientRect().left-axis)*(right-left)/(w-axis-20));
    inspect();
  };
  figure.hidden=false;
  prepare();
  new ResizeObserver(draw).observe(plot);
}

export const traceControls = `<figure id="retention" hidden>
  <div class="toolbar">
    <select name="volume" aria-label="会话测试场景"></select>
    <select name="trial" aria-label="测试轮次"></select>
    <select name="quantity" aria-label="内存口径">
      <option value="total">客户端与 Core</option><option value="client">仅客户端</option>
      <option value="change">客户端相对预热增量</option>
    </select>
  </div>
  <div class="readings">
    <div data-series="0">Electron <strong></strong> <small></small></div>
    <div data-series="1">GPUI <strong></strong> <small></small></div>
    <output for="scrub"></output>
  </div>
  <svg height="228" width="100%" role="img" aria-label="按最后关闭时间对齐的两次独立启动，纵轴为内存 MiB，横轴为相对时间"></svg>
  <input id="scrub" type="range" step="1" aria-label="距离最后关闭的秒数">
  <figcaption>每秒约一次采样，两端分别运行。以最后关闭为零点，显示离选定时刻最近的实测值。<span></span></figcaption>
</figure>`;

