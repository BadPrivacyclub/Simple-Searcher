# Changelog

## [1.1.0] - 2026-12-16

- Installer in Russian and English. It installs for the current user without
  administrator rights or for all users, adds a Start menu shortcut, and offers to
  start Simple Search at sign-in (checked by default) and a desktop shortcut. An
  upgrade stops the running copy first. The uninstaller removes the app, its
  autostart entry and its search history.
- No console window: the app runs as a background program with the tray icon.
- A second start opens the search of the running copy instead of starting another.
- When another program owns Ctrl+Alt+Space, a message says so and points to the
  tray icon.

## [1.0.0] - 2026-12-16

First release.

- Search overlay on Ctrl+Alt+Space with a glass backdrop. It takes keyboard focus
  from any window and closes when another window becomes active.
- Installed apps and the files of the user profile in one list. The open history
  lifts programs and files that are opened often.
- Filters in the query line: extension, type and type groups (documents, images,
  video, music, archives), path, size and date, each with a Russian alias.
- Filter buttons under the query line. Filters without words list the most
  recently changed files first.
- Results the current user may not list are hidden.
- Shell icons for apps, files and folders.
- Tray icon with the menu to open the search and to quit.
- A self-contained exe with the app icon and version info.
