use std::collections::HashMap;
use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::sysfs::sanitize_display;
use super::types::{DamnedFwArtifact, DamnedFwStackInfo};

/// Hardware SRAM/IRAM/ICCM size budgets from `damned_fw_mem_map.h` and `damned_arc2_regs.h`.
const ARTIFACT_SPECS: [(&str, &str, &str, u64); 7] = [
    ("BRISC", "NoC0 Data / L1", "damned_brisc_fw.bin", 28 * 1024),
    (
        "NCRISC",
        "NoC1 Ctrl / 16KB IRAM",
        "damned_ncrisc_fw.bin",
        14 * 1024,
    ),
    (
        "TRISC0",
        "STDP Stage 0 / L1",
        "damned_trisc0_fw.bin",
        4 * 1024,
    ),
    (
        "TRISC1",
        "STDP Stage 1 / L1",
        "damned_trisc1_fw.bin",
        4 * 1024,
    ),
    (
        "TRISC2",
        "STDP/Homeo / L1",
        "damned_trisc2_fw.bin",
        4 * 1024,
    ),
    (
        "SFPU",
        "64-Lane SFPU / TRISC2",
        "damned_sfpu_trisc2.bin",
        4 * 1024,
    ),
    (
        "ARC2",
        "Simplex Gov / 4KB ICCM",
        "damned_arc2_supervisor.bin",
        4 * 1024,
    ),
];

/// Passively inspects an explicit or auto-discovered `tt-damned-fw` directory for Tier-2 firmware
/// binaries, ABI version, and `libdamned_fw.so`. Never opens `/dev/tenstorrent/*`.
pub fn discover_damned_fw_stack(override_dir: Option<&Path>) -> DamnedFwStackInfo {
    let Some(root_or_build) = resolve_fw_dir(override_dir) else {
        return DamnedFwStackInfo::default();
    };
    inspect_damned_fw_dir(&root_or_build)
}

/// Inspects a specific `damned-fw` repo root or `build/` directory.
pub fn inspect_damned_fw_dir(path: &Path) -> DamnedFwStackInfo {
    let (repo_root, build_dir) = if path.join("damned_brisc_fw.bin").is_file()
        || path.join("damned_ncrisc_fw.bin").is_file()
    {
        let root = path.parent().unwrap_or(path).to_path_buf();
        (root, path.to_path_buf())
    } else if path.join("build").is_dir() {
        (path.to_path_buf(), path.join("build"))
    } else {
        (path.to_path_buf(), path.to_path_buf())
    };

    let mut artifacts = Vec::with_capacity(ARTIFACT_SPECS.len());
    let mut found_any = false;
    for (name, target, filename, budget_bytes) in ARTIFACT_SPECS {
        let p = build_dir.join(filename);
        if let Ok(meta) = fs::metadata(&p)
            && meta.is_file()
        {
            found_any = true;
            let size_bytes = meta.len();
            artifacts.push(DamnedFwArtifact {
                name: name.to_string(),
                target: target.to_string(),
                filename: filename.to_string(),
                size_bytes,
                budget_bytes,
                within_budget: size_bytes > 0 && size_bytes <= budget_bytes,
            });
        }
    }

    let abi_header = repo_root.join("include").join("damned_fw_abi.h");
    let abi_version = fs::read_to_string(&abi_header)
        .ok()
        .and_then(|src| parse_damned_fw_abi_version(&src));

    let shared_lib_present = repo_root.join("lib").join("libdamned_fw.so").is_file()
        || build_dir.join("libdamned_fw.so").is_file()
        || Path::new("/usr/local/lib/libdamned_fw.so").is_file();

    let loader_present = repo_root.join("bin").join("damned-loader").is_file()
        || Path::new("/usr/local/bin/damned-loader").is_file();

    if !found_any && abi_version.is_none() && !shared_lib_present && !loader_present {
        return DamnedFwStackInfo::default();
    }

    DamnedFwStackInfo {
        detected: true,
        fw_dir: Some(sanitize_display(&build_dir.display().to_string())),
        abi_version,
        shared_lib_present,
        loader_present,
        artifacts,
    }
}

/// Parses `#define DAMNED_FW_VERSION 0x002F0000u` into `"v47.0.0"`.
pub fn parse_damned_fw_abi_version(header_content: &str) -> Option<String> {
    for line in header_content.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("#define") else {
            continue;
        };
        let mut tokens = rest.split_whitespace();
        let Some(name) = tokens.next() else {
            continue;
        };
        if name != "DAMNED_FW_VERSION" {
            continue;
        }
        let Some(raw_val_tok) = tokens.next() else {
            continue;
        };
        let val_tok = raw_val_tok
            .split("//")
            .next()
            .unwrap_or(raw_val_tok)
            .split("/*")
            .next()
            .unwrap_or(raw_val_tok);
        let hex = val_tok
            .trim_start_matches("0x")
            .trim_start_matches("0X")
            .trim_end_matches(['u', 'U', 'l', 'L']);
        if let Ok(raw) = u32::from_str_radix(hex, 16) {
            let major = (raw >> 16) & 0xFF;
            let minor = (raw >> 8) & 0xFF;
            let patch = raw & 0xFF;
            return Some(format!("v{major}.{minor}.{patch}"));
        }
    }
    None
}

