//! Bound the Linux test executable, not Cargo or rustc. The same runner is
//! used for the baseline and all mutations, including those executed in WSL.
use std::{env, fs, path::Path, process::Command};

pub(crate) const PRLIMIT: &str = "/usr/bin/prlimit";
const MIB: u64 = 1_048_576;

fn budget(free_mib: u64, cpus: usize) -> Result<(usize, u64), String> {
    // Share at most half of available memory across the top-level test jobs.
    // Leave the rest for builds, sibling processes and the operating system.
    let pool = free_mib / 2;
    if pool < 512 {
        return Err("incomplete Low memory for mutation testing. Free memory and retry.".into());
    }
    let workers = usize::try_from(pool / 1536)
        .unwrap_or(3)
        .clamp(1, 3)
        .min(cpus.max(1));
    let per_job = pool
        .checked_div(u64::try_from(workers).map_err(|e| e.to_string())?)
        .ok_or("incomplete Invalid worker count")?
        .min(2048);
    Ok((workers, per_job))
}

fn available_mib() -> Result<u64, String> {
    let info = fs::read_to_string("/proc/meminfo")
        .map_err(|e| format!("incomplete /proc/meminfo: {e}"))?;
    let mut kib = info
        .lines()
        .find_map(|line| {
            line.strip_prefix("MemAvailable:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .ok_or("incomplete Cannot determine available memory")?;
    // Respect container/systemd limits as well as the VM's MemAvailable.
    let root = Path::new("/sys/fs/cgroup");
    let group = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let rel = group
        .lines()
        .find_map(|s| s.strip_prefix("0::/"))
        .unwrap_or("");
    let mut dir = root.join(rel);
    while dir.starts_with(root) {
        if let Some(limit) = bytes(&dir.join("memory.max"))
            && let Some(used) = bytes(&dir.join("memory.current"))
        {
            kib = kib.min(limit.saturating_sub(used) / 1024);
        }
        if !dir.pop() {
            break;
        }
    }
    Ok(kib / 1024)
}

fn bytes(file: &Path) -> Option<u64> {
    fs::read_to_string(file).ok()?.trim().parse().ok()
}

pub(crate) fn configure(cmd: &mut Command) -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        cmd.args(["--jobs", "3"]);
        return Ok(());
    }
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    let (jobs, mib) = budget(available_mib()?, cpus)?;
    let tool = PRLIMIT;
    let limit = format!("--as={}", mib.saturating_mul(MIB));
    let args = [limit.as_str(), "--core=0", "--"];
    let ready = Command::new(tool)
        .args(args)
        .arg("/bin/true")
        .status()
        .map_err(|e| format!("incomplete Cannot run {tool}. Install util-linux. {e}"))?;
    if !ready.success() {
        return Err(format!(
            "incomplete Cannot set mutation memory limit ({ready})"
        ));
    }
    let rustc = Command::new("rustc")
        .arg("-vV")
        .output()
        .map_err(|e| format!("incomplete Cannot query rustc: {e}"))?;
    let info = String::from_utf8_lossy(&rustc.stdout);
    let host = info
        .lines()
        .find_map(|s| s.strip_prefix("host: "))
        .filter(|host| rustc.status.success() && host.contains("-linux-"))
        .ok_or("incomplete Cannot determine Linux test target")?;
    let key = format!(
        "CARGO_TARGET_{}_RUNNER",
        host.replace('-', "_").to_ascii_uppercase()
    );
    if env::var_os(&key).is_some() || env::var_os("CARGO_BUILD_TARGET").is_some_and(|t| t != host) {
        return Err(
            "incomplete Mutation limits require native Linux tests without a custom Cargo runner"
                .into(),
        );
    }
    cmd.args(["--jobs", &jobs.to_string()])
        .env("CARGO_BUILD_TARGET", host)
        .env(key, format!("{tool} {}", args.join(" ")))
        .env("MALLOC_ARENA_MAX", "2");
    println!("  Mutation limits: jobs={jobs}, address_space_mib={mib} per Linux test process");
    Ok(())
}

/// A killed process is not an assertion failure. cargo-mutants groups both
/// under CaughtMutant, so inspect its test logs before crediting a detection.
pub(crate) fn allocation_failed(dir: &Path, relative: &str) -> Result<bool, String> {
    let path = Path::new(relative);
    if path.parent() != Some(Path::new("log")) || path.file_name().is_none() {
        return Err("Invalid mutation log path".into());
    }
    let file = fs::File::open(dir.join(path)).map_err(|e| format!("Missing mutation log: {e}"))?;
    let mut reader = std::io::BufReader::new(file);
    let mut line = Vec::new();
    loop {
        line.clear();
        if std::io::BufRead::read_until(&mut reader, b'\n', &mut line).map_err(|e| e.to_string())?
            == 0
        {
            return Ok(false);
        }
        let text = String::from_utf8_lossy(&line);
        if text.contains("signal: 9, SIGKILL") || text.contains("prlimit: failed to") {
            return Err(format!(
                "Mutation test interrupted in {relative}. Check runner and system memory."
            ));
        }
        if (text.contains("memory allocation of ") && text.contains(" bytes failed"))
            || text.contains("Cannot allocate memory")
            || text.contains("out of memory: memory allocation")
        {
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_pressure_reduces_parallelism() {
        assert!(budget(1023, 8).is_err());
        assert_eq!(budget(1024, 8), Ok((1, 512)));
        assert_eq!(budget(4096, 8), Ok((1, 2048)));
        assert_eq!(budget(6144, 8), Ok((2, 1536)));
        assert_eq!(budget(16384, 8), Ok((3, 2048)));
        assert_eq!(budget(16384, 1), Ok((1, 2048)));
    }
}
