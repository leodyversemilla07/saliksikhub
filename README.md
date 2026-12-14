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
  copyediting, proof approval, versioned galleys, correction drafts,
  scheduled releases, and public retraction notices
- Administration for institutions, journals, issues, and journal memberships
- Article DOI deposits through Crossref and DataCite, OAI-PMH harvesting, and
  JATS and PubMed XML exports
- Journal and article usage reports with CSV exports
- Institution-scoped COUNTER 5.1 title and item reports through SUSHI
- Journal subscription plans, individual access, and institutional IP access
- Stripe Checkout for prepaid individual subscriptions and renewals
- Optional automatic Stripe card renewals for paid individual subscriptions
- Stripe Checkout for manuscript fees and imported billing history
- Full and partial refunds for payments made through Rust Stripe Checkout
- PayPal Checkout and refunds for manuscript fees and prepaid subscriptions
- Scheduled renewal reminders for individual online subscriptions

Production data transfer remains part of the migration.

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

When a reverse proxy terminates HTTPS, set `APP_URL` to the external HTTPS
URL and `APP_TRUSTED_PROXIES` to the proxy's comma-separated IP addresses or
CIDR ranges. Laravel uses the trusted proxy's forwarded scheme and host for
sign-in redirects and generated URLs. [Laravel for Rust trusted proxies](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/middleware.md)

Run `cargo run -- schedule:work` in development to release scheduled versions
and process subscription renewals and reminders.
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

## DOI registration and indexing

Use the manuscript ID for DOI commands. Set `APP_URL` to the public site so
deposited DOI URLs point to permanent article pages at `/publications/{id}`.
Set agency credentials in the environment before submitting. The DOI entered
during publication stays with the article through corrections. For a published
article without a DOI, use `doi:assign` with a DOI from your agency prefix.

```bash
cargo run -- doi:assign 42 10.1234/article-42
cargo run -- doi:deposit 42 --agency crossref
cargo run -- doi:deposit 42 --agency crossref --submit
cargo run -- doi:deposit 42 --agency crossref --submit --production
cargo run -- doi:status 10.1234/article-42
```

