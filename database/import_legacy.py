"""Rehearse or bundle a SaliksikHub PHP SQLite snapshot for the Rust app."""

import argparse
from collections import Counter
from contextlib import closing
from datetime import date, datetime, timezone
from decimal import Decimal, InvalidOperation
import filecmp
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import subprocess
import sys
from tempfile import TemporaryDirectory
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError


TABLES = (
    "institutions", "journals", "users", "platform_settings", "journal_user",
    "journal_pages", "journal_page_sections", "journal_menus", "announcements",
    "issues", "manuscripts", "publications", "galleys", "dois", "reviews", "editorial_decisions", "manuscript_revisions",
    "notifications", "expertises", "expertise_user",
    "subscription_types", "payments", "subscriptions",
)
RUNTIME_TABLES = {
    "migrations", "sessions", "cache", "cache_locks", "jobs", "job_batches",
    "failed_jobs", "password_reset_tokens",
}
REQUIRED_SOURCE_TABLES = {"institutions", "journals", "users", "issues", "manuscripts"}
LEGACY_USAGE_TABLES = {"manuscript_statistics", "manuscript_statistics_aggregated"}
FORTIFY_COLUMNS = {"two_factor_secret", "two_factor_recovery_codes", "two_factor_confirmed_at"}
IMAGE_EXTENSIONS = (".png", ".jpg", ".jpeg", ".gif", ".webp")
BCRYPT = re.compile(r"\$2[aby]\$(?:0[4-9]|[12][0-9]|3[01])\$[./A-Za-z0-9]{53}")
SAFE_IMAGE_NAME = re.compile(r"[A-Za-z0-9._-]+")


class ImportFailure(Exception):
    """A migration prerequisite or data validation failed."""


def identifier(name):
    return '"' + name.replace('"', '""') + '"'


def open_snapshot(path):
    return sqlite3.connect(path.resolve(strict=True).as_uri() + "?mode=ro", uri=True)


def tables(connection):
    return {
        name for (name,) in connection.execute("SELECT name FROM sqlite_schema WHERE type = 'table'")
        if not name.startswith("sqlite_")
    }


def columns(connection, table):
    return dict(connection.execute('SELECT name, type FROM pragma_table_info(?)', (table,)))


def count(connection, table):
    return connection.execute(f"SELECT count(*) FROM {identifier(table)}").fetchone()[0]


def timestamp(value, legacy_zone):
    # Rust compares SQLite timestamps as UTC text, including in publication scheduling queries.
    if isinstance(value, (float, int)):
        value = datetime.fromtimestamp(value, timezone.utc)
    else:
        value = datetime.fromisoformat(value)
        if value.tzinfo is None:
            value = value.replace(tzinfo=legacy_zone)
    value = value.astimezone(timezone.utc)
    precision = "seconds" if not value.microsecond else (
        "microseconds" if value.microsecond % 1000 else "milliseconds"
    )
    return value.isoformat(timespec=precision)


def hundredths(value):
    try:
        amount = Decimal(str(value)) * 100
        if not amount.is_finite() or not 0 <= amount <= 9_999_999_999 or amount != amount.to_integral_value():
            raise ValueError
        return int(amount)
    except (InvalidOperation, ValueError) as error:
        raise ImportFailure("amount must be nonnegative with up to two decimal places") from error


class Uploads:
    def __init__(self, destination, legacy_storage, objects):
        self.destination = destination
        self.private = legacy_storage / "private" if legacy_storage else None
        self.public = legacy_storage / "public" if legacy_storage else None
        self.objects = objects
        self.copied = set()

    def copy(self, key, *, disk="private", public_source=False, image_prefix=None, extensions=IMAGE_EXTENSIONS):
        if not isinstance(key, str) or "\\" in key or any(part in ("", ".", "..") for part in key.split("/")):
            raise ImportFailure("an upload path is not a relative storage key")
        if image_prefix:
            name = key.removeprefix(image_prefix)
            if (name == key or not SAFE_IMAGE_NAME.fullmatch(name)
                    or not name.lower().endswith(extensions)):
                raise ImportFailure("an image path or format is unsupported by the Rust app")

        roots = [self.public] if public_source else [self.private, self.public, self.objects]
        sources = []
        for root in filter(None, roots):
            root = root.resolve()
            source = (root / key).resolve()
            if not source.is_relative_to(root):
                raise ImportFailure("an upload points outside its storage root")
            if source.is_file():
                sources.append(source)
        if not sources:
            raise ImportFailure("a referenced upload is missing from the snapshot")
        if any(not filecmp.cmp(sources[0], source, shallow=False) for source in sources[1:]):
            raise ImportFailure("different files share the same storage key")

        target = self.destination / disk / key
        if target in self.copied:
            if not filecmp.cmp(sources[0], target, shallow=False):
                raise ImportFailure("different uploads map to the same destination")
            return
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(sources[0], target)
        self.copied.add(target)


