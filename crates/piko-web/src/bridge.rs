//! The script that connects a web wallpaper to the engine.
//!
//! It runs before the page's own scripts and gives the page `window.piko`:
//!
//! ```js
//! piko.properties            // { speed: 1.5, tint: "#88aaff", ... }
//! piko.paused                // true while playback is paused
//! piko.onProperties(fn)      // called now and on every change, with the properties
//! piko.onPause(fn)           // called with true or false
//! piko.onAudio(fn)           // with the `audio` permission: fn({ level, bass, mid, treble, bands })
//! ```
//!
//! Pages written for Wallpaper Engine work too: `window.wallpaperPropertyListener` is called
//! with `applyUserProperties` and `setPaused`, and `window.wallpaperRegisterAudioListener`
//! receives the usual 128 values.
//!
//! While paused, `requestAnimationFrame` callbacks are held back, media elements are paused
//! and CSS animations stop, so the picture stays and the page does next to nothing.

const BRIDGE: &str = r#"(() => {
  if (window.piko) return;
  const state = { properties: __PROPERTIES__, paused: false };
  const listeners = { properties: [], pause: [], audio: [] };
  const each = (list, value) => { for (const fn of list) { try { fn(value); } catch (e) { console.error(e); } } };

  // Wallpaper Engine hands colours over as "r g b" with each part in 0..1.
  const legacyValue = (value) => {
    const hex = typeof value === 'string' && /^#[0-9a-f]{6}$/i.exec(value);
    if (!hex) return value;
    return [1, 3, 5].map((at) => parseInt(value.slice(at, at + 2), 16) / 255).join(' ');
  };
  const tellLegacy = () => {
    const listener = window.wallpaperPropertyListener;
    if (!listener) return;
    try {
      if (listener.applyUserProperties) {
        const out = {};
        for (const [name, value] of Object.entries(state.properties)) out[name] = { value: legacyValue(value) };
        listener.applyUserProperties(out);
      }
      if (listener.setPaused) listener.setPaused(state.paused);
    } catch (e) { console.error(e); }
  };

  // Frames get numbers of our own, so one that is held back can be cancelled too.
  const nativeFrame = window.requestAnimationFrame.bind(window);
  const nativeCancel = window.cancelAnimationFrame.bind(window);
  const frames = new Map();
  let lastFrame = 0;
  const request = (id, fn) => {
    const native = nativeFrame((time) => { frames.delete(id); fn(time); });
    frames.set(id, { fn, native });
  };
  window.requestAnimationFrame = (fn) => {
    const id = ++lastFrame;
    if (state.paused) frames.set(id, { fn, native: null });
    else request(id, fn);
    return id;
  };
  window.cancelAnimationFrame = (id) => {
    const frame = frames.get(id);
    if (!frame) return;
    if (frame.native !== null) nativeCancel(frame.native);
    frames.delete(id);
  };
  const releaseHeld = () => {
    for (const [id, frame] of [...frames]) if (frame.native === null) request(id, frame.fn);
  };
  let playing = [];
  const applyPause = () => {
    const root = document.documentElement;
    if (root) root.classList.toggle('piko-paused', state.paused);
    if (state.paused) {
      playing = [...document.querySelectorAll('video, audio')].filter((media) => !media.paused);
      for (const media of playing) media.pause();
    } else {
      for (const media of playing) media.play().catch(() => {});
      playing = [];
      releaseHeld();
    }
  };
  const style = document.createElement('style');
  style.textContent = 'html.piko-paused *, html.piko-paused *::before, html.piko-paused *::after { animation-play-state: paused !important; }';
  const ready = () => {
    (document.head || document.documentElement).appendChild(style);
    applyPause();
    tellLegacy();
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', ready);
  else ready();

  Object.defineProperty(window, 'piko', {
    value: Object.freeze({
      get properties() { return state.properties; },
      get paused() { return state.paused; },
      onProperties(fn) { listeners.properties.push(fn); fn(state.properties); },
      onPause(fn) { listeners.pause.push(fn); fn(state.paused); },
      onAudio(fn) { listeners.audio.push(fn); },
    }),
  });
  window.wallpaperRegisterAudioListener = (fn) => {
    listeners.audio.push((audio) => fn([...audio.bands, ...audio.bands]));
  };

  // Called by the engine.
  Object.defineProperty(window, '__pikoHost', {
    value: Object.freeze({
      properties(next) {
        state.properties = next;
        each(listeners.properties, next);
        tellLegacy();
        // Paused pages draw one more frame, so the change shows.
        releaseHeld();
      },
      paused(next) {
        if (state.paused === next) return;
        state.paused = next;
        applyPause();
        each(listeners.pause, next);
        tellLegacy();
      },
      audio(levels, bands) {
        if (state.paused || listeners.audio.length === 0) return;
        each(listeners.audio, { level: levels[0], bass: levels[1], mid: levels[2], treble: levels[3], bands });
      },
    }),
  });
})();"#;

/// The script injected into every page, with the wallpaper's properties filled in.
pub fn script(properties: &serde_json::Value) -> String {
    BRIDGE.replace("__PROPERTIES__", &embed(properties))
}

/// Script that hands new property values to the page.
pub fn set_properties(properties: &serde_json::Value) -> String {
    format!("window.__pikoHost && window.__pikoHost.properties({});", embed(properties))
}

/// Script that pauses or resumes the page.
pub fn set_paused(paused: bool) -> String {
    format!("window.__pikoHost && window.__pikoHost.paused({paused});")
}

/// Script that hands the page one moment of the sound output.
pub fn set_audio(levels: [f32; 4], bands: &[f32]) -> String {
    let list = |values: &[f32]| {
        let parts: Vec<String> =
            values.iter().map(|v| format!("{:.3}", v.clamp(0.0, 1.0))).collect();
        parts.join(",")
    };
    format!("window.__pikoHost && window.__pikoHost.audio([{}],[{}]);", list(&levels), list(bands))
}

/// JSON that is safe to place inside a script: only an object is accepted, and the
/// characters that could end a script block or a line are escaped.
fn embed(properties: &serde_json::Value) -> String {
    let object = if properties.is_object() { properties.to_string() } else { "{}".to_owned() };
    object.replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_are_embedded_safely() {
        let properties = serde_json::json!({ "title": "</script><script>alert(1)", "speed": 1.5 });
        let script = script(&properties);
        assert!(!script.contains("</script>"));
        assert!(script.contains(r#""speed":1.5"#));
        assert!(!script.contains("__PROPERTIES__"));
        // Anything that is not an object becomes an empty one.
        assert!(set_properties(&serde_json::json!("x); evil(")).ends_with("properties({});"));
    }

    #[test]
    fn audio_is_written_compactly_and_in_range() {
        let script = set_audio([0.5, 2.0, -1.0, f32::NAN.min(0.25)], &[0.1234567, 1.0]);
        assert_eq!(
            script,
            "window.__pikoHost && window.__pikoHost.audio([0.500,1.000,0.000,0.250],[0.123,1.000]);"
        );
        assert_eq!(set_paused(true), "window.__pikoHost && window.__pikoHost.paused(true);");
    }
}
