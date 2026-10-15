# BOHCA ajan kullanımı

Doğrulama tarihi: 15 Ekim 2026. Codex birincil, Oh My Pi (OMP) ikincil,
Pi bağımsız alternatif ajandır. Node/Bun yalnızca bu araçların çalışması
içindir; BOHCA'nın derleme veya çalışma zamanı bağımlılığı değildir.

## Başlatma

Yeni PowerShell terminalinde:

```powershell
Set-Location .\BOHCALauncher
codex       # Birincil; ayrı terminalde kullanın
omp         # İkincil; ayrı terminalde kullanın
pi          # Alternatif; ayrı terminalde kullanın
```

Bu üç satır üç ayrı seçenek gösterir; bir oturumdayken diğerini başlatmak için
önce oturumdan çıkın veya yeni terminal açın. Farklı makinede checkout yolunu
uyarlayın. Kurulu bağımsız CLI sürümleri: Codex 0.162.1, OMP 18.11.0, Pi 1.2.0.
Codex masaüstü uygulaması kendi 0.162.0-alpha.17.2 CLI'sini önceleyebilir.
Npm sürümünü özellikle seçmek için `codex.cmd --version` kullanın.

Hiçbir sağlayıcıya otomatik giriş yapılmadı; mevcut kimlik bilgileri okunmadı,
yazılmadı veya kopyalanmadı. Gerekirse Codex'in etkileşimli giriş yönlendirmesini
izleyin; OMP ve Pi içinde `/login` çalıştırın. Bu kontrol sağlayıcıya model
isteği göndermedi; API/OAuth erişimi kullanıcı girişinden sonra doğrulanabilir.

## Ortak proje yönergeleri

Tek ortak kaynak depo kökündeki `AGENTS.md` dosyasıdır.