def adapt_row(table, row, destination_columns, legacy_zone, uploads):
    result = {column: row[column] for column in destination_columns if column in row}
    if table == "users":
        result["name"] = " ".join(part.strip() for part in (row["firstname"], row["lastname"]) if part)
        if not result["name"]:
            raise ImportFailure("an account has no name")
        result["email"] = row["email"].strip().lower()
        if not BCRYPT.fullmatch(row["password"] or ""):
            raise ImportFailure("an account password hash is incompatible with Rust bcrypt")
        result.pop("remember_token", None)
        if avatar := row.get("avatar"):
            avatar = "avatars/" + avatar.removeprefix("avatars/")
            uploads.copy(avatar, public_source=True, image_prefix="avatars/")
            result["avatar"] = avatar
    elif table == "platform_settings":
        result["id"] = 1
    elif table == "publications" and (keywords := row.get("keywords")) and keywords.startswith("["):
        terms = json.loads(keywords)
        if isinstance(terms, list) and all(isinstance(term, str) for term in terms):
            result["keywords"] = ", ".join(terms)
    elif table == "galleys":
        result["remote_url"] = (row.get("remote_url") or "").strip() or None
        if not result["remote_url"] and not row.get("deleted_at") and (key := row.get("file_path")):
            if not key.startswith("galleys/"):
                raise ImportFailure("a galley path is outside the galleys directory")
            uploads.copy(key)
    elif table == "subscription_types":
        result["cost_minor"] = hundredths(row["cost"])
    elif table == "payments":
        result["amount_minor"] = hundredths(row["amount"])
        if (amount := row.get("refunded_amount")) is not None:
            result["refunded_amount_minor"] = hundredths(amount)
    elif table == "subscriptions":
        start = datetime.fromisoformat(row["date_start"]).date()
        end = datetime.fromisoformat(row["date_end"]).date()
        if end < start:
            raise ImportFailure("subscription ends before its start date")
        result["date_start"] = start.isoformat()
        result["date_end"] = end.isoformat()

    for column, value in result.items():
        if value is not None and destination_columns[column].lower() == "datetime":
            result[column] = timestamp(value, legacy_zone)
    if table == "journals" and row.get("theme_settings"):
        theme = json.loads(row["theme_settings"])
        branding = theme.get("branding", {}) if isinstance(theme, dict) else {}
        if isinstance(branding, dict) and (favicon := branding.get("favicon")):
            uploads.copy(favicon, disk="public", public_source=True,
                         image_prefix=f"journals/{row['id']}/branding/", extensions=(".png", ".ico"))

    for column, prefix in {
        "institutions": (("logo_path", "institutions/logos/"),),
        "journals": (("logo_path", "journals/logos/"), ("cover_image_path", "journals/covers/")),
    }.get(table, ()):
        if key := row.get(column):
            uploads.copy(key, disk="public", public_source=True, image_prefix=prefix)
    for column in {
        "issues": ("cover_image",),
        "manuscripts": ("manuscript_path", "final_pdf_path"),
        "publications": ("cover_image", "final_pdf_path"),
        "manuscript_revisions": ("manuscript_path",),
        "reviews": ("annotated_file_path",),
        "editorial_decisions": ("decision_file_path",),
    }.get(table, ()):
        if key := row.get(column):
            uploads.copy(key)
    return result


def insert(connection, table, row):
    field_names = ", ".join(map(identifier, row))
    placeholders = ", ".join("?" for _ in row)
    connection.execute(
        f"INSERT INTO {identifier(table)} ({field_names}) VALUES ({placeholders})",
        tuple(row.values()),
    )


