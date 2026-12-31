// Ekran denemesinin uydurma verisi: Rust tarafının yerine geçer. Gerçek müşteri bilgisi yazmayın, bu dosya herkese açıktır.
// Adlar bilerek İngilizce harflidir: İngilizce ekranda kalan Türkçe harf, çevrilmemiş metin demektir.
(() => {
  const H = 3600000;
  const D = 24 * H;
  const now = Date.now();
  let seed = 7;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const sys = (name, client, x = {}) => ({ name, url: 'https://sap.example:44300', client, dil: 'TR', sid: 'DEV', user: 'U', userLocked: false, readOnly: false, readOnlySource: 'env', insecure: false, transportable: false, packages: ['Z*'], credTarget: 'k', credSaved: true, credUser: 'U', plainPassword: false, launcher: 'exe', live: false, caFile: '', caPin: '', bilgi: null, girisRed: false, ...x });
  const cust = (id, color, systems, problems = [], cloud = null) => ({ id, label: id, summary: '', color, kind: cloud ? 'cloud' : 'onprem', systems, problems, cloud, eklenti: [], workspace: 'x', hasRules: true, hasStartScript: true, yazmaBitis: null });
  const info = { sid: 'DEV', client: '100', clientAdi: 'Test', urun: 'S/4HANA 2023', release: '758', sp: '1', ui5: '1.120', veritabani: 'HDB', rolMetni: '', degisiklik: '', kernel: '793', diller: ['TR', 'EN'], bilesenler: [{ ad: 'S4CORE', surum: '108', sp: '1' }], eksik: [], zaman: now };
  const customers = [
    cust('Alfa', '#1f5fa8', [sys('SAP-Dev', '100', { bilgi: info, launcher: 'sap-adt' }), sys('SAP-Prod', '300', { live: true, readOnly: true, readOnlySource: 'flag' })]),
    cust('Beta-Food-Company-Long', '#2e7d32', [sys('SAP-Dev', '200', { credSaved: false })], [{ mesaj: 'AGENTS.md okunamadı.', duzelt: 'agents', sistem: '' }]),
    cust('Gama', '#b45309', [sys('SAP-Dev', '110')]),
    cust('Omega', '#0e7490', [sys('SAP-Dev', '100', { launcher: 'rfc', url: 'http://dev.example:8000', readOnly: true, readOnlySource: 'flag', insecure: true, packages: [], bilgi: { ...info, urun: 'ECC (SAP_APPL 600 SP 18)', release: '700', ui5: '', veritabani: 'ORACLE', kernel: '720' } })]),
    cust('Delta', '#7c3aed', [], [], { port: 3000, enabled: true, destination: 'D', packages: 'Z*' }),
  ];
  const day = (ms) => { const d = new Date(ms); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`; };
  const [rows, calls, days, talks, changes] = [[], [], [], [], []];
  const MODELS = ['claude-opus-5-6', 'claude-sonnet-5-6'];
  for (let d = 0; d < 90; d++) {
    if (d % 7 === 5) continue;
    const t = now - d * D;
    const n = Math.round(40 + rnd() * 500);
    days.push({ gun: day(t), arac: 'Claude', istek: n, token: n * 90000 });
    if (d > 30) continue;
    const yer = customers[d % 4].id;
    const model = MODELS[d % 2];
    for (let k = 0; k < 5; k++) {
      const saatMs = new Date(t).setHours(8 + k * 2, 0, 0, 0);
      const where = k < 3 ? yer : 'Alfa';
      rows.push({ yer: where, model, saatMs, istek: 10 + k * 9, token: 900000, onbellek: 850000, agirlik: (10 + k * 9) * (d % 2 ? 2 : 5) });
      calls.push({ yer: where, sunucu: 'SAP-Dev', saatMs, adet: 12 });
    }
    const start = new Date(t).setHours(8, 5, 0, 0);
    const oturum = `0000000${d}-aaaa`;
    talks.push({ id: oturum, yer, model, bas: start, son: start + 3 * H, istek: 60, token: 5400000, onbellek: 5100000, agirlik: 300, devam: d % 5 !== 4 });
    for (let k = 0; k < 7; k++) {
      changes.push({ id: `c${d}_${k}`, oturum, yer, sunucu: 'SAP-Dev', ms: start + 2 * H - k * 300000, islem: ['Değişiklik', 'Aktivasyon', 'Oluşturma'][k % 3], nesne: ['ZCL_ORDER_APPROVAL', 'ZMM_R_STOCK', 'ZCL_A_VERY_LONG_OBJECT_NAME_FOR_THE_LIST_ROW'][k % 3], tasima: k % 5 ? `DEVK9004${10 + (d % 4)}` : '', hata: k === 3 });
    }
  }
  const usage = [
    { ad: 'Claude', var: true, plan: 'Max', limitler: [{ ad: 'Oturum (5 saat)', yuzde: 34, sifirlanmaMs: now + 3 * H, sureMs: 5 * H }, { ad: 'Haftalık', yuzde: 61, sifirlanmaMs: now + 3 * D, sureMs: 7 * D }], urunler: [['Claude Code', 60]], limitZamaniMs: now - 60000, satirlar: rows, oturumlar: talks, cagrilar: calls, degisiklikler: [] },
    { ad: 'Codex', var: false, plan: '', limitler: [], urunler: [], limitZamaniMs: null, satirlar: [], oturumlar: [], cagrilar: [], degisiklikler: [] },
  ];
  const months = [...new Set(days.map((x) => x.gun.slice(0, 7)))].map((ay) => ({ ay, arac: 'Claude', yer: 'Alfa', istek: 400, token: 9e7, agirlik: 900 }));

  const part = (durum = 'tamam', neden = '', onarilir = false) => ({ durum, neden, onarilir });
  let repaired = false;
  const status = () => customers.map((c) => {
    if (c.cloud) return { id: c.id, kurallar: part('yok'), ajanlar: part('yok'), beceriler: part('yok'), bilgi: part('yok') };
    const bad = c.id === 'Gama' && !repaired;
    return { id: c.id, kurallar: bad ? part('eksik', '.ai-rules\\shared klasörü kurulmamış.', true) : part(), ajanlar: bad ? part('eksik', '.claude\\agents bağlantısı kopuk.', true) : part(), beceriler: part(), bilgi: c.id === 'Alfa' ? part() : part('uyari', 'Boş: SID') };
  });
  const same = (n) => Array.from({ length: n }, (_, i) => ({ tur: ' ', metin: `    WRITE / 'line ${i}'.` }));
  const code = (id) => ({ id, ms: now - H, tam: false, onceki: true, satirlar: [...same(12), { tur: '-', metin: "    lv_total = lv_total + 1." }, { tur: '+', metin: "    lv_total += 1." }, { tur: '+', metin: "    \" <b>comment</b> that is long enough to wrap onto a second line in the narrow side by side column" }, ...same(12)] });
  const settings = { gelistirici: '', requestKalibi: '<XX>:<ACIKLAMA>', varsayilanKalip: '<XX>:<ACIKLAMA>', tema: '', katalog: { categories: ['Bağlantı'], rules: [{ id: 'SINGLE_CONNECTION', category: 'Bağlantı', title: 'Tek bağlantı', description: 'Oturum yalnızca workspace’in kendi sistemlerine bağlanır' }] }, rulesOff: [], usageHidden: [], customers: {}, limits: {}, vscRenk: true, musteriTema: true, tepsi: false, uzantiKapali: false, hata: null };
  const preview = { zaman: '20261230-101500', yeni: ['Epsilon'], var: ['Alfa'], degisiklik: 8, ayarVar: true };
  let tries = 0;
  const skill = (ad, x) => ({ ad, acik: true, klasorde: false, eslenen: false, sistem: false, aciklama: 'Example description', ...x });
  const ext = { plugins: [{ id: 'tools@synced', ad: 'tools', acik: true, skill: 3, ajan: 1, hook: true }], skills: [skill('deploy', { klasorde: true, sistem: true }), skill('own', { klasorde: true }), skill('docx', { eslenen: true }), skill('personal')], hata: null };

  // Belgeler: include'un başlığı yanlışlıkla sınıf der; ZFG grubunun kendisi arşivde yoktur.
  const sec = (ad, grup, baslik, x) => ({ ad, grup, paket: 'ZSD', baslik, ilk: 0, son: 3, include: [], ust: '', sinif: null, ...x });
  const page = (yol, baslik, nesneler, tur = 'nesne') => ({ yol, tur, konu: tur === 'is' ? 'kod' : 'nesne', baslik, tarih: '2026-12-30', modul: '', request: '', saat: '', sistem: '', is: '', nesneler });
  const docs = [
    page('docs/kod/2026-12-30_order.md', 'Order simulation', [
      sec('ZSD_I_ORDER_CLS', 'Sınıf', 'ZSD_I_ORDER_CLS - Definition (CLASS DEFINITION)', { sinif: false }), sec('ZSD_I_ORDER_CLS', 'Sınıf', 'ZSD_I_ORDER_CLS - GET_DATA (Metot)'),
      sec('ZSD_I_LONELY_CLS', 'Sınıf', 'ZSD_I_LONELY_CLS (CLASS)', { sinif: false }),
    ], 'is'),
    page('docs/nesne/program/ZSD_P_ORDER.md', 'ZSD_P_ORDER', [sec('ZSD_P_ORDER', 'Program', 'ZSD_P_ORDER (Program)', { include: ['ZSD_I_ORDER_TOP', 'ZSD_I_ORDER_CLS'] })]),
    page('docs/nesne/include/ZSD_I_ORDER_TOP.md', 'ZSD_I_ORDER_TOP', [sec('ZSD_I_ORDER_TOP', 'Include', 'ZSD_I_ORDER_TOP (Include)')]),
    page('docs/nesne/sinif/ZCL_SD_ORDER.md', 'ZCL_SD_ORDER', [sec('ZCL_SD_ORDER', 'Sınıf', 'ZCL_SD_ORDER (Class)', { sinif: true })]),
    page('docs/nesne/fonksiyon/ZF_SD_X.md', 'ZF_SD_X', [sec('ZF_SD_X', 'Fonksiyon', 'ZF_SD_X (Fonksiyon modülü, grup ZFG)', { ust: 'ZFG' })]),
    page('docs/nesne/include/LZFGTOP.md', 'LZFGTOP', [sec('LZFGTOP', 'Include', 'LZFGTOP (Include)')]),
    page('docs/nesne/tablo/ZSD_T_LOG.md', 'ZSD_T_LOG', [sec('ZSD_T_LOG', 'Tablo', 'ZSD_T_LOG (Table)')]),
  ];
  const docText = Object.fromEntries(docs.map((d) => [d.yol, '```abap\nDATA lv_a TYPE i.\n```\n']));
  const R = {
    yazma_suresi: () => [],
    dil: async () => (new URLSearchParams(location.search).get('dil') === 'en' ? { dil: 'en', sozluk: await (await fetch('/__en.json')).json() } : { dil: 'tr' }),
    ortam: () => ({ version: '0.0.0', mcpDir: 'C:\\Projects', kurulu: true, kurulumYeri: '', renkler: ['#1f5fa8'], eskiDuzen: false, baslangic: null }),
    musteriler: () => customers,
    kullanim_oku: () => ({ araclar: usage, aylar: months, gunler: days, degisiklikler: changes.filter((x) => !gone.has(x.id)), uyari: null }),
    ayarlar: () => settings,
    son_calisma: () => ({ Alfa: { zaman: now } }),
    durum: () => ({ systems: { 'SAP-Dev': { ok: true, ms: 9 }, 'SAP-Prod': { ok: false, ms: 0 } }, cloud: { ok: true, ms: 5 } }),
    gereksinim_istegi: () => false,
    gereksinimler: () => [],
    klasor_durumu: () => ({ eski: null, bozuk: [], uyarilar: [], program: false }),
    vsp_durumu: () => ({ surum: '2', klasorler: [] }),
    calistir: () => 'Claude terminali açılıyor',
    uygulamalar: () => [{ klasor: 'zorder', appId: 'a', baslik: 'Order approval', bsp: '', paket: '' }],
    yedekler: () => [{ ad: 'y1', zaman: '20261230-101500', dosya: '.env' }],
    yedek_fark: () => ({ ayni: false, uyarilar: [], satirlar: [{ tur: '-', metin: 'A=1' }, { tur: '+', metin: 'A=2' }] }),
    belgeler: (a) => (a.id === 'Alfa' ? docs : []),
    belge_oku: (a) => docText[a.yol],
    arsiv_ara: () => ({ paket: 'ZSD', kesildi: false, nesneler: [['PROG', 'ZSD_P_ORDER'], ['INCL', 'ZSD_I_ORDER_CLS'], ['INCL', 'ZSD_I_COMMON'], ['TABL', 'ZSD_T_LOG']].map(([type, name]) => ({ type, name, description: '' })) }),
    arsiv_ana_program: () => ({ ekle: [{ type: 'PROG', name: 'ZSD_P_ORDER' }], sor: [{ ad: 'ZSD_I_COMMON', programlar: [{ type: 'PROG', name: 'ZSD_P_A' }, { type: 'PROG', name: 'ZSD_P_B' }] }], yok: ['MV45AFZZ'] }),
    arsiv_kaydet: (a) => ({ sonuc: [...a.nesneler, ...a.ana.map((o) => ({ ...o, related: true }))].map((o) => ({ ...o, status: 'new' })) }),
    adres_bul: () => ({ url: 'https://dev.example:44305', bulundu: true }),
    sistem_ekle: (a) => ({ id: a.bilgi.musteri, sistem: 'SAP-Dev', uyari: null, notlar: [] }),
    uzantilar: () => ext,
    uzantilari_kapat: () => { const l = [...ext.plugins, ...ext.skills].filter((x) => x.acik && !x.sistem); l.forEach((x) => { x.acik = false; }); return { adet: l.length, hata: null }; },
    uzanti_genel: () => { const n = (x) => ({ ...x, toplam: customers.length, acik_sayi: x.acik ? customers.length : 0 }); return { plugins: ext.plugins.map(n), skills: ext.skills.filter((x) => !x.sistem).map(n), cakisan: ['deploy'], hata: null }; },
    uzanti_genel_kaydet: (a) => { [...ext.plugins, ...ext.skills].find((x) => (x.id ?? x.ad) === a.ad).acik = a.acik; return []; },
    uzanti_genel_kapat: () => { [...ext.plugins, ...ext.skills].filter((x) => !x.sistem).forEach((x) => { x.acik = false; }); return []; },
    uzanti_varsayilan_kaydet: (a) => { settings.uzantiKapali = a.kapali; return []; },
    kokpit_kurallari: () => [{ yol: '.ai-rules/shared/AgentRules/common.md', ne_zaman: 'Always', metin: '# Common' }],
    kurallar: () => '# Rules\n\nText',
    degisiklik_sil: (a) => { a.kimlikler.forEach((x) => gone.add(x)); return null; },
    degisiklik_kodu: (a) => a.kimlikler.slice(0, 2).map(code),
    kural_durumu: status,
    musteri_kur: () => { repaired = true; return { adimlar: [], degisen: [], uyarilar: [] }; },
    rapor_kaydet: (a) => `${a.ad}.html`,
    ayar_yedekle: () => ({ dosya: 'SAP-Kokpit-yedek.json', musteri: 4, uyarilar: [] }),
    ayar_yedek_ozeti: () => preview,
    ayar_yedek_yukle: () => { customers.push(cust('Epsilon', '#0e7490', [sys('SAP-Dev', '100', { credSaved: false })])); return { eklenen: ['Epsilon'], uyarilar: ['Yedek dosyası bozuk.'] }; },
    klasor_sec: () => 'D:\\Work\\New',
    klasor_incele: () => ({ yol: 'D:\\Work\\New', ad: 'New', durum: 'kopya', baglanti: false, boyut: '42 MB', dosya: 1830 }),
    klasor_ekle: (a) => { if (!tries++) throw 'Klasör bulunamadı.'; customers.push(cust(a.ad, '#0e7490', [])); return { id: a.ad, rapor: null, uyarilar: [] }; },
  };
  const gone = new Set();
  const NONE = new Set(['eklentiler', 'guncelleme_bak', 'gui_kayitlari', 'bildir', 'kullanim_tazele', 'bilgi_oku', 'baslik_rengi']);
  window.CALLS = [];
  window.ERRS = [];
  window.__TAURI__ = {
    core: { invoke: async (c, a) => {
      window.CALLS.push([c, a]);
      if (!R[c]) { if (!NONE.has(c)) window.ERRS.push(`uydurma veride olmayan komut: ${c}`); return null; }
      return JSON.parse(JSON.stringify(await R[c](a) ?? null));
    } },
    event: { listen() {} },
  };
  window.addEventListener('error', (e) => window.ERRS.push(e.message));
  window.addEventListener('unhandledrejection', (e) => window.ERRS.push(String(e.reason?.stack ?? e.reason)));
})();
