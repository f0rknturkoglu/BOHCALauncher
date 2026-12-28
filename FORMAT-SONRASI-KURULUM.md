# BOHCA — format sonrası geliştirme ortamı ve ajan harness kurulumu

Son yerel doğrulama: **16 Ekim 2026**. Proje: **0.4.2-alpha**, veritabanı şeması 6.
Bu dosya Windows'u yeniden kurduktan sonra Rust geliştirme ortamını, Codex / OMP /
Pi araçlarını ve paketleme düzenini geri kurmak için hazırlanmıştır.

## 1. Format atmadan önce

GitHub'a push edilenler kaynak kod, Cargo.lock, proje ayarları, betikler ve
belgelerdir. Aşağıdaki yerel veriler Git'e dahil değildir; formatlanmayacak bir
diske veya özel yedeğe ayrıca alınmalıdır.

| Veri | Mevcut konum / yapılacak işlem |
|---|---|
| BOHCA kütüphanesi | `%LOCALAPPDATA%\BOHCA\BOHCA\data` — Settings içinden kesin yolu kontrol et |
| Tutarlı veritabanı yedeği | BOHCA'nın SQLite backup işlemiyle yeni bir dosya oluştur; JSON export'u da ayrı al |
| Kapaklar ve görseller | Veri klasöründeki `artwork` ve varsa başka yerde tutulan kullanıcı görsellerini kopyala; tek SQLite/JSON dosyası görselleri taşımaz |
| Yerel dağıtım paketleri | Projedeki `dist\` — EXE, portable ZIP, setup, sağlama toplamları, güncelleme bilgisi ve eski sürümler; bu klasör Git tarafından yok sayılır |
| **Güncelleme imza anahtarı** | `%USERPROFILE%\.bohca-signing\update.key` — çevrimdışı ve özel bir yere kopyala, format sonrası aynı yere koy. Kaybolursa kurulu BOHCA'lar yeni sürümleri tanımaz ve aynısı yeniden üretilemez |
| Kişisel ajan ayarları | `%USERPROFILE%\.codex`, `.omp`, `.pi` içindeki kendi talimat/ayar/skill dosyalarını özel yedekte sakla; kimlik bilgilerini repoya koyma |
| Diğer projeler | Commit edilmemiş dosyalar, `.env` dosyaları, özel SSH anahtarları ve başka uygulama verileri kendi özel yedeklerinde kalmalı |

Veri klasörünü ayrıca komple kopyalayacaksan önce BOHCA'yı kapat. Açık veritabanının
yalnızca `library.sqlite3` dosyasını kopyalamak WAL içindeki son değişiklikleri
kaçırabilir; uygulamanın tutarlı backup işlemini kullan. Yedeğin dosya boyutunu ve
kopyanın açılabildiğini kontrol et. Bu rehberi okumak yedek oluşturmaz.

Windows Credential Manager / DPAPI ile korunan API anahtarlarının, Epic refresh
tokenının ve GOG tarayıcı oturumunun temiz Windows kurulumuna dosya kopyalayarak
taşınacağı varsayılmamalı. Format sonrası sağlayıcılara yeniden giriş yap; Steam,
SteamGridDB ve IGDB değerlerini kendi güvenli kaynağından Settings'e yeniden gir.
Bu belgede kişisel anahtar, token, parola veya giriş kodu bulunmaz.

Eski proje yolu `C:\Users\furka\Desktop\projelerim\BOHCALauncher` idi. Yeni
bilgisayarda aynı yol zorunlu değil. Ancak kütüphanedeki mutlak oyun/görsel yolları
kullanıcı adı veya disk harfi değişince kontrol edilmeli; gerekirse launch
profillerini onar ve görselleri yeniden seç. Otomatik yol taşıma garantisi yoktur.

`target\` temizlendi; 14,3 GiB derleme/deneme çıktısı kaldırıldı. Git'ten veya
yedekten geri getirilmesi gerekmez; Cargo yeniden üretir. Yerel `dist\` korunmuştur.

## 2. Temiz Windows'ta hızlı kurulum

Windows x64 üzerinde Microsoft App Installer / WinGet'i hazırla. Windows Update'i,
ekran kartı sürücüsünü ve gerekli yeniden başlatmaları tamamla. Normal kullanıcı
terminalinde başla; bütün ortamı yönetici olarak çalıştırmak gerekmez.

Git henüz yoksa Windows PowerShell'de:

```powershell
winget show --id Git.Git --exact --source winget
winget install --id Git.Git --exact --source winget
```

Yeni terminal aç, istediğin proje üst klasörüne geç ve klonla:

```powershell
git clone https://github.com/f0rknturkoglu/BOHCALauncher.git
Set-Location BOHCALauncher
Get-Content .\scripts\bootstrap-windows.ps1
.\scripts\bootstrap-windows.ps1 -CheckOnly
.\scripts\bootstrap-windows.ps1
```

Bootstrap Windows PowerShell 5.1 ile de çalışır. Eksik araçları kurar; uyumlu mevcut
araçları kullanır, kullanıcı ayarlarını ve giriş bilgilerini değiştirmez. Git,
Node veya Visual Studio kurucusu UAC sorarsa ilgili Windows penceresinde yanıtla.
Çıkış kodu 1 veya kurulum hatası varsa hatayı giderip betiği yeniden çalıştır.
VS/SDK kurulumu yeniden başlatma isterse önce onu tamamla.

Yeni **PowerShell 7** terminali aç, aynı proje klasörüne dön:

```powershell
.\scripts\doctor.ps1
.\scripts\doctor.ps1 -SmokeTest
cargo fmt --all --check
cargo check --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo nextest run --locked --workspace
cargo run --locked -p bohca-app
```

Doctor'ın `-SmokeTest` seçeneği geçici küçük native Rust projesini derler; BOHCA'nın
tüm davranışlarını test etmez. Cargo kontrolleri gerçek çalışma alanını kapsar.
Nextest yoksa `cargo test --locked --workspace` kullanılabilir. İlk derleme temiz
Cargo cache nedeniyle önceki incremental derlemelerden daha uzun sürebilir.

PowerShell betik politikası veya kurum kuralı çalıştırmayı engelliyorsa güvenlik
ayarlarını topluca kapatma; politikaya uygun kurulum yöntemini kullan. npm araçları
için `.ps1` yerine `npm.cmd`, `codex.cmd`, `omp.cmd`, `pi.cmd` kullanılabilir.

## 3. Bootstrap'ın kurduğu ortam

| Katman | Kurulum / kaynak |
|---|---|
| Git ve Git Bash | WinGet `Git.Git` |
| Harici PowerShell 7 | WinGet `Microsoft.PowerShell` |
| Native C++ önkoşulları | VS 2022 Build Tools `Microsoft.VisualStudio.2022.BuildTools`, C++ VCTools workload ve Windows SDK |
| Rust | WinGet `Rustlang.Rustup`; `rust-toolchain.toml` içindeki **1.99.0**, `x86_64-pc-windows-msvc` |
| Rust bileşenleri | rustfmt, clippy, rust-analyzer, rust-src, llvm-tools-preview |
| Metin / dosya araçları | `BurntSushi.ripgrep.MSVC`, `sharkdp.fd`, `junegunn.fzf`, `sharkdp.bat` |
| Hazır Cargo araçları | cargo-binstall üzerinden aşağıdaki sabit sürümler |
| OMP harness | Bun (`Oven-sh.Bun`) ve `@oh-my-pi/pi-coding-agent@18.11.0` |
| Pi harness | Node LTS (`OpenJS.NodeJS.LTS`) ve `@earendil-works/pi-coding-agent@1.2.0` |
| Bağımsız Codex CLI | Node LTS ve `@openai/codex@0.162.1` |

Cargo araçlarının bootstrap sürümleri:

| Araç | Sürüm | Amaç |
|---|---|---|
| cargo-binstall | 1.25.3 | Hazır ikili kurulum; ilk arşiv SHA-256 ile doğrulanır |
| ast-grep | 0.51.0 | Rust AST arama / dönüşüm |
| bacon | 3.26.0 | Geliştirme sırasında kontrol takibi |
| cargo-nextest | 0.9.148 | Test çalıştırma |
| cargo-audit | 0.22.2 | Bilinen bağımlılık açıkları |
| cargo-deny | 0.20.2 | Lisans / kaynak / bağımlılık politikası |
| cargo-machete | 0.9.2 | Kullanılmayan doğrudan bağımlılıklar |
| cargo-bloat | 0.12.1 | İkili boyutu analizi |
| cargo-llvm-cov | 0.9.1 | Kod kapsamı |
| sccache | 0.18.0 | İsteğe bağlı ayrı cache deneyi |
| just | 1.59.0 | Görev komutları için yardımcı araç |

WinGet paketleri gelecekteki manifestlere göre değişebilir; yukarıdaki düzen tüm
Windows kurucularını aynı baytlara sabitlemez. Rust araç zinciri, ajan npm/Bun
paketleri ve Cargo araçları betikte sürüme sabittir; uygulama bağımlılıklarını
`Cargo.lock` ve `--locked` ile koru. Bir sabit sürüm artık dağıtılmıyorsa resmi
kaynağı doğrulayıp betiği bilinçli güncelle; farklı bir sürümü sessizce eşdeğer sayma.

Yalnız uygulama geliştirmek için ajan kurulumlarını `-SkipAgents` ile atlayabilirsin.
`-SkipUtilities`, Cargo yardımcı araçlarını atlar. Varsayılan tam kurulum her iki
grubu da içerir. Node ve Bun **BOHCA'nın build/runtime bağımlılığı değildir**.

## 4. Ayrı kurulacak paketleme ve yardımcı araçlar

Aşağıdaki kimlikler 16 Ekim 2026'da `winget show` ile doğrulandı. İhtiyacın olan
satırları çalıştır; bunlar bootstrap'ın otomatik kapsamına dahil değil:

```powershell
# GitHub oturumu ve push/release işlemleri için:
winget show --id GitHub.cli --exact --source winget
winget install --id GitHub.cli --exact --source winget

