// Kokpit'in ekranlarını uydurma veriyle, görünmeyen bir Edge/Chrome penceresinde dener:  node betikler/ekran-dene.mjs [görüntü klasörü] [adım süzgeci]
// Görüntü almak yavaştır; süzgeç yalnızca adı uyan adımların görüntüsünü aldırır (ör. "durum|kod-farki").
// Her sayfayı açıp düğmelere basar; JavaScript hatası, taşan sayfa, boş değer veya çevrilmemiş metin varsa hata koduyla biter.
// Gerçek müşterilere, SAP'ye ve ayarlara dokunmaz. paketle.ps1 her sürümden önce çalıştırır.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const ui = path.join(root, 'ui');
const shots = process.argv[2] && path.resolve(process.argv[2]);
const only = new RegExp(process.argv[3] ?? '');
const bad = [];

// ---------- Arayüzün çağırdığı komutlar Rust'ta var mı? ----------

const commands = new Set(fs.readFileSync(path.join(root, 'crates/kokpit/src/main.rs'), 'utf8').match(/generate_handler!\[([^\]]*)\]/)[1].match(/\w+/g));
for (const f of ['app.js', 'dil.js']) {
  for (const [, c] of fs.readFileSync(path.join(ui, f), 'utf8').matchAll(/\b(?:call|invoke)\('(\w+)'/g)) if (!commands.has(c)) bad.push(`${f}: Rust'ta olmayan komut: ${c}`);
}

// ---------- Sayfayı sunan yerel sunucu ve tarayıcı ----------

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.png': 'image/png' };
const EXTRA = { '/__veri.js': path.join(root, 'betikler/ekran-veri.js'), '/__en.json': path.join(root, 'crates/kokpit/sablon/en.json') };
const server = http.createServer((q, r) => {
  const url = decodeURIComponent(q.url.split('?')[0]);
  const file = EXTRA[url] ?? path.join(ui, url === '/' ? 'index.html' : url);
  if (!EXTRA[url] && !file.startsWith(ui + path.sep)) return r.writeHead(403).end();
  let body;
  try { body = fs.readFileSync(file); } catch { return r.writeHead(404).end(); }
  if (file.endsWith('index.html')) body = String(body).replace('<script src="dil.js">', '<script src="/__veri.js"></script><script src="dil.js">');
  r.writeHead(200, { 'content-type': `${TYPES[path.extname(file)] ?? 'application/octet-stream'}; charset=utf-8` }).end(body);
});
await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${server.address().port}/`;

const programs = [process.env['ProgramFiles(x86)'], process.env.ProgramFiles, process.env.LOCALAPPDATA].filter(Boolean);
const exe = programs.flatMap((p) => ['Microsoft/Edge/Application/msedge.exe', 'Google/Chrome/Application/chrome.exe'].map((x) => path.join(p, x))).find((p) => fs.existsSync(p));
if (!exe) { console.error('Edge veya Chrome bulunamadı; ekranlar denenemedi.'); process.exit(1); }
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'kokpit-ekran-'));
spawn(exe, ['--headless=new', '--disable-gpu', '--disable-renderer-backgrounding', '--disable-background-timer-throttling', '--disable-backgrounding-occluded-windows', '--no-first-run', '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank'], { stdio: 'ignore' });
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (f, what, ms = 15000) => { for (const end = Date.now() + ms; Date.now() < end; await wait(50)) { const x = await f(); if (x) return x; } throw new Error(`zaman aşımı: ${what}`); };

const debugPort = () => until(() => { try { return fs.readFileSync(path.join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0]; } catch { return ''; } }, 'tarayıcı açılışı');

async function tab() {
  const port = await debugPort();
  // Her deneme kendi penceresinde: aynı pencerede arkada kalan sekme çizilmez ve görüntüsü alınamaz.
  const all = await connect((await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()).webSocketDebuggerUrl);
  const { targetId } = (await all.send('Target.createTarget', { url: 'about:blank', newWindow: true })).result;
  return connect(`ws://127.0.0.1:${port}/devtools/page/${targetId}`);
}

