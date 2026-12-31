'use strict';
// SAP Kokpit arayüzü. Arka uç (Rust) komutları `invoke` ile çağrılır.
// Ekrana yazılan sabit metin T`…` veya T('…'), Rust'tan gelen mesaj TR(…) içinde durur (bkz. dil.js).

const state = {
  tools: null,         // gerekli bileşenler; null: henüz bakılmadı
  toolStep: {},        // kod -> kurulum adımı
  toolErr: {},         // kod -> son kurulum hatası
  customers: [],
  statuses: {},        // id -> { systems: {ad: {ok, ms}}, cloud: {ok, ms} | null } ; yoksa kontrol sürüyor
  view: 'home',        // 'home' | müşteri id
  tab: 'sistemler',    // Çalışma'da: HOME_TABS; müşteride: 'sistemler' | 'uygulamalar' | 'kullanim' | 'degisiklikler' | 'kurallar' | 'yedekler'
  query: '',
  open: new Set(),     // ayrıntısı açık sistem kartları: 'id|sistem'
  editing: null,       // { key: 'id|sistem', draft: [...] }
  rules: {},           // id -> CLAUDE.md metni
  extAll: undefined,   // Ayarlar'daki liste: { plugins, skills, cakisan, hata } ; null: okunuyor
  ext: {},             // id -> { plugins, skills, hata } ; yoksa okunuyor
  apps: {},            // id -> [{ klasor, appId, baslik, bsp, paket }]
  backups: {},         // id -> [{ ad, zaman, dosya }]
  last: {},            // id -> { zaman } ; Kokpit'ten son açılış
  docFold: new Map(),  // Belgeler ağacında elle açılıp kapatılan gruplar
  docs: {},            // id -> Belgeler listesi
  docText: new Map(),  // 'id|yol' -> çizilmiş belge { metin, html }
  docSel: {},          // id -> { yol } veya { nesne }
  docQuery: {},        // id -> { q, hits } ; hits null ise aranıyor
  hits: [],            // aramanın sonuçları: [{ id, tab, app, ... }]
  hitAt: 0,            // Enter'ın açacağı sonuç
  lastCheck: null,
  palette: [],
  months: [],          // [{ ay, arac, yer, istek, token, agirlik }] ; uzun dönem geçmişi
  vsp: null,           // { surum, klasorler: [[klasör, sürüm, eski mi]] }
  usage: null,         // [{ ad, var, plan, limitler, urunler, limitZamaniMs, satirlar }] ; yoksa okunuyor
  usageDays: 7,        // Kullanım sekmesindeki dönem: 1 | 7 | 30
  usageBusy: false,
  changes: null,       // Claude'un SAP'deki değişiklikleri: [{ id, oturum, yer, sunucu, ms, islem, nesne, tasima, hata }]
  days: [],            // günlük toplamlar: [{ gun, arac, istek, token }]
  chg: { yer: '', gun: 0, q: '', hata: false, grup: 'gun' }, // değişiklik listesinin süzgeci
  dayBack: 0,          // zaman çizgisinde kaç gün öncesi
  durum: null,         // kural durumu: [{ id, kurallar, ajanlar, beceriler, bilgi }], her biri { durum, neden, onarilir }
  chgGroups: [],       // ekrandaki değişiklik grupları; silme düğmeleri bunlara başvurur
  trDraft: null,       // kaydedilmemiş request kalıbı
  settings: null,      // { gelistirici, requestKalibi, varsayilanKalip, katalog, rulesOff, customers, hata } ; yoksa okunuyor
  ruleScope: '',       // Kurallar sekmesinde seçili müşteri; boşsa tüm müşteriler
  ruleQuery: '',
  ruleOpen: new Map(), // kural grubu -> kullanıcının seçtiği açık/kapalı; yoksa kapalı kuralı olan grup açık gelir
  update: null,        // { surum, notlar } ; yeni sürüm varsa
};

// ---------- Yardımcılar ----------

const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

/** Aramada I, İ, ı ve i aynı sayılır: Türkçe küçültme "ISD"yi "ısd" yapar ve "isd" araması bulamazdı. */
const fold = (s) => String(s ?? '').replace(/[İIı]/g, 'i').toLowerCase();

const ICON = {
  window: '<svg viewBox="0 0 16 16"><rect x="1.8" y="2.8" width="12.4" height="10.4" rx="1.6"/><line x1="1.8" y1="6" x2="14.2" y2="6"/></svg>',
  refresh: '<svg viewBox="0 0 16 16"><path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5V5h-2.5"/></svg>',
  gear: '<svg viewBox="0 0 16 16"><path stroke-width="1.2" d="M6.71 3.17L6.92 1.18L9.08 1.18L9.29 3.17L10.50 3.67L12.06 2.42L13.58 3.94L12.33 5.50L12.83 6.71L14.82 6.92L14.82 9.08L12.83 9.29L12.33 10.50L13.58 12.06L12.06 13.58L10.50 12.33L9.29 12.83L9.08 14.82L6.92 14.82L6.71 12.83L5.50 12.33L3.94 13.58L2.42 12.06L3.67 10.50L3.17 9.29L1.18 9.08L1.18 6.92L3.17 6.71L3.67 5.50L2.42 3.94L3.94 2.42L5.50 3.67Z"/><circle cx="8" cy="8" r="2.3"/></svg>',
  rules: '<svg viewBox="0 0 16 16"><polyline points="2 4 3.2 5.2 5.5 2.8"/><polyline points="2 11 3.2 12.2 5.5 9.8"/><line x1="8" y1="4" x2="14" y2="4"/><line x1="8" y1="11" x2="14" y2="11"/></svg>',
  plus: '<svg viewBox="0 0 16 16"><line x1="8" y1="3" x2="8" y2="13"/><line x1="3" y1="8" x2="13" y2="8"/></svg>',
  warn: '<svg viewBox="0 0 16 16"><path d="M8 2.2 14.5 13.5h-13z"/><line x1="8" y1="6.5" x2="8" y2="9.6"/><line x1="8" y1="11.4" x2="8" y2="11.5"/></svg>',
  home: '<svg viewBox="0 0 16 16"><path d="M2.5 7.2 8 2.5l5.5 4.7V13a.5.5 0 0 1-.5.5H10V10H6v3.5H3a.5.5 0 0 1-.5-.5z"/></svg>',
  code: '<svg viewBox="0 0 16 16"><polyline points="5.5 4.5 2 8 5.5 11.5"/><polyline points="10.5 4.5 14 8 10.5 11.5"/></svg>',
  term: '<svg viewBox="0 0 16 16"><rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><polyline points="4.5 6.5 6.5 8 4.5 9.5"/><line x1="8" y1="10" x2="11" y2="10"/></svg>',
  edit: '<svg viewBox="0 0 16 16"><path d="M10.8 2.7l2.5 2.5-7.8 7.8-3 .5.5-3z"/></svg>',
  trash: '<svg viewBox="0 0 16 16"><path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4M6.7 6.5v4.5M9.3 6.5v4.5"/></svg>',
  folderAdd: '<svg viewBox="0 0 16 16"><path d="M14.5 8V6H8L6.5 4.5h-5v8H8M12 9.5v5M9.5 12h5"/></svg>',
  folder: '<svg viewBox="0 0 16 16"><path d="M1.5 4.5v8h13v-6.5h-6.5l-1.5-1.5z"/></svg>',
  key: '<svg viewBox="0 0 20 20"><circle cx="7" cy="12" r="3.5"/><path d="m9.5 9.5 6-6M13.5 5.5l2 2M12 7l1.5 1.5"/></svg>',
  pkg: '<svg viewBox="0 0 20 20"><path d="M3 6.5 10 3l7 3.5v7L10 17l-7-3.5z"/><path d="M3 6.5 10 10l7-3.5M10 10v7"/></svg>',
  shield: '<svg viewBox="0 0 20 20"><path d="M10 2.5 3.5 5v4.5c0 4 2.8 7 6.5 8 3.7-1 6.5-4 6.5-8V5z"/></svg>',
  lock: '<svg viewBox="0 0 16 16"><rect x="3.5" y="7" width="9" height="6.5" rx="1"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/></svg>',
  chev: '<svg viewBox="0 0 16 16"><polyline points="4 6 8 10 12 6"/></svg>',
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

/** Bağlantının ortamı, adından: 0 geliştirme, 1 test, 2 canlı. */
function envOf(s) {
  return s.live ? 2 : /test|qa|kalite/.test(fold(s.name)) ? 1 : 0;
}
const ENVS = [T('Geliştirme'), 'Test', T('Canlı')];
const byName = (a, b) => a.localeCompare(b, LANG, { numeric: true, sensitivity: 'base' });

function kindLabel(c) {
  if (c.kind === 'cloud') return T('Public Cloud');
  if (c.kind === 'onprem') return T('On-premise');
  return T('Bilinmiyor');
}

const pwMissing = (s) => Boolean(s.plainPassword || (s.credTarget && !s.credSaved));

/** Tek bir bağlantının durumu. Eksik şifre, port açık olsa da önce söylenir: bağlantı onsuz çalışmaz. */
function systemState(c, s) {
  const st = state.statuses[c.id];
  if (pwMissing(s)) return { cls: 'part', text: s.plainPassword ? T('.env içinde açık şifre') : T('Şifre eksik') };
  if (s.live) return { cls: 'live', text: T('Canlı · bağlanırken onay istenir') };
  if (!st) return { cls: 'wait', text: T('Kontrol ediliyor') };
  return st.systems[s.name]?.ok ? { cls: 'ok', text: T('Hazır') } : { cls: 'off', text: T('Ulaşılamıyor') };
}

function cloudState(c) {
  const st = state.statuses[c.id];
  if (!st) return { cls: 'wait', text: T('Kontrol ediliyor') };
  return st.cloud?.ok ? { cls: 'ok', text: T('Açık') } : { cls: 'off', text: T('VS Code kapalı') };
}

/** Müşterinin durumu: en çok ilgi isteyen bağlantınınki. */
function aggregate(c) {
  if (c.problems.length) return { cls: 'bad', text: T('Ayar hatası') };
  const all = [...c.systems.map((s) => systemState(c, s)), ...(c.cloud ? [cloudState(c)] : [])];
  if (!all.length) return { cls: '', text: c.eklenti.length ? T('VS Code eklentisiyle bağlanıyor') : T('Bağlantı yok') };
  for (const cls of ['part', 'wait', 'off']) {
    const hit = all.filter((x) => x.cls === cls);
    if (hit.length) return { cls, text: hit.length < all.length && cls !== 'wait' ? `${hit[0].text} (${hit.length}/${all.length})` : hit[0].text };
  }
  return all.find((x) => x.cls === 'ok') ?? all[0];
}

/** Canlı sisteme Kokpit'ten bağlanmadan önce onay. Canlı değilse sormaz. */
async function approveLive(c, s, ne) {
  return !s.live || confirmDialog({
    title: T('Canlı sisteme bağlanılsın mı?'),
    text: T`<b>${esc(c.id)} · ${esc(s.name)}</b> (${esc(hostOf(s.url))}) canlı bir SAP sistemi. ${ne}`,
    ok: T('Bağlan'), danger: true,
  });
}

function toast(msg, kind = 'ok') {
  const el = document.createElement('div');
  el.className = `toast ${kind}`;
  el.innerHTML = (kind === 'err' ? ICON.err : ICON.check) + `<div>${esc(TR(msg))}</div>`;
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
  state.customers.forEach((c) => c.systems.sort((a, b) => envOf(a) - envOf(b) || byName(a.name, b.name)));
  state.backups = {};
  state.ext = {};
  state.apps = {};
  state.docs = {};
  state.docText.clear();
  render();
  loadStatus();
}

/** Uygulama listesini bir kez okur; sonuç gelince sayfa yeniden çizilir. */
const appsBusy = new Set();
function needApps(c) {
  if (state.apps[c.id] || appsBusy.has(c.id)) return state.apps[c.id];
  appsBusy.add(c.id);
  call('uygulamalar', { id: c.id }).catch(() => []).then((l) => { appsBusy.delete(c.id); state.apps[c.id] = l; render(); });
}

async function loadLast() {
  state.last = await invoke('son_calisma').catch(() => ({}));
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
  loadSettings();
  loadLast();
  state.rules = {}; // CLAUDE.md de yeniden okunsun
  state.customers.forEach((c) => reloadDocs(c));
  await loadCustomers();
  await checkAll(true);
}

// ---------- Güncelleme ve ilk kurulum ----------

/** Yeni sürüm varsa butonu gösterir. İnternet yoksa sessiz kalır; neden, sürüm yazısının ipucunda durur. */
async function checkUpdate() {
  try {
    state.update = await invoke('guncelleme_bak');
    state.updateNote = state.update ? '' : T('Yeni sürüm yok');
    state.updateFailed = false;
  } catch (e) {
    state.updateNote = T`Güncelleme denetlenemedi: ${e}`;
    state.updateFailed = true;
  }
  state.updateAt = new Date();
  $('#version').title = state.updateNote;
  paintUpdate();
}

function paintUpdate() {
  const b = $('#btn-update');
  b.hidden = !state.update && !state.oldLayout;
  b.disabled = !!state.updating;
  b.textContent = state.updating ? T('İndiriliyor…') : state.update ? T`Güncelle (${state.update.surum})` : T('Kurulumu tamamla');
}

/** Açılıştaki ve saatlik denetim: yeni sürümü kullanıcıya haber verir. */
async function autoCheckUpdate() {
  await checkUpdate();
  if (['home', SETTINGS].includes(state.view) && !state.editing) render();
  announceUpdate();
}

/** Her sürüm için bir kez pencere açar; Kokpit arkada veya tepsideyse Windows bildirimi de gönderir.
 *  Kullanıcı bir şey yazıyorsa veya başka pencere açıksa bekler; dakikada bir yeniden denenir. */
function announceUpdate() {
  const v = state.update?.surum ?? (state.oldLayout ? 'kurulum' : '');
  if (!v || state.updating || state.announced === v) return;
  if (state.update && localStorage.getItem('guncelleme-haberi') === v) return;
  if (state.update && !document.hasFocus() && state.notified !== v) {
    state.notified = v;
    invoke('bildir', { baslik: T`Yeni sürüm var: ${v}`, metin: T("Kurmak için SAP Kokpit'i açın.") }).catch(() => {});
  }
  if (state.editing || $('#modal-root').children.length || document.activeElement?.matches('input, textarea')) return;
  state.announced = v;
  if (state.update) localStorage.setItem('guncelleme-haberi', v);
  installUpdate();
}

const updateBtn = () => `<button class="btn accent" data-update="kur" ${state.updating ? 'disabled' : ''}>${state.updating ? T('İndiriliyor…') : T('Güncelle')}</button>`;

/** Ana sayfadaki şerit; güncellenene kadar durur. */
const updateNote = () => (!state.update ? '' : T`
    <div class="note update-note">${ICON.info}<div><b>${T`Yeni sürüm var: ${esc(state.update.surum)}`}</b></div>${updateBtn()}</div>`);

/** Ayarlar'daki butonla denetim; yeni sürüm varsa kurma penceresi açılır. */
async function checkUpdateNow() {
  state.updateBusy = true;
  render();
  await checkUpdate();
  state.updateBusy = false;
  render();
  if (state.updateFailed || !state.update) return toast(state.updateNote, state.updateFailed ? 'err' : 'ok');
  if (!$('#modal-root').children.length) installUpdate();
}

function updateCard() {
  const u = state.update;
  const at = state.updateAt?.toLocaleTimeString(LANG, { hour: '2-digit', minute: '2-digit' });
  const result = u ? T`Yeni sürüm var: ${u.surum}` : esc(state.updateNote ?? '');
  return T`
      <div class="card"><div class="rows"><div class="row"><div class="row-main"><div class="row-label">Güncelleme</div>
          <div class="row-desc">Kokpit her açılışta ve saatte bir yeni sürüm arar. Kurulu sürüm: ${esc(state.version ?? '')}</div>
          ${at ? T`<div class="row-desc">Son denetim ${at}: ${result}</div>` : ''}</div>
        <div class="actions"><button class="btn" data-update="denetle" ${state.updateBusy ? 'disabled' : ''}>Güncellemeleri denetle</button>${u ? updateBtn() : ''}</div></div></div></div>`;
}

async function installUpdate() {
  const u = state.update;
  const ok = await confirmDialog({
    title: u ? T`Sürüm ${u.surum} kurulsun mu?` : T('Kokpit Program Files klasörüne kurulsun mu?'),
    text: (state.oldLayout ? T('Program artık proje klasörünüzün içinde değil, <code>C:\\Program Files\\SAP Kokpit</code> altında duracak. Müşterileriniz, ayarlarınız ve yedekleriniz bugünkü klasörde kalır.') + '</p><p>' : '')
      + T('Windows izin isteyince <b>Evet</b> deyin; Kokpit kapanıp yeniden açılır. Müşterileriniz, ayarlarınız ve şifreleriniz değişmez.'),
    extra: u?.notlar ? `<div class="md">${markdown(u.notlar)}</div>` : '',
    ok: u ? T('Güncelle') : T('Kur'),
    no: T('Sonra'),
  });
  if (!ok) return;
  const busy = (on) => { state.updating = on; paintUpdate(); render(); };
  busy(true);
  try { await call('guncelle_kur'); } catch { busy(false); }
}

/** MCP klasörü yokken (yeni bilgisayar) gösterilen ekran. */
function renderSetup(dir) {
  document.body.classList.add('setup');
  $('#main').innerHTML = T`
    <form id="setup-form" class="setup-box">
      <h1>Proje klasörünü seçin</h1>
      <p>Size, müşterilerinize ve bu bilgisayara özel her şey bu klasörde durur: müşteri klasörleri, kurallar, ayarlar ve yedekler.</p>
      <p>Klasörünüz zaten varsa onu seçin; içindeki müşterilerle açılır.</p>
      <label class="field"><span>Klasör</span><div class="input"><input id="setup-dir" value="${esc(dir)}" autocomplete="off" spellcheck="false"><button type="button" id="setup-pick" class="btn">Seç…</button></div></label>
      <label class="field"><span>SAP geliştirici adı</span><div class="input"><input id="setup-dev" maxlength="12" autocomplete="off" spellcheck="false"></div></label>
      <div class="error" id="setup-err"></div>
      <button type="submit" class="btn accent">Başla</button>
    </form>`;
  $('#setup-pick').onclick = async () => {
    try { $('#setup-dir').value = await invoke('klasor_sec', { baslangic: $('#setup-dir').value }) || $('#setup-dir').value; } catch (x) { $('#setup-err').textContent = String(x); }
  };
  $('#setup-form').onsubmit = async (e) => {
    e.preventDefault();
    const b = $('#setup-form [type=submit]');
    b.disabled = true;
    b.textContent = T('Hazırlanıyor…');
    $('#setup-err').textContent = '';
    try {
      const r = await invoke('klasor_tara', { yol: $('#setup-dir').value });
      if (r.kokler.length > 1) throw T`Burada ${r.kokler.length} Kokpit klasörü var; birini seçin: ${r.kokler.map((k) => k.yol).join(', ')}`;
      if (!r.kokler.length && r.engel) throw r.engel;
      if (!r.kokler.length && r.klasorler.length && !await confirmDialog({ title: T('Bu klasör proje klasörü olsun mu?'), text: folderUse(r.klasorler), ok: T('Kur') })) throw '';
      await invoke('klasor_degistir', { ...(r.kokler.length ? { islem: 'baglan', yol: r.kokler[0].yol } : { islem: 'kur', yol: r.yol }), gelistirici: $('#setup-dev').value });
    } catch (err) {
      $('#setup-err').textContent = String(err);
      b.disabled = false;
      b.textContent = T('Başla');
    }
  };
}

// ---------- Kenar çubuğu ----------

/** Kısa ad: "SAP-Test-210" ve client 210 -> "Test". */
function sysLabel(s) {
  const n = s.name.replace(/^SAP[-_ ]?/i, '').replace(new RegExp(`[-_ ]?${s.client}$`), '') || s.name;
  return /^(prod|prd|live|canli)$/.test(fold(n)) ? T('Canlı') : n;
}

/** Sistem etiketi. Kırmızı yalnızca canlıdadır; nokta yalnızca bir eksik varsa görünür. */
function sysTag(c, s) {
  const x = systemState(c, s);
  return `<span class="tag ${s.live ? 'live' : ''}" title="${esc([s.name, hostOf(s.url), x.cls !== 'off' && x.text].filter(Boolean).join(' · '))}">${x.cls === 'part' ? `<span class="dot ${x.cls}"></span>` : ''}<b>${esc(sysLabel(s))}</b>${esc(s.client)}</span>`;
}

/** Aramanın sonuçları: önce müşteriler, sonra sistemler, sonra uygulamalar. */
function search(q) {
  const has = (...t) => fold(t.filter(Boolean).join(' ')).includes(q);
  const cs = state.customers;
  return [
    ...cs.filter((c) => has(c.id, c.label, c.summary)).map((c) => ({ c, ad: c.id, alt: T`${c.systems.length} sistem` })),
    ...cs.flatMap((c) => c.systems.filter((s) => has(s.name, s.client, !/^\d+$/.test(q) && hostOf(s.url), s.live && 'canlı live')).map((s) => ({ c, sys: s.name, ad: `${s.name} ${s.client}`, alt: c.id }))),
    ...cs.flatMap((c) => (state.apps[c.id] || []).filter((x) => has(x.klasor, x.baslik, x.bsp)).map((x) => ({ c, app: x.klasor, ad: x.klasor, alt: [c.id, x.baslik].filter(Boolean).join(' · ') }))),
  ].slice(0, 30);
}

function renderNav() {
  const q = fold(state.query.trim());
  $('#nav-foot').innerHTML = settingsNav();
  state.hits = q ? search(q) : [];
  if (q) {
    state.hitAt = Math.min(state.hitAt, Math.max(0, state.hits.length - 1));
    $('#nav').innerHTML = `<div class="nav-group"><span>${state.hits.length ? T('Sonuçlar') : T('Sonuç yok')}</span></div>
      ${state.hits.map((h, i) => `<button class="nav-item cust ${i === state.hitAt ? 'hit' : ''}" data-hit="${i}" style="${tint(h.c)}"><span class="nav-swatch">${h.app ? ICON.folder : esc(initials(h.c.id))}</span>
        <span class="nav-text"><div class="nav-title">${esc(h.ad)}</div><div class="nav-sub">${esc(h.alt)}</div></span></button>`).join('')}
      ${state.hits.length ? T('<p class="nav-hint">Enter sayfasını açar, Ctrl+Enter müşteriyi Claude ile açar.</p>') : ''}`;
    $('#nav .hit')?.scrollIntoView({ block: 'nearest' });
    return;
  }
  const item = (c) => `
      <div class="nav-cust"><button class="nav-item cust ${state.view === c.id ? 'active' : ''}" data-view="${esc(c.id)}" style="${tint(c)}">
        <span class="nav-swatch">${esc(initials(c.id))}</span><span class="nav-text nav-title">${esc(c.id)}</span>
        ${c.problems.length ? T('<span class="dot bad" title="Ayar hatası"></span>') : ''}
      </button><span class="nav-acts">${openBtns(c)}</span></div>${state.view === c.id && c.systems.length ? `<div class="nav-systems" style="${tint(c)}">${c.systems.map((s) => {
        const x = systemState(c, s);
        return `<button class="nav-sys" data-view="${esc(c.id)}" data-sys="${esc(s.name)}" title="${esc(`${x.text} · ${hostOf(s.url)}`)}"><span class="dot ${x.cls}"></span><span>${esc(s.name)}</span><span class="mono">${esc(s.client)}</span></button>`;
      }).join('')}</div>` : ''}`;
  $('#nav').innerHTML = T`
    <button class="nav-item ${state.view === 'home' ? 'active' : ''}" data-view="home">
      <span class="nav-icon">${ICON.home}</span><span class="nav-text nav-title">Çalışma</span>
    </button>
    <div class="nav-group"><span>Müşteriler</span><button class="ghost icon" data-add title="Sistem ekle (Ctrl+N)" aria-label="Sistem ekle">${ICON.plus}</button><button class="ghost icon" data-add-folder title="Klasör ekle: var olan bir klasörü müşteri yap" aria-label="Klasör ekle">${ICON.folderAdd}</button></div>${state.customers.map(item).join('')}`;
}

function openHit(h) {
  if (!h) return;
  const q = $('#q');
  q.value = '';
  state.query = '';
  q.blur();
  go(h.c.id, h.app ? 'uygulamalar' : 'sistemler');
  if (h.sys) showCard(h.sys);
}

const showCard = (name) => $(`#main [data-card="${CSS.escape(name)}"]`)?.scrollIntoView({ block: 'start' });

async function launch(c, act, app = null, session = null) {
  if (act !== 'klasor') await autoRead(c); // Claude, sistemin sürümünü bilerek başlasın
  try { toast(`${c.id}: ${TR(await call('calistir', { id: c.id, islem: act, uygulama: app, oturum: session }))}`); } catch {}
}

function renderFooter() {
  $('#btn-refresh').title = T`Yenile (F5) · ${state.lastCheck
    ? T`son kontrol ${state.lastCheck.toLocaleTimeString(LOC, { hour: '2-digit', minute: '2-digit' })}`
    : T('kontrol ediliyor…')}`;
}

// ---------- Çalışma (açılış) ----------

/** Kullanıcının düzeltmesi gereken eksikler: [{ baslik, aciklama, buton }] */
function todos() {
  const list = [];
  const add = (baslik, aciklama, buton) => list.push({ baslik, aciklama, buton });
  // Tek hamlede çok şey düzeltenler üstte.
  if (state.settings && !state.settings.gelistirici && state.customers.some(isAdt)) {
    add(T('Ayarlar'), T("Geliştirici adı boş; Claude request'e yazamaz"), T`<button class="btn small" data-view="${SETTINGS}">Ad gir</button>`);
  }
  const broken = statusRows().filter((r) => r.onar);
  if (broken.length) {
    add(T('Kural durumu'), T`Kurallar veya müşteri bilgisi eksik: ${broken.map((r) => esc(r.id)).join(', ')}`, T`<button class="btn small" data-view="${STATUS}">Durumu aç</button>`);
  }
  for (const c of state.customers) {
    c.problems.forEach((p, i) => add(esc(c.id), esc(TR(p.mesaj)), fixButton(c, i) || T`<button class="btn small" data-view="${esc(c.id)}">Müşteriyi aç</button>`));
    for (const s of c.systems.filter(pwMissing)) {
      const pw = s.credTarget && !s.credSaved;
      add(`${esc(c.id)} · ${esc(s.name)}`, s.plainPassword ? T('Şifre .env dosyasında açık metin olarak duruyor') : T('Şifre girilmemiş; bağlantı açılmaz'),
        pw ? T`<button class="btn small" data-cust="${esc(c.id)}" data-pw="${esc(s.name)}">Şifre gir</button>` : T`<button class="btn small" data-view="${esc(c.id)}">Müşteriyi aç</button>`);
    }
  }
  return list;
}

/** Hatanın düğmesinde yazan. İlk grubu Rust düzeltir (onarim.rs), ikincisi ilgili pencereyi açar. */
const FIXES = {
  kurallar: T('Düzelt'), agents: T('Düzelt'), workspace: T('Düzelt'), yorum: T('Düzelt'), ortak: T('Yeni sürümü kullan'), salt: T('Salt okunur yap'),
  duzenle: T('Düzenle'), sifre: T('Şifreyi değiştir'), sertifika: T('Sertifika'), ekle: T('Sistem ekle'), yedek: T('Yedekten geri yükle'), vsp: T('vsp\'yi güncelle'),
};
const fixButton = (c, i) => (FIXES[c.problems[i].duzelt] ? `<button class="btn small" data-cust="${esc(c.id)}" data-fix="${i}">${FIXES[c.problems[i].duzelt]}</button>` : '');

async function fixProblem(c, p, button) {
  const s = c.systems.find((x) => x.name === p.sistem);
  switch (p.duzelt) {
    case 'duzenle': return editSystemDialog(c, s);
    case 'sifre': return passwordDialog(c, s);
    case 'sertifika': return certDialog(c, s);
    case 'ekle': return addSystemDialog(c);
    case 'yedek': return go(c.id, 'yedekler');
    case 'vsp': await updateVsp(button); return loadCustomers();
  }
  const ask = {
    yorum: T('Dosyadaki yorumlar silinir. Eski hâli yedeklenir; <b>Yedekler</b> sekmesinden geri alınabilir.'),
    ortak: T('Elle değiştirdiğiniz ortak kural dosyalarının yerine Kokpit\'in yeni sürümleri konur. Bu, bütün müşterileri etkiler. Sizin dosyalarınız <code>_kokpit\\yedek\\_ortak</code> klasöründe saklanır.'),
  }[p.duzelt];
  if (ask && !await confirmDialog({ title: FIXES[p.duzelt] + '?', text: ask, ok: FIXES[p.duzelt] })) return;
  button.disabled = true;
  try { toast(`${c.id}: ${TR(await call('musteri_onar', { id: c.id, tur: p.duzelt, sistem: p.sistem }))}`); } catch {}
  await loadCustomers();
}

/** Ayar hatalarının tam metinleri; `id` boşsa bütün müşterilerinki. */
function problemsDialog(id = '') {
  const cs = state.customers.filter((c) => c.problems.length && (!id || c.id === id));
  openDialog(T`
    <div class="dialog-body scroll"><h2>Ayar hataları</h2>
      ${cs.map((c) => T`<div class="problem"><div class="problem-head"><b>${esc(c.id)}</b><button class="btn small" data-open="${esc(c.id)}">Müşteriyi aç</button></div>
        <ul>${c.problems.map((p, i) => `<li><span>${esc(TR(p.mesaj))}</span>${fixButton(c, i)}</li>`).join('')}</ul></div>`).join('')}</div>
    <div class="dialog-foot"><button class="btn accent" data-yes>Kapat</button></div>`,
  (d, close) => {
    d.classList.add('wide');
    d.querySelectorAll('[data-open]').forEach((b) => { b.onclick = () => { close(); go(b.dataset.open); }; });
    d.querySelectorAll('[data-fix]').forEach((b) => {
      const c = cs.find((x) => x.id === b.dataset.cust);
      b.onclick = () => { close(); fixProblem(c, c.problems[b.dataset.fix], b); };
    });
    d.querySelector('[data-yes]').onclick = close;
    d.querySelector('[data-yes]').focus();
  });
}

const SETUP_STATE = { yeni: ['ok', T('Oluşturuldu')], guncel: ['ok', T('Güncellendi')], tamam: ['', T('Tamam')], eksik: ['bad', T('Kurulamadı')] };

/** Müşteri klasörünün kurulumunu baştan yapar ve ne yapıldığını gösterir. */
async function setupCustomer(c, button) {
  button.disabled = true;
  button.textContent = T('Kuruluyor…');
  const r = await call('musteri_kur', { id: c.id }).catch(() => null);
  state.rules = {};
  await loadCustomers();
  if (r) setupReport(c.id, r);
}

function setupReport(id, r) {
  openDialog(T`
    <div class="dialog-body scroll"><h2>${esc(id)}: kurulum ${r.uyarilar.length ? T('uyarılarla bitti') : T('tamam')}</h2>
      ${r.uyarilar.map((u) => `<div class="note warn" style="margin-bottom:8px">${ICON.err}<div class="grow">${esc(u)}</div></div>`).join('')}
      <div class="problem"><ul>${r.adimlar.map((s) => `<li><code class="mono">${esc(s.yol)}</code><span class="badge ${SETUP_STATE[s.durum][0]}">${SETUP_STATE[s.durum][1]}</span></li>`).join('')}</ul></div>
      ${r.degisen.length ? T`<div class="problem"><b>AGENTS.md'de güncellenen bilgiler</b><ul>${r.degisen.map((x) => `<li>${esc(x.alan)}: <span class="mono">${esc(x.eski || '-')} → ${esc(x.yeni || '-')}</span></li>`).join('')}</ul></div>` : ''}
      <p>Değişiklik, <b>yeni açılan</b> Claude oturumlarında geçerli olur.</p></div>
    <div class="dialog-foot"><button class="btn accent" data-yes>Kapat</button></div>`,
  (d, close) => {
    d.classList.add('wide');
    d.querySelector('[data-yes]').onclick = close;
    d.querySelector('[data-yes]').focus();
  });
}

/** Müşteride son çalışma zamanı: Kokpit'ten açılış veya Claude kullanım kaydı, hangisi yeniyse. Bilinmiyorsa 0. */
function lastOf(c) {
  const rows = (state.usage || []).flatMap((t) => t.satirlar || []).filter((r) => r.yer === c.id);
  return Math.max(state.last[c.id]?.zaman ?? 0, ...rows.map((r) => r.saatMs));
}

function dayText(ms) {
  if (!ms) return '';
  const day = (d) => new Date(d).setHours(0, 0, 0, 0);
  const n = Math.round((day(Date.now()) - day(ms)) / 86400000);
  if (n <= 0) return T('bugün');
  if (n === 1) return T('dün');
  if (n < 7) return T`${n} gün önce`;
  return n < 30 ? T`${Math.floor(n / 7)} hafta önce` : T`${Math.floor(n / 30)} ay önce`;
}

/** Müşterinin üstüne gelince çıkan başlatma düğmeleri. */
const openBtns = (c) => T`
    <button class="btn icon small" data-cust="${esc(c.id)}" data-act="claude" title="Claude ile aç" aria-label="${esc(c.id)}: Claude ile aç">${ICON.term}</button>
    <button class="btn icon small" data-cust="${esc(c.id)}" data-act="vscode" title="VS Code ile aç" aria-label="${esc(c.id)}: VS Code ile aç" ${c.workspace ? '' : 'disabled'}>${ICON.code}</button>`;

const HERO_MAX = 3;

/** En son çalışılan müşteri: rengi, sistemleri, uygulamaları ve başlatma butonları. */
function resumeCard(c, when) {
  const apps = needApps(c);
  const top = (apps || []).slice(0, HERO_MAX);
  const talk = talks().find((o) => o.yer === c.id);
  const right = (s) => (s.live ? T('Onay ister') : pwMissing(s) ? T('Şifre eksik') : s.readOnly ? T('Salt okunur') : T('Yazılabilir'));
  const more = (n, tab, ad) => (n > 0 ? T`<button class="link" data-view="${esc(c.id)}" data-totab="${tab}">${n} ${ad} daha</button>` : '');
  return T`
    <section class="resume" style="${tint(c)}">
      <div class="resume-field">
        <div><h1><button data-view="${esc(c.id)}" title="Müşteri sayfasını aç">${esc(c.id)}</button></h1><div>Son çalışma: ${when}</div></div>
        <div class="resume-sys">${c.systems.slice(0, HERO_MAX + 1).map((s) => `<div>${sysTag(c, s)}<span>${right(s)}</span></div>`).join('')}${c.cloud ? T`<div><b>ADT MCP</b><span>${esc(cloudState(c).text)}</span></div>` : ''}${more(c.systems.length - HERO_MAX - 1, 'sistemler', T('sistem'))}</div>
      </div>
      <div class="resume-body">
        <div class="resume-go"><button class="btn accent big" data-cust="${esc(c.id)}" data-act="claude">${ICON.term} Claude ile devam et</button>
          <button class="btn big" data-cust="${esc(c.id)}" data-act="vscode" ${c.workspace ? '' : 'disabled'}>${ICON.code} VS Code</button>${talk ? T`<button class="btn big" data-cust="${esc(c.id)}" data-resume="${esc(talk.id)}" title="${esc(dateTime(talk.son))}">Son sohbete dön</button>` : ''}</div>
        <div class="list-head"><span>Uygulamalar</span>${more((apps?.length ?? 0) - HERO_MAX, 'uygulamalar', T('uygulama'))}</div>
        ${top.map((x) => `<div class="line"><span class="line-name">${esc(x.klasor)}</span><span class="grow">${esc(x.baslik)}</span></div>`).join('')}
        ${apps && !apps.length ? T`<div class="line"><span class="grow">Klasörde Fiori uygulaması yok.</span><button class="btn" data-view="${esc(c.id)}" data-totab="uygulamalar">Uygulama ekle</button></div>` : ''}
      </div>
    </section>`;
}

const oldVsp = () => (state.vsp?.klasorler || []).filter((k) => k[2]);

/** Eski vsp.exe kullanan klasör varsa güncelleme önerir. */
function vspNote() {
  const old = oldVsp();
  if (!old.length) return '';
  return T`<div class="note warn" style="margin-top:16px;align-items:center">${ICON.info}<div style="flex:1">${old.map((k) => `${esc(k[0])} (${esc(k[1])})`).join(', ')} eski vsp sürümünü kullanıyor. Kokpit'in önerdiği sürüm: ${esc(state.vsp.surum)}.</div><button class="btn small" data-vsp-update>Hepsini güncelle</button></div>`;
}

const loadVsp = () => invoke('vsp_durumu').then((v) => { state.vsp = v; render(); }).catch(() => {});

const HOME_TABS = [['bugun', T('Bugün')], ['degisiklik', T('Değişiklikler')], ['yapayzeka', T('Yapay zekâ')], ['yapilacak', T('Yapılacaklar')]];

function renderHome() {
  if (!state.customers.length) return T('<div class="page"><div class="empty"><p>Henüz müşteri yok.</p><button class="btn accent" data-add>Sistem ekle</button> <button class="btn" data-add-folder>Klasör ekle</button> <button class="btn" data-bundle="yukle">Yedekten geri yükle</button></div></div>');
  const tab = HOME_TABS.some(([id]) => id === state.tab) ? state.tab : 'bugun';
  const n = todos().length + (oldVsp().length ? 1 : 0);
  const body = { bugun: homeToday, degisiklik: () => changeView(), yapayzeka: homeAi, yapilacak: homeTodos }[tab]();
  return `
    <div class="page home">
      ${updateNote()}
      ${folderNote()}
      <div class="tabs" style="margin-top:0">${HOME_TABS.map(([id, ad]) => `<button class="tab ${tab === id ? 'active' : ''}" data-view="home" data-totab="${id}" ${tab === id ? 'aria-current="page"' : ''}>${ad}${id === 'yapilacak' && n ? `<span class="tab-n">${n}</span>` : ''}</button>`).join('')}</div>
      ${body}
    </div>`;
}

/** Claude'da sürdürülebilen sohbetler, yeniden eskiye. Claude bir sohbeti yalnızca başladığı klasörde açar. */
const talks = () => (state.usage || []).filter((t) => t.ad === 'Claude').flatMap((t) => t.oturumlar)
  .filter((o) => o.devam && state.customers.some((c) => c.id === o.yer)).sort((a, b) => b.son - a.son);

/** Süzgeçteki dönemin başı (ms): bugün için gece yarısı, 0 için başlangıç yok. */
const since = (days) => (!days ? 0 : days === 1 ? new Date().setHours(0, 0, 0, 0) : Date.now() - days * 86400000);

const HOME_MAX = 5;

function homeToday() {
  const [c, t] = state.customers.map((x) => [x, lastOf(x)]).sort((a, b) => b[1] - a[1])[0];
  const list = talks().slice(0, HOME_MAX);
  const chg = state.changes || [];
  const talk = (o) => {
    const x = state.customers.find((y) => y.id === o.yer);
    const objs = [...new Set(chg.filter((y) => y.oturum === o.id && y.nesne).map((y) => y.nesne))];
    return T`<div class="chg" style="${tint(x)}"><span class="nav-swatch">${esc(initials(x.id))}</span>
      <div class="row-main"><div class="chg-name">${esc(x.id)}</div><div class="row-desc">${esc(dateTime(o.son))} · ${esc(o.model)} · ${o.istek.toLocaleString(LOC)} yanıt${objs.length ? ` · <span title="${esc(objs.join(', '))}">${esc(objs.slice(0, 3).join(', '))}${objs.length > 3 ? '…' : ''}</span>` : ''}</div></div>
      <button class="btn small" data-cust="${esc(x.id)}" data-resume="${esc(o.id)}">Devam et</button></div>`;
  };
  return `
    ${usageStrip()}
    ${t ? T`<h2 class="home-title">Kaldığın yer</h2>${resumeCard(c, dayText(t))}` : T('<div class="empty">Başlamak için soldan bir müşteri seçin.</div>')}
    ${dayTimeline()}
    ${list.length ? T`<h2 class="home-title">Son sohbetler</h2><div class="card">${list.map(talk).join('')}</div>` : ''}
    ${chg.length ? T`<div class="list-head" style="margin-top:26px"><h2 class="home-title">Son değişiklikler</h2><button class="link" data-view="home" data-totab="degisiklik">Tümünü göster</button></div>
      <div class="card">${changeGroups(chg.slice(0, 200), 'gun').flatMap((g) => g.rows).slice(0, HOME_MAX).map((r) => changeRow(r, { date: true })).join('')}</div>` : ''}`;
}

function homeTodos() {
  const list = todos();
  if (!list.length && !oldVsp().length) return T('<div class="empty">Yapılacak bir şey yok. Eksik şifre veya ayar hatası çıkarsa burada görünür.</div>');
  return `${list.length ? `<div class="card"><div class="rows" style="border-top:0">${list.map((t) => `<div class="row"><div class="row-main"><div class="row-label">${t.baslik}</div><div class="row-desc">${t.aciklama}</div></div>${t.buton}</div>`).join('')}</div></div>` : ''}${vspNote()}`;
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
    state.days = r.gunler;
    state.changes = r.degisiklikler.filter((x) => !deleted.has(x.id)); // okuma sürerken silinen geri gelmesin
    if (r.uyari && loud) toast(r.uyari, 'err');
    checkAlerts();
  } catch (e) {
    state.usage ??= [];
    state.changes ??= [];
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

/** Yüzde işareti Türkçede başta, İngilizcede sondadır. */
const pcts = (x) => (LANG === 'en' ? `${x}%` : `%${x}`);
const pctText = (p) => (p > 0 && p < 1 ? '<1' : String(Math.round(p)));

/** Sınır, bugüne kadarki ortalama hızla ne zaman dolar? Dönemin başında tahmin güvenilir olmadığı için verilmez. */
function forecast(l, at) {
  if (!l.sifirlanmaMs || !l.sureMs || !at || limitOld(l) || l.yuzde <= 0) return null;
  if (l.yuzde >= 100) return { text: T('Hak bitti'), bad: true };
  const elapsed = at - (l.sifirlanmaMs - l.sureMs);
  if (elapsed < l.sureMs * 0.1) return null;
  const end = at + ((100 - l.yuzde) / l.yuzde) * elapsed;
  if (end >= l.sifirlanmaMs) return { text: T('Bu hızla sıfırlanana kadar yeter'), bad: false };
  return { text: end <= Date.now() ? T('Bu hızla bitmek üzere') : T`Bu hızla ${clock(end)} biter`, bad: true, end };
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
const customerLimit = (id) => state.settings?.limits?.[id] || 0;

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
      once(`${t.ad}|${l.ad}|${level}`, period, T`${t.ad}: ${TR(l.ad)} hakkının %${Math.round(l.yuzde)}'i kullanıldı`, T`${f ? `${f.text}. ` : ''}${clock(l.sifirlanmaMs)} sıfırlanır.`);
      if (level === 90) localStorage.setItem(`uyari:${t.ad}|${l.ad}|75`, period);
    }
    const week = t.limitler.find((x) => x.ad === 'Haftalık');
    for (const [yer, s] of Object.entries(weeklyShares(t))) {
      const max = customerLimit(yer);
      if (max && s.hafta >= max) once(`${t.ad}|musteri|${yer}|${max}`, String(Math.round(week.sifirlanmaMs / 3600000)), T`${yer} haftalık sınırını aştı`, T`${t.ad} hakkınızın yaklaşık %${pctText(s.hafta)}'i bu müşteriye gitti (sınır %${max}).`);
    }
  }
}

/** Ana sayfada kalan hak: işareti kaldırılmayan her sınır gösterilir. */
const usageKey = (t, l) => `${t.ad}/${l.ad}`;
const onHome = (key) => !state.settings?.usageHidden.includes(key);

function usageStrip() {
  if (!state.settings) return ''; // seçim okunmadan gösterilip kaybolmasın
  const cards = (state.usage || []).flatMap((t) => t.limitler.filter((l) => onHome(usageKey(t, l))).map((l) => {
    const old = limitOld(l);
    const st = limitState(l);
    const when = old ? T('Yeni oran ilk kullanımdan sonra görünür') : l.sifirlanmaMs ? T`${clock(l.sifirlanmaMs)} sıfırlanır` : '';
    return `<button class="mini" data-view="${USAGE}" title="${esc(when)}">
      <span class="mini-top"><span class="mini-name">${esc(t.ad)} · ${esc(TR(l.ad).replace(/ \(.*\)$/, ''))}</span><b class="${old || st === 'ok' ? '' : `${st}-text`}">${old ? T('Sıfırlandı') : T`%${limitLeft(l)} kaldı`}</b></span>
      <span class="bar"><i style="width:${old ? 100 : limitLeft(l)}%;background:var(--${st === 'ok' ? 'accent' : st})"></i></span></button>`;
  }));
  return cards.length ? `<div class="minis">${cards.join('')}</div>` : '';
}

function clock(ms) {
  const d = new Date(ms);
  const time = d.toLocaleTimeString(LOC, { hour: '2-digit', minute: '2-digit' });
  const day = (x) => new Date(x).toDateString();
  if (day(ms) === day(Date.now())) return T`bugün ${time}`;
  if (day(ms) === day(Date.now() + 86400000)) return T`yarın ${time}`;
  return `${d.toLocaleDateString(LOC, { day: 'numeric', month: 'long' })} ${time}`;
}

function short(n) {
  const f = (x, u) => `${x.toLocaleString(LOC, { maximumFractionDigits: x < 10 ? 1 : 0 })} ${u}`;
  return n >= 1e9 ? f(n / 1e9, T('Mr')) : n >= 1e6 ? f(n / 1e6, T('Mn')) : n >= 1e3 ? f(n / 1e3, T('B')) : String(n);
}

// Her yanıtta sohbetin tamamı önbellekten yeniden okunur; toplama katılırsa tek sohbet milyonlarca token görünür.
const freshTokens = (x) => x.token - x.onbellek;
const NEW_TOKENS = T('Yeni işlenen token: yazdıklarınız, okunan dosyalar ve Claude\'un yanıtları.');
const CACHED_TOKENS = T('Önbellekten yeniden okunan token: her yanıtta sohbetin o ana kadarki tamamı yeniden sayılır. Token başına haktan, yeni token\'ın en çok onda biri kadar harcar.');
const tokenHeads = () => T`<th class="n" title="${NEW_TOKENS}">Yeni token</th><th class="n" title="${CACHED_TOKENS}">Önbellekten</th>`;
const tokenCells = (x) => `<td class="n" title="${freshTokens(x).toLocaleString(LOC)}">${short(freshTokens(x))}</td><td class="n" title="${x.onbellek.toLocaleString(LOC)}">${short(x.onbellek)}</td>`;

function limitCard(t, l) {
  const key = usageKey(t, l);
  const pin = T`<label class="pin"><input type="checkbox" data-usage-home="${esc(key)}" ${onHome(key) ? 'checked' : ''} ${!state.settings || state.settings.hata ? 'disabled' : ''}>Ana sayfaya ekle</label>`;
  if (limitOld(l)) return T`<div class="stat"><div class="stat-label">${esc(TR(l.ad))}</div><div class="stat-value">Sıfırlandı</div><div class="stat-note">Yeni oran, ilk kullanımdan veya tazelemeden sonra görünür.</div>${pin}</div>`;
  const st = limitState(l);
  const f = forecast(l, t.limitZamaniMs);
  const badge = { ok: '', warn: T('<span class="badge warn">Azalıyor</span>'), bad: T('<span class="badge bad">Bitmek üzere</span>') }[st];
  return T`
    <div class="stat">
      <div class="stat-label">${esc(TR(l.ad))} ${badge}</div>
      <div class="stat-value">${pcts(limitLeft(l))} <small>kaldı</small></div>
      <div class="bar" title="%${Math.round(l.yuzde)} kullanıldı"><i style="width:${limitLeft(l)}%;background:var(--${st === 'ok' ? 'accent' : st})"></i></div>
      <div class="stat-note">%${Math.round(l.yuzde)} kullanıldı${l.sifirlanmaMs ? T` · ${clock(l.sifirlanmaMs)} sıfırlanır` : ''}</div>
      ${f ? `<div class="stat-note ${f.bad ? 'warn-text' : ''}">${esc(f.text)}</div>` : ''}
      ${pin}
    </div>`;
}

/** Satırları bir alana (yer, model) göre toplar; payı büyük olan önce. */
function sumBy(rows, key) {
  const m = new Map();
  for (const r of rows) {
    const x = m.get(r[key]) ?? { ad: r[key], istek: 0, token: 0, onbellek: 0, agirlik: 0 };
    x.istek += r.istek; x.token += r.token; x.onbellek += r.onbellek; x.agirlik += r.agirlik;
    m.set(r[key], x);
  }
  return [...m.values()].sort((a, b) => b.agirlik - a.agirlik);
}

function usageTable(title, rows, week = null) {
  const total = rows.reduce((n, r) => n + r.agirlik, 0) || 1;
  const pct = (r) => { const p = (r.agirlik / total) * 100; return p > 0 && p < 1 ? '<1' : Math.round(p); };
  return T`
    <table class="usage tight">
      <thead><tr><th>${title}</th><th class="wide">Pay (yaklaşık)</th>${week ? T('<th class="n" title="Haftalık hakkın bu müşteriye giden kısmı (yaklaşık)">Haftalık hak</th>') : ''}<th class="n">Yanıt</th>${tokenHeads()}</tr></thead>
      <tbody>${rows.map((r) => T`<tr><td title="${esc(TR(r.ad))}">${esc(TR(r.ad))}</td>
        <td><div class="share"><div class="bar"><i style="width:${(r.agirlik / total) * 100}%"></i></div><span>${pcts(pct(r))}</span></div></td>
        ${week ? `<td class="n">${week[r.ad] ? pcts(pctText(week[r.ad].hafta)) : '—'}</td>` : ''}<td class="n">${r.istek.toLocaleString(LOC)}</td>${tokenCells(r)}</tr>`).join('')}</tbody>
    </table>`;
}

function usageTool(t) {
  const open = T`<button class="btn" data-usage-page="${t.ad}">Hesap sayfasını aç</button>`;
  const head = `<div class="usage-head"><h2>${t.ad}</h2>${t.plan ? `<span class="badge">${esc(t.plan)}</span>` : ''}<span class="grow">${t.limitZamaniMs ? T`Kalan hak: ${clock(t.limitZamaniMs)} itibarıyla` : ''}</span>${open}</div>`;
  if (!t.var) return T`${head}<div class="empty">Bu bilgisayarda ${t.ad} kullanımı yok. Kullanmaya başlayınca burada görünür.</div>`;
  const start = since(state.usageDays);
  const rows = t.satirlar.filter((r) => r.saatMs >= start);
  const products = t.urunler.length ? T`<p class="usage-note">Haftalık hakkın harcandığı yer: ${t.urunler.map(([ad, p]) => `<b>${esc(TR(ad))}</b> ${pcts(Math.round(p))}`).join(', ')}. Tablolar yalnızca bu bilgisayardaki ${t.ad === 'Claude' ? 'Claude Code' : t.ad} kullanımını gösterir.</p>` : '';
  return `${head}
    ${t.limitler.length ? `<div class="stats">${t.limitler.map((l) => limitCard(t, l)).join('')}</div>` : T('<div class="empty">Kalan hak bilgisi henüz yok.</div>')}
    ${products}
    ${rows.length ? usageTable(T('Müşteri / klasör'), sumBy(rows, 'yer'), Object.keys(weeklyShares(t)).length ? weeklyShares(t) : null) + usageTable(T('Model'), sumBy(rows, 'model')) : T('<div class="empty">Bu dönemde kullanım yok.</div>')}`;
}

const monthName = (ay) => new Date(`${ay}-15T12:00:00`).toLocaleDateString(LOC, { month: 'long', year: 'numeric' });

/** Saklanan aylık geçmiş; her ay Excel'e aktarılabilir. */
function monthsView() {
  const months = [...new Set(state.months.map((m) => m.ay))].sort().reverse();
  if (!months.length) return '';
  const row = (ay) => {
    const rows = state.months.filter((m) => m.ay === ay);
    const tools = [...new Set(rows.map((m) => m.arac))].map((arac) => {
      const list = rows.filter((m) => m.arac === arac).sort((a, b) => b.agirlik - a.agirlik);
      const total = list.reduce((n, m) => n + m.agirlik, 0) || 1;
      return `<b>${esc(arac)}</b>: ${list.slice(0, 5).map((m) => `${esc(TR(m.yer))} ${pcts(pctText((m.agirlik / total) * 100))}`).join(', ')}${list.length > 5 ? '…' : ''}`;
    });
    return T`<div class="row"><div class="row-main"><div class="row-label">${esc(monthName(ay))}</div><div class="row-desc">${tools.join(' · ')}</div></div>
      <button class="btn small" data-report="${esc(ay)}">Excel'e aktar</button></div>`;
  };
  return T`<div class="usage-head"><h2>Aylar</h2><span class="grow">Claude ve Codex eski kayıtlarını siler; Kokpit günlük toplamları saklar. Yalnızca bu bilgisayardaki kullanım.</span></div>
    <div class="card"><div class="rows" style="border-top:0">${months.map(row).join('')}</div></div>`;
}

const dateTime = (ms) => new Date(ms).toLocaleString(LOC, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });

