use std::{
    backtrace::Backtrace,
    panic::{self, Location},
    thread,
};

/// Keeps one panic from filling the log file.
const MAX_BACKTRACE_CHARS: usize = 8000;

/// Release builds abort on panic (`panic = "abort"`), so without this a crash
/// leaves no trace. The default hook still runs, and so does the abort.
///
/// Panics before tauri-plugin-log starts have no log file to go to: they only
/// reach stderr, through the default hook.
pub fn install() {
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        default_hook(info);
        log::error!(
            "{}",
            panic_entry(
                info.payload_as_str(),
                info.location(),
                thread::current().name(),
                &Backtrace::force_capture().to_string(),
            )
        );
        log::logger().flush();
    }));
}

fn panic_entry(
    message: Option<&str>,
    location: Option<&Location>,
    thread: Option<&str>,
    backtrace: &str,
) -> String {
    let message = message.unwrap_or("(no message)");
    let location = location.map_or("unknown location".into(), Location::to_string);
    let thread = thread.unwrap_or("unnamed");
    let backtrace: String = backtrace.chars().take(MAX_BACKTRACE_CHARS).collect();
    format!("Panic in thread '{thread}' at {location}: {message}\n{backtrace}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_thread_location_message_and_backtrace() {
        let here = Location::caller();

        let entry = panic_entry(Some("boom"), Some(here), Some("main"), "0: run");

        assert_eq!(
            entry,
            format!("Panic in thread 'main' at {here}: boom\n0: run")
        );
        assert!(entry.contains("panic_hook.rs:"));
    }

    #[test]
    fn copes_with_missing_details() {
        assert_eq!(
            panic_entry(None, None, None, ""),
            "Panic in thread 'unnamed' at unknown location: (no message)\n"
        );
    }

    #[test]
    fn bounds_the_backtrace() {
        let entry = panic_entry(None, None, None, &"é".repeat(MAX_BACKTRACE_CHARS * 2));
        assert_eq!(entry.matches('é').count(), MAX_BACKTRACE_CHARS);
    }
}