async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
  let id = 0;
  const open = new Map();
  ws.onmessage = (e) => { const m = JSON.parse(e.data); open.get(m.id)?.(m); open.delete(m.id); };
  const send = (method, params = {}) => new Promise((ok, no) => {
    const n = ++id;
    const late = setTimeout(() => { open.delete(n); no(new Error(`tarayıcı yanıt vermedi: ${method}`)); }, 15000);
    open.set(n, (m) => { clearTimeout(late); ok(m); });
    ws.send(JSON.stringify({ id: n, method, params }));
  });
  return {
    send,
    ev: async (expression) => {
      const { result: r } = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
      if (r.exceptionDetails) throw new Error(`${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}\n  ${expression}`);
      return r.result.value;
    },
  };
}

// ---------- Denemeler ----------

/** Sayfada görünen bir bozukluk varsa adı. */
const CHECK = `(() => {
  const out = [];
  const main = document.querySelector('#main');
  const scope = [main, document.querySelector('#sidebar'), document.querySelector('#modal-root'), document.querySelector('#toasts')];
  const text = scope.map((x) => x.innerText).join('\\n');
  for (const w of ['undefined', 'NaN', '[object', 'Infinity']) if (text.includes(w)) out.push('ekranda "' + w + '": ' + text.split('\\n').find((l) => l.includes(w)));
  if (main.innerText.trim().length < 20) out.push('sayfa boş');
  if (main.scrollWidth > main.clientWidth + 1) out.push('sayfa yana taşıyor: ' + main.scrollWidth + ' > ' + main.clientWidth);
  const d = document.querySelector('#modal-root .dialog');
  if (d && d.getBoundingClientRect().right > innerWidth + 1) out.push('pencere ekrana sığmıyor');
  if (LANG === 'en') {
    const tr = /[çğıöşüÇĞİÖŞÜ]/;
    const labels = scope.flatMap((x) => [...x.querySelectorAll('[title],[aria-label],[placeholder],[data-tip]')]).flatMap((e) => ['title', 'aria-label', 'placeholder', 'data-tip'].map((a) => e.getAttribute(a) ?? ''));
    for (const l of new Set([...text.split('\\n'), ...labels])) if (tr.test(l) && !/Türkçe|^<[^<>]+>$/.test(l)) out.push('çevrilmemiş: ' + l);
  }
  document.querySelectorAll('#toasts .err').forEach((e) => out.push('hata bildirimi: ' + e.innerText));
  document.querySelector('#toasts').innerHTML = '';
  return [...out, ...ERRS.splice(0)];
})()`;