/** Müşteri sayfasındaki Kullanım sekmesi. */
function customerUsage(c) {
  if (!state.usage) return T('<div class="empty">Kullanım kayıtları okunuyor…</div>');
  const shares = customerShares(c.id);
  const max = customerLimit(c.id);
  const start = Date.now() - 7 * 86400000;
  const calls = new Map();
  for (const x of state.usage.flatMap((t) => t.cagrilar)) if (x.yer === c.id && x.saatMs >= start) calls.set(x.sunucu, (calls.get(x.sunucu) || 0) + x.adet);
  const sessions = state.usage.flatMap((t) => t.oturumlar.filter((o) => o.yer === c.id).map((o) => ({ ...o, arac: t.ad }))).sort((a, b) => b.agirlik - a.agirlik);
  const total = sessions.reduce((n, o) => n + o.agirlik, 0) || 1;
  const cards = shares.map(([t, s]) => T`
    <div class="stat"><div class="stat-label">${t.ad}: haftalık haktan ${max && s.hafta >= max ? T('<span class="badge bad">Sınır aşıldı</span>') : ''}</div>
      <div class="stat-value">${pcts(pctText(s.hafta))} <small>bu müşteriye</small></div>
      <div class="bar"><i style="width:${Math.min(100, s.hafta)}%;background:var(--${max && s.hafta >= max ? 'bad' : 'accent'})"></i></div>
      <div class="stat-note">Bugün %${pctText(s.bugun)}</div></div>`).join('');
  return T`
    ${cards ? `<div class="stats">${cards}</div>` : '<div class="note">' + ICON.info + T('<div>Bu hafta bu müşteride kullanım yok veya kalan hak bilgisi henüz alınmadı.</div></div>')}
    <div class="card" style="margin-top:12px"><div class="rows" style="border-top:0">
      <div class="row"><div class="row-main"><div class="row-label">Haftalık uyarı sınırı</div><div class="row-desc">${max ? T`Bu müşteri haftalık hakkın %${max}'ini geçince uyarılırsınız.` : T('Sınır yok.')} Kullanım durdurulmaz.</div></div>
        <button class="btn small" data-limit>${max ? T('Değiştir') : T('Sınır koy')}</button></div>
      <div class="row"><div class="row-main"><div class="row-label">SAP çağrıları (son 7 gün)</div><div class="row-desc">${[...calls].sort((a, b) => b[1] - a[1]).map(([s, n]) => `${esc(s)}: ${n.toLocaleString(LOC)}`).join(' · ') || T('Çağrı yok.')}</div></div></div>
    </div></div>
    ${sessions.length ? T`<div class="section-title">En çok hak harcayan sohbetler</div>
      <table class="usage tight"><thead><tr><th>Tarih</th><th>Model</th><th class="n">Müşteri payı</th><th class="n">Yanıt</th>${tokenHeads()}<th style="width:92px"></th></tr></thead>
      <tbody>${sessions.slice(0, 10).map((o) => `<tr><td title="${esc(dateTime(o.bas))} – ${esc(dateTime(o.son))}">${esc(dateTime(o.bas))}</td><td title="${esc(o.model)}">${esc(o.model)}</td>
        <td class="n">${pcts(pctText((o.agirlik / total) * 100))}</td><td class="n">${o.istek.toLocaleString(LOC)}</td>${tokenCells(o)}
        <td class="n">${o.devam ? T`<button class="link" data-resume="${esc(o.id)}" title="Bu sohbeti Claude terminalinde açar">Devam et</button>` : ''}</td></tr>`).join('')}</tbody></table>` : ''}
    <p class="usage-note">Her yanıtta sohbetin tamamı önbellekten yeniden okunur; bu yüzden önbellek sayısı hızla büyür. Bu token'lar haktan, yeni token'ın en çok onda biri kadar harcar. Yüzdeler yaklaşıktır: haftalık haktan Claude Code'a giden kısım, bu bilgisayardaki kullanıma göre müşterilere dağıtılır. Aynı hesabı başka bir bilgisayarda da kullanıyorsanız o kullanım da buraya dağılır.</p>`;
}

const periodBtns = () => [[1, T('Bugün')], [7, T('Son 7 gün')], [30, T('Son 30 gün')]]
  .map(([d, label]) => `<button class="btn ${state.usageDays === d ? 'accent' : ''}" data-days="${d}" aria-pressed="${state.usageDays === d}">${label}</button>`).join('');

function renderUsage() {
  return settingsPage(T('Ne kadar hakkınız kaldı ve nerede harcandı.'), T`
      <div class="usage-bar">${periodBtns()}<span class="grow"></span>
        <button class="btn" data-usage-refresh ${state.usageBusy ? 'disabled' : ''}>${state.usageBusy ? T('Okunuyor…') : T('Tazele')}</button></div>
      ${state.usage ? state.usage.map(usageTool).join('') : T('<div class="empty">Kullanım kayıtları okunuyor…</div>')}
      ${monthsView()}
      <div class="usage-head"><h2>GitHub Copilot</h2><span class="grow">Kullanım bilgisini bilgisayara kaydetmez; GitHub hesabınızdan görülür.</span><button class="btn" data-usage-page="Copilot">Hesap sayfasını aç</button></div>
      <p class="usage-note">Pay, model ve token türlerinin fiyat oranlarıyla hesaplanan bir tahmindir; sağlayıcının kesin hesabı değildir. Her yanıtta sohbetin tamamı önbellekten yeniden okunur; bu yüzden önbellek sayısı hızla büyür. Bu token'lar haktan, yeni token'ın en çok onda biri kadar harcar.</p>`);
}

// ---------- Değişiklikler ----------

const CHG_MAX = 100; // "Hepsini göster" denene kadar en çok bu kadar satır
const deleted = new Set(); // bu açılışta silinen kayıtlar

