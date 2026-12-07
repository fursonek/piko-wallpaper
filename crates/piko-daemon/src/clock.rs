//! The clock over the wallpaper: one small overlay window per monitor that shows it.

use std::time::{Duration, Instant};

use piko_clock::{Area, ClockFace, ClockText, Metrics, Renderer};
use piko_core::config::{Clock, ClockMonitors};
use piko_platform::{MonitorInfo, OverlayWindow};

struct Shown {
    monitor: MonitorInfo,
    area: Area,
    window: OverlayWindow,
}

/// Owns the overlay windows and redraws them when the time or the settings change.
#[derive(Default)]
pub struct ClockOverlay {
    renderer: Option<Renderer>,
    windows: Vec<Shown>,
    /// What is on screen; `None` forces a redraw.
    current: Option<(ClockText, Clock)>,
    /// Set after a failure so a broken setup is not retried every second.
    retry_after: Option<Instant>,
}

impl ClockOverlay {
    /// Forgets every window, e.g. after the display layout changed or Explorer restarted.
    pub fn reset(&mut self) {
        self.windows.clear();
        self.current = None;
    }

    /// Puts the clock back above wallpaper windows created since the last update.
    pub fn raise(&self) {
        for shown in &self.windows {
            shown.window.raise();
        }
    }

    /// Makes the screen match `config` and the current time. Returns how long until the
    /// clock needs another update, or `None` when it is switched off.
    pub fn update(&mut self, config: &Clock, monitors: &[MonitorInfo]) -> Option<Duration> {
        if !config.enabled {
            if !self.windows.is_empty() || self.renderer.is_some() {
                self.reset();
                self.renderer = None;
            }
            return None;
        }
        if self.retry_after.is_some_and(|at| Instant::now() < at) {
            return Some(Duration::from_secs(30));
        }
        match self.draw(config, monitors) {
            Ok(()) => self.retry_after = None,
            Err(err) => {
                tracing::warn!("cannot show the clock: {err:#}");
                self.reset();
                self.retry_after = Some(Instant::now() + Duration::from_secs(30));
                return Some(Duration::from_secs(30));
            }
        }
        let (second, millisecond) = piko_clock::second_and_millisecond();
        Some(piko_clock::until_next_change(config, second, millisecond))
    }

    fn draw(&mut self, config: &Clock, monitors: &[MonitorInfo]) -> anyhow::Result<()> {
        let wanted: Vec<(&MonitorInfo, Area)> = monitors
            .iter()
            .filter(|m| config.monitors == ClockMonitors::All || m.primary)
            .map(|monitor| {
                let (x, y, width, height) = piko_platform::work_area(monitor);
                (monitor, Area { x, y, width, height })
            })
            .collect();

        // The taskbar moving or auto-hiding changes the area the clock is placed in.
        let stale = self.windows.len() != wanted.len()
            || self.windows.iter().zip(&wanted).any(|(shown, (monitor, area))| {
                shown.monitor != **monitor || shown.area != *area || !shown.window.is_alive()
            });
        if stale {
            self.reset();
            for (monitor, area) in &wanted {
                self.windows.push(Shown {
                    monitor: (*monitor).clone(),
                    area: *area,
                    window: OverlayWindow::new()?,
                });
            }
        }

        let text = ClockText::now(config);
        if self.current.as_ref().is_some_and(|(shown, with)| *shown == text && with == config) {
            return Ok(());
        }
        let renderer = match &self.renderer {
            Some(renderer) => renderer,
            None => self.renderer.insert(Renderer::new()?),
        };
        // Monitors of the same size share one rendering.
        let mut faces: Vec<(Metrics, ClockFace)> = Vec::new();
        for shown in &mut self.windows {
            let metrics = Metrics::new(config, shown.area);
            let index = match faces.iter().position(|(m, _)| *m == metrics) {
                Some(index) => index,
                None => {
                    faces.push((metrics, renderer.render(&text, config, &metrics)?));
                    faces.len() - 1
                }
            };
            let face = &faces[index].1;
            let position = piko_clock::place(
                config.position,
                shown.area,
                (face.width, face.height),
                metrics.margin,
                Renderer::inset(&metrics),
                (config.offset_x, config.offset_y),
            );
            let opacity = (config.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
            shown.window.present(position, (face.width, face.height), &face.pixels, opacity)?;
        }
        self.current = Some((text, config.clone()));
        Ok(())
    }
}
