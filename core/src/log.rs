use std::path::PathBuf;
use std::sync::OnceLock;

static DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init(dir: PathBuf) {
    let _ = DIR.set(dir);
}

pub fn beside(name: &str) -> Option<PathBuf> {
    Some(DIR.get()?.join(name))
}

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { if false { let _ = format_args!($($t)*); } };
}

#[test]
fn public_logging_skips_arguments() {
    let calls = std::cell::Cell::new(0);
    log!("{:?}", calls.set(1));
    assert_eq!(calls.get(), 0);
}
