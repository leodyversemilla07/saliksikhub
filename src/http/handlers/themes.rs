use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use serde::Serialize;
use serde_json::{Value, json};

use super::administration;
use crate::models::User;

const COLORS: [(&str, &str); 10] = [
    ("primary", "#2563eb"),
    ("primary_foreground", "#ffffff"),
    ("secondary", "#64748b"),
    ("secondary_foreground", "#ffffff"),
    ("accent", "#f59e0b"),
    ("background", "#ffffff"),
    ("foreground", "#0f172a"),
    ("muted", "#f1f5f9"),
    ("muted_foreground", "#64748b"),
    ("border", "#e2e8f0"),
];

const FONTS: [&str; 19] = [
    "Inter",
    "Roboto",
    "Open Sans",
    "Lato",
    "Montserrat",
    "Source Sans Pro",
    "Poppins",
    "Nunito",
    "Raleway",
    "PT Sans",
    "Merriweather",
    "Playfair Display",
    "Lora",
    "Source Serif Pro",
    "Georgia",
    "Times New Roman",
    "Arial",
    "Helvetica",
    "system-ui",
];

#[laravel::input]
#[derive(Serialize)]
pub struct Colors {
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    primary: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    primary_foreground: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    secondary: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    secondary_foreground: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    accent: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    background: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    foreground: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    muted: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    muted_foreground: Option<String>,
    #[validate(regex(r"\A#[0-9a-fA-F]{6}\z"))]
    border: Option<String>,
}

#[laravel::input]
#[derive(Serialize)]
pub struct Typography {
    #[validate(max_length(100))]
    font_family: Option<String>,
    #[validate(max_length(100))]
    heading_font: Option<String>,
    base_size: Option<String>,
}

#[laravel::input]
#[derive(Serialize)]
pub struct Layout {
    #[validate(one_of("default", "centered", "minimal"))]
    header_style: Option<String>,
    #[validate(one_of("default", "minimal", "expanded"))]
    footer_style: Option<String>,
    max_width: Option<String>,
}

#[laravel::input]
#[derive(Serialize)]
pub struct Branding {
    show_institution_logo: Option<bool>,
    show_journal_name: Option<bool>,
}

