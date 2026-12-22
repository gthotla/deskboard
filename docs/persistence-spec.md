# Persistence Specification

## Location

```text
%APPDATA%\DeskBoard\board.json
```

Create `%APPDATA%\DeskBoard` if absent. Do not write to the executable directory.

## Load

At startup:

1. Resolve the AppData path.
2. Read `board.json`.
3. Deserialize with tolerant defaults.
4. Validate model invariants.
5. If missing, use a default sample board.
6. If damaged, copy it to `board.corrupt-<time>.json`, then restore the newest good backup (or the sample board if there is none) and tell the user.
7. If it cannot be read (for example, locked by another program), retry briefly, then ask the user to retry or exit. Never overwrite it.

Core and Pro share this file, so a single-instance mutex allows only one of them to run at a time.

The reload tray command repeats this process only after prompting or clearly discarding unsaved in-memory changes according to the current session policy. Default policy: reload replaces in-memory state and redraws.

## Save debounce

Any persistent mutation schedules a save approximately 500 ms in the future. New mutations reset the deadline. The main message loop owns the debounce timer.

Save triggers:

- Debounce deadline.
- Before normal shutdown.
- Before reload if the current session has unsaved changes and the chosen policy requires preservation.

Mouse movement during a drag must not cause file writes. The final position is saved on release.

## Atomic write

1. Serialize a complete snapshot.
2. Write to `board.json.tmp` in the same directory.
3. Flush and close the temporary file.
4. Replace/rename the destination atomically using Windows file APIs where available.
5. Leave the old destination intact if any step fails.

Never truncate the only valid board file before the replacement is ready.

## Backups

Each successful save also updates `%APPDATA%\DeskBoard\backups\`:

- `recent-<UTC time>.json`: the last 5 distinct saves.
- `daily-<date>.json`: the last save of each day, for the last 7 days the app was used.

A failed backup does not fail the save. Backups contain full board content, including recently deleted items.

## Error handling

- Save errors are reported through a non-blocking diagnostic/tray notification.
- The app remains usable after a failed save.
- Do not repeatedly retry in a tight loop.
- A failed save stays pending and is retried after 5 seconds, or sooner after another mutation.
- If the final save on exit fails, tell the user.

