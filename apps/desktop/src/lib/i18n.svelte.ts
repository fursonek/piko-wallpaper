// Tiny typed i18n: one dictionary per language, `pl` must have exactly the keys of `en`.
// Strings may contain `{name}` placeholders. Plural forms use `Intl.PluralRules` categories.

type Plural = { one: string; few?: string; many?: string; other: string };

const en = {
  'app.name': 'Piko Wallpaper',
  'nav.library': 'Library',
  'nav.settings': 'Settings',

  'engine.connected': 'Engine running',
  'engine.connecting': 'Connecting…',
  'engine.starting': 'Starting engine…',
  'engine.disconnected': 'Engine stopped',
  'engine.start': 'Start engine',
  'engine.notRunningTitle': 'The engine is not running',
  'engine.notRunningBody': 'Piko Wallpaper runs a small background engine that draws your wallpapers. Start it to manage your library.',
  'engine.started': 'Engine started',
  'engine.startFailed': 'Could not start the engine',
  'engine.protocolMismatch': 'This app expects engine protocol {expected}, but the engine speaks {found}. Some features may not work.',

  'playback.pause': 'Pause',
  'playback.resume': 'Resume',
  'playback.pauseAll': 'Pause all wallpapers',
  'playback.resumeAll': 'Resume all wallpapers',
  'playback.paused': 'Wallpapers paused',
  'playback.resumed': 'Wallpapers resumed',

  'state.running': 'Running',
  'state.throttled': 'Throttled',
  'state.paused': 'Paused',
  'state.idle': 'No wallpaper',

  'monitors.title': 'Displays',
  'monitors.all': 'All displays',
  'monitors.primary': 'Primary',
  'monitors.clear': 'Clear',
  'monitors.clearAll': 'Clear all displays',
  'monitors.clearOne': 'Clear {name}',
  'monitors.cleared': 'Wallpaper removed from {target}',
  'monitors.none': 'No displays reported by the engine.',
  'monitors.select': 'Target {name}',
  'monitors.empty': 'Empty',

  'kind.all': 'All',
  'kind.image': 'Image',
  'kind.video': 'Video',
  'kind.shader': 'Shader',
  'kind.web': 'Web',
  'kind.scene': 'Scene',

  'library.search': 'Search wallpapers',
  'library.filter': 'Filter by type',
  'library.add': 'Add wallpaper',
  'library.addFiles': 'Add files…',
  'library.addFolder': 'Add a wallpaper folder…',
  'library.moreAdd': 'More ways to add',
  'library.count': { one: '{n} wallpaper', few: '{n} wallpapers', many: '{n} wallpapers', other: '{n} wallpapers' } as Plural,
  'library.emptyTitle': 'Your library is empty',
  'library.emptyBody': 'Drop an image, a video or a shader anywhere in this window, or pick files from your computer.',
  'library.emptyFormats': 'PNG, JPG, WebP, GIF · MP4, WebM, MKV · WGSL, GLSL · HTML · wallpaper folders',
  'library.noResults': 'No wallpapers match “{query}”',
  'library.noResultsKind': 'No wallpapers of this type yet',
  'library.clearFilters': 'Clear filters',
  'library.onDisplay': 'On display',
  'library.dialogAll': 'Supported wallpapers',
  'library.dialogImages': 'Images',
  'library.dialogVideos': 'Videos',
  'library.dialogShaders': 'Shaders',
  'library.dialogWeb': 'Web pages',

  'drop.title': 'Drop to add to your library',
  'drop.body': 'Images, videos, shaders, HTML files and wallpaper folders',

  'import.progress': { one: 'Importing {n} item…', few: 'Importing {n} items…', many: 'Importing {n} items…', other: 'Importing {n} items…' } as Plural,
  'import.done': { one: 'Added {n} wallpaper', few: 'Added {n} wallpapers', many: 'Added {n} wallpapers', other: 'Added {n} wallpapers' } as Plural,
  'import.failed': 'Could not import {name}: {error}',

  'details.close': 'Close details',
  'details.author': 'Author',
  'details.license': 'License',
  'details.type': 'Type',
  'details.version': 'Version',
  'details.tags': 'Tags',
  'details.permissions': 'Permissions',
  'details.unknown': 'Unknown',
  'details.noDescription': 'No description.',
  'details.setOn': 'Show on',
  'details.set': 'Set wallpaper',
  'details.setDone': '{name} is now on {target}',
  'details.active': 'Active on {target}',
  'details.remove': 'Remove from library',
  'details.removeConfirm': 'Click again to remove',
  'details.removed': '{name} removed',
  'details.folder': 'Folder',

  'permission.audio': 'Audio',
  'permission.network': 'Network',
  'permission.system-info': 'System info',

  'settings.title': 'Settings',
  'settings.saving': 'Saving…',
  'settings.saved': 'All changes saved',
  'settings.saveFailed': 'Could not save settings: {error}',
  'settings.loadFailed': 'Settings are unavailable while the engine is stopped.',
  'settings.general': 'General',
  'settings.language': 'Language',
  'settings.languageSystem': 'System default',
  'settings.theme': 'Appearance',
  'settings.themeHint': 'Stored on this computer only.',
  'settings.themeSystem': 'System',
  'settings.themeDark': 'Dark',
  'settings.themeLight': 'Light',
  'settings.backdrop': 'Window backdrop',
  'settings.backdropHint': 'The material Windows draws behind the window.',
  'settings.backdropAcrylic': 'Acrylic',
  'settings.backdropMica': 'Mica',
  'settings.backdropSolid': 'Solid',
  'settings.autostart': 'Start with Windows',
  'settings.autostartHint': 'Launch the engine when you sign in, so your wallpaper is always there.',
  'settings.performance': 'Performance',
  'settings.fpsLimit': 'Frame rate limit',
  'settings.fpsLimitHint': 'Upper bound for animated wallpapers.',
  'settings.fpsDisplay': 'Match display',
  'settings.fpsValue': '{n} FPS',
  'settings.throttledFps': 'Reduced frame rate',
  'settings.throttledFpsHint': 'Used when a rule below is set to Throttle.',
  'settings.volume': 'Video volume',
  'settings.volumeHint': 'Sound of video wallpapers. Muted by default.',
  'settings.rules': 'Automatic pausing',
  'settings.rulesHint': 'What wallpapers do when you are busy. Pausing saves the most power.',
  'settings.onFullscreen': 'A fullscreen app or game is open',
  'settings.onMaximized': 'A maximized window covers the display',
  'settings.onBattery': 'Running on battery',
  'settings.onBatterySaver': 'Battery saver is on',
  'settings.onRemoteSession': 'Remote desktop session',
  'settings.ruleRun': 'Run',
  'settings.ruleThrottle': 'Throttle',
  'settings.rulePause': 'Pause',
  'settings.apps': 'Pause while these apps run',
  'settings.appsHint': 'Executable names, for example game.exe. Case does not matter.',
  'settings.appsPlaceholder': 'game.exe',
  'settings.appsAdd': 'Add',
  'settings.appsRemove': 'Remove {name}',
  'settings.appsEmpty': 'No apps yet.',
  'settings.about': 'About',
  'settings.engineVersion': 'Engine {version}, protocol {protocol}',
  'settings.license': 'Free and open source under GPL-3.0-or-later.',

  'toast.dismiss': 'Dismiss',
  'monitors.hint': 'Drag a wallpaper onto a display, or double-click one to show it everywhere.',
  'fit.label': 'Scaling',
  'fit.cover': 'Fill',
  'fit.contain': 'Fit',
  'fit.stretch': 'Stretch',
  'fit.center': 'Center',
  'window.minimize': 'Minimize',
  'window.maximize': 'Maximize',
  'window.close': 'Close',
} as const;

