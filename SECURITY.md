# Security policy

## Reporting a vulnerability

Please do **not** open a public issue for security problems.

Report them privately through GitHub's security advisories:
<https://github.com/fursonek/piko-wallpaper/security/advisories/new>
(repository "Security" tab, then "Report a vulnerability").

Include what is affected, how to reproduce it (a minimal wallpaper package is ideal), and the
impact you expect. We aim to acknowledge reports within a week. Once a fix is available we
publish an advisory and credit the reporter unless they prefer otherwise.

## Supported versions

Until 1.0, only the latest release (and the `main` branch) receives security fixes. The app
offers new releases by itself unless that is switched off in Settings.

## Threat model

Wallpapers are content made by third parties and shared online, so a wallpaper package is
treated as untrusted input. The goals are:

- **No native code from packages.** A wallpaper is data (images, video, shader source, HTML
  and JavaScript) interpreted by the engine. Executable wallpapers are not supported and will
  not be.
- **Packages stay inside their directory.** Manifest paths (`entry`, `preview`) must be
  relative paths that cannot escape the wallpaper directory (no `..`, no absolute paths, no
  drive letters); the engine rejects manifests that violate this.
- **Web wallpapers in a sandbox.** A web wallpaper runs in the system webview (WebView2), in
  its own processes and with its own browser profile. Its files are served through a custom
  `piko://` protocol instead of `file://`, so nothing outside the package can be read. A
  Content Security Policy keeps it off the network unless the manifest declares the
  `network` permission. It cannot navigate to another site, open windows, download files or
  be granted device permissions such as the camera, the microphone or the location.
- **Explicit permissions.** Capabilities such as audio data, network and system information are
  declared in the manifest and never granted implicitly.
- **Signed updates.** The app installs an update only when its signature matches the public
  key built into the app. The installer itself is not code-signed yet; every release comes with its
  SHA-256 checksum.
- **Integrity of downloads** (planned): every package in the online gallery index will carry a
  SHA-256 checksum that is verified on download.
- **Local control only.** The daemon is controlled through a local named pipe / Unix domain
  socket. It does not listen on the network.
- **No telemetry.** Crash reports, if added, will be strictly opt-in.
- **Supply chain.** Dependencies are checked with `cargo deny` (licences, advisories, sources).

Examples of issues we want to hear about: a manifest or package that escapes its directory,
runs code, or crashes the daemon; a web wallpaper that bypasses its permissions; another
local user or process controlling the daemon without authorisation; a tampered update being
accepted.

Out of scope: problems that require an attacker who already runs arbitrary code as your user,
and vulnerabilities in third-party software (GPU drivers, the OS webview) that we cannot fix,
although we still appreciate a heads-up so we can mitigate them.
