//! Placeholder backend for platforms without a video backend yet (Linux: phase 3, macOS: phase 4).

use std::path::Path;

use piko_core::FitMode;

use crate::{VideoError, VideoOptions, VideoStats};

pub(crate) enum Player {}

impl Player {
    pub(crate) fn open(
        _hwnd: isize,
        _path: &Path,
        _options: VideoOptions,
    ) -> Result<Self, VideoError> {
        Err(VideoError::UnsupportedPlatform)
    }

    pub(crate) fn play(&self) -> Result<(), VideoError> {
        match *self {}
    }

    pub(crate) fn pause(&self) -> Result<(), VideoError> {
        match *self {}
    }

    pub(crate) fn set_volume(&self, _volume: f32) {
        match *self {}
    }

    pub(crate) fn set_fit(&self, _fit: FitMode) {
        match *self {}
    }

    pub(crate) fn set_fps_limit(&self, _fps: u32) {
        match *self {}
    }

    pub(crate) fn resize(&self, _width: u32, _height: u32) {
        match *self {}
    }

    pub(crate) fn video_size(&self) -> Option<(u32, u32)> {
        match *self {}
    }

    pub(crate) fn take_error(&self) -> Option<VideoError> {
        match *self {}
    }

    pub(crate) fn stats(&self) -> VideoStats {
        match *self {}
    }

    pub(crate) fn snapshot(&self) -> Result<Vec<u8>, VideoError> {
        match *self {}
    }
}
