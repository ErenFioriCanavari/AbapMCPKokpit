'use strict';
// SAP Kokpit arayüzü. Arka uç (Rust) komutları: window.__TAURI__.core.invoke

const { invoke } = window.__TAURI__.core;

const state = {
  customers: [],
  statuses: {},        // id -> { systems: {ad: {ok, ms}}, cloud: {ok, ms} | null } ; yoksa kontrol sürüyor
  view: 'home',        // 'home' | müşteri id
  tab: 'sistemler',    // 'sistemler' | 'kullanim' | 'degisiklikler' | 'kurallar' | 'yedekler'
  query: '',
  editing: null,       // { key: 'id|sistem', draft: [...] }
  rules: {},           // id -> CLAUDE.md metni
  backups: {},         // id -> [{ ad, zaman, dosya }]
  lastCheck: null,
  palette: { musteri: [], sirket: [] },
  months: [],          // [{ ay, arac, yer, istek, token, agirlik }] ; uzun dönem geçmişi
  vsp: null,           // { surum, klasorler: [[klasör, sürüm, eski mi]] }
  loginFailed: {},     // 'id|sistem' -> true: SAP girişi reddetti, yeniden denemeden önce sorulur
  usage: null,         // [{ ad, var, plan, limitler, urunler, limitZamaniMs, satirlar }] ; yoksa okunuyor
  usageDays: 7,        // Kullanım sayfasındaki dönem: 1 | 7 | 30
  usageBusy: false,
  update: null,        // { surum, notlar } ; yeni sürüm varsa
};

// ---------- Yardımcılar ----------

const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

/** Aramada I, İ, ı ve i aynı sayılır: Türkçe küçültme "ISD"yi "ısd" yapar ve "isd" araması bulamazdı. */
const fold = (s) => String(s ?? '').replace(/[İIı]/g, 'i').toLowerCase();

const ICON = {
  gauge: '<svg viewBox="0 0 16 16"><path d="M3 12.5a6 6 0 1 1 10 0"/><line x1="8" y1="9.5" x2="10.8" y2="6"/></svg>',
  home: '<svg viewBox="0 0 16 16"><path d="M2.5 7.2 8 2.5l5.5 4.7V13a.5.5 0 0 1-.5.5H10V10H6v3.5H3a.5.5 0 0 1-.5-.5z"/></svg>',
  code: '<svg viewBox="0 0 16 16"><polyline points="5.5 4.5 2 8 5.5 11.5"/><polyline points="10.5 4.5 14 8 10.5 11.5"/></svg>',
  term: '<svg viewBox="0 0 16 16"><rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><polyline points="4.5 6.5 6.5 8 4.5 9.5"/><line x1="8" y1="10" x2="11" y2="10"/></svg>',
  edit: '<svg viewBox="0 0 16 16"><path d="M10.8 2.7l2.5 2.5-7.8 7.8-3 .5.5-3z"/></svg>',
  trash: '<svg viewBox="0 0 16 16"><path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4M6.7 6.5v4.5M9.3 6.5v4.5"/></svg>',
  folder: '<svg viewBox="0 0 16 16"><path d="M1.5 4.5v8h13v-6.5h-6.5l-1.5-1.5z"/></svg>',
  key: '<svg viewBox="0 0 20 20"><circle cx="7" cy="12" r="3.5"/><path d="m9.5 9.5 6-6M13.5 5.5l2 2M12 7l1.5 1.5"/></svg>',
  pkg: '<svg viewBox="0 0 20 20"><path d="M3 6.5 10 3l7 3.5v7L10 17l-7-3.5z"/><path d="M3 6.5 10 10l7-3.5M10 10v7"/></svg>',
  shield: '<svg viewBox="0 0 20 20"><path d="M10 2.5 3.5 5v4.5c0 4 2.8 7 6.5 8 3.7-1 6.5-4 6.5-8V5z"/></svg>',
  lock: '<svg viewBox="0 0 16 16"><rect x="3.5" y="7" width="9" height="6.5" rx="1"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/></svg>',
  x: '<svg viewBox="0 0 10 10"><line x1="2" y1="2" x2="8" y2="8"/><line x1="8" y1="2" x2="2" y2="8"/></svg>',
  eye: '<svg viewBox="0 0 16 16"><path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"/><circle cx="8" cy="8" r="2"/></svg>',
  info: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.5"/><line x1="8" y1="7" x2="8" y2="11"/><circle cx="8" cy="4.8" r=".4"/></svg>',
  check: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.5"/><polyline points="5 8.2 7 10 11 6"/></svg>',
  err: '<svg viewBox="0 0 16 16"><circle cx="8" cy="8" r="6.5"/><line x1="5.5" y1="5.5" x2="10.5" y2="10.5"/><line x1="10.5" y1="5.5" x2="5.5" y2="10.5"/></svg>',
  cloud: '<svg viewBox="0 0 20 20"><path d="M6 15.5h8.5a3.5 3.5 0 0 0 .3-7A5 5 0 0 0 5 9.5a3 3 0 0 0 1 6z"/></svg>',
  server: '<svg viewBox="0 0 20 20"><rect x="3" y="3.5" width="14" height="5.5" rx="1.2"/><rect x="3" y="11" width="14" height="5.5" rx="1.2"/><circle cx="6" cy="6.25" r=".6"/><circle cx="6" cy="13.75" r=".6"/></svg>',
};

function initials(id) {
  const parts = id.split(/[-_\s]+/).filter(Boolean);
  return (parts.length > 1 ? parts[0][0] + parts[1][0] : id.slice(0, 2)).toLocaleUpperCase('tr');
}

function hostOf(url) {
  try { return new URL(url).host; } catch { return url || '—'; }
}

function kindLabel(c) {
  if (c.kind === 'cloud') return 'Public Cloud';
  if (c.kind === 'onprem') return 'On-premise';
  return 'Bilinmiyor';
}

/** Müşterinin tüm uçları (sistemler + cloud portu) için toplu durum. */
function aggregate(c) {
  const st = state.statuses[c.id];
  const total = c.systems.length + (c.cloud ? 1 : 0);
  if (!st) return { cls: 'wait', ok: 0, total };
  let ok = c.systems.filter((s) => st.systems[s.name]?.ok).length;
  if (c.cloud && st.cloud?.ok) ok++;
  const cls = total === 0 ? '' : ok === total ? 'ok' : ok === 0 ? 'bad' : 'part';
  return { cls, ok, total };
}

function toast(msg, kind = 'ok') {
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.innerHTML = (kind === 'err' ? ICON.err : ICON.check) + `<div>${esc(msg)}</div>`;
  $('#toasts').append(el);
  setTimeout(() => { el.classList.add('out'); setTimeout(() => el.remove(), 250); }, kind === 'err' ? 6000 : 3200);
}

async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    toast(String(e), 'err');
    throw e;
  }
}

// ---------- Veri ----------

async function loadCustomers() {
  state.customers = await call('musteriler');
  state.backups = {};
  render();
}

async function checkOne(c) {
  try {
    state.statuses[c.id] = await invoke('durum', { id: c.id });
  } catch {
    state.statuses[c.id] = { systems: {}, cloud: null };
  }
  render();
}

async function checkAll(clear = false) {
  // Otomatik kontrolde eski sonuçlar yenisi gelene kadar ekranda kalsın (titreme olmasın).
  if (clear) { state.statuses = {}; render(); }
  await Promise.all(state.customers.map(checkOne));
  state.lastCheck = new Date();
  renderFooter();
}

async function refresh() {
  checkUpdate();
  loadUsage(true);
  state.rules = {}; // CLAUDE.md de yeniden okunsun
  await loadCustomers();
  await checkAll(true);
}

// ---------- Güncelleme ve ilk kurulum ----------

/** Yeni sürüm varsa butonu gösterir. İnternet yoksa sessiz kalır; neden, sürüm yazısının ipucunda durur. */
async function checkUpdate() {
  try {
    state.update = await invoke('guncelleme_bak');
    $('#version').title = state.update ? '' : 'Yeni sürüm yok';
  } catch (e) {
    $('#version').title = `Güncelleme denetlenemedi: ${e}`;
  }
  $('#btn-update').hidden = !state.update;
  if (state.update) $('#btn-update').textContent = `Güncelle (${state.update.surum})`;
}

async function installUpdate() {
  const u = state.update;
  const ok = await confirmDialog({
    title: `Sürüm ${u.surum} kurulsun mu?`,
    text: 'Kokpit kapanıp yeni sürümle yeniden açılır. Müşterileriniz, ayarlarınız ve şifreleriniz değişmez.',
    extra: u.notlar ? `<div class="md">${markdown(u.notlar)}</div>` : '',
    ok: 'Güncelle',
  });
  if (!ok) return;
  const b = $('#btn-update');
  b.disabled = true;
  b.textContent = 'İndiriliyor…';
  try { await call('guncelle_kur'); } catch { b.disabled = false; checkUpdate(); }
}

/** MCP klasörü yokken (yeni bilgisayar) gösterilen ekran. */
function renderSetup(dir) {
  document.body.classList.add('setup');
  $('#main').innerHTML = `
    <form id="setup-form" class="setup-box">
      <h1>SAP Kokpit'i kuralım</h1>
      <p>Bu klasör oluşturulur, gerekli dosyalar indirilir (yaklaşık 30 MB) ve masaüstüne kısayol konur. Sonra SAP sistemlerinizi ekleyebilirsiniz.</p>
      <label class="field"><span>Klasör</span><div class="input"><input id="setup-dir" value="${esc(dir)}" autocomplete="off" spellcheck="false"></div></label>
      <div class="error" id="setup-err"></div>
      <button type="submit" class="btn accent">Kur</button>
    </form>`;
  $('#setup-form').onsubmit = async (e) => {
    e.preventDefault();
    const b = $('#setup-form button');
    b.disabled = true;
    b.textContent = 'İndiriliyor, birkaç dakika sürebilir…';
    $('#setup-err').textContent = '';
    try {
      await invoke('kur', { klasor: $('#setup-dir').value });
    } catch (err) {
      $('#setup-err').textContent = String(err);
      b.disabled = false;
      b.textContent = 'Kur';
    }
  };
}

// ---------- Kenar çubuğu ----------

function renderNav() {
  const q = fold(state.query);
  const match = (c) => !q || fold(`${c.id} ${c.label} ${c.summary}`).includes(q);
  const item = (c) => {
    const a = aggregate(c);
    const sub = c.kind === 'cloud' ? 'Public Cloud' : `${kindLabel(c)} · ${c.systems.length} sistem`;
    return `
      <button class="nav-item ${state.view === c.id ? 'active' : ''}" data-view="${esc(c.id)}" style="--item-c:${esc(c.color)};--on-c:${readable(c.color)}">
        <span class="nav-swatch">${esc(initials(c.id))}</span>
        <span class="nav-text"><div class="nav-title">${esc(c.id)}</div><div class="nav-sub">${c.problems.length ? '<span style="color:var(--bad)">Ayar hatası</span>' : esc(sub)}</div></span>
        <span class="dot ${a.cls}" title="${a.ok}/${a.total} port açık"></span>
      </button>`;
  };
  const own = state.customers.filter((c) => !c.isCustomer && match(c));
  const cust = state.customers.filter((c) => c.isCustomer && match(c));
  $('#nav').innerHTML = `
    <button class="nav-item ${state.view === 'home' ? 'active' : ''}" data-view="home">
      <span class="nav-swatch home">${ICON.home}</span>
      <span class="nav-text"><div class="nav-title">Genel bakış</div></span>
    </button>
    ${usageNav()}
    ${own.length ? `<div class="nav-group">Şirket içi</div>${own.map(item).join('')}` : ''}
    ${cust.length ? `<div class="nav-group">Müşteriler</div>${cust.map(item).join('')}` : ''}
    ${!own.length && !cust.length ? '<div class="nav-group">Sonuç yok</div>' : ''}`;
}

function renderFooter() {
  $('#last-check').textContent = state.lastCheck
    ? `Son kontrol ${state.lastCheck.toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' })}`
    : 'Kontrol ediliyor…';
}

// ---------- Genel bakış ----------

/** Eski vsp.exe kullanan klasör varsa güncelleme önerir. */
function vspNote() {
  const old = (state.vsp?.klasorler || []).filter((k) => k[2]);
  if (!old.length) return '';
  return `<div class="note warn" style="margin-top:16px;align-items:center">${ICON.info}<div style="flex:1">${old.map((k) => `${esc(k[0])} (${esc(k[1])})`).join(', ')} eski vsp sürümünü kullanıyor. Kokpit'in önerdiği sürüm: ${esc(state.vsp.surum)}.</div><button class="btn small" data-vsp-update>Hepsini güncelle</button></div>`;
}

