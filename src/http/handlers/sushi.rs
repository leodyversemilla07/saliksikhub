use std::collections::BTreeMap;

use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::time::civil::Date;
use serde::Serialize;
use serde_json::{Map, Value, json};
use subtle::ConstantTimeEq;

use crate::config::services::Sushi;
use crate::counter::{customer_id, key_hash, month, valid_requestor};

use super::metadata;

const BASE: &str = "/api/sushi/r51";
const RELEASE: &str = "5.1";
const METRICS: [&str; 4] = [
    "Total_Item_Investigations",
    "Unique_Item_Investigations",
    "Total_Item_Requests",
    "Unique_Item_Requests",
];

#[derive(Clone, Copy, PartialEq)]
enum Report {
    Title,
    JournalRequests,
    JournalAccess,
    JournalYear,
    Item,
    ArticleRequests,
}

impl Report {
    const AVAILABLE: [Self; 6] = [
        Self::Title,
        Self::JournalRequests,
        Self::JournalAccess,
        Self::JournalYear,
        Self::Item,
        Self::ArticleRequests,
    ];

    fn details(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Title => ("TR", "Title Report", "Journal investigations and full-text requests."),
            Self::JournalRequests => (
                "TR_J1",
                "Journal Requests (Controlled)",
                "Requests for controlled journal content.",
            ),
            Self::JournalAccess => (
                "TR_J3",
                "Journal Usage by Access Type",
                "Investigations and requests by access type.",
            ),
            Self::JournalYear => (
                "TR_J4",
                "Journal Requests by YOP (Controlled)",
                "Controlled content requests by publication year.",
            ),
            Self::Item => ("IR", "Item Report", "Article investigations and full-text requests."),
            Self::ArticleRequests => (
                "IR_A1",
                "Journal Article Requests",
                "Full-text requests for individual articles.",
            ),
        }
    }

    fn items(self) -> bool {
        matches!(self, Self::Item | Self::ArticleRequests)
    }
    fn standard(self) -> bool {
        !matches!(self, Self::Title | Self::Item)
    }
    fn controlled(self) -> bool {
        matches!(self, Self::JournalRequests | Self::JournalYear)
    }
    fn requests_only(self) -> bool {
        self.controlled() || self == Self::ArticleRequests
    }
    fn data_type(self) -> &'static str {
        if self.items() { "Article" } else { "Journal" }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct Exception {
    code: u16,
    message: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<String>,
}

impl Exception {
    fn new(code: u16, message: &'static str) -> Self {
        Self {
            code,
            message,
            data: None,
        }
    }

    fn data(mut self, data: impl Into<String>) -> Self {
        self.data = Some(data.into());
        self
    }
}

pub struct Failure(u16, Exception);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (
            laravel::http::StatusCode::from_u16(self.0).expect("valid SUSHI HTTP status"),
            Json(self.1),
        )
            .with_header("cache-control", "private, no-store")
    }
}

impl From<laravel::Error> for Failure {
    fn from(error: laravel::Error) -> Self {
        tracing::error!(?error, "SUSHI report query failed");
        Self(503, Exception::new(1000, "Service Not Available"))
    }
}

type SushiResult<T> = Result<T, Failure>;
type Args = BTreeMap<String, String>;

#[derive(db::FromRow)]
struct Customer {
    id: i64,
    name: String,
    api_key_hash: String,
}

pub async fn status() -> Json<Value> {
    let config = laravel::config();
    let mut document = json!({"Description": format!("COUNTER SUSHI API for {}", config.app.name), "Service_Active": true, "Alerts": []});
    if let Some(url) = &config.section::<Sushi>().registry_url {
        document["Registry_URL"] = json!(url);
    }
    Json(document)
}

pub async fn members(request: Request) -> SushiResult<Response> {
    let args = args(&request)?;
    let customer = customer(&request, &args).await?;
    Ok(private(
        json!([{"Customer_ID": customer_id(customer.id), "Requestor_ID": args["requestor_id"], "Name": customer.name}]),
    ))
}

