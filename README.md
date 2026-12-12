# SaliksikHub

SaliksikHub is a self-hosted, multi-journal research publishing platform. It
uses Laravel for Rust, Inertia 3, React, TypeScript, Tailwind CSS, and shadcn/ui.
The app is based on the [shadcn Rust React starter](https://github.com/shadcn/laravel-starter-kits/tree/main/rust-react).

## What runs today

- First-run setup for a platform administrator, institution, and journal
- Account registration, verification, password recovery, and two-factor sign-in
- Journal websites with articles, issues, archives, search, announcements, CMS
  pages, navigation, branding, and structured article metadata
- Submission, screening, peer review, revisions, editorial decisions,
  copyediting, proof approval, versioned PDF galleys, correction drafts,
  scheduled releases, and public retraction notices
- Administration for institutions, journals, issues, and journal memberships

Additional galley formats, DOI registration, indexing exports, usage reports,
payments, subscriptions, and the production data transfer remain part of the
migration.

## Run locally

Use Rust 1.99 and a Node.js version supported by `package.json`. The example
configuration uses SQLite, local file storage, and a mail log.

```bash
npm ci
npm run build
if [ ! -f .env ]; then
    cp .env.example .env
    cargo run -- key:generate
fi
cargo run -- migrate
cargo run -- serve --host 127.0.0.1 --port 3000
```

Open [first-run setup](http://127.0.0.1:3000/install) to create the initial
administrator and journal. With the database queue, run `cargo run -- queue:work`
in another terminal to process verification and reset emails.

Run `cargo run -- schedule:work` in development to release scheduled versions.
In a self-hosted deployment, run `./saliksikhub schedule:run` every minute from
the deployed app directory. Release dates use UTC. The next run processes
overdue releases after downtime. [Laravel for Rust scheduler](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/scheduling.md)

## Develop and verify

Laravel for Rust is locked to 0.3.0 in `Cargo.lock`. Use the corresponding
framework documentation for routing, policies, validation, Inertia, storage,
database migrations, and tests. Run
`sh .agents/skills/writing-laravel-rust-apps/scripts/docs-path.sh` to locate the
bundled guides. [Laravel for Rust 0.3.0 documentation](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/)

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
npm run types:check
npm run check
npm run build
```

## Authentication

SaliksikHub uses Laravel for Rust's session guard and `model::Users<User>`,
`Passwords<User>` for reset links, and `EmailVerification<User>` for signed
verification links. Account routes run in the framework's web middleware group.
SaliksikHub adds its authenticator challenge between `Auth::validate` and
`Auth::login`. [Authentication](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/authentication.md) · [Password reset](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/passwords.md) · [Email verification](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/verification.md)

## Transfer legacy data

The importer reads a consistent legacy SQLite snapshot and the matching file
backup. It preserves record IDs and bcrypt passwords for ported features,
checks foreign keys and file references, and reports data that still needs a
migration. It transfers publication history and keeps historical metadata and
access status. The legacy manuscript PDF is assigned to its active publication
when the version has no separate file. Python 3.10 or newer is required for the
importer.

Create a fresh SQLite template with the Rust migrations and run the rehearsal:

```bash
migration_dir=$(mktemp -d)
DATABASE_URL="sqlite://$migration_dir/template.sqlite?mode=rwc" cargo run -- migrate
python3 database/import_legacy.py \
    --source /path/to/legacy.sqlite \
    --template "$migration_dir/template.sqlite" \
    --storage /path/to/legacy/storage/app
```

Pass `--objects /path/to/object-storage-backup` for uploads from an object store.
The directory should mirror its object keys. Pass `--timezone` with the legacy
app's `APP_TIMEZONE` if it differs from UTC.

To preserve confirmed two-factor setups from a Fortify snapshot during the
offline transfer, build the Rust binary and pass
`--fortify-converter target/debug/saliksikhub`. Set
`SALIKSIKHUB_LEGACY_APP_KEY` to the PHP encryption key and `APP_KEY` to the key the
destination Rust app will use. For a PHP cipher other than AES-256-CBC, set
`SALIKSIKHUB_LEGACY_CIPHER` as well. The converter re-encrypts authenticator
keys and unused recovery codes. The report counts unconfirmed setups so those
users can start setup again.

Add `--output "$migration_dir/bundle"` to keep the verified copy. Its database
and files are under `storage/app` and its report is in `report.json`. Keep the
bundle private because it contains account hashes and private uploads.

Run the importer tests with `cargo build --locked` followed by
`python3 -B -m unittest discover -s tests -p test_legacy_import.py`.

## License

SaliksikHub and its starter kit are distributed under the MIT License. See
[the project license](LICENSE) and [the starter kit license](LICENSE.md).
