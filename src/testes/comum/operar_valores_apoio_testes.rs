//! Apoio aos testes: arquivo temporário com dados fictícios e log.

use crate::{DATE_FORMAT, EFDResult};
use chrono::Local;
use log::LevelFilter;
use std::{fs, io::Write, sync::Once};
use tempfile::NamedTempFile;

/// Create a named temporary file and write some data into it
pub fn create_a_temp_file(contents: &str, read_file: bool) -> EFDResult<NamedTempFile> {
    // Create a file inside of `env::temp_dir()`.
    let mut file = NamedTempFile::new()?;

    // Write some test data to the file handle.
    file.write_all(contents.as_bytes())?;

    if read_file {
        // Reading an entire file into a String:
        let string = fs::read_to_string(file.path())?; // The '?' operator propagates errors
        println!(
            "Conteúdo do arquivo temporário [{:?}]:\n{}",
            file.path(),
            string
        );
    }

    Ok(file)
}

// Don't forget to initialize logging in your test setup if you want to see warnings
// from tests. This can be done once in a `before_each` style setup if you have one,
// or at the start of individual tests.
// For simple test cases, you can just call it once.
// However, `env_logger::init()` panics if called multiple times, so use `try_init()`
// or a `Once` guard for tests.

static TEST_LOGGER_INIT: Once = Once::new();

pub fn setup_logging() {
    TEST_LOGGER_INIT.call_once(|| {
        let _ = env_logger::builder()
            .format(|buf, record| {
                let ts = Local::now().format(DATE_FORMAT);
                writeln!(
                    buf,
                    "[{ts} {:5} {}] {}",
                    record.level(),
                    record.target(),
                    record.args()
                )
            })
            .filter_level(LevelFilter::Warn) // Aparecerá Warn, Error (e Info/Debug se vc mudar aqui)
            .is_test(true)
            .try_init();
    });
}
