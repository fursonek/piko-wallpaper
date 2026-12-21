// Hand-written mirror of the daemon's IPC protocol (crates/piko-ipc/src/protocol.rs) and the
// core types it carries (crates/piko-core/src/{manifest,library,config}.rs).
// Keep in sync with the serde attributes there: field names, enum casing, optional fields.

/** `piko_ipc::PROTOCOL_VERSION` this UI was written against. */
export const PROTOCOL_VERSION = 1;

// ---------------------------------------------------------------- manifest.rs

/** `WallpaperKind`, `rename_all = "lowercase"`. */
export type WallpaperKind = 'image' | 'video' | 'shader' | 'web' | 'scene';

export const WALLPAPER_KINDS: readonly WallpaperKind[] = ['image', 'video', 'shader', 'web', 'scene'];

/** `Permission`, `rename_all = "kebab-case"`. */
export type Permission = 'audio' | 'network' | 'system-info';

/** `Property`, internally tagged by `type`, `rename_all = "lowercase"`. */
export type Property =
  | { type: 'slider'; label: string; min: number; max: number; default: number; step?: number }
  | { type: 'color'; label: string; /** `#rrggbb` */ default: string }
  | { type: 'bool'; label: string; default: boolean }
  | { type: 'select'; label: string; options: string[]; default: string }
  | { type: 'text'; label: string; default: string };

/** `Manifest`. Optional fields and empty collections are omitted when serialized. */
export interface Manifest {
  spec: number;
  id: string;
  name: string;
  version: string;
  author?: string;
  license?: string;
  description?: string;
  /** `kind` on the Rust side, renamed to `type`. */
  type: WallpaperKind;
  /** Entry file, relative to the wallpaper directory. */
  entry: string;
  /** Preview file, relative to the wallpaper directory. */
  preview?: string;
  tags?: string[];
  permissions?: Permission[];
  properties?: Record<string, Property>;
}

// ---------------------------------------------------------------- library.rs

export interface WallpaperEntry {
  manifest: Manifest;
  /** Absolute path of the wallpaper directory. */
  dir: string;
}

// ---------------------------------------------------------------- config.rs

/** `RuleAction`, `rename_all = "lowercase"`. */
export type RuleAction = 'run' | 'throttle' | 'pause';

/** `FitMode`, `rename_all = "lowercase"`. */
export type FitMode = 'cover' | 'contain' | 'stretch' | 'center';

export interface General {
  /** BCP 47 tag or `"system"`. */
  language: string;
  autostart: boolean;
}

export interface Playback {
  /** `0` means the monitor refresh rate. */
  fps_limit: number;
  throttled_fps: number;
  /** `0.0..=1.0` */
  volume: number;
  on_fullscreen: RuleAction;
  on_maximized: RuleAction;
  on_battery: RuleAction;
  on_battery_saver: RuleAction;
  on_locked: RuleAction;
  on_remote_session: RuleAction;
  pause_for_apps: string[];
}

/** A `toml::Value` as JSON. */
export type TomlValue = string | number | boolean | TomlValue[] | { [key: string]: TomlValue };

export interface MonitorConfig {
  wallpaper: string | null;
  fit: FitMode;
}

/** `ClockPosition`, `rename_all = "kebab-case"`. */
export type ClockPosition =
  | 'top-left'
  | 'top'
  | 'top-right'
  | 'left'
  | 'center'
  | 'right'
  | 'bottom-left'
  | 'bottom'
  | 'bottom-right';

/** Row by row, as on a monitor. */
export const CLOCK_POSITIONS: readonly ClockPosition[] = [
  'top-left',
  'top',
  'top-right',
  'left',
  'center',
  'right',
  'bottom-left',
  'bottom',
  'bottom-right',
];

export type ClockStyle = 'modern' | 'thin' | 'serif' | 'mono';
export type ClockDate = 'long' | 'short' | 'numeric' | 'custom';
export type ClockHours = 'system' | '24' | '12';
export type ClockMonitors = 'all' | 'primary';

/** `Clock`: the clock drawn over the wallpaper. */
export interface Clock {
  enabled: boolean;
  position: ClockPosition;
  /** Percent of the monitor the clock is moved by, right and down; `-50..=50`. */
  offset_x: number;
  offset_y: number;
  /** Typeface while `font` is empty, and its weights while `weight` is `0`. */
  style: ClockStyle;
  /** Family name of an installed font, or empty. */
  font: string;
  /** `100..=900`, or `0` for the weight of `style`. */
  weight: number;
  italic: boolean;
  /** `1` is the regular size; `0.3..=3`. */
  size: number;
  /** Extra space between characters of the time, in ems. */
  spacing: number;
  /** `#rrggbb` */
  color: string;
  /** `0..=1` */
  shadow: number;
  /** Opacity of the dark panel behind the clock, `0..=0.9`. */
  backdrop: number;
  hours: ClockHours;
  seconds: boolean;
  date: boolean;
  date_format: ClockDate;
  /** Windows date picture (`dddd, d MMMM yyyy`), used by the `custom` format. */
  date_pattern: string;
  /** `0.5..=3` */
  date_size: number;
  /** `#rrggbb`, or empty for the colour of the time. */
  date_color: string;
  date_above: boolean;
  date_uppercase: boolean;
  /** `0.2..=1.0` */
  opacity: number;
  monitors: ClockMonitors;
}