export type Key = keyof typeof en;
type Dict = { [K in Key]: (typeof en)[K] extends Plural ? Plural : string };

const pl: Dict = {
  'app.name': 'Piko Wallpaper',
  'nav.library': 'Biblioteka',
  'nav.settings': 'Ustawienia',

  'engine.connected': 'Silnik działa',
  'engine.connecting': 'Łączenie…',
  'engine.starting': 'Uruchamianie silnika…',
  'engine.disconnected': 'Silnik zatrzymany',
  'engine.start': 'Uruchom silnik',
  'engine.notRunningTitle': 'Silnik nie działa',
  'engine.notRunningBody': 'Piko Wallpaper używa małego silnika w tle, który rysuje tapety. Uruchom go, aby zarządzać biblioteką.',
  'engine.started': 'Silnik uruchomiony',
  'engine.startFailed': 'Nie udało się uruchomić silnika',
  'engine.protocolMismatch': 'Aplikacja oczekuje protokołu silnika {expected}, a silnik używa {found}. Część funkcji może nie działać.',

  'playback.pause': 'Wstrzymaj',
  'playback.resume': 'Wznów',
  'playback.pauseAll': 'Wstrzymaj wszystkie tapety',
  'playback.resumeAll': 'Wznów wszystkie tapety',
  'playback.paused': 'Tapety wstrzymane',
  'playback.resumed': 'Tapety wznowione',

  'state.running': 'Działa',
  'state.throttled': 'Ograniczona',
  'state.paused': 'Wstrzymana',
  'state.idle': 'Brak tapety',

  'monitors.title': 'Ekrany',
  'monitors.all': 'Wszystkie ekrany',
  'monitors.primary': 'Główny',
  'monitors.clear': 'Wyczyść',
  'monitors.clearAll': 'Wyczyść wszystkie ekrany',
  'monitors.clearOne': 'Wyczyść {name}',
  'monitors.cleared': 'Usunięto tapetę: {target}',
  'monitors.none': 'Silnik nie zgłosił żadnych ekranów.',
  'monitors.select': 'Wybierz {name}',
  'monitors.empty': 'Pusty',

  'kind.all': 'Wszystkie',
  'kind.image': 'Obraz',
  'kind.video': 'Wideo',
  'kind.shader': 'Shader',
  'kind.web': 'Web',
  'kind.scene': 'Scena',

  'library.search': 'Szukaj tapet',
  'library.filter': 'Filtruj według typu',
  'library.add': 'Dodaj tapetę',
  'library.addFiles': 'Dodaj pliki…',
  'library.addFolder': 'Dodaj folder tapety…',
  'library.moreAdd': 'Więcej sposobów dodawania',
  'library.count': { one: '{n} tapeta', few: '{n} tapety', many: '{n} tapet', other: '{n} tapety' },
  'library.emptyTitle': 'Biblioteka jest pusta',
  'library.emptyBody': 'Upuść obraz, wideo lub shader w dowolnym miejscu okna albo wybierz pliki z komputera.',
  'library.emptyFormats': 'PNG, JPG, WebP, GIF · MP4, WebM, MKV · WGSL, GLSL · HTML · foldery tapet',
  'library.noResults': 'Brak tapet pasujących do „{query}”',
  'library.noResultsKind': 'Nie masz jeszcze tapet tego typu',
  'library.clearFilters': 'Wyczyść filtry',
  'library.onDisplay': 'Na ekranie',
  'library.dialogAll': 'Obsługiwane tapety',
  'library.dialogImages': 'Obrazy',
  'library.dialogVideos': 'Wideo',
  'library.dialogShaders': 'Shadery',
  'library.dialogWeb': 'Strony web',

  'drop.title': 'Upuść, aby dodać do biblioteki',
  'drop.body': 'Obrazy, wideo, shadery, pliki HTML i foldery tapet',

  'import.progress': { one: 'Importowanie {n} elementu…', few: 'Importowanie {n} elementów…', many: 'Importowanie {n} elementów…', other: 'Importowanie {n} elementu…' },
  'import.done': { one: 'Dodano {n} tapetę', few: 'Dodano {n} tapety', many: 'Dodano {n} tapet', other: 'Dodano {n} tapety' },
  'import.failed': 'Nie udało się zaimportować {name}: {error}',

  'details.close': 'Zamknij szczegóły',
  'details.author': 'Autor',
  'details.license': 'Licencja',
  'details.type': 'Typ',
  'details.version': 'Wersja',
  'details.tags': 'Tagi',
  'details.permissions': 'Uprawnienia',
  'details.unknown': 'Nieznany',
  'details.noDescription': 'Brak opisu.',
  'details.setOn': 'Pokaż na',
  'details.set': 'Ustaw tapetę',
  'details.setDone': 'Ustawiono {name} ({target})',
  'details.active': 'Aktywna: {target}',
  'details.remove': 'Usuń z biblioteki',
  'details.removeConfirm': 'Kliknij ponownie, aby usunąć',
  'details.removed': 'Usunięto {name}',
  'details.folder': 'Folder',

  'permission.audio': 'Dźwięk',
  'permission.network': 'Sieć',
  'permission.system-info': 'Informacje o systemie',

  'settings.title': 'Ustawienia',
  'settings.saving': 'Zapisywanie…',
  'settings.saved': 'Wszystkie zmiany zapisane',
  'settings.saveFailed': 'Nie udało się zapisać ustawień: {error}',
  'settings.loadFailed': 'Ustawienia są niedostępne, gdy silnik jest zatrzymany.',
  'settings.general': 'Ogólne',
  'settings.language': 'Język',
  'settings.languageSystem': 'Domyślny systemu',
  'settings.theme': 'Wygląd',
  'settings.themeHint': 'Zapisywany tylko na tym komputerze.',
  'settings.themeSystem': 'Systemowy',
  'settings.themeDark': 'Ciemny',
  'settings.themeLight': 'Jasny',
  'settings.backdrop': 'Tło okna',
  'settings.backdropHint': 'Materiał, który Windows rysuje za oknem.',
  'settings.backdropAcrylic': 'Akryl',
  'settings.backdropMica': 'Mica',
  'settings.backdropSolid': 'Jednolite',
  'settings.autostart': 'Uruchamiaj z systemem Windows',
  'settings.autostartHint': 'Silnik startuje po zalogowaniu, więc tapeta jest zawsze na miejscu.',
  'settings.performance': 'Wydajność',
  'settings.fpsLimit': 'Limit klatek na sekundę',
  'settings.fpsLimitHint': 'Górna granica dla animowanych tapet.',
  'settings.fpsDisplay': 'Jak ekran',
  'settings.fpsValue': '{n} FPS',
  'settings.throttledFps': 'Ograniczona liczba klatek',
  'settings.throttledFpsHint': 'Używana, gdy reguła poniżej ma wartość Ogranicz.',
  'settings.volume': 'Głośność wideo',
  'settings.volumeHint': 'Dźwięk tapet wideo. Domyślnie wyciszony.',
  'settings.rules': 'Automatyczne wstrzymywanie',
  'settings.rulesHint': 'Co robią tapety, gdy jesteś zajęty. Wstrzymanie oszczędza najwięcej energii.',
  'settings.onFullscreen': 'Otwarta aplikacja lub gra pełnoekranowa',
  'settings.onMaximized': 'Zmaksymalizowane okno zasłania ekran',
  'settings.onBattery': 'Praca na baterii',
  'settings.onBatterySaver': 'Włączone oszczędzanie baterii',
  'settings.onRemoteSession': 'Sesja pulpitu zdalnego',
  'settings.ruleRun': 'Działaj',
  'settings.ruleThrottle': 'Ogranicz',
  'settings.rulePause': 'Wstrzymaj',
  'settings.apps': 'Wstrzymuj, gdy działają te aplikacje',
  'settings.appsHint': 'Nazwy plików wykonywalnych, na przykład gra.exe. Wielkość liter nie ma znaczenia.',
  'settings.appsPlaceholder': 'gra.exe',
  'settings.appsAdd': 'Dodaj',
  'settings.appsRemove': 'Usuń {name}',
  'settings.appsEmpty': 'Brak aplikacji.',
  'settings.about': 'O programie',
  'settings.engineVersion': 'Silnik {version}, protokół {protocol}',
  'settings.license': 'Darmowy i otwarty, na licencji GPL-3.0-or-later.',

  'toast.dismiss': 'Zamknij',
  'monitors.hint': 'Przeciągnij tapetę na ekran albo kliknij ją dwukrotnie, żeby pokazać ją wszędzie.',
  'fit.label': 'Dopasowanie',
  'fit.cover': 'Wypełnij',
  'fit.contain': 'Dopasuj',
  'fit.stretch': 'Rozciągnij',
  'fit.center': 'Wyśrodkuj',
  'window.minimize': 'Minimalizuj',
  'window.maximize': 'Maksymalizuj',
  'window.close': 'Zamknij',
};