- Codex, global yönergelerin ardından depo kökünden çalışma dizinine doğru
  `AGENTS.override.md` / `AGENTS.md` dosyalarını keşfeder; daha yakın yönergeler
  ilgili kapsamda geçerlidir. [Resmi AGENTS.md belgesi](https://learn.chatgpt.com/docs/agent-configuration/agents-md).
- OMP'nin kurulu 18.11.0 `src/discovery/agents-md.ts` sağlayıcısı çalışma
  dizininden yukarı yürüyerek bağımsız `AGENTS.md` dosyalarını bulur. Ayrı bir
  kopya gerekmez. [Upstream keşif kodu](https://github.com/can1357/oh-my-pi/blob/main/packages/coding-agent/src/discovery/agents-md.ts).
- Pi, ajan dizini, çalışma dizini ve üst dizinlerden bağlam dosyalarını yükler.
  Aynı dizindeki `AGENTS.override.md`, `AGENTS.md` dosyasının yerine geçebilir.
  [Resmi yapılandırma belgesi](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/configuration.md).

## OMP yerleşik araçları ve Rust LSP

Mevcut resmi `@oh-my-pi/pi-coding-agent` 18.11.0 Bun dağıtımı korundu.
`omp --version`, `omp --help` ve native `omp grep` çalıştı. Yerleşik `read`,
`edit`, `write`, `grep`, `glob`, `ast_grep`, `ast_edit`, `lsp` araçları kullanılabilir;
bu işlevler için MCP sunucusu veya eklenti kurulmadı.

`ast_grep` bu sürümde varsayılan kapalıdır; `.omp/config.yml` içindeki
`astGrep.enabled: true` yalnızca bu depoda etkinleştirir. `astEdit.enabled`,
`grep.enabled`, `glob.enabled` ve `lsp.enabled` mevcut varsayılanlarda true'dur.
İleri düzey araçlar OMP'nin discoverable tool mekanizmasında sunulabilir;
CLI help'in kısa varsayılan araç listesi tüm araçların listesi değildir.
`find.enabled=auto` model rolüne bağlı anlamsal aramadır; bu özellik için
sağlayıcı veya model ayarı değiştirilmedi. Dosya bulmak için `glob`, komut
satırında `fd` kullanılabilir.

```powershell
omp config get astGrep.enabled
omp config get astEdit.enabled
omp config get lsp.enabled
omp grep 'Rust 2024' AGENTS.md --limit 3
rust-analyzer --version
```

Rust LSP için özel ayar gerekmedi. OMP'nin built-in rust-analyzer tanımı
`Cargo.toml` veya `rust-analyzer.toml` kök işaretini ve PATH'teki çalışan
`rust-analyzer` executable'ını arar. Otomatik kök kontrolü başlangıçta mevcut
çalışma dizinindedir. Artık kökte Cargo çalışma alanı vardır; ajanı bu kökten
başlatın. Gerekirse `lsp` aracının `reload`
eylemini kullanın. [Resmi LSP yapılandırması](https://github.com/can1357/oh-my-pi/blob/main/docs/lsp-config.md).

Geçici Cargo projesinde OMP'nin kendi config/client koduyla rust-analyzer
otomatik keşfi, sunucu başlangıcı, tanıma gitme ve anlamsal referans araması
gerçekten çalıştırıldı: `add` tanımı ve iki referans bulundu. İlk indeksleme
sırasında rust-analyzer geçici boş yanıt veya `content modified` verebilir;
workspace hazır olunca sorgu yinelenir. OMP'nin Rust-backed AST API'si de Rust
ifadesinde bir eşleşme buldu. Geçici dosyalar kaldırıldı. Ajan modelinin araç
çağırma davranışı sağlayıcı girişi olmadan test edilmedi.

Harici yapısal arama için `ast-grep run --lang rust --pattern '$A + $B' <dosya.rs>`
kullanılır. Doctor bu komutu geçici örnek üzerinde çalıştırır. Metinsel `rg`
sonuçlarını semantik referans saymayın; sembol sorularında LSP kullanın.

## Windows kabuğu ve Pi

Pi 1.2.0, resmi `@earendil-works/pi-coding-agent` paketinden
`npm install -g --ignore-scripts --no-fund --no-audit @earendil-works/pi-coding-agent@1.2.0`
ile kuruldu. Node 24.20.0, güncel minimum Node 22.19 gereksinimini karşılar.
Lifecycle script, harici Pi extension veya marketplace paketi çalıştırılmadı.
[Resmi kurulum](https://github.com/earendil-works/pi#readme).

OMP ve Pi'nin kendi shell resolver'ları `C:\Program Files\Git\bin\bash.exe`
yolunu seçti ve bu kabukta komut çalıştırıldı. PATH'teki
`C:\Windows\System32\bash.exe` WSL başlatıcısıdır; kullanıcı PATH'i değiştirilmedi.
Git Bash otomatik keşfi yeterli olduğu için `shellPath` yazılmadı.
[Pi Windows belgesi](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/windows.md).

OMP varsayılan kullanıcı dizini `~/.omp/agent`, Pi'ninki `~/.pi/agent`.
Birbirlerinin ayarları veya kimlik bilgileri değiştirilmedi. Pi'nin standart
çekirdeğine Rust LSP veya AST özelliği varmış gibi ayar eklenmedi; bu görevlerde
OMP'nin yerleşik LSP'sini veya rust-analyzer destekleyen editörü tercih edin.

## Sürüm ve güncelleme kaynakları

Bootstrap uyumlu mevcut araçları korur. Eksik OMP için resmi Bun paketi,
eksik Pi için resmi npm paketi kullanılır; sürümler betikte sabittir.
`https://omp.sh/install.ps1` ve `https://pi.dev/install.ps1` kaynakları
incelendi, çalıştırılmadı. OMP mevcut olduğundan yeniden kurmak gerekmedi.
İleride resmi binary yöntemini seçerseniz indirdiğiniz kurucuyu inceleyin ve
yayın checksum doğrulamasını koruyun.

- [OMP upstream ve kurulum seçenekleri](https://github.com/can1357/oh-my-pi#readme)
- [Pi upstream](https://github.com/earendil-works/pi)
- [Codex resmi CLI kurulumu](https://learn.chatgpt.com/docs/codex/cli)
- [cargo-binstall ve imza doğrulaması](https://github.com/cargo-bins/cargo-binstall)

İlk ortam hazırlığından sonra Rust çalışma alanı ve yerel uygulama eklendi.
Cargo kökünden başlatılan OMP artık rust-analyzer'ı otomatik keşfedebilir.
Güncel geliştirme durumu IMPLEMENTATION-STATUS.md içindedir. Ekran görüntüsü,
tarayıcı otomasyonu veya E2E iskeleti üretilmedi; sağlayıcıyla çalışacak alternatif
ajanlarda kullanıcı girişinin tamamlanması gerekir.
