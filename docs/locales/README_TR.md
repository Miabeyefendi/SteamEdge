<div align="center">

<img src="../../assets/logo-mark.svg" width="120" alt="SteamEdge">

# SteamEdge

**Steam istemcisini hiç açmadan ticari kart topla, oynanma süresi biriktir, başarımlarını yönet.**

[![Lisans: AGPL v3](https://img.shields.io/badge/Lisans-AGPL_v3-A78BFA?style=for-the-badge&logo=gnu&logoColor=white)](../../LICENSE)
[![Sürüm](https://img.shields.io/github/v/release/Miabeyefendi/SteamEdge?style=for-the-badge&color=F59E0B&label=s%C3%BCr%C3%BCm)](https://github.com/Miabeyefendi/SteamEdge/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-1E293B?style=for-the-badge&logo=windows&logoColor=white)](#-kurulum)
[![Durum](https://img.shields.io/badge/durum-etkin-22C55E?style=for-the-badge)](#)
[![Yazar](https://img.shields.io/badge/yazan-Miabeyefendi-0EA5E9?style=for-the-badge&logo=github&logoColor=white)](https://github.com/Miabeyefendi)

[English](../../README.md) · **Türkçe** · [Deutsch](./README_DE.md) · [Español](./README_ES.md) · [简体中文](./README_ZH.md) · [Русский](./README_RU.md)

[Kurulum](#-kurulum) · [Özellikler](./FEATURES_TR.md) · [Kullanım](#-hızlı-başlangıç) · [Rehber](./TUTORIAL_TR.md) · [Sürüm notları](../../CHANGELOG.md)

<a href="https://github.com/Miabeyefendi/SteamEdge/releases/latest">
  <img src="../../assets/btn-download.svg" height="52" alt="En son sürümü indir">
</a>
<a href="./TUTORIAL_TR.md">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-tutorial-dark.svg">
    <img src="../../assets/btn-tutorial.svg" height="52" alt="Rehberi oku">
  </picture>
</a>

<img src="../../design/screenshots/tr/Overview.webp" width="92%" alt="SteamEdge, Steam istemcisi olmadan kart topluyor, saat yükseltiyor ve başarım yönetiyor">

</div>

---

<div align="center">

<img src="../../assets/security-banner.svg" width="100%" alt="Güvenlik: önce bunu oku">

</div>

## 🔐 Güvenlik ve Steam girişin

> [!WARNING]
> **SteamEdge Steam hesabın adına işlem yapabilir: kart toplar, saat yükseltir, başarım açar, pazarda eşya satar. Aşağıda girişinle tam olarak ne yaptığını, nerede sakladığını ve ağa ne gönderdiğini yazdım; rahat edip etmeyeceğine sen karar ver.**

**Kısaca:** parolan hiçbir zaman diske yazılmaz, uygulama yalnızca Steam'e, görsel sunucularına ve GitHub'ın herkese açık sürüm listesine bağlanır; telemetri, analiz ve benim bir sunucum yoktur. Neyi nerede sakladığı ve bunu kendin nasıl denetleyeceğin [Gizlilik ve güvenlik](./PRIVACY_TR.md) sayfasında.

---

## ✨ Öne çıkanlar

- **Kart düşürme** - Oyunlarını "oynanıyor" gösterir, ticari kartlar düşer.
- **Saat yükseltici** - Aynı anda 32 oyuna kadar açık tutar; istersen seçili oyunları aynı toplam süreye çeker.
- **Başarım yöneticisi** - Kilitli ve açık durumu doğrudan Steam protokolünden okur, toplu açar ya da yeniden kilitler.
- **Gerçekçi Mod** - Bir oyunun başarımlarını en yaygından en nadire doğru, gerçek bir oyuncunun ihtiyaç duyacağı süreye yayarak açar; profil gerçekten oynanmış gibi görünür. Sıradaki oyunlar beşer beşer aynı anda çalışabilir.
- **Envanter ve pazar** - Gerçek satış geçmişi, sipariş defteri, toplu ortalama fiyat ve satış, hepsi cüzdanının kendi para biriminde.
- **Ürün anahtarları** - Anahtar listesini yapıştır; arka planda tek tek etkinleştirilir.
- **Çoklu hesap** - Birden çok hesap aynı anda bağlı, her biri arka planda çalışır, ilerleme kaybolmadan geçiş yapılır.
- **Her ekran** - Yatay, dik ya da telefon boyutlu yan ekran: bir pencere şekli seç, sayfalar ona göre dizilir.
- **Steam istemcisi gerekmez** - Steam'in kendi ağ protokolüyle konuşur.
- **Setup ya da taşınabilir** - Setup ile kur ya da arşivi çıkarıp çalıştır. İkisinde de verilerin exe'nin yanında durur, **Şimdi Güncelle** yeni sürümü getirir.

**[Tüm özellikler →](./FEATURES_TR.md)**

---

## 📸 Ekran görüntüleri

<div align="center">

| | |
|:-:|:-:|
| <img src="../../design/screenshots/tr/CardFarming.webp" alt="Kart Düşür"><br><sub>Kart Düşür</sub> | <img src="../../design/screenshots/tr/HourBoostr.webp" alt="Saat Yükseltici"><br><sub>Saat Yükseltici</sub> |
| <img src="../../design/screenshots/tr/Achievements.webp" alt="Başarımlar"><br><sub>Başarımlar</sub> | <img src="../../design/screenshots/tr/RealisticMode.webp" alt="Gerçekçi Mod"><br><sub>Gerçekçi Mod</sub> |
| <img src="../../design/screenshots/tr/RealisticModeAdvanced.webp" alt="Gerçekçi Mod, gelişmiş"><br><sub>Gerçekçi Mod, gelişmiş</sub> | <img src="../../design/screenshots/tr/Market.webp" alt="Envanter & Pazar"><br><sub>Envanter & Pazar</sub> |
| <img src="../../design/screenshots/tr/Market2.webp" alt="Pazar, sipariş defteri"><br><sub>Pazar, sipariş defteri</sub> | <img src="../../design/screenshots/tr/Chat.webp" alt="Steam sohbeti"><br><sub>Steam sohbeti</sub> |
| <img src="../../design/screenshots/tr/SettingsGeneral.webp" alt="Ayarlar"><br><sub>Ayarlar</sub> |  |

</div>

---

## 📦 Kurulum

### Gereksinimler

| | |
|---|---|
| İşletim sistemi | Windows 10 ya da üstü, 64 bit |
| Steam hesabı | Steam Guard kurulu, mobil ya da e-posta |
| Disk alanı | Çıkarılmış ya da kurulmuş hâlde yaklaşık 300 MB |
| Steam istemcisi | Gerekmez, kullanılmaz |

> [!WARNING]
> **4.4.0 öncesi sürümlerin desteği sona erdi.** Artık bakımı yapılmıyor ve düzeltme gelmiyor. 1.9.4'ten beri özel Steam profil adresi olan hesaplarda kart listesi okunamıyordu (Steam bu hesapların sayfalarını artık yönlendiriyor), bu yüzden kart düşürme kuyruğunu güncelleyemiyordu. 4.4.0 ya da daha yenisine geç: uygulamada **Şimdi Güncelle**'ye bas ya da [yayınlar sayfasından](https://github.com/Miabeyefendi/SteamEdge/releases/latest) indir.

### Kurulum

İki yol, aynı program:

**Kurulu.** [Yayınlar sayfasından](https://github.com/Miabeyefendi/SteamEdge/releases/latest) `SteamEdge-Electron-Setup-v<sürüm>.exe` dosyasını indir. Setup lisansı gösterir, nereye kurulacağını (varsayılan Program Files, her klasör olur) ve SteamEdge'in hangi dilde açılacağını sorar. Ayarların ve hesapların, taşınabilir kopyadaki gibi exe'nin yanındaki `settings` ve `cache` klasörlerinde durur; bu klasörleri kopyalayarak ikisi arasında taşıyabilirsin. Güncelleme onlara dokunmaz.

**Taşınabilir.** `SteamEdge-Electron-v<sürüm>-win-x64.rar` (ya da `.zip`) dosyasını indir, istediğin yere çıkar ve `SteamEdge.exe` dosyasını çalıştır. Hiçbir şey kurulmaz, o klasörün dışına hiçbir şey yazılmaz.

Güncellemek için güncelleme penceresinde **Şimdi Güncelle**'ye bas: uygulama yeni sürümü bu projenin GitHub yayınından indirir, SHA-256 değerini denetler ve kurar (kurulu kopya yeni Setup'ı çalıştırır, taşınabilir kopyanın dosyaları yerinde değişir; ayarlar korunur). 3.0.0'dan eski kopyalar kendini güncelleyemez: yeni sürümü boş ve yeni bir klasöre çıkar, eski klasördeki `settings/` klasörünü içine kopyala.

5.0.0 düzeltmeleri yeni numara almadan aynı yayına konur, bu yüzden **Şimdi Güncelle** onları önermez: nasıl alınacağı [SSS](./FAQ_TR.md) sayfasında.

Her dosyanın SHA-256 değeri [İngilizce README](../../README.md#install) dosyasında ve yayın notunda yazar. PowerShell'de `Get-FileHash .\<dosya adı>` ile denetleyebilirsin.

### SteamEdge Rust

Aynı uygulamanın Rust ile yazılmış, arayüzü GPUI ile çizilen ikinci derlemesi. Sayfalar, ayarlar ve özellikler aynı; tek bir exe'dir, tarayıcı bileşeni istemez. Ana program yukarıdaki Electron derlemesi olarak kalıyor.

| | Electron 5.0.0 | Rust 3.0.0 |
|---|---|---|
| İndirme | 132 MB zip | 10,8 MB zip, 9,7 MB Setup |
| Diskte | yaklaşık 300 MB | 23,9 MB |
| Açılıştan sonra bellek (özel) | yaklaşık 143 MB | yaklaşık 96 MB |

Aynı bilgisayarda, aynı ayarlarla, ikisi de tepside başlatılarak ölçüldü. 64 bit Windows 10 (1903 ve sonrası) ya da 11 ve DirectX 11 destekli ekran kartı gerekir.

**Kurulu.** `SteamEdge-Rust-Setup-v3.0.0.exe` ([rust-3.0.0](https://github.com/Miabeyefendi/SteamEdge/releases/tag/rust-3.0.0)). Kendi klasörüne (`SteamEdge Rust`) kurulur; ikisi de varsa Electron derlemesinin yanında durur.

**Taşınabilir.** `SteamEdge-Rust-v3.0.0-win-x64.zip`, aç ve `SteamEdge.exe`'yi çalıştır.

**Electron derlemesinden geçiş.** Onun `settings` klasörünü ve `cache\chromium\Local State` dosyasını Rust `SteamEdge.exe`'nin yanında aynı yerlere kopyala. Hesapların oturumu açık olarak gelir.

Rust sürümünün kaynağı `main` dalında, Electron sürümünün kaynağı [`electron`](https://github.com/Miabeyefendi/SteamEdge/tree/electron) dalındadır.

`rust/` klasöründen `cargo build --release -p steamedge` ile derlenir, `node rust/package.js` ile paketlenir (Setup: Inno Setup, `rust/setup.iss`).

`SteamEdge-Rust-Setup-v3.0.0.exe` SHA-256:
`8444aad4b1f8221dd770cfa5f6d25fe2d82a435764a74bcd097360da9d217f4c`

`SteamEdge-Rust-v3.0.0-win-x64.zip` SHA-256:
`e8c6c47bf52b250fc2976cc576db66c3a77058580bc707d9f2b98bdeb0f931e5`

---

## 🚀 Hızlı başlangıç

İlk açılışta giriş ekranı gelir. QR kodunu Steam mobil uygulamasıyla okut ya da parola sekmesine geçip kullanıcı adı, parola ve Steam Guard kodunu gir. Hiçbir şey saklanmaz; yalnızca bir oturum anahtarı exe'nin yanındaki `settings/` klasörüne yazılır.

Girdikten sonra Genel Bakış neyin çalıştığını ve neyin hazır olduğunu gösterir. **Kart Düşür** sekmesini aç, listeyi yenile, bir mod seç ve Başlat'a bas. Gerisi [rehberi](./TUTORIAL_TR.md) okuyana kadar bekleyebilir.

---

## 📖 Belgeler

- [**Özellikler**](./FEATURES_TR.md) - uygulamanın yaptığı her şey
- [**Rehber**](./TUTORIAL_TR.md) - her özellik ve her ayar, tüm ayrıntısıyla
- [**Ayarlar**](./SETTINGS_TR.md) - ayarların nerede durduğu ve bilinmesi gereken anahtarlar
- [**Gizlilik ve güvenlik**](./PRIVACY_TR.md) - girişinle ne yaptığı ve ağa ne gittiği
- [**Sık sorulanlar**](./FAQ_TR.md) - yasaklanma, fiyatlar, açılmayan başarımlar, güncellemeler
- [**Yol haritası**](./ROADMAP_TR.md) - nelerin bittiği ve sırada ne olduğu
- [**Değişiklik günlüğü**](../../CHANGELOG.md) - her sürümde ne değişti
- [**Geliştiriciler için**](./DEVELOPERS_TR.md) - kod düzeni, testler, alışkanlıklar
- [**Katkı**](../../CONTRIBUTING.md#part-b---türkçe) - değişiklik nasıl gönderilir
- [**Güvenlik bildirimleri**](../../SECURITY.md#part-b---türkçe) - bir açığı gizlice nasıl bildirirsin

---

## 🤝 Katkı

Katkılar hoş karşılanır. Önce [CONTRIBUTING.md](../../CONTRIBUTING.md#part-b---türkçe) ve
[CODE_OF_CONDUCT.md](../../CODE_OF_CONDUCT.md#part-b---türkçe) dosyalarını oku. Katkı vererek
çalışmanı AGPL-3.0 altında lisanslamayı kabul etmiş olursun.

<div align="center">
<a href="https://github.com/Miabeyefendi/SteamEdge/issues/new?template=bug_report.yml">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-report-bug-dark.svg">
    <img src="../../assets/btn-report-bug.svg" height="52" alt="Hata bildir">
  </picture>
</a>
<a href="https://github.com/Miabeyefendi/SteamEdge/stargazers">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-star-dark.svg">
    <img src="../../assets/btn-star.svg" height="52" alt="Depoyu yıldızla">
  </picture>
</a>
</div>

---

## 📜 Lisans

Bu proje **GNU Affero General Public License v3.0 (AGPL-3.0)** ile,
[NOTICE](../../NOTICE) dosyasındaki ek koşullarla birlikte lisanslanmıştır.
Kısaca:

- Yazılımı ücretsiz kullanabilir, inceleyebilir, değiştirebilir, dağıtabilir ve
  hatta parasını kazanabilirsin; **yeter ki** kaynak kodun tamamını AGPL-3.0
  altında erişilebilir tutasın (barındırılan, SaaS ya da ağ üzerinden kullanım
  dahil, AGPL 13. madde) ve aşağıdaki yazar atfını koruyasın.
- Bu çalışmayı kapalı kaynaklı ya da tescilli bir üründe kullanmak, ya da kapalı
  bir SaaS olarak çalıştırmak için **ayrı bir yazılı ticari lisans** gerekir; bu
  lisans telif ya da gelir payı içerebilir. [NOTICE](../../NOTICE) 8. bölüme bak ve
  benimle iletişime geç.

### Atıf (zorunlu)

AGPL-3.0 7(b) maddesi gereği, aşağıdaki atıf bu projenin her kopyasında,
çatalında ve dağıtımında görünür ve değiştirilmemiş hâlde korunmalıdır:

> **Miabeyefendi (Mustafa Ihsan Albayrak)** - https://github.com/Miabeyefendi

### Sorumluluk reddi

Bu yazılım hiçbir garanti verilmeksizin "olduğu gibi" sunulur. Tamamen kendi
riskinle çalıştırırsın ve etkileşime girdiği üçüncü taraf platformların kullanım
koşullarına uymak dahil, kullanımından yalnızca sen sorumlusun. Valve ve Steam
yazarla bağlantılı değildir ve bu projeyi onaylamış değildir; adları ve markaları
sahiplerine aittir. Yazar; hesap yasaklanması, veri kaybı ya da başka hiçbir
zarardan, yürürlükteki yasaların izin verdiği azami ölçüde sorumlu tutulamaz.
Koşulların tamamı [LICENSE](../../LICENSE) ve [NOTICE](../../NOTICE) dosyalarındadır.

---

## 📬 İletişim

- GitHub: [@miabeyefendi](https://github.com/Miabeyefendi)
- Ticari lisans ya da gelir paylaşımı için GitHub profilim üzerinden ulaş.
