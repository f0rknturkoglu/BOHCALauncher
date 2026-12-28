# BOHCA Windows geliştirme ortamı

15 Ekim 2026 tarihinde doğrulandı. İlk ortam hazırlığının üzerine yerel BOHCA
0.1.0 alpha uygulaması eklendi. Güncel ürün durumu için IMPLEMENTATION-STATUS.md,
çalıştırma için USER-GUIDE.md ve ölçümler için PERFORMANCE.md dosyasına bakın.

## Yeni makinede kurulum

Windows x64 üzerinde Microsoft App Installer / WinGet bulunmalıdır. Git yoksa
önce `winget show --id Git.Git --exact --source winget`, ardından
`winget install --id Git.Git --exact --source winget` çalıştırın.

```powershell
git clone https://github.com/f0rknturkoglu/BOHCALauncher.git
Set-Location .\BOHCALauncher
# Önce betiği inceleyin; değişiklik yapmadan eksikleri görün:
Get-Content .\scripts\bootstrap-windows.ps1
.\scripts\bootstrap-windows.ps1 -CheckOnly
.\scripts\bootstrap-windows.ps1
# Kurulumdan sonra yeni PowerShell terminalinde:
.\scripts\doctor.ps1 -SmokeTest
```

Bootstrap Windows PowerShell 5.1 ve PowerShell 7 ile uyumludur. Git, Node ve
Visual Studio kurucuları gerekirse UAC ister; kullanıcı bu isteği kendisi
yanıtlar. Betik kendini yükseltmez, güvenlik/sertifika/antivirüs veya kalıcı
execution policy ayarlarını değiştirmez. Kurum politikası betik çalıştırmayı
engelliyorsa yöneticinizin onaylı yöntemini kullanın.

Mevcut komutlar yeniden kurulmaz. Rust sürümü ve bileşenleri ayrıca kontrol
edilir. Her paket hatası ayrı raporlanır; diğer paketlerle devam edilir ve hata
varsa çıkış kodu 1 olur. `-SkipAgents` ve `-SkipUtilities` isteğe bağlı grupları
atlar. Kimlik bilgileri, kullanıcı ajan ayarları ve PowerShell profilleri
yazılmaz. WinGet dışındaki Rust/ajan paketleri sürüme sabitlenmiştir; uyumlu
mevcut kurulumlar korunur. WinGet önkoşulları güncel resmi paketlerden çözülür.

Cargo-binstall ilk kurulumu resmi GitHub arşivinin kayıtlı SHA-256 değeriyle
doğrulanır. Araçlar önce upstream hazır ikililerden, gerektiğinde binstall'ın
QuickInstall kaynağından alınır; mevcut imzalar doğrulanır. Kaynaktan derlemeye
geçiş kapalı, binstall telemetrisi kapalıdır. Uzak PowerShell betikleri doğrudan
çalıştırılmaz. Kullanıcı npm/Bun prefix ayarları değiştirilmez; özel ve yazılamayan
bir prefix kullanılıyorsa paket yöneticisinin hatası raporlanır.

## Doğrulanan sistem ve araçlar

Windows 10 Pro x64, build 19045; 8 mantıksal işlemci, 31.9 GiB RAM.
VS Build Tools 2022 17.14.41, MSVC 14.44.35207, Windows SDK 10.0.26100.0.

