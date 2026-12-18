# .env switch (§6.12) rulings and review

Each ruling: what was decided — why — what it costs if wrong.

## Rulings

- The kept values live in `env-backups\<site>.json` in the data folder — never in the project, so never in git — a lost data folder loses Restore (the `.env` itself still works).
- The line that counts is the last real `KEY=` line, as Laravel's dotenv reads it (a later line overrides an earlier one) — editing the first would leave the old value in force — none.
- Mail keys change only with `MAIL_MAILER=smtp`, and login/TLS keys become `null` — Mailpit has no login or TLS, and Symfony Mailer fails on AUTH it isn't offered — a project that sends real mail through `smtp` stops doing so while the switch is on (that is the point).
- An on site restarts (off, then on) after the switch — Vite, the queue and the services read `.env` at start — a running share ends.
- Laravel's config cache is reported, not cleared — `config:clear` is the project's own command — the owner runs it by hand.

## Fixed after the whole-branch review (fresh Opus reviewer)

- Important: removing a site whose `.env` could not be put back (not UTF-8, locked) still removed it silently, and a later site of the same name overwrote the kept values. Remove now asks `check_restore` first and refuses with a reason; `switch_on` moves a stale kept file aside — a_remove_that_cannot_put_the_env_back_is_refused, a_kept_file_for_an_old_folder_is_moved_aside_not_overwritten.
- Switching on with nothing to change turned the switch on and restarted the site — now refused — nothing_to_change_does_not_turn_the_switch_on.
- A `.env` that is a link became a plain file — now refused — a_linked_env_is_left_alone.
- The temp copy `.env.locadev-tmp` next to `.env` isn't in Laravel's `.gitignore` — now written in `storage\logs` when it exists — the_temp_file_goes_where_laravel_ignores_it.
- Per-key restore added a final newline the original didn't have — removed again — per_key_restore_keeps_a_missing_final_newline.
- Switching to the state it is already in restarted the site — now does nothing — switching_to_the_state_it_is_in_restarts_nothing.
- The error toast said ".env was not changed" when only the restart failed — now "Switching on didn't finish" with the reason.

The reviewer reproduced each of these with a probe against the old code; the new tests did not exist before.

## Deferred

- Multi-line quoted values (`CERT="…\nDB_HOST=…\n…"`): a `KEY=` line inside the quotes is read and edited as a real line (in `env.rs` too). The exact restore puts it back. Rare; fix both readers together if it ever matters.

## Checked in the real app (Linux, Xvfb)

- A Sail-style `.env` (CRLF): the card lists `APP_URL`, `DB_HOST`, `MAIL_HOST` with old → new values; the "DB_HOST is mysql" note shows.
- Switch on: exactly those three lines change, CRLF kept, `env-backups/shop.json` written; the note is gone and MariaDB is listed as needed.
- `STRIPE_KEY` added and `MAIL_HOST` changed by hand, then switch off: the file is the original plus those two edits, byte for byte; the toast names `MAIL_HOST`; the kept file is gone.
- Not checked here: the restart of an on site against real MariaDB (no MariaDB in this setup; covered by the Fake test).