/** Yerel saatle gün: 2026-12-25 (arka uçtaki gün adlarıyla aynı). */
const dayKey = (ms) => { const d = new Date(ms); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
const longDay = (key) => new Date(`${key}T12:00:00`).toLocaleDateString(LOC, { day: 'numeric', month: 'long', year: 'numeric', weekday: 'long' });

/** Kayıtları güne veya taşıma isteğine göre gruplar. Aynı nesneye yinelenen aynı işlem tek satır olur. */
function changeGroups(list, by) {
  const groups = new Map();
  for (const x of list) {
    const key = by === 'gun' ? dayKey(x.ms) : x.tasima && `${x.yer}|${x.tasima}`; // istek numarası müşteriler arasında çakışabilir
    if (!groups.has(key)) groups.set(key, { key, first: x, ids: [], map: new Map() });
    const g = groups.get(key);
    g.ids.push(x.id);
    const k = [x.yer, x.sunucu, x.islem, x.nesne, x.tasima].join('|');
    if (!g.map.has(k)) g.map.set(k, { ...x, ids: [], bad: 0 });
    const r = g.map.get(k);
    r.ids.push(x.id);
    r.bad += x.hata;
  }
  const out = [...groups.values()].map((g) => ({ ...g, rows: [...g.map.values()] }));
  return by === 'gun' ? out : [...out.filter((g) => g.key), ...out.filter((g) => !g.key)];
}

/** `del`: silme düğmesinin başvurusu (grup.satır); yoksa satır silinemez. */
function changeRow(r, { date = false, own = false, del = '', open = null } = {}) {
  const c = state.customers.find((x) => x.id === r.yer);
  const n = r.ids.length;
  const badge = !r.bad ? T('<span class="badge">Gönderildi</span>') : r.bad === n ? T('<span class="badge bad">Hata</span>') : T`<span class="badge warn">${r.bad} hata</span>`;
  const time = date ? dateTime(r.ms) : new Date(r.ms).toLocaleTimeString(LOC, { hour: '2-digit', minute: '2-digit' });
  return T`<div class="chg" ${c ? `style="${tint(c)}"` : ''}><span class="chg-time ${date ? 'long' : ''}">${esc(time)}</span>
      <div class="row-main"><div class="chg-top">${NO_CODE.includes(r.islem) ? `<div class="chg-name mono" title="${esc(r.nesne)}">${esc(r.nesne || '—')}</div>` : T`<button class="chg-name mono" data-code="${esc(r.ids.join(','))}" title="Eski ve yeni kodu göster">${esc(r.nesne || '—')}</button>`}${n > 1 ? `<small>×${n}</small>` : ''}</div>
        <div class="row-desc">${esc([TR(r.islem), own ? '' : TR(r.yer), r.sunucu, r.tasima].filter(Boolean).join(' · '))}</div></div>
      ${badge}
      ${open?.has(r.oturum) ? T`<button class="link" data-cust="${esc(r.yer)}" data-resume="${esc(r.oturum)}" title="Bu değişikliğin yapıldığı sohbeti Claude terminalinde açar">Sohbeti aç</button>` : ''}
      ${del ? T`<button class="btn icon small flat" data-chg-del="${del}" title="Kaydı sil" aria-label="${esc(r.nesne)}: kaydı sil">${ICON.trash}</button>` : ''}</div>`;
}

/** Değişiklik listesi: müşteri sayfasında o müşterinin, Çalışma'da hepsinin. */
function changeView(own = null) {
  if (!state.changes) return T('<div class="empty">Kayıtlar okunuyor…</div>');
  const f = state.chg;
  const all = own ? state.changes.filter((x) => x.yer === own.id) : state.changes;
  const info = T`<div class="note" style="margin-top:16px">${ICON.info}<div>Bu bilgisayardaki Claude kayıtlarından okunur ve siz silene kadar Kokpit'te saklanır. Çağrının gönderildiğini gösterir; SAP'deki kesin durum için sürüm yönetimine ve taşıma isteğine bakın.</div></div>`;
  if (!all.length) return T`<div class="empty">Kayıtlı bir değişiklik yok. Claude SAP'de bir nesneyi değiştirince burada görünür.</div>${info}`;
  const places = [...new Set(state.changes.map((x) => x.yer))].sort(byName);
  const yer = places.includes(f.yer) ? f.yer : '';
  const q = fold(f.q.trim());
  const start = since(f.gun);
  const list = all.filter((x) => x.ms >= start && (own || !yer || x.yer === yer) && (!f.hata || x.hata)
    && (!q || fold([x.nesne, x.tasima, x.sunucu, TR(x.islem)].join(' ')).includes(q)));
  const groups = changeGroups(list, f.grup);
  state.chgGroups = groups;
  const open = new Set(talks().map((o) => o.id));
  const by = (id, label) => `<button class="btn small ${f.grup === id ? 'accent' : ''}" data-chg-by="${id}" aria-pressed="${f.grup === id}">${label}</button>`;
  const option = (v, label, on) => `<option value="${esc(v)}" ${on ? 'selected' : ''}>${esc(label)}</option>`;
  const title = (g) => (f.grup === 'gun' ? esc(longDay(g.key)) : g.key ? `<span class="mono">${esc(g.first.tasima)}</span>${own ? '' : ` · ${esc(TR(g.first.yer))}`}` : T('Taşıma isteği olmayanlar'));
  const total = groups.reduce((n, g) => n + g.rows.length, 0);
  let left = state.open.has('#degisiklik') ? Infinity : CHG_MAX;
  const cards = groups.map((g, i) => {
    const rows = g.rows.slice(0, left);
    left -= rows.length;
    return !rows.length ? '' : T`<div class="chg-head"><h3>${title(g)}</h3><span class="grow">${g.ids.length} değişiklik</span>${f.grup !== 'gun' && g.key ? T`<button class="link" data-request="${i}">Özet</button>` : ''}<button class="link" data-chg-del="${i}">Hepsini sil</button></div>
      <div class="card">${rows.map((r, j) => changeRow(r, { date: f.grup !== 'gun', own: Boolean(own), del: `${i}.${j}`, open })).join('')}</div>`;
  }).join('');
  return T`
    <div class="rule-bar">
      <div class="input grow"><input id="chg-q" type="search" placeholder="Nesne veya taşıma isteği ara" aria-label="Nesne veya taşıma isteği ara" value="${esc(f.q)}" autocomplete="off" spellcheck="false"></div>
      ${own ? '' : T`<div class="input"><select id="chg-cust" aria-label="Müşteri">${option('', T('Tüm müşteriler'), !yer)}${places.map((p) => option(p, TR(p), p === yer)).join('')}</select></div>`}
      <div class="input"><select id="chg-days" aria-label="Dönem">${[[0, T('Tüm zamanlar')], [1, T('Bugün')], [7, T('Son 7 gün')], [30, T('Son 30 gün')]].map(([v, ad]) => option(v, ad, v === f.gun)).join('')}</select></div>
      <label class="pin"><input type="checkbox" id="chg-bad" ${f.hata ? 'checked' : ''}>Yalnızca hatalar</label>
    </div>
    <div class="usage-bar" style="margin-top:12px">${by('gun', T('Güne göre'))}${by('istek', T('Taşıma isteğine göre'))}<span class="grow"></span>
      ${list.length ? T`<button class="btn small danger" data-chg-del="hepsi">Listelenenleri sil (${list.length.toLocaleString(LOC)})</button>` : ''}</div>
    ${cards || T('<div class="empty">Bu süzgece uyan kayıt yok.</div>')}
    ${total > CHG_MAX && !state.open.has('#degisiklik') ? T`<button class="btn" data-more="#degisiklik" aria-expanded="false">Hepsini göster (${total})</button>` : ''}
    ${info}`;
}

/** `ref`: "hepsi" (listelenenler), "3" (grup) veya "3.5" (satır). */
async function deleteChanges(ref) {
  const [g, r] = ref.split('.').map(Number);
  const ids = ref === 'hepsi' ? state.chgGroups.flatMap((x) => x.ids) : r === undefined ? state.chgGroups[g].ids : state.chgGroups[g].rows[r].ids;
  if (!(await confirmDialog({
    title: ids.length === 1 ? T('Kayıt silinsin mi?') : T`${ids.length} kayıt silinsin mi?`,
    text: T("Yalnızca Kokpit'in listesinden silinir ve geri alınamaz. SAP'deki nesnelere ve Claude sohbetlerine dokunulmaz."),
    ok: T('Sil'),
    danger: true,
  }))) return;
  try { await call('degisiklik_sil', { kimlikler: ids }); } catch { return; }
  ids.forEach((id) => deleted.add(id));
  state.changes = state.changes.filter((x) => !deleted.has(x.id));
  toast(ids.length === 1 ? T('Kayıt silindi.') : T`${ids.length} kayıt silindi.`);
  render();
}

// ---------- Günün zaman çizgisi ve raporlar ----------

const hourSpan = (i) => `${String(i).padStart(2, '0')}.00–${String((i + 1) % 24).padStart(2, '0')}.00`;
const DAY_MAX = 30; // Claude daha eski kayıtlarını siler

/** Bir günün müşterilere göre çalışması, en çok çalışılan önce. */
function dayWork(key) {
  const map = new Map();
  const at = (yer) => map.get(yer) ?? map.set(yer, { yer, saat: new Map(), istek: 0, sohbet: new Set(), cagri: 0, chg: [] }).get(yer);
  for (const t of state.usage || []) {
    for (const r of t.satirlar) if (dayKey(r.saatMs) === key) {
      const x = at(r.yer);
      const h = new Date(r.saatMs).getHours();
      x.saat.set(h, (x.saat.get(h) || 0) + r.istek);
      x.istek += r.istek;
    }
    for (const r of t.cagrilar) if (dayKey(r.saatMs) === key) at(r.yer).cagri += r.adet;
  }
  for (const r of state.changes || []) if (dayKey(r.ms) === key) at(r.yer).chg.push(r);
  // Sohbet birden çok güne yayılabilir; o gün müşteride çalışma varsa sayılır.
  for (const o of (state.usage || []).flatMap((t) => t.oturumlar)) if (dayKey(o.bas) <= key && dayKey(o.son) >= key) map.get(o.yer)?.sohbet.add(o.id);
  return [...map.values()].sort((a, b) => b.istek - a.istek || b.chg.length - a.chg.length);
}

function dayTimeline() {
  if (!state.usage) return '';
  const day = new Date();
  day.setHours(12, 0, 0, 0);
  day.setDate(day.getDate() - state.dayBack);
  const key = dayKey(day);
  const work = dayWork(key);
  const used = work.flatMap((x) => [...x.saat.keys(), ...x.chg.map((r) => new Date(r.ms).getHours())]);
  const [from, to] = [Math.min(8, ...used), Math.max(18, ...used)];
  const hours = Array.from({ length: to - from + 1 }, (_, i) => from + i);
  const max = Math.max(1, ...work.flatMap((x) => [...x.saat.values()]));
  const line = (x) => {
    const c = state.customers.find((y) => y.id === x.yer);
    return `<div class="tl-row" style="${c ? tint(c) : ''}"><span class="tl-name" title="${esc(TR(x.yer))}">${c ? `<button class="link" data-view="${esc(c.id)}">${esc(c.id)}</button>` : esc(TR(x.yer))}</span>${hours.map((h) => {
      const n = x.saat.get(h) || 0;
      const m = x.chg.filter((r) => new Date(r.ms).getHours() === h).length;
      return n || m ? `<i class="l${n ? Math.ceil((n / max) * 4) : 0}" data-tip="${esc(`${hourSpan(h)}: ${T`${n} yanıt`}${m ? ` · ${T`${m} SAP değişikliği`}` : ''}`)}">${m ? '<s></s>' : ''}</i>` : '<i></i>';
    }).join('')}</div>`;
  };
  return T`<section class="fig"><div class="fig-head tl-head"><h2>Günün zaman çizgisi</h2>
        <button class="btn icon small flat" data-day="1" title="Önceki gün" aria-label="Önceki gün" ${state.dayBack >= DAY_MAX ? 'disabled' : ''}><span class="turn-l">${ICON.chev}</span></button>
        <span class="tl-day" role="status">${state.dayBack ? esc(longDay(key)) : T('Bugün')}</span>
        <button class="btn icon small flat" data-day="-1" title="Sonraki gün" aria-label="Sonraki gün" ${state.dayBack ? '' : 'disabled'}><span class="turn-r">${ICON.chev}</span></button>
        <span class="grow"></span><button class="btn small" data-day-report="${key}" ${work.length ? '' : 'disabled'}>Gün raporu</button></div>
      ${work.length ? T`<div class="tl" style="--hours:${hours.length}">${work.map(line).join('')}
        <div class="tl-row tl-axis"><span></span>${hours.map((h) => `<span>${h % 2 === from % 2 ? String(h).padStart(2, '0') : ''}</span>`).join('')}</div></div>
        <p class="usage-note tl-key"><span class="tl-dot"></span>Nokta, o saatte SAP'de değişiklik yapıldığını gösterir. Rengi belirgin saatlerde Claude daha çok yanıt vermiştir.</p>` : T('<div class="empty">Bu gün için çalışma kaydı yok.</div>')}</section>`;
}

/** Değişiklikleri nesneye göre toplar: rapor, denemeleri değil son durumu anlatır. */
function objectRows(list) {
  const map = new Map();
  for (const r of [...list].sort((a, b) => a.ms - b.ms)) {
    const k = [r.nesne, r.sunucu].join('|');
    const x = map.get(k) ?? map.set(k, { nesne: r.nesne || '—', tasima: new Set(), islem: new Set(), n: 0 }).get(k);
    x.islem.add(TR(r.islem));
    if (r.tasima) x.tasima.add(r.tasima);
    x.n++;
    x.son = r;
  }
  return [...map.values()].map((x) => ({ ...x, islem: [...x.islem].join(', '), tasima: [...x.tasima].join(', '), sonuc: x.son.hata ? T('Son işlem hatalı') : T('Gönderildi') }))
    .sort((a, b) => byName(a.nesne, b.nesne));
}

const reportNote = () => T('Claude\'un bu bilgisayardaki kayıtlarından hazırlandı. "Gönderildi", çağrının hatasız yanıtlandığını gösterir; kesin durum için SAP\'deki taşıma isteğine bakın.');

/** Rapor: { ad, baslik, alt, bolum: [{ baslik, metin, tablo: [[başlıklar], [satır], ...] }] } */
function dayReport(key) {
  const work = dayWork(key);
  const sum = (f) => work.reduce((n, x) => n + f(x), 0);
  return {
    ad: `${T('Gun-raporu')}-${key}`,
    baslik: T`Gün raporu: ${longDay(key)}`,
    alt: T`${work.length} müşteri / klasör · ${sum((x) => x.istek)} yanıt · ${sum((x) => x.chg.length)} SAP değişikliği`,
    bolum: work.map((x) => {
      const h = [...x.saat.keys()].sort((a, b) => a - b);
      const parts = [h.length ? T`${hourSpan(h[0]).slice(0, 5)}–${hourSpan(h.at(-1)).slice(6)} arasında ${h.length} ayrı saatte çalışıldı` : '',
        T`${x.istek} yanıt`, x.sohbet.size ? T`${x.sohbet.size} sohbet` : '', x.cagri ? T`${x.cagri} SAP çağrısı` : ''];
      return {
        baslik: TR(x.yer),
        metin: parts.filter(Boolean).join(' · '),
        tablo: x.chg.length ? [[T('Nesne'), T('İşlem'), T('Taşıma isteği'), T('Sonuç')], ...objectRows(x.chg).map((r) => [r.nesne, r.islem, r.tasima || '—', r.sonuc])] : null,
      };
    }),
  };
}

/** Taşıma isteğinin özeti; listedeki süzgeçten bağımsız olarak isteğin bütün kayıtları. */
function requestReport(yer, tasima) {
  const list = state.changes.filter((x) => x.yer === yer && x.tasima === tasima);
  const rows = objectRows(list);
  const bad = rows.filter((r) => r.son.hata).length;
  const ms = list.map((x) => x.ms);
  return {
    ad: `${tasima}-${yer}`,
    baslik: T`Taşıma isteği ${tasima}`,
    alt: [TR(yer), ...new Set(list.map((x) => x.sunucu))].join(' · '),
    bolum: [{
      baslik: T('Özet'),
      metin: [T`${rows.length} nesne`, T`${list.length} işlem`, `${dateTime(Math.min(...ms))} – ${dateTime(Math.max(...ms))}`, bad ? T`${bad} nesnede son işlem hatalı` : T('Son işlemlerin hepsi hatasız')].join(' · '),
    }, {
      baslik: T('Nesneler'),
      tablo: [[T('Nesne'), T('İşlem'), T('Kez'), T('Son işlem'), T('Sonuç')], ...rows.map((r) => [r.nesne, r.islem, String(r.n), dateTime(r.son.ms), r.sonuc])],
    }],
  };
}

const reportHtml = (r) => `<h1>${esc(r.baslik)}</h1><p>${esc(r.alt)}</p>${r.bolum.map((b) => `<h2>${esc(b.baslik)}</h2>${b.metin ? `<p>${esc(b.metin)}</p>` : ''}${b.tablo ? `<table><thead><tr>${b.tablo[0].map((x) => `<th>${esc(x)}</th>`).join('')}</tr></thead><tbody>${b.tablo.slice(1).map((s) => `<tr>${s.map((x) => `<td>${esc(x)}</td>`).join('')}</tr>`).join('')}</tbody></table>` : ''}`).join('')}<p><small>${esc(reportNote())}</small></p>`;
const reportText = (r) => [r.baslik, r.alt, ...r.bolum.map((b) => ['', b.baslik, b.metin, ...(b.tablo || []).map((s) => s.join('\t'))].filter((x) => x !== undefined).join('\n')), '', reportNote()].join('\n');

function reportDialog(r) {
  openDialog(T`
    <div class="dialog-body scroll"><div class="report">${reportHtml(r)}</div></div>
    <div class="dialog-foot"><button class="btn" data-no>Kapat</button><button class="btn" data-copy>Kopyala</button><button class="btn accent" data-save>Dosyaya kaydet</button></div>`,
  (d, close) => {
    d.classList.add('wide');
    d.querySelector('[data-no]').onclick = close;
    d.querySelector('[data-copy]').onclick = async () => {
      // Word ve Outlook tabloyu, düz metin alanları metni alır.
      const blob = (type, s) => new Blob([s], { type });
      try {
        await navigator.clipboard.write([new ClipboardItem({ 'text/html': blob('text/html', reportHtml(r)), 'text/plain': blob('text/plain', reportText(r)) })]);
        toast(T('Rapor kopyalandı; e-postaya veya Word\'e yapıştırabilirsiniz.'));
      } catch { toast(T('Kopyalanamadı.'), 'err'); }
    };
    d.querySelector('[data-save]').onclick = async () => {
      const html = `<!DOCTYPE html><html lang="${LANG}"><meta charset="utf-8"><title>${esc(r.baslik)}</title><style>body{font:15px/1.5 "Segoe UI",sans-serif;max-width:820px;margin:40px auto;padding:0 20px;color:#1c1c1c}h1{font-size:24px;margin:0 0 4px}h2{font-size:17px;margin:26px 0 4px}p{margin:4px 0;color:#444}table{width:100%;border-collapse:collapse;margin-top:8px}th,td{text-align:left;vertical-align:top;padding:6px 10px 6px 0;border-bottom:1px solid #d5d5d5;overflow-wrap:anywhere}th{font-size:13px;color:#555}small{color:#666}@media print{body{margin:0;max-width:none}}</style>${reportHtml(r)}</html>`;
      try { toast(T`${await call('rapor_kaydet', { ad: r.ad, html })} İndirilenler klasörüne yazıldı.`); close(); } catch {}
    };
    d.querySelector('[data-save]').focus();
  });
}

// ---------- Kod farkı ----------

const NO_CODE = ['Aktivasyon', 'Silme', 'Nesne işlemi']; // bu işlemlerde kod gönderilmez
const SAME_MAX = 8; // bundan uzun aynı bölümün ortası gizlenir

/** Fark satırlarını iki sütuna dizer: [eski, yeni] veya gizlenen satır sayısı. */
function sideBySide(lines) {
  const out = [];
  let del = [];
  let add = [];
  let same = [];
  const flush = () => { for (let i = 0; i < Math.max(del.length, add.length); i++) out.push([del[i], add[i], true]); del = []; add = []; };
  const calm = (last) => {
    const first = !out.length;
    const [a, b] = [first ? 0 : 3, last ? 0 : 3];
    if (same.length > SAME_MAX) {
      out.push(...same.slice(0, a).map((s) => [s, s]), same.length - a - b, ...(b ? same.slice(-b).map((s) => [s, s]) : []));
    } else out.push(...same.map((s) => [s, s]));
    same = [];
  };
  for (const l of lines) {
    if (l.tur === ' ') { flush(); same.push(l.metin); continue; }
    calm(false);
    (l.tur === '-' ? del : add).push(l.metin);
  }
  flush();
  calm(true);
  return out;
}

function codeView(k) {
  const head = T`<div class="cmp-head"><b>${esc(dateTime(k.ms))}</b><span>${k.tam ? T('Kaynağın tamamı gönderildi') : T('Yalnızca değişen parça')}</span></div>`;
  if (k.tam && !k.onceki) {
    return T`${head}<div class="note">${ICON.info}<div>Önceki hâli kayıtta yok; gönderilen kod olduğu gibi gösteriliyor.</div></div><pre class="diff">${k.satirlar.map((l) => `<span>${esc(l.metin)}</span>`).join('')}</pre>`;
  }
  if (k.satirlar.every((l) => l.tur === ' ')) return T`${head}<div class="note">${ICON.info}<div>Gönderilen kod öncekiyle aynı.</div></div>`;
  const cell = (s, cls) => `<code class="${s === undefined ? 'none' : cls}">${esc(s ?? '')}</code>`;
  return T`${head}<div class="cmp"><span class="cmp-t">Eski</span><span class="cmp-t">Yeni</span>${sideBySide(k.satirlar).map((r) => (typeof r === 'number' ? `<span class="cmp-skip">${T`${r} aynı satır`}</span>` : cell(r[0], r[2] ? 'del' : '') + cell(r[1], r[2] ? 'add' : ''))).join('')}</div>`;
}

async function codeDialog(ids) {
  const r = state.changes.find((x) => ids.includes(x.id));
  let l;
  try { l = await call('degisiklik_kodu', { kimlikler: ids }); } catch { return; }
  const lost = ids.length - l.length;
  openDialog(T`
    <div class="dialog-body scroll"><h2 class="mono">${esc(r?.nesne || T('Kod farkı'))}</h2>
      ${l.map(codeView).join('')}
      ${lost ? T`<div class="note" style="margin-top:12px">${ICON.info}<div>${lost} işlemin kodu bulunamadı. Claude birkaç haftadan eski kayıtlarını siler; o değişiklik için SAP'deki sürüm yönetimine bakın.</div></div>` : ''}
      <p class="usage-note">Kod, Claude'un bu bilgisayardaki kaydından o anda okunur; Kokpit saklamaz.</p></div>
    <div class="dialog-foot"><button class="btn accent" data-yes>Kapat</button></div>`,
  (d, close) => {
    d.classList.add('wide', 'xwide');
    d.querySelector('[data-yes]').onclick = close;
    d.querySelector('[data-yes]').focus();
  });
}

// ---------- Çalışma > Yapay zekâ ----------

/** Hakkın harcanma hızı: kullanılan pay, dönemin geçen süresiyle karşılaştırılır. */
function paceCard(t, l) {
  if (limitOld(l) || !l.sifirlanmaMs || !l.sureMs) return '';
  const gone = Math.min(100, Math.max(0, ((Date.now() - (l.sifirlanmaMs - l.sureMs)) / l.sureMs) * 100));
  const diff = Math.round(l.yuzde - gone);
  const f = forecast(l, t.limitZamaniMs);
  const st = limitState(l);
  return T`<div class="stat">
      <div class="stat-label">${esc(t.ad)} · ${esc(TR(l.ad))}</div>
      <div class="stat-value">${pcts(Math.round(l.yuzde))} <small>kullanıldı</small></div>
      <div class="pace" data-tip="${esc(T`Sürenin ${pcts(Math.round(gone))} kadarı geçti`)}"><div class="bar"><i style="width:${Math.min(100, l.yuzde)}%;background:var(--${st === 'ok' ? 'accent' : st})"></i></div><s style="left:${gone}%"></s></div>
      <div class="stat-note">${Math.abs(diff) < 5 ? T('Süreyle aynı hızda') : diff > 0 ? T`Süreden ${diff} puan önde: hızlı harcanıyor` : T`Süreden ${-diff} puan geride: rahat`}</div>
      <div class="stat-note ${f?.bad ? 'warn-text' : ''}">${f ? esc(f.text) : T`${clock(l.sifirlanmaMs)} sıfırlanır`}</div>
    </div>`;
}

const CAL_WEEKS = 26;

/** Etkinlik takvimi: her sütun bir hafta (pazartesiden), koyuluk o günkü yanıt sayısı. */
function activityCalendar() {
  const count = new Map();
  for (const d of state.days) count.set(d.gun, (count.get(d.gun) || 0) + d.istek);
  if (!count.size) return '';
  const changed = new Map();
  for (const x of state.changes || []) { const k = dayKey(x.ms); changed.set(k, (changed.get(k) || 0) + 1); }
  // Eşikler çeyreklerdir: tek bir yoğun gün diğerlerini soldurmasın.
  const sorted = [...count.values()].filter(Boolean).sort((a, b) => a - b);
  const cuts = [0.25, 0.5, 0.75].map((p) => sorted[Math.floor(p * (sorted.length - 1))]);
  const level = (n) => (n ? 1 + cuts.filter((x) => n > x).length : 0);
  const now = new Date();
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate() - ((now.getDay() + 6) % 7) - (CAL_WEEKS - 1) * 7, 12);
  const today = dayKey(now);
  const first = [...count.keys()].sort()[0]; // öncesi bilinmiyor: "çalışılmadı" gibi görünmesin
  let cells = '';
  let months = '';
  for (let i = 0; i < CAL_WEEKS * 7; i++) {
    const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i, 12);
    const key = dayKey(d);
    if (key > today) break;
    if (d.getDate() === 1 && i < (CAL_WEEKS - 1) * 7) months += `<span style="grid-column:${Math.floor(i / 7) + 1}">${esc(d.toLocaleDateString(LOC, { month: 'short' }))}</span>`;
    if (key < first) { cells += '<i></i>'; continue; }
    const n = count.get(key) || 0;
    const m = changed.get(key) || 0;
    cells += `<i class="l${level(n)}" data-tip="${esc(`${longDay(key)}: ${T`${n} yanıt`}${m ? ` · ${T`${m} SAP değişikliği`}` : ''}`)}"></i>`;
  }
  const active = [...count].filter(([k, n]) => n && k >= dayKey(start)).length;
  const weekday = (i) => new Date(2024, 0, 1 + i, 12).toLocaleDateString(LOC, { weekday: 'short' }); // 1 Ocak 2024 pazartesi
  return T`<section class="fig"><div class="fig-head"><h2>Etkinlik takvimi</h2><span class="grow">Son ${CAL_WEEKS} haftada ${active} gün çalışıldı</span>
        <span class="cal-key"><span>Az</span>${[0, 1, 2, 3, 4].map((i) => `<i class="l${i}"></i>`).join('')}<span>Çok</span></span></div>
      <div class="cal" style="--weeks:${CAL_WEEKS}"><div class="cal-months">${months}</div><div class="cal-days">${[0, 2, 4].map((i) => `<span style="grid-row:${i + 1}">${esc(weekday(i))}</span>`).join('')}</div>
        <div class="cal-grid" role="img" aria-label="Günlük yanıt sayısı">${cells}</div></div></section>`;
}

/** Yanıtların günün saatlerine dağılımı. */
function hoursChart(rows) {
  const h = Array(24).fill(0);
  for (const r of rows) h[new Date(r.saatMs).getHours()] += r.istek;
  const max = Math.max(...h);
  if (!max) return '';
  return T`<section class="fig"><div class="fig-head"><h2>Günün saatleri</h2><span class="grow">En yoğun: ${hourSpan(h.indexOf(max))} (${max.toLocaleString(LOC)} yanıt)</span></div>
      <div class="hours" role="img" aria-label="Saatlere göre yanıt sayısı">${h.map((n, i) => `<div data-tip="${esc(`${hourSpan(i)}: ${T`${n} yanıt`}`)}"><i style="height:${(n / max) * 100}%"></i></div>`).join('')}</div>
      <div class="hours-axis">${[0, 6, 12, 18].map((i) => `<span>${String(i).padStart(2, '0')}.00</span>`).join('')}</div></section>`;
}

/** Modeller yan yana: ne kadar iş, yanıt başına ne kadar hak, SAP'de ne kadar hata. */
const FEW = 20; // bundan az değişiklikte hata oranı bir şey söylemez
function modelTable(start) {
  const rows = (state.usage || []).flatMap((t) => {
    const list = sumBy(t.satirlar.filter((r) => r.saatMs >= start), 'model').filter((m) => m.istek);
    const low = Math.min(...list.map((m) => m.agirlik / m.istek).filter((x) => x > 0));
    const talk = t.oturumlar.filter((o) => o.son >= start);
    const model = new Map(t.oturumlar.map((o) => [o.id, o.model]));
    return list.map((m) => {
      const chg = state.changes.filter((x) => x.ms >= start && model.get(x.oturum) === m.ad);
      return { ...m, sohbet: talk.filter((o) => o.model === m.ad).length, chg: chg.length, bad: chg.filter((x) => x.hata).length, kat: Number.isFinite(low) ? m.agirlik / m.istek / low : 0 };
    });
  });
  if (!rows.length) return '';
  const num = (n) => n.toLocaleString(LOC);
  const rate = (r) => (!r.chg ? '—' : r.chg < FEW ? T`<span title="${r.chg} değişiklik karşılaştırmak için az">${r.bad} / ${r.chg}</span>` : pcts(pctText((r.bad / r.chg) * 100)));
  return T`<section class="fig"><div class="fig-head"><h2>Model karşılaştırması</h2></div>
      <table class="usage tight"><thead><tr><th>Model</th><th class="n">Yanıt</th><th class="n">Sohbet</th><th class="n" title="Aynı aracın yanıt başına en az hak harcayan modeline göre">Yanıt başına hak</th><th class="n">Değişiklik</th><th class="n">Hata oranı</th></tr></thead>
      <tbody>${rows.map((r) => `<tr><td title="${esc(r.ad)}">${esc(r.ad)}</td><td class="n">${num(r.istek)}</td><td class="n">${num(r.sohbet)}</td><td class="n">${r.kat ? `${r.kat.toLocaleString(LOC, { maximumFractionDigits: 1 })}×` : '—'}</td><td class="n">${num(r.chg)}</td><td class="n">${rate(r)}</td></tr>`).join('')}</tbody></table>
      <p class="usage-note">1×, yanıt başına en az hak harcayan modeldir. SAP değişiklikleri, sohbette en çok kullanılan modele yazılır; ${FEW} değişiklikten azında oran yerine sayı gösterilir. Modellere farklı zorlukta işler verildiyse oranlar tek başına hangisinin iyi olduğunu göstermez.</p></section>`;
}

function homeAi() {
  if (!state.usage || !state.changes) return T('<div class="empty">Kullanım kayıtları okunuyor…</div>');
  const days = state.usageDays;
  const start = since(days);
  const all = state.usage.flatMap((t) => t.satirlar);
  const rows = all.filter((r) => r.saatMs >= start);
  const talkList = state.usage.flatMap((t) => t.oturumlar).filter((o) => o.son >= start);
  const calls = state.usage.flatMap((t) => t.cagrilar).filter((x) => x.saatMs >= start);
  const chg = state.changes.filter((x) => x.ms >= start);
  const sum = (l, k) => l.reduce((n, x) => n + x[k], 0);
  const num = (n) => n.toLocaleString(LOC);
  const [answers, bad] = [sum(rows, 'istek'), chg.filter((x) => x.hata).length];
  const before = days === 7 ? sum(all.filter((r) => r.saatMs >= start - 7 * 86400000 && r.saatMs < start), 'istek') : 0;
  const delta = before ? Math.round((answers / before - 1) * 100) : 0;
  const tile = (label, value, note) => `<div class="stat"><div class="stat-label">${label}</div><div class="stat-value">${value}</div><div class="stat-note">${note}</div></div>`;
  const pace = state.usage.flatMap((t) => t.limitler.map((l) => paceCard(t, l))).join('');
  // Müşteri başına: harcanan ile yapılan iş yan yana.
  const by = new Map();
  const at = (yer) => by.get(yer) ?? by.set(yer, { istek: 0, sohbet: 0, cagri: 0, chg: 0, bad: 0 }).get(yer);
  for (const r of rows) at(r.yer).istek += r.istek;
  for (const o of talkList) at(o.yer).sohbet++;
  for (const x of calls) at(x.yer).cagri += x.adet;
  for (const x of chg) { at(x.yer).chg++; at(x.yer).bad += x.hata; }
  const table = [...by].sort((a, b) => b[1].istek - a[1].istek);
  const top = Math.max(1, ...table.map(([, x]) => x.istek));
  return T`
    ${pace ? T`<h2 class="home-title">Harcama hızı</h2><div class="stats pace-cards">${pace}</div><p class="usage-note">Çubuktaki çizgi, dönemin geçen süresini gösterir. Dolu kısım çizgiyi geçtiyse hak süreden hızlı harcanıyordur.</p>` : ''}
    ${activityCalendar()}
    <div class="usage-bar" style="margin-top:28px">${periodBtns()}<span class="grow"></span><button class="link" data-view="${USAGE}">Ayrıntılı kullanım</button></div>
    <div class="stats" style="margin-top:12px">
      ${tile(T('Yanıt'), num(answers), before ? (delta ? T`Önceki 7 güne göre ${delta > 0 ? '+' : '−\u2060'}${pcts(Math.abs(delta))}` : T('Önceki 7 günle aynı')) : T`${short(sum(rows, 'token') - sum(rows, 'onbellek'))} yeni token`)}
      ${tile(T('Sohbet'), num(talkList.length), talkList.length ? T`${new Set(talkList.map((o) => o.yer)).size} klasörde` : '')}
      ${tile(T('SAP çağrısı'), num(sum(calls, 'adet')), T`${new Set(calls.map((x) => `${x.yer}|${x.sunucu}`)).size} bağlantıda`)}
      ${tile(T('SAP değişikliği'), num(chg.length), chg.length ? T`${pcts(pctText((bad / chg.length) * 100))} hatalı` : T('Değişiklik yok'))}
    </div>
    ${hoursChart(rows)}
    ${modelTable(start)}
    ${table.length ? T`<section class="fig"><div class="fig-head"><h2>Müşterilere göre</h2></div>
      <table class="usage tight"><thead><tr><th>Müşteri / klasör</th><th style="width:26%">Yanıt</th><th class="n">Sohbet</th><th class="n">SAP çağrısı</th><th class="n">Değişiklik</th><th class="n">Hata</th></tr></thead>
      <tbody>${table.map(([yer, x]) => `<tr><td title="${esc(TR(yer))}">${esc(TR(yer))}</td><td><div class="share"><div class="bar"><i style="width:${(x.istek / top) * 100}%"></i></div><span>${num(x.istek)}</span></div></td>
        <td class="n">${num(x.sohbet)}</td><td class="n">${num(x.cagri)}</td><td class="n">${num(x.chg)}</td><td class="n">${num(x.bad)}</td></tr>`).join('')}</tbody></table></section>` : T('<div class="empty">Bu dönemde kullanım yok.</div>')}
    <p class="usage-note">Yalnızca bu bilgisayardaki Claude Code ve Codex kayıtlarından. Sildiğiniz değişiklik kayıtları sayılmaz.</p>`;
}

// ---------- Ayarlar ve Kurallar (sap-adt sunucusu) ----------

const SETTINGS = '#ayarlar';
const RULES = '#kurallar';
const STATUS = '#durum';
const EXTENSIONS = '#uzantilar';
const SETTINGS_TABS = [[SETTINGS, T('Genel')], [RULES, T('Kurallar')], [EXTENSIONS, T('Plugin ve skiller')], [STATUS, T('Kural durumu')], [USAGE, T('Kullanım')]];
const PAGES = { home: renderHome, [USAGE]: renderUsage, [SETTINGS]: renderSettings, [RULES]: renderRules, [EXTENSIONS]: renderExtensions, [STATUS]: renderStatus };

const isAdt = (c) => c.systems.some((s) => s.launcher === 'sap-adt');
/** ADT'siz (SOAP-RFC, salt okunur) sistemlerin müşterisi. */
const isRfc = (c) => c.systems.some((s) => s.launcher === 'rfc');

/** Haftalık sınırlar eskiden tarayıcı verisindeydi; proje klasöründeki ayarlara geçer. */
async function moveLimits() {
  const old = Object.keys(localStorage).filter((k) => k.startsWith('sinir:'));
  for (const k of old) {
    const id = k.slice(6);
    try {
      if (!state.settings?.limits?.[id]) await invoke('sinir_kaydet', { id, yuzde: Number(localStorage.getItem(k)) });
      localStorage.removeItem(k);
    } catch {}
  }
  if (old.length) await loadSettings();
}

async function loadSettings() {
  try {
    state.settings = await call('ayarlar');
    const k = state.settings.katalog; // sunucu paketindeki metinler Türkçedir
    k.categories = k.categories.map(TR);
    for (const r of k.rules) [r.title, r.description, r.category] = [r.title, r.description, r.category].map(TR); } catch { return; }
  render();
}

const rulesOf = (scope) => state.settings.customers[scope] ?? {};

/** Kural seçili kapsamda açık mı? Müşteri ayarı genel ayardan önce gelir. */
function ruleOn(id, scope) {
  const own = scope ? rulesOf(scope) : {};
  if (own.rulesOn?.includes(id)) return true;
  if (own.rulesOff?.includes(id)) return false;
  return !state.settings.rulesOff.includes(id);
}

const closedRules = (scope) => state.settings.katalog.rules.filter((r) => !ruleOn(r.id, scope));

const settingsNav = () => T`
    <button class="nav-item ${SETTINGS_TABS.some(([v]) => v === state.view) ? 'active' : ''}" data-view="${SETTINGS}">
      <span class="nav-icon">${ICON.gear}</span><span class="nav-text nav-title">Ayarlar</span>
    </button>`;

/** Ayarlar'ın ortak çerçevesi: başlık, sekmeler, açık sekmenin içeriği. */
const settingsPage = (sub, body) => T`
    <div class="page">
      <h1 class="page-title">Ayarlar</h1>
      <div class="tabs">${SETTINGS_TABS.map(([v, ad]) => `<button class="tab ${state.view === v ? 'active' : ''}" data-view="${v}" ${state.view === v ? 'aria-current="page"' : ''}>${ad}</button>`).join('')}</div>
      <p class="page-sub">${sub}</p>
      ${body}
    </div>`;

// ---------- Kural durumu ----------

async function loadStatus() {
  state.durum = await invoke('kural_durumu').catch(() => state.durum);
  render();
}

const PARTS = [['kurallar', T('Kurallar')], ['ajanlar', T('Ajanlar')], ['beceriler', T('Skill\'ler')], ['bilgi', T('Müşteri bilgisi')], ['baglanti', T('Bağlantı ve ayarlar')]];
const PART_STATE = { tamam: ['ok', 'check', T('Tamam')], eksik: ['bad', 'err', T('Eksik')], uyari: ['warn', 'info', T('Boş alan')], yok: ['', '', T('Yok')] };

/** Arka ucun denetledikleri ve müşteri kartındaki bağlantı eksikleri tek satırda. */
function statusRows() {
  return (state.durum || []).flatMap((r) => {
    const c = state.customers.find((x) => x.id === r.id);
    if (!c) return [];
    const why = [...c.systems.filter(pwMissing).map((s) => T`${s.name}: şifre girilmemiş.`), ...c.problems.filter((p) => p.duzelt !== 'kurallar').map((p) => TR(p.mesaj))];
    const baglanti = why.length ? { durum: 'eksik', neden: why.join(' ') } : { durum: c.systems.length || c.cloud ? 'tamam' : 'yok', neden: '' };
    const row = { ...r, baglanti, c };
    return [{ ...row, eksik: PARTS.some(([k]) => row[k].durum === 'eksik'), onar: PARTS.some(([k]) => row[k].onarilir) }];
  });
}

function renderStatus() {
  const sub = T('Kuralların, ajanların ve müşteri bilgisinin Claude\'a gerçekten ulaşıp ulaşmadığı.');
  if (!state.durum) return settingsPage(sub, T('<div class="empty">Okunuyor…</div>'));
  const rows = statusRows().sort((a, b) => b.eksik - a.eksik || byName(a.id, b.id));
  if (!rows.length) return settingsPage(sub, T('<div class="empty">Henüz müşteri yok.</div>'));
  const fix = rows.filter((r) => r.onar).length;
  const good = rows.filter((r) => !r.eksik).length;
  const cell = (p) => { const [cls, icon, ad] = PART_STATE[p.durum]; return `<td><span class="badge ${cls}" title="${esc(TR(p.neden))}">${icon ? ICON[icon] : ''}${ad}</span></td>`; };
  return settingsPage(sub, T`
      <div class="usage-bar"><span>${good === rows.length ? T`${rows.length} müşterinin hepsinde eksik yok.` : T`${rows.length} müşteriden ${rows.length - good} tanesinde eksik var.`}</span><span class="grow"></span>
        <button class="btn" data-status="oku">Yeniden denetle</button>${fix ? T`<button class="btn accent" data-status="onar">Hepsini düzelt (${fix})</button>` : ''}</div>
      <table class="usage status"><thead><tr><th>Müşteri</th>${PARTS.map(([, ad]) => `<th>${ad}</th>`).join('')}</tr></thead>
        <tbody>${rows.map((r) => {
          const why = PARTS.filter(([k]) => r[k].neden).map(([k, ad]) => `<li><b>${ad}:</b> ${esc(TR(r[k].neden))}</li>`).join('');
          return `<tr><td><button class="link" data-view="${esc(r.id)}">${esc(r.id)}</button></td>${PARTS.map(([k]) => cell(r[k])).join('')}</tr>${why ? `<tr class="why"><td colspan="${PARTS.length + 1}"><ul>${why}</ul></td></tr>` : ''}`;
        }).join('')}</tbody></table>
      <p class="usage-note"><b>Yok</b>, o bağlantı türünde bulunmadığını gösterir (Public Cloud, ADT'siz sistem, yalnızca VS Code eklentisi). Boş müşteri bilgileri, sistem bilgileri SAP'den okununca dolar.</p>`);
}

async function repairAll(button) {
  const list = statusRows().filter((r) => r.onar);
  if (!await confirmDialog({
    title: T`${list.length} müşteri düzeltilsin mi?`,
    text: T`Kurallar, ajanlar ve müşteri bilgileri yeniden kurulur: <b>${list.map((r) => esc(r.id)).join(', ')}</b>. Kendi yazdıklarınız silinmez; değişen dosyalar önce yedeklenir. SAP'ye bağlanılmaz.`,
    ok: T('Hepsini düzelt'),
  })) return;
  button.disabled = true;
  const warn = [];
  for (const [i, r] of list.entries()) {
    button.textContent = `${i + 1} / ${list.length}`;
    try { warn.push(...(await invoke('musteri_kur', { id: r.id })).uyarilar.map((u) => [r.id, TR(u)])); } catch (e) { warn.push([r.id, TR(String(e))]); }
  }
  state.rules = {};
  await loadCustomers();
  await loadStatus();
  if (!warn.length) return toast(T`${list.length} müşteri düzeltildi. Yeni açılan Claude oturumlarında geçerli olur.`);
  resultDialog(T('Düzeltme uyarılarla bitti'), warn.map(([id, u]) => `<b>${esc(id)}</b>: ${esc(u)}`));
}

/** `lines`: HTML satırları. */
function resultDialog(title, lines, foot = '') {
  openDialog(T`
    <div class="dialog-body scroll"><h2>${esc(title)}</h2>
      ${lines.map((l) => `<div class="note warn" style="margin-bottom:8px">${ICON.err}<div class="grow">${l}</div></div>`).join('')}${foot}</div>
    <div class="dialog-foot"><button class="btn accent" data-yes>Kapat</button></div>`,
  (d, close) => {
    d.classList.add('wide');
    d.querySelector('[data-yes]').onclick = close;
    d.querySelector('[data-yes]').focus();
  });
}

// ---------- Ayarların yedeği ----------

const bundleCard = () => T`
      <div class="card"><div class="row"><div class="row-main"><div class="row-label">Ayarların yedeği</div><div class="row-desc">Müşteri bağlantıları, kurallar, ayarlar ve geçmiş tek dosyada; yeni bilgisayarda geri yüklenir. Şifreler, uygulama kodları ve belgeler girmez.</div></div>
        <div class="actions"><button class="btn" data-bundle="al">Yedek al</button><button class="btn" data-bundle="yukle">Geri yükle…</button></div></div></div>`;

async function makeBundle(button) {
  if (!await confirmDialog({
    title: T('Ayarların yedeği alınsın mı?'),
    text: T('İndirilenler klasörüne bir dosya yazılır. İçinde sistem adresleri, SAP kullanıcı adları ve kurallarınız bulunur; şifre alanları boş bırakılır. Kural dosyalarına elle şifre yazdıysanız o da girer. Dosyayı güvenli bir yerde saklayın.'),
    ok: T('Yedek al'),
  })) return;
  button.disabled = true;
  try {
    const r = await call('ayar_yedekle');
    toast(T`${r.musteri} müşteri yedeklendi: ${r.dosya}`);
    if (r.uyarilar.length) resultDialog(T('Yedeğe girmeyen dosyalar var'), r.uyarilar.map((u) => esc(TR(u))));
  } catch {}
  button.disabled = false;
}

function restoreBundle() {
  const inp = document.createElement('input');
  inp.type = 'file';
  inp.accept = '.json';
  inp.onchange = async () => {
    if (!inp.files[0]) return;
    const metin = await inp.files[0].text();
    let o;
    try { o = await call('ayar_yedek_ozeti', { metin }); } catch { return; }
    formDialog(T`
      <h2>Yedek geri yüklensin mi?</h2>
      <p>${esc(backupTime(o.zaman))} tarihli yedek. ${o.yeni.length ? T`Eklenecek müşteriler: <b>${o.yeni.map(esc).join(', ')}</b>.` : T('Eklenecek yeni müşteri yok.')}</p>
      ${o.var.length ? T`<p>Burada zaten olduğu için dokunulmayacaklar: ${o.var.map(esc).join(', ')}.</p>` : ''}
      <p>Bağlantılar <b>salt okunur</b> gelir ve şifreleri yeniden girmeniz gerekir. ${o.degisiklik ? T`${o.degisiklik} değişiklik kaydı buradaki geçmişle birleşir.` : ''}</p>
      <label class="choice"><input type="checkbox" id="rb-set" ${o.ayarVar ? '' : 'checked'}><span><b>Kokpit ayarlarını da geri yükle</b><small>Geliştirici adı, request kalıbı ve kural seçimleri. ${o.ayarVar ? T('Buradaki ayarların yerine geçer; eskisi yedeklenir.') : ''}</small></span></label>
      <div class="note warn">${ICON.err}<div>Yedekteki kurallar ve bağlantı ayarları Claude'un ne yapacağını belirler. Yalnızca kendi aldığınız yedeği yükleyin.</div></div>`,
    async (el) => {
      const r = await invoke('ayar_yedek_yukle', { metin, ayarlar: el('rb-set').checked });
      return async () => {
        await Promise.all([loadCustomers(), loadSettings(), loadUsage()]);
        checkAll();
        toast(r.eklenen.length ? T`${r.eklenen.length} müşteri eklendi. Şifreleri müşteri sayfalarından girin.` : T('Yedek geri yüklendi.'));
        if (r.uyarilar.length) resultDialog(T('Yedek uyarılarla yüklendi'), r.uyarilar.map((u) => esc(TR(u))));
      };
    }, 'input', T('Geri yükle'));
  };
  inp.click();
}

// ---------- Gerekli programlar ----------

async function loadTools() {
  state.tools = await invoke('gereksinimler').catch(() => state.tools ?? null);
  render();
}

const toolBusy = () => Object.keys(state.toolStep).length > 0;
const missingTools = () => (state.tools ?? []).filter((x) => x.durum === 'yok');

/** Seçilenleri sırayla kurar; biri kurulamazsa diğerleri devam eder. */
async function installTools(kodlar) {
  if (toolBusy() || !kodlar.length) return;
  for (const k of kodlar) { state.toolStep[k] = T('Sırada'); delete state.toolErr[k]; }
  render();
  for (const k of kodlar) {
    state.toolStep[k] = T('Kuruluyor…');
    render();
    try { await invoke('gereksinim_kur', { kod: k }); } catch (e) { state.toolErr[k] = String(e); }
    delete state.toolStep[k];
    await loadTools();
  }
  const bad = kodlar.filter((k) => state.toolErr[k]).length;
  toast(bad ? T`${bad} bileşen kurulamadı. Nedeni Ayarlar > Genel sayfasındadır.` : T('Kurulum tamamlandı. Açık VS Code pencerelerini kapatıp yeniden açın.'), bad ? 'err' : 'ok');
}

async function toolAction(act, kod) {
  if (act === 'sayfa') return call('gereksinim_sayfasi', { kod }).catch(() => {});
  if (act === 'hepsi') return installTools(missingTools().map((x) => x.kod));
  if (act === 'yukselt' && !await confirmDialog({
    title: T('Node.js yükseltilsin mi?'),
    text: T('Bu bilgisayardaki Node.js, güncel uzun süreli sürüme yükseltilir. Eski sürüme bağlı başka projeleriniz varsa etkilenebilir.'), ok: T('Yükselt'),
  })) return;
  return installTools([kod]);
}

const TOOL_USE = {
  vscode: T('Müşteri klasörleri bununla açılır.'),
  node: T('sap-adt bağlantısı ve belge arşivi için; 22.19 veya üstü gerekir.'),
  claude: T('Müşteri sayfasındaki Claude butonu bunu açar. İlk açılışta hesabınızla giriş yaparsınız.'),
  'claude-eklenti': T('Claude\'u VS Code içinde kullanmak için.'),
  'adt-eklenti': T('Public Cloud müşterilerinin bağlantısı için.'),
};

function toolsCard() {
  const l = state.tools;
  const busy = toolBusy();
  const n = missingTools().length;
  const row = (x) => {
    const step = state.toolStep[x.kod];
    const err = state.toolErr[x.kod];
    const pill = step ? `<span class="pill"><span class="dot wait"></span>${step}</span>`
      : x.durum === 'var' ? `<span class="pill ok">${x.surum ? T`Kurulu · ${esc(x.surum)}` : T('Kurulu')}</span>`
        : x.durum === 'eski' ? `<span class="pill bad">${T`Eski · ${esc(x.surum)}`}</span>` : `<span class="pill bad">${T('Kurulu değil')}</span>`;
    const btn = step || x.durum === 'var' ? ''
      : `<button class="btn" data-tool="${x.durum === 'eski' ? 'yukselt' : 'kur'}" data-kod="${x.kod}" ${busy ? 'disabled' : ''}>${x.durum === 'eski' ? T('Yükselt') : T('Kur')}</button>`;
    return `<div class="row"><div class="row-main"><div class="row-label">${esc(x.ad)}</div><div class="row-desc">${TOOL_USE[x.kod]}</div>
          ${err && !step ? T`<div class="row-desc warn-text">${esc(err)} <button class="link" data-tool="sayfa" data-kod="${x.kod}">İndirme sayfasını aç</button></div>` : ''}</div>
          <div class="actions">${pill}${btn}</div></div>`;
  };
  return T`
      <div class="card"><div class="rows">
        <div class="row"><div class="row-main"><div class="row-label">Gerekli bileşenler</div><div class="row-desc">Kokpit'in kullandığı programlar ve VS Code eklentileri. Kurulum internetten yapılır; Windows izin isteyebilir.</div></div>
          <div class="actions">${n > 1 || busy ? T`<button class="btn accent" data-tool="hepsi" ${busy ? 'disabled' : ''}>Eksikleri kur</button>` : ''}</div></div>
        ${l ? l.map(row).join('') : T('<div class="row"><div class="row-main"><div class="row-desc">Kontrol ediliyor</div></div></div>')}
      </div></div>`;
}