pub async fn reports(request: Request) -> SushiResult<Response> {
    let args = args(&request)?;
    customer(&request, &args).await?;
    let available = available().await?;
    let rows: Vec<_> = Report::AVAILABLE
        .iter()
        .map(|report| {
            let (id, name, description) = report.details();
            let mut row = json!({ "Report_ID": id, "Report_Name": name, "Report_Description": description,
            "Release": RELEASE, "Path": format!("{BASE}/reports/{}", id.to_ascii_lowercase()) });
            if available.first <= available.last {
                row["First_Month_Available"] = json!(label(available.first));
                row["Last_Month_Available"] = json!(label(available.last));
            }
            row
        })
        .collect();
    Ok(private(json!(rows)))
}

pub async fn show(Params(id): Params<String>, request: Request) -> SushiResult<Response> {
    let args = args(&request)?;
    let customer = customer(&request, &args).await?;
    let report = Report::AVAILABLE
        .into_iter()
        .find(|report| report.details().0.eq_ignore_ascii_case(&id))
        .ok_or_else(|| {
            Failure(
                404,
                Exception::new(1030, "Insufficient Information to Process Request").data("Unknown report path"),
            )
        })?;
    let mut warnings = Vec::new();
    let period = Period::parse(&args, available().await?, &mut warnings)?;
    let filters = Filters::parse(report, &args, &mut warnings);
    let items = if period.start <= period.end {
        report_items(customer.id, report, period, &filters).await?
    } else {
        Vec::new()
    };
    if items.is_empty() && period.start <= period.end {
        warnings.push(Exception::new(3030, "No Usage Available for Requested Dates"));
    }
    let header = report_header(report, &customer, period, &filters, warnings)?;
    Ok(private(json!({"Report_Header": header, "Report_Items": items})))
}

fn private(data: Value) -> Response {
    Json(data)
        .with_header("cache-control", "private, no-store")
        .with_header("referrer-policy", "no-referrer")
}

fn args(request: &Request) -> SushiResult<Args> {
    let mut args = Args::new();
    for (key, value) in url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes()) {
        if args.insert(key.into_owned(), value.into_owned()).is_some() {
            return Err(missing("Duplicate query argument"));
        }
    }
    Ok(args)
}

async fn customer(request: &Request, args: &Args) -> SushiResult<Customer> {
    if laravel::config().app.env.is_production() && !request.is_secure() {
        return Err(missing("Use HTTPS for SUSHI credentials"));
    }
    let id = args
        .get("customer_id")
        .ok_or_else(|| missing("customer_id is required"))?;
    let requestor = args
        .get("requestor_id")
        .ok_or_else(|| missing("requestor_id is required"))?;
    if id == "0000000000000000" {
        return Err(Failure(403, Exception::new(2011, "Global Reports Not Supported")));
    }
    let invalid = || Failure(401, Exception::new(2020, "APIKey Invalid"));
    let key = request
        .header("x-api-key")
        .or_else(|| args.get("api_key").map(String::as_str))
        .ok_or_else(invalid)?;
    if key.len() != 48 || !valid_requestor(requestor) {
        return Err(invalid());
    }
    let institution = id
        .strip_prefix("institution-")
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|value| *value > 0 && customer_id(*value) == *id)
        .ok_or_else(invalid)?;
    let customer: Customer = db::table("sushi_credentials")
        .join(
            "institutions",
            col("institutions.id").eq(col("sushi_credentials.institution_id")),
        )
        .filter(
            col("institutions.id").eq(institution)
                & col("institutions.is_active").eq(true)
                & col("requestor_id").eq(requestor),
        )
        .select(["institutions.id", "institutions.name", "sushi_credentials.api_key_hash"])
        .first()
        .await?
        .ok_or_else(invalid)?;
    if !bool::from(customer.api_key_hash.as_bytes().ct_eq(key_hash(key).as_bytes())) {
        return Err(invalid());
    }
    Ok(customer)
}

