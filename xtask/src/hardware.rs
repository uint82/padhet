use serde::Serialize;

use crate::format::format_bytes;

#[derive(Debug, Clone, Serialize)]
pub struct Hardware {
    pub cpu: Option<String>,
    pub logical_cores: usize,
    pub memory_bytes: Option<u64>,
    pub kernel: Option<String>,
}

impl Hardware {
    pub fn detect() -> Self {
        Self {
            cpu: cpu_name(),
            logical_cores: logical_cores(),
            memory_bytes: memory_bytes(),
            kernel: kernel(),
        }
    }

    pub fn summary(&self) -> String {
        let cpu = self.cpu.as_deref().unwrap_or("unknown CPU");
        let memory = self
            .memory_bytes
            .map(format_bytes)
            .unwrap_or_else(|| "unknown memory".to_owned());
        let kernel = self.kernel.as_deref().unwrap_or("unknown kernel");
        format!(
            "{cpu}, {} logical cores, {memory}, kernel {kernel}",
            self.logical_cores
        )
    }
}

fn logical_cores() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
}

#[cfg(any(target_os = "linux", windows, test))]
fn property<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once(':').or_else(|| line.split_once('='))?;
        (name.trim() == key).then(|| value.trim())
    })
}

#[cfg(any(target_os = "linux", test))]
fn parse_cpu_name(text: &str) -> Option<String> {
    property(text, "model name")
        .or_else(|| property(text, "Hardware"))
        .map(str::to_owned)
}

#[cfg(any(target_os = "linux", test))]
fn parse_mem_total(text: &str) -> Option<u64> {
    let kib: u64 = property(text, "MemTotal")?
        .strip_suffix("kB")?
        .trim()
        .parse()
        .ok()?;
    kib.checked_mul(1024)
}

#[cfg(target_os = "linux")]
fn cpu_name() -> Option<String> {
    parse_cpu_name(&std::fs::read_to_string("/proc/cpuinfo").ok()?)
}

#[cfg(target_os = "linux")]
fn memory_bytes() -> Option<u64> {
    parse_mem_total(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

#[cfg(target_os = "linux")]
fn kernel() -> Option<String> {
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").ok()?;
    Some(release.trim().to_owned()).filter(|release| !release.is_empty())
}

#[cfg(target_os = "macos")]
fn cpu_name() -> Option<String> {
    output_value("sysctl", &["-n", "machdep.cpu.brand_string"]).map(|text| text.trim().to_owned())
}

#[cfg(target_os = "macos")]
fn memory_bytes() -> Option<u64> {
    output_value("sysctl", &["-n", "hw.memsize"]).and_then(|text| text.trim().parse().ok())
}

#[cfg(target_os = "macos")]
fn kernel() -> Option<String> {
    output_value("sysctl", &["-n", "kern.osrelease"]).map(|text| text.trim().to_owned())
}

#[cfg(windows)]
fn cpu_name() -> Option<String> {
    std::env::var("PROCESSOR_IDENTIFIER").ok()
}

#[cfg(windows)]
fn memory_bytes() -> Option<u64> {
    output_value(
        "wmic",
        &["ComputerSystem", "get", "TotalPhysicalMemory", "/value"],
    )
    .and_then(|text| property(&text, "TotalPhysicalMemory")?.parse().ok())
}

#[cfg(windows)]
fn kernel() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn cpu_name() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn memory_bytes() -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn kernel() -> Option<String> {
    None
}

#[cfg(any(target_os = "macos", windows))]
fn output_value(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cpu_name_reads_the_model_name() {
        let text = "processor : 0\nmodel name : Example CPU 9000\n";
        assert_eq!(parse_cpu_name(text).as_deref(), Some("Example CPU 9000"));
    }

    #[test]
    fn parse_cpu_name_reads_the_hardware_field() {
        let text = "processor : 0\nHardware : Example Board\n";
        assert_eq!(parse_cpu_name(text).as_deref(), Some("Example Board"));
    }

    #[test]
    fn parse_mem_total_converts_kibibytes() {
        assert_eq!(
            parse_mem_total("MemTotal:       16384 kB\n"),
            Some(16 * 1024 * 1024)
        );
    }

    #[test]
    fn parse_mem_total_rejects_a_missing_value() {
        assert_eq!(parse_mem_total("MemFree: 1 kB\n"), None);
    }

    #[test]
    fn property_reads_wmic_values() {
        assert_eq!(
            property("TotalPhysicalMemory=17179869184\r\n", "TotalPhysicalMemory"),
            Some("17179869184")
        );
    }

    #[test]
    fn summary_includes_the_recorded_parts() {
        let hardware = Hardware {
            cpu: Some("Example CPU".to_owned()),
            logical_cores: 8,
            memory_bytes: Some(16 * 1024 * 1024 * 1024),
            kernel: Some("6.1.0".to_owned()),
        };
        assert_eq!(
            hardware.summary(),
            "Example CPU, 8 logical cores, 16.0 GiB, kernel 6.1.0"
        );
    }
}