const loadVsp = () => invoke('vsp_durumu').then((v) => { state.vsp = v; render(); }).catch(() => {});

function renderHome() {
  const cs = state.customers;
  const systems = cs.flatMap((c) => c.systems.map((s) => ({ c, s })));
  let reachOk = 0, reachTotal = 0, checking = false;
  for (const c of cs) {
    const a = aggregate(c);
    reachOk += a.ok; reachTotal += a.total;
    if (a.cls === 'wait') checking = true;
  }
  const vaultSys = systems.filter(({ s }) => s.credTarget || s.plainPassword);
  const vaultOk = vaultSys.filter(({ s }) => s.credSaved).length;
  const ro = systems.filter(({ s }) => s.readOnly).length;
  const pct = (a, b) => (b ? Math.round((a / b) * 100) : 0);

  const stat = (label, val, total, barPct, color) => `
    <div class="stat">
      <div class="stat-label">${label}</div>
      <div class="stat-value">${val}${total !== null ? ` <small>/ ${total}</small>` : ''}</div>
      ${barPct !== null ? `<div class="bar"><i style="width:${barPct}%;${color ? `background:${color}` : ''}"></i></div>` : ''}
    </div>`;

  const tile = (c) => {
    const st = state.statuses[c.id];
    const rows = c.systems.map((s) => {
      const r = st?.systems[s.name];
      return `<div class="tile-row"><span class="dot ${!st ? 'wait' : r?.ok ? 'ok' : 'bad'}"></span>
        <span class="grow">${esc(s.name)} · <span class="mono">${esc(hostOf(s.url))}</span></span>
        ${s.readOnly ? '<span class="badge">Salt okunur</span>' : ''}
        ${r?.ok ? `<span class="ms">${r.ms} ms</span>` : ''}</div>`;
    });
    if (c.cloud) {
      const r = st?.cloud;
      rows.push(`<div class="tile-row"><span class="dot ${!st ? 'wait' : r?.ok ? 'ok' : 'bad'}"></span>
        <span class="grow">ADT MCP · <span class="mono">port ${esc(c.cloud.port)}</span></span>
        <span class="badge">${r?.ok ? 'Açık' : st ? 'Kapalı' : '…'}</span></div>`);
    }
    return `
      <button class="tile" data-view="${esc(c.id)}" style="--item-c:${esc(c.color)};--on-c:${readable(c.color)}">
        <div class="tile-head">
          <span class="nav-swatch">${esc(initials(c.id))}</span>
          <div><div class="tile-name">${esc(c.id)}</div><div class="tile-kind">${c.isCustomer ? 'Müşteri' : 'Şirket içi'} · ${kindLabel(c)}${customerShares(c.id).filter(([, s]) => s.hafta >= 0.5).map(([t, s]) => ` · ${t.ad}: haftalık hakkın %${pctText(s.hafta)}'i`).join('')}</div></div>
        </div>
        ${rows.join('') || '<div class="tile-row">Bağlantı tanımı yok</div>'}
        ${c.problems.length ? `<div class="tile-row" title="${esc(c.problems.join('\n'))}"><span class="badge bad">Ayar hatası</span><span class="grow">${esc(c.problems[0])}</span></div>` : ''}
      </button>`;
  };

  return `
    <div class="page">
      <h1 class="page-title">Genel bakış</h1>
      <p class="page-sub">${cs.length} klasör · ${systems.length} SAP bağlantısı${cs.some((c) => c.cloud) ? ` · ${cs.filter((c) => c.cloud).length} Public Cloud` : ''}</p>
      <div class="stats">
        ${stat('Açık portlar', checking ? '…' : reachOk, reachTotal, checking ? 0 : pct(reachOk, reachTotal))}
        ${stat('Şifresi Windows kasasında', vaultOk, vaultSys.length, pct(vaultOk, vaultSys.length), vaultOk < vaultSys.length ? 'var(--warn)' : '')}
        ${stat('Salt okunur bağlantı', ro, systems.length, pct(ro, systems.length), 'var(--accent)')}
        ${stat('Müşteri / şirket içi', `${cs.filter((c) => c.isCustomer).length} / ${cs.filter((c) => !c.isCustomer).length}`, null, null)}
      </div>
      ${vspNote()}
      <div class="section-title">Şirket içi sistemler</div>
      <div class="tiles">${cs.filter((c) => !c.isCustomer).map(tile).join('') || '<div class="empty">Yok</div>'}</div>
      <div class="section-title">Müşteri sistemleri</div>
      <div class="tiles">${cs.filter((c) => c.isCustomer).map(tile).join('') || '<div class="empty">Yok</div>'}</div>
    </div>`;
}

// ---------- Kullanım (Claude, Codex) ----------

const USAGE = '#kullanim'; // klasör adı olamaz, müşterilerle karışmaz

/** Kayıtları okur; `fresh` ise önce Claude'dan güncel kalan hakkı ister. */
async function loadUsage(fresh = false, loud = false) {
  if (state.usageBusy) return;
  state.usageBusy = true;
  render();
  if (fresh) await invoke('kullanim_tazele').catch((e) => { if (loud) toast(String(e), 'err'); });
  try {
    const r = await invoke('kullanim_oku');
    state.usage = r.araclar;
    state.months = r.aylar;
    if (r.uyari && loud) toast(r.uyari, 'err');
    checkAlerts();
  } catch (e) {
    state.usage ??= [];
    if (loud) toast(String(e), 'err');
  }
  state.usageBusy = false;
  render();
}

/** Claude'un kalan hak bilgisi 5 dakikadan eski mi? */
const usageStale = () => {
  const c = state.usage?.find((t) => t.ad === 'Claude');
  return !!c?.var && Date.now() - (c.limitZamaniMs ?? 0) > 300000;
};

/** Bilgi alındıktan sonra sınır sıfırlandıysa eldeki yüzde artık geçersizdir. */
const limitOld = (l) => l.sifirlanmaMs !== null && l.sifirlanmaMs <= Date.now();
const limitLeft = (l) => Math.max(0, Math.round(100 - l.yuzde));
const limitState = (l) => (l.yuzde >= 90 ? 'bad' : l.yuzde >= 75 ? 'warn' : 'ok');

const pctText = (p) => (p > 0 && p < 1 ? '<1' : String(Math.round(p)));

/** Sınır, bugüne kadarki ortalama hızla ne zaman dolar? Dönemin başında tahmin güvenilir olmadığı için verilmez. */
function forecast(l, at) {
  if (!l.sifirlanmaMs || !l.sureMs || !at || limitOld(l) || l.yuzde <= 0) return null;
  if (l.yuzde >= 100) return { text: 'Hak bitti', bad: true };
  const elapsed = at - (l.sifirlanmaMs - l.sureMs);
  if (elapsed < l.sureMs * 0.1) return null;
  const end = at + ((100 - l.yuzde) / l.yuzde) * elapsed;
  if (end >= l.sifirlanmaMs) return { text: 'Bu hızla sıfırlanana kadar yeter', bad: false };
  return { text: end <= Date.now() ? 'Bu hızla bitmek üzere' : `Bu hızla ${clock(end)} biter`, bad: true, end };
}

/** Haftalık hakkın müşterilere dağılımı: { yer: { hafta, bugun } } (hakkın yüzdesi, yaklaşık). */
function weeklyShares(t) {
  const l = t.limitler.find((x) => x.ad === 'Haftalık');
  if (!l || !l.sifirlanmaMs || !l.sureMs || limitOld(l)) return {};
  // Claude, haftalık hakkın ne kadarının Claude Code'a gittiğini ayrıca bildirir (sohbet vb. hariç).
  const used = t.ad === 'Claude' && t.urunler.length ? t.urunler.find(([ad]) => ad === 'Claude Code')?.[1] ?? 0 : l.yuzde;
  const start = l.sifirlanmaMs - l.sureMs;
  const today = new Date().setHours(0, 0, 0, 0);
  const rows = t.satirlar.filter((r) => r.saatMs >= start);
  const total = rows.reduce((n, r) => n + r.agirlik, 0);
  const out = {};
  if (!total) return out;
  for (const r of rows) {
    const x = (out[r.yer] ??= { hafta: 0, bugun: 0 });
    const p = (r.agirlik / total) * used;
    x.hafta += p;
    if (r.saatMs >= today) x.bugun += p;
  }
  return out;
}

const customerShares = (id) => (state.usage || []).map((t) => [t, weeklyShares(t)[id]]).filter(([, s]) => s);

/** Müşterinin haftalık uyarı sınırı (yüzde); yoksa 0. Yalnızca uyarır, kullanımı durdurmaz. */
const customerLimit = (id) => Number(localStorage.getItem(`sinir:${id}`)) || 0;

/** Eşik aşılınca bir kez Windows bildirimi gönderir. Aynı dönem ve eşik için yinelenmez. */
function checkAlerts() {
  const once = (key, period, title, text) => {
    if (localStorage.getItem(`uyari:${key}`) === period) return;
    localStorage.setItem(`uyari:${key}`, period);
    toast(`${title}. ${text}`, 'err');
    invoke('bildir', { baslik: title, metin: text }).catch(() => {});
  };
  for (const t of state.usage || []) {
    for (const l of t.limitler) {
      if (limitOld(l) || !l.sifirlanmaMs) continue;
      const period = String(Math.round(l.sifirlanmaMs / 3600000)); // sıfırlanma saniyesi her okumada oynayabilir
      const level = [90, 75].find((x) => l.yuzde >= x);
      if (!level) continue;
      const f = forecast(l, t.limitZamaniMs);
      once(`${t.ad}|${l.ad}|${level}`, period, `${t.ad}: ${l.ad} hakkının %${Math.round(l.yuzde)}'i kullanıldı`, `${f ? `${f.text}. ` : ''}${clock(l.sifirlanmaMs)} sıfırlanır.`);
      if (level === 90) localStorage.setItem(`uyari:${t.ad}|${l.ad}|75`, period);
    }
    const week = t.limitler.find((x) => x.ad === 'Haftalık');
    for (const [yer, s] of Object.entries(weeklyShares(t))) {
      const max = customerLimit(yer);
      if (max && s.hafta >= max) once(`${t.ad}|musteri|${yer}|${max}`, String(Math.round(week.sifirlanmaMs / 3600000)), `${yer} haftalık sınırını aştı`, `${t.ad} hakkınızın yaklaşık %${pctText(s.hafta)}'i bu müşteriye gitti (sınır %${max}).`);
    }
  }
}

/** Araç için en az kalan sınır; kenar çubuğunda o görünür. */
const tightest = (t) => t.limitler.filter((l) => !limitOld(l)).sort((a, b) => b.yuzde - a.yuzde)[0];

function usageNav() {
  const known = (state.usage || []).map((t) => [t, tightest(t)]).filter(([, l]) => l);
  const sub = known.map(([t, l]) => `${t.ad} %${limitLeft(l)} kaldı`).join(' · ') || 'Claude ve Codex';
  const worst = known.map(([, l]) => l).sort((a, b) => b.yuzde - a.yuzde)[0];
  const cls = worst && { ok: '', warn: 'part', bad: 'bad' }[limitState(worst)];
  return `
    <button class="nav-item ${state.view === USAGE ? 'active' : ''}" data-view="${USAGE}">
      <span class="nav-swatch home">${ICON.gauge}</span>
      <span class="nav-text"><div class="nav-title">Kullanım</div><div class="nav-sub">${esc(sub)}</div></span>
      ${cls ? `<span class="dot ${cls}" title="Kullanım hakkı azalıyor"></span>` : ''}
    </button>`;
}

function clock(ms) {
  const d = new Date(ms);
  const time = d.toLocaleTimeString('tr-TR', { hour: '2-digit', minute: '2-digit' });
  const day = (x) => new Date(x).toDateString();
  if (day(ms) === day(Date.now())) return `bugün ${time}`;
  if (day(ms) === day(Date.now() + 86400000)) return `yarın ${time}`;
  return `${d.toLocaleDateString('tr-TR', { day: 'numeric', month: 'long' })} ${time}`;
}

function short(n) {
  const f = (x, u) => `${x.toLocaleString('tr-TR', { maximumFractionDigits: x < 10 ? 1 : 0 })} ${u}`;
  return n >= 1e9 ? f(n / 1e9, 'Mr') : n >= 1e6 ? f(n / 1e6, 'Mn') : n >= 1e3 ? f(n / 1e3, 'B') : String(n);
}