async function run(name, { dil, dark, width }) {
  const { send, ev } = await tab();
  const fail = (where, what) => bad.push(`${name} · ${where}: ${what}`);
  let n = 0;
  const look = async (where) => {
    await wait(60);
    for (const x of await ev(CHECK)) fail(where, x);
    if (shots && only.test(where)) {
      await wait(250); // açılış canlandırması bitsin
      const { result } = await send('Page.captureScreenshot');
      fs.writeFileSync(path.join(shots, `${name}-${String(++n).padStart(2, '0')}-${where.replace(/[^\w-]+/g, '_')}.png`), Buffer.from(result.data, 'base64'));
    }
  };
  /** Adım: `code` çalışır, `ok` doğru olana kadar beklenir, sonra ekrana bakılır. */
  const step = async (where, code, ok = 'true') => {
    try {
      await ev(`(async () => { ${code} })()`);
      await until(() => ev(`Boolean(${ok})`), ok, 5000);
      await look(where);
    } catch (e) {
      fail(where, e.message);
      await ev("document.querySelector('#modal-root').innerHTML = ''");
    }
  };
  const click = (s) => `{ const s = ${JSON.stringify(s)}; const b = document.querySelector(s); if (!b) throw new Error('düğme yok: ' + s); b.click(); }`;
  const called = (c) => `CALLS.some((x) => x[0] === '${c}')`;
  const dialog = (s = '') => `document.querySelector('#modal-root .dialog ${s}')`;
  const closed = `!${dialog()}`;

  await send('Emulation.setDeviceMetricsOverride', { width, height: 800, deviceScaleFactor: 1, mobile: false });
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: dark ? 'dark' : 'light' }] });
  await send('Page.navigate', { url: `${base}?dil=${dil}` });
  await until(() => ev("typeof state === 'object' && Boolean(state.usage && state.settings && state.durum && state.customers.length)").catch(() => false), 'ilk açılış');

  // Görünmeyen tarayıcı, sayfada yeni çizim olmadıkça görüntü vermez: köşedeki bir piksel sürekli yenilenir.
  if (shots) await ev("{ const p = document.createElement('i'); p.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1px;z-index:99'; document.body.append(p); let n = 0; setInterval(() => { p.style.background = n++ % 2 ? '#808080' : '#818181'; }, 30); }");

  // Bütün sayfalar ve sekmeler
  for (const t of await ev('HOME_TABS.map((x) => x[0])')) await step(`calisma-${t}`, `go('home', '${t}')`);
  for (const v of await ev('SETTINGS_TABS.map((x) => x[0])')) await step(`ayarlar-${v.slice(1)}`, `go('${v}')`);
  for (const id of await ev('state.customers.map((c) => c.id)')) {
    await ev(`go('${id}')`);
    for (const t of await ev("[...document.querySelectorAll('#main [data-tab]')].map((x) => x.dataset.tab)")) await step(`${id}-${t}`, click(`#main [data-tab="${t}"]`));
  }

  // Toplu kapatma: Kokpit'in kendi skill'i açık kalır
  await step('uzanti-kapat', `go('Alfa'); ${click('#main [data-tab=uzantilar]')} await new Promise((r) => setTimeout(r, 200)); ${click('[data-ext-close]')}`,
    "document.querySelector('[data-ext-close]:disabled') && !state.extBusy && [...document.querySelectorAll('[data-ext]:checked')].map((x) => x.dataset.name).join() === 'deploy'");
  const all = "[...document.querySelectorAll('[data-ext]:checked')].map((x) => x.dataset.name).join()";
  await step('uzanti-genel-ac', `go('#uzantilar'); await new Promise((r) => setTimeout(r, 200)); ${click('[data-name="tools@synced"]')} await new Promise((r) => setTimeout(r, 200)); ${click('[data-name=docx]')}`, `!state.extBusy && ${all} === 'tools@synced,docx'`);
  await step('uzanti-genel-kapat', click('[data-ext-close-all]'), `${called('uzanti_genel_kapat')} && !state.extBusy && ${all} === ''`);
  await step('uzanti-varsayilan', click('[data-ext-default]'), `${called('uzanti_varsayilan_kaydet')} && state.settings.uzantiKapali && document.querySelector('[data-ext-default]').checked`);

  // Belgeler ağacı SE80 düzeninde: her satır girintisiyle
  const tree = "[...document.querySelectorAll('.docs-tree > *')].map((x) => { const b = x.querySelector('.doc-item') ?? x; return b.style.getPropertyValue('--d') + ' ' + b.querySelector('span:not(.chev)').textContent; })";
  const w = dil === 'en' ? ['Dictionary objects', 'Tables', 'Class library', 'Classes', 'Programs', 'Includes', 'Function groups', 'Function modules'] : ['Sözlük nesneleri', 'Tablolar', 'Sınıf kütüphanesi', 'Sınıflar', 'Programlar', "Include'lar", 'Fonksiyon grupları', 'Fonksiyon modülleri'];
  const want = ['0 ZSD', `1 ${w[0]}`, `2 ${w[1]}`, '3 ZSD_T_LOG', `1 ${w[2]}`, `2 ${w[3]}`, '3 ZCL_SD_ORDER', `1 ${w[4]}`, '2 ZSD_P_ORDER', `3 ${w[5]}`, '4 ZSD_I_ORDER_TOP', '4 ZSD_I_ORDER_CLS',
    `1 ${w[6]}`, '2 ZFG', `3 ${w[7]}`, '4 ZF_SD_X', `3 ${w[5]}`, '4 LZFGTOP', `1 ${w[5]}`, '2 ZSD_I_LONELY_CLS'];
  await step('belge-agaci', `go('Alfa'); ${click('#main [data-tab=belgeler]')}`, `${tree}.join('|').startsWith(${JSON.stringify(want.join('|'))})`);
  await step('belge-include', `${click('.docs-tree [data-obj=ZSD_I_ORDER_CLS]')} await new Promise((r) => setTimeout(r, 100));`, "document.querySelector('.doc-item.obj.active')?.dataset.obj === 'ZSD_I_ORDER_CLS' && document.querySelectorAll('.doc-item.part').length === 2");
  await step('belge-kapat-ac', `${click('.docs-tree .doc-group.pkg')} revealObj(state.customers.find((x) => x.id === 'Alfa'), 'LZFGTOP'); render();`, "document.querySelector('.docs-tree [data-obj=LZFGTOP]')");
  // Paketten alma: kod seçili gelir, tablo gelmez; birkaç programdaki include sorulur
  await step('arsiv-paket', `${click('[data-archive]')} for (let i = 0; i < 40 && !document.querySelector('#ar-q'); i++) { document.querySelector('#modal-root [data-from="SAP-Dev"]')?.click(); await new Promise((r) => setTimeout(r, 50)); } document.querySelector('#ar-q').value = 'ZSD'; document.querySelector('#ar-find').click();`, "document.querySelectorAll('[data-pick]:checked').length === 3 && document.querySelectorAll('[data-pick]').length === 4");
  await step('arsiv-sor', click('#ar-save'), "document.querySelectorAll('[data-main]').length === 2 && !document.querySelector('#ar-save').disabled");
  await step('arsiv-kaydet', `document.querySelectorAll('[data-main]')[1].click(); ${click('#ar-save')}`, `${closed} && CALLS.some((x) => x[0] === 'arsiv_kaydet' && x[1].nesneler.length === 3 && x[1].ana.map((o) => o.name).join() === 'ZSD_P_ORDER,ZSD_P_B')`);

  // Zaman çizgisi ve raporlar
  await step('onceki-gun', `go('home'); ${click('[data-day="1"]')}`, 'state.dayBack === 1');
  await step('gun-raporu', click('[data-day-report]'), dialog('.report table'));
  await step('rapor-kaydet', click('#modal-root [data-save]'), `${called('rapor_kaydet')} && ${closed}`);
  await step('istek-listesi', `go('home', 'degisiklik'); ${click('[data-chg-by=istek]')}`, "document.querySelector('[data-request]')");
  await step('istek-ozeti', click('[data-request]'), dialog('.report table'));
  await step('istek-ozeti-kapat', click('#modal-root [data-no]'), closed);

  // Kod farkı: işaretli metin olduğu gibi görünür, sayfaya karışmaz
  await step('kod-farki', `${click('[data-chg-by=gun]')} ${click('[data-code]')}`, `${dialog('.cmp .add')} && ${dialog('.cmp-skip')} && !${dialog('.cmp code b')}`);
  await step('kod-farki-kapat', click('#modal-root [data-yes]'), closed);

  // Değişiklik silme ve arama
  await ev('window.N = state.changes.length');
  await step('sil-vazgec', `${click('[data-chg-del="0.0"]')} ${click('#modal-root [data-no]')}`, `${closed} && state.changes.length === N`);
  await step('sil', `${click('[data-chg-del="0.0"]')} ${click('#modal-root [data-yes]')}`, 'state.changes.length < N');
  await step('sil-kalici', 'window.N = state.changes.length; await loadUsage();', 'state.changes.length === N');
  await step('ara', "const q = document.querySelector('#chg-q'); q.focus(); q.value = 'stock'; q.dispatchEvent(new Event('input', { bubbles: true }));", "document.activeElement.id === 'chg-q' && state.chgGroups.length && state.chgGroups.flatMap((g) => g.rows).every((r) => r.nesne.includes('STOCK'))");

  // Kural durumu
  await step('durum-onar-sor', `go('#durum'); ${click('[data-status=onar]')}`, dialog());
  await step('durum-onar', click('#modal-root [data-yes]'), `${called('musteri_kur')} && !document.querySelector('[data-status=onar]')`);

  // Ayarların yedeği; dosya seçme penceresi yerine hazır bir dosya verilir
  await step('yedek-al', `go('#ayarlar'); ${click('[data-bundle=al]')} ${click('#modal-root [data-yes]')}`, called('ayar_yedekle'));
  await step('yedek-yukle-sor', `const real = HTMLInputElement.prototype.click;
    HTMLInputElement.prototype.click = function () { if (this.type !== 'file') return real.call(this); const t = new DataTransfer(); t.items.add(new File(['{}'], 'y.json')); this.files = t.files; this.onchange(); };
    ${click('[data-bundle=yukle]')}`, dialog('#rb-set'));
  await step('yedek-yukle', click('#modal-root [type=submit]'), `${called('ayar_yedek_yukle')} && ${dialog('.note.warn')} && state.customers.some((c) => c.id === 'Epsilon')`);
  await step('yedek-yukle-kapat', click('#modal-root [data-yes]'), closed);

  // Klasör ekleme: önce hata, sonra yeniden deneme
  await step('klasor-sor', click('#sidebar [data-add-folder]'), dialog('#fo-name'));
  await step('klasor-hata', click('#modal-root [type=submit]'), `${dialog('.error')}?.textContent.length > 3`);
  await step('klasor-ekle', click('#modal-root [type=submit]'), "state.view === 'New'");

  // ADT'siz sistem: kartın ayrıntısı, paylaşma ve geçiş düğmeleri yok; ekleme formu türe göre değişir
  await step('rfc-kart', `go('Omega'); ${click('#main [data-tab]')} ${click('[data-more]')}`, "!document.querySelector('#main [data-share], #main [data-migrate], #main [data-pkg-edit]')");
  await step('rfc-form', "newSystemForm(null); const k = document.querySelector('#ns-kind'); k.value = 'rfc'; k.dispatchEvent(new Event('change'));", `${dialog('#ns-packages')}.hidden && !${dialog('#ns-http')}.hidden`);
  await step('rfc-ekle', `CALLS.length = 0; for (const [k, v] of [['name', 'Omega'], ['host', '10.0.0.5:3210'], ['user', 'U']]) document.querySelector('#ns-' + k).value = v; ${click('#ns-ok')}`,
    "CALLS.some((x) => x[0] === 'sistem_ekle' && x[1].bilgi.tur === 'rfc' && x[1].bilgi.url === 'http://10.0.0.5:8010' && !x[1].bilgi.paketler.length) && !CALLS.some((x) => x[0] === 'adres_bul') && !document.querySelector('#modal-root .dialog')");
  await step('rfc-tur-kilitli', "newSystemForm(null, [], state.customers.find((c) => c.id === 'Omega'))", `${dialog('#ns-kind')}.disabled && ${dialog('#ns-kind')}.value === 'rfc'`);
  await step('rfc-tur-kapat', click('#modal-root [data-no]'), closed);
  await step('rfc-listeden', "newSystemForm({ ad: 'X', musteri: 'X', host: 'dev.example', instance: '05', rol: 'Dev' }); const k = document.querySelector('#ns-kind'); k.value = 'rfc'; k.dispatchEvent(new Event('change'));", "document.querySelector('#ns-url').value === 'http://dev.example:8005'");
  await step('rfc-geri-adt', "const k = document.querySelector('#ns-kind'); k.value = 'adt'; k.dispatchEvent(new Event('change'));", "document.querySelector('#ns-url').value === 'https://dev.example:44305' && !document.querySelector('#ns-packages').hidden");
  await step('rfc-listeden-kapat', click('#modal-root [data-no]'), closed);

  // Sohbeti sürdürme ve kenar çubuğundan açma
  await step('sohbet', `CALLS.length = 0; go('home'); ${click('#main [data-resume]')}`, "CALLS.some((x) => x[0] === 'calistir' && x[1].oturum)");
  await step('kenar', `CALLS.length = 0; ${click('#nav [data-act=claude]')}`, `${called('calistir')} && state.view === 'home'`);
}