// ---------- Proje klasörü ----------

async function loadFolder() {
  state.folder = await invoke('klasor_durumu').catch(() => null);
  render();
}

/** Klasör Kokpit dışında taşınmışsa bağlantılar eski yeri gösterir; düzeltilene kadar Claude SAP'ye bağlanamaz. */
const folderNote = () => (!state.folder?.bozuk.length ? '' : T`
    <div class="note warn folder-note">${ICON.err}<div>Proje klasörü taşınmış. Bağlantılar hâlâ ${state.folder.bozuk.map((b) => `<b>${esc(b)}</b>`).join(', ')} klasörünü gösteriyor; düzeltilene kadar Claude SAP'ye bağlanamaz.</div>
      <button class="btn" data-folder="onar">Yolları düzelt</button></div>`);

function folderCard() {
  const f = state.folder;
  return T`
      ${folderNote()}
      <div class="card"><div class="rows">
        <div class="row"><div class="row-main"><div class="row-label">Proje klasörü</div><div class="row-desc">Müşteriler, kurallar, ayarlar ve yedekler burada durur: <code>${esc(state.root)}</code></div></div>
          <div class="actions"><button class="btn" data-folder="ac">Aç</button><button class="btn" data-folder="degistir">Değiştir…</button></div></div>
        ${f?.eski ? T`<div class="row"><div class="row-main"><div class="row-label">Eski klasör duruyor</div><div class="row-desc"><code>${esc(f.eski)}</code> Müşterileriniz burada düzgün açılıyorsa silebilirsiniz.</div></div>
          <div class="actions"><button class="btn" data-folder="birak">Kalsın</button><button class="btn" data-folder="sil">Sil…</button></div></div>` : ''}
        ${f?.eskiProgram ? T`<div class="row"><div class="row-main"><div class="row-label">Eski program dosyaları duruyor</div><div class="row-desc">Program artık Program Files altında; <code>_kokpit</code> içindeki <code>bin</code> ve <code>tools</code> klasörlerine gerek kalmadı. Ayarlar ve yedekler silinmez.</div></div>
          <div class="actions"><button class="btn" data-folder="program">Sil…</button></div></div>` : ''}
        ${f?.uyarilar.length ? T`<div class="row"><span class="row-icon">${ICON.info}</span><div class="row-main"><div class="row-label">Taşımada elle bakılması gerekenler</div><div class="row-desc">${f.uyarilar.map(esc).join('<br>')}</div></div></div>` : ''}
      </div></div>`;
}

const folderNames = (l) => l.slice(0, 6).map(esc).join(', ') + (l.length > 6 ? T` ve ${l.length - 6} klasör daha` : '');

/** Dolu klasör kök yapılınca ne olacağı. */
const folderUse = (l) => T`Buradaki klasörler müşteri olarak görünür: <b>${folderNames(l)}</b>. İçlerine dokunulmaz; yanlarına yalnızca Kokpit'in kendi dosyaları eklenir (<code>_kokpit</code>, <code>AGENTS.md</code> ve yoksa <code>CLAUDE.md</code>).`;

async function changeFolder() {
  let r;
  try {
    const yol = await call('klasor_sec', { baslangic: state.root });
    if (!yol) return;
    r = await call('klasor_tara', { yol });
  } catch { return; }
  if (r.ayni) return toast(T('Bu klasör zaten kullanılıyor.'));
  const connect = r.kokler.map((k) => ({
    islem: 'baglan', yol: k.yol, ok: T('Bağlan'), ad: k.yol === r.yol ? T('Buradaki klasöre bağlan') : T('İçindeki Kokpit klasörüne bağlan'),
    metin: T`Burada bir Kokpit klasörü bulundu${k.musteriler.length ? `: ${folderNames(k.musteriler)}` : T(' (müşterisi yok)')}. Eski klasörü buraya siz taşıdıysanız bunu seçin; içindeki yollar yeni yere göre düzeltilir.`,
    uyari: k.kopya ? T('Bu, önceki taşımadan kalan eski kopya; sonraki değişiklikler içinde olmayabilir.') : k.eksik.length ? T`Şu anki klasörde olup burada olmayan: ${folderNames(k.eksik)}.` : '',
  }));
  const move = r.engel || r.tasinamaz ? [] : [{
    islem: 'tasi', yol: r.yol, ok: T('Taşı'), ad: T('Şu anki müşterileri buraya taşı'),
    metin: T`Müşteriler, ayarlar ve yedekler bu klasöre geçer${r.klasorler.length ? T`; burada duran klasörler (${folderNames(r.klasorler)}) de müşteri olarak görünür` : ''}. Önce müşterilerin VS Code pencerelerini ve Claude oturumlarını kapatın. Eski klasör siz silene kadar durur.`,
  }];
  const use = r.engel ? [] : [{
    islem: 'kur', yol: r.yol, ok: T('Kur'), ad: r.klasorler.length ? T('Bu klasörü proje klasörü yap') : T('Burada sıfırdan başla'),
    metin: T`${r.klasorler.length ? folderUse(r.klasorler) : T('Müşterisiz, temiz bir kurulum yapılır.')} Şu anki klasördeki müşteriler orada kalır; isterseniz yine onu seçip dönebilirsiniz.`,
    uyari: r.tasinamaz ? T`Şu anki müşteriler buraya taşınamaz. ${esc(r.tasinamaz)}` : '',
  }];
  // Müşterileri olan bir klasör seçildiyse kasıt büyük olasılıkla onu kullanmaktır.
  const choices = r.klasorler.length ? [...connect.filter((c) => c.yol === r.yol), ...use, ...move, ...connect.filter((c) => c.yol !== r.yol)] : [...connect, ...move, ...use];
  if (!choices.length) return confirmDialog({ title: T('Bu klasör kullanılamaz'), text: esc(r.engel), ok: T('Tamam'), single: true });
  openDialog(T`
    <form>
      <div class="dialog-body scroll"><h2>Proje klasörü değişsin mi?</h2>
        ${choices.map((c, i) => `<label class="choice"><input type="radio" name="folder" value="${i}" ${i ? '' : 'checked'}><span><b>${c.ad}</b><code>${esc(c.yol)}</code><small>${c.metin}</small>${c.uyari ? `<small class="warn-text">${c.uyari}</small>` : ''}</span></label>`).join('')}
        ${r.uyari ? `<div class="note warn">${ICON.err}<div>${esc(r.uyari)}</div></div>` : ''}
        <p class="choice-foot">Kokpit kapanıp yeni klasörle yeniden açılır. Şifreler Windows kasasında kalır.</p>
      </div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">${choices[0].ok}</button></div>
    </form>`,
  (d, close) => {
    const picked = () => choices[d.querySelector('[name=folder]:checked').value];
    d.querySelector('form').onchange = () => { d.querySelector('[type=submit]').textContent = picked().ok; };
    d.querySelector('[data-no]').onclick = close;
    d.querySelector('[name=folder]').focus();
    d.querySelector('form').onsubmit = async (e) => {
      e.preventDefault();
      const { islem, yol } = picked();
      // Kapatılamayan pencere: iş sürerken başka işlem başlatılmasın.
      $('#modal-root').innerHTML = T`<div class="overlay"><div class="dialog" role="dialog" aria-modal="true" tabindex="-1"><div class="dialog-body"><h2>${{ tasi: T('Klasör taşınıyor'), baglan: T('Klasöre bağlanılıyor'), kur: T('Kuruluyor') }[islem]}</h2><p id="folder-step" role="status">Hazırlanıyor…</p><p>Bitince Kokpit yeniden açılır. O zamana kadar pencereyi kapatmayın.</p></div></div></div>`;
      $('#modal-root .dialog').focus();
      try { await invoke('klasor_degistir', { islem, yol }); } catch (x) {
        $('#modal-root').innerHTML = '';
        confirmDialog({ title: T('Klasör değiştirilemedi'), text: esc(x), ok: T('Tamam'), single: true });
      }
    };
  });
}

/** Var olan bir klasörü müşteri olarak ekler. Proje klasörünün dışındaki klasör kopyalanır. */
async function addFolder() {
  let p;
  try {
    const yol = await call('klasor_sec', { baslangic: state.root, musteri: true });
    if (!yol) return;
    p = await call('klasor_incele', { yol });
  } catch { return; }
  if (p.durum === 'ekli') {
    toast(T`${p.ad} zaten ekli.`);
    await loadCustomers();
    return go(p.ad);
  }
  addFolderDialog(p, p.ad);
}

function addFolderDialog(p, ad, error = '') {
  const copy = p.durum === 'kopya';
  openDialog(T`
    <form>
      <div class="dialog-body"><h2>Klasör müşteri olarak eklensin mi?</h2>
        <p><code>${esc(p.yol)}</code></p>
        ${copy ? T`<label class="field"><span>Müşteri adı</span><div class="input"><input id="fo-name" value="${esc(ad)}" autocomplete="off" spellcheck="false"></div></label>
          <p>Klasör proje klasörüne kopyalanır (${p.dosya.toLocaleString(LOC)} dosya, ${esc(p.boyut)}). Seçtiğiniz klasör olduğu gibi kalır; eklendikten sonra Kokpit'teki kopyada çalışın.</p>` : T('<p>Klasör zaten proje klasörünün içinde; yerinden oynamaz.</p>')}
        <p>${p.baglanti ? T('SAP bağlantısı tanımlı. Eksik kurallar ve ajanlar tamamlanır; kendi yazdıklarınız silinmez.') : T('SAP bağlantısı tanımlı değil. Ekledikten sonra müşteri sayfasından sistem eklersiniz.')}</p>
        <div class="error">${esc(error)}</div></div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">Ekle</button></div>
    </form>`,
  (d, close) => {
    d.querySelector('[data-no]').onclick = close;
    d.querySelector(copy ? '#fo-name' : '[type=submit]').focus();
    d.querySelector('form').onsubmit = async (e) => {
      e.preventDefault();
      const name = copy ? d.querySelector('#fo-name').value.trim() : p.ad;
      // Kapatılamayan pencere: kopyalama sürerken başka işlem başlatılmasın.
      $('#modal-root').innerHTML = T`<div class="overlay"><div class="dialog" role="dialog" aria-modal="true" tabindex="-1"><div class="dialog-body"><h2>Klasör ekleniyor</h2><p id="folder-step" role="status">Hazırlanıyor…</p></div></div></div>`;
      $('#modal-root .dialog').focus();
      let r;
      try { r = await invoke('klasor_ekle', { yol: p.yol, ad: name }); } catch (x) { return addFolderDialog(p, name, String(x)); }
      $('#modal-root').innerHTML = '';
      const warn = [...r.uyarilar, ...(r.rapor?.uyarilar ?? [])];
      await afterChange({ id: r.id }, T`${r.id} eklendi.`);
      if (warn.length) setupReport(r.id, { adimlar: [], degisen: [], ...r.rapor, uyarilar: warn });
    };
  });
}

async function folderAction(act) {
  if (act === 'ac') return call('mcp_klasoru_ac').catch(() => {});
  if (act === 'degistir') return changeFolder();
  try {
    if (act === 'onar') {
      const [n, uyarilar] = (await call('klasor_onar')).map((x) => (Array.isArray(x) ? x.map(TR) : x));
      toast(uyarilar.length ? uyarilar.join(' ') : T`${n} dosyadaki yol düzeltildi. Açık Claude oturumlarını yeniden başlatın.`, uyarilar.length ? 'err' : undefined);
      await loadCustomers();
    } else if (act === 'program') {
      if (!await confirmDialog({ title: T('Eski program dosyaları silinsin mi?'), text: T('<code>_kokpit</code> içindeki <code>bin</code> ve <code>tools</code> klasörleri Geri Dönüşüm Kutusu\'na taşınır. Önce açık Claude oturumlarını kapatın.'), ok: T('Sil'), danger: true })) return;
      await call('eski_program_sil');
      toast(T('Eski program dosyaları Geri Dönüşüm Kutusu\'nda.'));
    } else {
      const sil = act === 'sil';
      if (sil && !await confirmDialog({ title: T('Eski klasör silinsin mi?'), text: T`<b>${esc(state.folder.eski)}</b> Geri Dönüşüm Kutusu'na taşınır. Taşımadan sonra o klasörde yaptığınız değişiklik varsa yenisinde yoktur.`, ok: T('Sil'), danger: true })) return;
      await call('eski_klasor', { sil });
      toast(sil ? T('Eski klasör Geri Dönüşüm Kutusu\'nda.') : T('Eski klasör yerinde bırakıldı.'));
    }
  } catch {}
  loadFolder();
}

window.__TAURI__.event.listen('tasima', (e) => { const el = $('#folder-step'); if (el) el.textContent = TR(e.payload); });

const LANGS = [['tr', 'TR', 'Türkçe'], ['en', 'EN', 'English']];
const THEMES = [['', T('Windows ile aynı')], ['light', LANG === 'en' ? 'Light' : 'Açık'], ['dark', T('Koyu')]];

const settingsError = () => (state.settings.hata ? `<div class="note warn" style="margin-bottom:16px">${ICON.err}<div>${esc(state.settings.hata)}</div></div>` : '');

function renderSettings() {
  const s = state.settings;
  if (!s) return settingsPage('', T('<div class="empty">Okunuyor…</div>'));
  return settingsPage(T('Bu bilgisayardaki tüm müşteriler için geçerlidir.'), T`
      ${settingsError()}
      <div class="card"><div class="row"><div class="row-main"><div class="row-label">Tema</div><div class="row-desc">Kokpit penceresinin görünümü.</div></div>
        <div class="actions">${THEMES.map(([v, ad]) => `<button class="btn ${s.tema === v ? 'accent' : ''}" data-theme="${v}" aria-pressed="${s.tema === v}" ${s.hata ? 'disabled' : ''}>${ad}</button>`).join('')}</div></div>
        <div class="row"><div class="row-main"><div class="row-label">Dil</div><div class="row-desc">Kokpit'in ve canlı sistem onay penceresinin dili.</div></div>
        <div class="actions">${LANGS.map(([v, ad, title]) => `<button class="btn ${LANG === v ? 'accent' : ''}" data-lang="${v}" lang="${v}" title="${title}" aria-pressed="${LANG === v}" ${s.hata ? 'disabled' : ''}>${ad}</button>`).join('')}</div></div></div>
      <div class="card"><div class="row"><div class="row-main"><div class="row-label">Kapatınca sistem tepsisine küçült</div><div class="row-desc">Açıkken pencereyi kapatmak Kokpit'i kapatmaz; saatin yanındaki simgede çalışmaya devam eder. Tamamen çıkmak için simgeye sağ tıklayıp Çıkış'ı seçin.</div></div>
        <label class="switch"><input type="checkbox" data-tray aria-label="Kapatınca sistem tepsisine küçült" ${s.tepsi ? 'checked' : ''} ${s.hata ? 'disabled' : ''}></label></div></div>
      <div class="card"><div class="row"><div class="row-main"><div class="row-label">Ekran rengi müşteriye göre değişsin</div><div class="row-desc">Kapalıyken Kokpit her müşteride aynı mavi görünür; listelerdeki müşteri renkleri kalır.</div></div>
        <label class="switch"><input type="checkbox" data-cust-theme aria-label="Ekran rengi müşteriye göre değişsin" ${s.musteriTema ? 'checked' : ''} ${s.hata ? 'disabled' : ''}></label></div>
        <div class="row"><div class="row-main"><div class="row-label">VS Code pencerelerini müşteri rengine boya</div><div class="row-desc">Kapalıyken başlık ve durum çubuğu boyanmaz; Kokpit'teki müşteri renkleri kalır.</div></div>
        <label class="switch"><input type="checkbox" data-vsc-color aria-label="VS Code pencerelerini müşteri rengine boya" ${s.vscRenk ? 'checked' : ''} ${s.hata ? 'disabled' : ''}></label></div></div>
      <div class="card"><form id="dev-form" class="dev-form">
        <label class="field"><span>SAP geliştirici adı</span><div class="input"><input id="dev-name" value="${esc(s.gelistirici)}" maxlength="12" placeholder="Örn. AYILMAZ" autocomplete="off" spellcheck="false"></div></label>
        <button type="submit" class="btn accent">Kaydet</button>
      </form>
      <div class="rows"><div class="row"><span class="row-icon">${ICON.info}</span><div class="row-main">
        <div class="row-label">Nerede kullanılır?</div>
        <div class="row-desc">Request açıklamasında, <button class="link" data-view="${RULES}">Kurallar</button> sekmesindeki kalıba göre bu ad aranır; revizyon notlarına bu ad yazılır. Ad boşken Claude request'e yazamaz; okuma ve $TMP çalışır.</div>
      </div></div></div></div>
      ${updateCard()}
      ${toolsCard()}
      ${folderCard()}
      ${bundleCard()}`);
}

async function togglePainting(acik) {
  try {
    const skipped = await call('vsc_renk_kaydet', { acik });
    if (skipped.length) toast(T`Bu müşterilerin workspace dosyası değiştirilemedi: ${skipped.join(', ')}`, 'err');
    else toast(acik ? T('VS Code pencereleri müşteri renginde.') : T('VS Code renkleri kaldırıldı.'));
    await loadCustomers();
  } catch {}
  await loadSettings();
}

const TR_FIELDS = [
  ['<XX>', T('Modül: iki büyük harf (SD, MM, PP)')],
  ['<GELİŞTİRİCİ>', T('Genel sekmesindeki SAP geliştirici adı. Zorunlu')],
  ['<GG.AA.YYYY>', T('Tarih, noktalı')],
  ['<YYYYMMDD>', T('Tarih, bitişik')],
  ['<NO>', T('İş veya talep numarası: harf ve rakam')],
  ['<AÇIKLAMA>', T('Yapılan işin kısa açıklaması. Zorunlu')],
];

/** Kalıbın bugünün tarihiyle doldurulmuş örneği. */
function trExample(pattern) {
  const [y, m, d] = [new Date().getFullYear(), new Date().getMonth() + 1, new Date().getDate()].map((n) => String(n).padStart(2, '0'));
  const v = { '<XX>': 'SD', '<GELİŞTİRİCİ>': state.settings.gelistirici || T('ADINIZ'), '<GG.AA.YYYY>': `${d}.${m}.${y}`, '<YYYYMMDD>': y + m + d, '<NO>': '1234', '<AÇIKLAMA>': T('Sipariş raporu') };
  const plain = (t) => fold(t).normalize('NFD').replace(/\p{M}/gu, ''); // <Aciklama> da geçerli
  return (pattern.trim() || state.settings.varsayilanKalip).replace(/<[^<>]*>/g, (x) => v[TR_FIELDS.find(([f]) => plain(f) === plain(x))?.[0]] ?? x);
}

function patternCard() {
  const s = state.settings;
  const value = state.trDraft ?? s.requestKalibi;
  const dis = s.hata ? 'disabled' : '';
  return T`<div class="card"><form id="tr-form" class="tr-form">
      <div class="dev-form">
        <label class="field grow"><span>Request açıklaması kalıbı</span><div class="input"><input id="tr-pattern" class="mono" value="${esc(value)}" maxlength="120" placeholder="${esc(s.varsayilanKalip)}" autocomplete="off" spellcheck="false" ${dis}></div></label>
        <button type="submit" class="btn accent" ${dis}>Kaydet</button>
        <button type="button" class="btn" data-tr-default ${s.hata || (value === s.varsayilanKalip && s.requestKalibi === value) ? 'disabled' : ''}>Varsayılan</button>
      </div>
      <div class="tr-fields">${TR_FIELDS.map(([f, ad]) => `<button type="button" class="btn mono" data-tr-field="${esc(f)}" title="${esc(ad)}" ${dis}>${esc(f)}</button>`).join('')}</div>
      <p class="row-desc">Örnek: <code id="tr-example">${esc(trExample(value))}</code></p>
      <p class="row-desc">Tüm müşteriler için geçerlidir. Claude yeni request'i bu kalıpla açar; adınızın kalıptaki yerinde geçmediği request'e yazmaz. Alan eklemek için yukarıdaki butonları kullanın, araya istediğiniz ayracı yazın.${ruleOn('TR_OWNER', '') ? '' : T(' <span class="warn-text">"Request sizin adınıza olmalı" kuralı kapalı olduğu için kalıp şu an denetlenmiyor.</span>')}</p>
    </form></div>`;
}

async function savePattern(kalip) {
  try {
    const k = await call('request_kalibi_kaydet', { kalip });
    state.trDraft = null;
    $('#tr-pattern')?.blur();
    toast(T`Request kalıbı kaydedildi: ${k}`);
    await loadSettings();
  } catch {}
}

function renderRules() {
  const s = state.settings;
  if (!s) return settingsPage('', T('<div class="empty">Okunuyor…</div>'));
  // Silinmiş müşteri seçili kalmasın.
  if (state.ruleScope && !state.customers.some((c) => c.id === state.ruleScope)) state.ruleScope = '';
  const scope = state.ruleScope;
  const c = state.customers.find((x) => x.id === scope);
  const onprem = state.customers.filter((x) => x.kind !== 'cloud');
  const vsp = onprem.filter((x) => !isAdt(x));
  const off = closedRules(scope).length;
  const changed = scope ? Object.keys(rulesOf(scope)).length > 0 : s.rulesOff.length > 0 || Object.keys(s.customers).length > 0;
  const special = Object.keys(s.customers);
  const q = fold(state.ruleQuery);
  const hits = s.katalog.rules.filter((r) => !q || fold(`${r.id} ${r.title} ${r.description} ${r.category}`).includes(q));

  const row = (r) => {
    const on = ruleOn(r.id, scope);
    const differs = scope && on !== ruleOn(r.id, '');
    return `
      <label class="row rule ${on ? '' : 'off'}"><div class="row-main">
        <div class="row-label">${esc(r.title)}
          ${r.critical ? T('<span class="badge bad">Kritik</span>') : ''}
          <span class="badge">${{ warn: T('Uyarır'), record: T('Kaydeder') }[r.effect] ?? T('Engeller')}</span>
          ${differs ? T('<span class="badge warn">Bu müşteriye özel</span>') : ''}</div>
        <div class="row-desc">${esc(r.description)}</div></div>
        <span class="switch">${on ? T('Açık') : T('Kapalı')}<input type="checkbox" data-rule="${esc(r.id)}" ${on ? 'checked' : ''} ${s.hata ? 'disabled' : ''}></span>
      </label>`;
  };
  const groups = s.katalog.categories.map((k) => [k, hits.filter((r) => r.category === k)]).filter(([, l]) => l.length)
    .map(([k, l]) => {
      const shut = l.filter((r) => !ruleOn(r.id, scope)).length;
      const open = Boolean(q) || (state.ruleOpen.get(k) ?? shut > 0);
      return T`<div class="card"><div class="rows">
        <button class="row more group" data-group="${esc(k)}" aria-expanded="${open}" ${q ? 'disabled' : ''}>
          <span class="row-main"><span class="row-label">${esc(k)}</span> <span class="row-desc">${l.length} kural${q ? '' : shut ? T`, <span class="warn-text">${shut} kapalı</span>` : T(', hepsi açık')}</span></span>
          <span class="chev">${ICON.chev}</span></button>
        ${open ? l.map(row).join('') : ''}</div></div>`;
    }).join('');

  let note = '';
  if (c && isRfc(c)) note = T`${esc(c.id)} ADT'siz (SOAP-RFC) bağlanıyor ve yalnızca okuyor. Kurallar Claude'a yazılı olarak verilir, sunucu denetlemez.`;
  else if (c && !isAdt(c)) note = T`${esc(c.id)} hâlâ vsp ile bağlanıyor. Bu kurallar, müşteri sap-adt sunucusuna geçene kadar uygulanmaz.`;
  else if (!c && vsp.length) note = T`Kurallar yalnızca sap-adt sunucusuyla bağlanan müşterilerde uygulanır. Şu müşterilerde etkisi yok: ${vsp.map((x) => esc(x.id)).join(', ')}.`;

  return settingsPage(T("Claude'un SAP'de neyi yapıp yapamayacağı. Değişiklik sonraki işlemde, araç açan kurallar yeni Claude oturumunda geçerli olur."), T`
      ${settingsError()}
      ${patternCard()}
      ${note ? `<div class="note warn" style="margin-bottom:16px">${ICON.info}<div>${note}</div></div>` : ''}
      <div class="rule-bar">
        <div class="input"><select id="rule-scope" aria-label="Geçerli olduğu müşteri"><option value="">Tüm müşteriler</option>${onprem.map((x) => `<option ${x.id === scope ? 'selected' : ''}>${esc(x.id)}</option>`).join('')}</select></div>
        <div class="input grow"><input id="rule-q" type="search" placeholder="Kural ara" value="${esc(state.ruleQuery)}" autocomplete="off" spellcheck="false"></div>
        <span class="rule-count">${s.katalog.rules.length} kural, ${off ? T`<b>${off} tanesi kapalı</b>` : T('hepsi açık')}</span>
        <button class="btn" data-rules-reset ${changed || s.hata ? '' : 'disabled'}>Varsayılana dön</button>
      </div>
      ${!scope && special.length ? T`<p class="usage-note">Farklı ayarı olan müşteriler: ${special.map(esc).join(', ')}.</p>` : ''}
      ${groups || T('<div class="empty">Aramayla eşleşen kural yok.</div>')}
      <p class="usage-note">Salt okunur bir sisteme, bütün kurallar kapatılsa da yazılmaz.</p>`);
}

async function toggleRule(cb) {
  const r = state.settings.katalog.rules.find((x) => x.id === cb.dataset.rule);
  const on = cb.checked;
  const scope = state.ruleScope;
  cb.checked = !on; // kaydedilince yeniden çizilir
  const where = scope || T('Tüm müşteriler');
  if (r.critical && !on && !(await confirmDialog({
    title: T('Kritik kural kapatılsın mı?'),
    text: T`<b>${esc(r.title)}</b> (${esc(where)}). Kapatılırsa sunucu şunu artık denetlemez: ${esc(r.description)}.`,
    ok: T('Kuralı kapat'), danger: true,
  }))) return;
  try {
    await call('kural_degistir', { musteri: scope || null, kural: r.id, acik: on });
    toast(`${where}: "${r.title}" ${on ? T('açıldı') : T('kapatıldı')}.`);
  } catch {}
  await loadSettings();
}

async function resetRules() {
  const scope = state.ruleScope;
  if (!(await confirmDialog({
    title: T('Varsayılana dönülsün mü?'),
    text: scope ? T`<b>${esc(scope)}</b> için yapılan kural değişiklikleri silinir; genel ayar geçerli olur.` : T('Bütün kurallar açılır. Müşterilere özel kural değişiklikleri de silinir.'),
    ok: T('Varsayılana dön'),
  }))) return;
  try { await call('kurallari_sifirla', { musteri: scope || null }); toast(T('Kurallar varsayılana döndü.')); } catch {}
  await loadSettings();
}

/** Müşterinin kurallarını ortak kurallarla eşitler; önce neyin gideceğini gösterir. */
async function resetOwnRules(c) {
  const o = await call('ozel_kurallar', { id: c.id }).catch(() => null);
  if (!o) return;
  const part = (title, list, code) => (list.length ? `<div class="problem"><b>${title}</b><ul>${list.map((x) => `<li>${code ? `<code class="mono">${esc(x)}</code>` : esc(TR(x))}</li>`).join('')}</ul></div>` : '');
  const diff = part(T('Yeniden açılacak kurallar'), o.kapali) + part(T('Genel ayara dönecek kurallar'), o.acik) + part(T('Yedeklenip kaldırılacak veya ortak hâline dönecek dosyalar'), o.dosyalar, true);
  if (!(await confirmDialog({
    title: T('Kurallar sıfırlansın mı?'),
    text: diff ? T`<b>${esc(c.id)}</b> için belirlenmiş kurallar ortak kurallarla eşitlenir. Süreç notları ve talimat metni kalır.` : T`<b>${esc(c.id)}</b> için özel bir kural yok; ortak kural dosyaları yeniden bağlanır.`,
    extra: diff, wide: !!diff, ok: T('Kuralları sıfırla'),
  }))) return;
  try {
    await call('musteri_kurallarini_sifirla', { id: c.id });
    toast(T`${c.id}: kurallar ortak kurallarla eşitlendi.`);
  } catch {}
  state.rules = {};
  await loadSettings();
  await loadCustomers();
}

function certDialog(c, s) {
  openDialog(T`
    <form id="ca-form">
      <div class="dialog-body">
        <h2>Sertifika</h2>
        <p>${esc(c.id)} · ${esc(s.name)} (${esc(hostOf(s.url))}). Sunucunun sertifikası yenilendiyse <b>Sunucudan al</b> yeterlidir; önce yenilendiğinden emin olun. Kurumunuz bir sertifika dosyası (PEM) verdiyse yolunu yazın.</p>
        <p><button type="button" class="btn" data-ca-fetch>Sunucudan al</button></p>
        <label class="field"><span>Dosyanın tam yolu</span><div class="input"><input id="ca-file" value="${esc(s.caFile)}" placeholder="C:\\Sertifika\\sap.pem" autocomplete="off" spellcheck="false"></div></label>
        <div class="error" id="ca-err"></div>
      </div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">Kaydet</button></div>
    </form>`,
  (d, close) => {
    d.querySelector('[data-no]').onclick = close;
    d.querySelector('[data-ca-fetch]').focus();
    d.querySelector('[data-ca-fetch]').onclick = async (e) => {
      const b = e.currentTarget;
      b.disabled = true;
      b.textContent = T('Alınıyor…');
      try {
        const m = TR(await invoke('sertifika_al', { id: c.id, sistem: s.name, onay: false }));
        close();
        toast(T`${c.id} · ${s.name}: ${m} Açık Claude oturumlarını yeniden başlatın.`);
        await loadCustomers();
      } catch (err) { d.querySelector('#ca-err').textContent = String(err); b.disabled = false; b.textContent = T('Sunucudan al'); }
    };
    d.querySelector('#ca-form').onsubmit = async (e) => {
      e.preventDefault();
      try {
        await invoke('sertifika_kaydet', { id: c.id, sistem: s.name, dosya: d.querySelector('#ca-file').value });
        close();
        toast(T`${c.id} · ${s.name}: sertifika ayarı kaydedildi. Açık Claude oturumlarını yeniden başlatın.`);
        await loadCustomers();
      } catch (err) { d.querySelector('#ca-err').textContent = String(err); }
    };
  });
}