def import_fortify_credentials(source, destination, legacy_zone, converter):
    source_columns = columns(source, "users")
    if "two_factor_secret" not in source_columns:
        return 0, 0
    if not FORTIFY_COLUMNS.issubset(source_columns):
        if source.execute("SELECT 1 FROM users WHERE coalesce(two_factor_secret, '') <> '' LIMIT 1").fetchone():
            raise ImportFailure("two-factor credentials have no confirmation or recovery code columns")
        return 0, 0
    if source.execute(
        "SELECT 1 FROM users WHERE two_factor_confirmed_at IS NOT NULL AND coalesce(two_factor_secret, '') = '' LIMIT 1"
    ).fetchone():
        raise ImportFailure("a two-factor account is missing its authenticator secret")
    records = source.execute(
        "SELECT id, two_factor_secret, two_factor_recovery_codes, two_factor_confirmed_at "
        "FROM users WHERE coalesce(two_factor_secret, '') <> '' ORDER BY id"
    ).fetchall()
    confirmed = [row for row in records if row["two_factor_confirmed_at"] is not None]
    unconfirmed = len(records) - len(confirmed)
    if not confirmed:
        return 0, unconfirmed
    if converter is None or not os.environ.get("SALIKSIKHUB_LEGACY_APP_KEY"):
        raise ImportFailure("confirmed two-factor accounts require --fortify-converter and SALIKSIKHUB_LEGACY_APP_KEY")
    if not os.environ.get("APP_KEY"):
        raise ImportFailure("set APP_KEY to the Rust destination key before importing two-factor accounts")
    if any(not row["two_factor_recovery_codes"] for row in confirmed):
        raise ImportFailure("a confirmed two-factor account is missing its recovery code data")

    try:
        timestamps = {row["id"]: timestamp(row["two_factor_confirmed_at"], legacy_zone) for row in confirmed}
    except (TypeError, ValueError) as error:
        raise ImportFailure("a confirmed two-factor account has an invalid confirmation timestamp") from error
    payload = [
        {"user_id": row["id"], "secret": row["two_factor_secret"], "recovery_codes": row["two_factor_recovery_codes"]}
        for row in confirmed
    ]
    result = subprocess.run(
        [str(converter.resolve(strict=True)), "legacy:fortify-credentials"],
        env={**os.environ, "DB_CONNECTION": "sqlite", "DATABASE_URL": "sqlite::memory:"},
        input=json.dumps(payload), capture_output=True, text=True, check=False,
    )
    if result.returncode != 0:
        raise ImportFailure("the Rust converter could not read the Fortify credentials with the supplied key and cipher")
    try:
        converted = json.loads(result.stdout)
        if len(converted) != len(confirmed) or {row["user_id"] for row in converted} != timestamps.keys():
            raise ImportFailure("the Rust converter returned a different set of accounts")
        for row in converted:
            insert(destination, "user_two_factor", {
                "user_id": row["user_id"], "secret": row["secret"], "recovery_codes": row["recovery_codes"],
                "last_used_step": -1, "confirmed_at": timestamps[row["user_id"]],
            })
    except (TypeError, KeyError, ValueError) as error:
        raise ImportFailure("the Rust converter returned invalid credential data") from error
    return len(converted), unconfirmed


