# PikoWallpaper: plan projektu

Stan: 2026-12-02. Nazwa: Piko Wallpaper (binarki `piko-*`).

> **Postęp:** faza 0 i faza 1 (MVP na Windows) są zrealizowane jako wersja 0.1: silnik, CLI,
> aplikacja, instalator i 18 wbudowanych tapet. Aktualny stan i ograniczenia opisują
> `README.md` i `CHANGELOG.md`; ten dokument pozostaje planem dalszych faz. Odstępstwa od
> planu: pamięć silnika przy tapetach shaderowych to ok. 115–125 MB (cel 40 MB dotyczy stanu
> bez urządzenia GPU, gdzie wynosi ok. 15 MB), a porównawczy benchmark z innymi silnikami
> nie został jeszcze zrobiony.

Darmowy, otwarty silnik animowanych tapet. Cel: to, co robi Wallpaper Engine (WE), ale lżej, prościej, na więcej systemów i bez Steama.

---

## 1. Pozycjonowanie

### Czym wygrywamy

| Obszar | Wallpaper Engine | PikoWallpaper |
|---|---|---|
| Cena i dostęp | płatny, wymaga Steama | darmowy, open source, instalator + winget |
| Systemy | Windows (+ ograniczony Android) | Windows, potem Linux (Wayland/X11), potem macOS |
| Zużycie zasobów | UI i silnik w jednym, sporo w tle | mały demon w Ruście, UI istnieje tylko gdy jest otwarte |
| Prostota | dużo opcji, stary interfejs | przeciągnij plik MP4 i gotowe; opcje zaawansowane schowane |
| Format tapet | zamknięty (`.pkg`, własne shadery) | otwarta, wersjonowana specyfikacja + SDK |
| Bezpieczeństwo | tapety-aplikacje (`.exe`) | brak natywnego kodu, tapety web w piaskownicy z uprawnieniami |
| Automatyzacja | ograniczona | CLI i lokalne API od pierwszej wersji |

### Czym nie wygramy na starcie (i trzeba to powiedzieć wprost)

- **Biblioteka treści.** Siłą WE jest Steam Workshop z milionami tapet, a nie sam silnik. To największe ryzyko produktowe, patrz sekcja 8.
- **Edytor scen.** Edytor WE to lata pracy. U nas dopiero w fazie 4.
- **Zwykłe tapety wideo przestają być wyróżnikiem.** Microsoft testuje natywne tapety wideo w Windows 11 (ukryta funkcja w 24H2/25H2, doniesienia z września 2025). Nasza wartość musi leżeć wyżej: shadery, tapety web, reakcja na dźwięk, reguły, playlisty, galeria.

### Zasady projektu

1. Demon zawsze lekki: żadnej funkcji, która podnosi zużycie w spoczynku.
2. Tapeta niewidoczna = zero pracy GPU.
3. Każda obietnica wydajności ma publiczny, powtarzalny benchmark.
4. Domyślne ustawienia są dobre; pierwsze uruchomienie do działającej tapety w mniej niż minutę.

---

## 2. Stack: analiza i decyzje

### 2.1 Czy Rust? Tak, dla całego rdzenia

Demon tapet to dokładnie ten typ programu, w którym Rust się opłaca: działa cały czas, musi mieć mało pamięci, przewidywalne czasy klatek (brak GC), dużo FFI do API systemu i GPU. Ekosystem jest gotowy: `wgpu`, `windows-rs`, `wry`, `smithay-client-toolkit`.

Koszt: wolniejszy start niż w C#/Electron i mniejsza pula kontrybutorów do części natywnej. Dlatego UI robimy w technologii webowej (2.3).

### 2.2 Renderowanie: `wgpu`

| Opcja | Ocena |
|---|---|
| **wgpu** (DX12 / Vulkan / Metal) | **Wybór.** Jeden kod na trzy systemy, WGSL, `naga` tłumaczy GLSL (zgodność z Shadertoy) |
| Bevy | Za ciężki: ECS, własna pętla i okna, trudna kontrola nad oknem tapety i pacingiem klatek |
| Surowe D3D11/D3D12 | Najlepsza kontrola na Windows, ale zamyka drogę na Linux/macOS |
| OpenGL (glow/glutin) | Przestarzałe, brak na macOS w przyszłości |
| Skia / Vello | Dobre do 2D wektorowego, nie do shaderów i wideo; Vello ewentualnie później do warstw 2D |

