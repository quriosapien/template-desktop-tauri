use serde::Deserialize;

use crate::error::AppError;

/// Mirror `UI_ERROR_LIMITS` in src/types/native.types.ts (UTF-16 units, as JS counts).
const MAX_MESSAGE: usize = 1000;
const MAX_STACK: usize = 4000;
const MAX_INFO: usize = 200;
const MAX_ROUTE: usize = 200;

/// Mirrors `UiErrorSource`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum UiErrorSource {
    WindowError,
    UnhandledRejection,
    Vue,
}

impl UiErrorSource {
    fn label(&self) -> &'static str {
        match self {
            Self::WindowError => "window-error",
            Self::UnhandledRejection => "unhandled-rejection",
            Self::Vue => "vue",
        }
    }
}

/// Mirrors `UiErrorReport`. Nothing but these fields may reach the log file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UiErrorReport {
    source: UiErrorSource,
    message: String,
    stack: Option<String>,
    info: Option<String>,
    route: Option<String>,
}

fn check_length(field: &str, value: Option<&str>, max: usize) -> Result<(), AppError> {
    if value.is_some_and(|text| text.encode_utf16().count() > max) {
        return Err(AppError::InvalidInput(format!(
            "Invalid UI error: {field} is longer than {max}"
        )));
    }
    Ok(())
}

/// Validates a raw report from the UI and renders its log entry.
fn log_entry(report: serde_json::Value) -> Result<String, AppError> {
    let report: UiErrorReport = serde_json::from_value(report)
        .map_err(|error| AppError::InvalidInput(format!("Invalid UI error: {error}")))?;
    check_length("message", Some(&report.message), MAX_MESSAGE)?;
    check_length("stack", report.stack.as_deref(), MAX_STACK)?;
    check_length("info", report.info.as_deref(), MAX_INFO)?;
    check_length("route", report.route.as_deref(), MAX_ROUTE)?;

    let mut entry = format!("UI error ({}", report.source.label());
    if let Some(info) = report.info {
        entry.push_str(&format!(", {info}"));
    }
    if let Some(route) = report.route {
        entry.push_str(&format!(", at {route}"));
    }
    entry.push_str(&format!("): {}", report.message));
    if let Some(stack) = report.stack {
        entry.push_str(&format!("\n{stack}"));
    }
    Ok(entry)
}

#[tauri::command]
pub fn log_ui_error(report: serde_json::Value) -> Result<(), AppError> {
    log::error!("{}", log_entry(report)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn renders_every_field_of_a_report() {
        let entry = log_entry(json!({
            "source": "vue",
            "message": "TypeError: boom",
            "stack": "render@app.js:1:2",
            "info": "render function in <HomeView>",
            "route": "/settings",
        }))
        .unwrap();

        assert_eq!(
            entry,
            "UI error (vue, render function in <HomeView>, at /settings): TypeError: boom\nrender@app.js:1:2"
        );
    }

    #[test]
    fn optional_fields_can_be_left_out() {
        let entry =
            log_entry(json!({ "source": "window-error", "message": "Script error." })).unwrap();
        assert_eq!(entry, "UI error (window-error): Script error.");
    }

    #[test]
    fn rejects_malformed_reports() {
        for report in [
            json!(null),
            json!({ "source": "nope", "message": "x" }),
            json!({ "source": "vue" }),
            json!({ "source": "vue", "message": 42 }),
            json!({ "source": "vue", "message": "x", "body": "secret" }),
        ] {
            assert_eq!(log_entry(report).unwrap_err().kind(), "invalid-input");
        }
    }

    #[test]
    fn bounds_every_field_in_utf16_units() {
        for (field, max) in [
            ("message", MAX_MESSAGE),
            ("stack", MAX_STACK),
            ("info", MAX_INFO),
            ("route", MAX_ROUTE),
        ] {
            let report = |length: usize| {
                let mut report = json!({ "source": "vue", "message": "x" });
                report[field] = "é".repeat(length).into();
                report
            };
            assert!(log_entry(report(max)).is_ok(), "{field}");
            assert_eq!(
                log_entry(report(max + 1)).unwrap_err().kind(),
                "invalid-input",
                "{field}"
            );
        }
        // An emoji is two units, the length JS reports.
        let emoji = json!({ "source": "vue", "message": "😀".repeat(MAX_MESSAGE / 2 + 1) });
        assert!(log_entry(emoji).is_err());
    }
}
