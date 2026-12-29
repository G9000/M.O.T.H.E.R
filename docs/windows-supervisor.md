# Windows automatic recovery

The optional `mother-supervisor` package watches one **existing** Garden owner in the signed-in user's session. It can also reconnect an existing ChatGPT tunnel. It never provisions a Garden, changes a grant, registers a tunnel, installs startup entries or terminates a running service. Building `mother` alone leaves this feature off.

## Before enabling recovery

Use a dedicated [owner-private home](garden-service.md#build-and-private-paths) on a local drive outside the checkout. Protect the entire tree, including executables, configuration, logs and their parent directories. The example below uses `%LOCALAPPDATA%\MOTHER`. The helpers derive the home from their own location. Do not put the helpers in a shared or user-writable search path.

```text
MOTHER\
  bin\mother.exe
  garden.redb
  native-runtime\
    service.json
    mother-supervisor.exe
    owner-start.exe
    Recovery.cmd
    RECOVERY.md
```

This launcher uses `garden service --db <home>\garden.redb --endpoint <home>\native-runtime\service.json --explore --viewer`. Opt in only if you want **both** the loopback Garden reader and the database viewer. Check that your owner works with these paths and flags first. Keep credentials, the store and any recovery journal in place. Use only one startup manager for these processes.

## Build and stage

From the repository root on Windows, build the helpers and run the isolated tests.

```powershell
cargo test --locked -p mother-supervisor
cargo build --release --locked -p mother-supervisor --bins
```

For a first install, copy the files into the existing private runtime directory. For upgrades, follow the maintenance steps below first. Adjust the build path if using a custom Cargo target directory.

```powershell
$runtime = Join-Path $env:LOCALAPPDATA 'MOTHER\native-runtime'
Copy-Item -LiteralPath 'target\release\mother-supervisor.exe','target\release\owner-start.exe','crates\windows-supervisor\Recovery.cmd' -Destination $runtime
Copy-Item -LiteralPath 'docs\windows-supervisor.md' -Destination (Join-Path $runtime 'RECOVERY.md')
```

For **owner-only** recovery, leave out the tunnel files and start the supervisor. The owner can recover independently. The combined check in the menu will report incomplete tunnel setup.

## Optional ChatGPT recovery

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
$keyFile = Join-Path $runtime 'mother-chatgpt-runtime-key.dpapi'
Read-Host 'Existing runtime key' -AsSecureString |
    ConvertFrom-SecureString |
    Out-File -LiteralPath $keyFile -Encoding ascii -NoClobber
```

The helper supplies the key to the tunnel client through its child environment only when reconnecting. It checks the pinned profile, probes the local MCP bridge with `initialize` and rechecks that the registered runtime is stopped before decrypting the key. A changed profile requires another review. Never update the pin just to suppress a failure.

## Operate and verify

Double-click `Recovery.cmd` to check, pause or resume. From a terminal in the private `native-runtime` folder, use the following commands.

| Command | Effect |
| --- | --- |
| `.\mother-supervisor.exe start` | Start one independent watcher. Preserve a maintenance pause. |
| `.\mother-supervisor.exe status` | Report the watcher lock, persistent pause and last observation. |
| `.\mother-supervisor.exe preflight` | Validate the tunnel setup, probe the bridge and report current owner and client observations. |
| `.\Recovery.cmd status` | Show the combined local check and return failure if either service is unready. |
| `.\mother-supervisor.exe pause` | Wait for acknowledgment. Keep services running and suppress restarts across sign-ins. |
| `.\mother-supervisor.exe resume` | Clear the pause and start the watcher if needed. |
| `.\mother-supervisor.exe stop` | Exit the watcher only. A later startup can launch it again. |

For automatic sign-in, create **one** shortcut in your own Windows Startup folder (`shell:startup`) targeting the absolute path of `mother-supervisor.exe` with the argument `start`. Keep the old startup instructions for rollback and disable duplicate launchers. Use the signed-in desktop for this step. A terminal or build job that terminates its children can prevent independent launch. The `foreground` mode is for scoped testing.

The watcher checks about every three seconds. Repeated failures back off from six seconds to five minutes. A healthy tunnel status can be cached for up to a minute while its PID still matches. An ambiguous or reconnecting process is left alone. Inspect `supervisor-status.json` and the rotating `supervisor.log` for observations. Treat the owner output logs as private.

After sign-in, check the menu, then verify an authorized read through each actual host. A local check cannot prove remote access. Sleep, sign-out, lost connectivity, an expired grant or a stopped watcher can still interrupt service. The supervisor never replays an interrupted write. Reconcile the original operation ID before trying again.

## Maintenance and rollback

Pause and wait for acknowledgment **before** stopping either service or performing [owner maintenance](garden-service.md#upgrade-an-existing-owner-and-verify-recall). Stop the watcher too before replacing a helper. Keep the previous executables. Verify the owner and profile after the upgrade, then resume and check the hosts.

To roll back, remove only the startup shortcut you added, pause and stop the watcher, and restore your prior startup method. Keep the existing store, generation, grants, credentials and registration. If the launcher reports missing files or rejects a profile, correct the installation instead of initializing another workspace.