Nie każda tapeta przechodzi przez wgpu. Każdy typ dostaje najtańszą możliwą ścieżkę:

| Typ tapety | Ścieżka | Faza |
|---|---|---|
| Obraz, pokaz slajdów z przejściami | wgpu, render tylko przy zmianie (0 FPS w spoczynku) | 1 |
| Wideo (MP4/WebM/MKV) | dekoder sprzętowy systemu, prezentacja bezpośrednio do swapchaina | 1 |
| Shader (WGSL/GLSL) | wgpu, uniformy: czas, mysz, rozdzielczość, widmo audio | 1 |
| Web (HTML/JS/WebGL) | systemowy webview przez `wry` | 2 |
| Scena (warstwy, cząsteczki, paralaksa, efekty) | wgpu, własny format | 3 |
| Aplikacja `.exe` (Unity/Godot) | **nie wspieramy** (bezpieczeństwo) | — |

### 2.3 Wideo

Abstrakcja `trait VideoBackend`, implementacja per system:

| System | Backend | Uwagi |
|---|---|---|
| Windows | **Media Foundation (`IMFMediaEngine`) na D3D11** | zero zależności, dekodowanie sprzętowe, najniższy pobór mocy |
| Linux | GStreamer lub FFmpeg + VAAPI | decyzja w fazie 3 |
| macOS | AVFoundation | faza 4 |
| Opcjonalnie wszędzie | libmpv (feature flag) | najszersze kodeki, ale +30–100 MB i licencja LGPL/GPL |

Czyste wideo nie przechodzi przez wgpu (mniej kopiowania, szansa na sprzętowe overlaye). Efekty nakładane na wideo wymagają współdzielenia tekstury D3D11→D3D12 z wgpu przez `wgpu-hal`; to jest `unsafe` i trafia do fazy 3.

### 2.4 Interfejs: Tauri 2 + Svelte 5 + TypeScript

| Opcja | Plusy | Minusy |
|---|---|---|
| **Tauri 2 + Svelte 5** | **Wybór.** UI to galeria mediów (siatki miniatur, podglądy wideo, wyszukiwarka), w czym web jest najlepszy; dojrzałe instalatory i updater; WebView2 jest już w Windows 11; ogromna pula kontrybutorów | nie „100% Rust"; ~100–200 MB RAM gdy okno otwarte |
| Slint | natywny, lekki | licencja GPL/royalty-free komplikuje sprawę, mniejszy ekosystem |
| iced | czysty Rust, permisywna licencja | wolniejsze tworzenie dopracowanego UI, mało gotowych komponentów |
| egui | najszybszy prototyp | wygląd narzędzia deweloperskiego, nie produktu konsumenckiego |
| GPUI | bardzo szybki | wczesny etap, trudny, słaby poza macOS/Linux |
| Dioxus | React-owe API | desktop też stoi na webview, mniej dojrzały niż Tauri |

Argument rozstrzygający: UI jest **osobnym procesem**, który żyje tylko wtedy, gdy użytkownik ma otwarte okno. Jego koszt pamięci nie obciąża pracy w tle, więc „ciężkość" webview nie psuje naszej przewagi wydajnościowej. Komunikat marketingowy: „silnik w 100% w Ruście".

Frontend: Svelte 5, TypeScript, Tailwind CSS 4, Vite, pnpm. (React to równorzędna alternatywa, jeśli wolisz; Svelte daje mniejszy bundle i mniej kodu.)

### 2.5 Integracja z pulpitem

| System | Technika | Biblioteki |
|---|---|---|
| Windows 10/11 | okno podpięte pod `Progman`/`WorkerW` (komunikat `0x052C`), za ikonami | `windows` (windows-rs), surowe HWND |
| Linux Wayland | `wlr-layer-shell`, warstwa background (Hyprland, Sway, KDE, niri; GNOME wymaga rozszerzenia) | `smithay-client-toolkit` |
| Linux X11 | okno `_NET_WM_WINDOW_TYPE_DESKTOP` | `x11rb` |
| macOS | `NSWindow` na poziomie `kCGDesktopWindowLevel` | `objc2` |

