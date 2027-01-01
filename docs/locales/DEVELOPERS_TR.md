# 🛠️ Geliştiriciler için SteamEdge

[English](../DEVELOPERS.md) · **Türkçe** · [Deutsch](./DEVELOPERS_DE.md) · [Español](./DEVELOPERS_ES.md) · [简体中文](./DEVELOPERS_ZH.md) · [Русский](./DEVELOPERS_RU.md)

[← README'ye dön](./README_TR.md)

Kodun nasıl düzenlendiği, nasıl çalıştırılıp test edildiği ve projenin uyduğu alışkanlıklar. Değişiklik göndermek için (lisans, pull request) önce [CONTRIBUTING.md](../../CONTRIBUTING.md#part-b---türkçe) dosyasını oku.

## İki sürüm, iki dal

| Dal | İçinde ne var |
|---|---|
| `main` | `rust/` altında Rust sürümü, belgeler ve ekran görüntüleri |
| `electron` | Electron sürümü (5.0.0), testleri, derleme betikleri ve bu sayfanın kendi kopyası |

Rust kodundaki yorumlarda `src/main/js/hours.js` gibi dosyaların adı geçer: bunlar `electron` dalındadır, Rust sürümü onların kurallarını izler. Sayfanın geri kalanı `main` içindir. Electron sürümü için:

```bash
git clone -b electron https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

## Hazırlık

Windows 10 (1903) ya da üstü, `x86_64-pc-windows-gnu` araç zinciriyle Rust 1.100 ve `PATH` içinde MinGW-w64 (`gcc` ve `windres`) gerekir. Node.js ve Inno Setup yalnızca paketleme için gerekir.

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge/rust
cargo run -p steamedge
```

| Komut (`rust/` içinde) | Ne yapar |
|---|---|
| `cargo test` | Bütün testleri çalıştırır, beş sözlüğü karşılaştıran test de içindedir |
| `cargo clippy --all-targets` | Statik kontroller |
| `cargo fmt --check` | Biçim |
| `cargo build --release -p steamedge` | Yayın exe'si |
| `node package.js` | O exe'yi `releases/` içine paketler: klasör, zip ve Setup |

Pull request açmadan önce ilk üçü geçmelidir.

## Düzen

```
rust/steam-core/         penceresiz Steam: giriş, bağlantı, kart düşürme, başarımlar, pazar, güncelleme denetimi
rust/ui/src/             pencere (GPUI), sayfa başına bir dosya: card.rs, hours_page.rs, inventory_page.rs...
  kit.rs, theme.rs       sayfaların ortak parçaları ve iki tema
  shell.rs, frame.rs     başlık çubuğu, üst çubuk, yan menü
  engine/                sayfaların arkasında çalışanlar: hesaplar, işler, zamanlayıcılar, kayıt, yedek
rust/ui/lang/            beş sözlük
rust/ui/*.json           varsayılan ayarlar ve adı değişen anahtarların eski adları
rust/ui/assets/, fonts/  simge, logo, Geist
rust/vendor/             dört değişiklikle steam-vent, değişiklikler rust/Cargo.toml içinde yazılı
rust/changelog/          sürüm notları
rust/package.js          paketleme, Setup için setup.iss ve setup-art/
assets/, design/         README rozetleri ve düğmeleri, ekran görüntüleri
```

- **Tek doğru kaynak Steam'dir.** Alınamayan sayı tire olarak gösterilir, tahmin edilmez.
- **Veri exe'nin yanında durur** (`settings/`, `cache/`, `logs/`), dosyalar ve anahtarlar Electron sürümüyle aynıdır.
- **İşler motorda çalışır,** hesap başına. Sayfalar onları yalnızca başlatır, durdurur ve gösterir, bu yüzden pencere gizliyken iş sürer.

## Alışkanlıklar

- **Kod İngilizce:** tanımlayıcılar, yorumlar, log mesajları, ayar anahtarları ve dosya adları. Yorum neyi değil, nedenini anlatır.
- **Arayüz metni istisnadır.** Kaynak dili Türkçedir ve Türkçe metin, `rust/ui/lang/` altındaki beş dosyada (`en`, `de`, `es`, `zh`, `ru`) kaydın anahtarıdır. Yeni metin beşinde de karşılık ister, yoksa `cargo test` kalır. Kısa ve genel bir kelimeyi anahtar yapma (başka yerdeki aynı kelimeyi de çevirir).
- **Saklanan veriyi yeniden adlandırma.** `settings/` ya da `cache/` altına yazılan bir anahtarın adını değiştirirsen eski adı `rust/ui/key-migration.json` içine ekle, eski sürümlerin dosyaları çalışmaya devam etsin.
- **Sebepsiz bağımlılık yok.** Eklemeden önce sor.
- **Gizli bilgi commit edilen dosyaya girmez.** Token, çerez, anahtar girmez. Loga da yazılmaz.
- Arayüz değişikliğine iki temada, dar ve geniş pencerede bakılır.

## Sürümler

Her sürümün `rust/changelog/<sürüm>.md` içinde bir notu (yayın metni olur), `rust/Cargo.toml` içinde sürüm numarası, derlemesi, paketi ve README'de dosyaların SHA-256 değeri vardır. Rust yayınlarının etiketi `rust-<sürüm>`, Electron yayınlarınınki yalnızca sürüm numarasıdır. Değişiklikler `main` dalına CodeQL'den geçen bir pull request ile girer.