| Araç | Sürüm | İşlem |
|---|---|---|
| Git / Git Bash | 2.55.0.windows.5 / Bash 5.3.15 | Mevcut |
| WinGet | 1.29.380 | Mevcut |
| PowerShell | Harici terminal 7.6.7; Codex paketindeki 7.6.5 | Harici terminal için 7.6.7 kuruldu |
| rustup | 1.29.1 | Mevcut |
| rustc / Cargo | 1.99.0 / 1.99.0 | Stable 1.98.1'den güncellendi; depoya 1.99.0 sabitlendi |
| rustfmt / Clippy | 1.10.0-stable / 0.1.99 | Güncellendi |
| rust-analyzer | 1.99.0 | Rustup bileşeni kuruldu |
| rust-src / llvm-tools-preview | 1.99.0 araç zinciri | Kuruldu |
| ripgrep / fd / fzf / bat | 15.2.0 / 10.5.0 / 0.74.4 / 0.26.1 | Mevcut |
| ast-grep | 0.51.0 | Upstream hazır ikili; `ast-grep.exe` kullanın |
| cargo-binstall | 1.25.3 | Mevcut |
| bacon | 3.26.0 | İmzası doğrulanan QuickInstall ikilisi |
| cargo-nextest | 0.9.148 | Upstream hazır ikili |
| cargo-audit | 0.22.2 | İmzası doğrulanan QuickInstall ikilisi |
| cargo-deny / cargo-machete | 0.20.2 / 0.9.2 | Upstream hazır ikililer |
| cargo-bloat | 0.12.1 | İmzası doğrulanan QuickInstall ikilisi |
| cargo-llvm-cov / sccache | 0.9.1 / 0.18.0 | Upstream hazır ikililer |
| just / jq | 1.59.0 / 1.8.2 | just kuruldu; jq mevcut |
| Node.js / npm / Bun | 24.20.0 / 11.19.0 / 1.4.0 | Mevcut; yalnızca ajanlar için |
| Codex CLI | 0.162.1; masaüstü uygulaması 0.162.0-alpha.17.2 | Harici terminal için resmi npm CLI kuruldu |
| OMP / Pi | 18.11.0 / 1.2.0 | OMP mevcut; resmi Pi npm paketi kuruldu |

VS Code bulunamadı; isteğe bağlı olduğu için kurulmadı. cargo-expand
nightly gereksinimi doğurabilecek isteğe bağlı bir araç olduğundan eklenmedi.
hyperfine ve tokei gerekli olmadığı için atlandı. Mevcut cargo-update 22.1.1
korundu. Scoop, WSL, MinGW, MSYS2, Docker veya alternatif linker kurulmadı.

İlk upstream-only binstall denemesi bacon, cargo-audit ve cargo-bloat için
ikili bulamadı. İmzalı QuickInstall paketleriyle tamamlandı; açık kurulum hatası
kalmadı. `sg.exe` de kuruludur ancak bu sürümde deprecated uyarısı verir;
belgelerde gerçek ve önerilen `ast-grep` adı kullanılır.

## Rust ve linker

`rust-toolchain.toml` stable yayın olan 1.99.0'ı, Rust 2024 için gereken
araçlarla sabitler. Global varsayılan `stable-x86_64-pc-windows-msvc` kalır;
depoda sabit sürüm seçilir. Host ve kurulu native target:
`x86_64-pc-windows-msvc`. Standart Cargo/rustup MSVC keşfi çalışır;
Developer Command Prompt açmak veya linker yolunu hardcode etmek gerekmez.

Kontrol edilen linker, Visual Studio dizini altındaki
`VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\link.exe` dosyasıdır.
Geçici Rust projesi `kernel32` içindeki `GetCurrentProcessId` işlevine bağlandı,
derlendi ve çalıştı; `cargo check`, Clippy `-D warnings`, nextest (1 test) ve
Rust AST araması geçti. Geçici proje temizlendi. Bu ilk doğrulama yalnızca
araç zincirini ölçtü; sonradan eklenen uygulamanın sonuçları PERFORMANCE.md içindedir.

## Geliştirme ve derleme hızı

Varsayılan: Cargo incremental geliştirme derlemesi; kalıcı `RUSTC_WRAPPER`
veya `CARGO_INCREMENTAL` değişkeni eklenmedi. `.cargo/config.toml` oluşturulmadı:
doğrulanan bir global wrapper, jobs veya linker ayarı gerekmiyor. Cargo'nun
varsayılan paralelliği bu 8 işlemcili / 32 GiB sistem için korundu.

`doctor.ps1 -SmokeTest -Benchmark` ile alınan örnek (ms; üç tekrar ortalaması):

| Strateji | İlk build | Değişikliksiz build | cargo check | Kaynak zamanı değişince build |
|---|---:|---:|---:|---:|
| Incremental, wrapper yok | 957.7 | 163.1 | 396.4 | 482.4 |
| sccache, incremental=0 | 3793.9 | 168.8 | 445.3 | 566.2 |

