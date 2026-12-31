const app = (() => {
  const $ = s => document.querySelector(s);
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);
  const PAGE = 40;
  const s = {
    lang: initial.lang, scan: null, held: [], view: 'residue', project: undefined,
    query: '', age: 0, agent: '', picked: new Set(), open: new Set(), shown: {},
    wide: null, job: null, progress: null,
  };
  const agents = Object.fromEntries(initial.agents);
  const t = (k, v = {}) => (strings[k]?.[s.lang === 'pt' ? 0 : 1] ?? k).replace(/\{(\w+)\}/g, (_, n) => v[n]);
  const number = n => n.toLocaleString(s.lang === 'pt' ? 'pt-BR' : 'en-US');
  function size(b) {
    let u = 0;
    while (b >= 1000 && u < 4) { b /= 1024; u++; }
    const digits = u && b < 100 ? 1 : 0;
    return b.toLocaleString(s.lang === 'pt' ? 'pt-BR' : 'en-US', {minimumFractionDigits: digits, maximumFractionDigits: digits}) + ' ' + ['B', 'KB', 'MB', 'GB', 'TB'][u];
  }
  const days = at => Math.max(0, Math.floor((Date.now() / 1000 - at) / 86400));
  function age(at) {
    const d = days(at);
    if (d < 1) return t('age.today');
    const [n, one, many] = d < 60 ? [d, 'age.day', 'age.days'] : d < 730 ? [Math.floor(d / 30), 'age.month', 'age.months'] : [Math.floor(d / 365), 'age.year', 'age.years'];
    return t(n === 1 ? one : many, {n});
  }
  const time = ms => ms < 1000 ? `${ms} ms` : `${(ms / 1000).toLocaleString(s.lang === 'pt' ? 'pt-BR' : 'en-US', {maximumFractionDigits: 1})} s`;
  const short = p => p.startsWith(initial.home + initial.separator) ? '~' + p.slice(initial.home.length) : p;
  const name = r => r.task || t('kind.' + r.kind);
  const about = r => t(r.orphan ? 'about.orphan' : 'about.' + r.kind);
  const group = r => r.busy ? 'busy' : r.level;
  const sum = list => list.reduce((n, r) => n + r.bytes, 0);

  // Requests to the engine
  let next = 1;
  const waiting = new Map();
  const ask = (op, args = {}) => new Promise((ok, no) => {
    waiting.set(next, [ok, no]);
    window.ipc.postMessage(JSON.stringify({id: next++, op, args}));
  });
  function answer(m) {
    const w = waiting.get(m.id);
    waiting.delete(m.id);
    if (w) 'error' in m ? w[1](new Error(m.error)) : w[0](m.data);
  }
  function progress(p) { s.progress = p; const el = $('#progress'); if (el) el.textContent = t('ui.found', {size: size(p.bytes), n: number(p.files)}); }
  const failed = e => toast(t('error.' + e.message) === 'error.' + e.message ? t('error.internal') : t('error.' + e.message));

  let timer;
  function toast(text, action, run) {
    const el = $('#toast');
    el.textContent = '';
    const line = document.createElement('span');
    line.textContent = text;
    el.append(line);
    if (action) {
      const b = document.createElement('button');
      b.className = 'text';
      b.textContent = action;
      b.onclick = () => { el.textContent = ''; run(); };
      el.append(b);
    }
    clearTimeout(timer);
    timer = setTimeout(() => el.textContent = '', action ? 12000 : 6000);
  }

  async function scan(wide = s.wide) {
    if (s.job) return;
    s.job = 'scan'; s.progress = null; s.wide = wide;
    draw();
    try {
      const r = await ask('scan', wide ?? {});
      const first = !s.scan;
      s.scan = r.scan; s.held = r.held;
      const ids = new Set(s.scan.residues.map(r => r.id));
      s.picked = new Set([...s.picked].filter(i => ids.has(i) && !byId(i).busy));
      if (s.project !== undefined && !s.scan.projects.some(p => (p.path ?? null) === s.project)) s.project = undefined;
      s.job = null;
      draw(first || !!wide);
    } catch (e) {
      s.job = null;
      draw();
      failed(e);
    }
  }
  const byId = id => s.scan.residues.find(r => r.id === id);

  // What the filters leave
  function matching(ignoreProject) {
    const q = s.query.trim().toLocaleLowerCase();
    return (s.scan?.residues ?? []).filter(r =>
      (ignoreProject || s.project === undefined || (r.project ?? null) === s.project)
      && (!s.agent || r.agent === s.agent)
      && days(r.modified) >= s.age
      && (!q || [r.task, r.project, agents[r.agent], t('kind.' + r.kind), ...r.parts.map(p => p.path)].some(v => v?.toLocaleLowerCase().includes(q))));
  }

  function top() {
    $('#top').innerHTML = `<div class="brand">AgentSweep</div>
      <button class="plain" data-do="connect">${t('ui.connect')}</button>
      <button class="plain" data-do="wide" ${s.job ? 'disabled' : ''}>${t('ui.wide')}</button>
      <button class="plain" data-do="${s.view === 'held' ? 'residue' : 'held'}">${s.view === 'held' ? t('ui.back') : t('ui.quarantine') + `<span class="count">${s.held.length}</span>`}</button>
      ${s.job === 'scan' ? `<button class="plain" data-do="stop">${t('ui.stop')}</button>` : `<button class="plain" data-do="scan" ${s.job ? 'disabled' : ''}>${t('ui.rescan')}</button>`}
      <div class="lang" role="group" aria-label="${t('ui.language')}">${['pt', 'en'].map(l => `<button data-lang="${l}" aria-pressed="${s.lang === l}">${l.toUpperCase()}</button>`).join('')}</div>`;
  }
  function core(settle) {
    if (!s.scan) { $('#core').innerHTML = ''; return; }
    const layers = new Map();
    for (const r of matching(true)) {
      const k = r.project ?? null;
      const p = layers.get(k) ?? {path: k, presence: r.presence, bytes: 0, safe: 0, history: 0, busy: 0};
      p.bytes += r.bytes;
      p[group(r) === 'work' ? 'history' : group(r)] += r.bytes;
      layers.set(k, p);
    }
    const list = [...layers.values()].sort((a, b) => b.bytes - a.bytes);
    const max = list[0]?.bytes || 1;
    const total = sum(list);
    const rows = list.map((p, i) => {
      const label = p.path === null ? t('ui.no_project') : p.path.split(/[\\/]/).filter(Boolean).pop() ?? p.path;
      const note = p.presence === 'missing' ? t('ui.gone') : p.presence === 'unknown' ? t('ui.away') : '';
      const parts = ['safe', 'history', 'busy'].filter(k => p[k]).map(k => `<i class="${k}" style="flex:${p[k]}"></i>`).join('');
      return `<li><button class="stratum${p.presence === 'missing' ? ' gone' : ''}" style="height:${Math.round(52 + 92 * Math.sqrt(p.bytes / max))}px;--n:${list.length - i}" data-project="${i}" aria-current="${s.project === p.path}" title="${esc(p.path ? short(p.path) : t('ui.no_project_note'))}">
        <span class="rock" aria-hidden="true">${parts}</span>
        <span class="label"><b>${esc(label)}</b><span>${size(p.bytes)}${note ? `, ${note}` : ''}</span></span></button></li>`;
    });
    core.list = list;
    $('#core').innerHTML = `<div class="total"><strong>${size(total)}</strong><span>${t('ui.time', {files: number(s.scan.files), time: time(s.scan.millis)})}${s.wide ? '. ' + t('ui.wide_on') : ''}</span>
      <div class="legend">${['safe', 'history', 'busy'].map(k => `<span><i class="${k}"></i>${t('ui.legend.' + k)}</span>`).join('')}</div></div>
      <button class="whole" data-project="all" aria-current="${s.project === undefined}">${t('ui.all')}</button>
      <ul class="${settle ? 'settle' : ''}" aria-label="${t('ui.strata')}">${rows.join('')}</ul>`;
  }
  function row(r) {
    const open = s.open.has(r.id), on = s.picked.has(r.id), label = name(r);
    const facts = [];
    if (r.task) facts.push(esc(t('kind.' + r.kind)));
    facts.push(esc(agents[r.agent] ?? r.agent), age(r.modified));
    if (s.project === undefined && r.project) facts.push(`<span class="${r.presence === 'missing' ? 'lost' : ''}">${esc(r.project.split(/[\\/]/).filter(Boolean).pop())}${r.presence === 'missing' ? `, ${t('ui.gone')}` : ''}</span>`);
    if (!r.task) facts.push(`<span class="path">${esc(short(r.parts[0].path))}</span>`);
    if (r.busy) facts.push(`<em>${t('busy.' + r.busy)}</em>`);
    const more = open ? `<div class="more"><p>${about(r)}</p><h3>${t('ui.where')}</h3><ul>${r.parts.slice(0, 6).map((p, i) => `<li><code>${esc(short(p.path))}</code><span>${size(p.bytes)}</span><button class="text" data-open="${r.id}" data-part="${i}">${t('ui.open')}</button></li>`).join('')}</ul>${r.parts.length > 6 ? `<span>${t('ui.parts', {n: number(r.parts.length - 6)})}</span>` : ''}</div>` : '';
    return `<li class="row${on ? ' picked' : ''}"><div class="line">${r.busy ? '<span class="blank"></span>' : `<input type="checkbox" data-pick="${r.id}" ${on ? 'checked' : ''} aria-label="${esc(t('ui.pick', {name: label}))}">`}
      <button class="what" data-more="${r.id}" aria-expanded="${open}"><b>${esc(label)}</b><span class="facts">${facts.map(f => f.startsWith('<') ? f : `<span>${f}</span>`).join('')}</span></button><span class="size">${size(r.bytes)}</span></div>${more}</li>`;
  }
  function residue() {
    if (!s.scan) return `<div class="empty"><h1>${t('ui.scanning')}</h1><p id="progress"></p></div>`;
    if (!s.scan.residues.length) return `<div class="empty"><h1>${t('ui.none')}</h1><p>${t('ui.none_text')}</p><button class="solid" data-do="wide">${t('ui.wide')}</button></div>`;
    const p = s.project && s.scan.projects.find(p => p.path === s.project);
    const head = s.project === undefined ? '' : `<div class="place"><div><h1>${esc(p ? p.name : t('ui.no_project'))}</h1><p>${p ? esc(short(p.path)) : t('ui.no_project_note')}</p>${p && t('presence.' + p.presence) !== 'presence.' + p.presence ? `<p class="warn">${t('presence.' + p.presence)}</p>` : ''}</div>${p?.presence === 'present' ? `<button class="plain" data-open="${s.scan.residues.find(r => r.project === p.path).id}">${t('ui.open')}</button>` : ''}</div>`;
    const list = matching();
    const groups = ['safe', 'history', 'work', 'busy'].map(g => {
      const mine = list.filter(r => group(r) === g);
      if (!mine.length) return '';
      const max = s.shown[g] ?? PAGE, all = g !== 'busy' && mine.every(r => s.picked.has(r.id));
      return `<section class="group"><header><h2><i class="${g}"></i>${t('ui.group.' + g)}</h2><p>${t(`ui.group.${g}_note`)}</p>
        ${g === 'busy' ? '' : `<button class="text" data-all="${g}">${t(all ? 'ui.select_none' : 'ui.select_all')}</button>`}<strong>${size(sum(mine))}</strong></header>
        <ul class="rows">${mine.slice(0, max).map(row).join('')}${mine.length > max ? `<li><button class="show" data-show="${g}">${t('ui.more', {n: number(Math.min(PAGE * 5, mine.length - max))})}</button></li>` : ''}</ul></section>`;
    }).join('');
    const none = groups ? '' : `<div class="empty"><p>${t('ui.none_filter')}</p><button class="plain" data-do="clear">${t('ui.clear_filters')}</button></div>`;
    const denied = s.scan.denied.length ? `<p class="foot">${t('ui.denied', {n: number(s.scan.denied.length)})}</p>` : '';
    return `${head}<div id="list">${groups}${none}${denied}</div>`;
  }
  function filters() {
    const some = new Set((s.scan?.residues ?? []).map(r => r.agent));
    return `<div class="filters"><input type="search" id="query" value="${esc(s.query)}" placeholder="${t('ui.search')}" aria-label="${t('ui.search')}">
      <select class="choice${s.agent ? ' on' : ''}" id="agent" aria-label="${t('ui.any_agent')}"><option value="">${t('ui.any_agent')}</option>${initial.agents.filter(a => some.has(a[0])).map(a => `<option value="${a[0]}" ${s.agent === a[0] ? 'selected' : ''}>${esc(a[1])}</option>`).join('')}</select>
      <select class="choice${s.age ? ' on' : ''}" id="age" aria-label="${t('ui.any_age')}">${[[0, 'ui.any_age'], [30, 'ui.age30'], [90, 'ui.age90'], [180, 'ui.age180']].map(([d, k]) => `<option value="${d}" ${s.age === d ? 'selected' : ''}>${t(k)}</option>`).join('')}</select></div>`;
  }
  function held() {
    if (!s.held.length) return `<div class="empty"><h1>${t('ui.held_empty')}</h1><p>${t('ui.held_empty_text')}</p><button class="plain" data-do="residue">${t('ui.back')}</button></div>`;
    return `<div class="place"><div><h1>${t('ui.quarantine')}</h1><p>${t('ui.found', {size: size(s.held.reduce((n, h) => n + h.residue.bytes, 0)), n: number(s.held.length)})}</p></div><button class="danger" data-purge="all" ${s.job ? 'disabled' : ''}>${t('ui.purge_all')}</button></div>
      <p class="lead">${t('ui.held_text')}</p><ul class="rows">${s.held.map(h => {
        const r = h.residue;
        const facts = [r.task && t('kind.' + r.kind), agents[r.agent], t('ui.held_at', {age: age(h.at)}), short(r.project ?? r.parts[0].path), h.by === 'agent' && t('ui.held_agent')].filter(Boolean);
        return `<li class="row"><div class="line"><div class="what"><b>${esc(name(r))}</b><span class="facts">${facts.map(f => `<span>${esc(f)}</span>`).join('')}</span></div><span class="size">${size(r.bytes)}</span><span class="acts"><button class="plain" data-restore="${h.id}" ${s.job ? 'disabled' : ''}>${t('ui.restore')}</button><button class="text" data-purge="${h.id}" ${s.job ? 'disabled' : ''}>${t('ui.purge')}</button></span></div></li>`;
      }).join('')}</ul>`;
  }
  function tray() {
    const list = [...s.picked].map(byId).filter(Boolean), el = $('#tray');
    el.hidden = !list.length || s.view !== 'residue';
    if (el.hidden) return;
    const v = {n: number(list.length), size: size(sum(list))};
    el.innerHTML = `<div><b>${t(list.length === 1 ? 'ui.selected_one' : 'ui.selected', v)}</b><span>${t('ui.selected_note')}</span></div>
      <button class="text" data-do="unpick">${t('ui.select_none')}</button>
      <button class="solid" data-do="clean" ${s.job ? 'disabled' : ''}>${t(s.job === 'clean' ? 'ui.cleaning' : 'ui.clean')}</button>`;
  }
  /* Redraws only the list, so typing keeps its place. */
  function list() {
    const at = $('#list');
    if (!at) return main();
    const box = document.createElement('div');
    box.innerHTML = residue();
    at.replaceWith(box.querySelector('#list'));
  }
  function main() {
    const el = $('#main');
    const busy = s.job === 'scan' && s.scan;
    el.setAttribute('aria-busy', String(!!busy));
    el.innerHTML = s.view === 'held' ? held() : (s.scan?.residues.length ? filters() : '') + residue();
  }
  function draw(settle) {
    document.documentElement.lang = s.lang === 'pt' ? 'pt-BR' : 'en';
    top(); core(settle); main(); tray();
  }
  /* Puts the focus back on the control that caused a redraw. */
  function keep(run) {
    const a = document.activeElement?.dataset ?? {};
    const k = Object.keys(a)[0], v = a[k];
    run();
    if (k) [...document.querySelectorAll(`[data-${k}]`)].find(e => e.dataset[k] === v)?.focus({preventScroll: true});
  }

  function dialog(html) {
    const d = $('#dialog');
    d.innerHTML = html;
    if (!d.open) d.showModal();
  }
  const close = () => $('#dialog').close();
  function connect(id = initial.clients[0].id) {
    const c = initial.clients.find(c => c.id === id);
    dialog(`<h1>${t('ui.connect')}</h1><p>${t('ui.connect_text')}</p><select class="choice" id="client" aria-label="${t('ui.connect')}">${initial.clients.map(x => `<option value="${x.id}" ${x.id === id ? 'selected' : ''}>${x.name}</option>`).join('')}</select>
      <div class="hint">${esc(c.file ? t('ui.connect_file', {file: c.file}) : t('ui.connect_run'))}</div><pre id="snippet">${esc(c.text)}</pre>
      <div class="end"><button class="plain" data-do="close">${t('ui.close')}</button><button class="solid" data-do="copy">${t('ui.copy')}</button></div>`);
  }
  function copy(from) {
    const r = document.createRange();
    r.selectNodeContents($('#snippet'));
    const g = getSelection();
    g.removeAllRanges();
    g.addRange(r);
    document.execCommand('copy');
    g.removeAllRanges();
    from.textContent = t('ui.copied');
  }
  async function clean() {
    if (s.job) return;
    const ids = [...s.picked], names = Object.fromEntries(ids.map(i => [i, name(byId(i))]));
    s.job = 'clean';
    top(); tray();
    try {
      const r = await ask('clean', {ids});
      const moved = r.done.filter(o => !o.error), stayed = r.done.filter(o => o.error);
      s.picked.clear();
      s.job = null;
      await scan();
      const text = [moved.length && t('ui.moved', {size: size(sum(moved))}), stayed.length && t('ui.stayed', {n: number(stayed.length)})].filter(Boolean).join('. ');
      if (stayed.length) toast(text, t('ui.why'), () => dialog(`<h1>${t('ui.stayed', {n: number(stayed.length)})}</h1><ul class="why">${stayed.map(o => `<li><b>${esc(names[o.id])}</b><span>${t('error.' + o.error)}</span></li>`).join('')}</ul><div class="end"><button class="solid" data-do="close">${t('ui.close')}</button></div>`));
      else toast(text, t('ui.see_quarantine'), () => { s.view = 'held'; draw(); });
    } catch (e) {
      s.job = null;
      draw();
      failed(e);
    }
  }
  async function settle(op, ids) {
    s.job = op;
    draw();
    try {
      const r = await ask(op, {ids});
      s.held = r.held;
      s.job = null;
      const bad = r.done.find(o => o.error), good = r.done.filter(o => !o.error);
      draw();
      if (bad) toast(t('error.' + bad.error));
      else toast(op === 'purge' ? t('ui.purged', {size: size(sum(good))}) : t('ui.restored'));
      if (op === 'restore') await scan();
    } catch (e) {
      s.job = null;
      draw();
      failed(e);
    }
  }
  function purge(id) {
    const list = s.held.filter(h => id === 'all' || h.id === id);
    purge.ids = list.map(h => h.id);
    dialog(`<h1>${t('ui.purge_title', {size: size(list.reduce((n, h) => n + h.residue.bytes, 0))})}</h1><p>${t('ui.purge_text')}</p><div class="end"><button class="plain" data-do="close" autofocus>${t('ui.cancel')}</button><button class="danger" data-do="purge">${t('ui.purge')}</button></div>`);
  }
  const acts = {
    scan: () => scan(), stop: () => ask('stop'), close, clean, connect: () => connect(),
    copy: (_, b) => copy(b),
    held: () => { s.view = 'held'; draw(); }, residue: () => { s.view = 'residue'; draw(); },
    clear: () => { s.query = ''; s.age = 0; s.agent = ''; core(); main(); },
    unpick: () => { s.picked.clear(); list(); tray(); },
    purge: () => { close(); settle('purge', purge.ids); },
    wide: () => dialog(`<h1>${t('ui.wide')}</h1><p>${t('ui.wide_text')}</p><div class="stack"><button class="plain" data-do="folder">${t('ui.wide_folder')}</button><button class="plain" data-do="everywhere">${t('ui.wide_all')}</button></div><div class="end"><button class="text" data-do="close">${t('ui.cancel')}</button></div>`),
    folder: async () => { const p = await ask('choose').catch(failed); if (p) { close(); s.view = 'residue'; scan({search: [p]}); } },
    everywhere: () => { close(); s.view = 'residue'; scan({everywhere: true}); },
  };
  document.addEventListener('click', e => {
    const b = e.target.closest('button,input[type=checkbox]');
    if (!b || b.disabled) return;
    const d = b.dataset;
    if (d.do) acts[d.do](e, b);
    else if (d.lang) { s.lang = d.lang; keep(draw); ask('language', {lang: s.lang}).catch(failed); }
    else if (d.project) { s.project = d.project === 'all' ? undefined : core.list[d.project].path; s.view = 'residue'; s.shown = {}; keep(() => { top(); core(); main(); tray(); }); $('#main').scrollTop = 0; }
    else if (d.pick) { s.picked.has(d.pick) ? s.picked.delete(d.pick) : s.picked.add(d.pick); keep(() => { list(); tray(); }); }
    else if (d.more) { s.open.has(d.more) ? s.open.delete(d.more) : s.open.add(d.more); keep(list); }
    else if (d.all) { const mine = matching().filter(r => group(r) === d.all), all = mine.every(r => s.picked.has(r.id)); mine.forEach(r => all ? s.picked.delete(r.id) : s.picked.add(r.id)); keep(() => { list(); tray(); }); }
    else if (d.show) { s.shown[d.show] = (s.shown[d.show] ?? PAGE) + PAGE * 5; list(); }
    else if (d.open) ask('open', {id: d.open, part: d.part === undefined ? null : Number(d.part)}).catch(failed);
    else if (d.restore) settle('restore', [d.restore]);
    else if (d.purge) purge(d.purge);
  });
  document.addEventListener('input', e => {
    if (e.target.id === 'query') { s.query = e.target.value; s.shown = {}; core(); list(); }
  });
  document.addEventListener('change', e => {
    if (e.target.id === 'agent') s.agent = e.target.value;
    else if (e.target.id === 'age') s.age = Number(e.target.value);
    else if (e.target.id === 'client') { connect(e.target.value); $('#client').focus(); return; }
    else return;
    e.target.classList.toggle('on', !!e.target.value && e.target.value !== '0');
    s.shown = {};
    core(); list();
  });
  document.addEventListener('contextmenu', e => e.preventDefault());
  draw();
  return {answer, progress, scan, state: s, start: scan()};
})();
