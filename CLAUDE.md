# GW2 Companion

A Guild Wars 2 companion desktop app in Rust on GPUI. One workspace, no web layer: the views call
the domain directly, with no IPC and no DTOs.

## Layout

- **`crates/kit`** (`veelume-kit`) — the GPUI kit, reusable by any app:
  - Re-exports gpui-kit 1.0.0 (gpui 0.3.0 + gpui_platform 0.3.0 + gpui-component 1.0.0) as
    `veelume_kit::gpui`. Only the kit may name gpui-kit; everything else uses
    `use veelume_kit::gpui::{self, …}` (GPUI macros expand to `gpui::…` paths).
  - `palette`: colour from a seed (`Seed`: a neutral hue, its amount, one accent;
    `Palettes::from_seed`), every role of both schemes solved for WCAG contrast; outlines
    only where they alone show a control. `theme`: palettes (`warm()`), `ColorScheme`, `Density` (serde behind the `serde` feature),
    `Tokens` (a global; `tokens(cx)`), and `apply`, which also feeds gpui-component's theme
    and sets every window's rem size to the density's unit: the type scale is in rems, so
    density scales text too. Windows from `dev::open_window` start at that rem size.
  - `metrics`: `Density` (compact by default) and its whole set (`Metrics`: text unit,
    control, two-line and table row, nav item, padding, gap, title bar), the spacing scale
    `space::S2`..`S48` and corners by size (`radius::CONTROL`/`SURFACE`/`PANEL`). Parts take
    no sizes of their own. Type roles are `parts::TypeScale` (`type_caption`, `type_body`,
    `type_label`, `type_figure` with tabular figures, `type_heading`, `type_title`;
    `type_root` on a window's root). `fonts`: the system UI face (Segoe UI Variable) and
    an app's optional display face for titles (`set_display_face`). `motion`: durations
    (`MENU`, `TOAST`, `PANE`), `ease_out`, and Windows' Animation effects setting (off:
    zero durations and GPUI's `reduce_motion`).
  - `parts`: buttons, segmented (typed: `Segmented<T>` over any `Clone + PartialEq` value),
    switch, text field, nav rail, data (`facts`, `section_header` with a count badge,
    `DataRow` with an optional detail, `badge`; the data ladder by how much there is:
    `ListRow`, `AlignedRows`, `Table` (an entity: sort, groups, totals, column chooser,
    editable cells, virtualised rows, `ViewState` for the app to store), `Tile` on a
    `Shelf`, all reading one `Column` model; inline `value_bar`/`stacked_bar`/`sparkline`/
    `heat`; each with its skeleton form), progress (`spinner`, `loading` for a pane,
    `skeleton`/`skeleton_facts`/`skeleton_rows` shaped like what replaces them,
    `Button::loading`), `EmptyState` in three voices (nothing yet, no matches, all done;
    `empty_state` is the plain one) and `placeholder`
    (development only: marks a spot not built yet; absent from release builds, so a release
    with one left in does not compile), the states around data (`parts::states`: a view
    keeps a `LoadState<T>` per data part, which logs every failure it shows; `Load`
    loading/ready/refreshing/failed/refresh failed with a `Problem`; nothing for 300 ms, a
    shown skeleton stays 400 ms; `LoadView` draws header, data, skeleton or `ProblemNote`;
    `FailedPage`, `OfflineBanner`, `ListRow::failed`/`refresh_failed`), settings
    list/page/section/row, page/card/bar, status text. Geometry follows the Svelte kit
    (veelume-ui v0.1.6).
  - Window chrome (`parts::chrome`): `TitleBar` (the window's own, `window_options`; the
    kit draws minimize/maximize/close as the system's control areas, so Snap Layouts
    work; Mica or the ground behind, `Backdrop`), `Breadcrumb` (each crumb switches to
    its siblings in a select, searchable past ten), `RecordViews` (tabs in the title bar while
    they fit, else a toolbar row), `Sidebar` (sub pages nest; icons only on medium
    windows), `BottomBar` and `MoreSheet` on a phone, `ListDetail` (resizable detail,
    stacked when narrow), `ListPage` (one bar for the list, a count in `ListFoot`, the
    record pane full height beside it), and `AppFrame` arranging them by `Breakpoint` (compact under
    600 px, medium under 1000, expanded), which the shell's frame is. `NavRail` is the older
    rail, no longer used.
  - `icons`: `Icon` named by meaning (`Refresh`, not a glyph), drawn with Phosphor in two
    weights (fill for the selected nav item and status icons); `IconSize::Text` 16 px,
    `Control` 20 px (nav, toolbars, buttons), 16 px everywhere at compact density.
    `parts::icon` takes an `Icon` or a Lucide `IconName`. `icons::Assets` (registered by
    `application()`) also serves Phosphor under the Lucide paths gpui-component draws,
    falling back to Lucide where unmapped. Glyphs in `assets/phosphor` (MIT): add one to
    `glyphs.txt`, run its `fetch.sh`, name it in `icons.rs`; tests keep the three in step.
  - `overlay`: menus, context menus, popovers, dialogs, sheets and toasts under one rule
    (`overlay/mod.rs`): a popup opens below its control (above only when it fits only
    there), on its start edge else its end edge, never clamped between, at every width;
    destructive actions are guarded by Undo or a dialog. `notify`: running work and a log
    behind the title bar's bell. `keyboard`: focus rings, regions (F6), list keys, the
    shortcut registry, the command palette (Ctrl+K), Ctrl+F to the shown page's search.
    `l10n`: Fluent catalogues of the kit and the app, checked at compile time (`t!`).
    `format`: values as text by kind and locale, never a format string in a view.
  - `dev`: the dev flags below and `open_window`; `native`: raw-HWND helpers for what GPUI
    0.3 lacks (move/size without activating, see the mixed-DPI note below).
  - `examples/gallery` shows every part: `cargo run -p veelume-kit --example gallery`.
  - `examples/showcase` is Workbench, a fictional furniture workshop: the parts used the way
    an app uses them, on a fake backend with switches for latency, failures, offline and
    permissions (`--page orders/open`, `--simulate slow,fail:orders`, `--width/--height`).
    `cargo run -p veelume-kit --example showcase`; its tests run with `cargo test`.
  - Knows no app and depends on no workspace crate: it is split into its own repo when a second
    GPUI app starts.
- **`crates/shell`** (`veelume-shell`) — everything an app has but is not about: `run(spec, parts)`
  bootstraps logging (daily files, 7 kept; Detailed logging on the Desktop page switches
  `info` to `debug` while running, Open log folder shows them; a panic leaves a marker, and
  the next start says the app closed unexpectedly), single instance (a second launch shows
  the first), settings, window state, the frame (the kit's `AppFrame`: its own title bar
  with the breadcrumb, the sidebar, which the user may collapse; the app's destinations and
  settings, their list beside the page, with the shell's own Appearance and Desktop pages),
  tray with close-to-tray and two policies (Keep state: views survive; Release all: views
  are dropped; the window and GPU are released either way), run at login (HKCU Run,
  `--minimized`). Knows no app; GPUI only via the kit.
  - `AppSpec` names the app (id, name, icon, palettes, version, update source, window size);
    `AppParts` its destinations and settings pages, checked by `AppParts::validate` at start
    (unique ids, no `/`, settings ids not the shell's `appearance`/`desktop`).
  - Routing: `Route::Destination(id)` / `Route::Settings(id)`, `Route::parse` for
    `dest|settings|settings/<id>` (and `Route::path` back: the sidebar's and crumbs' ids).
    `navigate(route, cx)` moves the frame, opens the window if closed, and remembers the route
    while no frame exists. The frame keeps one view per route.
  - Show, hide and quit go through one command queue (`command(Command::…)`), so tray clicks
    and a second launch never race.
  - Files (`Paths`): config `%APPDATA%\<id>` (shell `settings.json`, the app's own `app.json`
    via `store::read`/`store::write`, atomic; `persists(cx)` is false for test and control
    runs, which write nothing), data `%LOCALAPPDATA%\<id>` (logs, databases;
    `data_file(name)` moves a file an older version left in config, with `-wal`/`-shm`).
  - Flags: `flags.rs` takes the shell's own; `app_args`/`has_flag`/`flag_value` give the app
    the rest.
  - Updater (`updater.rs`, cargo-packager-updater): checks after start and every 6 h, offers
    the update on the Desktop page, installs on request.
- **`crates/gw2-core`** — the domain, no UI, tested headless. `Companion` is the one service the
  views use: database, public and authenticated gw2-api clients, the saved key. gw2-api runs on
  tokio and its futures are not `Send` for every lifetime, so `Companion` runs every request on
  one worker thread (current-thread runtime + `LocalSet`) and returns plain `Send` futures that
  GPUI awaits. API types (`Coin`, ids, records) are gw2-api's; never duplicate them here.
  - `plan`: the crafting planner, pure and tested offline. It is one solver for goals, not
    the goal (decision 01a284c3): `plan(demands, …)` takes a list of (item, count) as one
    shopping list sharing stock, the wallet, weekly caps and run surplus, and answers with
    buy, craft, sell and cancel work plus `Plan::needs` (what it cannot buy or make, with
    the catalog's sources and `Why`) and `Plan::short` (currencies beyond the wallet, coin
    as currency 1).
    `Catalog` holds every route to an item (official recipes, Mystic Forge, the wiki's
    vendor offers), each with a stable `Way`; items take their cheapest route, legendaries
    (`Settings::craft_always`) are crafted. Trading post buys walk the order book (`Book`,
    from `/v2/commerce/listings`) while a unit costs no more than the cheapest other coin
    route, then take that route; plans run in rounds so an item is valued at what the
    tree needs of it. `Buying::Patient` prices buy orders one copper over the highest.
    Held items count at their sell value after the 15% fee (`held`), so valuable stock is
    not used up where buying a part is cheaper; what was got for a plan and is no longer
    needed (`Holdings::reserved`, `orders`) becomes sell and cancel steps
    (`Plan::leftovers`, `cancels`). `Totals::cost` is the whole cost.
  - Saved plans (`plan::saved`, decision 01a28440): `SavedPlan` is demands plus
    `SavedPlanState` (pins, exclusions, the ways taken, baselines, ticks); `replan` plans
    them again in the player's order, keeps their ways unless a switch saves enough
    (`Rules`), records a `Change`, and sells what an old way got. An open buy order placed
    after a plan was saved, for an item its demands reach, is that plan's (first in order
    wins) and is used before buying, or cancelled; other orders are the player's own.
    Holdings include the trading post's delivery box (its coin in the wallet). Ticks,
    baselines and order claims move to account state and goal attribution once those
    exist. `Companion::save_plan`, `pin`,
    `exclude`, `tick`, `reorder_saved_plans`, `replan_saved`, `saved_plan_history`.
    `Companion::plan` plans one item unsaved; both build the catalog once (recipes from
    gw2-api's store), then fetch the reachable items' details, order books and the
    account's holdings; `Companion::load_wiki_data` adds the vendor offers. Try it:
    `cargo run -p gw2-core --example plan -- <item id> [--wiki <file>] [--patient]`
- **`crates/gw2-db`** — SQLite (rusqlite, bundled, WAL, migrations via `PRAGMA user_version`).
  The `settings` table holds the API key (`models::settings`); `saved_plans` and
  `saved_plan_changes` the saved plans (`models::plans`, JSON gw2-core writes); the other
  tables are still unused stubs. The database is `%LOCALAPPDATA%\icu.veelume.gw2companion\gw2-companion.db`; the first
  start moves it from `%APPDATA%`, where the Tauri app kept it.
- **`crates/gw2-mystic-forge`** — Mystic Forge recipes as compiled-in static data (the official
  API has none; every legendary's last step is one)
  - `recipes()` / `get(id)` / `by_output(item)` over `static` data in `src/generated.rs`
  - `data/mystic_forge.json` is the same data as reviewable JSON; `data/excluded.json` lists
    every dropped wiki record with its reason
  - `Yield::Fixed` is the only yield a plan may rely on; `Random` recipes are listed but not usable
  - All three files are generated, never hand-edited: `cargo run -p gw2-mystic-forge --features
    generate --bin generate-mystic-forge`. Regenerate when `/v2/build` moves past
    `source().game_build`
- **`crates/gw2-wiki-data`** — what the GW2 wiki knows and the API does not, as one versioned
  `Dataset`: every vendor offer (costs, caps, requirements, historical), container contents,
  drop rate tables (the only public measured rates), world objects keys open, reward track and
  achievement rewards; names resolve to ids through `Dataset::items`
  - Built by `cargo run -p gw2-wiki-data --features generate --bin generate-wiki-data` into
    `target/wiki-data/wiki-data.json`; not committed. The app will get it as a published data
    file (decision 01a28068), never by asking the wiki itself
  - The wiki's limits are built into the generator: `#ask` stops at 5,500 results (queries
    past it split by first letters, checked against the wiki's count), requests can hang
    (deadline, retries). Every answer is cached in `%LOCALAPPDATA%\Veelume\gw2-wiki-data\cache`
    (outside `target/`, so `cargo clean` keeps it); a first build takes about half an hour
  - Page-text parsers (`parse`: drop rate tables, world object contents) are tested offline
- **`app/`** (`gw2-companion`) — views only (`src/views/`), wired in `src/main.rs`: the app's
  `AppSpec`, its destinations and settings pages; page ids other code links to are in
  `views::ids`. Its own preferences (the dashboard's arrangement) are `prefs.rs`, in `app.json`.
  Until it has a Fluent catalogue its words are English, and it pins the kit's locale to English
  so one language shows. The `Companion` is a GPUI global (`core(cx)`); `storage_problem(cx)`
  says why it runs without its database, if it does. Views that depend on the key follow
  `Companion::key_changes`. May depend on no workspace crate but kit, shell and gw2-core.
- **`xtask/`** — `cargo xtask ci` (fmt, clippy, tests: CI's steps, run before pushing),
  `boundaries` (enforces the rules in this list from `cargo
  metadata`; also a test, so `cargo test` and CI check them), `tropes` (UI strings, see
  Conventions; also a test), `lifecycle` (closes to the tray
  and reopens under both policies on a test window, checking views are kept or rebuilt),
  `package` (installer + signature + `latest.json` in `target/dist/`), `version`, `measure`
  (release build, tray cycle under both policies; `xtask/bench/gpui-tray.mjs`).

gw2-api lives in its own repo (VeeLume/gw2-api, checked out at `../gw2-api`) and is a git
dependency; `Cargo.lock` pins the commit. After a change there is pushed: `cargo update -p
gw2-api`. To build against the local checkout while changing both, add to `.cargo/config.toml`
(and do not commit it): `[patch."https://github.com/VeeLume/gw2-api"] gw2-api = { path =
"../gw2-api/crates/gw2-api" }`. Built with the `store` feature: static data persists in its
machine-wide SQLite store. It shares one `libsqlite3-sys` with gw2-db: keep both on the same
rusqlite version. See its `CLAUDE.md`.

## Conventions

- Workspace lints in the root `Cargo.toml`; every crate opts in with `[lints] workspace = true`.
  A practice found in one crate goes into the kit, the shell, the workspace lints or xtask.
- UI text: no machine-written tropes. Facts are never strung together with separators
  (`·`, `•`, ` | `), and text has no em dashes: each fact gets its place (`parts::facts`, a
  `section_header` count, `DataRow::detail`, a `badge`) or a sentence. No ellipses: a wait
  is shown, not said ("Saving…" is `Button::loading`, "Loading…" a skeleton or `loading`),
  and field hints need none. `cargo xtask tropes`
  enforces it on string literals in app, kit, shell and gw2-core; a literal that truly needs
  one carries `// tropes: allow (why)` on its line or the line above.
- `anyhow` in the app and shell; `thiserror` errors in gw2-core, worded for the user.
- Views keep state in an enum (`Loading`/`Failed`/`Ready`…), spawn the `Companion`'s futures
  with `cx.spawn` and update through the weak entity.
- View tests: `#[gpui::test]` with `TestAppContext`; enable `veelume-kit/test-support` in
  dev-dependencies (never gpui-kit directly).

## Verifying UI

Never capture the screen and never activate a window. Use the app's own flags instead:

- `--test-window`: a normal framed window filling the test monitor, always on top, never
  focused; no single-instance claim, settings read but never written. The test monitor is the
  one holding the point in `VEELUME_TEST_DISPLAY` (`x,y`), which `.cargo/config.toml` sets to
  this machine's left monitor for everything cargo runs; without it, a non-primary monitor.
- `--snapshot <png>` (build with `--features snapshot`): render the window's own scene to a file,
  then quit; `--snapshot-delay <ms>` for screens that load data; `--route dashboard` or
  `--route settings/<id>`; `--scheme light|dark`, `--density comfortable|compact`.
- `--control`: tray steps on stdin (`close`, `open`, `keep`, `release`), timings on stdout
  (`open` ends in `kept` or `new`); used by `cargo xtask lifecycle` and `xtask/bench/gpui-tray.mjs`.
- Stop every instance you start.

Mixed DPI: GPUI 0.3 creates windows on the primary monitor and moves them, and the DPI change
shrinks them; window rects must be set from outside `update_window` (a resize inside it is
dropped). The shell sets `display_id` for saved bounds and re-applies the physical rect. Upstream:
zed-industries/zed#65002.

## Releases

- Installer: cargo-packager 0.11.8 (`cargo install cargo-packager --version 0.11.8 --locked`),
  per-user NSIS, configured in `[package.metadata.packager]` of `app/Cargo.toml`.
- Signing: the private key lives only in Valerie's password manager and in the repo's Actions
  secrets `CARGO_PACKAGER_SIGN_PRIVATE_KEY` / `CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD`; never
  in the repo or on disk. Its public half is `app/updater.pub` (key ID F98ABF4F41B5BC5A); with it
  empty, the updater is off and the release workflow refuses to package.
- Release: bump `version` in the root `Cargo.toml`, merge to `main`, wait for its CI, then tag
  that commit `vX.Y.Z` and push the tag. `.github/workflows/release.yml` refuses a commit that is
  not on `main` or whose CI has not passed (`.github/scripts/require-green-ci.sh`; it does not
  re-run the tests), checks the tag against the version, packages, signs and publishes the
  installer with `latest.json`, which installed apps read (`releases/latest/download/latest.json`).
- CI: `.github/workflows/ci.yml` calls VeeLume/ci's rust-ci on Windows, clippy beside the tests
  (`parallel-clippy`); a new push to a PR cancels its running check. The cache is saved from
  `main` only, so PRs start warm once `main` has built.
- Test the updater without installing: `--test-window --update-endpoint <local latest.json>`.

## Features (v1)

1. **Legendary Crafting Tracker** — Track materials, precursors, and crafting progress
2. **Achievement Tracker** — Browse achievements with dependency trees
3. **Trading Post Tools** — Price lookups, flipping analysis
4. **Daily/Weekly Checklist** — Dailies, weeklies, wizard's vault tasks

So far: the dashboard (the kit's widgets the user arranges: account, gold, wallet, material
storage) and the API key settings page.

## Development

```bash
cargo run                       # the app (default member)
cargo xtask ci                  # what CI checks (fmt, clippy, tests incl. boundaries and tropes)
cargo test                      # everything; gw2-api's own tests run in its repo
cargo run -p veelume-kit --example gallery
cargo run -p veelume-kit --example showcase
```

Run `cargo xtask ci` before pushing: here the build is warm and it takes minutes, where a cold
Windows CI run takes far longer. CI is the last check before a merge, not the loop.