fn missing(field: &str) -> Failure {
    Failure(
        400,
        Exception::new(1030, "Insufficient Information to Process Request").data(field),
    )
}

#[derive(Clone, Copy)]
struct Available {
    first: Date,
    last: Date,
}

async fn available() -> laravel::Result<Available> {
    let today = laravel::now().date();
    let started: Option<Date> = db::table("counter_reporting_start")
        .filter(col("id").eq(1))
        .value("date")
        .await?;
    let first = month(started.unwrap_or(today)).checked_add(1.month())?;
    let last = month(today).yesterday()?;
    Ok(Available { first, last })
}

#[derive(Clone, Copy)]
struct Period {
    requested_start: Date,
    requested_end: Date,
    start: Date,
    end: Date,
}

impl Period {
    fn parse(args: &Args, available: Available, warnings: &mut Vec<Exception>) -> SushiResult<Self> {
        let start = args
            .get("begin_date")
            .ok_or_else(|| missing("begin_date is required"))?;
        let end = args.get("end_date").ok_or_else(|| missing("end_date is required"))?;
        let invalid = || {
            Failure(
                400,
                Exception::new(3020, "Invalid Date Arguments")
                    .data("Use calendar months in YYYY-MM or full first and last dates in YYYY-MM-DD."),
            )
        };
        let (start, end) = (
            parse_month(start, false).ok_or_else(invalid)?,
            parse_month(end, true).ok_or_else(invalid)?,
        );
        if start > end || start > available.last {
            return Err(invalid());
        }
        if start < available.first {
            warnings.push(
                Exception::new(3032, "Usage No Longer Available for Requested Dates")
                    .data(format!("First complete tracking month is {}", label(available.first))),
            );
        }
        if end > available.last {
            warnings.push(
                Exception::new(3031, "Usage Not Ready for Requested Dates")
                    .data(format!("Last completed month is {}", label(available.last))),
            );
        }
        Ok(Self {
            requested_start: start,
            requested_end: end,
            start: start.max(available.first),
            end: end.min(available.last),
        })
    }
}

fn parse_month(value: &str, end: bool) -> Option<Date> {
    let date: Date = match value.len() {
        7 => format!("{value}-01").parse().ok()?,
        10 => value.parse().ok()?,
        _ => return None,
    };
    let boundary = if end {
        month(date).checked_add(1.month()).ok()?.yesterday().ok()?
    } else {
        month(date)
    };
    if date.year() > 0
        && ((value.len() == 7 && label(date) == value) || (date == boundary && date.to_string() == value))
    {
        Some(boundary)
    } else {
        None
    }
}

fn label(date: Date) -> String {
    format!("{:04}-{:02}", date.year(), date.month())
}

#[derive(Default)]
struct Filters {
    access: Vec<&'static str>,
    metrics: Vec<&'static str>,
    years: Vec<(i32, i32)>,
    show: Vec<&'static str>,
    include_parent: bool,
    applied: Map<String, Value>,
}

