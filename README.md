# timewin

A Windows console tool that measures how long a program takes from process start until its first top-level window is visible.

## How it works

1. `timewin` starts the target program suspended (`CREATE_SUSPENDED`).
2. It installs an out-of-context WinEvent hook (`EVENT_OBJECT_SHOW`) filtered to that process.
3. It resumes the program.
4. The clock stops at the first visible top-level window (child controls are ignored).

The clock starts just before `CreateProcess` and uses `QueryPerformanceCounter`. The hook is installed before the program runs, so no event is missed.

## Build

Requires the Rust toolchain.

```
cargo build --release
```

The binary is `target\release\timewin.exe`.

## Versioning

The version lives in one place: `version` in `Cargo.toml`. The build embeds it in the exe's Properties > Details tab (file and product version, company, copyright, description, and so on) and shows it in the startup line. `1.0.0` is shown as `1.0`.

The build date is the local date on the machine when the exe was compiled. It is baked in at build time (not read when the program runs) and is refreshed whenever the sources change. Set `SOURCE_DATE_EPOCH` (UTC seconds) to pin it for a reproducible build.

Building the resources needs the Windows SDK (`rc.exe`), which comes with Visual Studio Build Tools.

## Usage

Every run starts with a banner line:

```
TimeWin 1.0 by Andrei Pana. Built on 2026.12.25
```

```
timewin [OPTIONS] <program> [args...]
```

| Option | Description |
|---|---|
| `-n, --runs <N>` | Number of runs (default 1). With more than one run, min / median / max are printed. |
| `-t, --timeout <MS>` | Per-run timeout in milliseconds (default 30000). |
| `--keep` | Leave the program running after the run. Single run only. |
| `-h, --help` | Show help. |

Put `timewin`'s own options first, then the program, then the program's arguments:

```
timewin -n 5 -t 10000 myapp.exe -n 3 file.txt
        \_________/    \_______/ \__________/
      timewin options  program  passed to myapp.exe
```

The first argument that does not start with a dash is the program. It and everything after it belong to the program, so an argument like `-n 3` after `myapp.exe` goes to `myapp.exe`, not to `timewin`. Options placed after the program name are never read by `timewin`.

You only need `--` in the rare case that the program's own name starts with a dash. It ends `timewin`'s options, and the next argument is taken as the program:

```
timewin -n 5 -- -weird-name.exe arg1
```

By default the program is terminated after each run.

## Examples

Time one launch:

```
timewin notepad.exe
```

Ten runs with statistics:

```
timewin -n 10 winver
```

Pass arguments to the program and use a 5 second timeout:

```
timewin -t 5000 myapp.exe --some-flag "path with spaces\file.txt"
```

Output:

```
run 1: 49.97 ms
run 2: 49.33 ms
...
min 48.79 ms, median 52.05 ms, max 56.18 ms (10 runs)
```

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Every run showed a window. |
| 1 | A run timed out, the program exited before showing a window, or the program could not be started. |
| 2 | Invalid command line. |

## Limitations

- Only the process that `timewin` starts is watched. Launchers that hand off to another process (some shims, `cmd /c`, Electron bootstrappers) are not followed.
- Packaged apps (UWP / MSIX) that rely on package activation are not supported. A packaged app's plain `.exe` can be launched directly, but without package identity.
- "Visible" means a top-level window was shown. A splash screen counts as a window. It does not mean the first frame has been painted.
- Elevated programs are only observed reliably if `timewin` is also elevated.
- Back-to-back runs are warm. For cold-start numbers, measure after a reboot or after flushing the file cache.

## Releases

Prebuilt `timewin.exe` files are on the repository's Releases page.

To publish a new release:

1. Set the new `version` in `Cargo.toml` and commit it to `main`.
2. Tag that commit with the same version prefixed by `v`, and push the tag:

   ```
   git tag v1.0.1
   git push origin v1.0.1
   ```

A GitHub Actions workflow (`.github/workflows/release.yml`) then builds the exe and attaches it, with a SHA-256 checksum, to a new release. It fails if the tag does not match the `Cargo.toml` version or the tagged commit is not on `main`. A tag containing a dash, such as `v1.1.0-beta1`, is marked as a pre-release.

## License

MIT. See [LICENSE](LICENSE).
