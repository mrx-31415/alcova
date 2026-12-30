# Back up and restore Alcova while stopped

Use the directory passed to `--data` or `ALCOVA_DATA` (default `data/v1`, relative to the server's working directory). Keep the Alcova version used for the backup. Start the restore with that version before upgrading. Startup can migrate the database and keep a pre-migration SQLite copy.

| Path | What to keep |
| --- | --- |
| `DATA/alcova.db` | Library and relative file records, accounts and access, sign-in state, password and token hashes, personal settings, moments, history and jobs. Keep any accompanying `alcova.db-wal` and `alcova.db-shm` together with the database in the stopped copy. |
| `DATA/config.toml` | Server and work settings, listen address, other host names and the optional `stash_generated` path, and folders for files kept outside `DATA`. |
| `DATA/secrets.toml` | Metadata-service keys, if configured. Preserve private permissions. Treat the whole backup as private, including the database and any `DATA/archive/` Stash imports or pre-migration database copies. Keep import archives for reference or recovery. |
| `DATA/workers.toml` | Commands that wake worker machines, and the folders they share, if you made it. |
| `DATA/pictures/` | Original saved artwork. Keep it with the database. A picture's hash in SQLite does not contain its bytes. While Stash is connected, its covers and photos may be shown from Stash's own folder and are not in here: back that folder up too, or turn on **Keep copies in Alcova** when copying. |
| `DATA/visual/` | Vectors plugins made of videos. They can be made again, which can take days for a large library. Keep them together with the database: at start-up Alcova forgets those that are missing from here. |
| `DATA/cache/` | Include it in a full copy for a faster recovery. Resized art can be regenerated from `pictures/`. Previews, sprites and moment derivatives depend on available source video and generation settings. Lookup images can require the original service. |
| Folders chosen under Settings, Storage | `pictures/`, `visual/`, `cache/` and `archive/` may be on another disk, as `[folders]` in `config.toml` says. Back them up like the rows above, with the hidden file `.alcova` in the chosen folder: without it Alcova takes the folder for a disk that is off. |
| Paths outside `DATA` | Back up media and any Stash-generated files separately. The restored database still uses its recorded library roots, and `config.toml` still names the Stash-generated folder. Check paths, mounts and read permissions before starting. On a rehearsal, use synthetic paths only. |

See the [SQLite open and snapshot code](../server/src/db.rs), [config loading](../server/src/config.rs), [service key storage](../server/src/services.rs), [picture storage](../server/src/pictures.rs) and [startup](../server/src/serve.rs).

## Capture a stopped backup

Stop Alcova normally, disable any supervisor restart during the copy, and wait for its process and active work to exit. Keep all other writers out of `DATA` until the archive finishes. Record the version, expected library roots and counts you will use to verify the restore. On GNU/Linux, set `source_data` to the actual data directory and `backup_parent` to a private backup location outside it. Use absolute paths for both. Run the following in a subshell so an error aborts the procedure.

```sh
(
    set -eu
    umask 077
    backup=$(mktemp -d "$backup_parent/alcova-backup.XXXXXXXX")
    cd "$backup"
    test -s "$source_data/alcova.db"
    test -s "$source_data/config.toml"
    tar -C "$source_data" -cpf alcova-data.tar .
    sha256sum alcova-data.tar > alcova-data.tar.sha256
    pwd
)
```

Save the archive and checksum together in protected storage. Keep the original data directory untouched as a rollback target. After the archive finishes you can restart the original for normal use. For a live cutover, keep it stopped from the final capture through acceptance so the restored copy includes every write.

## Restore to a new directory

Set `backup` to the directory printed above. Set `restore_parent` to an absolute path for a private directory with enough space. Use an account that can keep the restored files private and give the Alcova service account access. Check the checksum and required files before starting the server. With SQLite's CLI installed:

```sh
(
    set -eu
    umask 077
    cd "$backup"
    sha256sum -c alcova-data.tar.sha256
    restore=$(mktemp -d "$restore_parent/alcova-restore.XXXXXXXX")
    tar -C "$restore" -xpf alcova-data.tar
    test -s "$restore/alcova.db"
    test -s "$restore/config.toml"
    test "$(sqlite3 -readonly "$restore/alcova.db" 'PRAGMA integrity_check;')" = ok
    foreign_key_errors=$(sqlite3 -readonly "$restore/alcova.db" 'PRAGMA foreign_key_check;')
    test -z "$foreign_key_errors"
    printf '%s\n' "$restore"
)
```

Set `restore` to the printed path. Check restored permissions, expected original artwork, and whether the credential file is present if the backup should have one. Compare database counts with your record. A clean integrity check only covers the SQLite database. It cannot detect missing artwork, keys or external files. For an isolated fixture rehearsal, use a distinct loopback port and a fresh browser session. Keep `link_icons` off, and pause work and scheduled scans on the fixture.

```sh
alcova --data "$restore" serve --listen 127.0.0.1:8652
```

For a previously configured install, `GET /api/v1/status` should report `needs_setup: false`. Try a wrong password, then sign in as an existing administrator and as a restricted member. Verify expected library counts and denials, server settings and a changed personal setting, a known cover, a moment and personal history. Compare the cover with the original and try playing a known available file if testing media access.

If any check fails, stop the candidate and keep its directory for diagnosis. Restart the original using its original version, data directory and listener if it was stopped. Repeat from the protected archive in a fresh directory. If accepting a candidate, stop its loopback instance before switching the service to its data directory. Keep the original directory through acceptance. Once users can write to the restored instance, switching back can lose those writes. Keep the candidate and reconcile any writes before switching back.

## Fixture rehearsal

From the repository root, with the [development prerequisites](development.md#commands) installed and a built binary:

```sh
rehearsal=$(mktemp -d)
alcova="$PWD/target/debug/alcova"
python3 server/fixtures/library.py "$alcova" "$rehearsal/library"
"$alcova" --data "$rehearsal/library/data" serve --listen 127.0.0.1:8650
```

Open the setup link printed by the server, create Robin with the synthetic password `made-up password`, and turn on SFW. Record a play of scene 1 and set automatic checking to Never. Stop Alcova, then create a reader without library access in the disposable fixture:

```sh
test -f "$rehearsal/library/made-up" &&
sqlite3 "$rehearsal/library/data/alcova.db" <<'SQL'
.bail on
BEGIN;
INSERT INTO people(name,password,role,can_edit,created_at)
  SELECT 'Reader',password,'member',0,0 FROM people WHERE name='Robin';
UPDATE libraries SET everyone=0 WHERE name='Main';
INSERT INTO library_people(library_id,person_id)
  SELECT libraries.id, people.id FROM libraries, people
  WHERE libraries.name='Main' AND people.name='Robin';
COMMIT;
SQL
```

Reader uses Robin's synthetic password. Restart the fixture to record a cover image and the image for moment 41, which comes from the fixture's external Stash-generated folder. Stop it and use the backup and fresh-directory restore above with the fixture's `data` directory as `source_data`. The external video and Stash paths still point into the same disposable fixture.

In the Linux rehearsal, both databases held 2 people, 1 library, 1 library grant, 150 scenes, 18 picture records, 150 markers, 6 history rows and 1 progress row. Robin saw 150 scenes, 150 moments and six history entries. A wrong password returned 401. Reader could sign in, saw zero scenes and moments and received 404 for scene 1, moment 41 and the known cover. Robin's SFW setting and the server's Never setting persisted. After removing the candidate's disposable `cache/` before startup, the regenerated cover and the external moment image matched the original responses byte for byte.

In a third, disposable copy, removing `alcova.db` made the required-file check fail before startup. A separate boot of that failed copy confirmed why the check matters: Alcova created an empty database and reported that setup was needed. The source remained available as a rollback target. The rehearsal covered Linux and the API. It did not exercise browser playback, service-key use, an upgrade, a live service switch, or recovery of external media.

## Gaps before a backup or restore API

A SQLite snapshot, including the pre-migration copy, has no filesystem or external mount inventory. Current startup can also create missing database and config files, so process readiness cannot validate a restore. A future backup format needs a versioned manifest of required and optional files, integrity checks for artwork and secrets, and a way to report missing or moved external mounts. A restore needs validation before startup, explicit handling of credentials and a separate staging directory with a rollback path. The current version has no restore endpoint.
