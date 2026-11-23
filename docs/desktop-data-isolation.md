# Running the desktop app on scratch data

The Tauri app can be pointed away from the translator's real data, completely,
so an automated run (a self-test, a demo, a bug reproduction) cannot read or
change real projects, settings, window state or API keys.

## Switches

| Switch | Effect |
|---|---|
| `--db <file>` or `HOUSECAT_DB=<file>` | Use this database. The data directory is the file's folder unless `HOUSECAT_DATA_DIR` is also set. |
| `HOUSECAT_DATA_DIR=<dir>` | Everything the app writes goes under `<dir>`: `housecat.db`, `backups/`, `.housecat-restores/`, `logs/`, and the webview profile in `webview/`. |
| `HOUSECAT_SELFTEST=1` | Marks the run as a self-test. The app exits with code 2 before opening anything unless the data is isolated and outside the real folders. |

Any of the first two makes the run *isolated*. An isolated run also:

- stores credentials under the service `com.housecat.app.test-<pid>` instead
  of `com.housecat.app`, and deletes what it stored on exit;
- swaps the Tauri application identifier to the same name, so folders Tauri
  and its plugins derive from the identifier (the docking host's
  `panel-recovery.json`, the webview profile of a detached window) are not the
  real app's. Those folders are deleted on exit;
- makes `get_data_directory` and `open_logs_directory` report the isolated
  location.

Without any switch nothing changes: same database, same folders, same
credential service.

## What a self-test refuses

With `HOUSECAT_SELFTEST=1` the app exits with code 2 and a message when:

- no switch moved the data (it would run on the real database);
- the data directory or the database resolves inside a real data folder
  (`%APPDATA%\housecat`, or `com.housecat.app` under local data, roaming data,
  config or cache);
- any identifier-derived folder (`app_local_data_dir`, `app_data_dir`,
  `app_config_dir`, `app_cache_dir`) resolves inside one of those.

The resolved paths and the credential service are printed to stderr at
startup either way.

## How it was checked (2026-11-23, Windows 11)

A manifest (path, size, mtime) of every file under `%APPDATA%\housecat` and
`%LOCALAPPDATA%\com.housecat.app`, 8,834 entries, was taken before and after
each launch. Each launch opened the window and was closed with no input.

1. `HOUSECAT_SELFTEST=1` with no override: exit 2, nothing created.
2. `HOUSECAT_SELFTEST=1` with `HOUSECAT_DATA_DIR` inside `%APPDATA%\housecat`:
   exit 2, the folder was not created.
3. `HOUSECAT_SELFTEST=1 HOUSECAT_DATA_DIR=<scratch>`: the manifests before and
   after are byte-identical. The scratch folder holds the database, logs,
   restore staging and `webview/EBWebView`. No `com.housecat.app.test-*`
   folder and no credential was left behind.
4. A normal launch: the startup log names the real database path, schema 9,
   no migration; `housecat.db` has the same size and mtime afterwards. What
   changed is what any launch changes: a new startup backup (and the oldest of
   the ten rotated out), the log, the webview profile, and the docking host's
   `panel-recovery.json`.

The first version of this change did not swap the identifier, and step 3
caught it: `panel-recovery.json` in the real profile was rewritten (same
size, new mtime). jethaForge has since made that location configurable
(`init_with(HostOptions)`, jethaForge PR #70); the identifier swap covers it
without re-pinning the React host.

## Not covered

- Project folders. A project's files live wherever the project was created;
  a self-test must create its projects under its own scratch folder.
- The headless binary already takes `--db` / `HOUSECAT_DB`; it has no webview
  and its credential service is unchanged.