#[laravel::input]
#[derive(Serialize)]
#[validate(authenticated)]
pub struct Settings {
    colors: Option<Colors>,
    typography: Option<Typography>,
    layout: Option<Layout>,
    branding: Option<Branding>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Favicon {
    #[validate(required, mimes("png", "ico"), max_kilobytes(512))]
    favicon: UploadedFile,
}

pub async fn edit(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Page> {
    let journal = administration::for_journal(&user, id).await?;
    let theme = presentation(id).await?;
    Ok(inertia::render(
        "AdminTheme",
        props! { journal => journal, theme => theme, fonts => FONTS },
    ))
}

pub async fn update(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Valid(settings): Valid<Settings>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    validate_settings(&settings)?;
    let changes = serde_json::to_value(settings)?;
    db::transaction(async |_| {
        let mut theme = load(journal, true).await?;
        merge(&mut theme, changes);
        save(journal, &theme).await
    })
    .await?;
    Ok(redirect_to_theme(journal))
}

pub async fn reset(user: Authenticated<User>, Params(journal): Params<i64>) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    let old = db::transaction(async |_| {
        let previous = load(journal, true).await?;
        db::table("journals")
            .filter(col("id").eq(journal))
            .update(values! {
                theme_settings: None::<String>, updated_at: laravel::now().timestamp(),
            })
            .await?;
        Ok(previous)
    })
    .await?;
    if let Some(path) = favicon_path(journal, &old) {
        remove_favicon(path).await;
    }
    Ok(redirect_to_theme(journal))
}

pub async fn upload_favicon(
    user: Authenticated<User>,
    Params(journal): Params<i64>,
    Valid(form): Valid<Favicon>,
) -> laravel::Result<Redirect> {
    administration::for_journal(&user, journal).await?;
    let path = form
        .favicon
        .store(format!("journals/{journal}/branding"))
        .disk("public")
        .await?;
    let outcome = db::transaction(async |_| {
        let mut theme = load(journal, true).await?;
        let previous = favicon_path(journal, &theme).map(str::to_owned);
        merge(&mut theme, json!({ "branding": { "favicon": path } }));
        save(journal, &theme).await?;
        Ok(previous)
    })
    .await;

    match outcome {
        Ok(previous) => {
            if let Some(previous) = previous {
                remove_favicon(&previous).await;
            }
            Ok(redirect_to_theme(journal))
        }
        Err(error) => {
            remove_favicon(&path).await;
            Err(error)
        }
    }
}

pub async fn favicon(Params(journal): Params<i64>) -> laravel::Result<FileResponse> {
    if !db::table("journals")
        .filter(col("id").eq(journal) & col("is_active").eq(true))
        .exists()
        .await?
    {
        return Err(laravel::abort(404));
    }
    let theme = load(journal, false).await?;
    let path = favicon_path(journal, &theme).or_abort(404)?;
    let mime = if path.to_ascii_lowercase().ends_with(".png") {
        "image/png"
    } else {
        "image/x-icon"
    };
    Ok(storage::disk("public")?.response(path)?.content_type(mime))
}

pub async fn preview(user: Authenticated<User>, Params(journal): Params<i64>) -> laravel::Result<Response> {
    administration::for_journal(&user, journal).await?;
    let theme = presentation(journal).await?;
    let mut css = String::from(":root {\n");
    for (color, _) in COLORS {
        let value = theme["colors"][color].as_str().unwrap_or_default();
        css.push_str(&format!("  --{}: {value};\n", color.replace('_', "-")));
    }
    let font = theme["typography"]["font_family"].as_str().unwrap_or("Inter");
    let heading = theme["typography"]["heading_font"].as_str().unwrap_or("Inter");
    let width = theme["layout"]["max_width"].as_str().unwrap_or("1280px");
    css.push_str(&format!("  --font-sans: '{font}', system-ui, sans-serif;\n  --font-heading: '{heading}', system-ui, sans-serif;\n  --max-width: {width};\n}}\n"));
    Ok(css.with_header("content-type", "text/css; charset=utf-8"))
}

pub async fn presentation(journal: i64) -> laravel::Result<Value> {
    let saved = load(journal, false).await?;
    let colors: serde_json::Map<_, _> = COLORS
        .into_iter()
        .map(|(name, default)| {
            let color = saved["colors"][name]
                .as_str()
                .filter(|value| hex_color(value))
                .unwrap_or(default);
            (name.to_owned(), json!(color))
        })
        .collect();
    let typography = &saved["typography"];
    let layout = &saved["layout"];
    let branding = &saved["branding"];
    Ok(json!({
        "colors": colors,
        "typography": {
            "font_family": choice(&typography["font_family"], &FONTS, "Inter"),
            "heading_font": choice(&typography["heading_font"], &FONTS, "Inter"),
            "base_size": typography["base_size"].as_str().filter(|size| base_size(size)).unwrap_or("16px"),
        },
        "layout": {
            "header_style": choice(&layout["header_style"], &["default", "centered", "minimal"], "default"),
            "footer_style": choice(&layout["footer_style"], &["default", "minimal", "expanded"], "default"),
            "max_width": layout["max_width"].as_str().filter(|width| max_width(width)).unwrap_or("1280px"),
        },
        "branding": {
            "show_institution_logo": branding["show_institution_logo"].as_bool().unwrap_or(true),
            "show_journal_name": branding["show_journal_name"].as_bool().unwrap_or(true),
            "favicon_url": favicon_path(journal, &saved).map(|path| {
                let version = path.rsplit('/').next().unwrap_or_default();
                format!("/journals/{journal}/favicon?v={version}")
            }),
        }
    }))
}

async fn load(journal: i64, locked: bool) -> laravel::Result<Value> {
    let query = db::table("journals").filter(col("id").eq(journal));
    let query = if locked { query.lock_for_update() } else { query };
    Ok(query
        .value::<Option<Value>>("theme_settings")
        .await?
        .flatten()
        .unwrap_or_else(|| json!({})))
}

async fn save(journal: i64, theme: &Value) -> laravel::Result<()> {
    db::table("journals")
        .filter(col("id").eq(journal))
        .update(values! {
            theme_settings: db::Value::json(theme), updated_at: laravel::now().timestamp(),
        })
        .await?;
    Ok(())
}

fn merge(existing: &mut Value, changes: Value) {
    match changes {
        Value::Object(changes) => {
            if !existing.is_object() {
                *existing = json!({});
            }
            for (field, value) in changes {
                if !value.is_null() {
                    merge(&mut existing[field], value);
                }
            }
        }
        Value::Null => {}
        other => *existing = other,
    }
}

fn validate_settings(settings: &Settings) -> laravel::Result<()> {
    let mut errors = laravel::validation::InvalidInput::new();
    if let Some(typography) = &settings.typography {
        for (field, font) in [
            ("typography.font_family", &typography.font_family),
            ("typography.heading_font", &typography.heading_font),
        ] {
            if font.as_deref().is_some_and(|font| !FONTS.contains(&font)) {
                errors.add(field, "Choose a font from the list.");
            }
        }
        if typography.base_size.as_deref().is_some_and(|size| !base_size(size)) {
            errors.add("typography.base_size", "Enter a size from 12px to 24px.");
        }
    }
    if settings
        .layout
        .as_ref()
        .and_then(|layout| layout.max_width.as_deref())
        .is_some_and(|width| !max_width(width))
    {
        errors.add("layout.max_width", "Enter a width from 640px to 1920px.");
    }
    if !errors.is_empty() {
        return Err(errors.into());
    }
    Ok(())
}

fn hex_color(value: &str) -> bool {
    value
        .strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

fn base_size(value: &str) -> bool {
    pixel_value(value).is_some_and(|pixels| (12..=24).contains(&pixels))
}

fn max_width(value: &str) -> bool {
    pixel_value(value).is_some_and(|pixels| (640..=1920).contains(&pixels))
}

fn pixel_value(value: &str) -> Option<u32> {
    let pixels = value.strip_suffix("px")?;
    if !pixels.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    pixels.parse().ok()
}

fn choice<'a>(value: &'a Value, choices: &[&str], default: &'a str) -> &'a str {
    value
        .as_str()
        .filter(|value| choices.contains(value))
        .unwrap_or(default)
}

fn favicon_path(journal: i64, theme: &Value) -> Option<&str> {
    let path = theme["branding"]["favicon"].as_str()?;
    let name = path.strip_prefix(&format!("journals/{journal}/branding/"))?;
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return None;
    }
    let name = name.to_ascii_lowercase();
    (name.ends_with(".png") || name.ends_with(".ico")).then_some(path)
}

async fn remove_favicon(path: &str) {
    if let Err(error) = async { storage::disk("public")?.delete(path).await }.await {
        tracing::warn!(?error, "could not remove an unused journal favicon");
    }
}

fn redirect_to_theme(journal: i64) -> Redirect {
    Redirect::to(format!("/admin/journals/{journal}/cms/theme"))
}