function migrateDialog(c) {
  openDialog(T`
    <form id="mg-form">
      <div class="dialog-body scroll">
        <h2>${esc(c.id)}: sap-adt sunucusuna geç</h2>
        <p>Claude bu müşteriye vsp yerine sap-adt ile bağlanır; Ayarlar'daki kurallar uygulanır ve onay iş başında bir kez alınır.</p>
        <p>Adres, client, kullanıcı, paketler ve şifre bugünkü bağlantılardan taşınır. Sunucunun sertifikasını Kokpit kendisi alıp saklar. VPN gerekiyorsa açık olmalı.</p>
        <label class="field" id="mg-sid-field" hidden><span>Geliştirme sisteminin SID'si</span><div class="input"><input id="mg-sid" maxlength="3" placeholder="Örn. S4D" autocomplete="off" spellcheck="false"></div></label>
        <p>Geri dönmek için Yedekler sayfasından eski <code>.mcp.json</code> geri yüklenir.</p>
        <div class="error" id="mg-err"></div>
        <p id="mg-node" hidden>Node.js güncel uzun süreli sürüme getirilir. Bilgisayarda eski bir sürüm varsa ona bağlı başka projeleriniz etkilenebilir. <button type="button" class="btn small">Node.js'i kur</button></p>
      </div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">Geçir</button></div>
    </form>`,
  (d, close) => {
    d.querySelector('[data-no]').onclick = close;
    d.querySelector('[type=submit]').focus();
    d.querySelector('#mg-node button').onclick = async (e) => {
      const [n, b] = [e.currentTarget, d.querySelector('[type=submit]')];
      n.disabled = b.disabled = true;
      n.textContent = T('Kuruluyor…');
      try {
        await invoke('gereksinim_kur', { kod: 'node' });
        d.querySelector('#mg-node').hidden = true;
        d.querySelector('#mg-err').textContent = '';
        toast(T('Node.js kuruldu; geçişe devam edebilirsiniz.'));
      } catch (err) { d.querySelector('#mg-err').textContent = String(err); }
      n.disabled = b.disabled = false;
      n.textContent = T('Node.js\'i kur');
    };
    d.querySelector('#mg-form').onsubmit = async (e) => {
      e.preventDefault();
      const b = d.querySelector('[type=submit]');
      b.disabled = true;
      b.textContent = T('Geçiriliyor…');
      try {
        const notes = await invoke('adt_gecir', { id: c.id, bilgi: { sid: d.querySelector('#mg-sid').value } });
        close();
        await loadCustomers();
        openDialog(T`<div class="dialog-body"><h2>${esc(c.id)} sap-adt sunucusuna geçti</h2><p>Açık Claude oturumlarını yeniden başlatın.</p>${notes.map((n) => `<div class="note" style="margin-bottom:8px">${ICON.info}<div>${esc(TR(n))}</div></div>`).join('')}</div>
          <div class="dialog-foot"><button class="btn accent" data-yes>Tamam</button></div>`, (x, done) => { x.querySelector('[data-yes]').onclick = done; x.querySelector('[data-yes]').focus(); });
      } catch (err) {
        d.querySelector('#mg-err').textContent = String(err);
        d.querySelector('#mg-node').hidden = !/^Node\.js /.test(String(err));
        // Elle yazılması yalnızca SAP'den okunamadıysa istenir.
        if (/bilgileri okunamadı|SID'si bilinmiyor|information of system .* could not be read|The SID of .* is unknown/.test(String(err))) d.querySelector('#mg-sid-field').hidden = false;
        b.disabled = false;
        b.textContent = T('Geçir');
      }
    };
  });
}

// ---------- Müşteri ayrıntısı ----------

function statusPill(r, checking, okText = T('Port açık'), badText = T('Port kapalı')) {
  if (checking) return T('<span class="pill"><span class="dot wait"></span>Kontrol ediliyor</span>');
  return r?.ok
    ? T`<span class="pill ok"><span class="dot ok"></span>${okText} <span class="ms">${r.ms} ms</span></span>`
    : `<span class="pill"><span class="dot off"></span>${badText}</span>`;
}

/** SAP'den okunan sistem özellikleri: { title, summary } kartın özet satırına, `row` okunmadıysa karta, `detail` açılan ayrıntılara. */
function sysInfo(c, s) {
  const i = s.bilgi;
  const busy = infoBusy.has(`${c.id}|${s.name}`);
  const button = (text) => `<button class="btn small" data-info="${esc(s.name)}" ${busy ? 'disabled' : ''}>${busy ? T('Okunuyor…') : text}</button>`;
  if (!i) {
    if (!s.credTarget) return { row: '' };
    const why = !s.credSaved ? T('Önce şifreyi girin; ilk başarılı girişte okunur.')
      : s.girisRed ? T('<span style="color:var(--bad)">SAP son girişi reddetti; kullanıcıyı, şifreyi ve client\'ı kontrol edin.</span>')
      : s.live ? T('Canlı sistem olduğu için kendiliğinden okunmaz; okumadan önce onay istenir.') : T('İlk bağlantıda okunur ve müşterinin kurallarına yazılır.');
    return { row: T`<div class="row"><span class="row-icon">${ICON.info}</span><div class="row-main">
      <div class="row-label">Sistem bilgileri henüz okunmadı</div><div class="row-desc">${why}</div></div>${s.credSaved ? button(T('Şimdi oku')) : ''}</div>` };
  }
  const abap = i.release && T`ABAP ${i.release}${i.sp ? T` SP ${i.sp}` : ''}`;
  const summary = [i.sid, abap, i.ui5 && T`SAPUI5 ${i.ui5}`, i.veritabani, i.rolMetni && T`${TR(i.rolMetni)} client'ı`].filter(Boolean).join(' · ');
  const line = (label, value) => (value ? `<dt>${label}</dt><dd>${esc(value)}</dd>` : '');
  return { row: '', title: i.urun || i.sid, summary, detail: `<div class="row sys-info"><dl>
        ${line(T('SID / client'), `${i.sid || '—'} / ${i.client}${i.clientAdi ? ` · ${i.clientAdi}` : ''}`)}
        ${line(T('Client rolü'), TR(i.rolMetni))}${line(T('Değişiklik ayarı'), TR(i.degisiklik))}
        ${line(T('ABAP sürümü'), abap)}${line(T('SAPUI5'), i.ui5)}${line(T('Veritabanı'), i.veritabani)}${line(T('Kernel'), i.kernel)}
        ${line(T('Yüklü diller'), i.diller.join(', '))}
        ${line(T('Bileşenler'), i.bilesenler.map((b) => `${b.ad} ${b.surum}${b.sp ? T` SP ${b.sp}` : ''}`).join(', '))}
        ${line(T('Okunamayan'), i.eksik.map(TR).join(', '))}
        ${line(T('Son okuma'), new Date(i.zaman).toLocaleString(LOC, { dateStyle: 'short', timeStyle: 'short' }))}
      </dl>${button(T('Yeniden oku'))}</div>` };
}

function systemCard(c, s) {
  const st = state.statuses[c.id];
  const key = `${c.id}|${s.name}`;
  const editing = state.editing?.key === key;
  const adt = s.launcher === 'sap-adt';
  const rfc = s.launcher === 'rfc';
  const locked = s.readOnlySource === 'flag';
  const launcher = { exe: T('Windows kasası'), node: T('Kasa (eski başlatıcı)'), dogrudan: T('Doğrudan vsp'), 'sap-adt': T('sap-adt + kasa'), rfc: T('SAP-RFC + kasa') }[s.launcher] || s.launcher;

  const all = allPackages(s);
  const editAll = editing && state.editing.all;
  const pkgView = all ? `<span class="warn-text">${T('Tüm paketler')}</span>` : s.packages.length
    ? s.packages.map((p) => `<span class="chip">${esc(p)}</span>`).join('')
    : `<span class="row-desc">${adt ? T('İzinli paket yok: yazma kapalı') : T('Kısıt yok: tüm paketlere erişim')}</span>`;
  const pkgEdit = T`${state.editing?.draft.map((p, i) => T`<span class="chip">${esc(p)}<button data-chip-del="${i}" title="Kaldır" ${editAll ? 'disabled' : ''}>${ICON.x}</button></span>`).join('') ?? ''}
    <input class="chip-input" id="chip-input" placeholder="Paket ekle ↵" spellcheck="false" ${editAll ? 'disabled' : ''}>`;

  let credRow = '';
  if (s.plainPassword) {
    const adim = !s.credTarget ? T('Bu sistem Windows kasasını kullanmıyor; .mcp.json önce vsp-baslat.exe ile düzenlenmeli.')
      : s.credSaved ? T('Kasada kayıt var; .env dosyasındaki şifre satırını silin.')
      : T('Önce şifreyi kasaya girin, sonra .env dosyasındaki şifre satırını silin.');
    credRow = T`<div class="row"><span class="row-icon">${ICON.key}</span><div class="row-main">
      <div class="row-label">Şifre</div><div class="row-desc" style="color:var(--bad)">.env dosyasında açık metin olarak duruyor. ${adim}</div></div>
      ${s.credTarget ? `<button class="btn small" data-pw="${esc(s.name)}">${s.credSaved ? T('Şifreyi değiştir') : T('Şifre gir')}</button>` : ''}</div>`;
  } else if (s.credTarget) {
    credRow = T`<div class="row"><span class="row-icon">${ICON.key}</span><div class="row-main">
        <div class="row-label">Windows kasası</div>
        <div class="row-desc">${s.credSaved ? T`Kayıtlı · ${esc(s.credUser)} · <code>${esc(s.credTarget)}</code>` : T`<span style="color:var(--bad)">Şifre girilmemiş; bağlantı açılmaz.</span>`}</div>
      </div>
      ${s.credSaved ? T`<button class="btn small" data-test="${esc(s.name)}" title="Kasadaki şifreyle bir kez giriş dener">Bağlantıyı dene</button><button class="btn small" data-pw-del="${esc(s.name)}">Şifreyi sil</button>` : ''}
      <button class="btn small" data-pw="${esc(s.name)}">${s.credSaved ? T('Şifreyi değiştir') : T('Şifre gir')}</button></div>`;
  }

  // Sorunlu şifre satırı hep görünür; diğer satırlar özete iner.
  const credBad = s.plainPassword || (s.credTarget && !s.credSaved);
  const open = editing || state.open.has(key);
  const warn = (t) => `<span class="warn-text">${t}</span>`;
  const plain = rfc && !/^https:/i.test(s.url); // http: şifre ağda açık gider
  const summary = [
    rfc ? T('ADT\'siz, yalnızca okur') : all ? (s.readOnly ? T('Tüm paketler') : warn(T('Tüm paketlere yazılır'))) : s.packages.length ? T`Paketler: <span class="mono">${s.packages.map(esc).join(', ')}</span>`
      : adt ? T('İzinli paket yok: yazma kapalı') : s.readOnly ? T('Paket kısıtı yok') : warn(T('Kısıt yok: tüm paketlere erişim')),
    plain ? warn(T('Şifre ağda şifrelenmiyor (http)')) : !adt && s.insecure ? warn(T('Sertifika kontrolü atlanıyor')) : T('Sertifika doğrulanıyor'),
    !adt && !s.readOnly && s.transportable ? warn(T('Taşınabilir paketlerde düzenleme açık')) : '',
    s.credTarget && !credBad ? T('Şifre kasada') : '',
  ].filter(Boolean).join(' · ');
  const info = sysInfo(c, s);
  const down = s.live || (st && !st.systems[s.name]?.ok);

  return T`
    <div class="card ${s.live ? 'live' : ''}" data-card="${esc(s.name)}">
      <div class="card-head">
        <span class="row-icon">${s.live ? ICON.lock : ICON.server}</span>
        <span class="card-title">${esc(s.name)}<small>${ENVS[envOf(s)]}</small></span>
        ${s.live ? T('<span class="pill live" title="Claude veya Kokpit bu sisteme bağlanmadan önce size sorulur"><span class="dot live"></span>Canlı · onay ister</span>') : statusPill(st?.systems[s.name], !st, T('Port açık'), T('Porta ulaşılamıyor · VPN?'))}
        ${down && !rfc ? T`<button class="btn small" data-addr="${esc(s.name)}" title="VPN açıkken de ulaşılamıyorsa adres yanlış olabilir">Adresi bul</button>` : ''}
        <span class="card-acts">
        <button class="btn small" data-gui="${esc(s.name)}" title="Sistemi SAP GUI'de kendi kullanıcınızla açar. Salt okunur ayarı ve kurallar orada geçerli değildir" ${guiBusy.has(`${c.id}|${s.name}`) ? 'disabled' : ''}>${ICON.window} ${guiBusy.has(`${c.id}|${s.name}`) ? T('Açılıyor…') : T('SAP GUI')}</button>
        <label class="switch" title="${adt ? (locked ? T('Yalnızca geliştirme sistemi yazılabilir yapılabilir') : T('config.json içindeki readOnly')) : locked ? T('.mcp.json içinde --read-only ile sabit') : T('.env içindeki SAP_READ_ONLY')}">
          ${locked ? `<span class="lock">${ICON.lock}</span>` : ''}Salt okunur
          <input type="checkbox" data-ro="${esc(s.name)}" ${s.readOnly ? 'checked' : ''} ${locked ? 'disabled' : ''}>
        </label>
        <button class="btn icon flat" data-sys-edit="${esc(s.name)}" title="Düzenle: ad, adres, client, dil ve SID" aria-label="${esc(s.name)}: düzenle">${ICON.edit}</button>
        <button class="btn icon danger" data-sys-del="${esc(s.name)}" title="Bu bağlantıyı sil" aria-label="${esc(s.name)}: sil">${ICON.trash}</button></span>
      </div>
      <div class="facts">
        <div class="fact"><div class="fact-label">Sunucu</div><div class="fact-value with-link" title="${esc(s.url)}"><span>${esc(hostOf(s.url))}</span><button class="link" data-server="${esc(s.name)}">Değiştir</button></div></div>
        <div class="fact"><div class="fact-label">Client</div><div class="fact-value">${esc(s.client || '—')} <button class="link" data-client="${esc(s.name)}">Değiştir</button> <button class="link" data-client-add="${esc(s.name)}" title="Aynı sistemin başka bir client'ını ayrı bağlantı olarak ekler">Client ekle</button></div></div>
        <div class="fact"><div class="fact-label">Oturum dili</div><div class="fact-value">${esc(s.dil || '—')} <button class="link" data-sys-edit="${esc(s.name)}">Değiştir</button></div></div>
        <div class="fact"><div class="fact-label">Kullanıcı</div><div class="fact-value">${esc(s.user || '—')}</div></div>
        <div class="fact"><div class="fact-label">Giriş</div><div class="fact-value">${esc(launcher)}</div></div>
      </div>
      <div class="rows">
        ${credBad ? credRow : ''}
        ${info.row}
        <button class="row more" data-more="${esc(key)}" aria-expanded="${open}" ${editing ? 'disabled' : ''}>
          <span class="row-icon">${ICON.info}</span><span class="row-main">${info.title ? `<span class="row-label">${esc(info.title)}</span>` : ''}<span class="row-desc sys-sum">${open ? T('Ayrıntıları gizle') : [info.summary && esc(info.summary), summary].filter(Boolean).join('<br>')}</span></span><span class="chev">${ICON.chev}</span>
        </button>
        ${open && rfc ? T`${info.detail ?? ''}<div class="row"><span class="row-icon">${ICON.shield}</span><div class="row-main">
          <div class="row-label">Güvenlik ayarları</div>
          <div class="row-desc">${plain ? T('Adres http: şifre ağda şifrelenmeden gider; yalnızca VPN içinde kullanın.') : s.insecure ? T('Sertifika kontrolü atlanıyor') : T('Sertifika doğrulanıyor')}</div></div></div>
        ${credBad ? '' : credRow}` : open ? T`${info.detail ?? ''}<div class="row" style="align-items:flex-start">
          <span class="row-icon" style="margin-top:2px">${ICON.pkg}</span>
          <div class="row-main">
            <div class="row-label">İzinli paketler</div>
            <div class="chips">${editing ? pkgEdit : pkgView}</div>
            ${editing ? T`<label class="check"><input type="checkbox" data-pkg-all ${editAll ? 'checked' : ''}> Tüm paketler</label>${adt ? T('<div class="hint">Bu müşterinin bütün bağlantılarında geçerlidir.</div>') : ''}` : ''}
          </div>
          ${editing
            ? T`<button class="btn small" data-pkg-cancel>Vazgeç</button><button class="btn small accent" data-pkg-save="${esc(s.name)}">Kaydet</button>`
            : T`<button class="btn small" data-pkg-edit="${esc(s.name)}">Paketleri düzenle</button>`}
        </div>
        ${adt ? T`<div class="row"><span class="row-icon">${ICON.shield}</span><div class="row-main">
          <div class="row-label">Sertifika</div>
          <div class="row-desc">Her zaman doğrulanır · ${s.caPin ? T('sunucudan alınan sertifika saklandı') : s.caFile ? `<code>${esc(s.caFile)}</code>` : T('yalnızca genel olarak tanınan sertifikalar kabul edilir')}</div></div>
          <button class="btn small" data-ca-edit="${esc(s.name)}">Değiştir</button></div>` : T`<div class="row"><span class="row-icon">${ICON.shield}</span><div class="row-main">
          <div class="row-label">Güvenlik ayarları</div>
          <div class="badges">
            <span class="badge" title="--insecure / SAP_INSECURE">Sertifika kontrolü: ${s.insecure ? T('atlanıyor') : T('yapılıyor')}</span>
            <span class="badge" title="--allow-transportable-edits / SAP_ALLOW_TRANSPORTABLE_EDITS">${s.readOnly ? T('Yazma kapalı (salt okunur)') : T`Taşınabilir paketlerde düzenleme ${s.transportable ? T('açık') : T('kapalı')}`}</span>
          </div></div></div>`}
        ${credBad ? '' : credRow}` : ''}
      </div>
    </div>`;
}

function cloudCard(c) {
  const st = state.statuses[c.id];
  const cl = c.cloud;
  const open = st?.cloud?.ok;
  return T`
    <div class="card">
      <div class="card-head">
        <span class="row-icon">${ICON.cloud}</span>
        <span class="card-title">ADT MCP sunucusu</span>
        ${statusPill(st?.cloud, !st, T('Açık'), T('Kapalı'))}
        <span class="spacer"></span>
        <button class="btn small" data-cloud-edit title="Port, destination ve yazma paketleri">${ICON.edit} Düzenle</button>
      </div>
      <div class="facts">
        <div class="fact"><div class="fact-label">Port</div><div class="fact-value">${esc(cl.port)}</div></div>
        <div class="fact"><div class="fact-label">Destination</div><div class="fact-value">${esc(cl.destination || '—')}</div></div>
        <div class="fact"><div class="fact-label">Yazma paketleri</div><div class="fact-value">${esc(cl.packages || '—')}</div></div>
        <div class="fact"><div class="fact-label">Workspace ayarı</div><div class="fact-value">${cl.enabled ? T('Etkin') : T('Devre dışı')}</div></div>
      </div>
      <div class="rows">${st && !open ? T`<div class="row"><span class="row-icon">${ICON.info}</span><div class="row-main">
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
    return T('<div class="empty">Yükleniyor…</div>');
  }
  if (!list.length) return T('<div class="empty">Bu müşteri için yedek yok.</div>');
  return T`<div class="card"><div class="rows">${list.map((b) => T`
      <div class="row"><span class="row-icon">${ICON.folder}</span><div class="row-main">
        <div class="row-label">${esc(b.dosya)}</div><div class="row-desc">${esc(backupTime(b.zaman))}</div></div>
        <button class="btn small" data-backup="${esc(b.ad)}">Farkı gör</button></div>`).join('')}</div></div>
    <div class="note" style="margin-top:16px">${ICON.info}<div>Kokpitten yapılan her değişiklikten önce yedek alınır. Her dosyanın son 20 yedeği tutulur.</div></div>`;
}

/** Farkı gösterir, onaylanırsa yedeği geri yükler. */
async function restoreBackup(c, b) {
  try {
    const f = await call('yedek_fark', { id: c.id, yedek: b.ad });
    if (f.ayni) return toast(T`${b.dosya}: yedek, mevcut dosyayla aynı.`);
    const extra = f.uyarilar.map((u) => `<div class="note warn" style="margin-bottom:8px">${ICON.err}<div>${esc(u)}</div></div>`).join('')
      + `<pre class="diff">${f.satirlar.map((l) => `<span class="${l.tur === '+' ? 'add' : l.tur === '-' ? 'del' : ''}">${esc(l.tur + ' ' + l.metin)}</span>`).join('')}</pre>`;
    const ok = await confirmDialog({
      title: T('Yedek geri yüklensin mi?'),
      text: T`<b>${esc(c.id)} · ${esc(b.dosya)}</b>, ${esc(backupTime(b.zaman))} tarihli hâline dönecek. Kırmızı satırlar gidecek, yeşil satırlar gelecek. Mevcut dosya önce yedeklenir.`,
      extra, wide: true, ok: T('Geri yükle'), danger: f.uyarilar.length > 0,
    });
    if (!ok) return;
    await call('yedek_geri_yukle', { id: c.id, yedek: b.ad });
    toast(T`${c.id}: ${b.dosya} geri yüklendi. Açık Claude oturumlarını yeniden başlatın.`);
    await loadCustomers();
  } catch {}
}

async function deletePassword(c, s) {
  const shared = state.customers.flatMap((x) => x.systems.filter((y) => y.credTarget === s.credTarget).map((y) => `${x.id} · ${y.name}`));
  const ok = await confirmDialog({
    title: T('Şifre kasadan silinsin mi?'),
    text: T`<code>${esc(s.credTarget)}</code> kaydı silinecek. Yeniden şifre girilene kadar <b>${shared.map(esc).join(', ')}</b> bağlantısı açılmaz. Bu işlem geri alınamaz.`,
    ok: T('Sil'), danger: true,
  });
  if (!ok) return;
  try {
    await call('sifre_sil', { id: c.id, sistem: s.name });
    toast(T`${c.id} · ${s.name}: şifre Windows kasasından silindi.`);
    await loadCustomers();
  } catch {}
}

// ---------- Fiori uygulamaları ----------

function appList(c) {
  const list = needApps(c);
  if (!list) return T('<div class="empty">Yükleniyor…</div>');
  const rows = list.map((a) => T`
      <div class="row"><span class="row-icon">${ICON.folder}</span><div class="row-main">
        <div class="row-label">${esc(a.klasor)}</div>
        <div class="row-desc">${esc([a.baslik, a.appId !== a.baslik && a.appId].filter(Boolean).join(' · '))}</div></div>
        ${a.bsp ? T`<span class="badge" title="SAP'deki BSP adı">${esc(a.bsp)}</span>` : ''}
        <button class="btn small" data-act="klasor" data-app="${esc(a.klasor)}" title="Klasörü Gezgin'de aç" aria-label="Klasörü Gezgin'de aç">${ICON.folder}</button></div>`).join('');
  return T`
    <div class="tab-bar"><span>${list.length ? T`${list.length} uygulama` : ''}</span><div class="actions">
      ${c.systems.length && !isRfc(c) ? T('<button class="btn accent" data-app-download>Sistemden indir</button>') : ''}
      <button class="btn" data-app-copy>Klasörden ekle</button></div></div>
    ${rows ? `<div class="card"><div class="rows">${rows}</div></div>` : T('<div class="empty">Bu müşteri klasöründe Fiori uygulaması yok.</div>')}`;
}

const FOLDER_OK = /^[A-Za-z0-9][A-Za-z0-9_-]{0,59}$/;

/** Seçilen uygulamaların klasör adlarını onaylatır, sonra sırayla ekler. `run(oge, klasor)` satırda gösterilecek metni döndürür. */
function addAppsDialog(c, title, items, run) {
  openDialog(T`
    <div class="dialog-body"><h2>${esc(title)}</h2>
      <p><b>${esc(c.id)}</b> klasörünün altında açılacak klasörler. Var olan klasörün üzerine yazılmaz.</p>
      <div class="app-names">${items.map((x, i) => `
        <label class="field"><span>${esc(x.ad)}</span><div class="input"><input data-i="${i}" value="${esc(x.klasor)}" maxlength="60" autocomplete="off" spellcheck="false"></div><div class="app-state" data-state="${i}"></div></label>`).join('')}</div></div>
    <div class="dialog-foot"><button class="btn" data-no>Vazgeç</button><button class="btn accent" data-yes>Ekle</button></div>`,
  (d, close) => {
    const yes = d.querySelector('[data-yes]');
    const no = d.querySelector('[data-no]');
    const show = (i, text, cls = '') => { const e = d.querySelector(`[data-state="${i}"]`); e.textContent = text; e.className = `app-state ${cls}`; };
    const left = new Set(items.keys());
    no.onclick = close;
    yes.onclick = async () => {
      const names = new Map([...left].map((i) => [i, d.querySelector(`[data-i="${i}"]`).value.trim()]));
      const bad = [...names].filter(([, n]) => !FOLDER_OK.test(n));
      names.forEach((_, i) => show(i, ''));
      if (bad.length) return bad.forEach(([i]) => show(i, T('Harf, rakam, - ve _ kullanın.'), 'bad'));
      yes.disabled = true;
      no.textContent = T('Durdur'); // süren uygulama tamamlanır, sıradakiler başlamaz
      let added = 0;
      for (const [i, n] of names) {
        if (!d.isConnected) break;
        d.querySelector(`[data-i="${i}"]`).readOnly = true;
        show(i, T('Ekleniyor…'));
        try {
          show(i, await run(items[i], n), 'ok');
          left.delete(i);
          added += 1;
        } catch (e) {
          show(i, String(e), 'bad');
          d.querySelector(`[data-i="${i}"]`).readOnly = false;
          if (/\(401\)/.test(String(e))) break; // yanlış şifreyi yeniden denemek hesabı kilitler
        }
      }
      if (added) {
        toast(T`${c.id}: ${added} uygulama eklendi.`);
        delete state.apps[c.id];
        delete state.rules[c.id]; // uygulama tablosu değişti
        render();
      }
      no.textContent = T('Kapat');
      yes.disabled = false;
      yes.textContent = T('Yeniden dene');
      yes.hidden = !left.size;
    };
    yes.focus();
  });
}

/** SAP'deki Z/Y uygulamalarını listeler; seçilenleri indirir. */
function downloadDialog(c) {
  const local = new Map((state.apps[c.id] || []).filter((a) => a.bsp).map((a) => [a.bsp.toUpperCase(), a.klasor]));
  openDialog(T`
    <div class="dialog-body"><h2>Sistemden uygulama indir</h2>
      <div class="app-find">
        ${c.systems.length > 1 ? T`<div class="input"><select id="app-sys" aria-label="Sistem">${c.systems.map((s) => `<option>${esc(s.name)}</option>`).join('')}</select></div>` : ''}
        <div class="input grow"><input id="app-q" type="search" placeholder="BSP adı, açıklama veya paket ara" autocomplete="off" spellcheck="false"></div>
      </div>
      <div class="sys-list" id="app-list"></div>
      <div class="error" id="app-note"></div></div>
    <div class="dialog-foot"><button class="btn" data-no>Vazgeç</button><button class="btn accent" data-yes disabled>Devam</button></div>`,
  (d, close) => {
    d.classList.add('wide');
    const q = d.querySelector('#app-q');
    const box = d.querySelector('#app-list');
    const yes = d.querySelector('[data-yes]');
    const sys = () => d.querySelector('#app-sys')?.value ?? c.systems[0].name;
    const picked = new Map();
    const approved = new Set(); // bu pencerede bağlanmasına izin verilen canlı sistemler
    let list = null;
    let turn = 0;
    const draw = () => {
      yes.disabled = !picked.size;
      yes.textContent = picked.size ? T`Devam (${picked.size})` : T('Devam');
      if (!list) { box.innerHTML = T('<div class="empty">SAP\'den okunuyor…</div>'); return; }
      const f = fold(q.value.trim());
      const hits = list.filter((b) => fold(`${b.ad} ${b.aciklama} ${b.paket}`).includes(f));
      const typed = q.value.trim().toUpperCase();
      // Listede olmayan uygulama adı yazılarak da seçilebilir.
      if (/^[ZY][A-Z0-9_]{2,29}$/.test(typed) && !list.some((b) => b.ad === typed)) hits.push({ ad: typed, aciklama: T('Listede yok; bu adla indirmeyi dene'), paket: '', ui5: true, elle: true });
      box.innerHTML = hits.map((b) => `
        <label class="sys-item"><input type="checkbox" data-bsp="${esc(b.ad)}" ${picked.has(b.ad) ? 'checked' : ''}>
          <span class="grow">${esc(b.ad)}<small>${esc(b.aciklama)}</small></span>
          ${local.has(b.ad) ? T`<span class="badge ok">Ekli: ${esc(local.get(b.ad))}</span>` : ''}
          ${b.ui5 ? '' : T('<span class="badge" title="SAP\'nin UI5 uygulama dizininde yok; UI5 olmayan bir BSP olabilir">UI5 kaydı yok</span>')}
          <span class="mono">${esc(b.paket)}</span></label>`).join('') || T('<div class="empty">Sonuç yok.</div>');
      box.querySelectorAll('[data-bsp]').forEach((cb) => {
        cb.onchange = () => {
          const b = hits.find((x) => x.ad === cb.dataset.bsp);
          if (cb.checked) picked.set(b.ad, b.elle ? { ...b, aciklama: '' } : b); else picked.delete(b.ad);
          yes.disabled = !picked.size;
          yes.textContent = picked.size ? T`Devam (${picked.size})` : T('Devam');
        };
      });
    };
    const load = async () => {
      const mine = (turn += 1);
      const note = d.querySelector('#app-note');
      list = null;
      picked.clear();
      note.textContent = '';
      draw();
      const s = c.systems.find((x) => x.name === sys());
      if (s.live && !approved.has(s.name)) {
        list = [];
        note.innerHTML = T('<span>Canlı sistem; bağlanmak için onay gerekir.</span> <button type="button" class="btn small danger">Onayla ve bağlan</button>');
        note.querySelector('button').onclick = () => { approved.add(s.name); load(); };
        return draw();
      }
      let r;
      try { r = await invoke('bsp_listesi', { id: c.id, sistem: s.name, onay: approved.has(s.name) }); } catch (e) { r = { liste: [], uyari: String(e) }; }
      if (mine !== turn || !d.isConnected) return;
      list = r.liste;
      note.textContent = r.uyari;
      draw();
    };
    q.oninput = draw;
    if (d.querySelector('#app-sys')) d.querySelector('#app-sys').onchange = load;
    d.querySelector('[data-no]').onclick = close;
    yes.onclick = () => {
      const sistem = sys();
      addAppsDialog(c, T`${sistem} sisteminden indir`, [...picked.values()].map((b) => ({ ...b, klasor: b.ad.toLowerCase() })), async (b, klasor) =>
        T`${await invoke('uygulama_indir', { id: c.id, sistem, onay: approved.has(sistem), bsp: b.ad, klasor, aciklama: b.aciklama, paket: b.paket })} dosya indirildi.`);
    };
    load();
    q.focus();
  });
}

/** Bilgisayardaki uygulamaları müşteri klasörüne kopyalar. */
function copyDialog(c) {
  openDialog(T`
    <form>
      <div class="dialog-body"><h2>Klasörden uygulama ekle</h2>
        <p>Bir uygulamanın veya içinde uygulamalar olan bir klasörün yolunu yapıştırın. Kopyalanır, asıl klasöre dokunulmaz. <code>node_modules</code>, <code>dist</code> ve <code>.env</code> kopyalanmaz.</p>
        <label class="field"><span>Klasör yolu</span><div class="input"><input id="app-path" placeholder="C:\\Projeler\\uygulamam" autocomplete="off" spellcheck="false"></div></label>
        <div id="app-found"></div>
        <div class="error" id="app-err"></div></div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">Devam</button></div>
    </form>`,
  (d, close) => {
    const path = d.querySelector('#app-path');
    const found = d.querySelector('#app-found');
    let list = [];
    const next = (l) => addAppsDialog(c, T('Klasörden ekle'),
      l.map((x) => ({ ...x, ad: x.yol, klasor: x.klasor.replace(/[^A-Za-z0-9_-]+/g, '-').replace(/^[-_]+/, '') })),
      async (x, klasor) => {
        const not = TR(await invoke('uygulama_kopyala', { id: c.id, yol: x.yol, klasor }));
        return T`Kopyalandı.${not ? ` ${not}.` : ''}`;
      });
    path.oninput = () => { list = []; found.innerHTML = ''; };
    d.querySelector('[data-no]').onclick = close;
    d.querySelector('form').onsubmit = async (e) => {
      e.preventDefault();
      const err = d.querySelector('#app-err');
      err.textContent = '';
      if (list.length) {
        const l = list.filter((_, i) => d.querySelector(`[data-pick="${i}"]`).checked);
        if (l.length) return next(l);
        err.textContent = T('En az bir uygulama seçin.');
        return;
      }
      try {
        list = await invoke('uygulama_ara', { yol: path.value });
        if (list.length === 1) return next(list);
        found.innerHTML = `<div class="sys-list short">${list.map((x, i) => `<label class="sys-item"><input type="checkbox" data-pick="${i}"><span class="grow">${esc(x.klasor)}<small>${esc(x.baslik)}</small></span></label>`).join('')}</div>`;
      } catch (x) { err.textContent = String(x); }
    };
    path.focus();
  });
}


const tabButton = (id, label) => `<button class="tab ${state.tab === id ? 'active' : ''}" data-tab="${id}">${label}</button>`;

function renderDetail(c) {
  const a = aggregate(c);
  const tabs = T`
    <div class="tabs">
      <button class="tab ${state.tab === 'sistemler' ? 'active' : ''}" data-tab="sistemler">Bağlantılar</button>
      <button class="tab ${state.tab === 'uygulamalar' ? 'active' : ''}" data-tab="uygulamalar">Uygulamalar</button>
      ${tabButton('kullanim', T('Kullanım'))}${tabButton('degisiklikler', T('Değişiklikler'))}
      ${tabButton('belgeler', T('Belgeler'))}
      ${c.hasRules ? T`<button class="tab ${state.tab === 'kurallar' ? 'active' : ''}" data-tab="kurallar" title="Claude'un bu müşteride okuduğu CLAUDE.md dosyası">Talimatlar</button>` : ''}
      ${tabButton('uzantilar', T('Plugin ve skiller'))}
      <button class="tab ${state.tab === 'yedekler' ? 'active' : ''}" data-tab="yedekler">Yedekler</button>
    </div>`;
  let body;
  if (state.tab === 'kurallar' && c.hasRules) {
    body = state.rules[c.id] !== undefined
      ? T`<div class="edit-bar"><button class="btn small" data-rules-edit>${ICON.edit} Talimatları düzenle</button></div><div class="md">${markdown(state.rules[c.id])}</div>${kokpitRules(c)}`
      : T('<div class="empty">Yükleniyor…</div>');
    if (state.rules[c.id] === undefined) {
      invoke('kurallar', { id: c.id }).then((t) => { state.rules[c.id] = t; render(); }).catch((e) => { state.rules[c.id] = T`Okunamadı: ${e}`; render(); });
    }
  } else if (state.tab === 'uygulamalar') {
    body = appList(c);
  } else if (state.tab === 'kullanim') {
    body = customerUsage(c);
  } else if (state.tab === 'degisiklikler') {
    body = changeView(c);
  } else if (state.tab === 'belgeler') {
    body = docsTab(c);
  } else if (state.tab === 'uzantilar') {
    body = extensionList(c);
  } else if (state.tab === 'yedekler') {
    body = backupList(c);
  } else {
    body = `<div class="tab-bar"><span>${!c.cloud && c.systems.length ? T`${c.systems.length} bağlantı` : ''}</span><button class="btn" data-setup title="${T('Müşteri klasörünün kurulumunu baştan yapar: kural bağlantılarını, ajanları ve ayar dosyalarını tamamlar, talimatlardaki sistem bilgilerini yeniler. Elle yazdıklarınız silinmez.')}">${T('Yeniden kur')}</button>${c.cloud ? '' : T('<button class="btn" data-sys-add>Bu müşteriye sistem ekle</button>')}</div>`;
    body += c.problems.map((p, i) => `<div class="note warn" style="margin-bottom:12px">${ICON.err}<div class="grow">${esc(TR(p.mesaj))}</div>${fixButton(c, i)}</div>`).join('');
    if (c.eklenti.length) body += T`<div class="note" style="margin-bottom:12px">${ICON.info}<div>VS Code eklentisi (ABAP FS) üzerinden bağlanıyor: <b>${c.eklenti.map(esc).join(', ')}</b>. Claude bu bağlantıyı ancak müşterinin VS Code penceresi açıkken kullanabilir. Ayarlar'daki kurallar burada uygulanmaz.</div></div>`;
    body += c.systems.map((s) => systemCard(c, s)).join('') + (c.cloud ? cloudCard(c) : '');
    if (!c.systems.length && !c.cloud && !c.eklenti.length) body += T('<div class="empty"><p>Bu klasörde bağlantı tanımı yok. Kurallar ve ajanlar ilk sistem eklenince kurulur.</p><button class="btn accent" data-sys-add>Sistem ekle</button></div>');
    if (c.systems.length && !c.cloud && !isAdt(c) && !isRfc(c)) {
      body += T`<div class="card" style="margin-top:16px"><div class="row"><span class="row-icon">${ICON.rules}</span><div class="row-main">
        <div class="row-label">Bu müşteri vsp ile bağlanıyor</div>
        <div class="row-desc">Kurallar Claude'a yazılı olarak verilir, ama uyulup uyulmadığını sunucu denetlemez. Kesin uygulanması için sap-adt sunucusuna geçirin.</div></div>
        <button class="btn small" data-migrate>sap-adt'ye geç</button></div></div>`;
    }
    body += T`<div class="note" style="margin-top:16px">${ICON.info}<div>Paket ve salt okunur değişikliklerinden önce dosyanın yedeği <code class="mono">_kokpit\\yedek\\${esc(c.id)}</code> altına alınır. Değişiklik, <b>yeni açılan</b> Claude oturumlarında geçerli olur.</div></div>`;
  }

  return T`
    <div class="page" style="${tint(c)}">
      <section class="head">
        <span class="nav-swatch" aria-hidden="true">${esc(initials(c.id))}</span>
        <div class="head-name"><h1>${esc(c.id)}</h1>
          <div class="head-state"><span class="dot ${a.cls}"></span>${c.problems.length ? T`<button class="link" data-problems="${esc(c.id)}" title="Hataları göster">${esc(a.text)}</button> · ` : ""}${esc([!c.problems.length && a.text, kindLabel(c), c.summary, c.yazmaBitis && T`Yazma izni ${clock(c.yazmaBitis)} kapanır`].filter(Boolean).join(' · '))}</div></div>
        <div class="head-go">
          <button class="btn accent big" data-act="claude">${ICON.term} Claude ile aç</button>
          <button class="btn big" data-act="vscode" ${c.workspace ? '' : 'disabled'}>${ICON.code} VS Code</button>
          ${c.workspace ? T('<button class="btn icon" data-color title="VS Code penceresinin ve bu müşterinin rengi" aria-label="Rengi değiştir"><span class="color-dot"></span></button>') : ''}
          <button class="btn icon" data-act="klasor" title="Klasörü Gezgin'de aç" aria-label="Klasörü Gezgin'de aç">${ICON.folder}</button>
          ${c.systems.length && !c.cloud && !isAdt(c) && !isRfc(c) ? T('<button class="btn" data-share title="Ayarları, kullanıcı ve şifre olmadan bir dosyaya aktar">Paylaş</button>') : ''}
          <button class="btn icon" data-cust-edit title="Müşterinin adını değiştir" aria-label="Müşterinin adını değiştir">${ICON.edit}</button>
          <button class="btn icon" data-cust-del title="Müşteriyi sil" aria-label="Müşteriyi sil">${ICON.trash}</button>
        </div>
      </section>
      ${tabs}
      ${body}
    </div>`;
}

// ---------- Plugin ve skiller ----------

const extRow = (kind, name, on, title, desc) => `<div class="row"><div class="row-main"><div class="row-label">${esc(title)}</div><div class="row-desc">${desc.filter(Boolean).join(' · ')}</div></div>
    <label class="switch"><input type="checkbox" data-ext="${kind}" data-name="${esc(name)}" aria-label="${esc(title)}" ${on ? 'checked' : ''} ${state.extBusy ? 'disabled' : ''}></label></div>`;
const extParts = (p) => [esc(p.id), p.skill && T`${p.skill} skill`, p.ajan && T`${p.ajan} ajan`, p.hook && T('hook (oturum başında çalışabilir)')];
const extFrom = (s) => (s.sistem && s.klasorde ? T('Kokpit\'in skill\'i') : s.klasorde ? T('Müşteri klasöründe') : s.eslenen ? T('claude.ai hesabından') : T('Kişisel'));
/** Aynı adlı kişisel skill Kokpit'inkinin yerine çalışır; ada göre kapatmak ikisini de kapatır. */
const shadowNote = (names) => (names.length ? T`<div class="note warn" style="margin-bottom:12px">${ICON.err}<div>Kişisel skill Kokpit'inkinin yerine çalışıyor: <b>${esc(names.join(', '))}</b>. <code>.claude\\skills</code> klasörünüzde o skill'in klasörünü silin veya klasörünü ve <code>SKILL.md</code> içindeki adını değiştirin.</div></div>` : '');

function renderExtensions() {
  const s = state.settings;
  const x = state.extAll;
  const sub = T('Bütün müşteriler için geçerlidir. Kokpit\'in kendi skill\'leri ve ajanları bu listede yoktur; buradan kapatılmazlar.');
  if (!s || !x) return settingsPage(sub, T('<div class="empty">Okunuyor…</div>'));
  if (typeof x === 'string') return settingsPage(sub, `<div class="note warn">${ICON.err}<div>${esc(TR(x))}</div></div>`);
  const count = (i) => i.toplam > 0 && (i.acik_sayi === 0 ? T('hiçbir müşteride açık değil') : i.acik_sayi === i.toplam ? T('bütün müşterilerde açık') : T`${i.toplam} müşteriden ${i.acik_sayi} tanesinde açık`);
  const plugins = x.plugins.map((p) => extRow('plugin', p.id, p.acik, p.ad, [count(p), ...extParts(p)])).join('');
  const skills = x.skills.map((i) => extRow('skill', i.ad, i.acik, i.ad, [count(i), extFrom(i), esc(i.aciklama)])).join('');
  const open = [...x.plugins, ...x.skills].filter((i) => i.acik).length;
  return settingsPage(sub, T`
      ${settingsError()}
      ${shadowNote(x.cakisan)}
      <div class="card"><div class="row"><div class="row-main"><div class="row-label">Plugin ve skill'ler varsayılan olarak kapalı</div><div class="row-desc">Sonradan eklenen müşteri, plugin ve skill'ler de kapalı gelir. Böylece dışarıdan gelen bir plugin Kokpit'in kurallarının ve ajanlarının önüne geçmez.</div></div>
        <label class="switch"><input type="checkbox" data-ext-default aria-label="Plugin ve skill'ler varsayılan olarak kapalı" ${s.uzantiKapali ? 'checked' : ''} ${s.hata || state.extBusy ? 'disabled' : ''}></label></div></div>
      <div class="tab-bar"><span>${open ? T`${open} plugin ve skill açık` : T('Kokpit\'e ait olmayanların hepsi kapalı')}</span><button class="btn" data-ext-close-all ${open && !state.extBusy ? '' : 'disabled'} title="Bütün plugin'leri ve Kokpit'e ait olmayan skill'leri bütün müşterilerde kapatır.">${state.extBusy ? T('Uygulanıyor…') : T('Tümünü kapat')}</button></div>
      <div class="section-title">Plugin'ler</div>
      ${x.hata ? `<div class="note warn" style="margin-bottom:12px">${ICON.err}<div>${esc(TR(x.hata))}</div></div>` : ''}
      <div class="card"><div class="rows">${plugins || T('<div class="empty">Kurulu plugin yok.</div>')}</div></div>
      <div class="section-title">Skill'ler</div>
      <div class="card"><div class="rows">${skills || T('<div class="empty">Skill yok.</div>')}</div></div>
      <div class="note" style="margin-top:16px">${ICON.info}<div>Buradaki açma ve kapatma, müşterilerde daha önce yapılmış seçimin yerine geçer ve <b>yeni açılan</b> Claude oturumlarında geçerli olur. Tek bir müşteride farklı olsun isterseniz sonra o müşterinin <b>Plugin ve skiller</b> sekmesinden değiştirin.</div></div>`);
}

