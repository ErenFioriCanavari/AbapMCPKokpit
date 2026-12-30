// Hazır paketi GitHub'daki anahtarla imzalar:  IMZA_ANAHTARI=<base64 PKCS#8> node betikler/imzala.mjs <paket klasörü>
// .github/workflows/yayin.yml onaydan sonra çağırır. Dosyalar surum.json ile uyuşmuyorsa imzalamaz.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const dir = path.resolve(process.argv[2] ?? '.');
const stop = (m) => { console.error(m); process.exit(1); };
const FILES = ['SAP-Kokpit-Setup.exe', 'Kokpit.exe', 'vsp-baslat.exe', 'sap-adt-mcp.mjs'];

if (!process.env.IMZA_ANAHTARI?.trim()) stop('IMZA_ANAHTARI yok: betikler\\yayin-anahtari.ps1 henüz çalıştırılmamış.');
const key = crypto.createPrivateKey({ key: Buffer.from(process.env.IMZA_ANAHTARI.trim(), 'base64'), format: 'der', type: 'pkcs8' });
const { crv, x, y } = crypto.createPublicKey(key).export({ format: 'jwk' });
if (crv !== 'P-256') stop('Anahtar P-256 değil.');
// Windows'un açık anahtar biçimi (BCRYPT_ECCPUBLIC_BLOB): "ECS1", uzunluk, X, Y.
const pub = Buffer.concat([Buffer.from('ECS1'), Buffer.from([32, 0, 0, 0]), Buffer.from(x, 'base64url'), Buffer.from(y, 'base64url')]).toString('hex');
const known = fs.readFileSync(path.join(root, 'crates/kokpit/imza.pub'), 'utf8').split(/\s+/);
if (!known.includes(pub)) stop("Bu anahtar crates/kokpit/imza.pub içinde yok; Kokpit'ler bu imzayı kabul etmez.");

const text = fs.readFileSync(path.join(dir, 'surum.json'));
const { surum, dosyalar } = JSON.parse(text);
const cargo = fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8').match(/^version = "([^"]+)"/m)[1];
if (surum !== cargo) stop(`Paketin sürümü ${surum}, Cargo.toml ${cargo}.`);
if (Object.keys(dosyalar).sort().join() !== [...FILES].sort().join()) stop('surum.json beklenen dört dosyayı içermiyor.');
for (const f of FILES) {
  if (crypto.createHash('sha256').update(fs.readFileSync(path.join(dir, f))).digest('hex') !== dosyalar[f]) stop(`${f} surum.json ile uyuşmuyor.`);
}
const how = { dsaEncoding: 'ieee-p1363' };
const sig = crypto.sign('sha256', text, { key, ...how });
if (sig.length !== 64 || !crypto.verify('sha256', text, { key: crypto.createPublicKey(key), ...how }, sig)) stop('İmza doğrulanamadı.');
fs.writeFileSync(path.join(dir, 'surum.json.imza'), sig.toString('hex'));
console.log(`Sürüm ${surum} imzalandı.`);
