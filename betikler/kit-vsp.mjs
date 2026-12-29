// sap-adt için hazırlanmış kitten vsp sürümünü üretir (sablon\kit\vsp). kit-hazirla.mjs çağırır.
// vsp araçları `--mode focused` adlarıdır. Ajanların araç listesinde `vsp:<Araç>` yazar; Kokpit her müşteride
// kendi sunucu adlarıyla `mcp__<sunucu>__<Araç>` biçimine açar (crates/kokpit/src/kit.rs).
// Beklenen metin bulunmazsa veya sap-adt'ye özgü bir ad kalırsa hata döner.

// sap-adt aracı -> vsp aracı. null: vsp'de karşılığı yok, ajanın listesinden çıkar.
export const TOOLS = {
  abapfs_get_connected_systems: 'GetConnectionInfo', abapfs_get_sap_system_info: 'GetSystemInfo',
  abapfs_search_objects: 'SearchObject', abapfs_get_object_source: 'GetSource', abapfs_batch_get_lines: 'GetSource',
  abapfs_search_object_source: 'GrepObjects', abapfs_get_object_info: 'SearchObject', abapfs_find_usages: 'FindReferences',
  abapfs_get_version_history: 'GetRevisions', get_abap_diagnostics: 'SyntaxCheck',
  abapfs_get_object_transport_status: 'ListTransports', abapfs_manage_transports: 'GetTransport',
  replace_string_in_abap_object: 'EditSource', abapfs_create_object: 'WriteSource', abapfs_set_object_source: 'WriteSource',
  abapfs_activate_object: 'Activate', abapfs_manage_text_elements: 'SetTextElements', abapfs_manage_message_class: 'GetMessages',
  abapfs_create_test_include: 'WriteSource', abapfs_run_unit_tests: 'RunUnitTests', abapfs_run_atc_analysis: 'RunATCCheck',
  abapfs_run_sql_query: 'RunQuery', abapfs_analyze_dumps: 'ListDumps',
  adt_call_hierarchy: 'GetCallGraph', adt_type_hierarchy: 'GetClassInfo', adt_cds_dependencies: 'GetCDSDependencies',
  adt_cds_data_preview: 'GetTableContents', adt_transport_diff: 'CompareVersions', adt_pretty_print: 'PrettyPrint',
  adt_debug_set_breakpoint: 'SetBreakpoint', adt_debug_delete_breakpoint: 'DeleteBreakpoint', adt_debug_listen: 'DebuggerListen',
  adt_debug_stack: 'DebuggerGetStack', adt_debug_variables: 'DebuggerGetVariables', adt_debug_step: 'DebuggerStep',
  adt_debug_stop: 'DebuggerDetach', adt_debug_set_watchpoint: null, adt_debug_delete_watchpoint: null, adt_debug_goto_stack: null,
  adt_value_help: null, adt_auth_check: null, get_rules: null, abapfs_get_abap_keyword_documentation: null, set_work_plan: null, archive_objects: null,
};
// Araç listesine karşılığına ek olarak girenler.
const ALSO = { abapfs_manage_transports: ['ListTransports'], abapfs_analyze_dumps: ['GetDump'], abapfs_manage_text_elements: ['GetTextElements'] };

const LEFTOVER = /sap-adt|set_work_plan|get_rules|abapfs_|\badt_[a-z]|replace_string_in|get_abap_diagnostics|archive_objects|blocked: true/;

