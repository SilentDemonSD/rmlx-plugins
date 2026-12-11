# rmlx-plugins

The official [RMLX](https://github.com/SilentDemonSD/RMLX) plugins. Each is a WebAssembly component (`wasm32-wasip2`)
that runs in the bot's plugin host and reaches only what its `plugin.toml` asks for and the owner approved.

## Plugins

| Plugin | What it does | Permissions |
|---|---|---|
| `alldebrid` | With `-ad`, unlocks a link, or has AllDebrid torrent a magnet or `.torrent` file and downloads its files, as WZML-X's `-ad` does; `api_key` and `no_seed_timeout` settings | `net:api.alldebrid.com` |
| `anilist` | `/anime` (`/anilist`), `/character`, `/manga`, `/animehelp` | `net:graphql.anilist.co`, `net:img.anili.st` |
| `buzzheavier` | Uploads a task's file or folder to BuzzHeavier, a folder as a real folder tree under `BUZZHEAVIER_FOLDER_ID` or the account's root, as WZML-X's uphoster does; `BUZZHEAVIER_TOKEN` (secret), `BUZZHEAVIER_FOLDER_ID` | `fs:task`, `net:buzzheavier.com`, `net:w.buzzheavier.com` |
| `debrid_link` | With its `api_key` set, takes links to the hosts Debrid-Link supports before the site scrapers, as WZML-X's `DEBRID_LINK_API` does | `net:debrid-link.com` |
| `devuploads` | Uploads a task's file or folder to DevUploads, a folder's links collected on a Telegraph page, as WZML-X's uphoster does; `DEVUPLOADS_KEY` (secret), `DEVUPLOADS_FOLDER` | `fs:task`, `net:devuploads.com`, `net:*.devuploads.com`, `net:api.telegra.ph` |
| `direct_links` | Turns file-host links (MediaFire, Gofile, TeraBox, 1fichier and more) into direct downloads, as WZML-X's direct-link generator does | `net:` each site it reads, listed in its `plugin.toml`; `fs:plugin-data` for the `hxfile.txt` and `terabox.txt` cookie files |
| `gofile` | Uploads a task's file or folder to Gofile, a folder as a public folder tree, as WZML-X's uphoster does; `GOFILE_TOKEN` (secret), `GOFILE_FOLDER_ID`, `GOFILE_AUTO_CREATE_FOLDER` | `fs:task`, `net:api.gofile.io`, `net:*.gofile.io` |
| `imdb` | `/imdb <query\|ttID>`: results, then a card from the `template` setting | `net:api.graphql.imdb.com` |
| `mediainfo` | `/mediainfo` (`/mi`): MediaInfo of a replied file or a link's first 10 MB, on a Telegraph page; read in-process by [revelo](https://github.com/vbasky/revelo) (BSD-2-Clause), MediaInfoLib's pure-Rust port | `net:*` |
| `mydramalist` | `/mdl` (`/mydramalist`): results, then a card | `net:kuryana.vercel.app` |
| `nzb_search` | `/nzbsearch` (`/ns`): searches Hydra and lists the results on a Telegraph page | `net:*` |
| `pixeldrain` | Uploads a task's file or folder to PixelDrain, a folder as a list, as WZML-X's uphoster does; `PIXELDRAIN_KEY` (secret) for key uploads and lists | `fs:task`, `net:pixeldrain.com` |
| `speedtest` | `/speedtest` (`/spt`): speedtest.net's test and result card | `net:*` |
| `vikingfile` | Uploads a task's file or folder to VikingFile, a folder's links collected on a Telegraph page, as WZML-X's uphoster does; `VIKINGFILE_HASH` (secret), `VIKINGFILE_FOLDER` | `fs:task`, `net:vikingfile.com`, `net:*.vikingfile.com`, `net:api.telegra.ph` |

## Installing

From the bot, `/plugins`: the marketplace lists this repository's `index.json`. Or install from GitHub with
`SilentDemonSD/rmlx-plugins` and the plugin's name, or `SilentDemonSD/rmlx-plugins@<plugin>-v<version>` for one
release. While the repository is private the bot needs `PLUGIN_GITHUB_TOKEN`. A new plugin starts disabled: the owner
approves its permissions, enables it, and it loads at `/restart`.

## Layout

One folder per plugin under `plugins/`. The folder, the package, `plugin.toml`'s `name` and the `index.json` `id` are
the same word (`[a-z][a-z0-9_]{1,31}`). Each plugin has one test in `tests/`, run on `rmlx-plugin-mock` against
recorded answers.

Adding a plugin: its folder, its line in the workspace `members`, an `index.json` entry with
`"repo": "SilentDemonSD/rmlx-plugins"`, and a row in the table above. `kit/` holds what the ports share: WZML-X's
Python formatting (`fill`, `capitalize`, `readable_time`, …) and reply and button helpers.

## Building

```sh
just check             # fmt, clippy, the wasm build and every test
just dist <plugin>     # dist/<plugin>/: <plugin>.wasm, <plugin>.plugin.toml, SHA256SUMS
just release <plugin>  # tags <plugin>-v<version> and publishes those files with gh
```

The RMLX crates come from the private RMLX repository by git (`.cargo/config.toml` lets cargo use the local git
credential) until they are on crates.io. The workflows in `.github/` run once the repository is public; until then
releases are built by hand with `just release`.
