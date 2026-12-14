from contextlib import closing
import base64
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


ROOT = Path(__file__).resolve().parents[1]
PHP_FIXTURE_KEY = "base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8="
RUST_FIXTURE_KEY = "base64:" + base64.b64encode(b"r" * 32).decode()
FORTIFY_SECRET = (
    "eyJpdiI6IkVCRVNFeFFWRmhjWUdSb2JIQjBlSHc9PSIsInZhbHVlIjoiKzJVaVM5bzhYUXE3a1RzbnM2"
    "ZHJsdTJCa0pZa3hHM095SmNKYlkramVnQjcwMTZzSHVKNklTV0VXK3p1RVRJUyIsIm1hYyI6IjRmM2Q2"
    "YWNjOGVjYjhmMzdlYjY0MDYwNWMxZWJkNzU4ODQxOWI5Zjc0MWY0MmI5NWY4MjkyZGRiZTI2NWIxNjIi"
    "LCJ0YWciOiIifQ=="
)
FORTIFY_RECOVERY = (
    "eyJpdiI6IkVSSVRGQlVXRnhnWkdoc2NIUjRmSUE9PSIsInZhbHVlIjoiTkZLeXd4U3d2VVNTRzlkTlk0"
    "TS9nU2ducElaOGpPMWdoNmRmcWtpSnhCSC9VRlVpOER1dzV2SzE0SXgrUUFUNiIsIm1hYyI6IjI3Zjdi"
    "ZmE2YTk2OWQ3NjEwOTc3YzYwZmUyYjkzMDMxZGU1MDBmNGNiZjRkYzViY2E1MTFlMmEwZGI4MzYyZjYi"
    "LCJ0YWciOiIifQ=="
)
FIXTURE = """
CREATE TABLE institutions (id INTEGER PRIMARY KEY, name TEXT, slug TEXT);
INSERT INTO institutions VALUES (9, 'Sample University', 'sample');
CREATE TABLE journals (id INTEGER PRIMARY KEY, institution_id INTEGER, name TEXT, slug TEXT, logo_path TEXT);
INSERT INTO journals VALUES (15, 9, 'Sample Journal', 'sample', 'journals/logos/sample.png');
CREATE TABLE users (
    id INTEGER PRIMARY KEY, firstname TEXT, lastname TEXT, role TEXT, email TEXT, password TEXT,
    email_verified_at TEXT, remember_token TEXT, avatar TEXT, two_factor_secret TEXT, bio TEXT,
    two_factor_recovery_codes TEXT, two_factor_confirmed_at TEXT
);
INSERT INTO users VALUES (
    42, 'Example', 'Editor', 'super_admin', 'EDITOR@example.test',
    '$2y$04$abcdefghijklmnopqrstuuD4tR9IlsZB1ooJsLAMJPOpopsLBamnu',
    '2022-11-20 09:30:00', 'legacy-token', 'sample.png', NULL, 'A legacy biography', NULL, NULL
);
CREATE TABLE platform_settings (id INTEGER PRIMARY KEY, platform_name TEXT);
INSERT INTO platform_settings VALUES (7, 'Sample Research Platform');
CREATE TABLE journal_user (id INTEGER PRIMARY KEY, journal_id INTEGER, user_id INTEGER, role TEXT);
INSERT INTO journal_user VALUES (8, 15, 42, 'managing_editor');
CREATE TABLE journal_menus (id INTEGER PRIMARY KEY, journal_id INTEGER, parent_id INTEGER, label TEXT, url TEXT);
INSERT INTO journal_menus VALUES (1, 15, 2, 'Archive', '/archives'), (2, 15, NULL, 'Journal', NULL);
CREATE TABLE issues (
    id INTEGER PRIMARY KEY, journal_id INTEGER, user_id INTEGER, volume_number INTEGER, issue_number INTEGER,
    issue_title TEXT, slug TEXT, description TEXT, publication_date TEXT, status TEXT
);
INSERT INTO issues VALUES (18, 15, 42, 1, 1, 'First Issue', 'first', 'Journal issue', '2023-09-01', 'published');
CREATE TABLE manuscripts (
    id INTEGER PRIMARY KEY, journal_id INTEGER, issue_id INTEGER, user_id INTEGER, title TEXT, slug TEXT,
    authors TEXT, abstract TEXT, keywords TEXT, status TEXT, manuscript_path TEXT, final_pdf_path TEXT
);
INSERT INTO manuscripts VALUES (
    23, 15, 18, 42, 'The sample article', 'sample-article', '["Example Editor"]', 'Abstract', 'sample',
    'published', 'manuscripts/original.pdf', 'manuscripts/final.pdf'
);
CREATE TABLE manuscript_revisions (
    id INTEGER PRIMARY KEY, manuscript_id INTEGER, user_id INTEGER, manuscript_path TEXT, submitted_at TEXT
);
INSERT INTO manuscript_revisions VALUES (6, 23, 42, 'manuscripts/original.pdf', '2023-06-01 13:00:00');
CREATE TABLE expertises (id INTEGER PRIMARY KEY, name TEXT, slug TEXT);
INSERT INTO expertises VALUES (57, 'Ecology', 'ecology'), (100, 'Education', 'education');
CREATE TABLE expertise_user (id INTEGER PRIMARY KEY, expertise_id INTEGER, user_id INTEGER);
INSERT INTO expertise_user VALUES (12, 57, 42), (13, 100, 42);
CREATE TABLE payment_log (id INTEGER PRIMARY KEY);
INSERT INTO payment_log VALUES (5);
CREATE TABLE sessions (id TEXT PRIMARY KEY);
INSERT INTO sessions VALUES ('legacy-session');
"""


class LegacyImportTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temporary = TemporaryDirectory(prefix="saliksikhub-import-test-")
        cls.addClassCleanup(temporary.cleanup)
        cls.template = Path(temporary.name) / "template.sqlite"
        cls.binary = Path(os.environ.get("SALIKSIKHUB_BINARY", ROOT / "target/debug/saliksikhub")).resolve()
        subprocess.run(
            [str(cls.binary), "migrate"], cwd=ROOT, check=True, capture_output=True, text=True,
            env={**os.environ, "APP_ENV": "testing", "DB_CONNECTION": "sqlite",
                 "DATABASE_URL": cls.template.as_uri().replace("file:", "sqlite:", 1) + "?mode=rwc"},
        )

    def setUp(self):
        temporary = TemporaryDirectory(prefix="legacy-php-fixture-")
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.source = self.root / "legacy.sqlite"
        self.output = self.root / "bundle"
        self.storage = self.root / "storage"
        self.objects = self.root / "objects"
        with closing(sqlite3.connect(self.source)) as source:
            source.executescript(FIXTURE)
        for path, contents in {
            self.storage / "private/manuscripts/original.pdf": b"%PDF-1.7\nOriginal",
            self.objects / "manuscripts/final.pdf": b"%PDF-1.7\nPublished",
            self.storage / "public/avatars/sample.png": b"Avatar",
            self.storage / "public/journals/logos/sample.png": b"Logo",
        }.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(contents)

    def run_import(self, *arguments, env=None):
        return subprocess.run(
            [sys.executable, str(ROOT / "database/import_legacy.py"), "--source", str(self.source),
             "--template", str(self.template), "--storage", str(self.storage),
             "--objects", str(self.objects), "--timezone", "Asia/Manila", *arguments],
            check=False, capture_output=True, text=True, env=env,
        )

    def change_source(self, sql, parameters=()):
        with closing(sqlite3.connect(self.source)) as source, source:
            source.execute(sql, parameters)

    def add_fortify_credentials(self):
        self.change_source(
            "UPDATE users SET two_factor_secret = ?, two_factor_recovery_codes = ?, two_factor_confirmed_at = ?",
            (FORTIFY_SECRET, FORTIFY_RECOVERY, "2023-12-01 12:00:00"),
        )

    def test_subscriptions_and_payments_keep_their_legacy_scope(self):
        with closing(sqlite3.connect(self.source)) as source, source:
            source.executescript("""
                CREATE TABLE subscription_types (
                    id INTEGER PRIMARY KEY, journal_id INTEGER, name TEXT, cost DECIMAL(10,2),
                    currency TEXT, duration_months INTEGER, subscription_type TEXT
                );
                INSERT INTO subscription_types VALUES
                    (61, 15, 'Reader', 12.05, 'USD', 12, 'individual'),
                    (62, NULL, 'Library', 300, 'PHP', 6, 'institutional');
                CREATE TABLE payments (
                    id INTEGER PRIMARY KEY, user_id INTEGER, manuscript_id INTEGER, payment_type TEXT,
                    amount DECIMAL(10,2), currency TEXT, status TEXT, payment_gateway TEXT, transaction_id TEXT,
                    gateway_transaction_id TEXT, refunded_amount DECIMAL(10,2), refunded_at TEXT,
                    gateway_response TEXT
                );
                INSERT INTO payments VALUES
                    (55, 42, NULL, 'subscription_fee', 12.05, 'USD', 'completed', 'stripe', 'TXN-55',
                     'pi_example', NULL, NULL, '{"client_secret":"legacy-fixture"}'),
                    (56, 42, 23, 'publication_charge', 9.99, 'PHP', 'refunded', 'paypal', 'TXN-56',
                     'PAYPAL-CAPTURE', 1.03, '2026-12-13 09:30:00', NULL),
                    (57, 42, NULL, 'other', 5, 'USD', 'completed', NULL, 'TXN-57',
                     NULL, NULL, NULL, NULL);
                CREATE TABLE subscriptions (
                    id INTEGER PRIMARY KEY, subscription_type_id INTEGER, user_id INTEGER, institution_id INTEGER,
                    date_start TEXT, date_end TEXT, status TEXT, ip_ranges TEXT, payment_id INTEGER
                );
                INSERT INTO subscriptions VALUES
                    (71, 61, 42, NULL, '2026-12-13 00:00:00', '2027-12-12', 'active', NULL, 55),
                    (72, 62, NULL, 9, '2026-12-13', '2027-06-12', 'suspended', '["203.0.113.0/24"]', NULL);
            """)

        transfer = self.run_import("--output", str(self.output))
        self.assertEqual(0, transfer.returncode, transfer.stderr)
        with closing(sqlite3.connect(self.output / "storage/app/database.sqlite")) as destination:
            self.assertEqual([(61, 15, 1205), (62, None, 30000)], destination.execute(
                "SELECT id, journal_id, cost_minor FROM subscription_types ORDER BY id"
            ).fetchall())
            self.assertEqual([
                (71, 61, 42, None, "2026-12-13", "2027-12-12", "active", None, 55),
                (72, 62, None, 9, "2026-12-13", "2027-06-12", "suspended", '["203.0.113.0/24"]', None),
            ], destination.execute(
                "SELECT id, subscription_type_id, user_id, institution_id, date_start, date_end, status, ip_ranges, payment_id "
                "FROM subscriptions ORDER BY id"
            ).fetchall())
            self.assertEqual([
                (55, 15, 1205, None, "stripe", "pi_example", None),
                (56, 15, 999, 103, "paypal", "PAYPAL-CAPTURE", "2026-12-13T01:30:00+00:00"),
                (57, None, 500, None, None, None, None),
            ], destination.execute(
                "SELECT id, journal_id, amount_minor, refunded_amount_minor, payment_gateway, "
                "gateway_transaction_id, refunded_at FROM payments ORDER BY id"
            ).fetchall())
        report = json.loads((self.output / "report.json").read_text())
        self.assertEqual(["gateway_response"], report["unported_populated_columns"]["payments"])
        self.assertNotIn("subscriptions", report["unported_populated_columns"])
        self.assertNotIn("subscription_types", report["unported_populated_columns"])

    def test_bundle_keeps_relations_credentials_and_file_visibility(self):
        source_before = self.source.read_bytes()
        template_before = self.template.read_bytes()
        rehearsal = self.run_import()
        self.assertEqual(0, rehearsal.returncode, rehearsal.stderr)
        self.assertFalse(self.output.exists())

        transfer = self.run_import("--output", str(self.output))
        self.assertEqual(0, transfer.returncode, transfer.stderr)
        report = json.loads(transfer.stdout)
        self.assertEqual(report, json.loads(rehearsal.stdout))
        self.assertEqual({"payment_log": 1}, report["unported_tables_or_records"])
        self.assertEqual({"users": ["bio"]}, report["unported_populated_columns"])
        self.assertEqual(4, report["files_copied"])
        self.assertEqual(1, report["publication_snapshots_created"])
        self.assertEqual(source_before, self.source.read_bytes())
        self.assertEqual(template_before, self.template.read_bytes())

        app_storage = self.output / "storage/app"
        with closing(sqlite3.connect(app_storage / "database.sqlite")) as bundle:
            self.assertEqual([], bundle.execute("PRAGMA foreign_key_check").fetchall())
            self.assertEqual((1, "Sample Research Platform"), bundle.execute(
                "SELECT id, platform_name FROM platform_settings"
            ).fetchone())
            self.assertEqual(("Example Editor", "editor@example.test", "2022-11-20T01:30:00+00:00", None,
                              "avatars/sample.png", "$2y$04$abcdefghijklmnopqrstuuD4tR9IlsZB1ooJsLAMJPOpopsLBamnu"),
                             bundle.execute(
                                 "SELECT name, email, email_verified_at, remember_token, avatar, password "
                                 "FROM users WHERE id = 42"
                             ).fetchone())
            self.assertEqual((23, 18, 15, 42), bundle.execute(
                "SELECT id, issue_id, journal_id, user_id FROM manuscripts"
            ).fetchone())
            self.assertEqual([(57, "Ecology"), (100, "Education")], bundle.execute(
                "SELECT e.id, e.name FROM expertises AS e JOIN expertise_user AS eu ON e.id = eu.expertise_id "
                "WHERE eu.user_id = 42 ORDER BY e.id"
            ).fetchall())
            self.assertEqual((0,), bundle.execute("SELECT count(*) FROM sessions").fetchone())
        self.assertEqual(b"Avatar", (app_storage / "private/avatars/sample.png").read_bytes())
        self.assertEqual(b"Logo", (app_storage / "public/journals/logos/sample.png").read_bytes())
        self.assertEqual(b"%PDF-1.7\nPublished", (app_storage / "private/manuscripts/final.pdf").read_bytes())
        self.assertFalse((app_storage / "public/manuscripts").exists())
        self.assertFalse((app_storage / "public/avatars").exists())

    def test_legacy_review_rounds_only_keep_identifiable_manuscript_files(self):
        with closing(sqlite3.connect(self.source)) as source, source:
            source.executescript("""
                UPDATE manuscripts SET status = 'under_review' WHERE id = 23;
                DELETE FROM manuscript_revisions WHERE manuscript_id = 23;
                INSERT INTO manuscripts VALUES (
                    24, 15, NULL, 42, 'Revised work', 'revised-work', 'Example Editor', 'Abstract', 'research',
                    'submitted', 'manuscripts/original.pdf', NULL
                );
                ALTER TABLE manuscript_revisions ADD COLUMN previous_status TEXT;
                INSERT INTO manuscript_revisions VALUES (7, 24, 42, 'manuscripts/final.pdf',
                    '2023-06-02 13:00:00', 'major_revision_required');
                CREATE TABLE reviews (
                    id INTEGER PRIMARY KEY, manuscript_id INTEGER, reviewer_id INTEGER,
                    review_round INTEGER, status TEXT, invitation_sent_at TEXT
                );
                INSERT INTO reviews VALUES
                    (12, 23, 42, 1, 'accepted', '2023-06-01 09:30:00'),
                    (13, 24, 42, 1, 'invited', '2023-06-01 09:30:00');
            """)
        transfer = self.run_import("--output", str(self.output))
        self.assertEqual(0, transfer.returncode, transfer.stderr)
        with closing(sqlite3.connect(self.output / "storage/app/database.sqlite")) as bundle:
            self.assertEqual([
                (23, 1, "manuscripts/original.pdf", 0),
                (24, 1, None, 1),
            ], bundle.execute(
                "SELECT manuscript_id, number, manuscript_path, closed_at IS NOT NULL "
                "FROM review_rounds ORDER BY manuscript_id"
            ).fetchall())
            self.assertEqual([(12, "accepted"), (13, "cancelled")], bundle.execute(
                "SELECT id, status FROM reviews ORDER BY id"
            ).fetchall())
            self.assertEqual(("revision_submitted",), bundle.execute(
                "SELECT status FROM manuscripts WHERE id = 24"
            ).fetchone())

    def test_missing_attachment_and_orphaned_reference_abort_before_publishing(self):
        (self.objects / "manuscripts/final.pdf").unlink()
        failure = self.run_import("--output", str(self.output))
        self.assertEqual(1, failure.returncode)
        self.assertIn("manuscripts row 23: a referenced upload is missing", failure.stderr)
        self.assertFalse(self.output.exists())
        self.change_source("UPDATE manuscripts SET final_pdf_path = NULL, issue_id = 999")
        failure = self.run_import("--output", str(self.output))
        self.assertEqual(1, failure.returncode)
        self.assertIn("manuscripts row 23: missing reference to issues", failure.stderr)
        self.assertFalse(self.output.exists())

    def test_publication_history_keeps_the_active_version_and_access_status(self):
        with closing(sqlite3.connect(self.source)) as source:
            source.executescript(r"""
                ALTER TABLE manuscripts ADD COLUMN current_publication_id INTEGER;
                CREATE TABLE publications (
                    id INTEGER PRIMARY KEY, manuscript_id INTEGER, version_major INTEGER, version_minor INTEGER,
                    version_stage TEXT, status TEXT, access_status TEXT, title TEXT, keywords TEXT, date_published TEXT
                );
                INSERT INTO publications VALUES
                    (53, 23, 1, 0, 'published', 'published', 'open', 'Original title', '["original"]', '2023-09-01'),
                    (54, 23, 1, 1, 'corrected', 'published', 'subscription', 'Corrected title', '["new","terms"]', '2023-10-01'),
                    (55, 23, 1, 2, 'corrected', 'queued', 'subscription', 'Unpublished correction', NULL, '2099-01-01');
                CREATE TABLE galleys (
                    id INTEGER PRIMARY KEY, publication_id INTEGER, label TEXT, locale TEXT, mime_type TEXT,
                    file_path TEXT, remote_url TEXT, is_approved INTEGER, sequence INTEGER,
                    download_count INTEGER, last_downloaded_at TEXT, deleted_at TEXT
                );
                INSERT INTO galleys VALUES
                    (73, 53, 'PDF', 'en', 'application/pdf', 'galleys/23/53/article.pdf', '', 1, 1,
                        18, '2023-12-01 12:00:00', NULL),
                    (74, 54, 'HTML', 'en', 'text/html', 'galleys/23/54/article.html', NULL, 1, 1, 0, NULL, NULL),
                    (75, 54, 'Remote PDF', 'en', 'application/pdf', '', 'https://journal.test/paper.pdf', 1, 2, 0, NULL, NULL),
                    (76, 55, 'Draft PDF', 'fil', 'application/pdf', 'galleys/23/55/draft.pdf', NULL, 0, 1,
                        0, NULL, '2023-12-01 12:00:00'),
                    (77, 54, 'XML', 'en', 'text/xml', 'galleys/23/54/article.xml', NULL, 1, 3, 0, NULL, NULL);
                CREATE TABLE dois (
                    id INTEGER PRIMARY KEY, doiable_type TEXT, doiable_id INTEGER, doi TEXT,
                    prefix TEXT, suffix TEXT, status TEXT, registration_agency TEXT, registered_at TEXT
                );
                INSERT INTO dois VALUES
                    (84, 'App\Models\Publication', 54, '10.1234/imported', '10.1234', 'imported', 'deposited',
                        'datacite', '2023-12-01 12:00:00');
                UPDATE manuscripts SET current_publication_id = 55;
            """)
        files = {
            "galleys/23/53/article.pdf": b"%PDF-1.7\nOriginal",
            "galleys/23/54/article.html": b"<p>Article</p>",
            "galleys/23/54/article.xml": b"<article><body>Article</body></article>",
        }
        for key, contents in files.items():
            upload = self.objects / key
            upload.parent.mkdir(parents=True, exist_ok=True)
            upload.write_bytes(contents)
        transfer = self.run_import("--output", str(self.output))
        self.assertEqual(0, transfer.returncode, transfer.stderr)
        report = json.loads(transfer.stdout)
        self.assertEqual(3, report["imported_rows"]["publications"])
        self.assertEqual(5, report["imported_rows"]["galleys"])
        self.assertEqual(1, report["imported_rows"]["dois"])
        self.assertEqual(0, report["publication_snapshots_created"])
        with closing(sqlite3.connect(self.output / "storage/app/database.sqlite")) as bundle:
            self.assertEqual(("Corrected title", "new, terms", 54), bundle.execute(
                "SELECT title, keywords, current_publication_id FROM manuscripts WHERE id = 23"
            ).fetchone())
            self.assertEqual(("10.1234/imported",), bundle.execute("SELECT doi FROM manuscripts WHERE id = 23").fetchone())
            self.assertEqual((54, "deposited", "datacite", "2023-12-01T04:00:00+00:00"), bundle.execute(
                "SELECT doiable_id, status, registration_agency, registered_at FROM dois WHERE id = 84"
            ).fetchone())
            self.assertEqual([
                (53, "open", None),
                (54, "subscription", "manuscripts/final.pdf"),
                (55, "subscription", None),
            ], bundle.execute("SELECT id, access_status, final_pdf_path FROM publications ORDER BY id").fetchall())
            self.assertEqual(("queued", "2099-01-01"), bundle.execute(
                "SELECT status, date_published FROM publications WHERE id = 55"
            ).fetchone())
            self.assertEqual([
                (73, 53, "en", 1, None, 18, "2023-12-01T04:00:00+00:00", None),
                (74, 54, "en", 1, None, 0, None, None),
                (75, 54, "en", 1, "https://journal.test/paper.pdf", 0, None, None),
                (76, 55, "fil", 0, None, 0, None, "2023-12-01T04:00:00+00:00"),
                (77, 54, "en", 1, None, 0, None, None),
            ], bundle.execute("""
                SELECT id, publication_id, locale, is_approved, remote_url, download_count, last_downloaded_at, deleted_at
                FROM galleys ORDER BY id
            """).fetchall())
            self.assertEqual(("text/xml",), bundle.execute("SELECT mime_type FROM galleys WHERE id = 77").fetchone())
        for key, contents in files.items():
            self.assertEqual(contents, (self.output / "storage/app/private" / key).read_bytes())
            self.assertFalse((self.output / "storage/app/public" / key).exists())

    def test_rejects_path_traversal_and_preserves_two_factor_requirement(self):
        self.change_source("UPDATE users SET avatar = '../original.pdf'")
        failure = self.run_import()
        self.assertEqual(1, failure.returncode)
        self.assertIn("upload path is not a relative storage key", failure.stderr)
        self.change_source("UPDATE users SET avatar = NULL")
        self.add_fortify_credentials()
        failure = self.run_import()
        self.assertEqual(1, failure.returncode)
        self.assertIn("confirmed two-factor accounts require --fortify-converter", failure.stderr)

    def test_usage_import_rolls_up_events_without_double_counting_saved_totals(self):
        with closing(sqlite3.connect(self.source)) as source:
            source.executescript("""
                CREATE TABLE manuscript_statistics (
                    id INTEGER PRIMARY KEY, manuscript_id INTEGER, metric_type TEXT, metric_date TEXT,
                    metric_time TEXT, access_method TEXT, session_id TEXT, user_ip TEXT
                );
                INSERT INTO manuscript_statistics VALUES
                    (1, 23, 'investigation', '2023-12-01', '2023-12-01 12:00:00', 'regular', 'example-session', '192.0.2.9'),
                    (2, 23, 'request', NULL, '2023-12-02 01:00:00', 'regular', 'example-session', '192.0.2.9'),
                    (3, 23, 'request', '2023-12-01', '2023-12-01 12:00:00', 'crawler', NULL, NULL);
                CREATE TABLE manuscript_statistics_aggregated (
                    manuscript_id INTEGER, date TEXT, period_type TEXT, total_investigations INTEGER, total_requests INTEGER
                );
                INSERT INTO manuscript_statistics_aggregated VALUES
                    (23, '2023-12-01', 'daily', 35, 44),
                    (23, '2023-12-03', 'daily', 5, 8),
                    (23, '2023-12-01', 'monthly', 40, 52);
            """)
        transfer = self.run_import("--output", str(self.output))
        self.assertEqual(0, transfer.returncode, transfer.stderr)
        report = json.loads(transfer.stdout)
        self.assertEqual(2, report["imported_rows"]["article_usage"])
        self.assertEqual(1, report["unported_tables_or_records"]["usage_events_excluded"])
        self.assertEqual(1, report["unported_tables_or_records"]["non_daily_usage_rollups"])
        with closing(sqlite3.connect(self.output / "storage/app/database.sqlite")) as bundle:
            self.assertEqual([(23, "2023-12-01", 1, 1), (23, "2023-12-03", 5, 8)], bundle.execute(
                "SELECT manuscript_id, date, article_views, full_text_requests FROM article_usage ORDER BY date"
            ).fetchall())
            self.assertIsNone(bundle.execute(
                "SELECT name FROM sqlite_schema WHERE name = 'manuscript_statistics'"
            ).fetchone())

    def test_confirmed_fortify_credentials_are_reencrypted_and_transferred(self):
        self.add_fortify_credentials()
        secrets = {
            **os.environ, "APP_KEY": RUST_FIXTURE_KEY, "APP_CIPHER": "AES-256-CBC",
            "SALIKSIKHUB_LEGACY_APP_KEY": RUST_FIXTURE_KEY, "SALIKSIKHUB_LEGACY_CIPHER": "AES-256-CBC",
        }
        args = ("--fortify-converter", str(self.binary), "--output", str(self.output))
        wrong_key = self.run_import(*args, env=secrets)
        self.assertEqual(1, wrong_key.returncode)
        self.assertFalse(self.output.exists())
        self.assertIn("could not read the Fortify credentials", wrong_key.stderr)

        transfer = self.run_import(*args, env={**secrets, "SALIKSIKHUB_LEGACY_APP_KEY": PHP_FIXTURE_KEY})
        self.assertEqual(0, transfer.returncode, transfer.stderr)
        self.assertEqual(1, json.loads(transfer.stdout)["imported_rows"]["user_two_factor"])
        with closing(sqlite3.connect(self.output / "storage/app/database.sqlite")) as bundle:
            user_id, secret, codes, used_step, date = bundle.execute(
                "SELECT user_id, secret, recovery_codes, last_used_step, confirmed_at FROM user_two_factor"
            ).fetchone()
            self.assertEqual((42, -1, "2023-12-01T04:00:00+00:00"), (user_id, used_step, date))
            self.assertNotEqual(secret, FORTIFY_SECRET)
            self.assertNotEqual(codes, FORTIFY_RECOVERY)
            self.assertNotIn("test-code", codes)


if __name__ == "__main__":
    unittest.main()
