# 🛠️ Geliştiriciler için SteamEdge

[English](../DEVELOPERS.md) · **Türkçe** · [Deutsch](./DEVELOPERS_DE.md) · [Español](./DEVELOPERS_ES.md) · [简体中文](./DEVELOPERS_ZH.md) · [Русский](./DEVELOPERS_RU.md)

[← README'ye dön](./README_TR.md)

Kodun nasıl düzenlendiği, nasıl çalıştırılıp test edildiği ve projenin uyduğu alışkanlıklar. Değişiklik göndermek için (lisans, pull request) önce [CONTRIBUTING.md](../../CONTRIBUTING.md#part-b---türkçe) dosyasını oku.

## Hazırlık

Node.js 20 ya da üstü (proje Node 24 ve npm 11 ile geliştiriliyor), paketlenmiş derleme için de Windows 10 ya da üstü gerekir.

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

| Komut | Ne yapar |
|---|---|
| `npm start` | Uygulamayı kaynak klasöründen çalıştırır |
| `npm test` | Bütün testleri çalıştırır: `tests/unit` altındaki Node testleri ve `tests/integration` altındaki Electron testleri (daha azı için `npm test -- unit`, `npm test -- integration` ya da dosya adının bir parçası) |
| `npm run verify` | Statik kontroller: eksik ve yinelenen öğe id'leri, dengesiz etiketler, karşılığı olmayan IPC kanalları, uzun çizgiler, ölü ayar anahtarları |
| `npm run lang` | Beş arayüz sözlüğünü denetler (eksik karşılıklar, yer tutucular, HTML taşıyan anahtarlar) |
| `npm run build` | Taşınabilir Windows x64 derlemesini `releases/` içine paketler |
| `npm run changelog` | `build/changelog/<sürüm>.md` içindeki, henüz `CHANGELOG.md`'de olmayan notları ekler |

Pull request açmadan önce `npm run verify` ve `npm run lang` ikisi de geçmelidir.

## Düzen

```
main.js                  ana süreç: pencereler, Steam bağlantıları, IPC işleyicileri, işler
preload.js               köprü: sayfadaki window.imu.*, her IPC kanalı için bir işlev
src/core/                içinde sayfa olmayan mantık
  steamEngine.js         Steam bağlantısı: giriş, envanter, pazar, başarımlar, sohbet
  farmController.js      kart düşürme çalışması (modlar, kuyruk, konum)
  realisticPlan.js       Gerçekçi Mod: hedefler, süreler, açılma zamanları
  resumeJobs.js          uygulama kapanırken ne çalışıyordu ve nasıl yeniden başlar
  windowFit.js           sayfanın pencereye ve arayüz ölçeğine nasıl uydurulduğu
  inventorySources.js    diğer oyunların envanterleri
  localProxy.js          SOCKS5 vekillerinin pencerede çalışmasını sağlayan küçük yerel vekil
  keyMigration.js        eski ayar, anahtar ve dosya adlarının yenilerine çevrilmesi
  logger.js              logs/ altındaki günlükler: olaylar, Steam bağlantı geçmişi, çökmeler
  translation.js         ana süreçte üretilen metinlerin çevirisi
src/services/            giriş, pazar ücreti betiği, güncelleme denetimi
src/utils/               csv.js (envanter dışa aktarma), quickNav.js (komut paleti sıralaması)
src/main/                arayüz: main.html, pages/, js/, style/, fonts/
src/login/               giriş ekranı
src/main/js/lang/        beş sözlük
build/                   build.js, verify.js, lang.js, changelog.js, changelog/ (sürüm notları)
tests/                   unit/, integration/, run.js
assets/, design/         README rozetleri ve düğmeleri, ekran görüntüleri
```

- **Tek pencere, düz betikler.** Arayüz HTML ve düz betiklerden oluşur, paketleyici yoktur. Sayfalar tek bir global kapsamı paylaşır; `common.js` içindeki bir işlev `settings.js`'ten çağrılabilir. Başka bir sayfadan bir şeye ihtiyaç duyan betik önce `typeof fn === 'function'` denetimi yapar.
- **Yükleme sırası önemlidir.** `main.html` önce `theme.js`, `i18n.js` ve `common.js`'i (sekmeler ve ortak yardımcılar), sonra ondan ayrılan ortak parçaları (para ve tarih için `format`, `modules`, `keyboard`, `rail`, `tooltip`, kısa mesaj ve masaüstü bildirimi için `notify`), sonra her sayfanın kullandığı pencere parçalarını (`sounds`, `profile`, `update`, `topbar`, `connection`, `accounts`), en son sayfa başına bir betiği yükler. Bir sayfanın kendinden önce (envanter için `prices.js` ve `sell.js`) ya da sonra (`realistic-options.js`) yüklenen yardımcıları olabilir. Betik yüklenirken çalışan kod yalnızca daha önceki bir betiğin tanımladığını kullanabilir; bir işlevin ya da olay işleyicisinin içindeki kod her şeyi kullanabilir.
- **Ana süreç de aynı şekilde bölünmüştür.** `main.js` veri klasörlerini hazırlar ve `src/backend/` altındaki modülleri birbirine bağlar; her alan için bir modül vardır (hesap başına çalışanlar için `accountjobs`, `cardfarm`, `connectionstate`, `hours`, `realistic`, `inventory`, `profile`, `achievements`, `market`, `sell`, `auth`, `system`, `settingsipc`...). Her biri ihtiyacını `ctx` olarak alan ve başkalarının kullandığını döndüren bir işlevdir.
- **Sayfa Node'a hiç dokunmaz.** Bağlam yalıtımı açık, Node tümleşimi kapalıdır ve bir Content Security Policy neyin yüklenebileceğini sınırlar. Sayfanın yapabildiği her şey `preload.js` içinde bir kanal ve ana süreçte onun işleyicisidir; bir tarafın karşılığı yoksa `npm run verify` hata verir.
- **Tek doğru kaynak Steam'dir.** Alınamayan bir sayı çizgi olarak gösterilir, asla tahmin edilmez.
- **Veriler exe'nin yanında durur** (`settings/`, `cache/`, `logs/`). Her JSON dosyası önce geçici bir dosyaya yazılır, diske işlenir, eskisinin üzerine yeniden adlandırılır ve son sağlam kopya `.bak` olarak kalır.
- **İşler ana süreçte,** hesap başına çalışır: kart düşürme (`farmController`), saat yükseltici, Gerçekçi Mod, anahtar etkinleştirme. Sayfa onları yalnızca başlatır, durdurur ve gösterir; bu yüzden pencere gizlense de iş sürer.

## Alışkanlıklar

- **Kod İngilizcedir:** tanımlayıcılar, yorumlar, günlük mesajları, öğe id'leri, IPC kanalları, ayar anahtarları ve dosya adları. Yorum neyi değil, nedeni anlatır.
- **Arayüz metni istisnadır.** Kaynak dili Türkçedir ve Türkçe metnin kendisi, `src/main/js/lang/` altındaki beş dosyada (`en`, `de`, `es`, `zh`, `ru`) sözlük anahtarıdır. Yeni metin beşinde de karşılık ister, ardından `npm run lang` çalıştırılır. Kısa ve genel bir kelimeyi anahtar yapma (başka yerdeki aynı kelimeyi de çevirir).
- **Saklanan veriyi yeniden adlandırma.** `settings/` ya da `cache/` altına yazılan bir anahtarın adını değiştirirsen eski adı `src/core/keyMigration.js` içine ekle ki eski sürümlerin dosyaları çalışmaya devam etsin.
- **Gerekçesiz bağımlılık yok.** Çalışırken yalnızca `steam-user`, `steam-session` ve `qrcode` gerekir. Yenisini eklemeden önce sor.
- **Depoya giren dosyaya gizli bilgi yazılmaz.** Ne token, ne çerez, ne anahtar. Günlüğe de asla yazılmaz.
- **Arayüze giren metin kaçışlanır.** Steam'den gelen her şey (adlar, mesajlar, hatalar) HTML'e konmadan önce `esc()` içinden geçer.

## Testler

`npm test` hepsini çalıştırır ve birkaç dakika sürer.

- **`tests/unit`** Node'da çalışır. Saf mantığı (kart düşürme, Gerçekçi Mod planı, sürdürme dosyaları, pazar ve anahtar kuyrukları, sahte bağlantıya karşı Steam motoru) ve ana sürecin bir bölümünü kapsar: test, işaret yorumları arasındaki bloğu keser ve yerine konan nesnelerle çalıştırır.
- **`tests/integration`** Electron'u `preload.js`'ten kurulan sahte bir IPC katmanıyla başlatır, gerçek sayfaları hiç gösterilmeyen bir pencerede açar, sonra tıklar, yazar ve sayfayı okur. Gözle bakılması gereken bir test ekran görüntüsü yazabilir (`SHOTS=<klasör>`) ve penceresini gösterebilir (`SHOW=1`). Yerleşim birkaç arayüz dilinde denetlenir, çünkü yer önce uzun kelimelerde biter.
- Arayüz değişikliği bunlardan birine eklenen bir denetimle gelir. Sayı yalan söyleyebilir, ekran görüntüsü söylemez: bak.

## Sürümler

Her sürümün `build/changelog/<sürüm>.md` içinde bir notu (sürüm metni ve `CHANGELOG.md` kaydı olur), `npm version` ile artırılmış bir numarası, bir derlemesi ve README ile notta her sürüm dosyasının SHA-256 değeri vardır. Değişiklikler `main` dalına CodeQL'den geçen bir pull request ile girer.
