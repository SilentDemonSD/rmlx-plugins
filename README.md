<div align="center">

<img src="assets/rmlx-plugins.png" alt="RMLX Plugins: Commands. Links. Uploads.">

### The official plugins for RMLX

[![Status](https://img.shields.io/badge/Status-Coming_Soon-F4511E?style=for-the-badge&labelColor=140A06)](#status) [![Rust](https://img.shields.io/badge/Built_with-Rust-F4511E?style=for-the-badge&logo=rust&logoColor=white&labelColor=140A06)](https://www.rust-lang.org) [![WebAssembly](https://img.shields.io/badge/Runs_on-WebAssembly-F4511E?style=for-the-badge&logo=webassembly&logoColor=white&labelColor=140A06)](https://webassembly.org) [![License](https://img.shields.io/badge/License-AGPL--3.0-F4511E?style=for-the-badge&labelColor=140A06)](LICENSE) [![Telegram](https://img.shields.io/badge/Telegram-Community-F4511E?style=for-the-badge&logo=telegram&logoColor=white&labelColor=140A06)](https://t.me/WZML_X)

</div>

[RMLX](https://github.com/SilentDemonSD/RMLX) is a Telegram bot that mirrors and leeches files, the next step for [WZML-X](https://github.com/SilentDemonSD/WZML-X). These plugins add commands, link support and upload hosts to it.

Each plugin runs in a sandbox. It can reach only what its `plugin.toml` lists and the bot's owner approved. It never sees the bot token, the database or other plugins.

## Plugins

**Access** is what the plugin asks you to approve. `net:` is a website it may contact, and `net:*` is any public website. `fs:task` is the task's own files, and `fs:plugin-data` is the plugin's own folder.

### Commands

| Plugin | What it does | What it needs | Access |
|:--|:--|:--|:--|
| [`anilist`](plugins/anilist) | `/anime`, `/character` and `/manga` search AniList. `/animehelp` explains them | Nothing | `net:graphql.anilist.co`<br>`net:img.anili.st` |
| [`imdb`](plugins/imdb) | `/imdb` finds a title by name or IMDb ID and posts a card you can restyle | Nothing | `net:api.graphql.imdb.com` |
| [`mediainfo`](plugins/mediainfo) | `/mediainfo` puts a file's media details on a Telegraph page, from a replied file or a direct link. It reads only the start of a link or a large file | Nothing | `net:*` |
| [`mydramalist`](plugins/mydramalist) | `/mdl` searches MyDramaList and posts a card, through the Kuryana API | The Kuryana API, run by others. It was down in December 2026, so the plugin can't answer until it is back | `net:kuryana.vercel.app` |
| [`nzb_search`](plugins/nzb_search) | `/nzbsearch` searches Usenet indexers and lists the results on a Telegraph page | Your own NZBHydra at a public address: `hydra_url` and `hydra_api_key` | `net:*` |
| [`speedtest`](plugins/speedtest) | `/speedtest` measures the server's speed with speedtest.net | Nothing | `net:*` |

### Links

| Plugin | What it does | What it needs | Access |
|:--|:--|:--|:--|
| [`alldebrid`](plugins/alldebrid) | With `-ad`, downloads a link, magnet or `.torrent` file through AllDebrid | `api_key` | `net:api.alldebrid.com` |
| [`debrid_link`](plugins/debrid_link) | Downloads links from the hosts Debrid-Link supports through your account | `api_key` | `net:debrid-link.com` |
| [`direct_links`](plugins/direct_links) | Turns pages on MediaFire, Gofile, 1fichier, TeraBox and many other hosts into direct downloads. Folders on Google Drive Index sites at `workers.dev` too | Nothing for most hosts. See [below](#direct_links) | The hosts in its [`plugin.toml`](plugins/direct_links/plugin.toml)<br>`fs:plugin-data` |
| [`real_debrid`](plugins/real_debrid) | Downloads links from the hosts Real-Debrid supports through your account. With `-rd`, cached torrents too | `api_key` | `net:api.real-debrid.com` |
| [`shortener_bypass`](plugins/shortener_bypass) | Opens `ouo.io` and `ouo.press` short links | Not in the marketplace: both sites currently block it | `net:ouo.io`<br>`net:*.ouo.io` |

<a id="direct_links"></a>
<details>
<summary>What some <code>direct_links</code> hosts need</summary>
<br>

| Host | What it needs |
|:--|:--|
| TeraBox | Your login cookies in `terabox.txt` |
| HxFile | Your login cookies in `hxfile.txt` |
| FileLions | An API key in the `filelion_api` setting |
| StreamWish | An API key in the `streamwish_api` setting |
| Google Drive Index | Only if the folder has a password: add `::password` after the link |

Some hosts block bots or change their pages, so a link can still fail.

Cookie files are in the Netscape `cookies.txt` format. Put them in `plugins/direct_links/data/`, inside the bot's data folder.

</details>

### Uploads

These add hosts to `/uphoster`. Each takes a file or a whole folder. In the bot, set the keys and pick your hosts in `/usetting`, under **Uphoster Settings**.

| Plugin | A folder becomes | What it needs | Access |
|:--|:--|:--|:--|
| [`buzzheavier`](plugins/buzzheavier) | A folder on BuzzHeavier | `BUZZHEAVIER_TOKEN`<br>Optional: `BUZZHEAVIER_FOLDER_ID` | `fs:task`<br>`net:buzzheavier.com`<br>`net:w.buzzheavier.com` |
| [`devuploads`](plugins/devuploads) | A Telegraph page of DevUploads links | `DEVUPLOADS_KEY`<br>Optional: `DEVUPLOADS_FOLDER` | `fs:task`<br>`net:devuploads.com`<br>`net:*.devuploads.com`<br>`net:api.telegra.ph` |
| [`gofile`](plugins/gofile) | A public folder on Gofile | `GOFILE_TOKEN`<br>Optional: `GOFILE_FOLDER_ID`, `GOFILE_AUTO_CREATE_FOLDER` | `fs:task`<br>`net:api.gofile.io`<br>`net:*.gofile.io` |
| [`pixeldrain`](plugins/pixeldrain) | A list on PixelDrain | `PIXELDRAIN_KEY` | `fs:task`<br>`net:pixeldrain.com` |
| [`streamtape`](plugins/streamtape) | A Telegraph page of Streamtape links. Videos only: other files are skipped | `STREAMTAPE_LOGIN` and `STREAMTAPE_KEY` in the bot, or `login` and `key` in the plugin's settings | `fs:task`<br>`net:api.streamtape.com`<br>`net:tapecontent.net`<br>`net:*.tapecontent.net`<br>`net:api.telegra.ph` |
| [`vikingfile`](plugins/vikingfile) | A Telegraph page of VikingFile links | Nothing<br>Optional: `VIKINGFILE_HASH`, `VIKINGFILE_FOLDER` | `fs:task`<br>`net:vikingfile.com`<br>`net:*.vikingfile.com`<br>`net:api.telegra.ph` |

## Install

1. In the bot, open `/plugins` and choose **Marketplace**.
2. Pick a plugin and install it. It starts disabled.
3. As the owner, check what it asks for and choose **Approve**.
4. Send `/restart`. The plugin loads when the bot is back.

To install without the marketplace, choose **Install**, then **From GitHub**, and send the plugin's name and version like this:

```text
SilentDemonSD/rmlx-plugins@gofile-v0.1.0
```

A plugin's own settings, such as `api_key`, are in `/plugins` under its name.

## Build and test

You need [Rust](https://rustup.rs) and [just](https://just.systems). `rust-toolchain.toml` picks the right Rust version and the `wasm32-wasip2` target. On Windows, use Git Bash.

```sh
just check           # format, lints, the wasm build and every test
just dist imdb       # dist/imdb/: imdb.wasm, imdb.plugin.toml and SHA256SUMS
cargo test -p imdb   # one plugin's test
```

Tests run each built plugin on a mock host with recorded answers. They never contact a real site.

| Path | What it is |
|:--|:--|
| `plugins/<name>/` | One plugin: `plugin.toml`, its code and its test |
| `kit/` | Code the plugins share |
| `index.json` | The list the bot's marketplace reads |

## Write your own

Start from [rmlx-plugin-template](https://github.com/SilentDemonSD/rmlx-plugin-template). A plugin can live in any repository.

To add one here, create `plugins/<name>/` with a test, then add it to `members` in `Cargo.toml`, to `index.json` and to the tables above. Use the same name everywhere: 2 to 32 of `a-z`, `0-9` and `_`, starting with a letter.

Working with a coding agent? It reads [`AGENTS.md`](AGENTS.md) (Claude Code through `CLAUDE.md`), and [`llms.txt`](llms.txt) lists the pages worth reading.

## Status

> [!IMPORTANT]
> You can build and test plugins today: [`rmlx-plugin-api`](https://crates.io/crates/rmlx-plugin-api) (the SDK) and [`rmlx-plugin-template`](https://crates.io/crates/rmlx-plugin-template) (the test kit) are on crates.io. The RMLX bot itself isn't released yet. **Star** ⭐ [RMLX](https://github.com/SilentDemonSD/RMLX) to follow along.

## License

[AGPL-3.0-only](LICENSE). `mediainfo` reads files with [revelo](https://github.com/vbasky/revelo), which is BSD-2-Clause.
