//! Opt-in, strictly read-only PCIe BAR0 CSM probe for Tenstorrent Grayskull silicon.
//!
//! Safety invariants:
//! - Disabled by default (`--bar0` CLI flag required). Default `tt-top` NEVER opens `/dev/tenstorrent/*`.
//! - Never writes a single byte to BAR0, ARC scratch registers, or TLB config registers.
//! - Auto-skips any card that has active client PIDs or an active `tt_damned_hw_devN.lock` `flock`,
//!   so it never races or disturbs `damned-loader`, `tt-damned`, or `tt-metal`.
//! - Uses RAII guards so file descriptors and `mmap` regions are always cleanly released immediately
//!   after reading the immutable CSM words.

use super::types::{
    Arc2ProbeStatus, Arc2SupervisorState, GrayskullHarvestMap, SimplexBoardProfile,
    SimplexVetoFlags, arc2_q12_4_to_mc, decode_grayskull_harvesting_mask,
};

pub const ARC2_DAMNED_MAGIC: u32 = 0x4152_4332; // "ARC2"
pub const ARC_CSM_BASE: u32 = 0x1000_0000;
pub const ARC_CSM_SIZE: u32 = 512 * 1024;
pub const GS_BAR0_ARC_CSM_OFFSET: usize = 0x1FE8_0000;
pub const GS_BAR0_ARC_CSM_SIZE: usize = 512 * 1024;
pub const ARC2_DAMNED_CSM_OFFSET: usize = 0x0007_0000;
pub const ARC_HARVESTING_FUSE_CSM_OFFSET: usize = 0x0007_836C;
pub const GS_BAR0_MIN_SIZE: usize = 0x2000_0000;

// ARC0 live telemetry table offsets inside CSM (matches `damned_arc2_regs.h` & `tt-kmd/grayskull.c`)
pub const ARC_TELEM_OFF_AICLK: usize = 0x50;
pub const ARC_TELEM_OFF_AXICLK: usize = 0x54;
pub const ARC_TELEM_OFF_ARCCLK: usize = 0x58;
pub const ARC_TELEM_OFF_VCORE_MV: usize = 0x60;
pub const ARC_TELEM_OFF_ASIC_TEMP: usize = 0x64;
pub const ARC_TELEM_OFF_POWER_W: usize = 0x6C;
pub const ARC_TELEM_OFF_CURRENT_A: usize = 0x70;
pub const ARC_TELEM_OFF_TEMP_MAX: usize = 0x78;

#[derive(Debug, Clone, Default)]
pub struct Bar0ProbeResult {
    pub harvesting: Option<GrayskullHarvestMap>,
    pub arc2: Arc2SupervisorState,
    pub arc0_csm_temp_c: Option<f64>,
    pub arc0_csm_power_w: Option<u32>,
    pub arc0_csm_aiclk_mhz: Option<u32>,
}

/// Parses the 16-word (64-byte) `DamnedArc2SharedBlock` read from BAR0 CSM `0x1FEF0000`.
pub fn parse_arc2_shared_block(words: &[u32; 16]) -> Arc2SupervisorState {
    let magic = words[0];
    if magic == 0xFFFF_FFFF {
        return Arc2SupervisorState {
            probe_status: Arc2ProbeStatus::ReadError,
            ..Default::default()
        };
    }
    if magic != ARC2_DAMNED_MAGIC {
        return Arc2SupervisorState {
            probe_status: Arc2ProbeStatus::StandbyUnused,
            ..Default::default()
        };
    }

    let telemetry_csm_addr = words[2];
    let pr0_noc0_xy = words[3];
    let pr0_x = (pr0_noc0_xy & 0x3F) as u8;
    let pr0_y = ((pr0_noc0_xy >> 6) & 0x3F) as u8;
    let board_profile = match words[15] {
        1 => SimplexBoardProfile::GrayskullE75,
        2 => SimplexBoardProfile::GrayskullE150,
        _ => SimplexBoardProfile::Generic,
    };

    Arc2SupervisorState {
        probe_status: Arc2ProbeStatus::Active,
        active: true,
        heartbeat: words[1],
        telemetry_csm_addr: if is_valid_csm_telem_addr(telemetry_csm_addr) {
            Some(telemetry_csm_addr)
        } else {
            None
        },
        pr0_noc0_xy: if pr0_noc0_xy != 0 && pr0_x < 13 && pr0_y < 12 {
            Some((pr0_x, pr0_y))
        } else {
            None
        },
        temp_soft_limit_c: words[4].min(150),
        temp_hard_limit_c: words[5].min(150),
        power_soft_limit_w: words[6].min(2_000),
        live_temp_c: (words[8] <= 200_000).then(|| words[8] as f64 / 1000.0),
        live_power_w: (words[9] <= 2_000).then_some(words[9]),
        live_vcore_mv: (words[10] <= 5_000).then_some(words[10]),
        live_aiclk_mhz: (words[11] <= 5_000).then_some(words[11]),
        veto_flags: SimplexVetoFlags::from_bits(words[12]),
        veto_events_total: words[13],
        board_profile,
    }
}