async function loadAllExtensions() {
  state.extAll ??= null;
  try { state.extAll = await invoke('uzanti_genel'); } catch (e) { state.extAll = String(e); }
  render();
}

/** `work` uyarı listesi döner; Claude Code'a sorulduğu için birkaç saniye sürebilir. */
async function applyToAll(work, done) {
  state.extBusy = true;
  render();
  try {
    const warn = await work();
    state.ext = {};
    state.backups = {};
    if (warn.length) toast(T`Bazıları uygulanamadı: ${warn.map(TR).join(' ')}`, 'err');
    else toast(done);
  } catch {}
  state.extBusy = false;
  await loadSettings();
  await loadAllExtensions();
}

const toggleForAll = ({ dataset: { ext, name: ad }, checked: acik }) => applyToAll(() => call('uzanti_genel_kaydet', { plugin: ext === 'plugin', ad, acik }),
  T`${ad}: bütün müşterilerde ${acik ? T('açıldı') : T('kapatıldı')}. Açık Claude oturumlarını yeniden başlatın.`);

const closeAllExtensions = () => applyToAll(() => call('uzanti_genel_kapat'), T('Plugin ve skill\'ler bütün müşterilerde kapatıldı. Açık Claude oturumlarını yeniden başlatın.'));

function extensionList(c) {
  const x = state.ext[c.id];
  if (!x) {
    if (x === undefined) loadExtensions(c.id);
    return T('<div class="empty">Okunuyor…</div>');
  }
  if (typeof x === 'string') return `<div class="note warn">${ICON.err}<div>${esc(TR(x))}</div></div>`;
  const plugins = x.plugins.map((p) => extRow('plugin', p.id, p.acik, p.ad, extParts(p))).join('');
  const open = x.plugins.filter((p) => p.acik).length + x.skills.filter((s) => s.acik && !s.sistem).length;
  const skills = x.skills.map((s) => extRow('skill', s.ad, s.acik, s.ad, [extFrom(s), esc(s.aciklama)])).join('');
  const shadow = x.skills.filter((s) => s.sistem && !s.klasorde && !s.eslenen).map((s) => s.ad);
  return T`
    ${shadowNote(shadow)}
    <div class="tab-bar"><span>${open ? T`${open} plugin ve skill açık` : T('Kokpit\'e ait olmayanların hepsi kapalı')}</span><button class="btn" data-ext-close ${open && !state.extBusy ? '' : 'disabled'} title="Bütün plugin'leri, kişisel skill'leri ve klasördeki skill'leri bu müşteride kapatır. Kokpit'in kendi skill'leri açık kalır.">${state.extBusy ? T('Kapatılıyor…') : T('Tümünü kapat')}</button></div>
    <div class="section-title">Plugin'ler</div>
    ${x.hata ? `<div class="note warn" style="margin-bottom:12px">${ICON.err}<div>${esc(TR(x.hata))}</div></div>` : ''}
    <div class="card"><div class="rows">${plugins || T('<div class="empty">Kurulu plugin yok.</div>')}</div></div>
    <div class="section-title">Skill'ler</div>
    <div class="card"><div class="rows">${skills || T('<div class="empty">Skill yok.</div>')}</div></div>
    <div class="note" style="margin-top:16px">${ICON.info}<div>Seçim yalnızca bu müşterinin klasörüne yazılır ve <b>yeni açılan</b> Claude oturumlarında geçerli olur. Plugin içindeki bir skill tek başına kapatılamaz. Bütün müşteriler için <button class="link" data-view="${EXTENSIONS}">Ayarlar > Plugin ve skiller</button> sayfasını kullanın.</div></div>`;
}

async function loadExtensions(id) {
  state.ext[id] = null; // okunuyor; ikinci kez istenmesin
  try {
    state.ext[id] = await invoke('uzantilar', { id });
  } catch (e) {
    state.ext[id] = String(e);
  }
  render();
}

async function toggleExtension(c, box) {
  const plugin = box.dataset.ext === 'plugin';
  const ad = box.dataset.name;
  const acik = box.checked;
  box.disabled = true;
  try {
    await call('uzanti_kaydet', { id: c.id, plugin, ad, acik });
    const item = plugin ? state.ext[c.id].plugins.find((p) => p.id === ad) : state.ext[c.id].skills.find((s) => s.ad === ad);
    item.acik = acik;
    delete state.backups[c.id];
    toast(T`${c.id} · ${ad}: ${acik ? T('açıldı') : T('kapatıldı')}. Açık Claude oturumlarını yeniden başlatın.`);
  } catch {}
  render();
}

async function closeExtensions(c) {
  state.extBusy = true;
  render();
  try {
    const r = await call('uzantilari_kapat', { id: c.id });
    delete state.backups[c.id];
    if (r.hata) toast(T`${r.adet} skill kapatıldı, plugin'ler kapatılamadı. ${TR(r.hata)}`, 'err');
    else toast(T`${c.id}: ${r.adet} plugin ve skill kapatıldı. Açık Claude oturumlarını yeniden başlatın.`);
  } catch {}
  state.extBusy = false;
  await loadExtensions(c.id);
}

const toggleExtensionDefault = ({ checked: kapali }) => applyToAll(() => call('uzanti_varsayilan_kaydet', { kapali }),
  kapali ? T('Plugin ve skill\'ler bütün müşterilerde kapatıldı. Açık Claude oturumlarını yeniden başlatın.') : T('Kokpit\'in kapattığı plugin ve skill\'ler geri açıldı. Açık Claude oturumlarını yeniden başlatın.'));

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
      const [, ticks, info] = l.match(/^(`+)(.*)/);
      const lang = info.trim().toLowerCase();
      const buf = [];
      i++;
      // Çit, en az açıldığı kadar ters tırnakla kapanır.
      const closes = (x) => /^`{3,}\s*$/.test(x) && x.trim().length >= ticks.length;
      while (i < lines.length && !closes(lines[i])) buf.push(lines[i++]);
      out.push(codeBlock(buf.join('\n'), lang));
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
    const h = l.match(/^(#{1,4})\s+(.*)/);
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

// ---------- Belgeler (doküman arşivi) ----------

const ABAP_WORDS = new Set(`ABAP_BOOL ABAP_FALSE ABAP_TRUE ABSTRACT ADD ALIASES ALL AND ANY APPEND APPENDING AS ASCENDING ASSERT ASSIGN ASSIGNED ASSIGNING AT AUTHORITY-CHECK BASE BEGIN BETWEEN BINARY BLOCK BOUND BY CALL CASE CAST CATCH CHANGING CHECK CLASS CLASS-DATA CLASS-METHODS CLEANUP CLEAR CLOSE COLLECT COMMIT COMPONENTS CONCATENATE COND CONSTANTS CONTINUE CONV CORRESPONDING COUNT CREATE CURSOR DATA DEFAULT DEFINE DEFINITION DELETE DESCENDING DESCRIBE DISTINCT DO DUPLICATES ELSE ELSEIF EMPTY END ENDCASE ENDCLASS ENDDO ENDFORM ENDFUNCTION ENDIF ENDINTERFACE ENDLOOP ENDMETHOD ENDMODULE ENDSELECT ENDTRY ENDWHILE EQ EVENT EVENTS EXCEPTION EXCEPTIONS EXISTS EXIT EXPORT EXPORTING FETCH FIELD FIELD-SYMBOL FIELD-SYMBOLS FIELDS FINAL FIND FIRST FOR FORM FROM FUNCTION GE GET GROUP GT HASHED HAVING HEADER IF IMPLEMENTATION IMPORT IMPORTING IN INCLUDE INDEX INHERITING INITIAL INNER INSERT INTERFACE INTERFACES INTO IS JOIN KEY LEAVE LEFT LENGTH LET LIKE LINE LINES LOAD LOOP LT LE MESSAGE METHOD METHODS MODIFY MODULE MOVE MOVE-CORRESPONDING NE NEW NO NON-UNIQUE NOT OBJECT OCCURS OF ON OPEN OPTIONAL OR ORDER OTHERS OUTER PARAMETERS PERFORM PRIVATE PROTECTED PUBLIC RAISE RAISING RANGE RANGES READ READ-ONLY RECEIVING REDEFINITION REDUCE REF REFERENCE REFRESH REPLACE REPORT RETURN RETURNING ROLLBACK ROWS SCREEN SECTION SELECT SELECT-OPTIONS SELECTION-SCREEN SET SHIFT SINGLE SORT SORTED SPLIT STANDARD START-OF-SELECTION STATICS STRUCTURE SUBMIT SWITCH TABLE TABLES THEN TIMES TO TRANSPORTING TRY TYPE TYPES UNASSIGN UNION UNIQUE UP UPDATE USING VALUE VIA WHEN WHERE WHILE WITH WORK WRITE XSDBOOL`.split(' '));

/** ABAP renklendirme: yorum, metin, anahtar kelime. Anlamadığını düz bırakır; metnin kendisi değişmez. */
function abapHtml(text) {
  const span = (cls, s) => `<span class="${cls}">${esc(s)}</span>`;
  return text.split('\n').map((line) => {
    if (line.startsWith('*')) return span('c', line);
    return line.replace(/("[^\n]*$)|('(?:[^']|'')*'|`(?:[^`]|``)*`)|([\w<>/~-]+)|([^"'`\w<>/~-]+|.)/g, (all, com, str, word) => (
      com ? span('c', com) : str ? span('s', str) : word && ABAP_WORDS.has(word.toUpperCase()) ? span('k', word) : esc(all)));
  }).join('\n');
}

function codeBlock(text, lang) {
  if (!lang) return `<pre><code>${esc(text)}</code></pre>`;
  const n = text.split('\n').length;
  return T`<div class="code"><div class="code-head"><span>${esc(lang.toUpperCase())} · ${n} satır</span><button class="link" data-copy-code>Kopyala</button></div><pre><code>${lang === 'abap' ? abapHtml(text) : esc(text)}</code></pre></div>`;
}

/** Kokpit'in müşteri klasörüne yazdığı kural dosyaları; Ayarlar > Kurallar'dan değişir. */
function kokpitRules(c) {
  const key = `${c.id}#kokpit`;
  if (state.rules[key] === undefined) {
    state.rules[key] = null;
    invoke('kokpit_kurallari', { id: c.id }).catch((e) => T`Okunamadı: ${e}`).then((l) => { state.rules[key] = l; render(); });
  }
  const list = state.rules[key];
  const row = (f) => {
    const id = `${key}|${f.yol}`;
    const open = state.open.has(id);
    return `<button class="row more" data-more="${esc(id)}" aria-expanded="${open}"><span class="row-main"><span class="row-label">${esc(f.yol.split('/').at(-1))}</span><span class="row-desc sys-sum">${inline(f.ne_zaman)}</span></span><span class="chev">${ICON.chev}</span></button>
      ${open ? `<div class="row"><div class="md">${markdown(f.metin.replace(/^---\n[^]*?\n---\n+/, ''))}</div></div>` : ''}`;
  };
  const body = list === null ? T('<div class="empty">Yükleniyor…</div>') : Array.isArray(list) ? `<div class="card">${list.map(row).join('')}</div>` : `<div class="empty">${esc(list)}</div>`;
  return T`<div class="tab-bar" style="margin-top:28px"><span class="section-title" style="margin:0">Kural dosyaları</span><button class="btn" data-own-rules-reset title="Bu müşteriye özel kural değişikliklerini kaldırır; ortak kurallar geçerli olur.">Kuralları sıfırla</button></div><div class="note" style="margin-bottom:12px">${ICON.info}<div>Yolları <code>AGENTS.md</code> içindedir; klasörde çalışan her yapay zekâ oradan başlar ve işine uyan dosyaları okur. Değiştirmek için <button class="link" data-view="${RULES}">Ayarlar > Kurallar</button> sayfasını kullanın.</div></div>
    ${body}`;
}

/** Paketin altındaki klasörler, SE80'deki düzenle: [başlık, belge.rs'teki tip veya alt klasörler]. */
const OBJ_GROUPS = [[T('Sözlük nesneleri'), [[T('Tablolar'), 'Tablo'], [T('Yapılar'), 'Yapı'], [T('Diğer sözlük nesneleri'), 'Sözlük']]], [T('Sınıf kütüphanesi'), [[T('Sınıflar'), 'Sınıf'], [T('Interface\'ler'), 'Interface']]],
  [T('Programlar'), 'Program'], [T('Fonksiyon grupları'), 'Fonksiyon grubu'], [T('Fonksiyonlar'), 'Fonksiyon'], [T('Include\'lar'), 'Include'], [T('Mesaj sınıfları'), 'Mesaj sınıfı'], ['CDS', 'CDS'], [T('Enhancement\'lar'), 'Enhancement'], ['UI5', 'UI5'], [T('Diğer nesneler'), 'Diğer']];
const OBJ_KIND = { Sınıf: T('Sınıf'), Fonksiyon: T('Fonksiyon'), 'Fonksiyon grubu': T('Fonksiyon grubu'), Tablo: T('Tablo'), Yapı: T('Yapı'), Sözlük: T('Sözlük nesnesi'), 'Mesaj sınıfı': T('Mesaj sınıfı'), Diğer: T('Diğer') };

/** Farklı uygulamalarda aynı adlı UI5 dosyaları olur (Main.controller.js); onları paket ayırır. Grubun adı bir modülünkiyle aynı olabilir. */
const groupId = (ad) => `${ad} (grup)`;
const objId = (s) => (s.grup === 'UI5' && s.paket ? `${s.paket}/${s.ad}` : s.grup === 'Fonksiyon grubu' ? groupId(s.ad) : s.ad);

/** Belgelerdeki nesneler: { id, ad, grup, paket, kayitlar: [{ d, bolumler }] } ; kayıtlar yeniden eskiye. */
function docObjects(docs) {
  const map = new Map();
  for (const d of docs) {
    for (const s of d.nesneler) {
      const id = objId(s);
      if (!map.has(id)) map.set(id, { id, ad: s.ad, kayitlar: [] });
      const o = map.get(id);
      if (o.kayitlar.at(-1)?.d !== d) o.kayitlar.push({ d, bolumler: [] });
      o.kayitlar.at(-1).bolumler.push(s);
    }
  }
  // Arşivdeki son hâl üstte, sonra tarihe göre işler ve önceki hâller.
  for (const o of map.values()) {
    o.kayitlar.sort((a, b) => (b.d.tur === 'nesne') - (a.d.tur === 'nesne'));
    // Paketi ve tipi, bunları bilen en yeni kayıt belirler.
    const all = o.kayitlar.flatMap((k) => k.bolumler);
    o.grup = (all.find((s) => s.grup !== 'Diğer') ?? all[0]).grup;
    o.paket = all.find((s) => s.paket)?.paket ?? '';
    // Include'ları, kodunu içeren en yeni kayıttan.
    o.include = o.kayitlar.map((k) => k.bolumler.flatMap((s) => s.include)).find((l) => l.length) ?? [];
    o.ust = all.find((s) => s.ust)?.ust ?? '';
  }
  // Başlığı ne derse desin, bir programın INCLUDE ettiği veya içinde yalnızca yerel sınıf olan nesne include'dur.
  const called = new Set([...map.values()].flatMap((o) => o.include));
  for (const o of map.values()) {
    const all = o.kayitlar.flatMap((k) => k.bolumler);
    const local = !/(^|_)C[LX]_/.test(o.ad) && all.some((s) => s.sinif === false && !/test/i.test(s.baslik)) && !all.some((s) => s.sinif);
    if (o.grup === 'Sınıf' ? called.has(o.ad) || local : ['Program', 'Diğer'].includes(o.grup) && called.has(o.ad) && o.kayitlar[0].d.tur !== 'nesne') o.grup = 'Include';
  }
  return [...map.values()].sort((a, b) => byName(a.ad, b.ad));
}

/** Program > include'lar, fonksiyon grubu > modüller ve include'lar. Ortak include her programında görünür. { kids: nesne -> { modul, include }, roots } */
function docNest(objects) {
  const byId = new Map(objects.map((o) => [o.id, o]));
  const groups = new Map(objects.filter((o) => o.grup === 'Fonksiyon grubu').map((o) => [o.ad, o]));
  // Kendisi arşivde olmayan grup yalnızca başlık olarak durur.
  for (const o of objects) {
    if (o.grup === 'Fonksiyon' && o.ust && !groups.has(o.ust)) groups.set(o.ust, { id: groupId(o.ust), ad: o.ust, grup: 'Fonksiyon grubu', paket: '', include: [], sanal: true });
  }
  const all = [...objects, ...[...groups.values()].filter((g) => g.sanal)];
  const kids = new Map(all.map((o) => [o, { modul: [], include: o.include.map((n) => byId.get(n)).filter((x) => x?.grup === 'Include' && x !== o) }]));
  // LZFGF01, ZFG grubunundur; birkaç grup uyuyorsa adı en uzun olan.
  const byLength = [...groups.values()].sort((a, b) => b.ad.length - a.ad.length);
  for (const o of objects) {
    const g = o.grup === 'Fonksiyon' ? groups.get(o.ust) : o.grup === 'Include' ? byLength.find((x) => o.ad.startsWith(x.ad.replace(/[^/]+$/, 'L$&'))) : null;
    if (!g) continue;
    const list = kids.get(g)[o.grup === 'Include' ? 'include' : 'modul'];
    if (!list.includes(o)) list.push(o);
    if (g.sanal) g.paket ||= o.paket;
  }
  const below = (o) => [...kids.get(o).modul, ...kids.get(o).include];
  const owned = new Set(all.flatMap(below));
  const roots = all.filter((o) => !owned.has(o)).sort((a, b) => byName(a.ad, b.ad));
  // Birbirini çağıran include'lar kaybolmasın: hiçbir kökten ulaşılamayan da kök olur.
  const seen = new Set();
  const visit = (o) => { if (!seen.has(o)) { seen.add(o); below(o).forEach(visit); } };
  roots.forEach(visit);
  for (const o of all) if (!seen.has(o)) { roots.push(o); visit(o); }
  return { kids, roots };
}

/** Ağacın düğümleri: { key, ad, o?, adet, alt }. `o` nesnedir; klasörde ve arşivde olmayan grupta yoktur. */
function docNodes(c, objects) {
  const { kids, roots } = docNest(objects);
  const folder = (path, ad, alt, adet = alt.length) => (alt.length ? [{ key: foldKey(c, ...path), ad, adet, alt }] : []);
  const node = (o, path, up = []) => {
    const at = [...path, o.id];
    const line = [...up, o];
    const list = (l, name) => l.filter((k) => !line.includes(k)).map((k) => node(k, [...at, name], line));
    const alt = [...folder([...at, 'modul'], T('Fonksiyon modülleri'), list(kids.get(o).modul, 'modul')), ...folder([...at, 'include'], T('Include\'lar'), list(kids.get(o).include, 'include'))];
    return { key: foldKey(c, ...at), ad: o.ad, o: o.sanal ? null : o, adet: '', alt };
  };
  const reach = (n, set) => { if (n.o) set.add(n.o); n.alt.forEach((k) => reach(k, set)); return set; };
  return [...new Set(roots.map((o) => o.paket))].sort((a, b) => !a - !b || byName(a, b)).flatMap((p) => {
    const at = ['paket', p];
    const type = ([title, g]) => {
      if (!Array.isArray(g)) return folder([...at, g], title, roots.filter((o) => o.paket === p && o.grup === g).map((o) => node(o, [...at, g])));
      const alt = g.flatMap(type);
      return folder([...at, title], title, alt, alt.reduce((n, x) => n + x.adet, 0));
    };
    const alt = OBJ_GROUPS.flatMap(type);
    return folder(at, p || T('Paketi bilinmeyenler'), alt, alt.reduce((set, n) => reach(n, set), new Set()).size);
  });
}

const docDate = (t) => (t ? t.split('-').reverse().join('.') : '');

function needDocs(c) {
  if (state.docs[c.id]) return state.docs[c.id];
  state.docs[c.id] = 'okunuyor';
  call('belgeler', { id: c.id }).catch(() => []).then((l) => { state.docs[c.id] = l; if (state.docSel[c.id]?.nesne) revealObj(c, state.docSel[c.id].nesne); render(); });
  return 'okunuyor';
}

/** Belgeleri diskten yeniden okur: Claude veya başka bir program yeni dosya eklemiş olabilir. Ekran yalnızca değişiklik varsa çizilir. */
async function reloadDocs(c, manual = false) {
  if (!Array.isArray(state.docs[c.id])) return;
  const before = state.docs[c.id];
  const l = await (manual ? call : invoke)('belgeler', { id: c.id }).catch(() => null);
  if (!l || state.docs[c.id] !== before) return; // okunamadı veya bu sırada başka bir işlem yeniledi
  const old = new Set(before.map((d) => d.yol));
  const added = l.filter((d) => !old.has(d.yol)).length;
  const texts = [...state.docText.keys()].filter((k) => k.startsWith(`${c.id}|`));
  const fresh = await Promise.all(texts.map((k) => invoke('belge_oku', { id: c.id, yol: k.slice(c.id.length + 1) }).catch(() => null)));
  if (state.docs[c.id] !== before) return;
  let changed = JSON.stringify(l) !== JSON.stringify(before);
  texts.forEach((k, i) => {
    if (state.docText.get(k) && state.docText.get(k).metin !== fresh[i]) { state.docText.delete(k); changed = true; }
  });
  state.docs[c.id] = l;
  if (changed) render();
  if (manual) toast(added ? T`${added} yeni belge bulundu.` : changed ? T('Belgeler yenilendi.') : T('Belgeler güncel.'));
}

/** Belgenin metni; okunuyorsa null. */
function needDocText(c, yol) {
  const key = `${c.id}|${yol}`;
  if (state.docText.has(key)) return state.docText.get(key);
  state.docText.set(key, null);
  invoke('belge_oku', { id: c.id, yol }).catch((e) => T`Okunamadı: ${e}`).then((metin) => { state.docText.set(key, { metin, html: new Map() }); render(); });
  return null;
}

/** Aynı belge her yenilemede baştan renklendirilmesin. */
function docHtml(t, ilk = 0, son = Infinity) {
  const k = `${ilk}-${son}`;
  if (!t.html.has(k)) t.html.set(k, markdown(t.metin.replace(/\r/g, '').split('\n').slice(ilk, son).join('\n')));
  return t.html.get(k);
}

/** Kodda sabit yazılmış şifre veya anahtar izi. */
const SECRET = /(pass(word|wd)?|pwd|parola|[sş]ifre|secret|token|api_?key)\w*\b[^\n'"`]{0,30}(=|\bvalue\b|:)\s*['"`][^'"`\s]{4,}['"`]/i;

function docsTab(c) {
  const docs = needDocs(c);
  if (docs === 'okunuyor') return T('<div class="empty">Yükleniyor…</div>');
  const canRead = !isRfc(c) && c.systems.some((s) => s.credSaved);
  const newNote = T`<button class="btn" data-note-new>Not ekle</button>${canRead ? T('<button class="btn" data-archive title="Nesnelerin SAP\'deki kodunu arşive kaydeder; SAP\'de hiçbir şey değişmez">SAP\'den al</button>') : ''}<button class="btn icon" data-docs-refresh title="Belgeleri yenile" aria-label="Belgeleri yenile">${ICON.refresh}</button>`;
  if (!docs.length) {
    return T`<div class="empty">Bu müşteride henüz belge yok.<br>${isAdt(c) ? T('Claude\'un aktive ettiği her nesnenin kodu buraya kendiliğinden kaydedilir.') : T('Claude\'a bir iş bitince "kodu arşivle" derseniz dosyası burada görünür.')}<br><br><span class="docs-empty">${newNote}</span></div>`;
  }
  const objects = docObjects(docs);
  let sel = state.docSel[c.id];
  if (!(sel?.nesne ? objects.some((o) => o.id === sel.nesne) : docs.some((d) => d.yol === sel?.yol))) sel = { yol: (docs.find((d) => d.tur !== 'gecmis' && d.tur !== 'nesne') ?? docs[0]).yol };
  const query = state.docQuery[c.id];
  return T`<div class="docs">
      <div class="docs-side">
        <div class="docs-bar">${newNote}</div><div class="docs-bar"><div class="input"><input id="doc-q" type="search" value="${esc(query?.q ?? '')}" placeholder="Belge ve kodda ara" aria-label="Belge ve kodda ara" autocomplete="off" spellcheck="false"></div></div>
        <div class="docs-tree">${query?.q.trim() ? docHits(docs, objects, query, sel) : docTree(c, docs, objects, sel)}</div>
      </div>
      <div class="docs-view">${sel.nesne ? objectPage(c, docs, objects.find((o) => o.id === sel.nesne), sel.parca) : docPage(c, docs.find((d) => d.yol === sel.yol))}</div>
    </div>`;
}

const docItem = (d, sel, desc = docDate(d.tarih)) => `<button class="doc-item ${sel.yol === d.yol ? 'active' : ''}" data-doc="${esc(d.yol)}" title="${esc(d.baslik)}"><span>${esc(d.baslik)}</span>${desc ? `<small>${esc(desc)}</small>` : ''}</button>`;
/** Nesnenin bölümleri: metotlar, "tanım", "test"… Tek bölümlü nesnede boş. */
function objParts(o) {
  const name = (s) => s.baslik.match(/^\S+ - (\S+)/)?.[1] ?? s.baslik.match(/\([^,)]*,\s*([^)]*)\)/)?.[1] ?? '';
  const names = [...new Set(o.kayitlar[0].bolumler.map(name))].filter(Boolean);
  return { name, names: names.length > 1 ? names : [] };
}

function objItem(o, sel, desc = '', depth = 0) {
  const at = `style="--d:${depth}"`;
  const active = sel.nesne === o.id;
  const jobs = o.kayitlar.filter(({ d }) => d.tur === 'is').length;
  return `<button class="doc-item obj ${active && !sel.parca ? 'active' : ''}" ${at} data-obj="${esc(o.id)}" title="${esc(o.ad)}"><span class="mono">${esc(o.ad)}</span>${desc || jobs > 1 ? `<small>${esc([desc, jobs > 1 && T`${jobs} işte`].filter(Boolean).join(' · '))}</small>` : ''}</button>${active
    ? objParts(o).names.map((p) => `<button class="doc-item part ${sel.parca === p ? 'active' : ''}" ${at} data-obj="${esc(o.id)}" data-part="${esc(p)}" title="${esc(p)}"><span class="mono">${esc(p)}</span></button>`).join('') : ''}`;
}

const foldKey = (c, ...path) => [c.id, ...path].join('#');

/** Nesne sayısı azsa bütün ağaç, çoksa yalnızca paketler açık başlar. */
const docOpen = (n, depth, small) => state.docFold.get(n.key) ?? (small || !depth);
const docSmall = (objects) => objects.length <= 30;

/** Seçilen nesne ağaçta görünür olur: üstündeki klasörler ve program açılır. */
function revealObj(c, id) {
  if (!Array.isArray(state.docs[c.id])) return;
  const objects = docObjects(state.docs[c.id]);
  const paths = (n, up) => (n.o?.id === id ? [up] : n.alt.flatMap((k) => paths(k, [...up, n])));
  const all = docNodes(c, objects).flatMap((n) => paths(n, []));
  // Ortak include birkaç yerdedir; biri zaten görünüyorsa ötekiler açılmaz.
  if (all.some((l) => l.every((n, i) => docOpen(n, i, docSmall(objects))))) return;
  all[0]?.forEach((n) => state.docFold.set(n.key, true));
}

function docTree(c, docs, objects, sel) {
  const fold = (n, depth, open) => `<button class="doc-group ${depth ? '' : 'pkg'}" style="--d:${depth}" data-fold="${esc(n.key)}" aria-expanded="${open}"><span class="chev">${ICON.chev}</span><span>${esc(n.ad)}</span><small>${n.adet}</small></button>`;
  const small = docSmall(objects);
  const draw = (n, depth) => {
    if (n.o && !n.alt.length) return objItem(n.o, sel, '', depth);
    const open = docOpen(n, depth, small);
    const head = n.o ? T`<div class="doc-prog"><button class="doc-fold" style="--d:${depth}" data-fold="${esc(n.key)}" aria-expanded="${open}" aria-label="${esc(n.ad)}: alt nesneler"><span class="chev">${ICON.chev}</span></button>${objItem(n.o, sel, '', depth)}</div>` : fold(n, depth, open);
    return head + (open ? n.alt.map((k) => draw(k, depth + 1)).join('') : '');
  };
  const tree = docNodes(c, objects).map((n) => draw(n, 0)).join('');
  const group = (name, items) => {
    const n = { key: foldKey(c, 'grup', name), ad: name, adet: items.length };
    return items.length ? fold(n, 0, docOpen(n, 0)) + (docOpen(n, 0) ? items.join('') : '') : '';
  };
  const of = (tur) => docs.filter((d) => d.tur === tur);
  const topics = [...new Set(of('konu').map((d) => d.konu))].sort(byName);
  return tree
    + group(T('İşler'), of('is').map((d) => docItem(d, sel, [docDate(d.tarih), d.modul].filter(Boolean).join(' · '))))
    + group(T('Notlar'), of('not').map((d) => docItem(d, sel)))
    + topics.map((k) => group(k ? T`Konu: ${k}` : T('Diğer belgeler'), of('konu').filter((d) => d.konu === k).map((d) => docItem(d, sel)))).join('')
    + group(T('Uygulamalar'), of('uygulama').map((d) => docItem(d, sel)));
}

function docHits(docs, objects, { q, hits }, sel) {
  const words = fold(q).split(/\s+/).filter(Boolean);
  const objs = objects.filter((o) => words.every((w) => fold(`${o.ad} ${o.paket}`).includes(w)));
  const list = (hits ?? []).map((h) => [docs.find((d) => d.yol === h.yol), h]).filter(([d]) => d);
  if (hits && !objs.length && !list.length) return `<div class="docs-none">${q.trim().length < 2 ? T('En az iki harf yazın.') : T('Sonuç yok.')}</div>`;
  return (objs.length ? T`<div class="doc-group"><span>Nesneler</span><small>${objs.length}</small></div>${objs.map((o) => objItem(o, sel, o.paket)).join('')}` : '')
    + (hits ? (list.length ? T`<div class="doc-group"><span>Belgeler</span><small>${list.length}</small></div>${list.map(([d, h]) => docItem(d, sel, h.adet ? T`${h.adet} satır · ${h.metin}` : docDate(d.tarih))).join('')}` : '') : T('<div class="docs-none">Aranıyor…</div>'));
}

const secretNote = (html) => (html ? T`<div class="note warn" style="margin-bottom:12px">${ICON.err}<div>Bu kodda sabit yazılmış bir şifre veya anahtar olabilir. Paylaşmadan önce kontrol edin.</div></div>` : '');

function docPage(c, d) {
  const t = needDocText(c, d.yol);
  return T`<div class="docs-head"><span class="row-desc mono grow">${esc(d.yol)}</span>
      ${d.tur === 'not' ? T`<button class="btn small" data-note-edit="${esc(d.yol)}" ${t ? '' : 'disabled'}>${ICON.edit} Düzenle</button>` : ''}
      <button class="btn small" data-doc-show="${esc(d.yol)}">Klasörde göster</button></div>
    ${d.nesneler.length ? `<div class="docs-objs">${[...new Map(d.nesneler.map((s) => [objId(s), s.ad]))].map(([id, ad]) => `<button class="chip" data-obj="${esc(id)}">${esc(ad)}</button>`).join('')}</div>` : ''}
    ${t ? `${secretNote(SECRET.test(t.metin))}<div class="md">${docHtml(t)}</div>` : T('<div class="empty">Yükleniyor…</div>')}`;
}

/** Nesne sayfası: en son işteki kod açık, eskileri istenince. */
function objectPage(c, docs, o, parca) {
  const last = o.kayitlar[0].d;
  const jobs = o.kayitlar.filter(({ d }) => d.tur === 'is').length;
  const part = objParts(o);
  const label = (d) => [{ nesne: T('Son kayıt'), gecmis: T('Önceki hâl') }[d.tur], [docDate(d.tarih), d.saat].filter(Boolean).join(' '), d.sistem, d.tur === 'nesne' || d.tur === 'gecmis' ? d.is || d.request : d.baslik].filter(Boolean).join(' · ');
  const notes = docs.filter((d) => d.tur === 'not' && fold(d.baslik).includes(fold(o.ad)));
  return T`<div class="docs-head"><div class="grow"><h2 class="mono">${esc(o.ad)}${parca ? ` <small>${esc(parca)}</small>` : ''}</h2><div class="row-desc">${esc([o.paket, OBJ_KIND[o.grup] ?? o.grup, jobs && T`${jobs} işte geçiyor`].filter(Boolean).join(' · '))}</div></div>
      ${last.tur === 'nesne' ? T`<button class="btn small" data-doc-show="${esc(last.yol)}">Klasörde göster</button>` : ''}
      <button class="btn small" data-note-new="${esc(o.ad)}">Not ekle</button></div>
    <div class="note" style="margin-bottom:12px">${ICON.info}<div>Arşivlendiği günkü kod; SAP'deki güncel hâli farklı olabilir.</div></div>
    ${notes.length ? `<div class="docs-objs">${notes.map((d) => T`<button class="chip" data-doc="${esc(d.yol)}">Not: ${esc(d.baslik)}</button>`).join('')}</div>` : ''}
    ${o.kayitlar.map(({ d, bolumler: all }) => ({ d, bolumler: parca ? all.filter((s) => part.name(s) === parca) : all })).filter((k) => k.bolumler.length).map(({ d, bolumler }, n) => {
    const key = `${c.id}#kayit#${o.id}#${d.yol}`;
    const open = state.open.has(key) !== (n === 0); // ilki açık gelir; tıklama tersine çevirir
    const t = open ? needDocText(c, d.yol) : null;
    const body = () => `${secretNote(SECRET.test(t.metin.split('\n').filter((_, i) => bolumler.some((s) => i >= s.ilk && i < s.son)).join('\n')))}<div class="md">${bolumler.map((s) => docHtml(t, s.ilk, s.son)).join('')}</div>`;
    return `<div class="docs-rec"><button class="doc-group" data-more="${esc(key)}" aria-expanded="${open}"><span class="chev">${ICON.chev}</span><span>${esc(label(d))}</span></button>${d.tur === 'nesne' || d.tur === 'gecmis' ? '' : T`<button class="link" data-doc="${esc(d.yol)}">İşi aç</button>`}</div>
      ${!open ? '' : t ? body() : T('<div class="empty">Yükleniyor…</div>')}`;
  }).join('')}`;
}

/** Paket alınırken seçili gelen tipler: yalnızca kod. */
const CODE_TYPES = new Set(['PROG', 'INCL', 'CLAS', 'INTF', 'FUGR', 'FUGR/FF', 'FUGR/I', 'DDLS', 'DCLS', 'DDLX', 'BDEF', 'SRVD']);

/** "SAP'den al": ada, pakete veya request'e göre nesne arar, seçilenleri arşive kaydeder. Include, ana programıyla birlikte gelir. */
async function archiveDialog(c) {
  const systems = c.systems.filter((x) => x.credSaved);
  let s = systems[0];
  if (systems.length > 1) {
    s = await new Promise((resolve) => {
      openDialog(T`<div class="dialog-body"><h2>Hangi sistemden?</h2><div class="sys-list short">${systems.map((x) => `<button class="sys-item" data-from="${esc(x.name)}"><span class="grow">${esc(x.name)}</span>${x.live ? T('<span class="badge">Canlı</span>') : ''}<span class="mono">${esc(x.client)}</span></button>`).join('')}</div></div>
        <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button></div>`, (d, close) => {
        d.addEventListener('click', (e) => {
          const b = e.target.closest('[data-from]');
          if (b) { close(); resolve(systems.find((x) => x.name === b.dataset.from)); } else if (e.target.closest('[data-no]')) { close(); resolve(null); }
        });
        d.querySelector('.sys-item').focus();
      });
    });
  }
  if (!s || !(await approveRetry(s)) || !(await approveLive(c, s, T('Kasadaki şifreyle giriş yapılır ve nesnelerin kodu okunur; hiçbir şey değiştirilmez.')))) return;
  openDialog(T`<form>
      <div class="dialog-body">
        <h2>SAP'den arşive al</h2>
        <p>${esc(c.id)} · ${esc(s.name)}. Nesnelerin SAP'deki aktif kodu <code class="mono">docs\\nesne</code> altına kaydedilir. Include ana programıyla, program include'larıyla birlikte gelir. SAP'de hiçbir şey değişmez.</p>
        <div class="docs-bar"><div class="input"><input id="ar-q" placeholder="Nesne adı (ZPP_R*), paket veya request" aria-label="Nesne adı, paket veya request" autocomplete="off" spellcheck="false"></div><button type="submit" class="btn" id="ar-find">Ara</button></div>
        <div id="ar-list"></div>
        <div class="error"></div>
      </div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="button" class="btn accent" id="ar-save" disabled>Arşive al</button></div>
    </form>`, (d, close) => {
    const el = (q) => d.querySelector(q);
    const err = (m) => { el('.error').textContent = m; };
    let found = [];
    let query = '';
    let pending = null; // ana program sorulurken bekleyen seçim
    const picked = () => [...d.querySelectorAll('[data-pick]:checked')].map((x) => found[Number(x.dataset.pick)]);
    const count = () => { const n = picked().length; el('#ar-save').disabled = !n; el('#ar-save').textContent = n ? T`${n} nesneyi arşive al` : T('Arşive al'); };
    const busy = (on, text = '') => { d.querySelectorAll('button:not([data-no]), input').forEach((x) => { x.disabled = on; }); el('#ar-find').textContent = on && text === T('Aranıyor…') ? text : T('Ara'); if (on && text !== T('Aranıyor…')) el('#ar-save').textContent = text; };
    const failed = (x) => { err(String(x)); loadCustomers().catch(() => {}); };
    el('[data-no]').onclick = close;
    el('#ar-q').focus();
    d.addEventListener('change', (e) => {
      if (e.target.id === 'ar-all') d.querySelectorAll('[data-pick]').forEach((x) => { x.checked = e.target.checked; });
      if (!pending) count();
    });
    el('form').onsubmit = async (e) => {
      e.preventDefault();
      query = el('#ar-q').value.trim().toUpperCase();
      if (!query || el('#ar-find').disabled) return;
      err('');
      pending = null;
      busy(true, T('Aranıyor…'));
      try {
        const r = await invoke('arsiv_ara', { id: c.id, sistem: s.name, onay: s.live, metin: query });
        found = r.nesneler;
        // Request'in nesneleri ve paketin kodları seçili gelir; ada göre aramada kullanıcı seçer.
        const on = /^[A-Z0-9]{3}K\w{6}$/.test(query) ? 'checked' : '';
        const mark = (o) => on || (r.paket && CODE_TYPES.has(o.type) ? 'checked' : '');
        el('#ar-list').innerHTML = found.length ? T`<label class="sys-item"><input type="checkbox" id="ar-all" ${on}><span class="grow">Hepsini seç (${found.length})</span></label>
          <div class="sys-list short">${found.map((o, i) => `<label class="sys-item"><input type="checkbox" data-pick="${i}" ${mark(o)}><span class="grow">${esc(o.name)}<small>${esc(o.description)}</small></span><span class="mono">${esc(o.type)}</span></label>`).join('')}</div>${r.kesildi ? T`<p>Yalnızca ilk ${found.length} nesne listelendi; adı daraltın.</p>` : ''}` : T('<div class="docs-none">Arşivlenebilecek nesne bulunamadı.</div>');
      } catch (x) { failed(x); }
      busy(false);
      count();
    };
    el('#ar-save').onclick = async () => {
      const list = pending?.list ?? picked();
      err('');
      busy(true, T('Kaydediliyor…'));
      try {
        const main = pending ?? { list, ...(list.some((o) => o.type === 'INCL' || o.type === 'FUGR/I') ? await invoke('arsiv_ana_program', { id: c.id, sistem: s.name, onay: s.live, nesneler: list }) : { ekle: [], sor: [], yok: [] }) };
        const programs = [...new Map(main.sor.flatMap((x) => x.programlar).map((o) => [`${o.type}:${o.name}`, o])).values()];
        if (!pending && programs.length) {
          pending = main;
          el('#ar-list').innerHTML = T`<p>Bazı include'lar birden çok programda kullanılıyor. Hangileri de alınsın?</p>
            <div class="sys-list short">${programs.map((o, i) => `<label class="sys-item"><input type="checkbox" data-main="${i}"><span class="grow">${esc(o.name)}<small>${esc(main.sor.filter((x) => x.programlar.some((y) => y.name === o.name)).map((x) => x.ad).join(', '))}</small></span></label>`).join('')}</div>`;
          busy(false);
          el('#ar-save').textContent = T('Devam');
          return;
        }
        const ana = [...main.ekle, ...[...d.querySelectorAll('[data-main]:checked')].map((x) => programs[Number(x.dataset.main)])];
        const { sonuc } = await invoke('arsiv_kaydet', { id: c.id, sistem: s.name, onay: s.live, nesneler: list, ana, request: query });
        const more = sonuc.filter((x) => x.related && x.status !== 'error').length;
        const bad = sonuc.filter((x) => x.status === 'error');
        const same = sonuc.filter((x) => x.status === 'same').length;
        const ok = sonuc.length - bad.length;
        close();
        if (ok) toast(T`${c.id}: ${ok} nesne arşivde${more ? T`, ${more} tanesi bağlı program, include veya modül` : ''}${same ? T`, ${same} tanesi zaten günceldi` : ''}.`);
        if (main.yok.length) toast(T`Size ait ana programı bulunamayan include: ${main.yok.slice(0, 5).join(', ')}${main.yok.length > 5 ? T` ve ${main.yok.length - 5} nesne daha` : ''}`);
        if (bad.length) toast(T`Alınamayan: ${bad.map((x) => `${x.name} (${TR(x.error)})`).slice(0, 5).join(', ')}${bad.length > 5 ? T` ve ${bad.length - 5} nesne daha` : ''}`, 'err');
        delete state.docs[c.id];
        state.docText.clear();
        const first = sonuc.find((x) => x.status !== 'error');
        if (first) state.docSel[c.id] = { nesne: first.type === 'FUGR' ? groupId(first.name) : first.name };
        delete state.docQuery[c.id];
        render();
      } catch (x) {
        failed(x);
        busy(false);
        if (pending) el('#ar-save').textContent = T('Devam'); else count();
      }
    };
  });
}

let docTimer;
function searchDocs(id, q) {
  clearTimeout(docTimer);
  const mine = { q, hits: q.trim().length < 2 ? [] : null };
  state.docQuery[id] = mine;
  render();
  if (mine.hits) return;
  docTimer = setTimeout(async () => {
    const hits = await call('belge_ara', { id, metin: q }).catch(() => []);
    if (state.docQuery[id] !== mine) return; // bu sırada başka bir şey yazıldı
    mine.hits = hits;
    render();
  }, 250);
}

/** Not penceresi: `yol` varsa düzenler, yoksa yeni not. */
function noteDialog(c, yol = '', baslik = '') {
  const eski = yol ? state.docText.get(`${c.id}|${yol}`).metin : '';
  const [, title, rest] = eski.match(/^# (.*)\r?\n([\s\S]*)$/) ?? [null, state.docs[c.id].find?.((d) => d.yol === yol)?.baslik ?? baslik, eski];
  formDialog(T`<h2>${esc(c.id)} · ${yol ? T('Notu düzenle') : T('Yeni not')}</h2>
    ${formField(T('Başlık'), 'nt-title', title.trim())}<textarea class="rules" id="nt-text" spellcheck="false" aria-label="Not"></textarea>
    <p>Markdown kullanabilirsiniz. Şifre yazmayın: not, müşteri klasöründe düz metin olarak durur.</p>`,
  async (el) => {
    const r = await invoke('not_kaydet', { id: c.id, yol, eski, baslik: el('nt-title').value, metin: el('nt-text').value });
    return () => {
      delete state.docs[c.id];
      state.docText.delete(`${c.id}|${r}`);
      state.docSel[c.id] = { yol: r };
      delete state.docQuery[c.id];
      toast(T`Not kaydedildi: ${r}`);
      render();
    };
  });
  $('#nt-text').value = rest.trim();
  $('#nt-text').closest('.dialog').classList.add('wide');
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

function confirmDialog({ title, text, extra = '', wide = false, ok = T('Onayla'), no = T('Vazgeç'), danger = false, single = false }) {
  return new Promise((resolve) => {
    openDialog(T`
      <div class="dialog-body"><h2>${esc(title)}</h2><p>${text}</p>${extra}</div>
      <div class="dialog-foot"><button class="btn" data-no>${esc(no)}</button><button class="btn accent ${danger ? 'danger' : ''}" data-yes>${esc(ok)}</button></div>`,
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
  openDialog(T`
    <form id="pw-form">
      <div class="dialog-body">
        <h2>${s.credSaved ? T('Şifreyi değiştir') : T('Şifre gir')}</h2>
        <p>${esc(c.id)} · ${esc(s.name)} (${esc(hostOf(s.url))}). Şifre Windows kasasına kaydedilir; hiçbir dosyaya yazılmaz.</p>
        <label class="field"><span>Kullanıcı${s.userLocked ? T(' (.mcp.json içinde --user ile sabit)') : ''}</span><div class="input"><input id="pw-user" value="${esc(s.user)}" ${s.userLocked ? 'readonly' : ''} autocomplete="off" spellcheck="false"></div></label>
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
      if (!user || !pass.value) { d.querySelector('#pw-err').textContent = T('Kullanıcı ve şifre gerekli.'); return; }
      try {
        await invoke('sifre_kaydet', { id: c.id, sistem: s.name, kullanici: user, sifre: pass.value });
        pass.value = '';
        close();
        toast(T`${c.id} · ${s.name}: şifre Windows kasasına kaydedildi. Açık Claude oturumlarını yeniden başlatın.`);
        infoTried.clear();
        loadCustomers().then(() => checkAndRead(c.id)).catch(() => {});
      } catch (err) {
        d.querySelector('#pw-err').textContent = String(err);
      }
    };
  });
}