function limitCard(l, at) {
  if (limitOld(l)) return `<div class="stat"><div class="stat-label">${esc(l.ad)}</div><div class="stat-value">Sıfırlandı</div><div class="stat-note">Yeni oran, ilk kullanımdan veya tazelemeden sonra görünür.</div></div>`;
  const st = limitState(l);
  const f = forecast(l, at);
  const badge = { ok: '', warn: '<span class="badge warn">Azalıyor</span>', bad: '<span class="badge bad">Bitmek üzere</span>' }[st];
  return `
    <div class="stat">
      <div class="stat-label">${esc(l.ad)} ${badge}</div>
      <div class="stat-value">%${limitLeft(l)} <small>kaldı</small></div>
      <div class="bar" title="%${Math.round(l.yuzde)} kullanıldı"><i style="width:${Math.min(100, l.yuzde)}%;background:var(--${st === 'ok' ? 'accent' : st})"></i></div>
      <div class="stat-note">%${Math.round(l.yuzde)} kullanıldı${l.sifirlanmaMs ? ` · ${clock(l.sifirlanmaMs)} sıfırlanır` : ''}</div>
      ${f ? `<div class="stat-note" ${f.bad ? 'style="color:var(--warn)"' : ''}>${esc(f.text)}</div>` : ''}
    </div>`;
}

/** Satırları bir alana (yer, model) göre toplar; payı büyük olan önce. */
function sumBy(rows, key) {
  const m = new Map();
  for (const r of rows) {
    const x = m.get(r[key]) ?? { ad: r[key], istek: 0, token: 0, agirlik: 0 };
    x.istek += r.istek; x.token += r.token; x.agirlik += r.agirlik;
    m.set(r[key], x);
  }
  return [...m.values()].sort((a, b) => b.agirlik - a.agirlik);
}

function usageTable(title, rows, week = null) {
  const total = rows.reduce((n, r) => n + r.agirlik, 0) || 1;
  const pct = (r) => { const p = (r.agirlik / total) * 100; return p > 0 && p < 1 ? '<1' : Math.round(p); };
  return `
    <table class="usage">
      <thead><tr><th>${title}</th><th class="wide">Pay (yaklaşık)</th>${week ? '<th class="n" title="Haftalık hakkın bu müşteriye giden kısmı (yaklaşık)">Haftalık hak</th>' : ''}<th class="n">Yanıt</th><th class="n">Token</th></tr></thead>
      <tbody>${rows.map((r) => `<tr title="${esc(r.ad)}: ${r.token.toLocaleString('tr-TR')} token"><td>${esc(r.ad)}</td>
        <td><div class="share"><div class="bar"><i style="width:${(r.agirlik / total) * 100}%"></i></div><span>%${pct(r)}</span></div></td>
        ${week ? `<td class="n">${week[r.ad] ? `%${pctText(week[r.ad].hafta)}` : '—'}</td>` : ''}<td class="n">${r.istek.toLocaleString('tr-TR')}</td><td class="n">${short(r.token)}</td></tr>`).join('')}</tbody>
    </table>`;
}

function usageTool(t) {
  const open = `<button class="btn" data-usage-page="${t.ad}">Hesap sayfasını aç</button>`;
  const head = `<div class="usage-head"><h2>${t.ad}</h2>${t.plan ? `<span class="badge">${esc(t.plan)}</span>` : ''}<span class="grow">${t.limitZamaniMs ? `Kalan hak: ${clock(t.limitZamaniMs)} itibarıyla` : ''}</span>${open}</div>`;
  if (!t.var) return `${head}<div class="empty">Bu bilgisayarda ${t.ad} kullanımı yok. Kullanmaya başlayınca burada görünür.</div>`;
  const start = state.usageDays === 1 ? new Date().setHours(0, 0, 0, 0) : Date.now() - state.usageDays * 86400000;
  const rows = t.satirlar.filter((r) => r.saatMs >= start);
  const products = t.urunler.length ? `<p class="usage-note">Haftalık hakkın harcandığı yer: ${t.urunler.map(([ad, p]) => `<b>${esc(ad)}</b> %${Math.round(p)}`).join(', ')}. Tablolar yalnızca bu bilgisayardaki ${t.ad === 'Claude' ? 'Claude Code' : t.ad} kullanımını gösterir.</p>` : '';
  return `${head}
    ${t.limitler.length ? `<div class="stats">${t.limitler.map((l) => limitCard(l, t.limitZamaniMs)).join('')}</div>` : '<div class="empty">Kalan hak bilgisi henüz yok.</div>'}
    ${products}
    ${rows.length ? usageTable('Müşteri / klasör', sumBy(rows, 'yer'), Object.keys(weeklyShares(t)).length ? weeklyShares(t) : null) + usageTable('Model', sumBy(rows, 'model')) : '<div class="empty">Bu dönemde kullanım yok.</div>'}`;
}

const monthName = (ay) => new Date(`${ay}-15T12:00:00`).toLocaleDateString('tr-TR', { month: 'long', year: 'numeric' });

/** Saklanan aylık geçmiş; her ay Excel'e aktarılabilir. */
function monthsView() {
  const months = [...new Set(state.months.map((m) => m.ay))].sort().reverse();
  if (!months.length) return '';
  const row = (ay) => {
    const rows = state.months.filter((m) => m.ay === ay);
    const tools = [...new Set(rows.map((m) => m.arac))].map((arac) => {
      const list = rows.filter((m) => m.arac === arac).sort((a, b) => b.agirlik - a.agirlik);
      const total = list.reduce((n, m) => n + m.agirlik, 0) || 1;
      return `<b>${esc(arac)}</b>: ${list.slice(0, 5).map((m) => `${esc(m.yer)} %${pctText((m.agirlik / total) * 100)}`).join(', ')}${list.length > 5 ? '…' : ''}`;
    });
    return `<div class="row"><div class="row-main"><div class="row-label">${esc(monthName(ay))}</div><div class="row-desc">${tools.join(' · ')}</div></div>
      <button class="btn small" data-report="${esc(ay)}">Excel'e aktar</button></div>`;
  };
  return `<div class="usage-head"><h2>Aylar</h2><span class="grow">Claude ve Codex eski kayıtlarını siler; Kokpit günlük toplamları saklar. Yalnızca bu bilgisayardaki kullanım.</span></div>
    <div class="card"><div class="rows" style="border-top:0">${months.map(row).join('')}</div></div>`;
}

const dateTime = (ms) => new Date(ms).toLocaleString('tr-TR', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });

/** Müşteri sayfasındaki Kullanım sekmesi. */
function customerUsage(c) {
  if (!state.usage) return '<div class="empty">Kullanım kayıtları okunuyor…</div>';
  const shares = customerShares(c.id);
  const max = customerLimit(c.id);
  const start = Date.now() - 7 * 86400000;
  const calls = new Map();
  for (const x of state.usage.flatMap((t) => t.cagrilar)) if (x.yer === c.id && x.saatMs >= start) calls.set(x.sunucu, (calls.get(x.sunucu) || 0) + x.adet);
  const sessions = state.usage.flatMap((t) => t.oturumlar.filter((o) => o.yer === c.id).map((o) => ({ ...o, arac: t.ad }))).sort((a, b) => b.agirlik - a.agirlik);
  const total = sessions.reduce((n, o) => n + o.agirlik, 0) || 1;
  const cards = shares.map(([t, s]) => `
    <div class="stat"><div class="stat-label">${t.ad}: haftalık haktan ${max && s.hafta >= max ? '<span class="badge bad">Sınır aşıldı</span>' : ''}</div>
      <div class="stat-value">%${pctText(s.hafta)} <small>bu müşteriye</small></div>
      <div class="bar"><i style="width:${Math.min(100, s.hafta)}%;background:var(--${max && s.hafta >= max ? 'bad' : 'accent'})"></i></div>
      <div class="stat-note">Bugün %${pctText(s.bugun)}</div></div>`).join('');
  return `
    ${cards ? `<div class="stats">${cards}</div>` : '<div class="note">' + ICON.info + '<div>Bu hafta bu müşteride kullanım yok veya kalan hak bilgisi henüz alınmadı.</div></div>'}
    <div class="card" style="margin-top:12px"><div class="rows" style="border-top:0">
      <div class="row"><div class="row-main"><div class="row-label">Haftalık uyarı sınırı</div><div class="row-desc">${max ? `Bu müşteri haftalık hakkın %${max}'ini geçince uyarılırsınız.` : 'Sınır yok.'} Kullanım durdurulmaz.</div></div>
        <button class="btn small" data-limit>${max ? 'Değiştir' : 'Sınır koy'}</button></div>
      <div class="row"><div class="row-main"><div class="row-label">SAP çağrıları (son 7 gün)</div><div class="row-desc">${[...calls].sort((a, b) => b[1] - a[1]).map(([s, n]) => `${esc(s)}: ${n.toLocaleString('tr-TR')}`).join(' · ') || 'Çağrı yok.'}</div></div></div>
    </div></div>
    ${sessions.length ? `<div class="section-title">En çok hak harcayan sohbetler</div>
      <table class="usage"><thead><tr><th>Tarih</th><th>Model</th><th class="n">Müşteri payı</th><th class="n">Yanıt</th><th class="n">Token</th><th style="width:150px"></th></tr></thead>
      <tbody>${sessions.slice(0, 10).map((o) => `<tr><td title="${esc(dateTime(o.bas))} – ${esc(dateTime(o.son))}">${esc(dateTime(o.bas))}</td><td title="${esc(o.model)}">${esc(o.model)}</td>
        <td class="n">%${pctText((o.agirlik / total) * 100)}</td><td class="n">${o.istek.toLocaleString('tr-TR')}</td><td class="n">${short(o.token)}</td>
        <td class="n">${o.arac === 'Claude' ? `<button class="link" data-resume="${esc(o.id)}" title="Sohbeti açacak komutu kopyalar">Komutu kopyala</button>` : ''}</td></tr>`).join('')}</tbody></table>` : ''}
    <p class="usage-note">Yüzdeler yaklaşıktır: haftalık haktan Claude Code'a giden kısım, bu bilgisayardaki kullanıma göre müşterilere dağıtılır. Aynı hesabı başka bir bilgisayarda da kullanıyorsanız o kullanım da buraya dağılır.</p>`;
}

/** Claude'un SAP'de yaptığı değişiklik çağrıları. */
function customerChanges(c) {
  if (!state.usage) return '<div class="empty">Kayıtlar okunuyor…</div>';
  const list = state.usage.flatMap((t) => t.degisiklikler).filter((x) => x.yer === c.id);
  const info = `<div class="note" style="margin-top:16px">${ICON.info}<div>Bu bilgisayardaki Claude kayıtlarından okunur; eski kayıtlar silindikçe liste kısalır. Çağrının gönderildiğini gösterir, SAP'deki kesin durum için sürüm yönetimine ve taşıma isteğine bakın.</div></div>`;
  if (!list.length) return `<div class="empty">Claude bu müşteride kayıtlı bir değişiklik yapmadı.</div>${info}`;
  return `<table class="usage" style="margin-top:0"><thead><tr><th class="n" style="text-align:left;width:130px">Tarih</th><th style="width:110px">Bağlantı</th><th style="width:140px">İşlem</th><th>Nesne</th><th style="width:130px">Taşıma isteği</th><th style="width:120px">Sonuç</th></tr></thead>
    <tbody>${list.slice(0, 300).map((x) => `<tr><td>${esc(dateTime(x.ms))}</td><td>${esc(x.sunucu)}</td><td>${esc(x.islem)}</td><td class="mono" title="${esc(x.nesne)}">${esc(x.nesne || '—')}</td><td class="mono">${esc(x.tasima || '—')}</td>
      <td>${x.hata ? '<span class="badge bad">Hata</span>' : '<span class="badge">Gönderildi</span>'}</td></tr>`).join('')}</tbody></table>
    ${list.length > 300 ? `<p class="usage-note">Son 300 değişiklik gösteriliyor (toplam ${list.length.toLocaleString('tr-TR')}).</p>` : ''}${info}`;
}

function renderUsage() {
  const period = (d, label) => `<button class="btn ${state.usageDays === d ? 'accent' : ''}" data-days="${d}" aria-pressed="${state.usageDays === d}">${label}</button>`;
  return `
    <div class="page">
      <h1 class="page-title">Kullanım</h1>
      <p class="page-sub">Ne kadar hakkınız kaldı ve nerede harcandı.</p>
      <div class="usage-bar">${period(1, 'Bugün')}${period(7, 'Son 7 gün')}${period(30, 'Son 30 gün')}<span class="grow"></span>
        <button class="btn" data-usage-refresh ${state.usageBusy ? 'disabled' : ''}>${state.usageBusy ? 'Okunuyor…' : 'Tazele'}</button></div>
      ${state.usage ? state.usage.map(usageTool).join('') : '<div class="empty">Kullanım kayıtları okunuyor…</div>'}
      ${monthsView()}
      <div class="usage-head"><h2>GitHub Copilot</h2><span class="grow">Kullanım bilgisini bilgisayara kaydetmez; GitHub hesabınızdan görülür.</span><button class="btn" data-usage-page="Copilot">Hesap sayfasını aç</button></div>
      <p class="usage-note">Pay, model ve token türlerinin fiyat oranlarıyla hesaplanan bir tahmindir; sağlayıcının kesin hesabı değildir. Token sayısına önbellekten okunanlar da dahildir.</p>
    </div>`;
}