/// Validates that an ARC0 CSM telemetry address is 4-byte aligned and lies safely inside the
/// 512 KB CSM window with room for the 0x80-byte telemetry table (matches F46 firewall bounds).
pub fn is_valid_csm_telem_addr(addr: u32) -> bool {
    (addr & 3) == 0 && (ARC_CSM_BASE..=(ARC_CSM_BASE + ARC_CSM_SIZE - 0x100)).contains(&addr)
}

/// Parses an ARC0 CSM telemetry table slice (at least 0x80 bytes / 32 u32 words).
pub fn parse_arc0_csm_telem_words(words: &[u32; 32]) -> (Option<f64>, Option<u32>, Option<u32>) {
    let aiclk_word = words[ARC_TELEM_OFF_AICLK / 4];
    let temp_word = words[ARC_TELEM_OFF_ASIC_TEMP / 4];
    let pwr_word = words[ARC_TELEM_OFF_POWER_W / 4];
    if aiclk_word == 0xFFFF_FFFF || temp_word == 0xFFFF_FFFF || pwr_word == 0xFFFF_FFFF {
        return (None, None, None);
    }
    let raw_q4 = temp_word & 0xFFFF;
    let temp_mc = arc2_q12_4_to_mc(raw_q4);
    let temp_c = temp_mc as f64 / 1000.0;
    let temp_opt = if (0.0..=150.0).contains(&temp_c) {
        Some(temp_c)
    } else {
        None
    };
    let power_w = pwr_word & 0xFFFF;
    let aiclk = aiclk_word & 0xFFFF;
    (temp_opt, Some(power_w), Some(aiclk))
}

#[cfg(target_os = "linux")]
pub fn probe_grayskull_bar0_readonly(
    ordinal: u32,
    has_attached_pids: bool,
    flock_locked: bool,
) -> Bar0ProbeResult {
    if has_attached_pids || flock_locked {
        return Bar0ProbeResult {
            arc2: Arc2SupervisorState {
                probe_status: Arc2ProbeStatus::SkippedBusy,
                ..Default::default()
            },
            ..Default::default()
        };
    }

    match linux_impl::probe_bar0_inner(ordinal) {
        Ok(res) => res,
        Err(status) => Bar0ProbeResult {
            arc2: Arc2SupervisorState {
                probe_status: status,
                ..Default::default()
            },
            ..Default::default()
        },
    }
}