// ---------- Sistem ekleme ----------

const ROLES = { Dev: T('Geliştirme'), Test: 'Test', Prod: T('Canlı') };

/** Client kutusunda önerilenler; başka bir değer de yazılabilir. */
const CLIENTS = ['100', '200', '300', '400', '500', '600', '700', '800'];
const clientInput = (id, value) => `<input id="${id}" value="${esc(value)}" list="${id}-list" maxlength="3" inputmode="numeric" autocomplete="off" spellcheck="false">
  <datalist id="${id}-list">${CLIENTS.map((x) => `<option value="${x}">`).join('')}</datalist>`;

/** SAP oturum dili. Sistemden okunan yüklü diller biliniyorsa yalnızca onlar önerilir. */
const SAP_LANGS = ['TR', 'EN', 'DE', 'FR', 'ES', 'IT', 'NL', 'PL', 'RO', 'BG', 'RU', 'AR'];
function langSelect(id, value, known) {
  const list = [...new Set([value, ...(known?.length ? known : SAP_LANGS)])];
  return `<select id="${id}">${list.map((x) => `<option value="${esc(x)}" ${x === value ? 'selected' : ''}>${esc(x || '—')}</option>`).join('')}</select>`;
}

function clientDialog(c, s) {
  openDialog(T`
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
        const uyari = await invoke('client_degistir', { id: c.id, sistem: s.name, client: inp.value.trim() });
        close();
        toast(T`${c.id} · ${s.name}: client ${inp.value.trim()}. Açık Claude oturumlarını yeniden başlatın.`);
        if (uyari) toast(TR(uyari), 'err');
        await loadCustomers();
      } catch (x) { d.querySelector('#cl-err').textContent = String(x); }
    };
  });
}

// ---------- Deneme, paylaşma, kurallar, Public Cloud ----------

/** SAP son girişi reddettiyse yeniden denemeden önce sorar. */
async function approveRetry(s) {
  return !s.girisRed || confirmDialog({
    title: T('Yeniden denensin mi?'),
    text: T('SAP bu şifreyi son denemede reddetti. Şifreyi değiştirmediyseniz yeni denemeler SAP hesabını kilitleyebilir.'), ok: T('Yine de dene'), danger: true,
  });
}

const infoBusy = new Map(); // 'id|sistem' -> süren okuma
const infoTried = new Set(); // bu oturumda kendiliğinden denenenler

/** Sistem özelliklerini SAP'den okur; Kokpit bunları müşterinin kurallarına yazar. */
function readInfo(c, s) {
  const key = `${c.id}|${s.name}`;
  if (!infoBusy.has(key)) {
    infoBusy.set(key, (async () => {
      try {
        const r = await invoke('sistem_bilgisi_oku', { id: c.id, sistem: s.name, onay: s.live });
        toast(T`${c.id} · ${s.name}: sistem bilgileri okundu${r.dosya ? T`, ${r.dosya} kurallarına yazıldı` : T('; kurallar güncel')}.`);
      } catch (e) {
        toast(T`${c.id} · ${s.name}: sistem bilgileri okunamadı. ${e}`, 'err');
      }
      infoBusy.delete(key);
      state.rules = {};
      await loadCustomers().catch(() => {});
    })());
    render();
  }
  return infoBusy.get(key);
}

/** İlk bağlantı: bilgisi olmayan, ulaşılabilen sistemler bir kez okunur. Canlı sistem ve reddedilmiş şifre denenmez. */
async function autoRead({ id }) {
  const c = state.customers.find((x) => x.id === id);
  await Promise.all((c?.systems ?? []).map((s) => {
    const key = `${id}|${s.name}`;
    if (infoBusy.has(key)) return infoBusy.get(key);
    const once = `${key}|${s.url}|${s.client}`;
    if (s.live || !s.credSaved || s.bilgi || s.girisRed || infoTried.has(once) || !state.statuses[id]?.systems[s.name]?.ok) return null;
    infoTried.add(once);
    return readInfo(c, s);
  }));
}

/** Yeni şifre veya sistemden sonra: durumu yeniler, bilgisi eksikse okur. */
async function checkAndRead(id) {
  const c = state.customers.find((x) => x.id === id);
  if (!c) return;
  await checkOne(c);
  await autoRead(c);
}

async function testConnection(c, s, button) {
  if (!(await approveRetry(s))) return;
  if (!(await approveLive(c, s, T('Kasadaki kullanıcı ve şifreyle bir kez giriş denenir; giriş başarılıysa sistem bilgileri okunur.')))) return;
  button.disabled = true;
  button.textContent = T('Deneniyor…');
  try {
    const r = await call('baglanti_dene', { id: c.id, sistem: s.name, onay: s.live });
    if (r.ok) readInfo(c, s);
    await confirmDialog({ title: r.ok ? T('Bağlantı çalışıyor') : T('Bağlantı kurulamadı'), text: `<b>${esc(c.id)} · ${esc(s.name)}</b><br>${esc(r.mesaj)}`, ok: T('Tamam'), single: true });
  } catch {}
  await loadCustomers();
}

const guiBusy = new Set();

/** Sistemi SAP GUI'de açar; gerekirse onay veya SAP Logon kaydı sorar. */
async function openGui(c, s) {
  const key = `${c.id}|${s.name}`;
  if (guiBusy.has(key)) return;
  // Yalnızca SAP GUI açılırken meşgul görünür; soru penceresi kapatılırsa düğme takılı kalmaz.
  const run = async (args) => {
    guiBusy.add(key);
    render();
    const hint = setTimeout(() => toast(T('SAP GUI izin penceresi gösteriyorsa Tamam\'a basın; Kokpit giriş ekranını onunla doldurur.')), 3000);
    try { return await call('sap_gui_ac', { id: c.id, sistem: s.name, ...args }); } finally { clearTimeout(hint); guiBusy.delete(key); render(); }
  };
  let onay = false;
  let kayit = null;
  let yeniden = false;
  try {
    for (;;) {
      const r = await run({ onay, kayit, yeniden });
      if (r.durum === 'onay' && !onay) {
        if (!(await confirmDialog({ title: T('Canlı sistem açılsın mı?'), text: T`<b>${esc(c.id)} · ${esc(s.name)}</b> SAP GUI'de kendi kullanıcınızla açılacak.${r.mesaj ? `<br>${esc(r.mesaj)}` : ''}`, ok: T('SAP GUI\'de aç'), danger: true }))) break;
        onay = true;
      } else if (r.durum === 'sec') {
        kayit = await pickGui(c, s, r.adaylar);
        if (!kayit) break;
      } else if (r.durum === 'kapali') {
        yeniden = await confirmDialog({ title: T('Girişi siz tamamlayın'), text: `<b>${esc(c.id)} · ${esc(s.name)}</b><br>${esc(r.mesaj)}`, ok: T('Yeniden dene') });
        if (!yeniden) break;
      } else {
        if (r.durum === 'giris') toast(r.mesaj);
        else await confirmDialog({ title: r.durum === 'red' ? T('Giriş yapılamadı') : T('Girişi siz tamamlayın'), text: `<b>${esc(c.id)} · ${esc(s.name)}</b><br>${esc(r.mesaj)}`, ok: T('Tamam'), single: true });
        break;
      }
    }
  } catch {}
  await loadCustomers();
}

/** SAP Logon kaydını seçtirir; seçilen kaydın kimliğini, vazgeçilirse null döndürür. */
function pickGui(c, s, list) {
  return new Promise((resolve) => {
    openDialog(T`<div class="dialog-body"><h2>SAP Logon'daki hangi kayıt?</h2><p>${esc(c.id)} · ${esc(s.name)} (${esc(hostOf(s.url))}). Adresinden kesin bulunamadı. Şifreniz seçtiğiniz sisteme gönderilir; seçiminiz hatırlanır.</p>
      <div class="input"><input id="gui-q" placeholder="Sistem adı veya SID ara" autocomplete="off" spellcheck="false"></div><div class="sys-list short" id="gui-list"></div></div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button></div>`, (d, close) => {
      const q = d.querySelector('#gui-q');
      const draw = () => {
        const f = fold(q.value.trim());
        d.querySelector('#gui-list').innerHTML = list.filter((g) => fold(`${g.grup} ${g.ad} ${g.sid} ${g.host}`).includes(f))
          .map((g) => `<button class="sys-item" data-kayit="${esc(g.kimlik)}"><span class="grow">${esc(g.ad)}<small>${esc(g.host)}</small></span><span class="mono">${esc(g.sid)}</span></button>`).join('') || T('<div class="empty">Sonuç yok.</div>');
      };
      draw();
      q.addEventListener('input', draw);
      q.focus();
      d.addEventListener('keydown', (e) => { if (e.key === 'Escape') resolve(null); });
      d.addEventListener('click', (e) => {
        const b = e.target.closest('[data-kayit]');
        if (b) { resolve(b.dataset.kayit); close(); } else if (e.target.closest('[data-no]')) { resolve(null); close(); }
      });
    });
  });
}

async function updateVsp(button) {
  button.disabled = true;
  button.textContent = T('İndiriliyor…');
  try {
    const done = await call('vsp_guncelle');
    toast(T`vsp güncellendi: ${done.join(', ')}. Açık Claude oturumlarını yeniden başlatın.`);
  } catch {}
  loadVsp();
}

async function shareCustomer(c) {
  const ok = await confirmDialog({
    title: T`${c.id} paylaşılsın mı?`,
    text: T('Bağlantı adresleri, client, paketler, renk ve <b>CLAUDE.md kuralları</b> İndirilenler klasörüne bir dosya olarak yazılır. Kullanıcı adı ve şifre alanları yazılmaz; ama kuralların içine elle yazdığınız bilgiler dosyaya girer. Dosyayı yalnızca bu müşteride çalışan kişilerle paylaşın.'),
    ok: T('Dosyayı oluştur'),
  });
  if (!ok) return;
  try { toast(T`${await call('musteri_aktar', { id: c.id })} oluşturuldu. Karşı taraf "Sistem ekle" → "Dosyadan al" ile ekler.`); } catch {}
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
    formDialog(T`
      <h2>${esc(o.ad)} eklensin mi?</h2>
      <p>${o.sistemler.map(esc).join('<br>')}</p>
      <p>Bütün bağlantılar <b>salt okunur</b> eklenir. Şifreleri sonra kartlardaki <b>Şifre gir</b> ile girersiniz.</p>
      ${formField(T('SAP kullanıcınız'), 'im-user', '')}
      ${o.kurallar ? T`<div class="note warn" style="margin-bottom:8px">${ICON.err}<div>Aşağıdaki kurallar Claude'a talimat olarak verilir. Dosyayı güvendiğiniz birinden aldığınızdan emin olun ve okuyun.</div></div><pre class="diff" style="white-space:pre-wrap;padding:8px 12px;max-height:30vh">${esc(o.kurallar)}</pre>` : ''}`,
    async (el) => {
      const id = await invoke('musteri_al', { metin, kullanici: el('im-user').value.trim() });
      return () => afterChange({ id }, T`${id} eklendi.`);
    });
  };
  inp.click();
}

