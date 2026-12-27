#!/usr/bin/env node
// ui5-sync.mjs — UI5 uygulamasını SAP sistemindeki (BSP) halinden yerele çeker.
//
// Kullanım (workspace kökünden):
//   node .ai-rules/shared/tools/ui5-sync.mjs fetch    <uygulama>             sistemden indir + karşılaştır
//   node .ai-rules/shared/tools/ui5-sync.mjs diff     <uygulama> <dosya>     tek dosyanın farkı (fetch sonrası)
//   node .ai-rules/shared/tools/ui5-sync.mjs apply    <uygulama>             yedekle + webapp'ı güncelle (fetch sonrası)
//   node .ai-rules/shared/tools/ui5-sync.mjs metadata <uygulama>             $metadata → webapp/localService/metadata.xml
//   node .ai-rules/shared/tools/ui5-sync.mjs info     <uygulama>             sistemdeki dosya sayısı ve en yeni zaman damgası
//   node .ai-rules/shared/tools/ui5-sync.mjs new      <klasör> --bsp <ad>    sistemde olup yerelde olmayan uygulamayı yeni klasöre indirir
//
// Seçenekler:  --insecure  (self-signed sertifika; ui5-deploy.yaml'da ignoreCertError: true ise kendiliğinden açılır)
//
// Yöntem: GET /sap/bc/ui5_ui5/sap/<bsp>/sap-ui-cachebuster-info.json → dosya listesi.
//         .js dosyaları için okunabilir "-dbg" sürümü indirilir ve asıl adla kaydedilir.
//         Component-preload.js, *.map ve -dbg dosyalarının kendisi atlanır.
//
// Kimlik bilgisi: ui5-deploy.yaml → credentials (username/password: env:DEGISKEN) → ortam değişkeni veya
//                 <uygulama>/.env, <workspace>/.env. Yoksa UI5SYNC_USER / UI5SYNC_PASSWORD.
//                 Kimlik bilgisi hiçbir yere yazılmaz, ekrana basılmaz.
//
// Bağımlılık yok; Node 18+.

import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import https from 'node:https';

const KOK = process.cwd();
const DURUM = path.join(KOK, '.ai-state');

// ---------------------------------------------------------------------------
// Yardımcılar
// ---------------------------------------------------------------------------
function hata(mesaj, kod = 1) {
  process.stderr.write(`HATA: ${mesaj}\n`);
  process.exit(kod);
}

function oku(yol) {
  return fs.readFileSync(yol, 'utf8');
}

function varMi(yol) {
  return fs.existsSync(yol);
}

function klasorOlustur(yol) {
  fs.mkdirSync(yol, { recursive: true });
}

function sil(yol) {
  if (varMi(yol)) fs.rmSync(yol, { recursive: true, force: true });
}

function dosyalariListele(kok, alt = '') {
  const sonuc = [];
  const tam = path.join(kok, alt);
  if (!varMi(tam)) return sonuc;
  for (const girdi of fs.readdirSync(tam, { withFileTypes: true })) {
    const goreli = alt ? `${alt}/${girdi.name}` : girdi.name;
    if (girdi.isDirectory()) sonuc.push(...dosyalariListele(kok, goreli));
    else if (girdi.isFile()) sonuc.push(goreli);
  }
  return sonuc;
}

function kopyala(kaynak, hedef) {
  klasorOlustur(path.dirname(hedef));
  fs.copyFileSync(kaynak, hedef);
}

function klasorKopyala(kaynak, hedef) {
  for (const f of dosyalariListele(kaynak)) kopyala(path.join(kaynak, f), path.join(hedef, f));
}

function envDosyasiOku(yol) {
  const degerler = {};
  if (!varMi(yol)) return degerler;
  for (const satir of oku(yol).split(/\r?\n/)) {
    const m = satir.match(/^\s*(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)\s*$/);
    if (!m) continue;
    let v = m[2];
    if ((v.startsWith('"') && v.endsWith('"')) || (v.startsWith("'") && v.endsWith("'"))) v = v.slice(1, -1);
    degerler[m[1]] = v;
  }
  return degerler;
}

