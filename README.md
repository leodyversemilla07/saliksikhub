# SaliksikHub

**SaliksikHub** (from the Filipino word _"saliksik"_, meaning _research_) is an open-source, self-hosted academic journal management platform. Designed as a modern alternative to OJS, it supports multiple journals within a single installation with a full plugin system, theme system, and guided setup wizard.

## Features

- **Multi-journal** – Manage unlimited journals under one or more institutions from a single install
- **Full workflow** – Submission → Peer Review → Editorial Decision → Copyediting → Publication
- **Plugin system** – Extend functionality with installable plugins; enable per-journal
- **Theme system** – Per-journal color, typography, and branding via the admin UI
- **Installation wizard** – Guided first-run setup for admin account, institution, and journal
- **Role-based access** – Super Admin, Managing Editor, Editor-in-Chief, Associate Editor, Language Editor, Reviewer, Author
- **CMS** – Per-journal pages, sections, and navigation menus
- **Announcements** – Journal-scoped announcements with public display
- **Platform settings** – Centralized site-wide configuration for super admins
- **Open source** – MIT licensed, self-hosted, no vendor lock-in

## Tech Stack

| Layer    | Technology                                         |
| -------- | -------------------------------------------------- |
| Backend  | Laravel 12, PHP 8.4                                |
| Frontend | React 19, TypeScript, Inertia.js v2                |
| Styling  | Tailwind CSS v4, shadcn/ui                         |
| Auth     | Laravel Fortify, Spatie Permission                 |
| Storage  | S3-compatible (DigitalOcean Spaces, AWS S3, MinIO) |
| Testing  | Pest v4                                            |

## Laravel for Rust migration