`doi:deposit` prints metadata by default. `--submit` sends it to the agency
sandbox, and `--submit --production` sends a live deposit. Use `--update`
when submitting revised metadata for an existing deposit. Crossref receipts
record queue acceptance. Confirm processing in Crossref using the batch ID.
DataCite registration is recorded when the agency reports the DOI as findable.
[Crossref deposit guide](https://www.crossref.org/documentation/register-maintain-records/direct-deposit-xml/https-post/)

Harvest Dublin Core (`oai_dc`) or JATS 1.3 (`jats`) metadata through
`/api/oai?verb=Identify`. Use
`OAI_REPOSITORY_IDENTIFIER` to preserve the repository identifier across domain
changes, and `OAI_ADMIN_EMAIL` for the repository contact. Indexed records use
stable manuscript identifiers and expose retractions as deleted records.

The JATS API exports current article metadata and abstracts at
`/api/jats/publications/{publication}`. Append `/download` for an attachment.
Use `/api/jats/issue/{issue}` or POST `{"publication_ids": [42, 43]}` to
`/api/jats/batch` to receive individual JATS XML documents. [JATS 1.3 publishing standard](https://jats.nlm.nih.gov/publishing/1.3/)

PubMed XML is available at `/api/pubmed/publications/{publication}` and
`/api/pubmed/issue/{issue}`. Use the publication version ID for article exports.
Append `/download` to an article export for an attachment, or POST
`{"publication_ids": [42, 43]}` to `/api/pubmed/batch`. XML export requires a
publication date and journal ISSN. [PubMed article DTD](https://www.ncbi.nlm.nih.gov/entrez/query/static/PubMed.dtd)

## Publication galleys

Editors can upload and approve local PDF, HTML, XHTML, XML, EPUB, and MOBI
files from **Publication versions**. The limit is 20 MB per file, and new
HTML, XHTML, and XML uploads use UTF-8. Approved files carry forward to
correction drafts. Readers see the approved galleys on the current version
when their access permits it.

PDFs open inline, and standalone HTML and XHTML open with browser isolation.
Embed styles and images in HTML when needed. The browser blocks scripts,
forms, and external resources in these views. Local UTF-8 JATS article XML is
rendered as HTML in the editor preview and reader view. The renderer includes
article titles, abstracts, sections, lists, tables, captions, and references.
It reads the XML source without fetching DTDs or assets. Original XML is
available through **Download XML**. XML that cannot be rendered, EPUB, and MOBI
are served as attachments. The canonical `/pdf` endpoint serves the primary
approved PDF or the existing PDF proof.

Editors can also add or edit external HTTPS links on draft versions. Editing
a link returns it to pending approval. Imported links use the same workflow.
Readers only see links with a valid HTTPS destination.
Readers can follow approved external links on open or released embargo
editions. SaliksikHub redirects readers to the host, which controls access to
the file. The canonical `/pdf` endpoint serves local files, and external
redirects are excluded from full-text download counts.

## Usage reports

Verified editors can open **Usage reports** from the editorial queue. Filter
by date to see monthly journal activity, drill into an article, or export CSV.
New counts are grouped by UTC day. They count successful article views and
full-text galley requests, including range requests that start at byte zero.
Obvious crawler requests and prefetches are excluded. The app stores aggregate counts
without reader identifiers. Legacy imports use raw events where available and
fall back to saved daily totals, including historical full-text formats.

## COUNTER SUSHI

The SUSHI base is `/api/sushi/r51`. `status` is public. Report discovery,
`members`, and `reports/{id}` require the customer ID, requestor ID, and
API key. Each customer can harvest activity for the journals its institution
publishes. Subscriber and consortium usage attribution are separate work.
The release supports `TR`, `TR_J1`, `TR_J3`, `TR_J4`, `IR`, and `IR_A1`.

Use the institution's numeric ID to issue credentials. Running `sushi:issue`
again for the same institution and requestor replaces the previous key. The
command displays the key once. The database stores its hash.

```bash
cargo run -- sushi:issue 42 library-harvester
cargo run -- sushi:revoke 42 library-harvester
```

Send `customer_id=institution-42`, `requestor_id=library-harvester`, and the
API key via `X-API-Key` or the SUSHI `api_key` query parameter. For a report,
send `begin_date` and `end_date` as `YYYY-MM` or complete month boundaries in
`YYYY-MM-DD`. Reports start with the first complete month after collection
begins. Existing usage totals remain available in the editorial dashboard.
Set `SUSHI_REGISTRY_URL` when a COUNTER Registry entry is available.

COUNTER collection uses daily pseudonymous session fingerprints and the
bundled COUNTER crawler list. The scheduler removes fingerprints from previous
UTC days. This reporting profile has not undergone a COUNTER audit. Platform,
access-denied, and institution-subscriber reports are outside the profile.
[COUNTER 5.1 SUSHI guide](https://cop5.projectcounter.org/en/5.1/08-sushi/index.html) · [COUNTER crawler list](https://github.com/Project-Counter/counter-bots)

## Subscriptions

Open **Subscriptions** on a journal's administration card to set up plans and
grant access manually. Individual grants require a verified account.
Institutional grants match the client's IPv4 or IPv6 address against the
addresses, CIDR blocks, or ranges entered on the grant. Set the outgoing
addresses used by the subscriber's network. Behind a reverse proxy, configure
Laravel's trusted proxies so it resolves the reader's address.
[Laravel for Rust trusted proxies](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/middleware.md#trusting-proxies)

Both ends of a subscription's date range are inclusive in UTC. To extend a
subscription, update its end date and set its status to active. To end access
immediately, suspend or cancel it. Closing a plan prevents new grants. Its
existing online grants continue through their end dates. On **Publication
versions**, set a draft's **Full-text access** to **Subscription** before
release. Article metadata and abstracts remain public.

The legacy importer preserves plan and subscription IDs, dates, statuses, and
IP ranges. Platform administrators can assign plans that lack a journal under
**Unassigned legacy plans**. Assigning a plan makes its active grants apply to
the chosen journal.

Enable **Allow readers to buy this plan online** on a paid individual plan
with online access. Checkout supports USD and PHP and uses the same payment
provider configuration as manuscript fees. Online sales are off by default
for existing plans.

Verified readers can buy a fixed term from the journal's **Subscriptions**
page and see their access dates in **My subscriptions**. Payment confirmation
creates one term for the journal and the signed-in buyer. A renewal starts
the day after the reader's latest active or scheduled term ends. Each term
uses the price and duration presented at checkout. Journal administrators
manage institutional grants.

Set `STRIPE_SUBSCRIPTION_AUTO_RENEW=true` with the Stripe credentials to
offer automatic renewal at checkout. Readers opt in when paying for a term
by card and can turn it off under **My subscriptions**. Imported renewal
preferences require fresh consent through Stripe Checkout. PayPal offers
prepaid terms and manual renewals.

The hourly `subscription-auto-renewals` task attempts a charge on the term's
last UTC day if the journal and plan still qualify and the price, currency,
and duration match the reader's consent. A later term or an open manual
checkout takes precedence. Access extends after Stripe confirms payment.
A declined charge stops automatic renewal for that term and sends the reader
an in-app notice with a link to checkout. Payments already sent to Stripe can
settle after a reader turns off automatic renewal. [Stripe off-session payments](https://docs.stripe.com/payments/save-during-payment)

The `subscription-renewal-notices` task checks hourly for individual online
subscriptions ending within 30 days. Verified readers receive one in-app
notice per journal and end date, with an email when their email notification
preference is enabled. The reminder links to the journal's subscription
page. A later term that already continues access suppresses the reminder,
and fully refunded terms are excluded. Run the scheduler and configure
`MAIL_MAILER` to send renewal emails in a deployment.
[Laravel for Rust mail configuration](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/mail.md)

## Manuscript fees and payment history

Authors can pay a submission fee from their manuscript page and a
publication charge once it is accepted. Each fee is optional. Set
`SUBMISSION_FEE_MINOR` or `PUBLICATION_FEE_MINOR` to a positive integer in
hundredths of the currency. `MANUSCRIPT_FEE_CURRENCY` accepts `USD` (the
default) or `PHP`. Leave an amount unset to hide that fee. Payment status
does not advance or block editorial workflow.

Set `APP_URL` to the public journal platform URL and configure
`STRIPE_SECRET` and `STRIPE_WEBHOOK_SECRET` from the same Stripe mode.
Register `POST /api/webhooks/stripe` for `checkout.session.completed`,
`checkout.session.expired`, `refund.created`, `refund.updated`, and
`refund.failed`. Use test credentials for the first run. Card
entry takes place on Stripe Checkout. Payment history updates from Stripe's
signed events or a retrieved Checkout session. Returning to the app alone
does not change the record. Stripe confirms an expired checkout before the
app creates a replacement. Review any open legacy gateway transaction in its
original dashboard before moving the same charge to the new flow.
[Stripe Checkout fulfillment](https://docs.stripe.com/checkout/fulfillment) · [Webhook signing](https://docs.stripe.com/webhooks/signature)

### PayPal Checkout

Set `PAYPAL_CLIENT_ID`, `PAYPAL_SECRET`, and `PAYPAL_WEBHOOK_ID` from the
same PayPal app. `PAYPAL_MODE` defaults to `sandbox` and also accepts
`live`. With both providers configured, readers can choose Stripe or PayPal
when starting a new checkout. An open checkout stays with its original provider.
PayPal grants access after the app verifies the completed capture. Register
`POST /api/webhooks/paypal` for `CHECKOUT.ORDER.APPROVED`,
`PAYMENT.CAPTURE.PENDING`, `PAYMENT.CAPTURE.COMPLETED`,
`PAYMENT.CAPTURE.DENIED`, `PAYMENT.CAPTURE.REFUNDED`,
`PAYMENT.REFUND.PENDING`, and `PAYMENT.REFUND.FAILED`.
[PayPal Orders API](https://developer.paypal.com/docs/api/orders/v2/) · [PayPal webhook events](https://developer.paypal.com/api/rest/webhooks/event-names/)

Authors and other account holders can see their own records from
**Payment history**. Journal administrators see payments attributed to their
journal. Platform administrators can also see records with no journal.
The importer preserves legacy Stripe and PayPal transaction references,
amounts, refund totals, and subscription links. Raw gateway payloads stay in
the source backup and are reported as an omitted column.

### Refunds

From a journal's **Payments** page, its managing editors and editors-in-chief
can open the refund record for a Stripe or PayPal payment made in the Rust app. Platform
administrators can also use **Platform payments**. Enter the whole remaining
balance or a partial amount in the payment currency. The refund goes to the
original payment method. If the provider's response is delayed, retry the recorded
attempt or check its status from the same page. For an unconfirmed PayPal
attempt past the retry window, check the PayPal activity and resend the
corresponding webhook if PayPal recorded a refund.

The payment history counts only provider-confirmed refunds. A confirmed full
refund stops access from the corresponding purchased subscription term. Use
the original gateway dashboard to refund legacy transactions. For Rust
Checkout payments, refunds initiated in the Stripe Dashboard are reflected
after Stripe sends the refund event. [Stripe refunds](https://docs.stripe.com/refunds) · [PayPal refunds](https://developer.paypal.com/docs/api/payments/v2/#captures_refund)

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
DB_CONNECTION=sqlite DATABASE_URL="sqlite://$migration_dir/template.sqlite?mode=rwc" cargo run -- migrate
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

### Rehearse and switch production

1. Rehearse from a private, consistent copy of the production SQLite database
   and its matching local and object-storage files. Use the legacy timezone.
   If the source uses a different database engine, prepare and verify a
   SQLite snapshot with the legacy tables and IDs before running the importer.
2. Save the verified bundle with `--output`. Review `report.json` against the
   source counts, especially omitted records and columns, issues and manuscripts
   without a journal, and file counts. Resolve or explicitly account for those
   differences before using the bundle in production.
3. Start the Rust app on a separate staging host with the bundle's `storage/`,
   the release binary, `public/`, and `resources/views/`. Configure
   `DB_CONNECTION=sqlite`, point `DATABASE_URL` at the bundled database, and
   put `storage/` on a persistent volume. Use `MAIL_MAILER=log` and test payment
   credentials for the rehearsal. Use the matching `APP_KEY` if the bundle
   includes migrated two-factor credentials. Sign in as an imported
   admin, open a published article and PDF, and verify that private files
   require the appropriate access. Check a draft, a subscription-only article,
   and a journal with its own domain when the snapshot contains them.
4. At the approved switch, pause PHP writes, queue workers, and scheduled
   jobs. Take a final matching database and file snapshot, rerun the import,
   and repeat the staging checks. Configure the Rust host's public HTTPS URL,
   trusted proxy, mail, and payment webhooks as used by the deployment. Start
   the Rust queue worker and scheduler when the Rust app takes over traffic.
5. Retain the PHP application and final backup for rollback. Before switching
   traffic back after Rust has accepted writes, account for new submissions,
   uploads, and payments recorded in Rust.

[Laravel for Rust deployment guide](https://docs.rs/crate/laravel-rust/0.3.0/source/docs/deployment.md)

## License

SaliksikHub and its starter kit are distributed under the MIT License. See
[the project license](LICENSE) and [the starter kit license](LICENSE.md).
