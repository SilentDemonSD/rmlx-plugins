# rmlx-plugins: guide for coding agents

The official plugins of [RMLX](https://github.com/SilentDemonSD/RMLX), a Telegram bot that mirrors and leeches files. Each plugin is a WebAssembly component (`wasm32-wasip2`) in Rust. The bot runs it in a sandbox, where it reaches only what its `plugin.toml` lists and the bot's owner approved.

This page covers this repository: the layout, the shared `kit`, and how to add or change a plugin. The plugin API itself (functions, types, `plugin.toml`, limits, the mock host, common errors) is in [the guide of rmlx-plugin-template](https://github.com/SilentDemonSD/rmlx-plugin-template/blob/main/AGENTS.md.liquid). Read it first. If you can't open it, read the plugin named under [Which plugin to copy](#which-plugin-to-copy).

> **Good to know:** the plugin crates `rmlx-plugin-api` (the SDK) and `rmlx-plugin-template` (the test kit) are on crates.io, so you can build and test a plugin today. The RMLX bot itself isn't released yet, so you can't run one in a bot yet. If cargo can't fetch the crates, stop and say so: don't write your own.

A plugin doesn't have to live here. For one in its own repository, generate a project from [rmlx-plugin-template](https://github.com/SilentDemonSD/rmlx-plugin-template).

## Layout

| Path | What it is |
|:--|:--|
| `plugins/<name>/plugin.toml` | What the bot reads: name, version, kind, permissions, commands, settings |
| `plugins/<name>/Cargo.toml` | The package. Versions and lints come from the workspace |
| `plugins/<name>/src/lib.rs` | The code |
| `plugins/<name>/tests/<name>.rs` | The tests on the mock host, with recorded answers |
| `kit/` | `plugin_kit`: code the plugins share |
| `index.json` | What the bot's marketplace reads |
| `Cargo.toml` | The workspace: `members` and shared dependencies |
| `README.md` | For people: the tables of plugins |

The folder, the package, `name` in `plugin.toml` and `id` in `index.json` are the same word: 2 to 32 of `a-z`, `0-9` and `_`, starting with a letter.

## Which plugin to copy

| You need | Copy |
|:--|:--|
| A command that searches a site, with result buttons, a photo and settings | `imdb`, or `anilist` for several commands |
| A command that reads a replied file or a link | `mediainfo` |
| A command that calls an API with the owner's key | `nzb_search` |
| A resolver for one API with a key. The shortest one | `debrid_link` |
| A resolver that also takes magnets and torrents, and cleans up with `release` | `real_debrid` |
| A resolver for a page without an API | One file in `direct_links/src/sites/`. Add a new site there, not as a new plugin |
| An uploader that sends with `PUT` | `pixeldrain` |
| An uploader that sends a form | `vikingfile`. For a folder it makes a page of links |
| An uploader that keeps nested folders | `gofile` |
| An uploader with its own secret settings | `streamtape` |

There is no `search`, `extractor`, `compressor` or `downloader` plugin here yet. The template's guide has an example of each.

## The kit

`plugin-kit.workspace = true` in the plugin's `Cargo.toml`, `plugin_kit` in code. Use these before you write your own.

```rust
use plugin_kit::*;

fn quote(text: &str) -> String;                       // for a URL path: keeps / and escapes the rest
fn form(pairs: &[(&str, &str)]) -> String;            // a=b&c=d for a query or a form body
fn fill(template: &str, fields: &[(&str, String)]) -> Option<String>; // fills {name}; None for an unknown name
fn clip(text: &str, limit: usize, ellipsis: &str) -> String;          // cuts after `limit` characters
fn capitalize(text: &str) -> String;
fn readable_size(bytes: f64) -> String;               // 1.50GB
fn readable_time(seconds: u64) -> String;             // 1h2m3s
fn flag(alpha2: &str) -> String;                      // a country code as an emoji flag
fn py(value: &serde_json::Value) -> String;           // as Python prints it: None, True, text
fn truthy(value: &serde_json::Value) -> bool;         // as Python's bool()
fn or(value: &serde_json::Value, default: &str) -> String;            // the value, or `default` if it isn't truthy
fn button(text: &str, data: String) -> Button;        // data: <plugin>:<action>[:<args>], at most 64 bytes
fn rows(buttons: Vec<Button>, n: usize) -> Vec<Vec<Button>>;          // n buttons in a row
fn reply(text: impl Into<String>, buttons: Vec<Vec<Button>>, photo: Option<String>) -> Reply; // text is markup: escape it
```

`plugin_kit::telegraph` makes pages on Telegraph. It needs `net:api.telegra.ph`.

```rust
type Node = serde_json::Value;
fn text(text: impl Into<String>) -> Node;
fn tag(name: &str, children: Vec<Node>) -> Node;      // tag("b", vec![text("Title")])
fn br() -> Node;
fn create_page(title: &str, content: &[Node]) -> Result<String, Error>; // the path: https://telegra.ph/<path>
```

`plugin_kit::upload` is for uploaders. `secrets` are the values to hide in errors. Pass every key you use.

```rust
struct Params;                                        // the settings the bot passes in `job.destination`
fn Params::parse(destination: Option<&str>) -> Params;
fn text(&self, key: &str) -> &str;                    // "" when it isn't set
fn flag(&self, key: &str) -> bool;

struct Layout<'a> { single: bool, folder: String, entries: Vec<Entry<'a>> }
struct Entry<'a> { file: &'a TaskFile, name: &'a str, dirs: Vec<&'a str> }
fn layout<'a>(files: &'a [TaskFile], name: &str) -> Layout<'a>;       // one file, or a folder and its files
fn total(files: &[TaskFile]) -> u64;
fn dotted(name: &str) -> String;                      // spaces become dots

fn send(request: Request, secrets: &[&str]) -> Result<Response, Error>;
fn put_file(request: Request, file: &TaskFile, secrets: &[&str]) -> Result<Response, Error>;
fn post_form(request: Request, fields: &[(&str, &str)], file_field: &str, file_name: &str, file: &TaskFile, secrets: &[&str]) -> Result<Response, Error>;
fn http_error(response: &Response, secrets: &[&str]) -> Error;
fn fail(detail: impl Display, secrets: &[&str]) -> Error;
fn scrub(text: &str, secrets: &[&str]) -> String;
fn retry<T>(attempt: impl FnMut() -> Result<T, Error>) -> Result<T, Error>; // 3 tries, waits 4 and 8 seconds
fn check_cancelled() -> Result<(), Error>;            // call it between files
fn links_page(title: &str, links: &[(String, String)]) -> Result<String, Error>; // a Telegraph page of (name, url)
```

Put a helper in `kit/` when a second plugin needs it.

## Add a plugin

1. Create `plugins/<name>/` with `Cargo.toml`, `plugin.toml`, `src/lib.rs` and `tests/<name>.rs`. Copy the closest plugin above. In `Cargo.toml`, keep every `workspace = true` line, and add a new dependency to `[workspace.dependencies]` first.
2. Add `"plugins/<name>"` to `members` in `Cargo.toml`, in alphabetical order.
3. Add an entry to `index.json`, in alphabetical order, and set `updated` to today:

   ```json
   {
     "id": "<name>",
     "name": "<Shown name>",
     "version": "0.1.0",
     "author": "<author>",
     "description": "<the same line as in plugin.toml>",
     "tags": ["resolver", "download"],
     "repo": "SilentDemonSD/rmlx-plugins"
   }
   ```

   Leave out a plugin that can't work now, as `shortener_bypass` is.
4. Add a row to the right table in `README.md`: what it does, what the owner must set, and every permission.
5. Run `just check` and commit `Cargo.lock` too.

**New uploaders:** the bot can't pick a new one yet. `/uphoster` knows `gofile`, `buzzheavier`, `pixeldrain`, `devuploads`, `vikingfile` and `streamtape` only, and passes their keys in `job.destination`. A new uploader reads its keys from its own `[config_schema]`, as `streamtape` can too. Say in the README that the bot can't pick it yet.

**A resolver's priority:** the highest wins. `direct_links` and `alldebrid` use 10, `real_debrid` 15 and `debrid_link` 20. An error the user should see starts with `ERROR:`. On any other error the bot keeps the link as it is.

## Change a plugin

- Fix it, and add a test that failed before.
- For a release, set the new version in `plugins/<name>/plugin.toml`, `plugins/<name>/Cargo.toml` and `index.json`.
- A new permission needs a new approval from every owner. Avoid it, and change the README table.

## Checks

| Command | What it does |
|:--|:--|
| `just check` | All that must pass: format, clippy with warnings as errors, the wasm build, every test |
| `cargo test -p <name>` | One plugin's tests |
| `cargo clippy -p <name> --all-targets -- -D warnings` | One plugin's lints |
| `just dist <name>` | `dist/<name>/`: `<name>.wasm`, `<name>.plugin.toml`, `SHA256SUMS` |

`rust-toolchain.toml` picks the Rust version and the target. On Windows, run `just` in Git Bash. The first build takes many minutes.

Write in a test helper `build(&dir.join("../../Cargo.toml"), "<name>")`: the path is the workspace's `Cargo.toml`. A helper outside a `#[test]` function that uses `unwrap()` needs `#![allow(clippy::unwrap_used, reason = "…")]` at the top of the test file, as the others have.

## Release

Only when you are asked to. The tag is `<name>-v<version>`, such as `gofile-v0.1.0`. Push it, and the release workflow publishes the files. `just release <name>` does the same by hand with the GitHub CLI.

## Rules

- Every source file starts with one short `//!` paragraph that says what is in it. No other comments.
- No `unwrap()`, `expect()`, `panic!`, `println!` or `unsafe` in a plugin.
- Ask for the narrowest `permissions`. `net:*` is only for a plugin whose user or owner gives the address.
- Keys, tokens and cookies are settings with `secret = true`. Never put one in code, a log line, an error, a test or the README.
- Tests never contact a real site.
- Don't change the `rmlx-plugin-api` and `rmlx-plugin-template` lines in `Cargo.toml`.
- Don't tag, push or publish unless you were asked to.