def link_publications(destination):
    invalid = destination.execute("""
        SELECT m.id FROM manuscripts m LEFT JOIN publications p
            ON p.id = m.current_publication_id AND p.manuscript_id = m.id
        WHERE m.current_publication_id IS NOT NULL AND p.id IS NULL LIMIT 1
    """).fetchone()
    if invalid:
        raise ImportFailure(f"manuscripts row {invalid[0]}: current publication belongs to a different or missing manuscript")
    snapshots = destination.execute("""
        INSERT INTO publications (
            manuscript_id, version_stage, status, title, abstract, keywords, date_published,
            pages, final_pdf_path, created_at, updated_at
        )
        SELECT id, 'published', 'published', title, abstract, keywords, publication_date,
            page_range, final_pdf_path, COALESCE(published_at, created_at), updated_at
        FROM manuscripts m WHERE status IN ('published', 'published_online_first')
            AND NOT EXISTS (SELECT 1 FROM publications p WHERE p.manuscript_id = m.id)
    """).rowcount
    destination.execute("""
        UPDATE manuscripts AS m SET current_publication_id = COALESCE(
            (SELECT id FROM publications p WHERE p.manuscript_id = m.id AND p.deleted_at IS NULL
                AND (p.status = 'published' OR p.version_stage = 'retracted')
                ORDER BY version_major DESC, version_minor DESC, id DESC LIMIT 1),
            m.current_publication_id,
            (SELECT id FROM publications p WHERE p.manuscript_id = m.id
                ORDER BY version_major DESC, version_minor DESC, id DESC LIMIT 1)
        )
        WHERE m.status IN ('published', 'published_online_first')
            AND (m.current_publication_id IS NULL OR EXISTS (SELECT 1 FROM publications p
                WHERE p.id = m.current_publication_id AND p.status IN ('draft', 'queued')))
    """)
    destination.execute("""
        UPDATE publications AS p SET final_pdf_path = (
            SELECT final_pdf_path FROM manuscripts m WHERE m.current_publication_id = p.id
        )
        WHERE p.final_pdf_path IS NULL AND p.status = 'published'
            AND p.deleted_at IS NULL AND p.version_stage <> 'retracted'
            AND EXISTS (SELECT 1 FROM manuscripts m WHERE m.current_publication_id = p.id)
    """)
    destination.execute("""
        UPDATE manuscripts AS m SET current_publication_id = (
            SELECT id FROM publications p WHERE p.manuscript_id = m.id
                AND p.status IN ('draft', 'queued') AND p.deleted_at IS NULL
            ORDER BY version_major DESC, version_minor DESC, id DESC LIMIT 1
        )
        WHERE m.current_publication_id IS NULL AND m.status = 'ready_for_publication'
    """)
    destination.execute("""
        UPDATE manuscripts AS m SET title = COALESCE(p.title, m.title),
            abstract = COALESCE(p.abstract, m.abstract), keywords = COALESCE(p.keywords, m.keywords),
            page_range = COALESCE(p.pages, m.page_range), final_pdf_path = p.final_pdf_path
        FROM publications p WHERE m.current_publication_id = p.id
            AND p.status = 'published' AND p.deleted_at IS NULL AND p.version_stage <> 'retracted'
    """)
    destination.execute("""
        UPDATE manuscripts AS m SET title = COALESCE(p.title, m.title)
        FROM publications p WHERE m.current_publication_id = p.id
            AND p.deleted_at IS NULL AND p.version_stage = 'retracted'
    """)
    destination.execute("""
        UPDATE manuscripts AS m SET doi = (
            SELECT d.doi FROM dois d
            WHERE d.doiable_type = 'App\\Models\\Publication' AND d.doiable_id = m.current_publication_id
                AND d.status IN ('deposited', 'stale') AND d.deleted_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM manuscripts other WHERE LOWER(other.doi) = LOWER(d.doi))
            ORDER BY CASE d.status WHEN 'deposited' THEN 0 ELSE 1 END, d.id DESC LIMIT 1
        )
        WHERE (m.doi IS NULL OR TRIM(m.doi) = '') AND m.current_publication_id IS NOT NULL
    """)
    return snapshots


def import_usage(source, destination, source_tables, legacy_zone, omitted):
    insert_daily = """
        INSERT INTO article_usage (manuscript_id, date, article_views, full_text_requests)
        VALUES (?, ?, ?, ?) ON CONFLICT(manuscript_id, date) DO NOTHING
    """
    raw = "manuscript_statistics"
    if raw in source_tables:
        fields = columns(source, raw)
        selected = [identifier(field) for field in
                    ("manuscript_id", "metric_type", "metric_date", "metric_time", "accessed_at", "access_method")
                    if field in fields]
        counts = Counter()
        excluded = 0
        for event in source.execute(f"SELECT {', '.join(selected)} FROM {raw}"):
            row = dict(event)
            kind = row.get("metric_type")
            if kind not in ("investigation", "request") or row.get("access_method") in ("machine", "crawler"):
                excluded += 1
                continue
            try:
                if day := row.get("metric_date"):
                    day = date.fromisoformat(day).isoformat()
                else:
                    day = timestamp(row.get("metric_time") or row.get("accessed_at"), legacy_zone)[:10]
                manuscript = row["manuscript_id"]
                if not isinstance(manuscript, int) or manuscript < 1:
                    raise ValueError("invalid manuscript ID")
                counts[manuscript, day, kind] += 1
            except (KeyError, TypeError, ValueError, OverflowError):
                excluded += 1
        keys = sorted({(manuscript, day) for manuscript, day, _ in counts})
        destination.executemany(insert_daily, (
            (manuscript, day, counts[manuscript, day, "investigation"], counts[manuscript, day, "request"])
            for manuscript, day in keys
        ))
        if excluded:
            omitted["usage_events_excluded"] = excluded

    aggregated = "manuscript_statistics_aggregated"
    if aggregated in source_tables:
        totals = source.execute(f"""
            SELECT manuscript_id, date, total_investigations, total_requests FROM {aggregated}
            WHERE period_type = 'daily' AND (total_investigations > 0 OR total_requests > 0)
        """)
        try:
            destination.executemany(insert_daily, (
                (manuscript, date.fromisoformat(day).isoformat(), views, requests)
                for manuscript, day, views, requests in totals
            ))
        except (TypeError, ValueError) as error:
            raise ImportFailure("a daily legacy usage rollup has an invalid date") from error
        if non_daily := source.execute(f"SELECT COUNT(*) FROM {aggregated} WHERE period_type <> 'daily'").fetchone()[0]:
            omitted["non_daily_usage_rollups"] = non_daily
    return count(destination, "article_usage")


