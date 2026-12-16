# Simple Search

Search for files and apps on Windows. Press **Ctrl+Alt+Space**, type a few letters,
press **Enter**.

- **Apps and files in one list.** Installed programs from the Start menu come first,
  then files and folders of your profile. Programs and files you open often rise to
  the top.
- **Filters** in the query line or with one click on the buttons under it.
- **Shell icons**, the same Explorer shows, including the icon of the program a file
  type opens with.
- **Access aware.** Results the current user may not list are hidden.
- A small glass overlay that closes when you click elsewhere, and a tray icon.

Built on the [simplesearcher](https://github.com/BadPrivacyclub/simple-search_engine)
engine. Windows 10 and 11, x64.

## Install

Download `SimpleSearch-<version>-windows-x64.zip` from
[Releases](https://github.com/BadPrivacyclub/Simple-Searcher/releases), unpack it
anywhere and run `SimpleSearch.exe`. It needs no installer and no runtime. The
SHA-256 checksum of every archive is published next to it.

On start the app indexes your profile folder, which takes one to two minutes. The
tray icon is there right away, and app search works before the index is ready.

## Keys

| Key | Action |
|---|---|
| Ctrl+Alt+Space | Show or hide the search |
| Up, Down | Move through the results |
| Enter | Open the result |
| Ctrl+Enter | Show a file in Explorer |
| Esc | Close |

## Filters

Filters go into the query line next to the words. Every key has a Russian alias.

| Filter | Example | Meaning |
|---|---|---|
| `ext:` `расш:` `*.` | `ext:txt,md`, `*.pdf` | Only these extensions |
| `type:` `тип:` | `type:folder`, `тип:прил` | Only files, folders or apps |
| `type:` groups | `type:docs`, `тип:картинки` | Documents, images, video, music, archives |
| `in:` `в:` | `in:downloads`, `in:"my files"` | The path contains this text |
| `size:` `размер:` | `size:>10mb`, `размер:<1мб` | Size limit, units b, kb, mb, gb |
| `date:` `дата:` | `date:week`, `дата:сегодня` | Changed today, this week, month or year |

The buttons under the query line add and remove the common filters. A query of
filters only, such as `type:docs` or `date:week`, lists the most recently changed
files first. A word with an unknown key, such as `c:\temp`, is searched as text.

## Build

```powershell
cargo build --release -p simple-search
```

The exe lands in `target\release\simple-search.exe`. The icon is drawn in
`crates/app/ui/icon.svg` and `icon-small.svg`; after changing them, run
`cargo run -p icon-gen` to regenerate `crates/app/res/app.ico`.

## License

MIT, see [LICENSE](LICENSE).

The user interface is made with [Slint](https://slint.dev), used under the
[Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