if (shots) fs.mkdirSync(shots, { recursive: true });
const start = Date.now();
const LIMIT = 90000;
try {
  const all = [['tr-acik', { dil: 'tr', dark: false, width: 1320 }], ['en-koyu', { dil: 'en', dark: true, width: 980 }], ['tr-genis', { dil: 'tr', dark: false, width: 2300 }]];
  const late = wait(LIMIT).then(() => bad.push(`deneme ${LIMIT / 1000} saniyede bitmedi`));
  const one = ([name, o]) => run(name, o).catch((e) => bad.push(`${name}: ${e.message}`));
  // Görüntü alınırken sırayla: bilgisayar yavaşsa iki pencere birbirini bekletmesin.
  const work = shots ? all.reduce((p, x) => p.then(() => one(x)), Promise.resolve()) : Promise.all(all.map(one));
  await Promise.race([late, work]);
} finally {
  // Edge asıl işini başka bir süreçte yürütür: süreci durdurmak yetmez, tarayıcıya kapanması söylenir.
  await tab().then((t) => Promise.race([t.send('Browser.close'), wait(2000)])).catch(() => {});
  server.close();
  // Dosyalarını biraz geç bırakır; silinemeyen geçici profil sonucu değiştirmez.
  for (let i = 0; i < 20 && fs.existsSync(profile); i++) { await wait(200); try { fs.rmSync(profile, { recursive: true, force: true }); } catch {} }
}
console.log(bad.length ? `Ekran denemesinde ${bad.length} sorun:\n  ${bad.join('\n  ')}` : `Tamam: ekranlar sorunsuz (${Math.round((Date.now() - start) / 1000)} sn).`);
process.exit(bad.length ? 1 : 0);