// ---------- Müşteri ayrıntısı ----------

function statusPill(r, checking, okText = 'Port açık', badText = 'Port kapalı') {
  if (checking) return '<span class="pill"><span class="dot wait"></span>Kontrol ediliyor</span>';
  return r?.ok
    ? `<span class="pill ok"><span class="dot ok"></span>${okText} <span class="ms">${r.ms} ms</span></span>`
    : `<span class="pill bad"><span class="dot bad"></span>${badText}</span>`;
}

function systemCard(c, s) {
  const st = state.statuses[c.id];
  const key = `${c.id}|${s.name}`;
  const editing = state.editing?.key === key;
  const locked = s.readOnlySource !== 'env';
  const launcher = { exe: 'Windows kasası', node: 'Kasa (eski başlatıcı)', dogrudan: 'Doğrudan vsp' }[s.launcher] || s.launcher;

  const pkgView = s.packages.length
    ? s.packages.map((p) => `<span class="chip">${esc(p)}</span>`).join('')
    : '<span class="row-desc">Kısıt yok: tüm paketlere erişim</span>';
  const pkgEdit = `${state.editing?.draft.map((p, i) => `<span class="chip">${esc(p)}<button data-chip-del="${i}" title="Kaldır">${ICON.x}</button></span>`).join('') ?? ''}
    <input class="chip-input" id="chip-input" placeholder="Paket ekle ↵" spellcheck="false">`;

  let credRow = '';
  if (s.plainPassword) {
    const adim = !s.credTarget ? 'Bu sistem Windows kasasını kullanmıyor; .mcp.json önce vsp-baslat.exe ile düzenlenmeli.'
      : s.credSaved ? 'Kasada kayıt var; .env dosyasındaki şifre satırını silin.'
      : 'Önce şifreyi kasaya girin, sonra .env dosyasındaki şifre satırını silin.';
    credRow = `<div class="row"><span class="row-icon">${ICON.key}</span><div class="row-main">
      <div class="row-label">Şifre</div><div class="row-desc" style="color:var(--bad)">.env dosyasında açık metin olarak duruyor. ${adim}</div></div>
      ${s.credTarget ? `<button class="btn small" data-pw="${esc(s.name)}">${s.credSaved ? 'Şifreyi değiştir' : 'Şifre gir'}</button>` : ''}</div>`;
  } else if (s.credTarget) {
    credRow = `<div class="row"><span class="row-icon">${ICON.key}</span><div class="row-main">
        <div class="row-label">Windows kasası</div>
        <div class="row-desc">${s.credSaved ? `Kayıtlı · ${esc(s.credUser)} · <code>${esc(s.credTarget)}</code>` : `<span style="color:var(--bad)">Şifre girilmemiş; bağlantı açılmaz.</span>`}</div>
      </div>
      ${s.credSaved ? `<button class="btn small" data-test="${esc(s.name)}" title="Kasadaki şifreyle bir kez giriş dener">Bağlantıyı dene</button><button class="btn small" data-pw-del="${esc(s.name)}">Şifreyi sil</button>` : ''}
      <button class="btn small" data-pw="${esc(s.name)}">${s.credSaved ? 'Şifreyi değiştir' : 'Şifre gir'}</button></div>`;
  }

  return `
    <div class="card">
      <div class="card-head">
        <span class="row-icon">${ICON.server}</span>
        <span class="card-title">${esc(s.name)}</span>
        ${statusPill(st?.systems[s.name], !st, 'Port açık', 'Porta ulaşılamıyor · VPN?')}
        <span class="spacer"></span>
        <label class="switch" title="${locked ? '.mcp.json içinde --read-only ile sabit' : '.env içindeki SAP_READ_ONLY'}">
          ${locked ? `<span class="lock">${ICON.lock}</span>` : ''}Salt okunur
          <input type="checkbox" data-ro="${esc(s.name)}" ${s.readOnly ? 'checked' : ''} ${locked ? 'disabled' : ''}>
        </label>
        <button class="btn small" data-sys-edit="${esc(s.name)}" title="Ad, adres, client ve SID">${ICON.edit} Düzenle</button>
        <button class="btn small danger" data-sys-del="${esc(s.name)}" title="Bu bağlantıyı sil">${ICON.trash} Sil</button>
      </div>
      <div class="facts">
        <div class="fact"><div class="fact-label">Sunucu</div><div class="fact-value with-link" title="${esc(s.url)}"><span>${esc(hostOf(s.url))}</span><button class="link" data-server="${esc(s.name)}">Değiştir</button></div></div>
        <div class="fact"><div class="fact-label">Client</div><div class="fact-value">${esc(s.client || '—')} <button class="link" data-client="${esc(s.name)}">Değiştir</button></div></div>
        <div class="fact"><div class="fact-label">Kullanıcı</div><div class="fact-value">${esc(s.user || '—')}</div></div>
        <div class="fact"><div class="fact-label">Giriş</div><div class="fact-value" style="font-family:var(--font)">${esc(launcher)}</div></div>
      </div>
      <div class="rows">
        <div class="row" style="align-items:flex-start">
          <span class="row-icon" style="margin-top:2px">${ICON.pkg}</span>
          <div class="row-main">
            <div class="row-label">İzinli paketler</div>
            <div class="chips">${editing ? pkgEdit : pkgView}</div>
          </div>
          ${editing
            ? `<button class="btn small" data-pkg-cancel>Vazgeç</button><button class="btn small accent" data-pkg-save="${esc(s.name)}">Kaydet</button>`
            : `<button class="btn small" data-pkg-edit="${esc(s.name)}">Paketleri düzenle</button>`}
        </div>
        ${st && !st.systems[s.name]?.ok ? `<div class="row"><span class="row-icon">${ICON.info}</span><div class="row-main">
          <div class="row-label">Porta ulaşılamıyor</div>
          <div class="row-desc">VPN açıkken de sürüyorsa adres yanlış olabilir.</div></div>
          <button class="btn small" data-addr="${esc(s.name)}">Adresi bul</button></div>` : ''}
        <div class="row"><span class="row-icon">${ICON.shield}</span><div class="row-main">
          <div class="row-label">Güvenlik ayarları</div>
          <div class="badges">
            <span class="badge" title="--insecure / SAP_INSECURE">Sertifika kontrolü: ${s.insecure ? 'atlanıyor' : 'yapılıyor'}</span>
            <span class="badge" title="--allow-transportable-edits / SAP_ALLOW_TRANSPORTABLE_EDITS">${s.readOnly ? 'Yazma kapalı (salt okunur)' : `Taşınabilir paketlerde düzenleme ${s.transportable ? 'açık' : 'kapalı'}`}</span>
          </div></div></div>
        ${credRow}
      </div>
    </div>`;
}

