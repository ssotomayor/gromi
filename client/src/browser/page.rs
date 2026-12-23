//! What a desktop start gets from its window and its files, done with the page's own.

use std::io;

struct Console;

impl io::Write for Console {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        web_sys::console::log_1(&String::from_utf8_lossy(line).trim_end().into());
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn init_logging(filter: tracing_subscriber::EnvFilter) {
    // The default timer reads std's clock, which panics in a page (trap 47).
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_ansi(false)
        .without_time()
        .with_writer(|| Console)
        .try_init();
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&format!("panic: {info}").into());
    }));
    tracing::info!(version = crate::version::VERSION, "Gromi starting");
}

/// Before launch: styles queued through the document arrive after the first frame.
pub(crate) fn add_to_head(html: &str) {
    let head = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|page| page.head());
    if let Some(head) = head {
        let _ = head.insert_adjacent_html("beforeend", html);
    }
}

/// Whether the browser holds this page to secure addresses only.
pub(crate) fn is_secure() -> bool {
    web_sys::window()
        .and_then(|window| window.location().protocol().ok())
        .is_some_and(|scheme| scheme == "https:")
}
