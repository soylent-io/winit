The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

The sections should follow the order `Added`, `Changed`, `Deprecated`,
`Removed`, and `Fixed`.

Platform specific changed should be added to the end of the section and grouped
by platform name. Common API additions should have `, implemented` at the end
for platforms where the API was initially implemented. See the following example
on how to add them:

```md
### Added

- Add `Window::turbo()`, implemented on X11, Wayland, and Web.
- On X11, add `Window::some_rare_api`.
- On X11, add `Window::even_more_rare_api`.
- On Wayland, add `Window::common_api`.
- On Windows, add `Window::some_rare_api`.
```

When the change requires non-trivial amount of work for users to comply
with it, the migration guide should be added below the entry, like:

```md
- Deprecate `Window` creation outside of `EventLoop::run`

  This was done to simply migration in the future. Consider the
  following code:

  // Code snippet.

  To migrate it we should do X, Y, and then Z, for example:

  // Code snippet.

```

The migration guide could reference other migration examples in the current
changelog entry.

## Unreleased

### Added

- On iOS, support UIKit's scene-based life cycle, which applications built with the iOS 27 SDK
  must adopt to launch. It's used when the application's `Info.plist` declares a
  `UIApplicationSceneManifest`, see the `platform::ios` documentation.
- Add `Touch::time`, the time the system sampled a touch, implemented on iOS and Android.
- On iOS and Android, report the touches that the system coalesced into a move.

### Fixed

- On Android, report the night mode as `Window::theme`, `ActiveEventLoop::system_theme` and `WindowEvent::ThemeChanged`.
- On Android, exit the event loop when the `Activity` is destroyed, and allow a new one once it has been dropped.