fn resolve_fw_dir(override_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = override_dir {
        if p.exists() {
            return Some(p.to_path_buf());
        }
        return None;
    }

    if let Ok(env_dir) = env::var("DAMNED_FW_DIR")
        && !env_dir.trim().is_empty()
    {
        let p = PathBuf::from(env_dir.trim());
        if p.exists() {
            return Some(p);
        }
    }

    let mut candidates: Vec<PathBuf> = vec![
        PathBuf::from("/usr/local/share/damned-fw"),
        PathBuf::from("/opt/damned-fw"),
    ];

    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join("damned-fw"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("damned-fw"));
            // Scan one sibling directory level for repos containing `damned-fw/build`
            if let Ok(entries) = fs::read_dir(parent) {
                let mut sibs: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path().join("damned-fw"))
                    .filter(|p| p.is_dir())
                    .collect();
                sibs.sort();
                candidates.extend(sibs);
            }
        }
    }

    if let Ok(home) = env::var("HOME") {
        let h = PathBuf::from(home);
        candidates.push(h.join(".local/share/damned-fw"));
        candidates.push(h.join("damned-fw"));
    }

    candidates.into_iter().find(|c| {
        c.join("build").join("damned_brisc_fw.bin").is_file()
            || c.join("damned_brisc_fw.bin").is_file()
            || c.join("include").join("damned_fw_abi.h").is_file()
    })
}

/// Passively inspects `/proc/locks` to determine if any process currently holds a `flock()` on
/// `/tmp/tt_damned_hw_dev{N}.lock` or `/tmp/tt_damned_hw.lock` without opening device nodes or
/// acquiring any locks. Matches `(dev_major, dev_minor, inode)` to avoid cross-FS collisions.
pub fn scan_damned_hw_locks(ordinals: &[u32]) -> HashMap<u32, Option<u32>> {
    let mut result = HashMap::new();
    let Ok(proc_locks) = fs::read_to_string("/proc/locks") else {
        return result;
    };
    let lock_holders = parse_proc_locks(&proc_locks);

    let global_holder = file_dev_inode(Path::new("/tmp/tt_damned_hw.lock"))
        .and_then(|key| lock_holders.get(&key).copied());

    for &ord in ordinals {
        let path = format!("/tmp/tt_damned_hw_dev{ord}.lock");
        let per_dev_holder =
            file_dev_inode(Path::new(&path)).and_then(|key| lock_holders.get(&key).copied());
        if let Some(pid) = per_dev_holder.or(global_holder) {
            result.insert(ord, Some(pid));
        } else if Path::new(&path).exists() {
            result.insert(ord, None);
        }
    }
    result
}

#[cfg(target_os = "linux")]
fn file_dev_inode(path: &Path) -> Option<(u32, u32, u64)> {
    let meta = fs::metadata(path).ok()?;
    let dev = meta.dev();
    let major = libc::major(dev);
    let minor = libc::minor(dev);
    Some((major, minor, meta.ino()))
}

#[cfg(not(target_os = "linux"))]
fn file_dev_inode(path: &Path) -> Option<(u32, u32, u64)> {
    let meta = fs::metadata(path).ok()?;
    Some((0, 0, meta.ino()))
}

/// Parses Linux `/proc/locks` lines, returning a map of `(dev_major, dev_minor, inode) -> holder_pid`
/// for active (non-waiting) locks.
/// Example line: `1: FLOCK  ADVISORY  WRITE 12345 00:26:987654 0 EOF`
/// Blocked waiter lines contain `->` after the index and are explicitly ignored.
pub fn parse_proc_locks(content: &str) -> HashMap<(u32, u32, u64), u32> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 6 || parts[1] == "->" {
            continue;
        }
        // parts[0]="1:", parts[1]="FLOCK"|"POSIX"|"OFDLCK", parts[2]="ADVISORY", parts[3]="WRITE"|"READ",
        // parts[4]=pid, parts[5]="hex_maj:hex_min:dec_inode"
        let Ok(pid) = parts[4].parse::<u32>() else {
            continue;
        };
        let mut dev_ino = parts[5].split(':');
        let (Some(maj_s), Some(min_s), Some(ino_s)) =
            (dev_ino.next(), dev_ino.next(), dev_ino.next())
        else {
            continue;
        };
        if let (Ok(maj), Ok(min), Ok(ino)) = (
            u32::from_str_radix(maj_s, 16),
            u32::from_str_radix(min_s, 16),
            ino_s.parse::<u64>(),
        ) {
            map.insert((maj, min, ino), pid);
        }
    }
    map
}
