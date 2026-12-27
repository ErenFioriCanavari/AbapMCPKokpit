'use strict';
// Arayüz dili. Metinler kodda Türkçe durur; İngilizcesi `sablon/en.json` sözlüğünden gelir (Rust'taki `dil` komutu verir).
//   T`…`, T('…') : koddaki sabit metin. Araya konan değerler (müşteri adı vb.) çevrilmez.
//   TR(metin)    : Rust'tan veya sunucudan gelen hazır mesaj. Kalıbı sözlükte varsa çevrilir.
// Sözlükte {0}, {1} araya konan değerlerdir; {0:day|days} sayıya göre tekil/çoğul seçer. Eksik metin Türkçe görünür.
// `node betikler/dil-denetle.mjs` eksik ve kullanılmayan karşılıkları listeler.

const dilKur = (sozluk) => {
  const INLINE = /^<\/?(b|code|br|em|i|kbd|strong|a)\b/i;
  const LETTER = /\p{L}/u;
  const tidy = (s) => s.replace(/\s+/g, ' ').trim();

  /** Metindeki çevrilecek parçaları `fn` ile değiştirir: etiketler arasındaki yazılar ve title, aria-label, placeholder. */
  function parts(html, fn) {
    let out = '';
    let buf = '';
    const flush = () => {
      const key = tidy(buf);
      if (LETTER.test(key.replace(/<[^>]*>|\{\d+\}/g, ''))) {
        const lead = buf.match(/^\s*/)[0];
        out += lead + local(key, fn) + buf.slice(lead.length).match(/\s*$/)[0];
      } else out += buf;
      buf = '';
    };
    for (const [x] of html.matchAll(/<\/?[a-zA-Z][^>]*>|[^<]+|</g)) {
      if (!/^<\/?[a-zA-Z]/.test(x)) { buf += x; continue; }
      const tag = x.replace(/\b(title|aria-label|placeholder)="([^"]*)"/g, (m, name, v) => (LETTER.test(v.replace(/\{\d+\}/g, '')) ? `${name}="${local(tidy(v), fn)}"` : m));
      if (INLINE.test(x)) buf += tag; else { flush(); out += tag; }
    }
    flush();
    return out;
  }

  /** Anahtarda değerler 0'dan numaralanır; çeviriden sonra şablondaki numaralarına döner. */
  function local(key, fn) {
    const nums = [];
    const k = key.replace(/\{(\d+)\}/g, (_, n) => `{${nums.includes(n) ? nums.indexOf(n) : nums.push(n) - 1}}`);
    return fn(k).replace(/\{(\d+)(:[^}]*)?\}/g, (_, n, plural = '') => `{${nums[n]}${plural}}`);
  }

  const fill = (text, v) => text.replace(/\{(\d+)(?::([^|}]*)\|([^}]*))?\}/g, (_, n, one, many) => (one === undefined ? v[n] : Number(v[n]) === 1 ? one : many));
  const joined = (s) => s.map((x, i) => (i ? `{${i - 1}}` : '') + x).join('');

  if (!sozluk) return { T: (s, ...v) => (Array.isArray(s) ? String.raw({ raw: s }, ...v) : s), TR: (s) => s, parts, joined };

  const all = { ...sozluk.mesaj, ...sozluk.arayuz };
  const word = (k) => all[k] ?? k;
  const cache = new Map();
  const compiled = (s) => {
    if (!cache.has(s)) cache.set(s, parts(typeof s === 'string' ? s : joined(s), word));
    return cache.get(s);
  };

  // En çok sabit harfi olan kalıp önce denenir.
  const fixed = (k) => k.replace(/\{\d+\}/g, '').length;
  const patterns = Object.keys(sozluk.mesaj).filter((k) => /\{\d+\}/.test(k)).sort((a, b) => fixed(b) - fixed(a))
    .map((k) => [new RegExp(`^${k.replace(/[.*+?^$()|[\]\\]/g, '\\$&').replace(/\{\d+\}/g, '([^]*?)')}$`), sozluk.mesaj[k]]);

  function whole(s) {
    if (Object.hasOwn(all, s)) return all[s];
    for (const [re, en] of patterns) {
      const m = s.match(re);
      if (m) return fill(en, m.slice(1).map((x) => TR(x)));
    }
    return null;
  }

  function TR(v) {
    if (typeof v !== 'string' || !LETTER.test(v)) return v;
    const s = v.trim();
    const hit = whole(s);
    if (hit !== null) return v.replace(s, () => hit);
    // Birden çok cümle birleştirilmişse her biri ayrı aranır.
    const bits = v.split(/((?<=[.!?…)])\s+|; |\n)/);
    return bits.length > 1 ? bits.map((x, i) => (i % 2 ? x : whole(x) ?? x)).join('') : v;
  }

  return { T: (s, ...v) => (Array.isArray(s) ? fill(compiled(s), v) : compiled(s)), TR, parts, joined };
};

if (typeof module !== 'undefined') module.exports = { dilKur };

let LANG = 'tr';
let LOC = 'tr-TR';
let { T, TR } = dilKur(null);

/** Rust'ın kullanıcıya gösterilmek üzere yazdığı alanlar; veri alanlarına (ad, yol, açıklama) dokunulmaz. */
const MESSAGE_FIELDS = new Set(['hata', 'mesaj', 'uyari', 'uyarilar', 'problems', 'engel']);
function messages(v) {
  if (LANG === 'tr' || !v || typeof v !== 'object') return v;
  for (const k of Object.keys(v)) {
    if (MESSAGE_FIELDS.has(k)) v[k] = Array.isArray(v[k]) ? v[k].map(TR) : TR(v[k]);
    else messages(v[k]);
  }
  return v;
}

/** Rust komutu; hatası ve mesaj alanları seçili dilde döner. */
async function invoke(cmd, args) {
  try {
    return messages(await window.__TAURI__.core.invoke(cmd, args));
  } catch (e) {
    throw TR(String(e));
  }
}

if (typeof window !== 'undefined') {
  (async () => {
    try {
      const d = await window.__TAURI__.core.invoke('dil');
      if (d.dil === 'en') {
        LANG = 'en';
        LOC = 'en-GB';
        ({ T, TR } = dilKur(d.sozluk));
      }
    } catch { /* sözlük gelmezse Türkçe açılır */ }
    document.documentElement.lang = LANG;
    for (const el of document.querySelectorAll('[title], [aria-label], [placeholder]')) {
      for (const a of ['title', 'aria-label', 'placeholder']) if (el.hasAttribute(a)) el.setAttribute(a, T(el.getAttribute(a)));
    }
    // app.js sabit metinleri yüklenirken okur; dil bu yüzden önce bilinmelidir.
    document.body.append(Object.assign(document.createElement('script'), { src: 'app.js' }));
  })();
}
