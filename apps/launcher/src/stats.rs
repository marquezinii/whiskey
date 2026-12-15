//! How long the game was played from this install, kept in `data\launcher-stats.txt`: the
//! seconds in all, the starts, and the day of the last one.

use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub seconds: u64,
    pub starts: u64,
    /// The day of the last start (`2026-12-15`); empty before the first.
    pub last: String,
}

fn file(data: &Path) -> std::path::PathBuf {
    data.join("launcher-stats.txt")
}

impl Stats {
    pub fn parse(text: &str) -> Stats {
        let mut stats = Stats::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key.trim() {
                "seconds" => stats.seconds = value.trim().parse().unwrap_or(0),
                "starts" => stats.starts = value.trim().parse().unwrap_or(0),
                "last" => stats.last = value.trim().to_owned(),
                _ => {}
            }
        }
        stats
    }

    pub fn read(data: &Path) -> Stats {
        Stats::parse(&std::fs::read_to_string(file(data)).unwrap_or_default())
    }

    /// Adds a session that began on `day` and lasted `seconds`, and keeps the sum.
    pub fn add(&mut self, data: &Path, day: &str, seconds: u64) {
        self.seconds += seconds;
        self.starts += 1;
        self.last = day.to_owned();
        let _ = std::fs::create_dir_all(data);
        let _ = std::fs::write(file(data), format!("seconds = {}\nstarts = {}\nlast = {}\n", self.seconds, self.starts, self.last));
    }

    /// The time played in words (`12 h 30 min`, `45 min`); none before a minute.
    pub fn played(&self) -> Option<String> {
        let minutes = self.seconds / 60;
        match (minutes / 60, minutes % 60) {
            (0, 0) => None,
            (0, m) => Some(format!("{m} min")),
            (h, 0) => Some(format!("{h} h")),
            (h, m) => Some(format!("{h} h {m} min")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_add_up_and_are_kept() {
        let data = std::env::temp_dir().join(format!("launcher-stats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let mut stats = Stats::read(&data);
        assert_eq!((stats.clone(), stats.played()), (Stats::default(), None));
        stats.add(&data, "2026-12-14", 50 * 60);
        stats.add(&data, "2026-12-15", 100 * 60 + 30);
        assert_eq!(Stats::read(&data), Stats { seconds: 9030, starts: 2, last: "2026-12-15".to_owned() });
        assert_eq!(stats.played().as_deref(), Some("2 h 30 min"));
        let _ = std::fs::remove_dir_all(&data);
    }
}
