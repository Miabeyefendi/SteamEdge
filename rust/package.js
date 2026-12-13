#!/usr/bin/env node
/**
 * Packages the Rust version from its release build, the way build/build.js and build/installer.js package the Electron version:
 *   releases/SteamEdge-Rust-v<version>-win-x64/        the portable folder (SteamEdge.exe, README.txt, CHANGELOG.md, licenses)
 *   releases/SteamEdge-Rust-v<version>-win-x64.zip     portable copies update themselves from this
 *   releases/SteamEdge-Rust-Setup-v<version>.exe       the Setup (rust/setup.iss, Inno Setup)
 * The names are the ones the update check of the Rust version looks for (steam-core/src/update.rs).
 * Run after `cargo build --release -p steamedge`: node rust/package.js
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { execFileSync } = require('child_process');
const { fitLicense } = require('../build/licenseFit');

const ROOT = path.join(__dirname, '..');
const version = /^version\s*=\s*"([^"]+)"/m.exec(fs.readFileSync(path.join(__dirname, 'Cargo.toml'), 'utf8'))[1];
const OUT = path.join(ROOT, 'releases');
const NAME = 'SteamEdge-Rust-v' + version + '-win-x64';
const TARGET = path.join(OUT, NAME);
// the build folder: CARGO_TARGET_DIR when it is set, rust/target otherwise
const BUILT = path.join(process.env.CARGO_TARGET_DIR || path.join(__dirname, 'target'), 'release', 'steamedge.exe');

function find(cmd) {
  try { return execFileSync('where', [cmd], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).split(/\r?\n/)[0].trim() || null; } catch (_) { return null; }
}

function findIscc() {
  const candidates = [process.env.ISCC, find('ISCC')];
  try {
    const prefix = execFileSync('scoop', ['prefix', 'inno-setup'], { encoding: 'utf8', shell: true, stdio: ['ignore', 'pipe', 'ignore'] }).trim();
    if (prefix) candidates.push(path.join(prefix, 'ISCC.exe'));
  } catch (_) {}
  for (const base of [process.env['ProgramFiles(x86)'], process.env.ProgramFiles, process.env.LOCALAPPDATA && path.join(process.env.LOCALAPPDATA, 'Programs')]) {
    if (base) for (const v of ['Inno Setup 7', 'Inno Setup 6']) candidates.push(path.join(base, v, 'ISCC.exe'));
  }
  return candidates.find((c) => c && fs.existsSync(c)) || null;
}

const sha256 = (file) => crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
const mb = (file) => (fs.statSync(file).size / 1024 / 1024).toFixed(1) + ' MB';

function folder() {
  if (!fs.existsSync(BUILT)) throw new Error('no release build at ' + BUILT + ': cargo build --release -p steamedge');
  fs.rmSync(TARGET, { recursive: true, force: true });
  fs.mkdirSync(TARGET, { recursive: true });
  fs.copyFileSync(BUILT, path.join(TARGET, 'SteamEdge.exe'));
  // the GNU toolchain links the WebView2 loader as a DLL: without it next to the exe the app does not start
  fs.copyFileSync(path.join(path.dirname(BUILT), 'WebView2Loader.dll'), path.join(TARGET, 'WebView2Loader.dll'));
  for (const f of ['LICENSE', 'NOTICE']) fs.copyFileSync(path.join(ROOT, f), path.join(TARGET, f));
  const changelog = path.join(__dirname, 'changelog', version + '.md');
  if (fs.existsSync(changelog)) {
    fs.writeFileSync(path.join(TARGET, 'CHANGELOG.md'), fs.readFileSync(changelog, 'utf8').replace(/^SHA-256 .*(\r?\n|$)/gm, '').trimEnd() + '\n');
  } else {
    console.log('  WARNING: rust/changelog/' + version + '.md is missing, CHANGELOG.md was not written');
  }
  fs.writeFileSync(path.join(TARGET, 'README.txt'),
`SteamEdge Rust ${version}
================================================================

HIZLI BASLANGIC
  1. SteamEdge.exe dosyasina cift tikla.
  2. QR kodu Steam mobil uygulamasiyla okut ya da kullanici adi + sifre gir.
  3. Kart Dusur sekmesinde "Baslat" de. Hepsi bu.

KLASOR YAPISI
  SteamEdge.exe    Uygulama.
  WebView2Loader.dll  Pencerenin yukleyicisi (Microsoft). Silme.
  settings/        Ayarlarin, kayitli hesaplarin, oturumun ve istatistiklerin.
  cache/           Fiyat onbellegi ve pencere onbellegi. Silmek zararsizdir.
  logs/            Kayit dosyalari.

GEREKSINIM
  Windows 10 veya 11, 64 bit. Pencere Microsoft Edge WebView2 ile cizilir;
  Windows 11'de hazir gelir, Windows 10'da cogunlukla kuruludur.

ELECTRON SURUMUNDEN GECIS
  SteamEdge (Electron) klasorundeki settings/ klasorunu ve
  cache/chromium/Local State dosyasini bu klasore ayni yerlerine kopyala.
  Hesaplarin ve oturumun aynen acilir.

TASINABILIR
  Bu klasoru USB'ye kopyalayabilir, baska bir bilgisayarda calistirabilirsin.
  Ayarlarin ve oturumun seninle gelir.

KALDIRMA
  Klasoru sil. (Setup ile kurduysan Windows'un "Uygulamalar" listesinden
  kaldir.)

GUVENLIK
  Sifren hicbir yere kaydedilmez. Steam'in verdigi yenileme anahtari
  settings/ altinda tutulur; bu klasoru kimseyle paylasma.

Lisans: AGPL-3.0-or-later.  Kaynak kod ve dokumantasyon:
https://github.com/Miabeyefendi/SteamEdge
`.replace(/\n/g, '\r\n'), 'utf8');
  console.log('  folder   : ' + TARGET + ' (SteamEdge.exe ' + mb(path.join(TARGET, 'SteamEdge.exe')) + ')');
}

function zip() {
  const file = path.join(OUT, NAME + '.zip');
  fs.rmSync(file, { force: true });
  // Windows' own tar by its full path, as build/installer.js
  const tar = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'tar.exe');
  execFileSync(tar, ['-a', '-c', '-f', file, '-C', OUT, NAME], { stdio: 'inherit' });
  console.log('  zip      : ' + file + ' (' + mb(file) + ')\n             SHA-256 ' + sha256(file));
}

function setup() {
  const iscc = findIscc();
  if (!iscc) { console.log('  WARNING: Inno Setup (ISCC.exe) was not found, the Setup was not built. Install it: scoop install inno-setup'); return; }
  const licenseText = path.join(OUT, 'setup-license-rust.txt');
  const bar = '='.repeat(72) + '\r\n';
  const read = (f) => fitLicense(fs.readFileSync(path.join(ROOT, f), 'utf8'));
  fs.writeFileSync(licenseText, read('NOTICE') + '\r\n' + fitLicense(bar) + '\r\nLICENSE\r\n' + fitLicense(bar) + '\r\n\r\n' + read('LICENSE'));
  try {
    execFileSync(iscc, ['/Q', '/DAppVersion=' + version, '/DSourceDir=' + TARGET, '/DOutDir=' + OUT, '/DLicenseText=' + licenseText, path.join(__dirname, 'setup.iss')], { stdio: 'inherit' });
  } finally { fs.rmSync(licenseText, { force: true }); }
  const file = path.join(OUT, 'SteamEdge-Rust-Setup-v' + version + '.exe');
  console.log('  setup    : ' + file + ' (' + mb(file) + ')\n             SHA-256 ' + sha256(file));
}

console.log('SteamEdge Rust ' + version);
folder();
zip();
setup();
