# Windows automatic recovery

On Windows, `mother garden open` and `cargo garden` start recovery automatically when they launch an owner in the standard layout. The watcher is built into `mother.exe`. It restarts the Garden reader using the existing database, endpoint and recall policy. It leaves the separate database viewer off.

A foreground `garden service`, an externally managed owner, and an explicit `--db` and `--endpoint` pair keep their own launch behavior. A build, an MCP connection or a read never registers startup. ChatGPT recovery requires a separately configured connection.

## Install and open

Use the [native setup guide](setup.md) and keep the entire installation in an [owner-private directory](garden-service.md#build-and-private-paths) outside the checkout. The standard Windows installation uses the following paths under `%LOCALAPPDATA%\MOTHER`.

```text
bin\mother.exe
garden.redb
native-runtime\mother-tray.exe
native-runtime\service.json
```

For a **first install** with a provisioned Garden, run these commands from the repository root. Use the maintenance steps below if an owner or watcher is already running. Adjust the build source if you set a custom Cargo target directory.

```powershell
cargo build --release --locked --workspace --bins
$garden = Join-Path $env:LOCALAPPDATA 'MOTHER'
$bin = Join-Path $garden 'bin'
$runtime = Join-Path $garden 'native-runtime'
New-Item -ItemType Directory -Path $bin -Force | Out-Null
New-Item -ItemType Directory -Path $runtime -Force | Out-Null
Copy-Item -LiteralPath 'target\release\mother.exe' -Destination $bin
Copy-Item -LiteralPath 'target\release\mother-tray.exe' -Destination $runtime
& "$bin\mother.exe" garden open
```

The first successful managed open from this installed executable registers one [current-user Windows sign-in command](https://learn.microsoft.com/en-us/windows/win32/setupapi/run-and-runonce-registry-keys). To skip sign-in and keep crash recovery, use `garden open --no-startup` for the last command. Use `garden open --no-recovery` to skip starting the watcher for one launch. Neither closing the browser nor a single unsupervised launch stops an existing watcher.

The startup entry calls `garden recovery sign-in`. It honors a maintenance pause and opens no browser. A private `native-runtime\startup.configured` marker keeps later opens from undoing an opt-out or recreating a manually removed entry. Existing matching standalone startup entries are preserved. An unrelated command using the same entry name is left alone.

A checkout build, an executable in a different folder, or an alternate `MOTHER_HOME` does not register itself at sign-in. The normal background launcher still recovers a Garden in the standard layout under its data directory. A restricted Windows job can limit the watcher to that job's lifetime. In that case, the launcher warns and the watcher reports `sessionBound`. Use the installed copy from the desktop for independent operation.

## Windows notification area

Click the M.O.T.H.E.R icon beside the clock or in the hidden icons menu. Both mouse buttons open the menu. The tooltip and menu show the local owner's status. A configured ChatGPT tunnel has its own status, which can take a minute to refresh. A connected tunnel alone cannot confirm a particular app's access.

| Menu item | Effect |
| --- | --- |
| Open Garden | Ask the running owner for its current read-only Garden and open it in the default browser. |
| Review memories | Open the [inbox](terminal.md#review-inboxes) in a terminal window while the owner runs. |
| Pause M.O.T.H.E.R | Confirm, pause recovery, finish admitted requests and stop the managed owner. All clients lose access. The existing tunnel process is left alone. |
| Start or Resume M.O.T.H.E.R | Restore the owner and watchdog with their existing settings. A pause persists across sign-ins until you resume. |
| Resume recovery | Turn monitoring back on when an owner is already running. |
| Check for updates | Look for a newer build on GitHub, then ask before downloading and installing it. |
| Install local build | Select a trusted local Windows build while the owner is healthy. |
| Exit tray | Close the icon only. The owner, recovery and sign-in settings stay as they were. |

The installed watcher starts one tray per Garden, using the existing sign-in entry. Run `%LOCALAPPDATA%\MOTHER\native-runtime\mother-tray.exe` to reopen it. If the watcher unexpectedly exits while monitoring, the tray attempts to restart it. An explicit stop or pause suppresses that recovery. Without the tray executable, the watcher still works. If Windows closes both processes, start the tray manually or sign in again.

### Update from GitHub

Choose **Check for updates** while the owner is healthy. The tray contacts GitHub only when you choose it. It reads the latest [published Windows build](https://github.com/G9000/M.O.T.H.E.R/releases) and compares its commit with the one recorded in your installed `mother.exe`. It offers a newer build and leaves the same or a later installed build alone. If GitHub does not know your installed commit, the prompt says so because the release replaces any local changes.

After you confirm, the tray downloads the programs into a private folder in the Garden home. It follows redirects only within GitHub and checks every file against the SHA-256 that GitHub publishes. A failed or altered download changes nothing. The rest of the update works like a [local build](#install-a-local-build), including the rollback.

The checksum shows that the file matches the one GitHub holds. The programs carry no publisher signature, so trust rests on the repository and its maintainers. Each push to `main` that changes more than documentation publishes a build after the Windows, Linux and Garden checks pass.

### Install a local build

Build a trusted revision with `cargo build --release --locked --workspace --bins`. Choose **Install local build** and select `target\release\mother.exe`. The same folder must contain `mother-tray.exe`. Standalone installations also need `owner-start.exe` and `mother-supervisor.exe`. Review the folder and confirm only if you trust every executable. The updater runs local programs to check their identities. A local build has no published checksum to compare, so the tray cannot authenticate it.

The updater stages changed files in the private home, verifies their hashes and checks the running Garden before pausing it. Identical files need no restart. During an update the owner drains and the watcher stops. The updater takes the owner lease, replaces the changed programs and verifies a healthy owner with the same workspace and generation. It leaves the database, grants, credentials and sign-in settings in place. Reopen the Garden after a restart to get a fresh link.

If a replacement or startup fails, the updater attempts to restore the previous programs and restart them. A private `rollback-tray-*` folder holds the replaced files. After a power loss or an unconfirmed recovery, use the [maintenance steps](#maintenance-and-rollback) and the matching folder to restore the executables. Restore `mother.exe` under `bin` and the helpers under `native-runtime`. Never restore the contents of `incoming` over the previous build.

## Controls

Use the installed executable for the following commands. Sign-in settings and the running watcher are independent.

| Command | Effect |
| --- | --- |
| `mother garden startup` | Report whether a matching Windows sign-in entry is registered. |
| `mother garden startup disable` | Remove the recognized entry and remember the opt-out. |
| `mother garden startup enable` | Restore sign-in for the installed Garden after its first managed open. |
| `mother garden recovery` | Show the watcher lock, persistent pause and last observation. |
| `mother garden recovery pause` | Wait for acknowledgment. Suppress restarts across opens and sign-ins. |
| `mother garden recovery pause-owner` | Pause recovery and gracefully stop this managed owner, as in the tray. |
| `mother garden recovery resume` | Clear the pause and start the watcher if needed. |
| `mother garden recovery stop` | Exit the watcher only. A later managed open or sign-in can start it again. |

The watcher checks about every three seconds. Repeated failures back off from six seconds to five minutes. The private `garden-owner.json` records the service identity and recall policy path. A missing required policy blocks recovery. Recovery cannot type a passphrase, so an [encrypted Garden](garden-encryption.md#start-the-service) restarts only if `MOTHER_PASSPHRASE_FILE` is set for the watcher. Inspect `supervisor-status.json` and the rotating `supervisor.log` under `native-runtime` for errors.

## Frozen owners

Both Windows launchers enable freeze recovery for managed owners. The owner's request loop sends a one-byte progress signal over a local, one-way Windows pipe about once a second. The signal contains no credentials or record contents. In `mother garden recovery status`, look for `last.status.watchdog` to become `healthy` after startup. An older owner without the signal retains crash recovery. Upgrade the owner and its launcher together to enable freeze recovery.

| Observed condition | Action |
| --- | --- |
| A managed owner exits | Start a replacement after confirming the old owner is gone. |
| The verified owner stops sending signals | Wait for 90 seconds of continuous silence before stopping it. Detection, process exit and relaunch take additional time. |
| All request workers are occupied and no request finishes | Allow five minutes. A completion or free worker clears the timer. |
| Identity changes, a probe fails or the watcher loses its connection | Discard the timer. A missing or broken pipe by itself never authorizes a forced stop. |

After about 12 seconds without progress, the watcher reports `waiting-for-progress`. Maintenance pauses and long gaps between checks reset the timer. Before forcing an exit, the watcher rechecks the signal, the Windows process behind the pipe, the executable, launch files and maintenance controls. It records `frozen-owner-stopped` on success. The usual restart checks then apply. A forced exit can interrupt a request. Use its original operation ID to check the receipt before retrying it.

After a real sign-in, check recovery status and verify an authorized read through each host. Sleep, sign-out, lost connectivity, an expired grant or a stopped watcher can still interrupt service. The watcher never replays writes.

## Optional ChatGPT recovery

The watcher can reconnect a stopped, registered tunnel. It can cache healthy status for up to a minute while the PID matches. A network outage or an unresponsive third-party tunnel client never authorizes a forced process stop.

Start with a [working cloud connection](chatgpt.md#recover-an-existing-cloud-connection) for the same Windows account. The following files belong in the private home. Never commit them or paste a runtime key into a command, profile or settings file.

```text
clients\chatgpt.private.json
tools\tunnel-client\<version>\tunnel-client.exe
connections\<alias>\profiles\<alias>.yaml
native-runtime\supervisor.json
native-runtime\mother-chatgpt-runtime-key.dpapi
```

1. Verify the owner-issued ChatGPT service credential and the existing tunnel client's registration. The client must support `runtimes status <alias> --json` and `runtimes connect`. Use the installed client's three-part numeric version and the registered alias, tunnel ID and organization ID. The alias and IDs may contain ASCII letters, digits, underscores and hyphens.
2. Review the existing profile before pinning it. The supported `.yaml` file contains **JSON**. Its control plane uses the registered tunnel ID, `https://api.openai.com`, URL path `/` and `env:MOTHER_TUNNEL_RUNTIME_KEY`. Health listens on `127.0.0.1:0` and automatic browser opening is off. The single `main` command must match `"<home>/bin/mother.exe" mcp --config "<home>/clients/chatgpt.private.json"` with absolute paths and forward slashes. Quote both paths when either contains spaces.
3. Copy [the synthetic example](../crates/windows-supervisor/supervisor.example.json) to the private `native-runtime\supervisor.json` and replace the example values. Save as UTF-8 without a BOM. Set `profile_sha256` to the lowercase SHA-256 of the exact reviewed file. Leave `local_channel` null unless you already use a second loopback channel in the form `channel=extra,url=http://127.0.0.1:1234/mcp`.

```powershell
$profilePath = Read-Host 'Absolute path to the reviewed profile'
(Get-FileHash -LiteralPath $profilePath -Algorithm SHA256).Hash.ToLowerInvariant()
```

4. Reuse the existing Windows user-protected runtime key. If you need to save it for the first time, run the following once as the account that will supervise the tunnel. It prompts without echo and refuses to overwrite an existing file. The helper expects the hex-encoded Windows DPAPI representation of the UTF-16 key.

```powershell
$runtime = Join-Path $env:LOCALAPPDATA 'MOTHER\native-runtime'
$keyFile = Join-Path $runtime 'mother-chatgpt-runtime-key.dpapi'
Read-Host 'Existing runtime key' -AsSecureString |
    ConvertFrom-SecureString |
    Out-File -LiteralPath $keyFile -Encoding ascii -NoClobber
```

The watcher supplies the key to the tunnel client through its child environment only when reconnecting. It checks the pinned profile, probes the local MCP bridge with `initialize` and rechecks that the registered runtime is stopped before decrypting the key. A changed profile requires another review. Never update the pin just to suppress a failure.

## Existing standalone installations

The standalone `mother-supervisor.exe` and `owner-start.exe` remain available for installations that already use them. Build both and the tray with `cargo build --release --locked -p mother-supervisor --bins`. The standalone launcher uses `garden service --explore --viewer` and expects both helpers under `native-runtime`. Place `mother-tray.exe` beside them and keep `mother.exe` in `bin`. It uses the same watcher lock and maintenance pause as the built-in version. Keep a single startup manager.

The standalone [recovery menu](../crates/windows-supervisor/Recovery.cmd) belongs beside those helpers. Copy this guide there as `RECOVERY.md`. Its combined status check expects both a local owner and a configured tunnel. With owner-only recovery, use the watcher's `status` command. The standalone `start`, `pause`, `resume`, `stop` and `preflight` commands remain available. Keep the standalone launcher if you need its viewer settings.

## Maintenance and rollback

1. Run `mother garden recovery pause` and wait for acknowledgment before deliberately stopping a service. For a standalone installation, use its recovery menu or `mother-supervisor.exe pause`.
2. Stop the watcher before replacing its executable. Stop the owner separately for [upgrades or database administration](garden-service.md#upgrade-an-existing-owner-and-verify-recall). Keep the previous executable and launch settings available.
3. Start the upgraded owner with the same settings. Resume recovery with the launcher that manages it. Check the host connections and workspace identity.

To leave automatic startup and recovery off, disable sign-in, pause recovery and stop the watcher. Remove a manually created Startup shortcut separately if you added one. Keep the existing store, generation, grants, private settings and registration intact. Resolve a missing file or changed policy before resuming.