Uwaga dla Windows: technika jest nieudokumentowana. W Windows 11 24H2 Microsoft zmienił hierarchię okien pulpitu, co zepsuło wtedy istniejące aplikacje tapet. Potrzebna jest warstwa zgodności z wykrywaniem wariantu po buildzie systemu oraz obsługa restartu `explorer.exe` (`TaskbarCreated`). To pierwszy spike w fazie 0.

### 2.6 Pozostałe biblioteki

| Potrzeba | Crate |
|---|---|
| IPC demon ↔ UI/CLI (named pipe / unix socket) | `interprocess` + `serde_json` (JSON-RPC, wersjonowany protokół) |
| Async (tylko IPC i I/O, nie pętla renderu) | `tokio` |
| Ikona w zasobniku | `tray-icon`, `muda` |
| Audio loopback + FFT | `cpal` lub `wasapi`, `realfft` |
| Obrazy | `image`, później KTX2/BC7 dla dużych tekstur |
| Konfiguracja i manifesty | `serde`, `toml`, `schemars` (JSON Schema) |
| Hot reload dla twórców | `notify` |
| Paczki tapet | `zip`, `sha2` |
| Logi i błędy | `tracing`, `thiserror`, `anyhow` |
| CLI | `clap` |
| Ścieżki systemowe | `directories` |

---

## 3. Architektura

```
┌──────────────┐   JSON-RPC po named pipe / unix socket   ┌───────────────────────┐
│ piko-ui      │ ───────────────────────────────────────► │ piko-daemon           │
│ Tauri+Svelte │                                          │ (zawsze działa, tray) │
│ na żądanie   │ ◄─────────── zdarzenia / stan ────────── │                       │
└──────────────┘                                          │  reguły odtwarzania   │
┌──────────────┐                                          │  menedżer monitorów   │
│ piko-cli     │ ───────────────────────────────────────► │  biblioteka tapet     │
└──────────────┘                                          │  audio (FFT)          │
                                                          └──────────┬────────────┘
                                                                     │ jedno okno tapety na monitor
                          ┌──────────────┬──────────────┬────────────┴─┬──────────────┐
                          │ obraz/shader │ wideo        │ web          │ scena        │
                          │ wgpu         │ MF / AVF / … │ wry (proces  │ wgpu         │
                          │              │              │ webview)     │              │
                          └──────────────┴──────────────┴──────────────┴──────────────┘
```

Decyzje:

- **Demon bez UI** to jedyny proces działający stale. Cel: kilkanaście MB binarki, kilkadziesiąt MB RAM przy tapecie-obrazie.
- **UI i CLI to klienci** tego samego protokołu. Wszystko, co robi UI, da się zrobić z CLI.
- **Tapety web w osobnym procesie** (webview i tak go tworzy): awaria tapety nie zabija demona, a pamięć wraca po zmianie tapety.
- **Pętla renderu na własnym wątku**, sterowana zdarzeniami i vsync monitora, nie przez tokio.
- **Watchdog**: demon restartuje renderer po utracie urządzenia GPU, zmianie sterownika, restarcie Explorera, zmianie układu monitorów.

### Układ repozytorium (Cargo workspace + pnpm)

```
crates/
  piko-core/       typy, manifest, konfiguracja, biblioteka tapet
  piko-ipc/        protokół i klient
  piko-platform/   trait DesktopHost + windows/ wayland/ x11/ macos/
  piko-render/     wgpu: obrazy, przejścia, shadery, później sceny
  piko-video/      trait VideoBackend + backendy
  piko-web/        host webview, most JS, piaskownica
  piko-audio/      przechwytywanie i FFT
  piko-rules/      automat stanów pauzy/ograniczania (czysta logika, w pełni testowalna)
  piko-daemon/     bin
  piko-cli/        bin
apps/desktop/      Tauri 2 + Svelte 5
packages/sdk/      typy TS dla tapet web, create-piko-wallpaper
spec/              specyfikacja formatu + JSON Schema
examples/          przykładowe tapety każdego typu
docs/              strona dokumentacji, ADR-y
bench/             skrypty benchmarków
```

---

## 4. Wydajność: jak konkretnie wygrywamy

### Reguły odtwarzania (`piko-rules`)

Stany per monitor: `Running → Throttled → Paused → Unloaded`. Wyzwalacze:

