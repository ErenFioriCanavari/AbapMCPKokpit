// İngilizce sözlüğü denetler:  node betikler/dil-denetle.mjs
// Karşılığı olmayan arayüz metinlerini, Rust mesajlarını ve kural metinlerini listeler; eksik varsa hata koduyla biter.
import fs from 'node:fs';
import { createRequire } from 'node:module';

const root = new URL('../', import.meta.url);
const read = (p) => fs.readFileSync(new URL(p, root), 'utf8').replace(/\r\n/g, '\n');
const { dilKur } = createRequire(import.meta.url)('../ui/dil.js');
const { parts, joined } = dilKur(null);
const dict = JSON.parse(read('crates/kokpit/sablon/en.json'));
const all = { ...dict.mesaj, ...dict.arayuz };
const used = new Set();
const missing = [];
const need = (key, where) => { used.add(key); if (!Object.hasOwn(all, key)) missing.push(`${where}  ${key}`); };

// ---------- Arayüz: T`…` ve T('…') ----------

const src = read('ui/app.js');
const lineOf = (i) => src.slice(0, i).split('\n').length;

/** Şablonun sabit parçaları; içteki ${…} atlanır. */
function template(i) {
  const out = [''];
  while (src[i] !== '`') {
    if (src[i] === '\\') { out[out.length - 1] += src.slice(i, i + 2); i += 2; continue; }
    if (src.startsWith('${', i)) { i = skipCode(i + 2); out.push(''); continue; }
    out[out.length - 1] += src[i++];
  }
  return [out.map((s) => s.replace(/\\(.)/g, (_, c) => ({ n: '\n', t: '\t' }[c] ?? c))), i + 1];
}
function skipCode(i) {
  for (let depth = 1; ;) {
    const c = src[i];
    if (c === '`') i = template(i + 1)[1];
    else if (c === "'" || c === '"') i = quoted(i)[1];
    else { depth += c === '{' ? 1 : c === '}' ? -1 : 0; i++; if (!depth) return i; }
  }
}
function quoted(i) {
  const q = src[i++];
  let s = '';
  while (src[i] !== q) { if (src[i] === '\\') i++; s += src[i++]; }
  return [s, i + 1];
}
for (const m of src.matchAll(/(?<![\w$.])T(?:(`)|\((?=['"]))/g)) {
  const text = m[1] ? joined(template(m.index + 2)[0]) : quoted(m.index + 2)[0];
  parts(text, (k) => (need(k, `app.js:${lineOf(m.index)}`), k));
}
for (const m of read('ui/index.html').matchAll(/(?:title|aria-label|placeholder)="([^"]+)"/g)) need(m[1], 'index.html');

// Çeviri işareti unutulmuş Türkçe metinler. Veri olanlar bu listede durur.
const DATA = /^(canlı live|Haftalık|Diğer|<.*>|Açık|şifre|Türkçe|Nesne işlemi|Sınıf|Fonksiyon grubu)$/;
const groups = src.slice(src.indexOf('const OBJ_GROUPS'), src.indexOf(']];', src.indexOf('const OBJ_GROUPS')));
src.split('\n').forEach((l, n) => {
  if (/^\s*(\/\/|\/?\*)/.test(l) || groups.includes(l.trim().slice(0, 40))) return;
  for (const m of l.replace(/\/\/ .*$/, '').matchAll(/(?<!T\()'((?:[^'\\]|\\.)*)'/g)) {
    if (/^[^`${}]*$/.test(m[1]) && /[çğıöşüÇĞİÖŞÜ]/.test(m[1]) && !DATA.test(m[1]) && /[(\[,:?=] ?$/.test(l.slice(0, m.index))) missing.push(`app.js:${n + 1}  işaretsiz: ${m[1]}`);
  }
});

// ---------- Rust mesajları ve kural listesi ----------

// Dosyaya yazılan veya dosyada aranan metinler ekrana mesaj olarak gelmez.
const FILE_TEXT = /^\{"settings|\n|^\||^#|^- |^[<{`]|KOKPIT|MCP bağlantı|^MÜŞTERİ$|^İ|^—$|drive|^(Müşteri|Şirket içi) sistem|^Bağlantı:$|^(canlı sistem|test sistemi|geliştirme sistemi)$|dosyasında$|^ Salt okunurdur|^geliş$|^(veri öğesi|arama yardımı|yapı|sınıf|arayüz|Tür|Modül|İş|Kayıt|Sınıf|Yapı|Sözlük|Mesaj sınıfı|MCP sunucusu|Diğer)$|^\ufeff|söz dizimi|^SAP Kokpit başlatılamadı$|^Edit\(|^yazan: SAP|^Konusu işe uyuyorsa$|^Genel kurallar \(|^Uyulacak kurallar ve|^ (Değişken `LV_|`PP` yerine|Biçimi: `)|^<GELİŞTİRİCİ>$|^(Şablon|henüz uygulama yok|UI5 deploy aracı|SAPUI5 sürümü \(sistem\)|Uygulama notları|Müşteri profili)$|^ \(paylaşılan:|^Bu müşterinin (UI5 mimarisi|iş süreçleri):|^Ortak kurallardan \(|^_Uygulama yok|^\*\*(Her iş|SAP veya kod işi)\*\*:|^Arşivleme, kodu/;
// soap.rs'nin iletileri "Bağlantıyı dene" sonucunda görünür.
for (const f of [...fs.readdirSync(new URL('crates/kokpit/src/', root)), '../../rfc/src/soap.rs']) {
  const code = read(`crates/kokpit/src/${f}`).split(/\n(?=#\[cfg\(test\)\]\n(?:pub(?:\(crate\))? )?mod )/)[0].replace(/^\s*\/\/.*$/gm, '').replace(/'\\?"'/g, '0');
  for (const m of code.matchAll(/\br(#*)"([^]*?)"\1(?!#)|"((?:[^"\\]|\\[^])*)"/g)) {
    const s = m[2] ?? m[3].replace(/\\u\{([0-9a-f]+)\}/gi, (_, h) => String.fromCodePoint(parseInt(h, 16))).replace(/\\\n\s*/g, '').replace(/\\(.)/g, (_, c) => ({ n: '\n', r: '\n', t: '\t' }[c] ?? c));
    if (!/[çğıöşüÇĞİÖŞÜ]/.test(s) || FILE_TEXT.test(s)) continue;
    let n = 0;
    need(s.replace(/\{[^{}]*\}/g, () => `{${n++}}`).trim(), f);
  }
}
const rules = JSON.parse(read('crates/kokpit/sablon/rules-catalog.json'));
for (const t of [...rules.categories, ...rules.rules.flatMap((r) => [r.title, r.description])]) need(t, 'rules-catalog.json');

const extra = Object.keys(dict.arayuz).filter((k) => !used.has(k));
if (extra.length) console.log(`Arayüzde kullanılmayan ${extra.length} karşılık:\n  ${extra.join('\n  ')}`);
console.log(missing.length ? `İngilizcesi olmayan ${missing.length} metin:\n  ${missing.join('\n  ')}` : `Tamam: ${used.size} metnin hepsinin İngilizcesi var.`);
process.exitCode = missing.length ? 1 : 0;