# JSON komut satırı yardımcısı:
winget show --id jqlang.jq --exact --source winget
winget install --id jqlang.jq --exact --source winget

# Windows installer üretmek için:
winget show --id JRSoftware.InnoSetup --exact --source winget
winget install --id JRSoftware.InnoSetup --exact --source winget

# Epic/GOG giriş yüzeyi için; offline kütüphaneyi açmak için gerekmez:
winget show --id Microsoft.EdgeWebView2Runtime --exact --source winget
winget install --id Microsoft.EdgeWebView2Runtime --exact --source winget
```

Inno Setup 6.7.3 kullanıldı. Paketleme betiği `ISCC.exe` PATH'te olmasa da standart
kullanıcı/makine Inno Setup 6 dizinlerini arar. WebView2 uygulama tarafından
sessizce kurulmaz. VC++ runtime `bohca.exe` içindedir, ayrıca kurulması gerekmez. VS Code isteğe bağlıdır; önceki ortamda kurulmamıştı.
WSL, MinGW, MSYS2, Docker ve nightly bu proje için gerekli değildir.

## 5. Codex, OMP ve Pi'yi geri kurma

Codex masaüstü uygulamasını resmi [Windows kurulum sayfasından](https://learn.chatgpt.com/docs/windows/windows-app)
yeniden kur ve hesabınla giriş yap. Masaüstü uygulaması bootstrap tarafından
kurulmaz. CLI ve masaüstü sürümleri farklı olabilir; bu ortamda bağımsız CLI
0.162.1, masaüstüyle gelen CLI 0.162.0-alpha.17.2 idi.

Bootstrap bağımsız CLI'yi kurar. Gerekirse aynı sabit sürümün elle kurulumu:

```powershell
npm.cmd install -g --ignore-scripts --no-fund --no-audit @openai/codex@0.162.1
codex.cmd --version
codex.cmd login
codex.cmd login status
```

Resmi kaynaklar: [Codex CLI](https://learn.chatgpt.com/docs/codex/cli),
[kimlik doğrulama](https://learn.chatgpt.com/docs/auth).

OMP ve Pi için bootstrap'ın kullandığı komutlar:

```powershell
bun install -g @oh-my-pi/pi-coding-agent@18.11.0
npm.cmd install -g --ignore-scripts --no-fund --no-audit @earendil-works/pi-coding-agent@1.2.0
omp.cmd --version
pi.cmd --version
```

Bu sabit OMP sürümü Bun >=1.3.14, Pi sürümü Node >=22.19 gerektirir. Kontrol edilen
eski ortam Node 24.20.0 / npm 11.19.0 / Bun 1.4.0 kullanıyordu. Ajanları **ayrı
terminal oturumlarında**, depo kökünden başlat:

```powershell
codex.cmd
# Alternatif oturumda:
omp.cmd
# Bir başka alternatif oturumda:
pi.cmd
```

OMP/Pi içinde `/login` ile kendi sağlayıcına giriş yap. Araçların kurulu olması
hesap/API erişiminin hazır olduğu anlamına gelmez. Eski kimlik dosyalarını repoya
taşıma. GitHub erişimi için `gh auth login`, sonra `gh auth setup-git` ve
`gh auth status` kullan; Git commit adı/e-postasını kendi tercihinle ayarla.

### Proje talimatları ve Rust zekâsı

- Ortak kaynak [AGENTS.md](AGENTS.md). Codex, OMP ve Pi aynı proje talimatlarını okur.
- Git'teki [.omp/config.yml](.omp/config.yml), `astGrep.enabled: true` içerir.
  OMP'de AST dönüşümleri ve LSP yerleşiktir; ayrıca MCP sunucusu kurulmaz.
- Projeye özel `.pi/settings.json` oluşturulmadı; olmayan dosyayı geri yüklemeye çalışma.
- `rust-analyzer` rustup bileşeni ve PATH üzerinden keşfedilir. Tanım, referans,
  tür, implementasyon ve rename işlemlerinde LSP kullan; `rg` semantik arama değildir.
- Yapısal aramada Windows executable adı `ast-grep.exe`; deprecated `sg.exe`
  adına güvenme. `rg` metin, `fd` dosya keşfi içindir.
- OMP/Pi Git Bash'i `C:\Program Files\Git\bin\bash.exe` üzerinden keşfeder.
  PATH'teki `C:\Windows\System32\bash.exe` WSL başlatıcısı olabilir.

```powershell
omp.cmd config get astGrep.enabled
omp.cmd config get lsp.enabled
rust-analyzer --version
ast-grep.exe --version
Get-Command git,node,pwsh,codex,omp,pi,rg,fd,ast-grep -All
```

### Kişisel ayarlar, skill ve eklentiler

Proje ayarları Git'ten gelir. Kullanıcı dizinindeki `.codex` (veya özel
`CODEX_HOME`), `.omp\agent` ve `.pi\agent` ayarları ayrı yereldir. Kendi talimat ve
skill dosyalarını özel yedekten inceleyerek geri al; API anahtarı içerebilen ayarları
paylaşma. Eski makineye ait mutlak yolları yeni konuma göre düzelt.

Bu ortamda Codex'in eklenti önbelleğinde aşağıdaki gruplar görüldü. Önbellekte
bulunmaları hepsinin etkin veya bağlı olduğunu kanıtlamaz. İhtiyaç duyduklarını
uygulamadaki eklenti ekranından yeniden kur/bağla; cache klasörünü elle taşımak
bir kurulum veya hesap bağlantısı yerine geçmez.

| Grup | Önbellekte görülen adlar |
|---|---|
| Uygulama / tarayıcı araçları | browser, chrome, code-review, codex-app-tools, computer-use, unified-computer-use, visualize |
| Geliştirme / tasarım | codex-security, creative-production, product-design, plugin-management, superpowers, sites, supabase, vercel, hugging-face |
| Hesap / içerik bağlantıları | github, gmail, google-calendar, google-contacts, google-drive, outlook-email, zotero |
| Belge / kişiselleştirme | openai-templates, work-pets, write-like-me; runtime documents, pdf, presentations, spreadsheets, template-creator |

`.codex\skills\.system` uygulamanın sistem skill'lerini içeriyordu; ayrıca kişisel
skill dizini görülmedi. Özel oluşturulan eklentiler varsa kendi kaynaklarını özel
yedekten koru. Bu eklentiler BOHCA'nın derlenmesi veya çalışması için gerekmez;
gerekli çekirdek harness Codex/OMP/Pi ve yukarıdaki Rust araçlarıdır.

## 6. Derleme, kontroller ve dağıtım

Native uygulama Rust 2024 + egui/eframe/wgpu + SQLite kullanır. Electron, Tauri,
React veya JavaScript uygulama runtime'ı yoktur. `Cargo.lock` silerek bağımlılıkları
yeniden çözme; normal geliştirmede Cargo incremental derlemesini kullan.

```powershell
cargo run --locked -p bohca-app
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo nextest run --locked --workspace
cargo audit
cargo deny check
cargo machete
```

Son uygulama doğrulaması: **63 test geçti**, bir isteğe bağlı canlı metadata testi
atlandı; Clippy, fmt, audit ve deny geçti. Bu sonuçlar format sonrası kontrollerin
yerine geçmez. Canlı metadata testi kendi sağlayıcı girişlerini gerektirir.

Release / paket üretimi PowerShell 7 ve Inno Setup 6 ile:

```powershell
cargo build --release --locked -p bohca-app
.\scripts\package-windows.ps1 -SkipBuild
```

Çıktı `dist\BOHCA-<sürüm>-windows-x64\bohca.exe`, portable ZIP, setup ve
`dist\SHA256SUMS.json` olur. Aynı sürüm paketi zaten varsa `-ReplaceArtifacts`
önceki ZIP/setup/manifesti `dist\previous` altında korur. Temiz release derlemesini
her küçük değişiklikte tekrarlama; yerel `target\` ve Cargo cache normalde korunur.

Sccache varsayılan `RUSTC_WRAPPER` olarak ayarlanmadı. Yalnız ayrı deneyde
`CARGO_INCREMENTAL=0` ile kullanılmalı; incremental ile birlikte cache kazancı
iddia edilmemeli. Ayrıntılar [geliştirme belgesinde](docs/DEVELOPMENT.md).

Kabul denemelerinde üretim veritabanını test fixture'ı olarak kullanma. SQLite
online-backup kopyası al, seçili artwork dosyalarını kopyala/yollarını eşle ve
`--data-dir` ile yalıt. Thumbnail onarımı üretim klasörüne yazmamalı.

## 7. BOHCA verisini geri alma ve son kontrol

0.4.2 veya şema 6'yı destekleyen daha yeni bir uygulama kullan. Daha eski executable
bu şemayı açamaz. Settings'ten tutarlı SQLite yedeğini geri yükle; görselleri ayrıca
yerleştir. Mevcut veriyi geri yüklemeden önce onun da yedeğini al. Eski klasörü
bütünüyle taşıyacaksan uygulama kapalıyken çalış ve yeni veri yolunu doğrula.

Epic ve GOG'a yeniden bağlan; Steam/metadata sağlayıcı ayarlarını yeniden gir.
Steam/Epic/GOG/Amazon istemcilerini gerektiğinde yeniden kurup giriş yap; özellikle
Amazon'un 217 kaydı yerel istemci önbelleğinden geliyordu, canlı hesap senkronizasyonu
değildi. Oyun dosyaları ve launch profilleri için disk yollarını kontrol et.

- [ ] GitHub'daki kaynak kod ve bu rehber yeni makinede var.
- [ ] `doctor.ps1 -SmokeTest` ve çalışma alanı kontrolleri başarılı.
- [ ] Codex / OMP / Pi gereken hesaplarla açılıyor; girişler elle yenilendi.
- [ ] MSVC / SDK / rust-analyzer keşfediliyor; aktif target Windows MSVC.
- [ ] BOHCA offline açılıyor; yedekten beklenen oyunlar, düzenlemeler ve görseller geliyor.
- [ ] Sağlayıcı bağlantıları doğrulandı; oyun yolları yeni disk düzenine göre onarıldı.
- [ ] Eski özel yedek, geri yükleme doğrulanana kadar korunuyor.

Ayrıntılı kaynaklar: [ortam](docs/DEVELOPMENT.md), [ajanlar](docs/AGENT-HARNESS.md),
[kullanım](docs/USER-GUIDE.md), [bağlantılar](docs/CONNECTORS.md),
[0.4.2 kabul raporu](docs/RELEASE-0.4.2.md).