def import_rows(source, destination, legacy_zone, uploads, converter):
    source_tables = tables(source)
    missing = REQUIRED_SOURCE_TABLES - source_tables
    if missing:
        raise ImportFailure("legacy schema is missing " + ", ".join(sorted(missing)))
    target_tables = tables(destination)
    if missing := (set(TABLES) | {"user_two_factor", "article_usage", "review_rounds"}) - target_tables:
        raise ImportFailure("Rust template needs migrations for " + ", ".join(sorted(missing)))
    for table in sorted(target_tables - {"migrations", "expertises"}):
        if count(destination, table):
            raise ImportFailure(f"Rust template already contains rows in {table}")
    if "platform_settings" in source_tables and count(source, "platform_settings") > 1:
        raise ImportFailure("the legacy snapshot has multiple platform settings rows")

    fallback_expertises = []
    if "expertises" in source_tables and count(source, "expertises"):
        fallback_expertises = destination.execute(
            "SELECT name, slug, created_at, updated_at FROM expertises"
        ).fetchall()
        destination.execute("DELETE FROM expertises")

    imported = {}
    omitted = {}
    omitted_columns = {}
    for table in TABLES:
        if table not in source_tables:
            continue
        target_columns = columns(destination, table)
        legacy_only = set(columns(source, table)) - target_columns.keys()
        if table == "users":
            legacy_only -= FORTIFY_COLUMNS
        if table == "subscription_types":
            legacy_only.discard("cost")
        if table == "payments":
            legacy_only -= {"amount", "refunded_amount"}
        for column in sorted(legacy_only):
            if source.execute(
                f"SELECT 1 FROM {identifier(table)} WHERE {identifier(column)} IS NOT NULL LIMIT 1"
            ).fetchone():
                omitted_columns.setdefault(table, []).append(column)
        transferred = 0
        for source_row in source.execute(f"SELECT * FROM {identifier(table)}"):
            row = dict(source_row)
            if table == "notifications" and row.get("notifiable_type") != "App\\Models\\User":
                omitted["non_user_notifications"] = omitted.get("non_user_notifications", 0) + 1
                continue
            try:
                if row.get("id") is None:
                    raise ImportFailure("missing primary key")
                converted = adapt_row(table, row, target_columns, legacy_zone, uploads)
                insert(destination, table, converted)
            except (ImportFailure, sqlite3.IntegrityError) as error:
                raise ImportFailure(f"{table} row {row.get('id', '?')}: {error}") from error
            except (KeyError, TypeError, ValueError, OSError) as error:
                raise ImportFailure(f"{table} row {row.get('id', '?')}: invalid metadata or unreadable file") from error
            transferred += 1
        imported[table] = transferred

    destination.execute("""
        WITH payment_journals AS (
            SELECT p.id AS payment_id, m.journal_id
            FROM payments p JOIN manuscripts m ON m.id = p.manuscript_id
            WHERE m.journal_id IS NOT NULL
            UNION
            SELECT s.payment_id, t.journal_id
            FROM subscriptions s JOIN subscription_types t ON t.id = s.subscription_type_id
            WHERE s.payment_id IS NOT NULL AND t.journal_id IS NOT NULL
        ), identified AS (
            SELECT payment_id, MIN(journal_id) AS journal_id
            FROM payment_journals GROUP BY payment_id HAVING COUNT(*) = 1
        )
        UPDATE payments SET journal_id = (
            SELECT identified.journal_id FROM identified WHERE identified.payment_id = payments.id
        )
    """)
    # Execute separately to avoid sqlite3.executescript committing the import transaction.
    for statement in Path(__file__).with_name("legacy_review_rounds.sql").read_text(encoding="utf-8").split(";"):
        if statement.strip():
            destination.execute(statement)
    snapshots = link_publications(destination)
    if source_tables & LEGACY_USAGE_TABLES:
        imported["article_usage"] = import_usage(source, destination, source_tables, legacy_zone, omitted)
    confirmed, unconfirmed = import_fortify_credentials(source, destination, legacy_zone, converter)
    imported["user_two_factor"] = confirmed
    if unconfirmed:
        omitted["unconfirmed_two_factor_setups"] = unconfirmed
    for expertise in fallback_expertises:
        destination.execute(
            "INSERT INTO expertises (name, slug, created_at, updated_at) VALUES (?, ?, ?, ?) ON CONFLICT DO NOTHING",
            expertise,
        )
    if not destination.execute("SELECT 1 FROM users WHERE role = 'super_admin' LIMIT 1").fetchone():
        raise ImportFailure("the legacy snapshot has no platform administrator")
    if not imported.get("platform_settings"):
        insert(destination, "platform_settings", {"id": 1, "platform_name": "SaliksikHub"})
    if violation := destination.execute("PRAGMA foreign_key_check").fetchone():
        raise ImportFailure(f"{violation[0]} row {violation[1]}: missing reference to {violation[2]}")

    for table in sorted(source_tables - set(TABLES) - RUNTIME_TABLES - LEGACY_USAGE_TABLES):
        if rows := count(source, table):
            omitted[table] = rows
    return {
        "imported_rows": imported,
        "publication_snapshots_created": snapshots,
        "unported_tables_or_records": omitted,
        "unported_populated_columns": omitted_columns,
        "files_copied": len(uploads.copied),
        "unassigned_issues": destination.execute("SELECT count(*) FROM issues WHERE journal_id IS NULL").fetchone()[0],
        "unassigned_manuscripts": destination.execute(
            "SELECT count(*) FROM manuscripts WHERE journal_id IS NULL"
        ).fetchone()[0],
        "generated_platform_settings": not imported.get("platform_settings"),
    }