const WRITE_FLOW = `---
description: vsp MCP sunucusu ile yazma, oluşturma ve aktivasyon akışı
roles: [abap-geliştirme]
applies_to: [ecc, s4]
---

# ADT Yazma Akışı (vsp)

Araçların tam adı \`mcp__<sunucu>__<Araç>\` biçimindedir; sunucu adı AGENTS.md'deki **MCP sunucusu** satırındadır. Aşağıda kısa adlar kullanılır. Yazma yalnızca geliştirme sunucusunda yapılır.

vsp iş planını, request'i ve kod kurallarını **denetlemez**: bunlara uymak senin sorumluluğundadır. vsp'nin kendisinin reddettiği (salt okunur, paket kısıtı, sistem uyuşmazlığı) çağrı başka araçla veya başka yoldan denenmez.

## 1. İş planı (yazmadan önce, iş başında bir kez)

1. \`.ai-rules/local/Overrides/kokpit.md\` okunur: geliştirici adı, request kalıbı, ek ve kapalı kurallar.
2. Plan kullanıcıya \`working-mode.md\` biçiminde sunulur: nesne tablosu, paket, request, değişiklik özeti.
3. Kullanıcı açıkça onaylamadan yazılmaz. Ayrıca her yazma aracı Claude'un izin penceresini açar; kullanıcı reddederse dur.

Listede olmayan nesne veya başka request için plan yeniden sunulur.

## 2. Var olan nesneyi değiştirme

| Adım | Araç | Not |
|---|---|---|
| 1 | \`ListTransports\`, \`GetTransport\` | Nesne başka bir açık request'teyse planda o request kullanılır |
| 2 | \`GetSource\` | \`include_hash: true\`; sınıfta yalnızca bir metod gerekiyorsa \`method\` |
| 3 | \`EditSource\` | \`object_url\`, \`old_string\`, \`new_string\`, \`transport\`, \`expected_source_hash\`; \`syntax_check\` açık kalır |
| 4 | \`GetSource\` | Yalnızca değişen bölüm okunur; değişikliğin doğru yere yazıldığı kontrol edilir |
| 5 | \`SyntaxCheck\` | Hata varsa düzelt (en fazla 2 deneme) |
| 6 | \`Activate\` | Yalnızca plandaki nesneler |

\`transport\` her yazmada **açıkça** verilir; verilmezse sunucu kendisi request seçer. Request açılmaz, serbest bırakılmaz.

### old_string kuralları

- Tam olarak **bir** eşleşme olmalı; girinti ve boşluklar dahil (3–5 satır bağlam).
- Uzun değişikliklerde nesne tek seferde yeniden yazılmaz; ilgili bloklar ayrı ayrı değiştirilir.
- Kaynağın tamamı yalnızca yeni oluşturulan nesnede \`WriteSource\` ile yazılır.

## 3. Yeni nesne oluşturma

| Adım | Araç | Not |
|---|---|---|
| 1 | \`SearchObject\` | Aynı adda nesne yok mu? |
| 2 | \`WriteSource\` | \`mode: "create"\`, \`object_type\`, \`name\`, \`description\`, \`package\`, \`source\`, \`transport\` |
| 3 | 2. bölümdeki 5–6. adımlar | Kontrol, aktivasyon |

- \`package\` **her zaman açıkça** verilir. \`$TMP\` yalnızca kullanıcı deneme istediğinde ve planda yazılıysa.
- \`description\` en fazla 60 karakter.
- Oluşturma çağrıları **sırayla** yapılır; paralel çağrılmaz.
- \`WriteSource\` PROG, CLAS, INTF, INCL, DDLS, BDEF ve SRVD yazar. Fonksiyon grubu, fonksiyon ve DDIC nesnesi için başka araç gerekiyorsa uydurulmaz; manuel adım olarak listelenir.

## 4. Text symbol ve mesaj

- Metinler \`GetTextElements\` ile okunur, \`SetTextElements\` ile yazılır.
- Mesaj sınıfı yalnızca okunur (\`GetMessages\`). Yeni mesaj **manuel adımdır** (SE91): numara ve metinle listelenir.

## 5. Aktivasyon sırası

DDIC → CDS → interface → exception sınıfı → sınıf → fonksiyon grubu/fonksiyon → include → ana program → MPC_EXT → DPC_EXT.

## 6. Yapılamayanlar (manuel adım olarak listelenir)

| İş | Nerede |
|---|---|
| Dynpro (ekran 0100) ve flow logic | SE51 |
| GUI status / title | SE41 |
| Mesaj ekleme ve değiştirme | SE91 |
| SEGW proje değişikliği, generate | SEGW |
| Servis kaydı, cache temizliği | /IWFND/MAINT_SERVICE, /IWFND/CACHE_CLEANUP |

## 7. Geri alma

\`GetRevisions\` ile önceki sürüm bulunur, \`GetRevisionSource\` ile okunur ve \`EditSource\` ile geri yazılır. Bu da bir yazma işlemidir; nesne iş planında olmalıdır.
`;

