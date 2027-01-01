# Encrypted Garden

A Garden database can be encrypted under a passphrase you choose. Every page is encrypted before it reaches the disk, including memories, history, attachments, search vectors and grants. Full backups of an encrypted Garden are encrypted too. Encryption is optional, and existing unencrypted databases keep working.

You enter the passphrase once, when the owner service starts. It stays unlocked until the service stops. Connected assistants never need the passphrase.

## What it protects

| Someone has | Protected |
| --- | --- |
| A stolen or discarded disk | Yes |
| A copied database file, disk snapshot or encrypted backup | Yes |
| Changed, moved or swapped pages in the file | They are detected and refused |
| An older complete copy put back in place of the current file | No. It opens as the older Garden |
| Control of the computer while the Garden is unlocked | No. The key is in memory, and the running service answers anyone holding a client credential |
| Access to the AI service you connect | No. It sees the memories it retrieves |

The file size and the time of each write stay visible. Encryption is only as strong as the passphrase, so use several unrelated words.

**If you lose both the passphrase and the recovery code, nobody can recover the Garden.**

## Create an encrypted Garden

```powershell
mother garden init --db "C:\private-data\mother\garden.redb" --encrypt
```

Enter a passphrase of at least 12 characters twice. The command then shows a recovery code once. Write it down and keep it away from the computer. To save it to a new file instead, add `--recovery-out <path>`, then move that file somewhere safe.

The recovery code works anywhere the passphrase does.

## Encrypt an existing Garden

This writes a new encrypted file, compares every byte with the original and opens the result. The workspace, generation, grants and client connections stay the same. The original is only read.

1. Stop the owner service. On Windows, [pause recovery](windows-supervisor.md) first.
2. Create the encrypted copy.

   ```powershell
   mother garden encrypt --db "C:\private-data\mother\garden.redb" --out "C:\private-data\mother\garden.encrypted.redb"
   ```

3. Rename the original to `garden.unencrypted.redb`, then rename the copy to `garden.redb`. Keep the name and folder that the service already uses.
4. Start the service, enter the passphrase and check a known memory from a connected assistant.
5. Back up the encrypted Garden and [verify the backup](garden-backups.md).

The original file and every older backup are still readable. Once you have verified the new Garden and its backup, decide what to do with them. Deleting a file does not reliably erase it from an SSD, so full-disk encryption such as BitLocker or LUKS is still worthwhile.

## Start the service

Run the usual [service command](garden-service.md#provision-and-start) from a terminal. It asks for the passphrase before it starts.

A service started in the background cannot ask. It stops with `This Garden is encrypted and locked` unless `MOTHER_PASSPHRASE_FILE` names a file containing the passphrase. On Unix only your account may have access to that file. Keep it in memory-backed storage such as `/run`, or use a systemd credential. A passphrase file on the same disk as the database undoes the protection against a stolen disk.

`mother garden open`, automatic Windows recovery and sign-in start the owner in the background. They cannot unlock an encrypted Garden without `MOTHER_PASSPHRASE_FILE` in their environment.

## Change the passphrase

Stop the service, then run:

```powershell
mother garden passphrase --db "C:\private-data\mother\garden.redb"
```

Enter the current passphrase or recovery code, then the new passphrase twice. Add `--new-recovery` to replace the recovery code as well.

This changes what unlocks the key. It does not change the key, so earlier copies and backups still open with the passphrase they had. If someone learned the passphrase and also has a copy of the file, changing it does not protect that copy.

For scripts, `MOTHER_PASSPHRASE_FILE` supplies the current secret and `MOTHER_NEW_PASSPHRASE_FILE` the new one.

## Back up and restore

`mother garden backup` encrypts the bundle when the Garden is encrypted. `verify` and `restore` ask for the passphrase or recovery code, and the restored database is encrypted with the same ones. To write readable files instead, add `--unencrypted`.

Other exports, such as `export-v1`, captured files and exported media, are always readable. Client credential files hold their own tokens and are not encrypted by this feature.

## Format

The database keeps its redb format above an encrypting storage layer.

- **Key:** a random 256-bit key, stored only in wrapped form. Argon2id (64 MiB, 3 passes, 4 lanes) derives one wrapping key from the passphrase and another from the recovery code. Two copies of this envelope start the file, and each change replaces them one at a time.
- **Pages:** XChaCha20-Poly1305 with a fresh random nonce from the operating system for every page write. Each page is bound to its position and to a key derived for that file, so pages cannot be moved within a file or between files. Encryption adds about 1% to the file size.
- **Crash safety:** redb rewrites only its header page in place. That page alternates between two slots, and a slot is reused only after the other is known to be on disk. After an unclean stop, redb checks its own checksums as it opens the file. During that check a torn page reads as empty, so redb rejects it and returns to the last complete commit. A cleanly closed file, or one that has finished opening, treats a page that fails authentication as an error.
- **Backups:** each file in a bundle is encrypted separately with a key derived for that bundle. `encryption.json` holds the wrapped key and contains nothing that unlocks it.

The [storage tests](../src/garden/sealed_tests.rs) replay simulated power cuts at random points, with lost, reordered and torn writes and a second cut during recovery. They run the same cuts against plain redb to check that the simulation is fair. They are not evidence about a particular disk's behavior in a physical power loss.