def build_bundle(args, bundle):
    app_storage = bundle / "storage" / "app"
    app_storage.mkdir(parents=True)
    uploads = Uploads(app_storage, args.storage, args.objects)
    with (closing(open_snapshot(args.source)) as source,
          closing(open_snapshot(args.template)) as template,
          closing(sqlite3.connect(app_storage / "database.sqlite")) as destination):
        template.backup(destination)
        source.row_factory = sqlite3.Row
        source.execute("BEGIN")
        # Deferral permits menu parents to have higher IDs than their children.
        destination.execute("PRAGMA foreign_keys = ON")
        destination.execute("BEGIN")
        destination.execute("PRAGMA defer_foreign_keys = ON")
        report = import_rows(source, destination, ZoneInfo(args.timezone), uploads, args.fortify_converter)
        destination.commit()
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, required=True, help="legacy PHP SQLite snapshot")
    parser.add_argument("--template", type=Path, required=True, help="empty, migrated Rust SQLite database")
    parser.add_argument("--storage", type=Path, help="legacy storage/app directory containing private and public")
    parser.add_argument("--objects", type=Path, help="local mirror of legacy object storage keys")
    parser.add_argument("--timezone", default="UTC", help="legacy APP_TIMEZONE for timestamps without an offset")
    parser.add_argument("--fortify-converter", type=Path, help="built Rust binary for converting two-factor credentials")
    parser.add_argument("--output", type=Path, help="new bundle directory to retain after verification")
    args = parser.parse_args()
    try:
        if args.output is not None and args.output.exists():
            raise ImportFailure("output directory already exists")
        parent = args.output.parent if args.output is not None else None
        with TemporaryDirectory(prefix=".saliksikhub-import-", dir=parent) as temporary:
            bundle = Path(temporary) / "bundle"
            bundle.mkdir(mode=0o700)
            report = build_bundle(args, bundle)
            report_json = json.dumps(report, indent=2) + "\n"
            if args.output is not None:
                (bundle / "report.json").write_text(report_json, encoding="utf-8")
                if args.output.exists() or args.output.is_symlink():
                    raise ImportFailure("output directory already exists")
                bundle.rename(args.output)
        print(report_json, end="")
    except (ImportFailure, OSError, sqlite3.Error, ZoneInfoNotFoundError) as error:
        print(f"Legacy import failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
