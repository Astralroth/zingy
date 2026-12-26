//! Times, and what the process uses.

use std::{fmt, fs, time::Duration};

#[derive(Default)]
pub struct Times {
    times: Vec<Duration>,
    pub errors: usize,
}

impl Times {
    pub fn add(&mut self, time: Duration, ok: bool) {
        match ok {
            true => self.times.push(time),
            false => self.errors += 1,
        }
    }

    pub fn join(&mut self, other: Self) {
        self.times.extend(other.times);
        self.errors += other.errors;
    }

    pub fn len(&self) -> usize {
        self.times.len()
    }

    /// The time that `percent` of them didn't exceed.
    pub fn percentile(&mut self, percent: usize) -> Option<Duration> {
        self.times.sort_unstable();
        let position = (self.times.len() * percent).div_ceil(100).max(1);
        self.times.get(position - 1).copied()
    }

    /// The columns p50, p95 and p99 of a table, and the errors.
    pub fn columns(&mut self) -> String {
        let [p50, p95, p99] = [50, 95, 99].map(|percent| ms(self.percentile(percent)));
        format!("{p50} | {p95} | {p99} | {}", self.errors)
    }
}

fn ms(time: Option<Duration>) -> String {
    match time {
        Some(time) => format!("{:.1} ms", time.as_secs_f64() * 1000.0),
        None => "-".into(),
    }
}

/// What the application uses now. Only Linux says it in a file.
#[derive(Clone, Copy)]
pub struct Usage {
    pub kb: u64,
    pub files: usize,
}

impl Usage {
    /// The ones of all the copies, together.
    pub fn of(processes: &[u32]) -> Option<Self> {
        let all = processes.iter().map(|process| Self::of_one(*process));
        let all = all.collect::<Option<Vec<_>>>()?;
        all.into_iter().reduce(|a, b| Self {
            kb: a.kb + b.kb,
            files: a.files + b.files,
        })
    }

    fn of_one(process: u32) -> Option<Self> {
        let folder = format!("/proc/{process}");
        let status = fs::read_to_string(format!("{folder}/status")).ok()?;
        let line = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
        Some(Self {
            kb: line.split_whitespace().next()?.parse().ok()?,
            files: fs::read_dir(format!("{folder}/fd")).ok()?.count(),
        })
    }
}

impl fmt::Display for Usage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:.1} MB | {}", self.kb as f64 / 1024.0, self.files)
    }
}

/// The columns of the memory and the open files.
pub fn usage(usage: Option<Usage>) -> String {
    usage.map_or_else(|| "- | -".into(), |usage| usage.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_percentiles() {
        let mut times = Times::default();
        assert_eq!(times.percentile(50), None);
        for n in (1..=200).rev() {
            times.add(Duration::from_millis(n), true);
        }
        times.add(Duration::from_secs(9), false);
        assert_eq!(times.columns(), "100.0 ms | 190.0 ms | 198.0 ms | 1");
        let mut one = Times::default();
        one.add(Duration::from_millis(7), true);
        assert_eq!(one.percentile(99), Some(Duration::from_millis(7)));
    }
}