impl Filters {
    fn parse(report: Report, args: &Args, warnings: &mut Vec<Exception>) -> Self {
        let mut filters = Self::default();
        if report.standard() {
            filters.applied.insert("Data_Type".into(), json!([report.data_type()]));
            filters.applied.insert("Access_Method".into(), json!(["Regular"]));
            filters.show = match report {
                Report::JournalAccess => vec!["Access_Type"],
                Report::JournalYear => vec!["YOP"],
                _ => Vec::new(),
            };
        }
        filters.metrics = if report.requests_only() {
            METRICS[2..].to_vec()
        } else {
            METRICS.to_vec()
        };
        if report.requests_only() || report == Report::JournalAccess {
            filters.applied.insert("Metric_Type".into(), json!(filters.metrics));
        }
        if report.controlled() {
            filters.access = vec!["Controlled"];
            filters.applied.insert("Access_Type".into(), json!(filters.access));
        }
        for (key, value) in args {
            let label = key.as_str();
            match label {
                "customer_id" | "requestor_id" | "api_key" | "begin_date" | "end_date" => {}
                "platform" if value == &laravel::config().app.name => {
                    filters.applied.insert("Platform".into(), json!(value));
                }
                "platform" => warnings.push(invalid_filter(label)),
                "data_type" if !report.standard() => {
                    if value == report.data_type() {
                        filters.applied.insert("Data_Type".into(), json!([value]));
                    } else {
                        warnings.push(invalid_filter(label));
                    }
                }
                "access_method" if !report.standard() => {
                    if value == "Regular" {
                        filters.applied.insert("Access_Method".into(), json!([value]));
                    } else {
                        warnings.push(invalid_filter(label));
                    }
                }
                "access_type" if !report.standard() => {
                    if let Some(values) = option_list(value, &["Controlled", "Open", "Free_To_Read"]) {
                        filters.applied.insert("Access_Type".into(), json!(values));
                        filters.access = values;
                    } else {
                        warnings.push(invalid_filter(label));
                    }
                }
                "metric_type" if !report.standard() => {
                    if let Some(values) = option_list(value, &METRICS) {
                        filters.applied.insert("Metric_Type".into(), json!(values));
                        filters.metrics = values;
                    } else {
                        warnings.push(invalid_filter(label));
                    }
                }
                "yop" if !report.standard() => {
                    if let Some(years) = value.split('|').map(year_span).collect::<Option<Vec<_>>>() {
                        filters.applied.insert("YOP".into(), json!(value));
                        filters.years = years;
                    } else {
                        warnings.push(invalid_filter(label));
                    }
                }
                "attributes_to_show" if !report.standard() => {
                    if let Some(values) = option_list(value, &["Access_Type", "Access_Method", "YOP"]) {
                        filters.show = values;
                    } else {
                        warnings.push(invalid_attribute(label));
                    }
                }
                "include_parent_details" if report == Report::Item => match value.as_str() {
                    "True" | "true" => filters.include_parent = true,
                    "False" | "false" => {}
                    _ => warnings.push(invalid_attribute(label)),
                },
                "include_component_details" if report.items() && value.eq_ignore_ascii_case("true") => {
                    warnings.push(Exception::new(3063, "Components Not Supported"));
                }
                "include_component_details" if report.items() && value.eq_ignore_ascii_case("false") => {}
                "granularity" if value == "Month" => {}
                "granularity" => warnings.push(invalid_attribute(label)),
                _ => warnings.push(Exception::new(3050, "Parameter Not Recognized in this Context").data(label)),
            }
        }
        filters
    }
}

fn invalid_filter(name: &str) -> Exception {
    Exception::new(3060, "Invalid ReportFilter Value").data(name)
}

fn invalid_attribute(name: &str) -> Exception {
    Exception::new(3062, "Invalid ReportAttribute Value").data(name)
}

