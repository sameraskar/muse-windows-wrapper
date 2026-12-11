use log::{LevelFilter, Log, Metadata, Record};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_LOG_BYTES: u64 = 1_000_000;
/// muse.log plus muse.1.log through muse.4.log.
pub const MAX_LOG_FILES: usize = 5;
const LOG_NAME: &str = "muse.log";

struct Sink {
    file: Option<File>,
    written: u64,
}

struct FileLogger {
    dir: PathBuf,
    sink: Mutex<Sink>,
}

impl FileLogger {
    fn open(&self) -> Sink {
        let path = self.dir.join(LOG_NAME);
        let written = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok();
        Sink { file, written }
    }

    fn rotate(&self, sink: &mut Sink) {
        sink.file = None;
        rotate_files(&self.dir);
        *sink = self.open();
    }
}

fn archive_name(index: usize) -> String {
    format!("muse.{index}.log")
}

/// Rename steps, oldest first. `muse.log` becomes `muse.1.log` down to
/// `muse.{MAX_LOG_FILES - 1}.log`, and the oldest archive is dropped first so
/// exactly `MAX_LOG_FILES` files survive.
pub fn rotation_plan(dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    (1..MAX_LOG_FILES)
        .rev()
        .map(|index| {
            let from = if index == 1 {
                dir.join(LOG_NAME)
            } else {
                dir.join(archive_name(index - 1))
            };
            (from, dir.join(archive_name(index)))
        })
        .collect()
}

fn rotate_files(dir: &Path) {
    let _ = fs::remove_file(dir.join(archive_name(MAX_LOG_FILES - 1)));
    for (from, to) in rotation_plan(dir) {
        let _ = fs::rename(from, to);
    }
    let _ = File::create(dir.join(LOG_NAME));
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{} {:<5} {}\n",
            now_utc(),
            record.level().as_str(),
            record.args()
        );
        let mut sink = self.sink.lock().expect("log lock");
        if sink.written + line.len() as u64 > MAX_LOG_BYTES {
            self.rotate(&mut sink);
        }
        if let Some(file) = sink.file.as_mut() {
            if file.write_all(line.as_bytes()).is_ok() {
                sink.written += line.len() as u64;
            }
        }
    }

    fn flush(&self) {
        let mut sink = self.sink.lock().expect("log lock");
        if let Some(file) = sink.file.as_mut() {
            let _ = file.flush();
        }
    }
}

/// Installs the one process wide logger. Called once, from setup.
pub fn init(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    let logger = FileLogger {
        dir: dir.to_path_buf(),
        sink: Mutex::new(Sink {
            file: None,
            written: 0,
        }),
    };
    *logger.sink.lock().expect("log lock") = logger.open();
    let logger: &'static FileLogger = Box::leak(Box::new(logger));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

fn now_utc() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    timestamp_utc(seconds)
}

fn timestamp_utc(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

/// Howard Hinnant's days to civil date conversion.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_readable_utc() {
        assert_eq!(timestamp_utc(0), "1970-01-01 00:00:00Z");
        assert_eq!(timestamp_utc(1_767_225_600), "2026-01-01 00:00:00Z");
    }

    #[test]
    fn rotation_plan_fills_every_archive_slot() {
        let dir = std::path::Path::new("C:/logs");
        let plan = rotation_plan(dir);
        assert_eq!(plan.len(), MAX_LOG_FILES - 1);
        assert_eq!(
            plan.first().expect("oldest step").1,
            dir.join("muse.4.log"),
            "the oldest archive must be filled, not thrown away"
        );
        assert_eq!(
            plan.last().expect("newest step"),
            &(dir.join("muse.log"), dir.join("muse.1.log"))
        );
    }

    #[test]
    fn rotation_keeps_exactly_the_documented_file_count() {
        let dir = std::env::temp_dir().join("muse-log-rotation-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");

        for index in 1..MAX_LOG_FILES {
            fs::write(dir.join(archive_name(index)), format!("archive {index}"))
                .expect("write archive");
        }
        fs::write(dir.join(LOG_NAME), "current").expect("write current log");

        rotate_files(&dir);

        assert_eq!(
            fs::read_to_string(dir.join("muse.1.log")).expect("read muse.1.log"),
            "current"
        );
        assert_eq!(
            fs::read_to_string(dir.join("muse.4.log")).expect("read muse.4.log"),
            "archive 3",
            "the previous muse.3.log must become muse.4.log"
        );
        assert_eq!(
            fs::read_to_string(dir.join(LOG_NAME)).expect("read the fresh log"),
            "",
            "rotation starts a fresh, empty muse.log"
        );
        let files = fs::read_dir(&dir)
            .expect("list dir")
            .filter_map(|entry| entry.ok())
            .count();
        assert_eq!(files, MAX_LOG_FILES);
        let _ = fs::remove_dir_all(&dir);
    }
}