/** `RotationMode`, `rename_all = "lowercase"`. */
export type RotationMode = 'off' | 'playlist' | 'schedule';

export interface ScheduleEntry {
  /** Local time, `HH:MM`. */
  at: string;
  wallpaper: string;
}

/** `Rotation`: changing the wallpaper on a timer or by time of day. */
export interface Rotation {
  mode: RotationMode;
  /** Ids in playlist order; empty means the whole library. */
  wallpapers: string[];
  /** `1..=1440`. */
  interval_minutes: number;
  shuffle: boolean;
  schedule: ScheduleEntry[];
}

export interface Config {
  general: General;
  playback: Playback;
  clock: Clock;
  rotation: Rotation;
  /** Keyed by stable monitor id; `"*"` ({@link ALL_MONITORS}) is the default entry. */
  monitors: Record<string, MonitorConfig>;
  /** What the user chose for wallpaper properties: wallpaper id, then property name. */
  properties: Record<string, Record<string, TomlValue>>;
}

export const ALL_MONITORS = '*';

// ---------------------------------------------------------------- protocol.rs

/** `PlaybackState`, `rename_all = "lowercase"`. */
export type PlaybackState = 'running' | 'throttled' | 'paused' | 'idle';

export interface MonitorStatus {
  id: string;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  refresh_hz: number;
  scale: number;
  primary: boolean;
  wallpaper: string | null;
  /** How wallpapers are fitted on this monitor. */
  fit: FitMode;
  state: PlaybackState;
  /** Why nothing is shown, when the wallpaper this monitor was given cannot be. */
  error?: string;
}

export interface Status {
  version: string;
  protocol: number;
  paused: boolean;
  monitors: MonitorStatus[];
}

/** `Request`: adjacently tagged `{ method, params }`, `rename_all = "snake_case"`. */
export type Request =
  | { method: 'status' }
  | { method: 'list_wallpapers' }
  | { method: 'set_wallpaper'; params: { wallpaper: string; monitor: string | null } }
  | { method: 'clear_wallpaper'; params: { monitor: string | null } }
  | { method: 'import'; params: { path: string } }
  | { method: 'remove'; params: { wallpaper: string } }
  | { method: 'pause' }
  | { method: 'resume' }
  | { method: 'get_config' }
  | { method: 'set_config'; params: { config: Config } }
  | { method: 'shutdown' };

/** `Response`: adjacently tagged `{ result, data }`, `rename_all = "snake_case"`. */
export type Response =
  | { result: 'ok' }
  | { result: 'status'; data: Status }
  | { result: 'wallpapers'; data: WallpaperEntry[] }
  | { result: 'wallpaper'; data: WallpaperEntry }
  | { result: 'config'; data: Config }
  | { result: 'error'; data: { message: string } };

// ---------------------------------------------------------------- desktop app (src-tauri)

/** Result of importing one path (`ImportOutcome` in src-tauri/src/lib.rs). */
export interface ImportOutcome {
  path: string;
  wallpaper: WallpaperEntry | null;
  error: string | null;
}

// ---------------------------------------------------------------- online sources (src-tauri/src/online)

/** `online::Source`, `rename_all = "kebab-case"`. */
export type OnlineSource = 'motionbgs' | 'lw4f' | 'desktophut' | 'wallhaven' | 'pexels' | 'pixabay' | 'coverr' | 'wallpaper-engine';

export interface OnlineVariant {
  label: string;
  url: string;
  width: number | null;
  height: number | null;
}

/** `online::Item`: one search result. */
export interface OnlineItem {
  source: OnlineSource;
  /** Id the wallpaper gets in the library. */
  wallpaper_id: string;
  title: string;
  author: string | null;
  kind: 'video' | 'image';
  /** A URL, or a file path when `thumb_is_file`. */
  thumb: string;
  thumb_is_file: boolean;
  preview_video: string | null;
  page: string | null;
  license: string | null;
  tags: string[];
  variants: OnlineVariant[];
  default_variant: number;
}

export interface OnlinePage {
  items: OnlineItem[];
  /** Cursor of the next page, `null` on the last one. */
  next: string | null;
  /** Items left out because their type cannot be played yet. */
  unsupported: number;
}

export interface OnlineQuery {
  source: OnlineSource;
  text: string;
  cursor: string | null;
  key: string | null;
}

/** Payload of the `online-progress` event. */
export interface DownloadProgress {
  id: string;
  received: number;
  total: number | null;
}