- aplikacja pełnoekranowa lub zmaksymalizowane okno zasłaniające monitor (wykrywanie okluzji per monitor),
- praca na baterii, tryb oszczędzania energii,
- ekran zablokowany, wyłączony, sesja pulpitu zdalnego,
- reguły per aplikacja (lista gier i programów),
- przeciążenie GPU (adaptacyjne obniżenie FPS/rozdzielczości).

### Techniki

- Render na żądanie: statyczny obraz to 0 klatek na sekundę.
- Limity FPS per typ i per monitor, pacing zgodny z odświeżaniem monitora.
- Wybór GPU: na laptopach domyślnie zintegrowana karta (`PowerPreference::LowPower`).
- Budżet pamięci tekstur, mipmapy, kompresja BC7; wideo skalowane w dekoderze do rozdzielczości monitora.
- `Unloaded`: przy długiej pauzie zwalniamy zasoby GPU i proces webview.

### Cele (do zweryfikowania pomiarem w fazie 0, nie obietnice)

| Metryka | Cel |
|---|---|
| RAM demona, tapeta-obraz | < 40 MB |
| CPU w spoczynku | ~0% |
| GPU przy wideo 4K60 | porównywalne lub niższe niż WE i Lively |
| Praca GPU, gdy tapeta zasłonięta | 0 |
| Start demona do pierwszej klatki | < 300 ms |
| Rozmiar instalatora | < 25 MB |

Benchmarki (`bench/`): ten sam plik wideo i ten sam shader w PikoWallpaper, WE i Lively; pomiar CPU, GPU, RAM i mocy (Windows Performance Recorder / PresentMon). Wyniki i metodologia publiczne w README.

---

## 5. Funkcje

### Dla użytkownika

- Wiele monitorów: osobna tapeta na monitor, rozciągnięcie, duplikacja; różne DPI i odświeżanie; HDR w fazie 3.
- Import przez przeciągnięcie pliku lub folderu; automatyczna miniatura.
- Playlisty i harmonogramy: pora dnia, wschód/zachód słońca, losowo, co N minut.
- Właściwości tapety (kolor, prędkość, itd.) generowane automatycznie ze schematu w manifeście.
- Reakcja na dźwięk i mysz.
- Synchronizacja koloru akcentu Windows z dominującym kolorem tapety (wyróżnik, tani w implementacji).
- Autostart, tray, skróty klawiszowe, PL i EN od początku.
- Wbudowana galeria online (sekcja 8).

### Dla twórców

- Otwarty format `.piko` (sekcja 6), dokumentacja, szablony `pnpm create piko-wallpaper`.
- Hot reload: zapis pliku odświeża tapetę na pulpicie.
- Zgodność API z tapetami web WE (`wallpaperPropertyListener`, `wallpaperRegisterAudioListener`), żeby istniejące tapety web działały bez zmian.
- Zgodność z shaderami w stylu Shadertoy (`iTime`, `iResolution`, `iMouse`, `iChannel0` = audio).

### Zgodność z Wallpaper Engine

| Zakres | Trudność | Faza |
|---|---|---|
| Import tapet wideo i web z lokalnego folderu Workshop (`project.json`) | niska | 2 |
| Sceny WE (`.pkg`, własny format shaderów i efektów) | bardzo wysoka | 4, eksperymentalnie |