The migration branch keeps the Rust application under `rust/`, based on shadcn's
[`rust-react` starter](https://github.com/shadcn/laravel-starter-kits/tree/main/rust-react).
It runs with its own database so it can be tested alongside the PHP application.

The Rust app uses Laravel for Rust 0.2.0 as locked in `rust/Cargo.lock`. Use the
bundled documentation for routing, policies, validation, Inertia, storage,
database migrations, and tests. From `rust/`, run
`sh .agents/skills/writing-laravel-rust-apps/scripts/docs-path.sh` to locate it.
[Laravel for Rust 0.2.0 documentation](https://docs.rs/crate/laravel-rust/0.2.0/source/docs/)

The current Rust build includes first-run setup, account registration and email
verification, the public journal catalog, and the manuscript workflow from
submission through peer review, revisions, editorial decisions, proof approval,
and publication. Published articles include structured metadata, and
`/sitemap.xml` lists public pages for each journal's host. Signed-in users can
manage their profiles, passwords, and workflow notifications. The administration
screens cover institutions, journals, issues, announcements, CMS pages and
sections, navigation menus, journal themes and branding, and member roles.
Accounts can set up two-factor sign-in from their profile using an authenticator
app and one-time recovery codes. Publication versions and galleys, DOI
registration, indexing exports, usage reports, payments, subscriptions, and the
production database and upload transfer are still pending.

Use Rust 1.99 and a Node.js version supported by `rust/package.json`:

```bash
cd rust
npm ci
npm run build
if [ ! -f .env ]; then
    cp .env.example .env
    cargo run -- key:generate
fi
cargo run -- migrate
cargo run -- serve --host 127.0.0.1 --port 3000
```

Open `http://127.0.0.1:3000/install` for first-run setup. The example configuration
uses SQLite and logs outgoing mail. While using the default database queue, run
`cargo run -- queue:work` in a second terminal to process verification and reset
emails. Check changes with `cargo fmt --check`,
`cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`,
`npm run types:check`, `npm run check`, and `npm run build`.

### Rehearse a legacy data transfer

The SQLite importer takes a consistent PHP database snapshot and the matching
file backup. It preserves record IDs and bcrypt passwords for the features
already ported to Rust. It checks foreign keys and referenced files, and reports
legacy tables and fields that still need a migration.

From `rust/`, create an empty database with the Rust migrations and run the
rehearsal with Python 3.10 or newer:

```bash
migration_dir=$(mktemp -d)
DATABASE_URL="sqlite://$migration_dir/template.sqlite?mode=rwc" cargo run -- migrate
python3 database/import_legacy.py \
    --source /path/to/legacy.sqlite \
    --template "$migration_dir/template.sqlite" \
    --storage /path/to/legacy/storage/app
```

Pass `--objects /path/to/object-storage-backup` if the PHP app stored files in
DigitalOcean Spaces or S3. The directory should mirror the object keys. Pass
`--timezone` with the PHP app's `APP_TIMEZONE` if it differs from UTC.
Add `--output "$migration_dir/bundle"` to keep the verified copy, with the
database and files under `storage/app` and a summary in `report.json`.
The bundle contains account hashes and private uploads. Use it in an isolated
Rust staging instance and review the report before planning a cutover.

For confirmed Fortify two-factor accounts, build the Rust binary and pass
`--fortify-converter target/debug/saliksikhub`. Set
`SALIKSIKHUB_LEGACY_APP_KEY` to the PHP encryption key and `APP_KEY` to the key
the destination Rust app will use. The converter re-encrypts existing
authenticator keys and unused recovery codes. For a PHP cipher other than
AES-256-CBC, set `SALIKSIKHUB_LEGACY_CIPHER` as well. The report counts any
unconfirmed setups so those users can start setup again in Rust.

Run the importer tests from `rust/` with `cargo build` followed by
`python3 -B -m unittest discover -s tests -p test_legacy_import.py`.

## Quick Start

### Requirements

- PHP 8.2+
- Composer
- Node.js 18+
- MySQL 8+ (or PostgreSQL / SQLite)

### Installation

```bash
# 1. Clone
git clone https://github.com/leodyversemilla07/saliksikhub.git
cd saliksikhub

# 2. Install dependencies
composer install
npm install

# 3. Configure environment
cp .env.example .env
php artisan key:generate

# Edit .env — set DB_*, MAIL_*, and storage credentials

# 4. Run migrations
php artisan migrate

# 5. Build frontend
npm run build

# 6. Start server
php artisan serve
```

Visit `http://localhost:8000` — the installation wizard will guide you through first-time setup.

### Development

```bash
composer run dev   # starts PHP server, queue worker, and Vite in parallel
```

## Architecture

```
Institution
└── Journal (multiple per institution)
    ├── Manuscripts (submission → publication workflow)
    ├── Issues
    ├── CMS (pages, sections, menus)
    ├── Announcements
    ├── Plugins (per-journal enable/disable)
    └── Theme settings
```

**Middleware chain:** `EnsureInstalled` → `SetCurrentJournal` → `HandleInertiaRequests`

**Role hierarchy:**

- `super_admin` – platform-wide, manages all institutions/journals
- `managing_editor` / `editor_in_chief` – journal-level editorial oversight
- `associate_editor` / `language_editor` – workflow roles
- `reviewer` / `author` – submission roles

## Plugin System

Plugins live in `app/Plugins/` and implement `PluginInterface`. They register hooks via the `Hook` class:

```php
Hook::addAction('manuscript.submitted', function ($manuscript) { ... });
Hook::addFilter('submission.form.fields', function ($fields) { ... });
```

See [`docs/PLUGIN_ARCHITECTURE.md`](docs/PLUGIN_ARCHITECTURE.md) for full documentation.

## Testing

```bash
php artisan test --compact          # all tests
php artisan test --filter=FeatureName   # single file/group
```

Tests include `PluginAdminRoutesTest`.

## Contributing

1. Fork the repository
2. Create a branch: `git checkout -b feature/my-feature`
3. Write tests for your changes
4. Run `php vendor/bin/pint --dirty` to fix formatting
5. Submit a pull request

## Documentation

| Document                                                     | Description                            |
| ------------------------------------------------------------ | -------------------------------------- |
| [`docs/PLUGIN_ARCHITECTURE.md`](docs/PLUGIN_ARCHITECTURE.md) | Plugin system design and API reference |

## License

MIT — see [LICENSE](LICENSE).

---

_From the Filipino word "saliksik" — research._