function rulesDialog(c) {
  const old = state.rules[c.id];
  formDialog(T`<h2>${esc(c.id)} · CLAUDE.md</h2><textarea class="rules" id="ru-text" spellcheck="false"></textarea><p>Yeni açılan Claude oturumlarında geçerli olur. Önceki hali Yedekler sekmesine alınır.</p>`,
  async (el) => {
    const yeni = el('ru-text').value;
    await invoke('kural_kaydet', { id: c.id, eski: old, yeni });
    return async () => {
      toast(T`${c.id}: talimatlar kaydedildi.`);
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
  formDialog(T`<h2>Haftalık uyarı sınırı</h2><p>${esc(c.id)}, haftalık hakkın bu kadarını geçince Kokpit bildirim gönderir. Kullanımı durdurmaz. Boş bırakırsanız sınır kalkar.</p>${formField(T('Haftalık hakkın yüzdesi (1-100)'), 'li-val', customerLimit(c.id) || '')}`,
  async (el) => {
    const v = el('li-val').value.trim();
    if (v && !(/^\d+$/.test(v) && Number(v) >= 1 && Number(v) <= 100)) throw T('1 ile 100 arasında bir tam sayı yazın.');
    await invoke('sinir_kaydet', { id: c.id, yuzde: v ? Number(v) : null });
    await loadSettings();
    return async () => { toast(v ? T`${c.id}: sınır %${v}.` : T`${c.id}: sınır kaldırıldı.`); checkAlerts(); render(); };
  });
}

function editCloudDialog(c) {
  const x = c.cloud;
  formDialog(T`
    <h2>ADT MCP sunucusunu düzenle</h2><p>${esc(c.id)}</p>
    <div class="form-2">${formField(T('Destination'), 'ed-dest', x.destination)}${formField(T('Port'), 'ed-port', x.port)}</div>
    ${formField(T('Yazılabilir paketler'), 'ed-pkg', x.packages.split(',').join(', '))}
    <p>Paketler yalnızca yazmayı sınırlar. Port değişirse <b>claude mcp add</b> komutunu yeni portla yeniden çalıştırmanız gerekir. Yeni bir destination önce VS Code'da <b>ABAP: New Destination</b> ile oluşturulmalı.</p>`,
  async (el) => {
    const port = Number(el('ed-port').value.trim());
    if (!Number.isInteger(port) || port < 1 || port > 65535) throw T('Port geçersiz.');
    await invoke('cloud_duzenle', { id: c.id, bilgi: { port, destination: el('ed-dest').value.trim(), paketler: el('ed-pkg').value.split(/[\s,;]+/).filter(Boolean) } });
    return () => afterChange({ id: c.id }, T`${c.id} kaydedildi (yedek alındı).`);
  });
}

async function checkCloud(c) {
  try {
    const list = await call('cloud_denetle', { id: c.id });
    await confirmDialog({
      title: list.length ? T('Düzeltilmesi gerekenler') : T('Kayıtlar doğru'),
      text: list.length
        ? T`${list.map((x) => `• ${esc(TR(x))}`).join('<br>')}<br><br>Düzeltmek için müşteri klasöründe terminalde <b>claude mcp add</b> komutunu VS Code'daki güncel token ile yeniden çalıştırın.`
        : T('Claude Code kayıtlarındaki port ve token, VS Code ile aynı.'),
      ok: T('Tamam'), single: true,
    });
  } catch {}
}

// ---------- Bağlantı ve müşteri: düzenleme, silme ----------

/** Değişiklikten sonra listeyi yeniler, müşterinin sayfasını açar ve erişimi yeniden kontrol eder. */
async function afterChange(r, message) {
  if (r.uyari) toast(T`${message} Ancak: ${r.uyari}`, 'err');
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
function formDialog(html, save, focus = 'input', okText = T('Kaydet')) {
  openDialog(T`
    <form>
      <div class="dialog-body scroll">${html}<div class="error"></div></div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent">${okText}</button></div>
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
      ok.textContent = T('Kaydediliyor…');
      d.querySelector('.error').textContent = '';
      try {
        const done = await save((id) => d.querySelector('#' + id));
        close();
        await done();
      } catch (x) {
        d.querySelector('.error').textContent = String(x);
        ok.disabled = false;
        ok.textContent = okText;
      }
    };
  });
}

const formField = (label, id, value) => `<label class="field"><span>${label}</span><div class="input"><input id="${id}" value="${esc(value)}" autocomplete="off" spellcheck="false"></div></label>`;

/** Adresteki porttan SAP örnek numarası (44310 -> 10); bilinmiyorsa 00. */
const instanceOf = (url) => hostOf(url).match(/:(?:443|80)(\d\d)$/)?.[1] ?? '00';

function editSystemDialog(c, s, server = false) {
  const adt = s.launcher === 'sap-adt'; // adı ve SID'si config.json ile AGENTS.md'de sabittir
  const rfc = s.launcher === 'rfc';
  formDialog(T`
    <h2>Bağlantıyı düzenle</h2>
    <p>${esc(c.id)} · ${esc(s.name)}</p>
    ${adt ? '' : formField(T('Bağlantı adı'), 'es-name', s.name)}
    ${formField(s.live || rfc ? T('Sunucu') : T('Sunucu (yalnızca IP veya ad yazarsanız port aranır)'), 'es-url', s.url)}
    <div class="${adt ? 'form-2' : 'form-3'}">${adt ? '' : formField(T('SID (boş olabilir)'), 'es-sid', s.sid)}<label class="field"><span>Client</span><div class="input">${clientInput('es-client', s.client)}</div></label>
      <label class="field"><span>Oturum dili</span><div class="input">${langSelect('es-lang', s.dil, s.bilgi?.diller)}</div></label></div>
    <p>Kullanıcı ve şifre, karttaki <b>${s.credSaved ? T('Şifreyi değiştir') : T('Şifre gir')}</b> butonuyla değişir.${adt || rfc ? '' : T(' SID doluysa Claude yalnızca o sisteme bağlanır.')}</p>
    ${s.readOnly ? '' : T`<div class="note warn">${ICON.err}<div>Bu bağlantıda yazma izni açık. Adresi veya client'ı değiştirirseniz izin yeni sistemde de geçerli olur.</div></div>`}`,
  async (el) => {
    const ad = adt ? s.name : el('es-name').value.trim();
    let url = el('es-url').value.trim();
    let note = '';
    if (!url.includes('://')) {
      if (rfc) throw T('ADT\'siz sistemde port aranmaz. Adresi http://sunucu:8000 biçiminde yazın.');
      if (s.live) throw T('Canlı sistemde port aranmaz. Adresi https://sunucu:port biçiminde yazın.');
      const a = await invoke('adres_bul', { sunucu: url, instance: instanceOf(s.url) });
      url = a.url;
      note = a.bulundu ? T` Adres bulundu: ${url}.` : T` Sunucuya şu an ulaşılamadı (VPN kapalı olabilir); tahmini adres yazıldı: ${url}.`;
    }
    const r = await invoke('sistem_duzenle', { id: c.id, sistem: s.name, bilgi: { ad, url, client: el('es-client').value.trim(), sid: adt ? s.sid : el('es-sid').value.trim(), dil: el('es-lang').value } });
    return () => afterChange(r, T`${c.id} · ${ad} kaydedildi.${note} Açık Claude oturumlarını yeniden başlatın.`);
  }, server ? '#es-url' : 'input');
}

async function deleteSystem(c, s) {
  const ok = await confirmDialog({
    title: T('Bağlantı silinsin mi?'),
    text: T`<b>${esc(c.id)} · ${esc(s.name)}</b> (${esc(hostOf(s.url))}, client ${esc(s.client || '—')}) Kokpit'ten kaldırılacak${s.credSaved ? T(' ve kasadaki şifresi silinecek') : ''}. SAP sistemine dokunulmaz. Ayarlar <b>Yedekler</b> sekmesinden geri yüklenebilir${s.credSaved ? T(', şifreyi yeniden girmeniz gerekir') : ''}.`,
    ok: T('Bağlantıyı sil'), danger: true,
  });
  if (!ok) return;
  try { await afterChange(await call('sistem_sil', { id: c.id, sistem: s.name }), T`${c.id} · ${s.name} silindi.`); } catch {}
}

function editCustomerDialog(c) {
  formDialog(T`
    <h2>Müşteriyi düzenle</h2>
    ${formField(T('Müşteri adı'), 'ec-name', c.id)}
    <p>Ad değişirse klasörün adı da değişir; ayarlar, yedekler ve şifreler yeni ada taşınır. Önce bu müşterinin VS Code penceresini ve Claude oturumlarını kapatın. Eski Claude sohbetleri yeni klasörde listelenmez.</p>
    ${c.cloud ? T`<div class="note warn">${ICON.err}<div>Bu bir Public Cloud müşterisi. Adını değiştirirseniz <b>claude mcp add</b> komutunu yeni klasörde yeniden çalıştırmanız gerekir.</div></div>` : ''}`,
  async (el) => {
    const r = await invoke('musteri_duzenle', { id: c.id, bilgi: { ad: el('ec-name').value.trim() } });
    if (r.id !== c.id) { loadUsage(); loadSettings(); }
    return () => afterChange(r, T`${r.id} kaydedildi.`);
  });
}

async function deleteCustomer(c) {
  const saved = c.systems.filter((s) => s.credSaved).length;
  const ok = await confirmDialog({
    title: T`${c.id} silinsin mi?`,
    text: T`<b>${esc(c.id)}</b> klasörü, içindeki <b>tüm dosyalarla</b> (${c.systems.length + (c.cloud ? 1 : 0)} bağlantı, kurallar ve klasöre koyduğunuz her şey) Geri Dönüşüm Kutusu'na taşınacak; oradan geri alabilirsiniz.${saved ? T` Kasadaki <b>${saved} şifre</b> kalıcı olarak silinir.` : ''} SAP sistemine dokunulmaz.`,
    extra: T('<p>Önce bu müşterinin VS Code penceresini ve Claude oturumlarını kapatın.</p>'),
    ok: T('Müşteriyi sil'), danger: true,
  });
  if (!ok) return;
  try { await afterChange(await call('musteri_sil', { id: c.id }), T`${c.id} silindi. Klasör Geri Dönüşüm Kutusu'nda.`); } catch {}
}

/** VS Code penceresinin (başlık ve durum çubuğu) rengi. Kokpitteki müşteri rengi de budur. */
function colorDialog(c) {
  const valid = (x) => /^#[0-9a-f]{6}$/i.test(x);
  const colors = state.palette;
  const owner = (x) => state.customers.filter((o) => o.id !== c.id && o.color.toLowerCase() === x.toLowerCase()).map((o) => o.id).join(', ');
  let color = valid(c.color) ? c.color.toLowerCase() : '#64748b';
  openDialog(T`
    <div class="dialog-body">
      <h2>Pencere rengi</h2>
      <p>${state.settings?.vscRenk === false ? T('VS Code boyaması Ayarlar\'da kapalı; bu renk yalnızca Kokpit\'te kullanılır.') : T`${esc(c.id)} klasörünün VS Code penceresinde başlık ve durum çubuğu bu renk olur.`} Noktalı renkleri başka bir müşteri kullanıyor.</p>
      <div class="swatches">${colors.map((x) => { const o = owner(x); return `<button type="button" class="swatch ${o ? 'used' : ''}" data-hex="${x}" style="background:${x}" title="${o ? T`Kullanan: ${esc(o)}` : x}"></button>`; }).join('')}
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
      d.querySelector('#co-err').textContent = o ? T`Bu rengi ${o} de kullanıyor; pencereler karışabilir.` : '';
    };
    d.querySelector('.swatches').addEventListener('click', (e) => { if (e.target.dataset.hex) { color = e.target.dataset.hex; draw(); } });
    custom.addEventListener('input', () => { color = custom.value.toLowerCase(); draw(); });
    d.querySelector('[data-no]').onclick = close;
    d.querySelector('[data-yes]').onclick = async () => {
      try {
        await invoke('renk_degistir', { id: c.id, renk: color });
        close();
        toast(T`${c.id}: pencere rengi kaydedildi (yedek alındı).`);
        await loadCustomers();
      } catch (x) { d.querySelector('#co-err').textContent = String(x); }
    };
    draw();
  });
}

/** Zemin rengine göre okunur yazı rengi (arka uçtaki text_color ile aynı). */
function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function readable(hex) {
  return /^#[0-9a-f]{6}/i.test(hex) && luminance(hex) > 0.179 ? '#1b1b1b' : '#ffffff';
}

/** Müşteri renginin alan olarak kullanılan hali: orta tonlar beyaz yazı okunana kadar koyulur, çok açık renkler (sarı, gri) kalır. */
function field(hex) {
  if (!/^#[0-9a-f]{6}/i.test(hex) || luminance(hex) > 0.5) return hex;
  let k = 1;
  const at = () => `#${[1, 3, 5].map((i) => Math.round(parseInt(hex.slice(i, i + 2), 16) * k).toString(16).padStart(2, '0')).join('')}`;
  while (luminance(at()) > 0.179) k -= 0.04;
  return at();
}

/** Müşterinin rengi ve üstündeki yazının rengi, `style` için. */
const tint = (c) => { const f = field(c.color); return `--item-c:${esc(f)};--on-c:${readable(f)}`; };

/** 1. adım: SAP GUI'de kayıtlı sistemlerden seçim. */
async function addSystemDialog(target = null) {
  const list = (await call('sap_listesi').catch(() => [])).sort((a, b) => byName(a.ad, b.ad));
  if (!list.length && target) return newSystemForm(null, [], target);
  // Sunucu -> ekli client'lar. Aynı sistem başka bir client ile yeniden eklenebilir.
  const added = new Map();
  for (const s of state.customers.flatMap((c) => c.systems)) {
    const h = hostOf(s.url).replace(/:\d+$/, '');
    added.set(h, [...(added.get(h) || []), s.client]);
  }
  openDialog(T`
    <div class="dialog-body">
      <h2>${target ? T`${esc(target.id)}: hangi sistemi ekleyelim?` : T('Hangi sistemi ekleyelim?')}</h2>
      <div class="input"><input id="sys-q" placeholder="Müşteri, sistem adı veya SID ara" autocomplete="off" spellcheck="false"></div>
      <div class="sys-list" id="sys-list"></div>
    </div>
    <div class="dialog-foot"><button class="btn" data-import ${target ? 'hidden' : ''}>Dosyadan al</button><button class="btn" data-manual>Listede yok, elle gir</button><button class="btn" data-no>Vazgeç</button></div>`,
  (d, close) => {
    const q = d.querySelector('#sys-q');
    const draw = () => {
      const f = fold(q.value.trim());
      const groups = new Map();
      list.forEach((s, i) => {
        if (f && !fold(`${s.grup} ${s.ad} ${s.sid} ${s.host}`).includes(f)) return;
        const g = s.grup || T('Diğer');
        groups.set(g, [...(groups.get(g) || []), [s, i]]);
      });
      d.querySelector('#sys-list').innerHTML = [...groups].sort((a, b) => byName(a[0], b[0])).map(([g, items]) =>
        `<div class="sys-group">${esc(g)}</div>${items.map(([s, i]) => {
          const has = added.get(s.host);
          const badge = has ? T`Ekli: ${has.join(', ')}` : s.router ? T('SAProuter') : '';
          return `<button class="sys-item" data-sys="${i}"><span class="grow">${esc(s.ad)}</span>${badge ? `<span class="badge">${esc(badge)}</span>` : ''}<span class="mono">${esc(s.sid)}</span></button>`;
        }).join('')}`).join('') || '<div class="empty">' + (list.length ? T('Sonuç yok.') : T('SAP GUI listesi bulunamadı.')) + T(' "Listede yok, elle gir" ile ekleyebilirsiniz.</div>');
    };
    draw();
    q.addEventListener('input', draw);
    q.addEventListener('keydown', (e) => {
      const hits = d.querySelectorAll('.sys-item');
      if (e.key === 'Enter' && hits.length === 1) hits[0].click();
    });
    d.querySelector('#sys-list').addEventListener('click', (e) => {
      const b = e.target.closest('[data-sys]');
      if (b) { const s = list[Number(b.dataset.sys)]; newSystemForm(s, added.get(s.host), target); }
    });
    d.querySelector('[data-manual]').onclick = () => newSystemForm(null, [], target);
    d.querySelector('[data-import]').onclick = () => { close(); importDialog(); };
    d.querySelector('[data-no]').onclick = close;
    q.focus();
  });
}

/** Var olan bağlantının sistemine başka bir client ekler. */
function addClientForm(c, s) {
  const used = c.systems.filter((x) => x.url === s.url).map((x) => x.client);
  newSystemForm({ ad: s.name, baslik: T`${s.name}: client ekle`, musteri: c.id, url: s.url, kullanici: s.user, dil: s.dil, diller: s.bilgi?.diller, rol: s.live ? 'Prod' : 'Test' }, used, c);
}

/** 2. adım: client, kullanıcı ve şifre. Diğer her şey dolu gelir; `s` yoksa müşteri ve sunucu da sorulur. */
/** ADT'siz sistemin olası adresi: SAP'nin http portu 80<örnek no>. SAP GUI portu (32NN) yalnızca örnek numarasını verir. */
function rfcUrl(host, instance = '00') {
  if (!host || host.includes('://')) return host;
  const [name, port] = host.split(':');
  const nn = port?.match(/^32(\d\d)$/)?.[1];
  return `http://${name}:${port && !nn ? port : `80${nn ?? instance}`}`;
}

function newSystemForm(s, used = [], target = null) {
  const field = (label, inner) => `<label class="field"><span>${label}</span><div class="input">${inner}</div></label>`;
  const text = (id, value, ph = '') => `<input id="${id}" value="${esc(value)}" placeholder="${esc(ph)}" autocomplete="off" spellcheck="false">`;
  const live = s?.rol === 'Prod';
  // Müşteri sayfasından gelindiyse ad bellidir ve değiştirilmez.
  const name = target ? `<input type="hidden" id="ns-name" value="${esc(target.id)}">` : field(T('Müşteri adı'), text('ns-name', s?.musteri ?? '', T('Örn. Örnek Holding')));
  // Bir müşterinin bütün sistemleri aynı türdendir; var olan müşteride tür seçilmez.
  const fixed = target?.systems.length ? (isRfc(target) ? 'rfc' : 'adt') : '';
  openDialog(T`
    <form id="ns-form">
      <div class="dialog-body scroll">
        <h2>${s ? esc(s.baslik ?? s.ad) : T('Yeni sistem')}</h2>
        ${target || s ? T`<p>Müşteri: <b id="ns-who">${esc(target?.id ?? s.musteri)}</b></p>` : ''}
        ${s ? '' : name + field(T('Sunucu'), text('ns-host', '', T('10.0.0.5 veya https://sunucu:44300')))}
        ${field(T('Bağlantı türü'), `<select id="ns-kind" ${fixed ? 'disabled' : ''}><option value="adt">ADT</option><option value="rfc" ${fixed === 'rfc' ? 'selected' : ''}>${T('ADT\'siz (SOAP-RFC, salt okunur)')}</option></select>`)}
        <div class="hint warn-text" id="ns-http" hidden>Şifre ağda şifrelenmeden gider; yalnızca VPN içinde kullanın.</div>
        <div class="field"><span>Client ve türü</span><div id="ns-clients"></div>
          <button type="button" class="link" id="ns-more">+ Client ekle</button>
          <div class="hint">${live ? T('Adında canlı geçtiği için türü değiştirilemez; bağlanırken onay istenir.') : T('Aynı sistemde client\'lar ayrılıyorsa (ör. 100 geliştirme, 200 test) her birini ekleyin; ayrı bağlantı olurlar.')}${used.length ? T` Zaten ekli: ${esc(used.join(', '))}.` : ''}</div></div>
        ${field(T('Oturum dili'), langSelect('ns-lang', s?.dil || 'TR', s?.diller))}
        ${field(T('SAP kullanıcısı'), text('ns-user', s?.kullanici ?? ''))}
        ${field(T('Şifre'), T('<input id="ns-pass" type="password" autocomplete="new-password" placeholder="Windows kasasına kaydedilir">'))}
        ${s ? T('<div class="addr" id="ns-addr">Adres aranıyor…</div>') : ''}
        <details><summary>Ayrıntılar (genelde değiştirmek gerekmez)</summary>
          ${s ? name : ''}
          ${field(T('SID'), text('ns-sid', s?.sid ?? ''))}
          ${s ? field(T('Adres'), text('ns-url', s.url ?? '', T('Otomatik bulunur'))) : ''}
          <div id="ns-packages">${field(T('İzinli paketler'), text('ns-pkg', 'ZPP, ZMM'))}
          <label class="check"><input type="checkbox" id="ns-all"> Tüm paketler</label>
          <div class="hint warn-text" id="ns-all-hint" hidden>Paket kısıtı olmaz: yazmaya açıldığında Claude her pakete yazabilir.</div></div>
        </details>
        <p id="ns-adt-note">Bağlantılar <b>salt okunur</b> eklenir. Müşterinin ilk geliştirme bağlantısı dışındakilerde bu ayar kilitlidir.</p>
        <p id="ns-rfc-note" hidden>Bu bağlantı yalnızca okur. Claude değişikliği kod olarak verir, SAP'ye siz yapıştırırsınız. SAP'de /sap/bc/soap/rfc servisi açık olmalıdır.</p>
        <div class="error" id="ns-err"></div>
      </div>
      <div class="dialog-foot"><button type="button" class="btn" data-no>Vazgeç</button><button type="submit" class="btn accent" id="ns-ok">Ekle</button></div>
    </form>`,
  (d, close) => {
    const el = (id) => d.querySelector('#ns-' + id);
    const val = (id) => el(id).value.trim();
    d.querySelector('[data-no]').onclick = close;
    el('all').addEventListener('change', (e) => { el('pkg').disabled = e.target.checked; el('all-hint').hidden = !e.target.checked; });
    if (s && !target) el('name').addEventListener('input', () => { el('who').textContent = val('name'); });
    el(s ? 'user' : target ? 'host' : 'name').focus();

    const box = el('clients');
    const rows = () => [...box.children].map((r) => ({ r, client: r.querySelector('input').value.trim(), rol: r.querySelector('select').value }));
    let no = 0;
    const addRow = (rol) => {
      const taken = [...used, ...rows().map((x) => x.client)];
      const r = document.createElement('div');
      r.className = 'client-row';
      no += 1;
      r.innerHTML = T`<div class="input">${clientInput(`ns-client-${no}`, CLIENTS.find((x) => !taken.includes(x)) ?? '')}</div>
        <div class="input"><select aria-label="Tür" ${live ? 'disabled' : ''}>${Object.entries(ROLES).map(([k, v]) => `<option value="${k}" ${k === rol ? 'selected' : ''}>${v}</option>`).join('')}</select></div>
        <button type="button" class="btn small" aria-label="Client'ı kaldır" title="Kaldır">${ICON.x}</button>`;
      r.querySelector('button').onclick = () => { if (box.children.length > 1) r.remove(); };
      r.querySelector('input').setAttribute('aria-label', T('Client'));
      box.append(r);
    };
    addRow(live ? 'Prod' : used.length ? 'Test' : s?.rol ?? 'Dev');
    el('more').onclick = () => { addRow(live ? 'Prod' : 'Test'); box.lastElementChild.querySelector('input').focus(); };

    const rfc = () => el('kind').value === 'rfc';
    // Kendiliğinden yazılan adres tür değişince yenilenir; elle yazılan kalır.
    let auto = '';
    let adt = null;
    const suggest = (url, note) => {
      if ([auto, ''].includes(val('url'))) el('url').value = auto = url;
      el('addr').textContent = note;
    };
    const showKind = () => {
      el('packages').hidden = el('adt-note').hidden = rfc();
      el('rfc-note').hidden = !rfc();
      if (s && !s.url) {
        const url = rfcUrl(s.host, s.instance);
        if (rfc()) suggest(url, T`Olası adres: ${url}. Farklıysa Ayrıntılar'dan düzeltin.`);
        else if (adt) suggest(...adt);
        else suggest('', T('Adres aranıyor…'));
      }
      showHttp();
    };
    const showHttp = () => { el('http').hidden = !rfc() || /^https:/i.test(s ? val('url') : val('host')); };
    el('kind').addEventListener('change', showKind);
    el(s ? 'url' : 'host').addEventListener('input', showHttp);

    // Adres arka planda aranır; siz kullanıcı ve şifreyi yazarken biter.
    let probe = null;
    if (s?.url) {
      el('addr').textContent = T`Adres: ${s.url}`;
    } else if (live) {
      // Canlı sistemin portları onaysız taranmaz; gerekirse karttaki "Adresi bul" onayla arar.
      const url = `https://${s.host}:443${s.instance}`;
      adt = [url, T`Olası adres: ${url}. Canlı sistem olduğu için otomatik aranmadı.`];
    } else if (s && fixed !== 'rfc') {
      probe = invoke('adres_bul', { sunucu: s.host, instance: s.instance });
      probe.then((a) => {
        adt = [a.url, a.bulundu ? T`Adres bulundu: ${a.url}` : T`Sunucuya şu an ulaşılamıyor (VPN kapalı olabilir). Olası adres: ${a.url}${s.router ? T('. SAP GUI bu sisteme SAProuter ile bağlanıyor; ADT için sunucuya doğrudan erişim gerekir.') : ''}`];
        if (!rfc()) suggest(...adt);
      }).catch((e) => { adt = ['', String(e)]; if (!rfc()) suggest(...adt); });
    }
    showKind();

    el('form').onsubmit = async (e) => {
      e.preventDefault();
      const err = (m) => { el('err').textContent = m; };
      if (!val('name')) { d.querySelector('details').open = true; return err(T('Müşteri adı gerekli.')); }
      if (!s && !val('host')) return err(T('Sunucu gerekli.'));
      if (!val('user')) return err(T('SAP kullanıcısı gerekli.'));
      // Geliştirme önce: yazılabilir yapılabilen tek bağlantı müşterinin ilk geliştirme bağlantısıdır.
      const order = Object.keys(ROLES);
      const list = rows().sort((a, b) => order.indexOf(a.rol) - order.indexOf(b.rol));
      if (list.some((x) => !/^\d{3}$/.test(x.client))) return err(T('Client üç haneli olmalı (ör. 100).'));
      if (new Set(list.map((x) => x.client)).size < list.length) return err(T('Aynı client iki kez yazılmış.'));
      err('');
      el('ok').disabled = true;
      el('ok').textContent = T('Ekleniyor…');
      const done = [];
      let r = null;
      let uyari = '';
      const notlar = [];
      try {
        let url = s ? val('url') : '';
        if (rfc()) url = rfcUrl(url || (s ? s.host : val('host')), s?.instance);
        // Yalnızca canlı client ekleniyorsa sunucunun portları taranmaz.
        if (!url && !s && !val('host').includes('://') && list.every((x) => x.rol === 'Prod')) url = `https://${val('host').split(':')[0]}:44300`;
        url ||= (await (probe ?? invoke('adres_bul', { sunucu: val('host'), instance: '00' }))).url;
        for (const x of list) {
          r = await invoke('sistem_ekle', { bilgi: {
          musteri: val('name'), ad: s?.ad ?? '', rol: x.rol, url, sid: val('sid'),
          client: x.client, dil: val('lang'), kullanici: val('user'), sifre: el('pass').value, tur: rfc() ? 'rfc' : '', paketler: rfc() ? [] : el('all').checked ? [ALL_PACKAGES] : val('pkg').split(/[\s,;]+/).filter(Boolean),
          } });
          uyari ||= r.uyari ?? '';
          notlar.push(...r.notlar);
          done.push(`${r.sistem} (${x.client})`);
          x.r.remove(); // hata olursa yeniden denemede yalnızca kalanlar eklensin
        }
        el('pass').value = '';
        close();
        if (uyari) toast(T`Sistem eklendi ama şifre kaydedilemedi: ${uyari}. Karttaki "Şifre gir" ile yeniden deneyin.`, 'err');
        else toast(T`${r.id} · ${done.join(', ')} eklendi.`);
        await loadCustomers();
        go(r.id);
        if (notlar.length) {
          openDialog(T`<div class="dialog-body"><h2>${esc(r.id)} eklendi</h2>${notlar.map((n) => `<div class="note" style="margin-bottom:8px">${ICON.info}<div>${esc(TR(n))}</div></div>`).join('')}</div>
            <div class="dialog-foot"><button class="btn accent" data-yes>Tamam</button></div>`, (x, ok) => { x.querySelector('[data-yes]').onclick = ok; x.querySelector('[data-yes]').focus(); });
        }
        checkAndRead(r.id);
      } catch (x) {
        err(`${done.length ? T`${done.join(', ')} eklendi. ` : ''}${x}`);
        if (done.length) loadCustomers();
        el('ok').disabled = false;
        el('ok').textContent = T('Ekle');
      }
    };
  });
}

// ---------- Çizim ----------

/** Arayüzün rengi: açık müşterinin, Çalışma'da son çalışılanın rengi; diğer sayfalarda veya ayar kapalıyken Kokpit'in mavisi. */
function paint(c) {
  const last = state.view === 'home' ? state.customers.filter(lastOf).sort((a, b) => lastOf(b) - lastOf(a))[0] : null;
  const hex = state.settings?.musteriTema ? (c ?? last)?.color ?? '' : '';
  const root = document.documentElement.style;
  if (/^#[0-9a-f]{6}$/i.test(hex)) root.setProperty('--seed', hex); else root.removeProperty('--seed');
  if (painted !== hex) paintTitle();
  painted = hex;
}

/** Windows'un başlık çubuğu kenar çubuğuyla aynı renkte olsun. Renk geçişi bitince okunur. */
let painted = null;
let titleTimer = 0;
function paintTitle() {
  clearTimeout(titleTimer);
  titleTimer = setTimeout(() => {
    const x = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    x.fillStyle = getComputedStyle(document.body).backgroundColor;
    x.fillRect(0, 0, 1, 1);
    const [r, g, b] = x.getImageData(0, 0, 1, 1).data;
    invoke('baslik_rengi', { r, g, b }).catch(() => {});
  }, 450);
}
matchMedia('(prefers-color-scheme: dark)').addEventListener('change', paintTitle);

function render() {
  renderNav();
  const main = $('#main');
  const scroll = main.scrollTop;
  const c = state.customers.find((x) => x.id === state.view);
  if (!PAGES[state.view] && !c) state.view = 'home';
  paint(c);
  const html = PAGES[state.view] ? PAGES[state.view]() : renderDetail(c);
  // Aynı sayfa yeniden çizilirken giriş animasyonu ve kaydırma konumu korunsun.
  const same = main.dataset.page === state.view + state.tab;
  const typed = $('#chip-input')?.value ?? '';
  // Arka plandaki kontroller sayfayı yeniden çizer; yazılmakta olan metin ve odak kaybolmasın.
  const active = document.activeElement;
  const keep = same && ['dev-name', 'tr-pattern', 'rule-q', 'doc-q', 'chg-q'].includes(active?.id) ? { id: active.id, value: active.value, at: active.selectionStart } : null;
  const tree = same ? $('.docs-tree')?.scrollTop : 0;
  main.innerHTML = html;
  $('#tip').hidden = true;
  if (tree) $('.docs-tree')?.scrollTo(0, tree);
  if (same) { main.firstElementChild?.style.setProperty('animation', 'none'); main.scrollTop = scroll; }
  main.dataset.page = state.view + state.tab;
  if (keep) {
    const inp = $('#' + keep.id);
    if (inp) { inp.value = keep.value; inp.focus(); inp.setSelectionRange(keep.at, keep.at); }
  }
  if (state.editing) {
    const inp = $('#chip-input');
    if (inp) { inp.value = typed; inp.focus(); }
  }
}

function go(view, tab = 'sistemler') {
  state.trDraft = null;
  state.view = view;
  state.tab = tab;
  state.editing = null;
  $('#main').scrollTop = 0;
  render();
  if (view === 'home') loadLast();
  if (view === 'home' || view === USAGE) loadUsage(usageStale());
  if (view === SETTINGS || view === RULES || view === EXTENSIONS) loadSettings();
  if (view === EXTENSIONS) loadAllExtensions();
  if (view === STATUS) loadStatus();
  if (view === SETTINGS && !toolBusy()) loadTools();
}

// ---------- Olaylar ----------

$('#sidebar').addEventListener('click', (e) => {
  const b = e.target.closest('[data-view], [data-hit], [data-add], [data-add-folder], [data-act]');
  if (!b) return;
  if ('addFolder' in b.dataset) return addFolder();
  if (b.dataset.act) return launch(state.customers.find((c) => c.id === b.dataset.cust), b.dataset.act);
  if ('add' in b.dataset) return addSystemDialog();
  if (b.dataset.hit) return openHit(state.hits[Number(b.dataset.hit)]);
  go(b.dataset.view);
  if (b.dataset.sys) showCard(b.dataset.sys);
});

$('#main').addEventListener('click', async (e) => {
  const t = e.target.closest('button, [data-view]');
  if (!t) return;
  const c = state.customers.find((x) => x.id === (t.dataset.cust ?? state.view));

  if (t.dataset.view) return go(t.dataset.view, t.dataset.totab);
  if ('add' in t.dataset) return addSystemDialog();
  if ('addFolder' in t.dataset) return addFolder();
  if ('theme' in t.dataset) {
    await call('tema_kaydet', { tema: t.dataset.theme }).catch(() => {});
    return loadSettings();
  }
  if (t.dataset.lang) {
    if (t.dataset.lang === LANG) return;
    try { await call('dil_kaydet', { dil: t.dataset.lang }); } catch { return; }
    // Sabit metinler sayfa yüklenirken çevrilir; aynı sayfaya dönülür.
    sessionStorage.setItem('sayfa', state.view);
    return location.reload();
  }
  if ('setup' in t.dataset && c) return setupCustomer(c, t);
  if (t.dataset.fix && c) return fixProblem(c, c.problems[t.dataset.fix], t);
  if ('problems' in t.dataset) return problemsDialog(t.dataset.problems);
  if ('sysAdd' in t.dataset && c) return addSystemDialog(c);
  if (t.dataset.group) {
    const k = t.dataset.group;
    state.ruleOpen.set(k, t.getAttribute('aria-expanded') !== 'true');
    render();
    return document.querySelector(`[data-group="${CSS.escape(k)}"]`)?.focus({ preventScroll: true });
  }
  if (t.dataset.days) { state.usageDays = Number(t.dataset.days); return render(); }
  if (t.dataset.usagePage) return call('kullanim_sayfasi', { arac: t.dataset.usagePage }).catch(() => {});
  if ('usageRefresh' in t.dataset) return loadUsage(true, true);
  if ('rulesReset' in t.dataset) return resetRules();
  if ('trDefault' in t.dataset) return savePattern('');
  if (t.dataset.trField) {
    const inp = $('#tr-pattern');
    inp.setRangeText(t.dataset.trField, inp.selectionStart, inp.selectionEnd, 'end');
    inp.focus();
    state.trDraft = inp.value;
    return render();
  }
  if (t.dataset.tool) return toolAction(t.dataset.tool, t.dataset.kod);
  if (t.dataset.folder) return folderAction(t.dataset.folder);
  if (t.dataset.update) return t.dataset.update === 'kur' ? installUpdate() : checkUpdateNow();
  if (t.dataset.fold) {
    const k = t.dataset.fold;
    state.docFold.set(k, t.getAttribute('aria-expanded') !== 'true');
    render();
    return document.querySelector(`[data-fold="${CSS.escape(k)}"]`)?.focus({ preventScroll: true });
  }
  if (t.dataset.more) {
    const k = t.dataset.more;
    if (!state.open.delete(k)) state.open.add(k);
    render();
    return document.querySelector(`[data-more="${CSS.escape(k)}"]`)?.focus({ preventScroll: true });
  }
  if ('appDownload' in t.dataset && c) return downloadDialog(c);
  if ('appCopy' in t.dataset && c) return copyDialog(c);
  if ('migrate' in t.dataset && c) return migrateDialog(c);
  if (t.dataset.caEdit && c) return certDialog(c, c.systems.find((s) => s.name === t.dataset.caEdit));
  if (t.dataset.doc || t.dataset.obj) {
    if (t.dataset.obj) revealObj(c, t.dataset.obj);
    state.docSel[c.id] = t.dataset.doc ? { yol: t.dataset.doc } : { nesne: t.dataset.obj, parca: t.dataset.part };
    render();
    // Yeni belge baştan okunsun; ağaç yerinde kalır.
    const view = $('.docs-view');
    if (view.getBoundingClientRect().top < 0) view.scrollIntoView({ block: 'start' });
    return;
  }
  if (t.dataset.docShow && c) return call('belge_goster', { id: c.id, yol: t.dataset.docShow }).catch(() => {});
  if (t.dataset.docsRefresh !== undefined && c) {
    t.disabled = true;
    await reloadDocs(c, true);
    t.disabled = false;
    return;
  }
  if (t.dataset.archive !== undefined && c) return archiveDialog(c);
  if (t.dataset.noteNew !== undefined && c) return noteDialog(c, '', t.dataset.noteNew && `${t.dataset.noteNew}: `);
  if (t.dataset.noteEdit && c) return noteDialog(c, t.dataset.noteEdit);
  if (t.dataset.copyCode !== undefined) {
    try { await navigator.clipboard.writeText(t.closest('.code').querySelector('pre').textContent); toast(T('Kod kopyalandı.')); } catch { toast(T('Kopyalanamadı.'), 'err'); }
    return;
  }
  if (t.dataset.extClose !== undefined && c) return closeExtensions(c);
  if (t.dataset.extCloseAll !== undefined) return closeAllExtensions();
  if (t.dataset.tab) { state.tab = t.dataset.tab; state.editing = null; if (c) delete state.ext[c.id]; if (c) delete state.rules[`${c.id}#kokpit`]; render(); if (state.tab === 'belgeler' && c) reloadDocs(c); return; }

  if (t.dataset.act && c) {
    t.disabled = true;
    await launch(c, t.dataset.act, t.dataset.app);
    setTimeout(() => { t.disabled = false; }, 1200);
    return;
  }
  if (t.dataset.pw && c) return passwordDialog(c, c.systems.find((s) => s.name === t.dataset.pw));

  if (t.dataset.clientAdd && c) return addClientForm(c, c.systems.find((s) => s.name === t.dataset.clientAdd));
  if (t.dataset.addr && c) {
    const s = c.systems.find((x) => x.name === t.dataset.addr);
    if (!(await approveLive(c, s, T('Adresini bulmak için sunucunun portlarına bakılır; giriş yapılmaz.')))) return;
    t.disabled = true;
    t.textContent = T('Aranıyor…');
    try {
      toast(`${c.id} · ${t.dataset.addr}: ${TR(await call('adres_yenile', { id: c.id, sistem: t.dataset.addr, onay: s.live }))}`);
      await loadCustomers();
      await checkOne(state.customers.find((x) => x.id === c.id));
    } catch {}
    return render();
  }
  if (t.dataset.server && c) return editSystemDialog(c, c.systems.find((s) => s.name === t.dataset.server), true);
  if (t.dataset.client && c) return clientDialog(c, c.systems.find((s) => s.name === t.dataset.client));
  if (t.dataset.report) {
    try { toast(T`${await call('kullanim_raporu', { ay: t.dataset.report })} İndirilenler klasörüne yazıldı.`); } catch {}
    return;
  }
  if (t.dataset.resume && c) {
    t.disabled = true;
    await launch(c, 'claude', null, t.dataset.resume);
    setTimeout(() => { t.disabled = false; }, 1200);
    return;
  }
  if (t.dataset.code) {
    t.disabled = true;
    await codeDialog(t.dataset.code.split(','));
    t.disabled = false;
    return;
  }
  if (t.dataset.request) { const { first } = state.chgGroups[t.dataset.request]; return reportDialog(requestReport(first.yer, first.tasima)); }
  if (t.dataset.day) {
    state.dayBack = Math.min(DAY_MAX, Math.max(0, state.dayBack + Number(t.dataset.day)));
    const d = t.dataset.day;
    render();
    return document.querySelector(`[data-day="${d}"]`)?.focus({ preventScroll: true });
  }
  if (t.dataset.dayReport) return reportDialog(dayReport(t.dataset.dayReport));
  if (t.dataset.status) return t.dataset.status === 'onar' ? repairAll(t) : loadStatus();
  if (t.dataset.bundle) return t.dataset.bundle === 'al' ? makeBundle(t) : restoreBundle();
  if (t.dataset.chgBy) { state.chg.grup = t.dataset.chgBy; return render(); }
  if (t.dataset.chgDel) return deleteChanges(t.dataset.chgDel);
  if ('vspUpdate' in t.dataset) return updateVsp(t);
  if (t.dataset.limit !== undefined && c) return limitDialog(c);
  if (t.dataset.rulesEdit !== undefined && c) return rulesDialog(c);
  if (t.dataset.ownRulesReset !== undefined && c) return resetOwnRules(c);
  if (t.dataset.share !== undefined && c) return shareCustomer(c);
  if (t.dataset.info && c) {
    const s = c.systems.find((x) => x.name === t.dataset.info);
    if (!(await approveRetry(s)) || !(await approveLive(c, s, T('Kasadaki şifreyle giriş yapılır ve sistem bilgileri okunur; hiçbir şey değiştirilmez.')))) return;
    return readInfo(c, s);
  }
  if (t.dataset.gui && c) return openGui(c, c.systems.find((s) => s.name === t.dataset.gui));
  if (t.dataset.test && c) return testConnection(c, c.systems.find((s) => s.name === t.dataset.test), t);
  if (t.dataset.cloudEdit !== undefined && c) return editCloudDialog(c);
  if (t.dataset.cloudCheck !== undefined && c) return checkCloud(c);
  if (t.dataset.cloudRestart !== undefined && c) {
    t.disabled = true;
    t.textContent = T('Yeniden başlatılıyor…');
    try { await call('cloud_yeniden_baslat', { id: c.id }); toast(T`${c.id}: sunucu yeniden başlatıldı. Müşterinin VS Code penceresi açık olmalı.`); } catch {}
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
    state.editing = { key: `${c.id}|${s.name}`, draft: allPackages(s) ? [] : [...s.packages], all: allPackages(s) };
    return render();
  }
  if (t.dataset.pkgCancel !== undefined) { state.editing = null; return render(); }
  if (t.dataset.chipDel !== undefined) { state.editing.draft.splice(Number(t.dataset.chipDel), 1); return render(); }
  if (t.dataset.pkgSave && c) {
    if (!state.editing) return;
    if (!state.editing.all) addChipFromInput();
    render(); // onay veya hata sırasında yazılan paket ekranda kalsın
    const draft = state.editing.all ? [ALL_PACKAGES] : [...state.editing.draft];
    if (!(await confirmPackages(c, c.systems.find((s) => s.name === t.dataset.pkgSave), draft))) return;
    try {
      const saved = await call('paketleri_kaydet', { id: c.id, sistem: t.dataset.pkgSave, paketler: draft });
      state.editing = null;
      toast(saved[0] === ALL_PACKAGES ? T`${c.id} · ${t.dataset.pkgSave}: tüm paketlere izin verildi (yedek alındı).` : T`${c.id} · ${t.dataset.pkgSave}: ${saved.length} paket kaydedildi (yedek alındı).`);
      await loadCustomers();
    } catch {}
  }
});

/** `*` yalnız başına: paket kısıtı yok. */
const ALL_PACKAGES = '*';
const allPackages = (s) => s.packages.length === 1 && s.packages[0] === ALL_PACKAGES;

/** Yazma alanı genişliyorsa onay ister. Kısıtsız sisteme paket eklemek daraltmadır, sorulmaz. */
async function confirmPackages(c, s, draft) {
  if (allPackages({ packages: draft })) {
    // vsp'de boş liste zaten kısıtsızdır; sap-adt'de boş liste yazma kapalı demektir.
    if (allPackages(s) || (!s.packages.length && s.launcher !== 'sap-adt')) return true;
    return confirmDialog({
      title: T('Tüm paketlere izin verilsin mi?'),
      text: T`<b>${esc(c.id)} · ${esc(s.name)}</b> bağlantısında paket kısıtı kalkacak: yazmaya açıkken Claude her pakete yazabilir.`,
      ok: T('İzin ver'),
      danger: true,
    });
  }
  if (allPackages(s)) return true; // daraltma
  const added = draft.filter((p) => !s.packages.includes(p));
  if (!s.packages.length || !added.length) return true;
  const wide = added.filter((p) => p.includes('*'));
  return confirmDialog({
    title: T('Yeni paketlere izin verilsin mi?'),
    text: T`<b>${esc(c.id)} · ${esc(s.name)}</b> bağlantısında şu paketler izinli olacak: <b>${added.map(esc).join(', ')}</b>.${wide.length ? T` <b>Dikkat:</b> ${wide.map(esc).join(', ')} birden çok paketi kapsar.` : ''}`,
    ok: T('İzin ver'),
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

// Grafiklerin ipucu: üstüne gelinen günün veya saatin değeri.
$('#main').addEventListener('mouseover', (e) => {
  const x = e.target.closest('[data-tip]');
  const tip = $('#tip');
  tip.hidden = !x;
  if (!x) return;
  tip.textContent = x.dataset.tip;
  const r = x.getBoundingClientRect();
  tip.style.left = `${Math.min(innerWidth - tip.offsetWidth - 8, Math.max(8, r.left + r.width / 2 - tip.offsetWidth / 2))}px`;
  tip.style.top = `${r.top - tip.offsetHeight - 6}px`;
});
$('#main').addEventListener('mouseleave', () => { $('#tip').hidden = true; });

$('#main').addEventListener('input', (e) => {
  if (e.target.id === 'chg-q') { state.chg.q = e.target.value; render(); }
  if (e.target.id === 'rule-q') { state.ruleQuery = e.target.value; render(); }
  if (e.target.id === 'tr-pattern') { state.trDraft = e.target.value; render(); }
  if (e.target.id === 'doc-q') searchDocs(state.view, e.target.value);
});

$('#main').addEventListener('submit', async (e) => {
  if (e.target.id === 'tr-form') { e.preventDefault(); return savePattern($('#tr-pattern').value); }
  if (e.target.id !== 'dev-form') return;
  e.preventDefault();
  try {
    const ad = await call('gelistirici_kaydet', { ad: $('#dev-name').value });
    $('#dev-name').blur();
    toast(ad ? T`Geliştirici adı kaydedildi: ${ad}` : T('Geliştirici adı silindi.'));
    await loadSettings();
  } catch {}
});

$('#main').addEventListener('change', async (e) => {
  if (e.target.id === 'chg-cust') { state.chg.yer = e.target.value; return render(); }
  if (e.target.id === 'chg-days') { state.chg.gun = Number(e.target.value); return render(); }
  if (e.target.id === 'chg-bad') { state.chg.hata = e.target.checked; return render(); }
  if (e.target.id === 'rule-scope') { state.ruleScope = e.target.value; state.ruleOpen.clear(); return render(); }
  if (e.target.dataset.rule) return toggleRule(e.target);
  if (e.target.dataset.usageHome) {
    await call('kullanim_goster', { anahtar: e.target.dataset.usageHome, goster: e.target.checked }).catch(() => {});
    return loadSettings();
  }
  const c = state.customers.find((x) => x.id === state.view);
  if (e.target.dataset.ext && c) return toggleExtension(c, e.target);
  if (e.target.dataset.ext && state.view === EXTENSIONS) return toggleForAll(e.target);
  if (e.target.dataset.pkgAll !== undefined && state.editing) { state.editing.all = e.target.checked; return render(); }
  if (e.target.dataset.extDefault !== undefined) return toggleExtensionDefault(e.target);
  if (e.target.dataset.vscColor !== undefined) return togglePainting(e.target.checked);
  if (e.target.dataset.custTheme !== undefined) return call('musteri_tema_kaydet', { acik: e.target.checked }).catch(() => {}).then(loadSettings);
  if (e.target.dataset.tray !== undefined) return call('tepsi_kaydet', { acik: e.target.checked }).catch(() => {}).then(loadSettings);
  const cb = e.target.closest('[data-ro]');
  if (!cb || !c) return;
  const value = cb.checked;
  cb.checked = !value; // onaydan sonra gerçek durumdan yeniden çizilecek
  const sys = cb.dataset.ro;
  // SAP_READ_ONLY .env'dedir: --read-only ile sabit olmayan tüm sunucuları birlikte etkiler.
  const source = c.systems.find((s) => s.name === sys).readOnlySource;
  const names = source === 'env' ? c.systems.filter((s) => s.readOnlySource === 'env').map((s) => s.name) : [sys];
  const target = `<b>${esc(c.id)} · ${names.map(esc).join(', ')}</b> ${names.length > 1 ? T('bağlantılarının hepsinde (ayar ortaktır)') : T('bağlantısında')}`;
  // Süreyi vsp'nin başlatıcısı izler; sap-adt'de izin siz kapatana kadar açık kalır.
  const timed = source === 'env';
  let hours = timed ? 2 : 0;
  const answer = confirmDialog(value
    ? { title: T('Salt okunur yapılsın mı?'), text: T`${target} oluşturma, değiştirme, aktivasyon ve silme engellenecek.`, ok: T('Salt okunur yap') }
    : { title: T('Yazma izni açılsın mı?'), text: T`${target} Claude SAP'de nesne oluşturabilecek, değiştirebilecek ve aktive edebilecek.`,
      extra: !timed ? '' : T`<label class="field"><span>Ne kadar açık kalsın?</span><div class="input"><select id="ro-hours">${[1, 2, 4, 8].map((h) => T`<option value="${h}" ${h === 2 ? 'selected' : ''}>${h} saat</option>`).join('')}<option value="0">Ben kapatana kadar</option></select></div></label><p>Süre dolunca izin kapanır ve açık SAP bağlantısı kesilir; Claude'da <b>/mcp</b> ile yeniden bağlanınca salt okunur açılır.</p>`,
      ok: T('Yazma iznini aç'), danger: true });
  $('#ro-hours')?.addEventListener('change', (x) => { hours = Number(x.target.value); });
  const ok = await answer;
  if (!ok) return;
  try {
    await call('salt_okunur', { id: c.id, sistem: sys, deger: value, saat: value || !hours ? null : hours });
    toast(T`${c.id} · ${names.join(', ')}: ${value ? T('salt okunur') : hours ? T`${hours} saat yazılabilir` : T('yazılabilir')} (yedek alındı). Açık Claude oturumlarını yeniden başlatın.`);
    await loadCustomers();
  } catch {}
});

$('#q').addEventListener('focus', () => state.customers.forEach(needApps)); // uygulamalar da aranabilsin
$('#q').addEventListener('input', (e) => { state.query = e.target.value; state.hitAt = 0; renderNav(); });
$('#q').addEventListener('keydown', (e) => {
  const n = state.hits.length;
  if (e.key === 'Escape') { e.target.value = ''; state.query = ''; return renderNav(); }
  if (!n) return;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    state.hitAt = (state.hitAt + (e.key === 'ArrowDown' ? 1 : n - 1)) % n;
    return renderNav();
  }
  if (e.key !== 'Enter' || e.repeat) return;
  const h = state.hits[state.hitAt];
  openHit(h);
  if (e.ctrlKey) launch(h.c, 'claude');
});
$('#btn-refresh').addEventListener('click', refresh);
// Claude'da çalışıp Kokpit'e dönünce yeni belgeler görünsün.
window.addEventListener('focus', () => {
  const c = state.customers.find((x) => x.id === state.view);
  if (c && state.tab === 'belgeler') reloadDocs(c);
});
$('#btn-update').addEventListener('click', installUpdate);
$('#btn-mcp').addEventListener('click', () => call('mcp_klasoru_ac').catch(() => {}));

document.addEventListener('keydown', (e) => {
  if (document.body.classList.contains('setup')) { if (e.key === 'F5') e.preventDefault(); return; }
  if (e.key === 'F5' || (e.ctrlKey && e.key.toLowerCase() === 'r')) { e.preventDefault(); refresh(); }
  if (e.ctrlKey && e.key.toLowerCase() === 'n') { e.preventDefault(); if (!$('#modal-root').children.length) addSystemDialog(); }
  if (e.ctrlKey && e.key.toLowerCase() === 'f') { e.preventDefault(); if (!$('#modal-root').children.length) { $('#q').focus(); $('#q').select(); } }
});
document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input, textarea, .md')) e.preventDefault(); });

/** Süresi dolan yazma izinlerini kapatır ve haber verir. */
async function expireWrites() {
  const list = await invoke('yazma_suresi').catch(() => []);
  if (!list.length) return;
  const text = T`${list.join(', ')} yeniden salt okunur.`;
  toast(T`Yazma izninin süresi doldu: ${text}`);
  invoke('bildir', { baslik: T('Yazma izninin süresi doldu'), metin: text }).catch(() => {});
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
    state.version = o.version;
    $('#version').textContent = T`Sürüm ${o.version}`;
    $('#btn-mcp').title = o.mcpDir;
    state.root = o.mcpDir;
    if (!o.kurulu) return renderSetup(o.kurulumYeri);
    start = o.baslangic;
    state.palette = o.renkler;
    state.oldLayout = o.eskiDuzen;
  } catch {}
  renderFooter();
  autoCheckUpdate();
  loadUsage().then(() => usageStale() && loadUsage(true));
  loadSettings().then(moveLimits);
  loadFolder();
  loadLast();
  await loadCustomers();
  // Kurulum sihirbazında istenmişse eksikler ilk açılışta kurulur. Eski Node.js sorulmadan yükseltilmez.
  if (await invoke('gereksinim_istegi').catch(() => false)) {
    await loadTools();
    if (missingTools().length) { go(SETTINGS); installTools(missingTools().map((x) => x.kod)); }
  }
  const page = sessionStorage.getItem('sayfa'); // dil değişince
  sessionStorage.removeItem('sayfa');
  if (page) go(page);
  else if (start) showCustomer(start);
  await checkAll(true);
  setInterval(() => {
    if (!document.hidden && !state.editing && !$('#modal-root').children.length) checkAll();
  }, 60000);
  setInterval(autoCheckUpdate, 3600 * 1000);
  setInterval(announceUpdate, 60000);
  loadVsp();
  // Uyarılar için kalan hak arka planda da izlenir.
  setInterval(() => loadUsage(true), 15 * 60000);
  setInterval(expireWrites, 30000);
})();