function cloudCard(c) {
  const st = state.statuses[c.id];
  const cl = c.cloud;
  const open = st?.cloud?.ok;
  return `
    <div class="card">
      <div class="card-head">
        <span class="row-icon">${ICON.cloud}</span>
        <span class="card-title">ADT MCP sunucusu</span>
        ${statusPill(st?.cloud, !st, 'Açık', 'Kapalı')}
        <span class="spacer"></span>
        <button class="btn small" data-cloud-edit title="Port, destination ve yazma paketleri">${ICON.edit} Düzenle</button>
      </div>
      <div class="facts">
        <div class="fact"><div class="fact-label">Port</div><div class="fact-value">${esc(cl.port)}</div></div>
        <div class="fact"><div class="fact-label">Destination</div><div class="fact-value">${esc(cl.destination || '—')}</div></div>
        <div class="fact"><div class="fact-label">Yazma paketleri</div><div class="fact-value">${esc(cl.packages || '—')}</div></div>
        <div class="fact"><div class="fact-label">Workspace ayarı</div><div class="fact-value" style="font-family:var(--font)">${cl.enabled ? 'Etkin' : 'Devre dışı'}</div></div>
      </div>
      <div class="rows">${st && !open ? `<div class="row"><span class="row-icon">${ICON.info}</span><div class="row-main">
        <div class="row-label">Sunucu VS Code içinde çalışır</div>
        <div class="row-desc">Workspace'i aç, ardından <b>ABAP: Log On to Destination → ${esc(cl.destination)}</b> ile giriş yap.</div></div>
        <button class="btn small" data-act="vscode">VS Code'u aç</button></div>` : ''}
        <div class="row"><span class="row-icon">${ICON.info}</span><div class="row-main">
          <div class="row-label">Sorun giderme</div>
          <div class="row-desc"><b>PROJECT_NOT_LOGGED_ON</b> veya "No ABAP project found" gelirse giriş yaptıktan sonra sunucuyu yeniden başlatın. <b>invalid bearer token</b> gelirse token'ı denetleyin.</div></div>
          <button class="btn small" data-cloud-check>Token'ı denetle</button>
          <button class="btn small" data-cloud-restart>Sunucuyu yeniden başlat</button></div>
      </div>
    </div>`;
}

function backupTime(z) {
  const m = z.match(/^(\d{4})(\d\d)(\d\d)-(\d\d)(\d\d)(\d\d)$/);
  return m ? `${m[3]}.${m[2]}.${m[1]} ${m[4]}:${m[5]}:${m[6]}` : z;
}

function backupList(c) {
  const list = state.backups[c.id];
  if (list === undefined) {
    call('yedekler', { id: c.id }).catch(() => []).then((l) => { state.backups[c.id] = l; render(); });
    return '<div class="empty">Yükleniyor…</div>';
  }
  if (!list.length) return '<div class="empty">Bu müşteri için yedek yok.</div>';
  return `<div class="card"><div class="rows">${list.map((b) => `
      <div class="row"><span class="row-icon">${ICON.folder}</span><div class="row-main">
        <div class="row-label">${esc(b.dosya)}</div><div class="row-desc">${esc(backupTime(b.zaman))}</div></div>
        <button class="btn small" data-backup="${esc(b.ad)}">Farkı gör</button></div>`).join('')}</div></div>
    <div class="note" style="margin-top:16px">${ICON.info}<div>Kokpitten yapılan her değişiklikten önce yedek alınır. Her dosyanın son 20 yedeği tutulur.</div></div>`;
}

/** Farkı gösterir, onaylanırsa yedeği geri yükler. */
async function restoreBackup(c, b) {
  try {
    const f = await call('yedek_fark', { id: c.id, yedek: b.ad });
    if (f.ayni) return toast(`${b.dosya}: yedek, mevcut dosyayla aynı.`);
    const extra = f.uyarilar.map((u) => `<div class="note warn" style="margin-bottom:8px">${ICON.err}<div>${esc(u)}</div></div>`).join('')
      + `<pre class="diff">${f.satirlar.map((l) => `<span class="${l.tur === '+' ? 'add' : l.tur === '-' ? 'del' : ''}">${esc(l.tur + ' ' + l.metin)}</span>`).join('')}</pre>`;
    const ok = await confirmDialog({
      title: 'Yedek geri yüklensin mi?',
      text: `<b>${esc(c.id)} · ${esc(b.dosya)}</b>, ${esc(backupTime(b.zaman))} tarihli hâline dönecek. Kırmızı satırlar gidecek, yeşil satırlar gelecek. Mevcut dosya önce yedeklenir.${c.isCustomer ? ' <b>Bu bir müşteri sistemi.</b>' : ''}`,
      extra, wide: true, ok: 'Geri yükle', danger: f.uyarilar.length > 0,
    });
    if (!ok) return;
    await call('yedek_geri_yukle', { id: c.id, yedek: b.ad });
    toast(`${c.id}: ${b.dosya} geri yüklendi. Açık Claude oturumlarını yeniden başlatın.`);
    await loadCustomers();
  } catch {}
}

async function deletePassword(c, s) {
  const shared = state.customers.flatMap((x) => x.systems.filter((y) => y.credTarget === s.credTarget).map((y) => `${x.id} · ${y.name}`));
  const ok = await confirmDialog({
    title: 'Şifre kasadan silinsin mi?',
    text: `<code>${esc(s.credTarget)}</code> kaydı silinecek. Yeniden şifre girilene kadar <b>${shared.map(esc).join(', ')}</b> bağlantısı açılmaz. Bu işlem geri alınamaz.`,
    ok: 'Sil', danger: true,
  });
  if (!ok) return;
  try {
    await call('sifre_sil', { id: c.id, sistem: s.name });
    toast(`${c.id} · ${s.name}: şifre Windows kasasından silindi.`);
    await loadCustomers();
  } catch {}
}

const tabButton = (id, label) => `<button class="tab ${state.tab === id ? 'active' : ''}" data-tab="${id}">${label}</button>`;

function renderDetail(c) {
  const a = aggregate(c);
  const tabs = `
    <div class="tabs">
      <button class="tab ${state.tab === 'sistemler' ? 'active' : ''}" data-tab="sistemler">Bağlantılar</button>
      ${tabButton('kullanim', 'Kullanım')}${tabButton('degisiklikler', 'Değişiklikler')}
      ${c.hasRules ? `<button class="tab ${state.tab === 'kurallar' ? 'active' : ''}" data-tab="kurallar">Kurallar (CLAUDE.md)</button>` : ''}
      <button class="tab ${state.tab === 'yedekler' ? 'active' : ''}" data-tab="yedekler">Yedekler</button>
    </div>`;
  let body;
  if (state.tab === 'kurallar' && c.hasRules) {
    body = state.rules[c.id] !== undefined
      ? `<div class="rule-bar"><button class="btn small" data-rules-edit>${ICON.edit} Kuralları düzenle</button></div><div class="md">${markdown(state.rules[c.id])}</div>`
      : '<div class="empty">Yükleniyor…</div>';
    if (state.rules[c.id] === undefined) {
      invoke('kurallar', { id: c.id }).then((t) => { state.rules[c.id] = t; render(); }).catch((e) => { state.rules[c.id] = `Okunamadı: ${e}`; render(); });
    }
  } else if (state.tab === 'kullanim') {
    body = customerUsage(c);
  } else if (state.tab === 'degisiklikler') {
    body = customerChanges(c);
  } else if (state.tab === 'yedekler') {
    body = backupList(c);
  } else {
    body = c.problems.map((p) => `<div class="note warn" style="margin-bottom:12px">${ICON.err}<div>${esc(p)}</div></div>`).join('');
    body += c.systems.map((s) => systemCard(c, s)).join('') + (c.cloud ? cloudCard(c) : '');
    if (!body) body = '<div class="empty">Bu klasörde bağlantı tanımı yok.</div>';
    body += `<div class="note" style="margin-top:16px">${ICON.info}<div>Paket ve salt okunur değişikliklerinden önce dosyanın yedeği <code class="mono">_kokpit\\yedek\\${esc(c.id)}</code> altına alınır. Değişiklik, <b>yeni açılan</b> Claude oturumlarında geçerli olur.</div></div>`;
  }

  return `
    <div class="page" style="--c:${esc(c.color)};--on-c:${readable(c.color)}">
      <div class="hero">
        <div class="hero-mark">${esc(initials(c.id))}</div>
        <div class="hero-body">
          <h1 class="page-title">${esc(c.id)}</h1>
          ${c.summary ? `<div class="hero-summary">${esc(c.summary)}</div>` : ''}
          <div class="badges">
            <span class="badge cust">${c.isCustomer ? 'Müşteri' : 'Şirket içi'}</span>
            <span class="badge">${kindLabel(c)}</span>
            ${a.total ? `<span class="badge ${a.cls === 'ok' ? 'ok' : a.cls === 'wait' ? '' : a.cls === 'part' ? 'warn' : 'bad'}">${a.cls === 'wait' ? 'Kontrol ediliyor' : `${a.ok}/${a.total} port açık`}</span>` : ''}
            ${c.yazmaBitis ? `<span class="badge warn">Yazma izni ${esc(clock(c.yazmaBitis))} kapanır</span>` : ''}
          </div>
        </div>
        <div class="actions">
          <button class="btn primary" data-act="vscode">${ICON.code} VS Code</button>
          <button class="btn" data-act="claude">${ICON.term} Claude terminali</button>
          ${c.workspace ? '<button class="btn" data-color title="VS Code penceresinin ve bu müşterinin rengi"><span class="color-dot"></span>Renk</button>' : ''}
          <button class="btn" data-act="klasor" title="Klasörü Gezgin'de aç">${ICON.folder}</button>
          ${c.systems.length && !c.cloud ? `<button class="btn" data-share title="Ayarları, kullanıcı ve şifre olmadan bir dosyaya aktar">Paylaş</button>` : ''}
          <button class="btn" data-cust-edit title="Müşterinin adını ve türünü değiştir">${ICON.edit} Düzenle</button>
          <button class="btn danger" data-cust-del title="Müşteriyi sil">${ICON.trash} Sil</button>
        </div>
      </div>
      ${tabs}
      ${body}
    </div>`;
}

// ---------- Basit Markdown (CLAUDE.md görüntüleme) ----------

function inline(s) {
  return esc(s)
    .replace(/`([^`]+)`/g, '<code>$1</code>')
    .replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>')
    .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1');
}

function markdown(text) {
  const lines = text.replace(/\r/g, '').split('\n');
  const out = [];
  let i = 0;
  while (i < lines.length) {
    const l = lines[i];
    if (l.startsWith('```')) {
      const buf = [];
      i++;
      while (i < lines.length && !lines[i].startsWith('```')) buf.push(lines[i++]);
      out.push(`<pre><code>${esc(buf.join('\n'))}</code></pre>`);
      i++;
      continue;
    }
    if (l.trim().startsWith('|')) {
      const rows = [];
      while (i < lines.length && lines[i].trim().startsWith('|')) rows.push(lines[i++].trim());
      const cells = (r) => r.replace(/^\||\|$/g, '').split('|').map((x) => x.trim());
      const body = rows.filter((r, k) => !(k === 1 && /^\|?[\s:|-]+\|?$/.test(r)));
      out.push(`<table>${body.map((r, k) => `<tr>${cells(r).map((x) => (k === 0 ? `<th>${inline(x)}</th>` : `<td>${inline(x)}</td>`)).join('')}</tr>`).join('')}</table>`);
      continue;
    }
    const h = l.match(/^(#{1,3})\s+(.*)/);
    if (h) { out.push(`<h${h[1].length}>${inline(h[2])}</h${h[1].length}>`); i++; continue; }
    if (/^\s*([-*]|\d+\.)\s+/.test(l)) {
      const items = [];
      while (i < lines.length && /^\s*([-*]|\d+\.)\s+/.test(lines[i])) {
        const m = lines[i].match(/^(\s*)([-*]|\d+\.)\s+(.*)/);
        const num = /^\d/.test(m[2]);
        items.push(`<li ${num ? `value="${parseInt(m[2], 10)}"` : ''} style="margin-left:${Math.floor(m[1].length / 2) * 18}px;${num ? 'list-style-type:decimal' : ''}">${inline(m[3])}</li>`);
        i++;
      }
      out.push(`<ul>${items.join('')}</ul>`);
      continue;
    }
    if (l.startsWith('>')) { out.push(`<blockquote>${inline(l.replace(/^>\s?/, ''))}</blockquote>`); i++; continue; }
    if (l.trim()) out.push(`<p>${inline(l)}</p>`);
    i++;
  }
  return out.join('');
}

// ---------- İletişim kutuları ----------

function openDialog(html, onMount) {
  const root = $('#modal-root');
  root.innerHTML = `<div class="overlay"><div class="dialog" role="dialog" aria-modal="true">${html}</div></div>`;
  const close = () => { root.innerHTML = ''; };
  root.querySelector('.overlay').addEventListener('mousedown', (e) => { if (e.target.classList.contains('overlay')) close(); });
  root.querySelector('.dialog').addEventListener('keydown', (e) => { if (e.key === 'Escape') close(); });
  onMount?.(root.querySelector('.dialog'), close);
  return close;
}

function confirmDialog({ title, text, extra = '', wide = false, ok = 'Onayla', danger = false, single = false }) {
  return new Promise((resolve) => {
    openDialog(`
      <div class="dialog-body"><h2>${esc(title)}</h2><p>${text}</p>${extra}</div>
      <div class="dialog-foot"><button class="btn" data-no>Vazgeç</button><button class="btn accent ${danger ? 'danger' : ''}" data-yes>${esc(ok)}</button></div>`,
    (d, close) => {
      d.classList.toggle('wide', wide);
      d.querySelector('[data-yes]').onclick = () => { close(); resolve(true); };
      d.querySelector('[data-no]').onclick = () => { close(); resolve(false); };
      d.querySelector('[data-no]').hidden = single;
      d.querySelector(single ? '[data-yes]' : '[data-no]').focus();
      d.addEventListener('keydown', (e) => { if (e.key === 'Escape') resolve(false); });
    });
  });
}

function passwordDialog(c, s) {
  openDialog(`
    <form id="pw-form">
      <div class="dialog-body">
        <h2>${s.credSaved ? 'Şifreyi değiştir' : 'Şifre gir'}</h2>
        <p>${esc(c.id)} · ${esc(s.name)} (${esc(hostOf(s.url))}). Şifre Windows kasasına kaydedilir; hiçbir dosyaya yazılmaz.</p>
        <label class="field"><span>Kullanıcı${s.userLocked ? ' (.mcp.json içinde --user ile sabit)' : ''}</span><div class="input"><input id="pw-user" value="${esc(s.user)}" ${s.userLocked ? 'readonly' : ''} autocomplete="off" spellcheck="false"></div></label>
        <label class="field"><span>Şifre</span><div class="input"><input id="pw-pass" type="password" autocomplete="new-password"><button type="button" id="pw-eye" title="Göster / gizle">${ICON.eye}</button></div></label>
        <div class="error" id="pw-err"></div>
      </div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">Kaydet</button></div>
    </form>`,
  (d, close) => {
    const pass = d.querySelector('#pw-pass');
    d.querySelector('#pw-eye').onclick = () => { pass.type = pass.type === 'password' ? 'text' : 'password'; pass.focus(); };
    d.querySelector('[data-no]').onclick = close;
    (s.user ? pass : d.querySelector('#pw-user')).focus();
    d.querySelector('#pw-form').onsubmit = async (e) => {
      e.preventDefault();
      const user = d.querySelector('#pw-user').value.trim();
      if (!user || !pass.value) { d.querySelector('#pw-err').textContent = 'Kullanıcı ve şifre gerekli.'; return; }
      try {
        await invoke('sifre_kaydet', { id: c.id, sistem: s.name, kullanici: user, sifre: pass.value });
        pass.value = '';
        close();
        toast(`${c.id} · ${s.name}: şifre Windows kasasına kaydedildi. Açık Claude oturumlarını yeniden başlatın.`);
        loadCustomers();
      } catch (err) {
        d.querySelector('#pw-err').textContent = String(err);
      }
    };
  });
}

// ---------- Sistem ekleme ----------

const ROLES = { Dev: 'Geliştirme', Test: 'Test', Prod: 'Canlı' };

/** Client kutusunda önerilenler; başka bir değer de yazılabilir. */
const CLIENTS = ['100', '200', '300', '400', '500', '600', '700', '800'];
const clientInput = (id, value) => `<input id="${id}" value="${esc(value)}" list="${id}-list" maxlength="3" inputmode="numeric" autocomplete="off" spellcheck="false">
  <datalist id="${id}-list">${CLIENTS.map((x) => `<option value="${x}">`).join('')}</datalist>`;

function clientDialog(c, s) {
  openDialog(`
    <form id="cl-form">
      <div class="dialog-body">
        <h2>Client değiştir</h2>
        <p>${esc(c.id)} · ${esc(s.name)} (${esc(hostOf(s.url))}). Şu anki client: <b>${esc(s.client || '—')}</b></p>
        <div class="client-grid">${CLIENTS.map((x) => `<button type="button" class="btn small" data-pick="${x}">${x}</button>`).join('')}</div>
        <label class="field"><span>Client</span><div class="input"><input id="cl-val" value="${esc(s.client)}" maxlength="3" inputmode="numeric" autocomplete="off" spellcheck="false"></div></label>
        <p>Kasadaki kullanıcı ve şifre aynı kalır. Yeni client'ta farklıysa sonra <b>Şifreyi değiştir</b>'i kullanın.</p>
        <div class="error" id="cl-err"></div>
      </div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">Kaydet</button></div>
    </form>`,
  (d, close) => {
    const inp = d.querySelector('#cl-val');
    d.querySelector('.client-grid').onclick = (e) => { if (e.target.dataset.pick) { inp.value = e.target.dataset.pick; inp.focus(); } };
    d.querySelector('[data-no]').onclick = close;
    inp.focus();
    inp.select();
    d.querySelector('#cl-form').onsubmit = async (e) => {
      e.preventDefault();
      try {
        await invoke('client_degistir', { id: c.id, sistem: s.name, client: inp.value.trim() });
        close();
        toast(`${c.id} · ${s.name}: client ${inp.value.trim()}. Açık Claude oturumlarını yeniden başlatın.`);
        await loadCustomers();
      } catch (x) { d.querySelector('#cl-err').textContent = String(x); }
    };
  });
}

// ---------- Deneme, paylaşma, kurallar, Public Cloud ----------

async function testConnection(c, s, button) {
  const key = `${c.id}|${s.name}`;
  if (state.loginFailed[key] && !(await confirmDialog({
    title: 'Yeniden denensin mi?',
    text: 'SAP bu şifreyi az önce reddetti. Şifreyi değiştirmediyseniz yeni denemeler SAP hesabını kilitleyebilir.', ok: 'Yine de dene', danger: true,
  }))) return;
  button.disabled = true;
  button.textContent = 'Deneniyor…';
  try {
    const r = await call('baglanti_dene', { id: c.id, sistem: s.name });
    state.loginFailed[key] = r.giris_hatasi;
    await confirmDialog({ title: r.ok ? 'Bağlantı çalışıyor' : 'Bağlantı kurulamadı', text: `<b>${esc(c.id)} · ${esc(s.name)}</b><br>${esc(r.mesaj)}`, ok: 'Tamam', single: true });
  } catch {}
  render();
}

async function updateVsp(button) {
  button.disabled = true;
  button.textContent = 'İndiriliyor…';
  try {
    const done = await call('vsp_guncelle');
    toast(`vsp güncellendi: ${done.join(', ')}. Açık Claude oturumlarını yeniden başlatın.`);
  } catch {}
  loadVsp();
}

async function shareCustomer(c) {
  const ok = await confirmDialog({
    title: `${c.id} paylaşılsın mı?`,
    text: 'Bağlantı adresleri, client, paketler, renk ve <b>CLAUDE.md kuralları</b> İndirilenler klasörüne bir dosya olarak yazılır. Kullanıcı adı ve şifre alanları yazılmaz; ama kuralların içine elle yazdığınız bilgiler dosyaya girer. Dosyayı yalnızca bu müşteride çalışan kişilerle paylaşın.',
    ok: 'Dosyayı oluştur',
  });
  if (!ok) return;
  try { toast(`${await call('musteri_aktar', { id: c.id })} oluşturuldu. Karşı taraf "Sistem ekle" → "Dosyadan al" ile ekler.`); } catch {}
}

/** Ekip arkadaşından gelen müşteri dosyası. Kurallar Claude'a talimat olduğu için eklemeden önce gösterilir. */
function importDialog() {
  const inp = document.createElement('input');
  inp.type = 'file';
  inp.accept = '.json';
  inp.onchange = async () => {
    if (!inp.files[0]) return;
    const metin = await inp.files[0].text();
    let o;
    try { o = await call('aktarim_ozeti', { metin }); } catch { return; }
    formDialog(`
      <h2>${esc(o.ad)} eklensin mi?</h2>
      <p>${o.sistemler.map(esc).join('<br>')}</p>
      <p>Bütün bağlantılar <b>salt okunur</b> eklenir. Şifreleri sonra kartlardaki <b>Şifre gir</b> ile girersiniz.</p>
      ${formField('SAP kullanıcınız', 'im-user', '')}
      ${o.kurallar ? `<div class="note warn" style="margin-bottom:8px">${ICON.err}<div>Aşağıdaki kurallar Claude'a talimat olarak verilir. Dosyayı güvendiğiniz birinden aldığınızdan emin olun ve okuyun.</div></div><pre class="diff" style="white-space:pre-wrap;padding:8px 12px;max-height:30vh">${esc(o.kurallar)}</pre>` : ''}`,
    async (el) => {
      const id = await invoke('musteri_al', { metin, kullanici: el('im-user').value.trim() });
      return () => afterChange({ id }, `${id} eklendi.`);
    });
  };
  inp.click();
}

function rulesDialog(c) {
  const old = state.rules[c.id];
  formDialog(`<h2>${esc(c.id)} · CLAUDE.md</h2><textarea class="rules" id="ru-text" spellcheck="false"></textarea><p>Yeni açılan Claude oturumlarında geçerli olur. Önceki hali Yedekler sekmesine alınır.</p>`,
  async (el) => {
    const yeni = el('ru-text').value;
    await invoke('kural_kaydet', { id: c.id, eski: old, yeni });
    return async () => {
      toast(`${c.id}: kurallar kaydedildi.`);
      delete state.rules[c.id];
      await loadCustomers();
    };
  }, '#ru-text');
  const t = $('#ru-text');
  t.closest('.dialog').classList.add('wide');
  t.value = old;
  t.setSelectionRange(0, 0);
  t.scrollTop = 0;
}

function limitDialog(c) {
  formDialog(`<h2>Haftalık uyarı sınırı</h2><p>${esc(c.id)}, haftalık hakkın bu kadarını geçince Kokpit bildirim gönderir. Kullanımı durdurmaz. Boş bırakırsanız sınır kalkar.</p>${formField('Haftalık hakkın yüzdesi (1-100)', 'li-val', customerLimit(c.id) || '')}`,
  async (el) => {
    const v = el('li-val').value.trim();
    if (v && !(/^\d+$/.test(v) && Number(v) >= 1 && Number(v) <= 100)) throw '1 ile 100 arasında bir tam sayı yazın.';
    if (v) localStorage.setItem(`sinir:${c.id}`, v); else localStorage.removeItem(`sinir:${c.id}`);
    return async () => { toast(v ? `${c.id}: sınır %${v}.` : `${c.id}: sınır kaldırıldı.`); checkAlerts(); render(); };
  });
}

function editCloudDialog(c) {
  const x = c.cloud;
  formDialog(`
    <h2>ADT MCP sunucusunu düzenle</h2><p>${esc(c.id)}</p>
    <div class="form-2">${formField('Destination', 'ed-dest', x.destination)}${formField('Port', 'ed-port', x.port)}</div>
    ${formField('Yazılabilir paketler', 'ed-pkg', x.packages.split(',').join(', '))}
    <p>Paketler yalnızca yazmayı sınırlar. Port değişirse <b>claude mcp add</b> komutunu yeni portla yeniden çalıştırmanız gerekir. Yeni bir destination önce VS Code'da <b>ABAP: New Destination</b> ile oluşturulmalı.</p>`,
  async (el) => {
    const port = Number(el('ed-port').value.trim());
    if (!Number.isInteger(port) || port < 1 || port > 65535) throw 'Port geçersiz.';
    await invoke('cloud_duzenle', { id: c.id, bilgi: { port, destination: el('ed-dest').value.trim(), paketler: el('ed-pkg').value.split(/[\s,;]+/).filter(Boolean) } });
    return () => afterChange({ id: c.id }, `${c.id} kaydedildi (yedek alındı).`);
  });
}

async function checkCloud(c) {
  try {
    const list = await call('cloud_denetle', { id: c.id });
    await confirmDialog({
      title: list.length ? 'Düzeltilmesi gerekenler' : 'Kayıtlar doğru',
      text: list.length
        ? `${list.map((x) => `• ${esc(x)}`).join('<br>')}<br><br>Düzeltmek için müşteri klasöründe terminalde <b>claude mcp add</b> komutunu VS Code'daki güncel token ile yeniden çalıştırın.`
        : 'Claude Code kayıtlarındaki port ve token, VS Code ile aynı.',
      ok: 'Tamam', single: true,
    });
  } catch {}
}

// ---------- Bağlantı ve müşteri: düzenleme, silme ----------

/** Değişiklikten sonra listeyi yeniler, müşterinin sayfasını açar ve erişimi yeniden kontrol eder. */
async function afterChange(r, message) {
  if (r.uyari) toast(`${message} Ancak: ${r.uyari}`, 'err');
  else toast(message);
  state.editing = null;
  state.rules = {};
  delete state.statuses[r.id];
  await loadCustomers();
  const c = state.customers.find((x) => x.id === r.id);
  go(c ? c.id : 'home');
  if (c) checkOne(c);
}

/** Form penceresi: `save` hata verirse pencere açık kalır ve hata gösterilir. */
function formDialog(html, save, focus = 'input') {
  openDialog(`
    <form>
      <div class="dialog-body scroll">${html}<div class="error"></div></div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">Kaydet</button></div>
    </form>`,
  (d, close) => {
    const ok = d.querySelector('[type=submit]');
    d.querySelector('[data-no]').onclick = close;
    d.querySelector(focus).focus();
    d.querySelector(focus).select();
    d.querySelector('form').onsubmit = async (e) => {
      e.preventDefault();
      if (ok.disabled) return;
      ok.disabled = true;
      ok.textContent = 'Kaydediliyor…';
      d.querySelector('.error').textContent = '';
      try {
        const done = await save((id) => d.querySelector('#' + id));
        close();
        await done();
      } catch (x) {
        d.querySelector('.error').textContent = String(x);
        ok.disabled = false;
        ok.textContent = 'Kaydet';
      }
    };
  });
}

const formField = (label, id, value) => `<label class="field"><span>${label}</span><div class="input"><input id="${id}" value="${esc(value)}" autocomplete="off" spellcheck="false"></div></label>`;

/** Adresteki porttan SAP örnek numarası (44310 -> 10); bilinmiyorsa 00. */
const instanceOf = (url) => hostOf(url).match(/:(?:443|80)(\d\d)$/)?.[1] ?? '00';

function editSystemDialog(c, s, server = false) {
  formDialog(`
    <h2>Bağlantıyı düzenle</h2>
    <p>${esc(c.id)} · ${esc(s.name)}</p>
    ${formField('Bağlantı adı', 'es-name', s.name)}
    ${formField('Sunucu (yalnızca IP veya ad yazarsanız port aranır)', 'es-url', s.url)}
    <div class="form-2">${formField('SID (boş olabilir)', 'es-sid', s.sid)}<label class="field"><span>Client</span><div class="input">${clientInput('es-client', s.client)}</div></label></div>
    <p>Kullanıcı ve şifre, karttaki <b>${s.credSaved ? 'Şifreyi değiştir' : 'Şifre gir'}</b> butonuyla değişir. SID doluysa Claude yalnızca o sisteme bağlanır.</p>
    ${s.readOnly ? '' : `<div class="note warn">${ICON.err}<div>Bu bağlantıda yazma izni açık. Adresi veya client'ı değiştirirseniz izin yeni sistemde de geçerli olur.</div></div>`}`,
  async (el) => {
    const ad = el('es-name').value.trim();
    let url = el('es-url').value.trim();
    let note = '';
    if (!url.includes('://')) {
      const a = await invoke('adres_bul', { sunucu: url, instance: instanceOf(s.url) });
      url = a.url;
      note = a.bulundu ? ` Adres bulundu: ${url}.` : ` Sunucuya şu an ulaşılamadı (VPN kapalı olabilir); tahmini adres yazıldı: ${url}.`;
    }
    const r = await invoke('sistem_duzenle', { id: c.id, sistem: s.name, bilgi: { ad, url, client: el('es-client').value.trim(), sid: el('es-sid').value.trim() } });
    return () => afterChange(r, `${c.id} · ${ad} kaydedildi.${note} Açık Claude oturumlarını yeniden başlatın.`);
  }, server ? '#es-url' : 'input');
}

async function deleteSystem(c, s) {
  const ok = await confirmDialog({
    title: 'Bağlantı silinsin mi?',
    text: `<b>${esc(c.id)} · ${esc(s.name)}</b> (${esc(hostOf(s.url))}, client ${esc(s.client || '—')}) Kokpit'ten kaldırılacak${s.credSaved ? ' ve kasadaki şifresi silinecek' : ''}. SAP sistemine dokunulmaz. Ayarlar <b>Yedekler</b> sekmesinden geri yüklenebilir${s.credSaved ? ', şifreyi yeniden girmeniz gerekir' : ''}.`,
    ok: 'Bağlantıyı sil', danger: true,
  });
  if (!ok) return;
  try { await afterChange(await call('sistem_sil', { id: c.id, sistem: s.name }), `${c.id} · ${s.name} silindi.`); } catch {}
}

function editCustomerDialog(c) {
  formDialog(`
    <h2>Müşteriyi düzenle</h2>
    ${formField('Müşteri adı', 'ec-name', c.id)}
    <label class="check"><input type="checkbox" id="ec-ext" ${c.isCustomer ? 'checked' : ''}> Müşteri sistemi (şirket içi değil)</label>
    <p>Ad değişirse klasörün adı da değişir; ayarlar, yedekler ve şifreler yeni ada taşınır. Önce bu müşterinin VS Code penceresini ve Claude oturumlarını kapatın. Eski Claude sohbetleri yeni klasörde listelenmez.</p>
    ${c.cloud ? `<div class="note warn">${ICON.err}<div>Bu bir Public Cloud müşterisi. Adını değiştirirseniz <b>claude mcp add</b> komutunu yeni klasörde yeniden çalıştırmanız gerekir.</div></div>` : ''}`,
  async (el) => {
    const r = await invoke('musteri_duzenle', { id: c.id, bilgi: { ad: el('ec-name').value.trim(), dis: el('ec-ext').checked } });
    const limit = localStorage.getItem(`sinir:${c.id}`);
    if (r.id !== c.id && limit) { localStorage.setItem(`sinir:${r.id}`, limit); localStorage.removeItem(`sinir:${c.id}`); }
    if (r.id !== c.id) loadUsage();
    return () => afterChange(r, `${r.id} kaydedildi.`);
  });
}

async function deleteCustomer(c) {
  const saved = c.systems.filter((s) => s.credSaved).length;
  const ok = await confirmDialog({
    title: `${c.id} silinsin mi?`,
    text: `<b>${esc(c.id)}</b> klasörü, içindeki <b>tüm dosyalarla</b> (${c.systems.length + (c.cloud ? 1 : 0)} bağlantı, kurallar ve klasöre koyduğunuz her şey) Geri Dönüşüm Kutusu'na taşınacak; oradan geri alabilirsiniz.${saved ? ` Kasadaki <b>${saved} şifre</b> kalıcı olarak silinir.` : ''} SAP sistemine dokunulmaz.`,
    extra: '<p>Önce bu müşterinin VS Code penceresini ve Claude oturumlarını kapatın.</p>',
    ok: 'Müşteriyi sil', danger: true,
  });
  if (!ok) return;
  try { await afterChange(await call('musteri_sil', { id: c.id }), `${c.id} silindi. Klasör Geri Dönüşüm Kutusu'nda.`); } catch {}
}

/** VS Code penceresinin (başlık ve durum çubuğu) rengi. Kokpitteki müşteri rengi de budur. */
function colorDialog(c) {
  const valid = (x) => /^#[0-9a-f]{6}$/i.test(x);
  const colors = c.isCustomer ? state.palette.musteri : state.palette.sirket;
  const owner = (x) => state.customers.filter((o) => o.id !== c.id && o.color.toLowerCase() === x.toLowerCase()).map((o) => o.id).join(', ');
  let color = valid(c.color) ? c.color.toLowerCase() : '#64748b';
  openDialog(`
    <div class="dialog-body">
      <h2>Pencere rengi</h2>
      <p>${esc(c.id)} klasörünün VS Code penceresinde başlık ve durum çubuğu bu renk olur. Noktalı renkleri başka bir müşteri kullanıyor.</p>
      <div class="swatches">${colors.map((x) => { const o = owner(x); return `<button type="button" class="swatch ${o ? 'used' : ''}" data-hex="${x}" style="background:${x}" title="${o ? `Kullanan: ${esc(o)}` : x}"></button>`; }).join('')}
        <label class="swatch custom" title="Başka bir renk seç"><input type="color" id="co-custom" value="${esc(color)}"></label></div>
      <div class="win-preview"><div class="win-bar">${esc(c.label)}</div><div class="mid"></div><div class="win-bar status">Önizleme</div></div>
      <div class="error" id="co-err"></div>
    </div>
    <div class="dialog-foot"><button class="btn" data-no>Vazgeç</button><button class="btn accent" data-yes>Kaydet</button></div>`,
  (d, close) => {
    const custom = d.querySelector('#co-custom');
    const draw = () => {
      d.querySelectorAll('[data-hex]').forEach((b) => b.classList.toggle('sel', b.dataset.hex === color));
      custom.parentElement.classList.toggle('sel', !colors.includes(color));
      custom.value = color;
      d.querySelectorAll('.win-preview .win-bar').forEach((b) => { b.style.background = color; b.style.color = readable(color); });
      const o = owner(color);
      d.querySelector('#co-err').textContent = o ? `Bu rengi ${o} de kullanıyor; pencereler karışabilir.` : '';
    };
    d.querySelector('.swatches').addEventListener('click', (e) => { if (e.target.dataset.hex) { color = e.target.dataset.hex; draw(); } });
    custom.addEventListener('input', () => { color = custom.value.toLowerCase(); draw(); });
    d.querySelector('[data-no]').onclick = close;
    d.querySelector('[data-yes]').onclick = async () => {
      try {
        await invoke('renk_degistir', { id: c.id, renk: color });
        close();
        toast(`${c.id}: pencere rengi kaydedildi (yedek alındı).`);
        await loadCustomers();
      } catch (x) { d.querySelector('#co-err').textContent = String(x); }
    };
    draw();
  });
}

/** Zemin rengine göre okunur yazı rengi (arka uçtaki text_color ile aynı). */
function readable(hex) {
  if (!/^#[0-9a-f]{6}/i.test(hex)) return '#ffffff';
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179 ? '#1b1b1b' : '#ffffff';
}

/** 1. adım: SAP GUI'de kayıtlı sistemlerden seçim. */
async function addSystemDialog() {
  const list = await call('sap_listesi').catch(() => []);
  // Sunucu -> ekli client'lar. Aynı sistem başka bir client ile yeniden eklenebilir.
  const added = new Map();
  for (const s of state.customers.flatMap((c) => c.systems)) {
    const h = hostOf(s.url).replace(/:\d+$/, '');
    added.set(h, [...(added.get(h) || []), s.client]);
  }
  openDialog(`
    <div class="dialog-body">
      <h2>Hangi sistemi ekleyelim?</h2>
      <div class="input"><input id="sys-q" placeholder="Müşteri, sistem adı veya SID ara" autocomplete="off" spellcheck="false"></div>
      <div class="sys-list" id="sys-list"></div>
    </div>
    <div class="dialog-foot"><button class="btn" data-import>Dosyadan al</button><button class="btn" data-manual>Listede yok, elle gir</button><button class="btn" data-no>Vazgeç</button></div>`,
  (d, close) => {
    const q = d.querySelector('#sys-q');
    const draw = () => {
      const f = fold(q.value.trim());
      const groups = new Map();
      list.forEach((s, i) => {
        if (f && !fold(`${s.grup} ${s.ad} ${s.sid} ${s.host}`).includes(f)) return;
        const g = s.grup || 'Diğer';
        groups.set(g, [...(groups.get(g) || []), [s, i]]);
      });
      d.querySelector('#sys-list').innerHTML = [...groups].sort((a, b) => a[0].localeCompare(b[0], 'tr')).map(([g, items]) =>
        `<div class="sys-group">${esc(g)}</div>${items.map(([s, i]) => {
          const has = added.get(s.host);
          const badge = has ? `Ekli: ${has.join(', ')}` : s.router ? 'SAProuter' : '';
          return `<button class="sys-item" data-sys="${i}"><span class="grow">${esc(s.ad)}</span>${badge ? `<span class="badge">${esc(badge)}</span>` : ''}<span class="mono">${esc(s.sid)}</span></button>`;
        }).join('')}`).join('') || '<div class="empty">' + (list.length ? 'Sonuç yok.' : 'SAP GUI listesi bulunamadı.') + ' "Listede yok, elle gir" ile ekleyebilirsiniz.</div>';
    };
    draw();
    q.addEventListener('input', draw);
    q.addEventListener('keydown', (e) => {
      const hits = d.querySelectorAll('.sys-item');
      if (e.key === 'Enter' && hits.length === 1) hits[0].click();
    });
    d.querySelector('#sys-list').addEventListener('click', (e) => {
      const b = e.target.closest('[data-sys]');
      if (b) { const s = list[Number(b.dataset.sys)]; newSystemForm(s, added.get(s.host)); }
    });
    d.querySelector('[data-manual]').onclick = () => newSystemForm(null);
    d.querySelector('[data-import]').onclick = () => { close(); importDialog(); };
    d.querySelector('[data-no]').onclick = close;
    q.focus();
  });
}

/** 2. adım: kullanıcı ve şifre. Diğer her şey dolu gelir; `s` yoksa müşteri ve sunucu da sorulur. */
function newSystemForm(s, used = []) {
  const field = (label, inner) => `<label class="field"><span>${label}</span><div class="input">${inner}</div></label>`;
  const text = (id, value, ph = '') => `<input id="${id}" value="${esc(value)}" placeholder="${esc(ph)}" autocomplete="off" spellcheck="false">`;
  const name = field('Müşteri adı', text('ns-name', s?.musteri ?? '', 'Örn. Örnek Holding'));
  openDialog(`
    <form id="ns-form">
      <div class="dialog-body scroll">
        <h2>${s ? esc(s.ad) : 'Yeni sistem'}</h2>
        ${s ? '' : name + field('Sunucu', text('ns-host', '', '10.0.0.5 veya https://sunucu:44300'))}
        <div class="form-2">${field('SAP kullanıcısı', text('ns-user', ''))}${field('Client', clientInput('ns-client', CLIENTS.find((x) => !used.includes(x)) ?? ''))}</div>
        ${used.length ? `<div class="addr">Bu sistem client ${esc(used.join(', '))} ile zaten ekli. İkinci bağlantı salt okunur ve kilitli eklenir.</div>` : ''}
        ${field('Şifre', '<input id="ns-pass" type="password" autocomplete="new-password" placeholder="Windows kasasına kaydedilir">')}
        ${s ? '<div class="addr" id="ns-addr">Adres aranıyor…</div>' : ''}
        <details><summary>Ayrıntılar (genelde değiştirmek gerekmez)</summary>
          ${s ? name : ''}
          <div class="form-2">${field('Sistem türü', `<select id="ns-role">${Object.entries(ROLES).map(([k, v]) => `<option value="${k}" ${k === (s?.rol ?? 'Dev') ? 'selected' : ''}>${v}</option>`).join('')}</select>`)}${field('SID', text('ns-sid', s?.sid ?? ''))}</div>
          ${s ? field('Adres', text('ns-url', '', 'Otomatik bulunur')) : ''}
          ${field('İzinli paketler', text('ns-pkg', 'ZPP, ZMM'))}
          <label class="check"><input type="checkbox" id="ns-ext" ${s && !s.dis ? '' : 'checked'}> Müşteri sistemi (şirket içi değil)</label>
        </details>
        <p>Sistem <b>salt okunur</b> olarak eklenir. Test ve canlı sistemlerde bu ayar kilitlidir.</p>
        <div class="error" id="ns-err"></div>
      </div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent" id="ns-ok">Ekle</button></div>
    </form>`,
  (d, close) => {
    const el = (id) => d.querySelector('#ns-' + id);
    const val = (id) => el(id).value.trim();
    d.querySelector('[data-no]').onclick = close;
    el(s ? 'user' : 'name').focus();

    // Adres arka planda aranır; siz kullanıcı ve şifreyi yazarken biter.
    let probe = null;
    if (s) {
      probe = invoke('adres_bul', { sunucu: s.host, instance: s.instance });
      probe.then((a) => {
        el('addr').textContent = a.bulundu ? `Adres bulundu: ${a.url}` : `Sunucuya şu an ulaşılamıyor (VPN kapalı olabilir). Olası adres: ${a.url}${s.router ? '. SAP GUI bu sisteme SAProuter ile bağlanıyor; ADT için sunucuya doğrudan erişim gerekir.' : ''}`;
        if (!val('url')) el('url').value = a.url;
      }).catch((e) => { el('addr').textContent = String(e); });
    }

    el('form').onsubmit = async (e) => {
      e.preventDefault();
      const err = (m) => { el('err').textContent = m; };
      if (!val('name')) { d.querySelector('details').open = true; return err('Müşteri adı gerekli.'); }
      if (!s && !val('host')) return err('Sunucu gerekli.');
      if (!val('user')) return err('SAP kullanıcısı gerekli.');
      err('');
      el('ok').disabled = true;
      el('ok').textContent = 'Ekleniyor…';
      try {
        const typed = s ? val('url') : '';
        const found = typed ? null : await (probe ?? invoke('adres_bul', { sunucu: val('host'), instance: '00' }));
        const r = await invoke('sistem_ekle', { bilgi: {
          musteri: val('name'), dis: el('ext').checked, rol: val('role'), url: typed || found.url, sid: val('sid'),
          client: val('client'), kullanici: val('user'), sifre: el('pass').value, paketler: val('pkg').split(/[\s,;]+/).filter(Boolean),
        } });
        el('pass').value = '';
        close();
        if (r.uyari) toast(`Sistem eklendi ama şifre kaydedilemedi: ${r.uyari}. Karttaki "Şifre gir" ile yeniden deneyin.`, 'err');
        else toast(`${r.id} · ${r.sistem} eklendi.`);
        await loadCustomers();
        go(r.id);
        checkOne(state.customers.find((c) => c.id === r.id));
      } catch (x) {
        err(String(x));
        el('ok').disabled = false;
        el('ok').textContent = 'Ekle';
      }
    };
  });
}

// ---------- Çizim ----------

function render() {
  renderNav();
  const main = $('#main');
  const scroll = main.scrollTop;
  const c = state.customers.find((x) => x.id === state.view);
  if (state.view !== 'home' && state.view !== USAGE && !c) state.view = 'home';
  const html = state.view === 'home' ? renderHome() : state.view === USAGE ? renderUsage() : renderDetail(c);
  // Aynı sayfa yeniden çizilirken giriş animasyonu ve kaydırma konumu korunsun.
  const same = main.dataset.view === state.view + state.tab;
  const typed = $('#chip-input')?.value ?? '';
  main.innerHTML = html;
  if (same) { main.firstElementChild?.style.setProperty('animation', 'none'); main.scrollTop = scroll; }
  main.dataset.view = state.view + state.tab;
  if (state.editing) {
    const inp = $('#chip-input');
    if (inp) { inp.value = typed; inp.focus(); }
  }
}

function go(view) {
  state.view = view;
  state.tab = 'sistemler';
  state.editing = null;
  $('#main').scrollTop = 0;
  render();
  if (view === USAGE) loadUsage(usageStale());
}

// ---------- Olaylar ----------

$('#nav').addEventListener('click', (e) => {
  const b = e.target.closest('[data-view]');
  if (b) go(b.dataset.view);
});

$('#main').addEventListener('click', async (e) => {
  const t = e.target.closest('button, [data-view]');
  if (!t) return;
  const c = state.customers.find((x) => x.id === state.view);

  if (t.dataset.view && t.classList.contains('tile')) return go(t.dataset.view);
  if (t.dataset.days) { state.usageDays = Number(t.dataset.days); return render(); }
  if (t.dataset.usagePage) return call('kullanim_sayfasi', { arac: t.dataset.usagePage }).catch(() => {});
  if ('usageRefresh' in t.dataset) return loadUsage(true, true);
  if (t.dataset.tab) { state.tab = t.dataset.tab; state.editing = null; return render(); }

  if (t.dataset.act && c) {
    t.disabled = true;
    try { toast(`${c.id}: ${await call('calistir', { id: c.id, islem: t.dataset.act })}`); } catch {}
    setTimeout(() => { t.disabled = false; }, 1200);
    return;
  }
  if (t.dataset.pw && c) return passwordDialog(c, c.systems.find((s) => s.name === t.dataset.pw));

  if (t.dataset.addr && c) {
    t.disabled = true;
    t.textContent = 'Aranıyor…';
    try {
      toast(`${c.id} · ${t.dataset.addr}: ${await call('adres_yenile', { id: c.id, sistem: t.dataset.addr })}`);
      await loadCustomers();
      await checkOne(state.customers.find((x) => x.id === c.id));
    } catch {}
    return render();
  }
  if (t.dataset.server && c) return editSystemDialog(c, c.systems.find((s) => s.name === t.dataset.server), true);
  if (t.dataset.client && c) return clientDialog(c, c.systems.find((s) => s.name === t.dataset.client));
  if (t.dataset.report) {
    try { toast(`${await call('kullanim_raporu', { ay: t.dataset.report })} İndirilenler klasörüne yazıldı.`); } catch {}
    return;
  }
  if (t.dataset.resume) {
    try { await navigator.clipboard.writeText(`claude --resume ${t.dataset.resume}`); toast('Komut kopyalandı. Bu müşterinin Claude terminalinde çalıştırın.'); } catch { toast('Kopyalanamadı.', 'err'); }
    return;
  }
  if ('vspUpdate' in t.dataset) return updateVsp(t);
  if (t.dataset.limit !== undefined && c) return limitDialog(c);
  if (t.dataset.rulesEdit !== undefined && c) return rulesDialog(c);
  if (t.dataset.share !== undefined && c) return shareCustomer(c);
  if (t.dataset.test && c) return testConnection(c, c.systems.find((s) => s.name === t.dataset.test), t);
  if (t.dataset.cloudEdit !== undefined && c) return editCloudDialog(c);
  if (t.dataset.cloudCheck !== undefined && c) return checkCloud(c);
  if (t.dataset.cloudRestart !== undefined && c) {
    t.disabled = true;
    t.textContent = 'Yeniden başlatılıyor…';
    try { await call('cloud_yeniden_baslat', { id: c.id }); toast(`${c.id}: sunucu yeniden başlatıldı. Müşterinin VS Code penceresi açık olmalı.`); } catch {}
    await loadCustomers();
    return checkOne(c);
  }
  if (t.dataset.sysEdit && c) return editSystemDialog(c, c.systems.find((s) => s.name === t.dataset.sysEdit));
  if (t.dataset.sysDel && c) return deleteSystem(c, c.systems.find((s) => s.name === t.dataset.sysDel));
  if (t.dataset.custEdit !== undefined && c) return editCustomerDialog(c);
  if (t.dataset.custDel !== undefined && c) return deleteCustomer(c);
  if (t.dataset.color !== undefined && c) return colorDialog(c);
  if (t.dataset.pwDel && c) return deletePassword(c, c.systems.find((s) => s.name === t.dataset.pwDel));
  if (t.dataset.backup && c) return restoreBackup(c, state.backups[c.id].find((b) => b.ad === t.dataset.backup));

  if (t.dataset.pkgEdit && c) {
    const s = c.systems.find((x) => x.name === t.dataset.pkgEdit);
    state.editing = { key: `${c.id}|${s.name}`, draft: [...s.packages] };
    return render();
  }
  if (t.dataset.pkgCancel !== undefined) { state.editing = null; return render(); }
  if (t.dataset.chipDel !== undefined) { state.editing.draft.splice(Number(t.dataset.chipDel), 1); return render(); }
  if (t.dataset.pkgSave && c) {
    if (!state.editing) return;
    addChipFromInput();
    render(); // onay veya hata sırasında yazılan paket ekranda kalsın
    const draft = [...state.editing.draft];
    if (!(await confirmPackages(c, c.systems.find((s) => s.name === t.dataset.pkgSave), draft))) return;
    try {
      const saved = await call('paketleri_kaydet', { id: c.id, sistem: t.dataset.pkgSave, paketler: draft });
      state.editing = null;
      toast(`${c.id} · ${t.dataset.pkgSave}: ${saved.length} paket kaydedildi (yedek alındı).`);
      await loadCustomers();
    } catch {}
  }
});

/** Yazma alanı genişliyorsa onay ister. Kısıtsız sisteme paket eklemek daraltmadır, sorulmaz. */
async function confirmPackages(c, s, draft) {
  const added = draft.filter((p) => !s.packages.includes(p));
  if (!s.packages.length || !added.length) return true;
  const wide = added.filter((p) => p.includes('*'));
  return confirmDialog({
    title: 'Yeni paketlere izin verilsin mi?',
    text: `<b>${esc(c.id)} · ${esc(s.name)}</b> bağlantısında şu paketler izinli olacak: <b>${added.map(esc).join(', ')}</b>.${wide.length ? ` <b>Dikkat:</b> ${wide.map(esc).join(', ')} birden çok paketi kapsar.` : ''}${c.isCustomer ? ' <b>Bu bir müşteri sistemi.</b>' : ''}`,
    ok: 'İzin ver',
    danger: wide.length > 0,
  });
}

function addChipFromInput() {
  const inp = $('#chip-input');
  if (!inp || !state.editing) return;
  for (const p of inp.value.split(/[\s,;]+/)) {
    const v = p.trim().toLocaleUpperCase('en');
    if (v && !state.editing.draft.includes(v)) state.editing.draft.push(v);
  }
  inp.value = '';
}

$('#main').addEventListener('keydown', (e) => {
  if (e.target.id !== 'chip-input') return;
  if (e.key === 'Enter' || e.key === ',' || e.key === ' ') {
    e.preventDefault();
    addChipFromInput();
    e.target.value = '';
    render();
  } else if (e.key === 'Backspace' && !e.target.value && state.editing.draft.length) {
    state.editing.draft.pop();
    render();
  } else if (e.key === 'Escape') {
    state.editing = null;
    render();
  }
});

$('#main').addEventListener('change', async (e) => {
  const cb = e.target.closest('[data-ro]');
  const c = state.customers.find((x) => x.id === state.view);
  if (!cb || !c) return;
  const value = cb.checked;
  cb.checked = !value; // onaydan sonra gerçek durumdan yeniden çizilecek
  const sys = cb.dataset.ro;
  // SAP_READ_ONLY .env'dedir: --read-only ile sabit olmayan tüm sunucuları birlikte etkiler.
  const names = c.systems.filter((s) => s.readOnlySource === 'env').map((s) => s.name);
  const target = `<b>${esc(c.id)} · ${names.map(esc).join(', ')}</b> ${names.length > 1 ? 'bağlantılarının hepsinde (ayar ortaktır)' : 'bağlantısında'}`;
  let hours = 2;
  const answer = confirmDialog(value
    ? { title: 'Salt okunur yapılsın mı?', text: `${target} oluşturma, değiştirme, aktivasyon ve silme engellenecek.`, ok: 'Salt okunur yap' }
    : { title: 'Yazma izni açılsın mı?', text: `${target} Claude SAP'de nesne oluşturabilecek, değiştirebilecek ve aktive edebilecek.${c.isCustomer ? ' <b>Bu bir müşteri sistemi.</b>' : ''}`,
      extra: `<label class="field"><span>Ne kadar açık kalsın?</span><div class="input"><select id="ro-hours">${[1, 2, 4, 8].map((h) => `<option value="${h}" ${h === 2 ? 'selected' : ''}>${h} saat</option>`).join('')}<option value="0">Ben kapatana kadar</option></select></div></label><p>Süre dolunca izin kapanır ve açık SAP bağlantısı kesilir; Claude'da <b>/mcp</b> ile yeniden bağlanınca salt okunur açılır.</p>`,
      ok: 'Yazma iznini aç', danger: true });
  $('#ro-hours')?.addEventListener('change', (x) => { hours = Number(x.target.value); });
  const ok = await answer;
  if (!ok) return;
  try {
    await call('salt_okunur', { id: c.id, sistem: sys, deger: value, saat: value || !hours ? null : hours });
    toast(`${c.id} · ${names.join(', ')}: ${value ? 'salt okunur' : hours ? `${hours} saat yazılabilir` : 'yazılabilir'} (yedek alındı). Açık Claude oturumlarını yeniden başlatın.`);
    await loadCustomers();
  } catch {}
});

$('#q').addEventListener('input', (e) => { state.query = e.target.value; renderNav(); });
$('#btn-refresh').addEventListener('click', refresh);
$('#btn-add').addEventListener('click', addSystemDialog);
$('#btn-update').addEventListener('click', installUpdate);
$('#btn-mcp').addEventListener('click', () => call('mcp_klasoru_ac').catch(() => {}));

document.addEventListener('keydown', (e) => {
  if (document.body.classList.contains('setup')) { if (e.key === 'F5') e.preventDefault(); return; }
  if (e.key === 'F5' || (e.ctrlKey && e.key.toLowerCase() === 'r')) { e.preventDefault(); refresh(); }
  if (e.ctrlKey && e.key.toLowerCase() === 'n') { e.preventDefault(); if (!$('#modal-root').children.length) addSystemDialog(); }
  if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); $('#q').focus(); }
});
document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input, textarea, .md')) e.preventDefault(); });

/** Süresi dolan yazma izinlerini kapatır ve haber verir. */
async function expireWrites() {
  const list = await invoke('yazma_suresi').catch(() => []);
  if (!list.length) return;
  const text = `${list.join(', ')} yeniden salt okunur.`;
  toast(`Yazma izninin süresi doldu: ${text}`);
  invoke('bildir', { baslik: 'Yazma izninin süresi doldu', metin: text }).catch(() => {});
  if (!state.editing) loadCustomers();
}

// ---------- Başlangıç ----------

/** Müşteri adını (büyük/küçük harf duyarsız) sayfaya çevirir. */
function showCustomer(name) {
  const c = state.customers.find((x) => fold(x.id) === fold(name));
  if (c) go(c.id);
}

window.__TAURI__.event.listen('goster', (e) => showCustomer(e.payload));

(async () => {
  let start = null;
  try {
    const o = await invoke('ortam');
    $('#version').textContent = `Sürüm ${o.version}`;
    $('#btn-mcp').title = o.mcpDir;
    if (!o.kurulu) return renderSetup(o.kurulumYeri);
    start = o.baslangic;
    state.palette = { musteri: o.renkMusteri, sirket: o.renkSirket };
  } catch {}
  renderFooter();
  checkUpdate();
  loadUsage();
  await loadCustomers();
  if (start) showCustomer(start);
  await checkAll(true);
  setInterval(() => {
    if (!document.hidden && !state.editing && !$('#modal-root').children.length) checkAll();
  }, 60000);
  setInterval(checkUpdate, 6 * 3600 * 1000);
  loadVsp();
  // Uyarılar için kalan hak arka planda da izlenir.
  setInterval(() => loadUsage(true), 15 * 60000);
  setInterval(expireWrites, 30000);
})();