export const LANGUAGES = { en: 'English', pl: 'Polski' } as const;
export type Language = keyof typeof LANGUAGES;
const dictionaries: Record<Language, Dict> = { en: en as Dict, pl };

/** Resolves a config value (`"system"` or a BCP 47 tag) to a supported language. */
export function resolveLanguage(setting: string | undefined): Language {
  const tags =
    !setting || setting === 'system' ? [...navigator.languages, navigator.language] : [setting];
  for (const tag of tags) {
    const base = tag?.toLowerCase().split('-')[0];
    if (base && base in dictionaries) return base as Language;
  }
  return 'en';
}

export const i18n = $state({ lang: resolveLanguage('system') as Language });

$effect.root(() => {
  $effect(() => {
    document.documentElement.lang = i18n.lang;
  });
});

function format(text: string, params?: Record<string, string | number>): string {
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

type StringKey = { [K in Key]: (typeof en)[K] extends Plural ? never : K }[Key];
type PluralKey = Exclude<Key, StringKey>;

/** Translates a key. Reactive: re-runs when the language changes. */
export function t(key: StringKey, params?: Record<string, string | number>): string {
  return format(dictionaries[i18n.lang][key] as string, params);
}

/** Translates a plural key for count `n` (available as `{n}`). */
export function tn(key: PluralKey, n: number, params?: Record<string, string | number>): string {
  const forms = dictionaries[i18n.lang][key] as Plural;
  const category = new Intl.PluralRules(i18n.lang).select(n) as keyof Plural;
  return format(forms[category] ?? forms.other, { n, ...params });
}