fn option_list(value: &str, supported: &[&'static str]) -> Option<Vec<&'static str>> {
    let mut result: Vec<_> = value
        .split('|')
        .map(|value| supported.iter().copied().find(|item| *item == value))
        .collect::<Option<_>>()?;
    result.sort_unstable();
    result.dedup();
    Some(result)
}

fn year_span(value: &str) -> Option<(i32, i32)> {
    let (first, last) = value.split_once('-').unwrap_or((value, value));
    let year = |value: &str| {
        if value.len() == 4 && value.bytes().all(|ch| ch.is_ascii_digit()) {
            value.parse::<i32>().ok().filter(|year| *year != 0)
        } else {
            None
        }
    };
    let (first, last) = (year(first)?, year(last)?);
    (first <= last).then_some((first, last))
}

fn report_header(
    report: Report,
    customer: &Customer,
    period: Period,
    filters: &Filters,
    warnings: Vec<Exception>,
) -> SushiResult<Value> {
    let app = laravel::config();
    let (id, name, _) = report.details();
    let mut applied = filters.applied.clone();
    let (start, end) = if period.start <= period.end {
        (period.start, period.end)
    } else {
        (period.requested_start, period.requested_end)
    };
    applied.insert("Begin_Date".into(), json!(start));
    applied.insert("End_Date".into(), json!(end));
    let created = laravel::now()
        .timestamp()
        .round(laravel::time::Unit::Second)
        .map_err(laravel::Error::from)?;
    let mut header = json!({ "Report_ID": id, "Report_Name": name, "Release": RELEASE, "Institution_Name": customer.name,
        "Institution_ID": {"Proprietary": [customer_id(customer.id)]}, "Created": created.to_string(), "Created_By": app.app.name,
        "Report_Filters": applied });
    if let Some(url) = &app.section::<Sushi>().registry_url {
        header["Registry_Record"] = json!(url);
    }
    if !filters.show.is_empty() || filters.include_parent {
        let mut attributes = Map::new();
        if !filters.show.is_empty() {
            attributes.insert("Attributes_To_Show".into(), json!(filters.show));
        }
        if filters.include_parent {
            attributes.insert("Include_Parent_Details".into(), json!("True"));
        }
        header["Report_Attributes"] = Value::Object(attributes);
    }
    if !warnings.is_empty() {
        header["Exceptions"] = json!(warnings);
    }
    Ok(header)
}

#[derive(db::FromRow)]
struct Rollup {
    manuscript_id: i64,
    article: String,
    doi: Option<String>,
    published: Option<Date>,
    journal_id: i64,
    journal: String,
    issn: Option<String>,
    eissn: Option<String>,
    publisher: String,
    usage_month: String,
    access_type: String,
    total_investigations: i64,
    unique_investigations: i64,
    total_requests: i64,
    unique_requests: i64,
}

#[derive(Default, PartialEq, Eq, PartialOrd, Ord)]
struct Dimensions {
    access: Option<String>,
    year: Option<i32>,
}

struct ReportItem {
    metadata: Value,
    performances: BTreeMap<Dimensions, MonthlyPerformance>,
}

type MonthlyPerformance = BTreeMap<&'static str, BTreeMap<String, i64>>;

impl ReportItem {
    fn new(row: &Rollup, report: Report) -> Self {
        let app = laravel::config();
        let mut metadata = json!({"Publisher": row.publisher, "Platform": app.app.name});
        if report.items() {
            metadata["Item"] = json!(row.article);
            metadata["Item_ID"] = json!({"Proprietary": format!("article-{}", row.manuscript_id), "URI": metadata::resource_url(row.manuscript_id)});
            if let Some(doi) = row.doi.as_deref().and_then(metadata::normalize_doi) {
                metadata["Item_ID"]["DOI"] = json!(doi);
            }
        } else {
            metadata["Title"] = json!(row.journal);
            metadata["Item_ID"] = journal_ids(row);
        }
        Self {
            metadata,
            performances: BTreeMap::new(),
        }
    }

    fn finish(mut self, report: Report, filters: &Filters) -> Value {
        let attributes: Vec<_> = self
            .performances
            .into_iter()
            .map(|(dimensions, counts)| {
                let mut row = json!({ "Data_Type": report.data_type(), "Performance": counts });
                if let Some(access) = dimensions.access {
                    row["Access_Type"] = json!(access);
                }
                if let Some(year) = dimensions.year {
                    row["YOP"] = json!(format!("{year:04}"));
                }
                if filters.show.contains(&"Access_Method") {
                    row["Access_Method"] = json!("Regular");
                }
                row
            })
            .collect();
        self.metadata["Attribute_Performance"] = json!(attributes);
        self.metadata
    }
}

fn journal_ids(row: &Rollup) -> Value {
    let mut ids = json!({"Proprietary": format!("journal-{}", row.journal_id)});
    if let Some(value) = row.issn.as_deref().filter(|value| !value.trim().is_empty()) {
        ids["Print_ISSN"] = json!(value);
    }
    if let Some(value) = row.eissn.as_deref().filter(|value| !value.trim().is_empty()) {
        ids["Online_ISSN"] = json!(value);
    }
    ids
}

async fn report_items(
    institution: i64,
    report: Report,
    period: Period,
    filters: &Filters,
) -> laravel::Result<Vec<Value>> {
    let rows: Vec<Rollup> = db::table("counter_daily_usage as u")
        .join("manuscripts as m", col("m.id").eq(col("u.manuscript_id")))
        .join(
            "journals as j",
            col("j.id").eq(col("u.journal_id")) & col("j.institution_id").eq(col("u.institution_id")),
        )
        .join("institutions as i", col("i.id").eq(col("u.institution_id")))
        .filter(col("u.institution_id").eq(institution) & col("u.date").ge(period.start) & col("u.date").le(period.end))
        .select([
            "u.manuscript_id",
            "u.journal_id",
            "j.issn",
            "j.eissn",
            "m.doi",
            "u.access_type",
        ])
        .add_select([
            col("m.title").alias("article"),
            col("m.publication_date").alias("published"),
            col("j.name").alias("journal"),
            col("i.name").alias("publisher"),
        ])
        .add_select([
            db::raw!("SUBSTR(CAST(u.date AS TEXT), 1, 7)").alias("usage_month"),
            db::raw!("CAST(SUM(u.total_investigations) AS BIGINT)").alias("total_investigations"),
            db::raw!("CAST(SUM(u.unique_investigations) AS BIGINT)").alias("unique_investigations"),
            db::raw!("CAST(SUM(u.total_requests) AS BIGINT)").alias("total_requests"),
            db::raw!("CAST(SUM(u.unique_requests) AS BIGINT)").alias("unique_requests"),
        ])
        .group_by([
            "u.manuscript_id",
            "u.journal_id",
            "j.issn",
            "j.eissn",
            "m.doi",
            "u.access_type",
            "m.title",
            "m.publication_date",
            "j.name",
            "i.name",
            "usage_month",
        ])
        .get()
        .await?;

    let mut items: BTreeMap<(i64, i64), ReportItem> = BTreeMap::new();
    let mut parents: BTreeMap<i64, Value> = BTreeMap::new();
    for row in rows {
        let year = row.published.map_or(1, |date| i32::from(date.year()));
        if (!filters.access.is_empty() && !filters.access.contains(&row.access_type.as_str()))
            || (!filters.years.is_empty()
                && !filters
                    .years
                    .iter()
                    .any(|(first, last)| (*first..=*last).contains(&year)))
        {
            continue;
        }
        let counts = METRICS.into_iter().zip([
            row.total_investigations,
            row.unique_investigations,
            row.total_requests,
            row.unique_requests,
        ]);
        let mut counts = counts
            .filter(|(metric, count)| *count > 0 && filters.metrics.contains(metric))
            .peekable();
        if counts.peek().is_none() {
            continue;
        }
        let article = if report.items() { row.manuscript_id } else { 0 };
        let item = items
            .entry((row.journal_id, article))
            .or_insert_with(|| ReportItem::new(&row, report));
        if filters.include_parent {
            parents.entry(row.journal_id).or_insert_with(
                || json!({ "Title": row.journal, "Data_Type": "Journal", "Item_ID": journal_ids(&row), "Items": [] }),
            );
        }
        let dimensions = Dimensions {
            access: filters.show.contains(&"Access_Type").then_some(row.access_type),
            year: filters.show.contains(&"YOP").then_some(year),
        };
        let performance = item.performances.entry(dimensions).or_default();
        for (metric, count) in counts {
            *performance
                .entry(metric)
                .or_default()
                .entry(row.usage_month.clone())
                .or_default() += count;
        }
    }
    if !filters.include_parent {
        return Ok(items.into_values().map(|item| item.finish(report, filters)).collect());
    }
    for ((journal, _), item) in items {
        parents.get_mut(&journal).expect("each item has a journal parent")["Items"]
            .as_array_mut()
            .expect("parent items are an array")
            .push(item.finish(report, filters));
    }
    Ok(parents.into_values().collect())
}
