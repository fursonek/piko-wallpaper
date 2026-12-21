//! The notification-area icon: the daemon's only UI.

use std::cell::Cell;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Something the user asked for through the tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenApp,
    TogglePause,
    NextWallpaper,
    Quit,
}

/// The menu's texts in one language.
struct Texts {
    open: &'static str,
    pause: &'static str,
    resume: &'static str,
    next: &'static str,
    quit: &'static str,
}

static ENGLISH: Texts = Texts {
    open: "Open Piko Wallpaper",
    pause: "Pause",
    resume: "Resume",
    next: "Next wallpaper",
    quit: "Quit",
};
static POLISH: Texts = Texts {
    open: "Otwórz Piko Wallpaper",
    pause: "Wstrzymaj",
    resume: "Wznów",
    next: "Następna tapeta",
    quit: "Zakończ",
};

/// The texts for the `language` setting: a BCP 47 tag, or `"system"`. The app has the same
/// languages and falls back to English too.
fn texts(language: &str) -> &'static Texts {
    let tag = match language {
        "" | "system" => piko_platform::ui_language(),
        tag => tag.to_owned(),
    };
    let base = tag.split('-').next().unwrap_or_default();
    if base.eq_ignore_ascii_case("pl") { &POLISH } else { &ENGLISH }
}

pub struct Tray {
    _icon: TrayIcon,
    texts: Cell<&'static Texts>,
    paused: Cell<bool>,
    open: MenuItem,
    pause: MenuItem,
    next: MenuItem,
    quit: MenuItem,
}

impl Tray {
    /// Must be created on the thread that pumps window messages.
    pub fn new(language: &str) -> anyhow::Result<Self> {
        let texts = texts(language);
        let open = MenuItem::new(texts.open, true, None);
        let pause = MenuItem::new(texts.pause, true, None);
        let next = MenuItem::new(texts.next, true, None);
        let quit = MenuItem::new(texts.quit, true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &pause, &next, &PredefinedMenuItem::separator(), &quit])?;

        let icon = TrayIconBuilder::new()
            .with_tooltip("Piko Wallpaper")
            .with_icon(make_icon()?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        let (texts, paused) = (Cell::new(texts), Cell::new(false));
        Ok(Self { _icon: icon, texts, paused, open, pause, next, quit })
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.set(paused);
        let texts = self.texts.get();
        self.pause.set_text(if paused { texts.resume } else { texts.pause });
    }

    /// Follows the `language` setting.
    pub fn set_language(&self, language: &str) {
        let texts = texts(language);
        if std::ptr::eq(texts, self.texts.replace(texts)) {
            return;
        }
        self.open.set_text(texts.open);
        self.next.set_text(texts.next);
        self.quit.set_text(texts.quit);
        self.set_paused(self.paused.get());
    }

    /// Drains pending tray events. Call after pumping window messages.
    pub fn poll(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.open.id() {
                actions.push(TrayAction::OpenApp);
            } else if event.id == self.pause.id() {
                actions.push(TrayAction::TogglePause);
            } else if event.id == self.next.id() {
                actions.push(TrayAction::NextWallpaper);
            } else if event.id == self.quit.id() {
                actions.push(TrayAction::Quit);
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } = event {
                actions.push(TrayAction::OpenApp);
            }
        }
        actions
    }
}

/// The app icon, shared with the desktop app (regenerate with `pnpm tauri icon` there).
fn make_icon() -> anyhow::Result<Icon> {
    let image = image::load_from_memory(include_bytes!("tray-icon.png"))?.into_rgba8();
    let (width, height) = image.dimensions();
    Ok(Icon::from_rgba(image.into_raw(), width, height)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_follows_the_language_setting() {
        assert_eq!(texts("pl").quit, POLISH.quit);
        assert_eq!(texts("PL-pl").quit, POLISH.quit);
        assert_eq!(texts("en").quit, ENGLISH.quit);
        assert_eq!(texts("de").quit, ENGLISH.quit);
    }
}