// .properties dosyalarındaki \uXXXX kaçışlarını çözer (ui5 build Türkçe karakterleri kaçışlar).
function propertiesCoz(metin) {
  return metin.replace(/\\u([0-9a-fA-F]{4})/g, (_, h) => String.fromCharCode(parseInt(h, 16)));
}

function normalize(metin, dosya) {
  let m = metin.replace(/^﻿/, '').replace(/\r\n/g, '\n');
  if (dosya.endsWith('.properties')) m = propertiesCoz(m);
  return m.split('\n').map((s) => s.replace(/[ \t]+$/, '')).join('\n').replace(/\n+$/, '');
}

function dbgAdi(dosya) {
  const dizin = path.posix.dirname(dosya);
  const ad = path.posix.basename(dosya);
  const nokta = ad.indexOf('.');
  if (nokta < 0) return null;
  const dbg = `${ad.slice(0, nokta)}-dbg${ad.slice(nokta)}`;
  return dizin === '.' ? dbg : `${dizin}/${dbg}`;
}

// ---------------------------------------------------------------------------
// Yapılandırma
// ---------------------------------------------------------------------------
function yamlBlokDegeri(metin, blok, anahtar) {
  const satirlar = metin.split(/\r?\n/);
  let icinde = false;
  let girinti = -1;
  for (const satir of satirlar) {
    if (/^\s*(#.*)?$/.test(satir)) continue;
    const g = satir.match(/^(\s*)/)[1].length;
    const bm = satir.match(/^(\s*)([A-Za-z_]+):\s*$/);
    if (bm && bm[2] === blok) {
      icinde = true;
      girinti = bm[1].length;
      continue;
    }
    if (icinde && g <= girinti) icinde = false;
    if (icinde) {
      const km = satir.match(/^\s*([A-Za-z_]+):\s*["']?([^"'#]*?)["']?\s*(#.*)?$/);
      if (km && km[1] === anahtar) return km[2].trim();
    }
  }
  return '';
}

function agentsDegeri(etiket) {
  const yol = path.join(KOK, 'AGENTS.md');
  if (!varMi(yol)) return '';
  const re = new RegExp(`^\\|\\s*${etiket.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\|\\s*([^|]+?)\\s*\\|`, 'm');
  const m = oku(yol).match(re);
  if (!m) return '';
  const v = m[1].replace(/`/g, '').trim();
  return v.startsWith('<') ? '' : v;
}

function yapilandirma(uygulama, secenekler, yeniBsp = '') {
  const appYol = path.join(KOK, uygulama);
  const webapp = path.join(appYol, 'webapp');
  if (!yeniBsp && !varMi(path.join(webapp, 'manifest.json'))) {
    hata(`'${uygulama}' bir UI5 uygulama klasörü değil (webapp/manifest.json yok). Komut workspace kökünden çalıştırılmalı.`);
  }

  const manifest = yeniBsp ? {} : JSON.parse(oku(path.join(webapp, 'manifest.json')));
  const deployYol = path.join(appYol, 'ui5-deploy.yaml');
  const yaml = varMi(deployYol) ? oku(deployYol) : '';

  let url = yaml ? yamlBlokDegeri(yaml, 'target', 'url') : '';
  let client = yaml ? yamlBlokDegeri(yaml, 'target', 'client') : '';
  let bsp = yeniBsp || (yaml ? yamlBlokDegeri(yaml, 'app', 'name') : '');

  if (!url) url = agentsDegeri('ADT URL');
  if (!client) client = (agentsDegeri('Client / dil').split('/')[0] || '').trim();
  if (!bsp) {
    const abapUri = manifest['sap.platform.abap']?.uri || '';
    const m = abapUri.match(/\/sap\/bc\/ui5_ui5\/sap\/([^/]+)/i);
    if (m) bsp = m[1];
  }
  if (!url) hata('Sistem adresi bulunamadı (ui5-deploy.yaml → target.url veya AGENTS.md → ADT URL).');
  if (!bsp) hata('BSP adı bulunamadı (ui5-deploy.yaml → app.name veya manifest → sap.platform.abap.uri).');

  const insecure =
    secenekler.insecure ||
    process.env.UI5SYNC_INSECURE === '1' ||
    /ignoreCertErrors?:\s*true/i.test(yaml);

  // Kimlik bilgisi
  const env = { ...envDosyasiOku(path.join(KOK, '.env')), ...envDosyasiOku(path.join(appYol, '.env')), ...process.env };
  const kullaniciRef = (yaml.match(/username:\s*env:([A-Za-z0-9_]+)/) || [])[1];
  const sifreRef = (yaml.match(/password:\s*env:([A-Za-z0-9_]+)/) || [])[1];
  const kullanici = (kullaniciRef && env[kullaniciRef]) || env.UI5SYNC_USER || '';
  const sifre = (sifreRef && env[sifreRef]) || env.UI5SYNC_PASSWORD || '';
  if (!kullanici || !sifre) {
    const adlar = kullaniciRef && sifreRef ? `${kullaniciRef} / ${sifreRef}` : 'UI5SYNC_USER / UI5SYNC_PASSWORD';
    hata(
      `SAP kimlik bilgisi bulunamadı. Kullanıcı şunlardan birini yapmalı:\n` +
        `  - ${uygulama}\\.env dosyasına ${adlar} değişkenlerini eklemek, veya\n` +
        `  - bu değişkenleri ortam değişkeni olarak tanımlamak.\n` +
        `Ajan .env dosyasını okumaz ve kimlik bilgisini yazmaz.`,
      3
    );
  }

  const bspYolu = bsp.startsWith('/')
    ? `/sap/bc/ui5_ui5${bsp.toLowerCase()}`
    : `/sap/bc/ui5_ui5/sap/${bsp.toLowerCase()}`;

  return {
    uygulama,
    appYol,
    webapp,
    manifest,
    taban: url.replace(/\/+$/, ''),
    client,
    bsp,
    bspYolu,
    insecure,
    yetki: 'Basic ' + Buffer.from(`${kullanici}:${sifre}`).toString('base64'),
    tmp: path.join(DURUM, 'tmp', uygulama),
    yedek: path.join(DURUM, 'backups', uygulama),
  };
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------
function getir(ay, yol, { ikili = false } = {}) {
  const ayrac = yol.includes('?') ? '&' : '?';
  const tam = new URL(ay.taban + yol + (ay.client ? `${ayrac}sap-client=${encodeURIComponent(ay.client)}` : ''));
  const modul = tam.protocol === 'http:' ? http : https;
  const secenek = {
    method: 'GET',
    headers: { Authorization: ay.yetki, Accept: '*/*' },
  };
  if (tam.protocol === 'https:' && ay.insecure) secenek.rejectUnauthorized = false;

  return new Promise((coz, reddet) => {
    const istek = modul.request(tam, secenek, (yanit) => {
      const parcalar = [];
      yanit.on('data', (p) => parcalar.push(p));
      yanit.on('end', () => {
        const govde = Buffer.concat(parcalar);
        if (yanit.statusCode >= 200 && yanit.statusCode < 300) {
          coz(ikili ? govde : govde.toString('utf8'));
        } else {
          const e = new Error(`HTTP ${yanit.statusCode} — ${tam.pathname}`);
          e.durum = yanit.statusCode;
          reddet(e);
        }
      });
    });
    istek.on('error', (e) => {
      if (/certificate|self[- ]signed|UNABLE_TO_VERIFY/i.test(e.message)) {
        e.message += ' — Sertifika doğrulanamadı. Self-signed ise --insecure kullanın veya NODE_EXTRA_CA_CERTS ile kurum CA dosyasını verin.';
      }
      reddet(e);
    });
    istek.setTimeout(60000, () => istek.destroy(new Error(`Zaman aşımı — ${tam.pathname}`)));
    istek.end();
  });
}

async function sinirliParalel(ogeler, sinir, is) {
  const sonuc = new Array(ogeler.length);
  let i = 0;
  async function isci() {
    while (i < ogeler.length) {
      const n = i++;
      sonuc[n] = await is(ogeler[n], n);
    }
  }
  await Promise.all(Array.from({ length: Math.min(sinir, ogeler.length) }, isci));
  return sonuc;
}

async function cachebuster(ay) {
  let metin;
  try {
    metin = await getir(ay, `${ay.bspYolu}/sap-ui-cachebuster-info.json`);
  } catch (e) {
    if (e.durum === 401) hata('Sistem kimlik bilgisini reddetti (HTTP 401).');
    if (e.durum === 404) hata(`BSP bulunamadı veya cachebuster bilgisi yok (HTTP 404): ${ay.bspYolu}`);
    hata(e.message);
  }
  let json;
  try {
    json = JSON.parse(metin);
  } catch {
    hata('sap-ui-cachebuster-info.json okunamadı (JSON değil). Oturum/giriş sayfası dönmüş olabilir.');
  }
  return json;
}

function indirilecekler(liste) {
  const tum = Object.keys(liste).filter((k) => k.includes('.') || k.includes('/'));
  const kume = new Set(tum);
  const sonuc = [];
  for (const dosya of tum) {
    if (dosya === 'sap-ui-cachebuster-info.json') continue;
    if (dosya.endsWith('.map')) continue;
    if (/-dbg\./.test(path.posix.basename(dosya))) continue;
    if (/(^|\/)(Component-preload|library-preload)(\.[a-z]+)?\.js$/i.test(dosya)) continue;
    if (/-preload\.js$/i.test(dosya)) continue;
    let kaynak = dosya;
    if (dosya.endsWith('.js')) {
      const dbg = dbgAdi(dosya);
      if (dbg && kume.has(dbg)) kaynak = dbg;
    }
    sonuc.push({ dosya, kaynak });
  }
  return sonuc.sort((a, b) => a.dosya.localeCompare(b.dosya));
}

// ---------------------------------------------------------------------------
// Komutlar
// ---------------------------------------------------------------------------
async function fetchKomutu(ay) {
  const liste = await cachebuster(ay);
  const isler = indirilecekler(liste);
  if (!isler.length) hata('Sistemde indirilecek dosya bulunamadı.');

  sil(ay.tmp);
  const hedefWebapp = path.join(ay.tmp, 'webapp');
  klasorOlustur(hedefWebapp);

  const hatalar = [];
  await sinirliParalel(isler, 6, async ({ dosya, kaynak }) => {
    try {
      const ikili = !/\.(js|json|xml|properties|html|css|txt|md|yaml|yml|svg|less)$/i.test(dosya);
      const govde = await getir(ay, `${ay.bspYolu}/${kaynak.split('/').map(encodeURIComponent).join('/')}`, { ikili });
      const hedef = path.join(hedefWebapp, ...dosya.split('/'));
      klasorOlustur(path.dirname(hedef));
      if (ikili) fs.writeFileSync(hedef, govde);
      else fs.writeFileSync(hedef, dosya.endsWith('.properties') ? propertiesCoz(govde) : govde, 'utf8');
    } catch (e) {
      hatalar.push(`${dosya}: ${e.message}`);
    }
  });
  if (hatalar.length) {
    sil(ay.tmp);
    hata(`Bazı dosyalar indirilemedi:\n  ${hatalar.join('\n  ')}`);
  }

  const uzak = isler.map((x) => x.dosya);
  const yerel = new Set(dosyalariListele(ay.webapp));
  const eklenecek = [];
  const degisecek = [];
  const ayni = [];
  for (const f of uzak) {
    const y = path.join(ay.webapp, ...f.split('/'));
    if (!yerel.has(f)) {
      eklenecek.push(f);
      continue;
    }
    const u = path.join(hedefWebapp, ...f.split('/'));
    const metinMi = /\.(js|json|xml|properties|html|css|txt|md|yaml|yml|svg|less)$/i.test(f);
    const esit = metinMi
      ? normalize(oku(y), f) === normalize(oku(u), f)
      : Buffer.compare(fs.readFileSync(y), fs.readFileSync(u)) === 0;
    (esit ? ayni : degisecek).push(f);
  }
  const uzakKume = new Set(uzak);
  const yalnizYerel = [...yerel].filter((f) => !uzakKume.has(f)).sort();

  const ozet = {
    uygulama: ay.uygulama,
    bsp: ay.bsp,
    zaman: new Date().toISOString(),
    eklenecek,
    degisecek,
    ayni: ayni.length,
    yalnizYerel,
  };

  console.log(`Uygulama : ${ay.uygulama}`);
  console.log(`BSP      : ${ay.bsp}`);
  console.log(`Sistemde : ${uzak.length} dosya (aynı: ${ayni.length})`);

  if (!eklenecek.length && !degisecek.length) {
    sil(ay.tmp);
    console.log('\nFARK YOK — yereldeki webapp sistemdekiyle aynı. Geçici dosyalar silindi.');
    return;
  }

  fs.writeFileSync(path.join(ay.tmp, 'sync-ozet.json'), JSON.stringify(ozet, null, 2), 'utf8');
  console.log('\nFARK VAR');
  if (degisecek.length) {
    console.log(`\nDeğişecek (${degisecek.length}):`);
    degisecek.forEach((f) => console.log(`  ~ ${f}`));
  }
  if (eklenecek.length) {
    console.log(`\nEklenecek (${eklenecek.length}):`);
    eklenecek.forEach((f) => console.log(`  + ${f}`));
  }
  if (yalnizYerel.length) {
    console.log(`\nYalnızca yerelde (silinmeyecek) (${yalnizYerel.length}):`);
    yalnizYerel.forEach((f) => console.log(`  = ${f}`));
  }
  console.log(`\nAyrıntı: node .ai-rules/shared/tools/ui5-sync.mjs diff ${ay.uygulama} <dosya>`);
  console.log(`Uygulamak için (onaydan sonra): node .ai-rules/shared/tools/ui5-sync.mjs apply ${ay.uygulama}`);
}

function satirFarki(a, b) {
  const n = a.length;
  const m = b.length;
  if (n * m > 4_000_000) return null;
  const lcs = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      lcs[i][j] = a[i] === b[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
    }
  }
  const cikti = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      cikti.push({ t: ' ', s: a[i], i: i + 1 });
      i++;
      j++;
    } else if (lcs[i + 1][j] >= lcs[i][j + 1]) {
      cikti.push({ t: '-', s: a[i], i: i + 1 });
      i++;
    } else {
      cikti.push({ t: '+', s: b[j], i: j + 1 });
      j++;
    }
  }
  while (i < n) cikti.push({ t: '-', s: a[i], i: ++i });
  while (j < m) cikti.push({ t: '+', s: b[j], i: ++j });
  return cikti;
}

function diffKomutu(ay, dosya) {
  if (!dosya) hata('Dosya yolu verilmedi (webapp\'a göre göreli, ör. controller/Main.controller.js).');
  const goreli = dosya.replace(/\\/g, '/').replace(/^webapp\//, '');
  const u = path.join(ay.tmp, 'webapp', ...goreli.split('/'));
  const y = path.join(ay.webapp, ...goreli.split('/'));
  if (!varMi(u)) hata(`İndirilmiş dosya yok: ${goreli} (önce fetch çalıştırın).`);
  if (!varMi(y)) {
    console.log(`Yeni dosya (yerelde yok): ${goreli}\n`);
    console.log(oku(u));
    return;
  }
  const a = normalize(oku(y), goreli).split('\n');
  const b = normalize(oku(u), goreli).split('\n');
  const fark = satirFarki(a, b);
  console.log(`--- yerel   webapp/${goreli}`);
  console.log(`+++ sistem  webapp/${goreli}`);
  if (!fark) {
    console.log(`Dosya karşılaştırma için çok büyük (yerel ${a.length}, sistem ${b.length} satır).`);
    return;
  }
  const baglam = 3;
  const goster = new Set();
  fark.forEach((s, k) => {
    if (s.t !== ' ') for (let d = -baglam; d <= baglam; d++) goster.add(k + d);
  });
  let onceki = -2;
  fark.forEach((s, k) => {
    if (!goster.has(k)) return;
    if (k !== onceki + 1) console.log('@@');
    console.log(`${s.t} ${s.s}`);
    onceki = k;
  });
  const eklenen = fark.filter((s) => s.t === '+').length;
  const silinen = fark.filter((s) => s.t === '-').length;
  console.log(`\nÖzet: +${eklenen} / -${silinen} satır`);
}

function applyKomutu(ay) {
  const ozetYol = path.join(ay.tmp, 'sync-ozet.json');
  if (!varMi(ozetYol)) hata('Uygulanacak indirme yok. Önce fetch çalıştırın.');
  const ozet = JSON.parse(oku(ozetYol));
  const kaynakWebapp = path.join(ay.tmp, 'webapp');

  // Tek yedek: önceki yedek silinir
  sil(ay.yedek);
  klasorOlustur(ay.yedek);
  klasorKopyala(ay.webapp, path.join(ay.yedek, 'webapp'));
  fs.writeFileSync(
    path.join(ay.yedek, 'yedek-bilgi.json'),
    JSON.stringify({ uygulama: ay.uygulama, zaman: new Date().toISOString(), kaynak: 'ui5-sync apply öncesi' }, null, 2),
    'utf8'
  );

  for (const f of [...ozet.degisecek, ...ozet.eklenecek]) {
    kopyala(path.join(kaynakWebapp, ...f.split('/')), path.join(ay.webapp, ...f.split('/')));
  }
  sil(ay.tmp);

  console.log(`Uygulandı: ${ay.uygulama}`);
  console.log(`  Değişen : ${ozet.degisecek.length}`);
  console.log(`  Eklenen : ${ozet.eklenecek.length}`);
  console.log(`  Yalnızca yerelde kalan (dokunulmadı): ${ozet.yalnizYerel.length}`);
  console.log(`Yedek: ${path.relative(KOK, path.join(ay.yedek, 'webapp'))}`);
}

async function yeniKomutu(ay) {
  if (varMi(ay.webapp)) {
    hata(`'${ay.uygulama}' klasöründe zaten webapp var. Mevcut uygulamayı güncellemek için fetch/apply kullanın.`);
  }
  await fetchKomutu(ay);
  const ozetYol = path.join(ay.tmp, 'sync-ozet.json');
  if (!varMi(ozetYol)) hata('Sistemden indirilen dosya yok.');
  const ozet = JSON.parse(oku(ozetYol));
  const kaynakWebapp = path.join(ay.tmp, 'webapp');
  for (const f of ozet.eklenecek) {
    kopyala(path.join(kaynakWebapp, ...f.split('/')), path.join(ay.webapp, ...f.split('/')));
  }
  sil(ay.tmp);
  if (!varMi(path.join(ay.webapp, 'manifest.json'))) {
    hata(`İndirilen dosyalar arasında manifest.json yok; '${ay.uygulama}/webapp' elle kontrol edilmeli.`);
  }
  console.log(`\nYeni uygulama oluşturuldu: ${ay.uygulama}/webapp (${ozet.eklenecek.length} dosya)`);
  console.log('Sonraki adım: workspace AGENTS.md uygulama tablosunu yenile (app-sync skill\'i adım 4).');
}

async function metadataKomutu(ay) {
  const ds = ay.manifest['sap.app']?.dataSources || {};
  const ana = ds.mainService || Object.values(ds).find((d) => !d.type || d.type === 'OData');
  if (!ana?.uri) hata('manifest.json → sap.app.dataSources içinde OData servisi bulunamadı.');
  const uri = ana.uri.endsWith('/') ? ana.uri : `${ana.uri}/`;
  let xml;
  try {
    xml = await getir(ay, `${uri}$metadata`);
  } catch (e) {
    if (e.durum === 401) hata('Sistem kimlik bilgisini reddetti (HTTP 401).');
    hata(e.message);
  }
  if (!/<edmx:Edmx/i.test(xml)) hata('Dönen içerik metadata değil (edmx:Edmx yok). Giriş sayfası dönmüş olabilir.');

  const yerelYol = path.join(ay.webapp, ...(ana.settings?.localUri || 'localService/metadata.xml').split('/'));
  const eski = varMi(yerelYol) ? oku(yerelYol) : '';
  if (normalize(eski, 'x.xml') === normalize(xml, 'x.xml')) {
    console.log(`metadata.xml güncel (${path.relative(KOK, yerelYol)}). Değişiklik yok.`);
    return;
  }
  klasorOlustur(path.dirname(yerelYol));
  fs.writeFileSync(yerelYol, xml, 'utf8');
  const a = normalize(eski, 'x.xml').split('\n');
  const b = normalize(xml, 'x.xml').split('\n');
  const fark = satirFarki(a, b);
  const ozet = fark
    ? `+${fark.filter((s) => s.t === '+').length} / -${fark.filter((s) => s.t === '-').length} satır`
    : `${a.length} → ${b.length} satır`;
  console.log(`metadata.xml güncellendi: ${path.relative(KOK, yerelYol)} (${ozet})`);
  console.log(`Servis: ${uri}`);
}

async function infoKomutu(ay) {
  const liste = await cachebuster(ay);
  const dosyalar = Object.entries(liste).filter(([k]) => k.includes('.') || k.includes('/'));
  let enYeni = '';
  let enYeniDosya = '';
  for (const [k, v] of dosyalar) {
    if (typeof v === 'string' && /^\d{14}$/.test(v) && v > enYeni) {
      enYeni = v;
      enYeniDosya = k;
    }
  }
  const bicim = enYeni
    ? `${enYeni.slice(6, 8)}.${enYeni.slice(4, 6)}.${enYeni.slice(0, 4)} ${enYeni.slice(8, 10)}:${enYeni.slice(10, 12)}:${enYeni.slice(12, 14)}`
    : '-';
  console.log(`Uygulama        : ${ay.uygulama}`);
  console.log(`BSP             : ${ay.bsp}`);
  console.log(`Sistemde dosya  : ${dosyalar.length}`);
  console.log(`En yeni dosya   : ${enYeniDosya || '-'} (${bicim}, sistem saati)`);
}

// ---------------------------------------------------------------------------
// Giriş
// ---------------------------------------------------------------------------
const argumanlar = process.argv.slice(2);
const secenekler = { insecure: argumanlar.includes('--insecure') };
const bspIndeks = argumanlar.indexOf('--bsp');
const yeniBsp = bspIndeks >= 0 ? (argumanlar[bspIndeks + 1] || '') : '';
const konumsal = argumanlar.filter((a, i) => !a.startsWith('--') && !(bspIndeks >= 0 && i === bspIndeks + 1));
const [komut, uygulama, dosya] = konumsal;

const KOMUTLAR = ['fetch', 'diff', 'apply', 'metadata', 'info', 'new'];
if (!KOMUTLAR.includes(komut) || !uygulama) {
  console.log('Kullanım: node .ai-rules/shared/tools/ui5-sync.mjs <fetch|diff|apply|metadata|info|new> <uygulama> [dosya] [--bsp <ad>] [--insecure]');
  process.exit(komut ? 1 : 0);
}
if (/[\\/]/.test(uygulama.replace(/[\\/]+$/, '')) || uygulama.startsWith('.')) {
  hata('Uygulama adı workspace kökündeki klasör adı olmalı (ör. bakimonarim).');
}

const uygulamaAdi = uygulama.replace(/[\\/]+$/, '');

try {
  if (komut === 'diff' || komut === 'apply') {
    // Ağ erişimi gerekmez; kimlik bilgisi istenmez.
    const appYol = path.join(KOK, uygulamaAdi);
    const ay = {
      uygulama: uygulamaAdi,
      webapp: path.join(appYol, 'webapp'),
      tmp: path.join(DURUM, 'tmp', uygulamaAdi),
      yedek: path.join(DURUM, 'backups', uygulamaAdi),
    };
    if (!varMi(path.join(ay.webapp, 'manifest.json'))) hata(`'${uygulamaAdi}' bir UI5 uygulama klasörü değil.`);
    if (komut === 'diff') diffKomutu(ay, dosya);
    else applyKomutu(ay);
  } else if (komut === 'new') {
    if (!/^[A-Za-z0-9_\-\/]+$/.test(yeniBsp)) hata("Yeni uygulama için --bsp <BSP adı> verilmeli (ör. --bsp zpm_bakim).");
    if (!/^[a-z0-9][a-z0-9_-]*$/.test(uygulamaAdi)) hata('Klasör adı küçük harf, rakam, - ve _ içermeli (ör. bakimonarim).');
    await yeniKomutu(yapilandirma(uygulamaAdi, secenekler, yeniBsp));
  } else {
    const ay = yapilandirma(uygulamaAdi, secenekler);
    if (komut === 'fetch') await fetchKomutu(ay);
    else if (komut === 'metadata') await metadataKomutu(ay);
    else await infoKomutu(ay);
  }
} catch (e) {
  hata(e.message || String(e));
}