Bu bağımlılıksız, küçük sentetik örnek uygulama performansı için genellenemez.
Son sütunda yalnızca dosya zamanı değişir, kaynak baytları aynıdır; sccache
için elverişli bir tekrar durumudur. Buna rağmen toplam süre iyileşmedi.
5 Rust cache hit, 2 miss görüldü; binary crate derlemesi cache dışı kaldı.
İlk build sccache başlangıç maliyetini de içerir. Daha büyük çalışma alanı/CI
ortaya çıktığında yeniden ölçün. sccache incremental Rust derlemelerini
önbelleklemez; [resmi sınırlamalar](https://github.com/mozilla/sccache/blob/main/docs/Rust.md).

Tek terminalde geçici deney, mevcut ortam değerlerini geri yükleyerek:

```powershell
$oldWrapper = $env:RUSTC_WRAPPER
$oldIncremental = $env:CARGO_INCREMENTAL
try {
    $env:RUSTC_WRAPPER = (Get-Command sccache).Source
    $env:CARGO_INCREMENTAL = '0'
    cargo check
    sccache --show-stats
} finally {
    $env:RUSTC_WRAPPER = $oldWrapper
    $env:CARGO_INCREMENTAL = $oldIncremental
}
```

Çalışma alanında hedefli `cargo check -p <crate>`,
`cargo fmt --check`, `cargo clippy -p <crate>` ve `cargo nextest run` kullanın.
Sık `cargo clean` yapmayın; Cargo registry/git cache ve yerel `target/` korunsun.
Uygulama küçük çekirdek crate'ler ve ince executable kullanır. Uzun dizin
zincirleri yerine kısa yerel checkout
yolları kullanın. Antivirüs istisnası veya özel linker ayarı gerekmedi.

GitHub her push'ta biçim, clippy ve test kontrollerini ayrı işler olarak çalıştırır
(`.github/workflows/checks.yml`). Derleyici sürümü `rust-toolchain.toml` dosyasından
gelir. Eylemler commit kimliğiyle sabittir; güncellerken kimliği ve yanındaki sürüm
notunu birlikte değiştirin.

## Kabul ve tekrar kontrol

```powershell
.\scripts\bootstrap-windows.ps1 -CheckOnly
.\scripts\doctor.ps1
.\scripts\doctor.ps1 -SmokeTest -Benchmark
rustup show
cargo nextest --version
cargo bloat --version
cargo llvm-cov --version
```

Son iki yardımcı Cargo alt komutu olarak çağrılır; executable'a yalnızca
`--version` vermek geçerli değildir. Doctor bu ayrımı uygular. Smoke/benchmark
yalnızca kendisine ait, mutlak yolu doğrulanmış geçici dizini siler; mevcut
ortam değişkenlerini geri yükler. sccache kullanıldığında normal yerel cache
ve istatistikleri kalır; sayaçlar sıfırlanmaz. Başlangıçta kullanıcı Cargo
`config` / `config.toml` veya wrapper ayarı bulunmadı.

PATH üzerinde Codex'in paketlediği ikinci Git, Node, rg ve PowerShell ile
sistemdeki kurulumlar birlikte bulunabilir; silinmediler. `doctor.ps1` çözümleme
yollarını gösterir. Yeni harici terminalde PowerShell 7.6.7 ve npm Codex 0.162.1;
Codex içindeki terminalde uygulamanın kendi sürümleri öne geçebilir.

Kurulum için bekleyen manuel işlem yoktur. Ajan sağlayıcı oturum açma adımları
kullanıcıya aittir; [ajan kılavuzuna](AGENT-HARNESS.md) bakın.

## Değiştirilmiş GPUI kopyaları

`vendor/`, GPUI 0.3.0'ın iki Windows paketinin küçük değişiklikler içeren kopyalarını tutar.
Nedenleri ve GPUI güncellenirken yapılacaklar `vendor/README.md` dosyasındadır. Çalışma alanına
dahil değildir; çizim beklemesinin testi ayrıca çalıştırılır:

```powershell
cargo test --locked -p gpui_platform_windows --lib -- frames_stop
```

Başarım bütçeleri, bilgisayar başka iş yapmıyorken ve `target\bench-fixtures` hazırken
denetlenir. Bu örnek kitaplıklarda kapak yoktur. Bellek bütçesi için `-FixtureRoot` ile,
kapakları olan bir kitaplığın kopyasını içeren klasör verilir:

```powershell
.\scripts\measure-windows.ps1 -Counts 2000 -MaxIdleCpuPercent 0.1
.\scripts\measure-windows.ps1 -Counts 1000 -FixtureRoot <klasör> -Scroll -MaxWorkingSetMiB 200
```

## Arayüz yazıları ve diller

Kullanıcının gördüğü her yazı `crates/bohca-core/locales/` altındaki `en.json` ve `tr.json`
dosyalarındadır; kodda yalnızca anahtarı durur:

```rust
t!("common.play")                      // &'static str
t!("hero.rate_score_10", score = 7)    // String; {score} yerine 7 yazılır
```

- Yeni yazı iki dosyaya da aynı anahtarla (`bölüm.kısa_ad`) eklenir. Değerlerin adları aynı
  olmalıdır, cümledeki yerleri değişebilir. Tekili farklı olan diller için `anahtar#one` eklenir.
- `const` listelerde ve veride yazı değil anahtar tutulur, gösterirken `text(anahtar)` çağrılır.
  Kayıtlı kodlar (`failed`, `account` gibi) çevrilmez; adlarını `ui/names.rs` verir.
- Bir yazıya bakarak karar verilmez. Günlük kayıtları ve konsol çıktısı İngilizcedir.
- Yeni dil: `locales/` altına dosya, `i18n.rs` içindeki `Language` ve `LanguageChoice` türlerine
  birer satır.

Eksik, kullanılmayan ya da değerleri uyuşmayan yazıları testler bulur:

```powershell
cargo test --locked -p bohca-core i18n
```

## Sürüm hazırlama ve imza anahtarı

`scripts\package-windows.ps1` kurulum dosyasını, taşınabilir ZIP'i ve `SHA256SUMS.txt`
dosyasını `dist\` içine yazar. İmza anahtarı varsa `update.json` ve `update.json.sig`
dosyalarını da ekler. Kurulu BOHCA'lar yeni sürümü bu ikisinden öğrenir.

- Gizli anahtar deponun dışında, `%USERPROFILE%\.bohca-signing\update.key` dosyasındadır.
  Başka bir yerdeyse `-SigningKey` ile verilir. Depoya, GitHub'a veya günlüklere girmez.
- Açık anahtar `crates/bohca-metadata/src/update-key.pub` dosyasındadır ve programın içine
  girer. İkisi eşleşmezse imzalama reddedilir.
- **Gizli anahtarın çevrimdışı bir yedeği olmalıdır.** Kaybolursa kurulu BOHCA'lar yeni
  sürümleri tanımaz ve herkesin elle yeniden kurması gerekir.

Yayınlarken GitHub sürümünün etiketi `v<sürüm>` olmalı, `dist\` içindeki beş dosyanın hepsi
eklenmeli ve sürüm "pre-release" işaretlenmemelidir; BOHCA yalnızca GitHub'ın "latest"
saydığı sürüme bakar. GitHub'daki Package iş akışında anahtar yoktur, onun dosyaları
güncelleme duyurmaz.

Güncellemeyi yayınlamadan denemek için geliştirme derlemesi, `BOHCA_TEST_UPDATE_SERVER` ve
`BOHCA_TEST_UPDATE_KEY` değişkenleriyle bir deneme sunucusuna yönlendirilebilir. Sürüm
derlemesinde bu değişkenler yoktur.

Aynı şekilde `BOHCA_SAMPLE_CAPTURES`, geliştirme derlemesinde galeriye bu bilgisayarın
klasörleri yerine örnek bir klasör gösterir; içinde `steam` (Steam klasörünün düzeniyle) ve
`game-bar` bulunur.

`BOHCA_TEST_GOG`, geliştirme derlemesinde GOG indirmelerini `http://127.0.0.1:<port>`
adresindeki bir deneme sunucusuna yönlendirir. Dosyaları başka bir porttan vermelidir.
`BOHCA_TEST_ITCH` aynısını itch.io için yapar; butler da o sunucudan istenir ve kayıtlı anahtar
yerine `test-key` gönderilir. Biri ayarlıyken öteki mağazaya ulaşılmaz.
`--smoke-…` ile açılan pencereler bu değişkenlerden biri yoksa indirme başlatmaz ve sürdürmez; böylece
gerçek bir kitaplığın kopyası gerçek oyun klasörüne yazmaz.