Zasady: tylko odczyt treści, które użytkownik już posiada; nie dystrybuujemy cudzych tapet ani assetów WE; implementacja clean-room. Istnieją otwarte projekty czytające ten format (linux-wallpaperengine, GPL-3.0, C++; wg wpisu na dev.to także Diorama w Ruście na wgpu, MIT/Apache — do sprawdzenia przed fazą 4, czy da się użyć jako biblioteki lub nawiązać współpracę). Przed publikacją tej funkcji warto skonsultować kwestie prawne (regulamin Steam Workshop, znak towarowy „Wallpaper Engine").

---

## 6. Format tapety `.piko`

Archiwum zip z manifestem `wallpaper.toml`:

```toml
spec = 1
id = "com.autor.neon-rain"
name = "Neon Rain"
version = "1.2.0"
author = "autor"
license = "CC-BY-4.0"
type = "shader"            # image | video | shader | web | scene
entry = "main.wgsl"
preview = "preview.webp"
tags = ["cyberpunk", "rain"]
permissions = ["audio"]    # audio | network | system-info

[properties.speed]
type = "slider"
label = "Prędkość"
min = 0.1
max = 3.0
default = 1.0
```

- Specyfikacja wersjonowana (`spec = N`), JSON Schema generowane z typów Rusta (`schemars`), zmiany przez proces RFC.
- Licencja treści obowiązkowa w manifeście (wymóg galerii).
- Uprawnienia jawne; tapeta web bez `network` nie ma dostępu do sieci.

---

## 7. Bezpieczeństwo

- Brak wykonywania natywnego kodu z paczek.
- Tapety web: własny protokół `piko://` zamiast `file://`, CSP, brak sieci bez uprawnienia, brak dostępu do plików poza paczką.
- Galeria: suma SHA-256 każdej paczki w indeksie, weryfikacja przy pobraniu.
- Aktualizacje podpisane (updater Tauri / podpis wydań).
- Podpisywanie kodu na Windows: bez niego SmartScreen ostrzega przy instalacji, a hook myszy może wywoływać fałszywe alarmy antywirusów. Opcje: program SignPath Foundation dla open source (bezpłatny, wymaga akceptacji) lub Azure Artifact Signing (płatny, dostępność dla osób prywatnych zależna od kraju — do sprawdzenia).
- `SECURITY.md`, `cargo-deny`, `cargo-audit` w CI, bez telemetrii (ewentualne raporty awarii tylko opt-in).

---

## 8. Galeria treści (największe ryzyko produktowe)

Etap A (faza 2), zero kosztów backendu:

- Repozytorium-indeks na GitHubie (model winget / Scoop / rozszerzeń Zed): zgłoszenie tapety to pull request z manifestem i adresem paczki.
- CI waliduje manifest, licencję, rozmiar, sumę kontrolną, generuje statyczny `index.json` serwowany z CDN (GitHub Pages / Cloudflare).
- Paczki hostowane na GitHub Releases lub Cloudflare R2.
- Na start 30–50 własnych, dopracowanych tapet na licencjach CC0/CC-BY (shadery, pętle wideo), żeby aplikacja nie była pusta po instalacji.

Etap B (po 1.0, jeśli projekt urośnie): konta, oceny, upload z aplikacji, własny backend.

Wymagane od początku: zasady treści (prawa autorskie, NSFW, procedura zgłoszeń/DMCA), bo moderacja będzie realnym obciążeniem.

---

## 9. Plan etapów

Szacunki czasu zakładają jedną osobę pracującą po godzinach; są orientacyjne.

### Faza 0: spike'i techniczne (1–2 tygodnie)

Cel: usunąć największe niewiadome przed pisaniem właściwego kodu.

1. Okno za ikonami na Windows 10 22H2 oraz Windows 11 23H2, 24H2, 25H2; wiele monitorów, mieszane DPI, restart Explorera.
2. wgpu rysujące w tym oknie, kontrola pacingu klatek.
3. Media Foundation: odtwarzanie 4K60 ze sprzętowym dekodowaniem w tym oknie.
4. WebView2 osadzony w oknie tapety.
5. Pomiar bazowy względem WE i Lively.

Kryterium wyjścia: wszystkie pięć działa w prototypie; cele z sekcji 4 potwierdzone lub skorygowane.

### Faza 1: MVP v0.1, Windows (6–10 tygodni)

- Workspace, CI, licencja, README, CONTRIBUTING.
- `piko-daemon`: tray, autostart, konfiguracja, IPC, obsługa monitorów.
- Typy: obraz/pokaz slajdów, wideo, shader.
- `piko-rules`: pauza przy pełnym ekranie, baterii, blokadzie.
- `piko-cli`: `set`, `list`, `pause`, `status`.
- `piko-ui`: biblioteka (siatka), import drag & drop, wybór monitora, ustawienia.
- Instalator NSIS/MSI, winget, podpisane wydania.

Kryterium wyjścia: tydzień codziennego używania bez awarii na 2–3 różnych maszynach; publiczny benchmark.

### Faza 2: v0.2–0.3, treść i twórcy (2–3 miesiące)

- Tapety web z piaskownicą i mostem JS; zgodność z API tapet web WE.
- Właściwości tapet, reakcja na dźwięk i mysz.
- Playlisty, harmonogramy, kolor akcentu.
- Specyfikacja `.piko` v1, SDK, szablony, hot reload.
- Galeria online (etap A) + pakiet startowy tapet.
- Import tapet wideo/web z folderu WE.
- Updater, tłumaczenia PL/EN, strona dokumentacji.

### Faza 3: v0.4–0.6, Linux i sceny (3–4 miesiące)

- Wayland (layer-shell) i X11; pakiety AUR, Flatpak.
- Silnik scen v1: warstwy, cząsteczki, paralaksa, efekty post-process.
- Efekty na wideo (współdzielenie tekstur), HDR.

### Faza 4: v1.0 (3–6 miesięcy)

- macOS.
- Wizualny edytor scen.
- Eksperymentalna zgodność ze scenami WE.
- Stabilizacja API i formatu, dostępność, audyt bezpieczeństwa.

---

## 10. Standard projektu open source

- **Licencja (rekomendacja):** GPL-3.0-or-later dla aplikacji (utrudnia zamknięte przepakowanie i sprzedaż w sklepach, zgodna z libmpv i kodem GPL innych projektów); MIT OR Apache-2.0 dla specyfikacji, SDK i przykładów, żeby twórcy tapet nie mieli ograniczeń. Alternatywa: całość MIT/Apache (łatwiejsza adopcja, zero ochrony przed zamkniętymi forkami).
- **Repo:** README z GIF-em demo, CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, szablony issue/PR, publiczna roadmapa, etykiety `good first issue`.
- **Jakość:** `rustfmt`, `clippy -D warnings`, `cargo-nextest`, testy jednostkowe `piko-rules` i parsera manifestu, testy obrazowe renderera (golden images na programowym GPU: WARP / lavapipe), `cargo-deny`.
- **CI/CD:** GitHub Actions (macierz Windows/Linux/macOS), conventional commits, changelog i wydania przez `release-plz` lub `cargo-dist`, nocne buildy.
- **Decyzje:** ADR-y w `docs/adr/`, RFC dla zmian formatu i protokołu IPC.
- **Społeczność:** GitHub Discussions, Discord, GitHub Sponsors / Open Collective.
- **Dystrybucja:** winget, Scoop, GitHub Releases; później Microsoft Store, AUR, Flatpak, Homebrew.

---

## 11. Ryzyka

| Ryzyko | Skutek | Ograniczenie |
|---|---|---|
| Nieudokumentowane API pulpitu Windows zmienia się z aktualizacją | tapeta przestaje działać | warstwa zgodności per build, testy na kanałach Insider, szybkie wydania poprawek |
| Pusta galeria na starcie | brak powodu, by zostać | pakiet startowy, import z WE, zgodność z Shadertoy i tapetami web |
| Natywne tapety wideo w Windows | wideo przestaje być argumentem | nacisk na shadery, web, reguły, playlisty, wieloplatformowość |
| Zgodność ze scenami WE pochłania czas | opóźnienie 1.0 | twardo w fazie 4, eksperymentalnie, rozważyć współpracę z istniejącym projektem |
| Fałszywe alarmy antywirusów, SmartScreen | nieufność użytkowników | podpisywanie kodu od v0.1, hook myszy tylko gdy tapeta go potrzebuje |
| Różnorodność sterowników GPU | awarie, artefakty | watchdog, fallback DX12→DX11/Vulkan, raporty awarii opt-in |
| Rozrost zakresu | brak wydania | kryteria wyjścia z faz, edytor dopiero po 1.0-beta |
| Moderacja i prawa autorskie w galerii | obciążenie, ryzyko prawne | zgłoszenia przez PR, wymagana licencja, jasna procedura usuwania |

---

## 12. Decyzje do podjęcia przez właściciela

1. **Licencja:** GPL-3.0 (rekomendacja) czy MIT/Apache-2.0.
2. **Frontend:** Svelte 5 (rekomendacja) czy React.
3. **Nazwa:** czy „PikoWallpaper" zostaje (sprawdzić domenę, GitHub, crates.io, znaki towarowe).
4. **Priorytet zgodności z WE:** import wideo/web w fazie 2 (rekomendacja) czy wcześniej.

## 13. Następny krok

Faza 0, spike nr 1: minimalny program w Ruście (`windows-rs` + `wgpu`), który rysuje animowany shader za ikonami pulpitu na tym komputerze (Windows 11, build 26200). To weryfikuje najbardziej ryzykowne założenie całego projektu.