#[cfg(not(target_os = "linux"))]
pub fn probe_grayskull_bar0_readonly(
    _ordinal: u32,
    _has_attached_pids: bool,
    _flock_locked: bool,
) -> Bar0ProbeResult {
    Bar0ProbeResult {
        arc2: Arc2SupervisorState {
            probe_status: Arc2ProbeStatus::Unsupported,
            ..Default::default()
        },
        ..Default::default()
    }
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use std::ffi::CString;
    use std::os::unix::io::RawFd;
    use std::ptr;

    use super::*;

    // Matches `tt-kmd` ioctl.h (`TT_IOCTL_MAGIC = 0xFA`, `_IO(0xFA, 2)`)
    const TT_IOCTL_QUERY_MAPPINGS: libc::c_ulong = 0x0000_FA02;
    const TT_MAPPING_RESOURCE0_UC: u32 = 1;

    #[repr(C)]
    #[derive(Default)]
    struct TtQueryMappingsIn {
        output_mapping_count: u32,
        reserved: u32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct TtMapping {
        mapping_id: u32,
        reserved: u32,
        mapping_base: u64,
        mapping_size: u64,
    }

    #[repr(C)]
    struct TtQueryMappings16 {
        input: TtQueryMappingsIn,
        output: [TtMapping; 16],
    }

    struct FdGuard(RawFd);
    impl Drop for FdGuard {
        fn drop(&mut self) {
            if self.0 >= 0 {
                // SAFETY: owned file descriptor returned by `open`.
                unsafe {
                    libc::close(self.0);
                }
            }
        }
    }

    struct FlockGuard(RawFd);
    impl Drop for FlockGuard {
        fn drop(&mut self) {
            if self.0 >= 0 {
                // SAFETY: owned file descriptor with active flock.
                unsafe {
                    libc::flock(self.0, libc::LOCK_UN);
                    libc::close(self.0);
                }
            }
        }
    }

    struct MmapGuard {
        ptr: *mut libc::c_void,
        len: usize,
    }
    impl Drop for MmapGuard {
        fn drop(&mut self) {
            if !self.ptr.is_null() && self.ptr != libc::MAP_FAILED && self.len > 0 {
                // SAFETY: valid mapping returned by `mmap`.
                unsafe {
                    libc::munmap(self.ptr, self.len);
                }
            }
        }
    }

    impl MmapGuard {
        fn read_u32(&self, byte_offset: usize) -> Option<u32> {
            if byte_offset.checked_add(4)? > self.len || (byte_offset & 3) != 0 {
                return None;
            }
            // SAFETY: `byte_offset` is 4-byte aligned and bounds-checked within `self.len`.
            // Volatile read is required for PCIe MMIO BAR0 uncacheable memory.
            unsafe {
                let p = (self.ptr as *const u8).add(byte_offset) as *const u32;
                Some(ptr::read_volatile(p))
            }
        }
    }

    fn try_acquire_nonblocking_shared_lock_path(lock_path: &str) -> Result<Option<FlockGuard>, ()> {
        let Ok(c_path) = CString::new(lock_path) else {
            return Ok(None);
        };
        // Open existing lockfile read-only without creating new temp files if none exists.
        // SAFETY: valid NUL-terminated path.
        let fd = unsafe { libc::open(c_path.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd < 0 {
            return Ok(None);
        }
        // SAFETY: `fd` is open. Non-blocking shared lock fails with EWOULDBLOCK if damned-fw holds LOCK_EX.
        let rc = unsafe { libc::flock(fd, libc::LOCK_SH | libc::LOCK_NB) };
        if rc < 0 {
            unsafe {
                libc::close(fd);
            }
            return Err(());
        }
        Ok(Some(FlockGuard(fd)))
    }

    pub fn probe_bar0_inner(ordinal: u32) -> Result<Bar0ProbeResult, Arc2ProbeStatus> {
        let _global_lock = try_acquire_nonblocking_shared_lock_path("/tmp/tt_damned_hw.lock")
            .map_err(|_| Arc2ProbeStatus::SkippedBusy)?;
        let dev_lock_path = format!("/tmp/tt_damned_hw_dev{ordinal}.lock");
        let _dev_lock = try_acquire_nonblocking_shared_lock_path(&dev_lock_path)
            .map_err(|_| Arc2ProbeStatus::SkippedBusy)?;

        let dev_path = format!("/dev/tenstorrent/{ordinal}");
        let c_dev = CString::new(dev_path).map_err(|_| Arc2ProbeStatus::ReadError)?;
        // SAFETY: valid NUL-terminated device path.
        let raw_fd = unsafe { libc::open(c_dev.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
        if raw_fd < 0 {
            let err = std::io::Error::last_os_error();
            return Err(if err.raw_os_error() == Some(libc::EACCES) {
                Arc2ProbeStatus::PermissionDenied
            } else {
                Arc2ProbeStatus::ReadError
            });
        }
        let fd = FdGuard(raw_fd);

        let mut qm = TtQueryMappings16 {
            input: TtQueryMappingsIn {
                output_mapping_count: 16,
                reserved: 0,
            },
            output: [TtMapping::default(); 16],
        };
        // SAFETY: `qm` matches `tt-kmd` `tenstorrent_query_mappings` ABI layout.
        let rc = unsafe { libc::ioctl(fd.0, TT_IOCTL_QUERY_MAPPINGS, &mut qm) };
        if rc < 0 {
            return Err(Arc2ProbeStatus::ReadError);
        }

        let bar0_map = qm
            .output
            .iter()
            .find(|m| m.mapping_id == TT_MAPPING_RESOURCE0_UC)
            .copied()
            .ok_or(Arc2ProbeStatus::ReadError)?;

        let raw_map_size =
            usize::try_from(bar0_map.mapping_size).map_err(|_| Arc2ProbeStatus::ReadError)?;
        if raw_map_size < GS_BAR0_MIN_SIZE {
            return Err(Arc2ProbeStatus::ReadError);
        }
        let map_size = GS_BAR0_MIN_SIZE;
        let map_off =
            libc::off_t::try_from(bar0_map.mapping_base).map_err(|_| Arc2ProbeStatus::ReadError)?;

        // Strictly PROT_READ: impossible to accidentally mutate device state!
        // SAFETY: valid fd, verified base/size from `TT_IOCTL_QUERY_MAPPINGS`.
        let mapped = unsafe {
            libc::mmap(
                ptr::null_mut(),
                map_size,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fd.0,
                map_off,
            )
        };
        if mapped == libc::MAP_FAILED {
            return Err(Arc2ProbeStatus::ReadError);
        }
        let bar0 = MmapGuard {
            ptr: mapped,
            len: map_size,
        };

        // 1. Read immutable hardware harvesting fuse mask from ARC CSM
        let harvest_raw = bar0
            .read_u32(GS_BAR0_ARC_CSM_OFFSET + ARC_HARVESTING_FUSE_CSM_OFFSET)
            .unwrap_or(0xFFFF_FFFF);
        let harvesting = if harvest_raw != 0xFFFF_FFFF {
            Some(decode_grayskull_harvesting_mask(harvest_raw))
        } else {
            None
        };

        // 2. Read 16-word DamnedArc2SharedBlock at CSM + 0x70000 (BAR0 0x1FEF0000)
        let mut arc2_words = [0u32; 16];
        let arc2_base = GS_BAR0_ARC_CSM_OFFSET + ARC2_DAMNED_CSM_OFFSET;
        for (i, slot) in arc2_words.iter_mut().enumerate() {
            *slot = bar0.read_u32(arc2_base + i * 4).unwrap_or(0xFFFF_FFFF);
        }
        let arc2 = parse_arc2_shared_block(&arc2_words);

        // 3. If ARC2 published a valid ARC0 CSM telemetry pointer, read it read-only too
        let mut arc0_csm_temp_c = None;
        let mut arc0_csm_power_w = None;
        let mut arc0_csm_aiclk_mhz = None;
        if let Some(taddr) = arc2.telemetry_csm_addr
            && is_valid_csm_telem_addr(taddr)
        {
            let csm_off = (taddr - ARC_CSM_BASE) as usize;
            if csm_off + 0x80 <= GS_BAR0_ARC_CSM_SIZE {
                let mut twords = [0u32; 32];
                for (i, slot) in twords.iter_mut().enumerate() {
                    *slot = bar0
                        .read_u32(GS_BAR0_ARC_CSM_OFFSET + csm_off + i * 4)
                        .unwrap_or(0xFFFF_FFFF);
                }
                let (t, p, clk) = parse_arc0_csm_telem_words(&twords);
                arc0_csm_temp_c = t;
                arc0_csm_power_w = p;
                arc0_csm_aiclk_mhz = clk;
            }
        }

        Ok(Bar0ProbeResult {
            harvesting,
            arc2,
            arc0_csm_temp_c,
            arc0_csm_power_w,
            arc0_csm_aiclk_mhz,
        })
    }
}
