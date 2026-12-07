//! The notification-area icon: the daemon's only UI.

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

pub struct Tray {
    _icon: TrayIcon,
    open: MenuItem,
    pause: MenuItem,
    next: MenuItem,
    quit: MenuItem,
}

impl Tray {
    /// Must be created on the thread that pumps window messages.
    pub fn new() -> anyhow::Result<Self> {
        let open = MenuItem::new("Open Piko Wallpaper", true, None);
        let pause = MenuItem::new("Pause", true, None);
        let next = MenuItem::new("Next wallpaper", true, None);
        let quit = MenuItem::new("Quit", true, None);
        let menu = Menu::new();
        menu.append_items(&[&open, &pause, &next, &PredefinedMenuItem::separator(), &quit])?;

        let icon = TrayIconBuilder::new()
            .with_tooltip("Piko Wallpaper")
            .with_icon(make_icon()?)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;
        Ok(Self { _icon: icon, open, pause, next, quit })
    }

    pub fn set_paused(&self, paused: bool) {
        self.pause.set_text(if paused { "Resume" } else { "Pause" });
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