export function vspKit(source) {
  const files = new Map([...source].filter(([f]) => !f.startsWith('vsp/')));
  const errors = [];
  const edit = (f, fn) => {
    if (!files.has(f)) errors.push(`vsp ${f}: dosya yok`);
    else files.set(f, fn(files.get(f)));
  };
  // Satır başından tanınan tek satırı değiştirir; null siler.
  const line = (f, start, text) => edit(f, (s) => {
    const lines = s.split('\n');
    const hit = lines.flatMap((l, i) => (l.startsWith(start) ? [i] : []));
    if (hit.length !== 1) errors.push(`vsp ${f}: "${start.slice(0, 80)}" ile başlayan ${hit.length} satır`);
    else lines.splice(hit[0], 1, ...(text === null ? [] : [text]));
    return lines.join('\n');
  });
  const swap = (f, a, b) => edit(f, (s) => {
    if (s.split(a).length !== 2) errors.push(`vsp ${f}: tek kez bulunmalı: ${a.slice(0, 80)}`);
    return s.replace(a, () => b);
  });
  const R = (f) => `ai-rules/${f}`;

  // --- Ajanların araç listesi ---
  for (const f of [...files.keys()].filter((f) => f.startsWith('agents/'))) {
    edit(f, (s) => s.replace(/^tools: (.*)$/m, (_, v) => {
      const out = v.match(/[^,(]+(\([^)]*\))?/g).map((t) => t.trim()).filter(Boolean).flatMap((t) => {
        if (!t.startsWith('mcp__sap-adt__')) return [t];
        const name = t.slice('mcp__sap-adt__'.length);
        if (!(name in TOOLS)) errors.push(`vsp ${f}: bilinmeyen araç ${name}`);
        return [TOOLS[name], ...(ALSO[name] ?? [])].filter(Boolean).map((x) => `vsp:${x}`);
      });
      // Yazma aracı yalnızca ana ajanda kalır.
      const writes = ['vsp:EditSource', 'vsp:WriteSource', 'vsp:Activate', 'vsp:SetTextElements'];
      return `tools: ${[...new Set(out)].filter((t) => f.endsWith('sap-developer.md') || !writes.includes(t)).join(', ')}`;
    }));
  }

  // --- Yazma akışı ve onay ---
  edit(R('AbapRules/adt-write-flow.md'), () => WRITE_FLOW);
  const DEV = 'agents/sap-developer.md';
  line(DEV, '3. Dosya yoksa/request kapanmışsa', '3. Dosya yoksa/request kapanmışsa veya kullanıcı "yeni request\'e geçiyoruz" dediyse `ListTransports` (`request_status: "D"`) ile açık request\'leri listele, açıklamasında geliştirici adı geçenleri AskUserQuestion ile seçtir.');
  line(DEV, '6. `get_rules` ile kapalı kuralları', '6. `.ai-rules/local/Overrides/kokpit.md` içindeki kapalı kuralları oku ve kullanıcının **açık onayını** bekle. Onaydan önce yazma aracı çağırma.');
  line(DEV, '1. Onaylanan planın dışına çıkma', '1. Onaylanan planın dışına çıkma; yeni nesne veya başka request gerekiyorsa planı yeniden sun. Plan 5\'ten fazla nesne içeriyorsa grupları sırayla uygula (`working-mode.md` §4).');
  line(DEV, '2. Her nesne için `AbapRules/adt-write-flow.md`', '2. Her nesne için `AbapRules/adt-write-flow.md` akışı: transport durumu → kaynak → `EditSource` (`transport` açıkça) → değişen bölümü yeniden okuma → `SyntaxCheck` → `Activate`.');
  line(DEV, '3. Yeni nesnede', '3. Yeni nesnede `WriteSource` (`mode: "create"`): `package` ve `transport` açıkça; çağrılar sırayla.');
  line(DEV, "4. Text symbol'ler", "4. Text symbol'ler `SetTextElements`; yeni mesajlar manuel adımdır (SE91).");
  line(DEV, '**Kod arşivi:**', '**Kod arşivi:** Nesne değişen işin sonunda veya kullanıcı "arşivle", "kaydet", "kodu dokümante et" dediğinde sap-documenter\'ı **kod** modunda çağır: nesne listesi (ad, tür, paket, yeni/değişti), request ve modülü ver. Biçim `AbapTemplates/code-doc.md`\'dedir.');
  line(DEV, "- **Ek:** Sunucunun `blocked: true`", "- **Ek:** vsp'nin reddettiği çağrı başka araçla veya başka yoldan denenmez; nedeni kullanıcıya bildirilir. vsp kod kurallarını denetlemez, uymak senin sorumluluğundadır.");
  line('agents/sap-documenter.md', '2. Nesnelerin `docs/nesne/`', '2. Nesnelerin `docs/nesne/` sayfası yoksa veya eskiyse kaynağı `GetSource` ile oku ve sayfayı `code-doc.md` biçiminde yaz.');

  line(R('AbapTemplates/code-doc.md'), '- `archive_objects` aracı varsa', "- Nesnenin kodu `GetSource` ile okunur ve dosya aşağıdaki biçimle yazılır.");

  const COMMON = R('AgentRules/common.md');
  line(COMMON, 'enforced_by:', null);
  line(COMMON, 'SID, client, release, canlı client', "vsp sunucusu yalnızca beklenen SID ve client'ı (`--expect`), salt okunurluğu ve paket kısıtını denetler; diğer kurallar senin sorumluluğundadır.");
  line(COMMON, '1. Bağlantı kimliği (`connectionId`)', '1. SAP araçları `mcp__<sunucu>__<Araç>` biçimindedir. Sunucu adı `AGENTS.md` → "Sistem ve bağlantı" tablosundaki **MCP sunucusu** satırından alınır; tahmin edilmez.');
  line(COMMON, '2. `mcp__sap-adt__abapfs_get_connected_systems`', '2. Geliştirme sunucusunda `GetConnectionInfo` çağrılır. Sunucu yanıt vermiyorsa DUR → `HATA` (dönen nedeni aynen ilet). Alt ajansan ana ajana (sap-developer), ana ajansan kullanıcıya bildir.');
  line(COMMON, '3. `mcp__sap-adt__abapfs_get_sap_system_info`', '3. `GetSystemInfo` ile release ve client okunur; kod bu release\'e göre yazılır.');
  line(COMMON, "4. Bu workspace'in `sap-adt`", "4. Bu workspace'in `.mcp.json` dosyasındaki sunucular dışında SAP bağlantısı kullanılmaz.");
  line(COMMON, 'Sunucunun reddettiği çağrı', 'Sunucunun reddettiği çağrının nedeni düzeltilir; aynı iş başka araçla veya başka yoldan denenmez.');
  line(COMMON, '- Kural ayarları (`ayarlar.json`)', '- Kural ayarları (`ayarlar.json`) ve `.mcp.json` kullanıcı istemeden değiştirilmez; kural yalnızca kullanıcı tarafından kapatılır.');

  const DEVR = R('AgentRules/developer.md');
  line(DEVR, 'enforced_by:', null);
  line(DEVR, "- SAP'ye yazma (oluşturma", "- SAP'ye yazma (oluşturma, değiştirme, aktivasyon, text element): önce plan sunulup sohbette açık onay alınır; ayrıca her yazma çağrısı izin penceresi açar.");
  line(DEVR, '   - Değilse veya dosya yoksa açık request', '   - Değilse veya dosya yoksa açık request\'ler (`ListTransports`, `request_status: "D"`) listelenir; açıklamasında geliştirici adı geçenler üstte gösterilir, kullanıcı seçer.');
  line(DEVR, 'docs/nesne/<tür>/<NESNE>.md', "docs/nesne/<tür>/<NESNE>.md  nesnenin SAP'deki aktif kodu (sap-documenter yazar)");
  line(R('AgentRules/rule-map.md'), 'Aynı harita `get_rules`', null);
  line(R('AbapNaming/transport-request.md'), '| `<GELİŞTİRİCİ>` |', '| `<GELİŞTİRİCİ>` | `.ai-rules/local/Overrides/kokpit.md` dosyasındaki geliştirici adı. Request açıklaması kalıbı da oradadır |');
  line(R('AbapRules/modern-abap.md'), '3. Yazarken satırlar 72', "3. Yazarken satırlar 72'yi aşmayacak biçimde kurulur. vsp bunu denetlemez; klasik platformda (`gui`) ve programlarda yazmadan önce satır uzunluğunu kendin kontrol et.");
  line(R('AbapRules/transport-package.md'), 'Sunucu, açıklamasında geliştirici', 'Açıklamasında geliştirici adı (`.ai-rules/local/Overrides/kokpit.md`) geçen request\'ler üstte gösterilir.');
  line(R('AbapRules/working-mode.md'), 'sap-developer her işe PLAN', 'sap-developer her işe PLAN modunda başlar: planı sunar ve kullanıcı açıkça onaylayana kadar SAP\'ye yazmaz. UYGULA modu yalnızca kullanıcı onayından sonra çalışır. Onay, planda adı geçen nesneler ve davranış için geçerlidir.');
  line(R('AbapRules/working-mode.md'), '5. Plan aşağıdaki formatta', '5. Plan aşağıdaki formatta kullanıcıya sunulur ve açık onay beklenir.');
  line(R('ODataRules/error-messages.md'), '3. **Yeni mesaj:**', '3. **Yeni mesaj:** sap-developer PLAN\'da numara ve metinle listeler. Mesaj SE91\'de elle eklenir (manuel adım).');
  swap(R('ReviewChecklists/security-review.md'), '`sap-adt` sunucusu baştan engeller', 'vsp\'nin salt okunur ayarı baştan engeller');

  line('musteri/AGENTS.md', '| MCP sunucusu |', '| MCP sunucusu | `{{MCP_SUNUCU}}` → .mcp.json |');
  line('musteri/AGENTS.md', 'Ajanlar yalnızca bu bağlantı kimliğiyle', "Ajanlar yalnızca bu klasörün MCP sunucularını kullanır. Yazma yalnızca yukarıdaki geliştirme sunucusunda yapılır; Test/QA/PRD sistemine yazılmaz.");
  const CLAUDE = 'musteri/CLAUDE.md';
  line(CLAUDE, '- Sunucu: `sap-adt`', '- Sunucu: vsp (bağlantılar `.mcp.json`; adları `AGENTS.md`\'dedir; şifre Windows kasasından gelir, dosyada yoktur)');
  line(CLAUDE, '- Araçlar: `mcp__sap-adt__*`', '- Araçlar: `mcp__<sunucu>__<Araç>`');
  line(CLAUDE, '- Sistem, iş planı, request, paket', '- vsp yalnızca salt okunurluğu, paket kısıtını ve beklenen sistemi denetler; iş planı, request ve kod kurallarına uymak Claude\'un sorumluluğundadır.');
  line(CLAUDE, '1. `abapfs_get_connected_systems`', '1. `GetConnectionInfo` → sunucu yanıt vermiyorsa DUR.');
  line(CLAUDE, '2. `abapfs_get_sap_system_info`', '2. `GetSystemInfo` → release ve client okunur; AGENTS.md ile uyuşmuyorsa DUR.');
  line(CLAUDE, '2. `get_rules` ile kapalı kurallar', '2. Plan sunulur ve açık onay beklenir; her yazma ayrıca izin penceresi açar.');

  edit('musteri/settings.json', (s) => {
    const v = JSON.parse(s);
    delete v.enabledMcpjsonServers;
    for (const k of Object.keys(v.permissions)) v.permissions[k] = v.permissions[k].filter((x) => !/sap-adt/.test(x));
    return `${JSON.stringify(v, null, 2)}\n`;
  });
  files.delete('ai-rules/validator.json'); // vsp okumaz

  // --- Kalan araç adları ve denetlenen kural işaretleri ---
  const names = Object.entries(TOOLS).filter(([, v]) => v).sort((a, b) => b[0].length - a[0].length);
  for (const [f, s] of files) {
    let t = s;
    if (f.endsWith('.md')) t = t.replace(/^enforced_by:.*\n/m, '');
    for (const [a, b] of names) t = t.replace(new RegExp(`(mcp__sap-adt__)?\\b${a}\\b`, 'g'), b);
    files.set(f, t);
  }
  for (const [f, s] of files) s.split('\n').forEach((l, i) => { if (LEFTOVER.test(l)) errors.push(`vsp ${f}:${i + 1}: sap-adt'ye özgü ad kaldı: ${l.trim().slice(0, 100)}`); });
  return { files: new Map([...files].map(([f, s]) => [`vsp/${f}`, s])), errors };
}
