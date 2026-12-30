//! Values of the kernel and the user account.

use std::{
    ffi::{CStr, c_int, c_void},
    mem::MaybeUninit,
    ptr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use libc::{uid_t, xsw_usage};

unsafe extern "C" {
    /// From <membership.h>. The crate libc lacks it.
    fn mbr_uid_to_uuid(uid: uid_t, uuid: *mut [u8; 16]) -> c_int;
}

/// Returns the number of the user.
pub(crate) fn user_id() -> uid_t {
    // SAFETY: The function has no preconditions and cannot fail.
    unsafe { libc::getuid() }
}

/// Returns the UUID of the user in the directory of macOS.
pub(crate) fn user_uuid() -> Option<String> {
    let mut uuid = [0_u8; 16];
    // SAFETY: The function writes 16 bytes into the array.
    let result = unsafe { mbr_uid_to_uuid(user_id(), &raw mut uuid) };
    (result == 0).then(|| {
        let digits: String = uuid.iter().map(|byte| format!("{byte:02X}")).collect();
        [
            &digits[..8],
            &digits[8..12],
            &digits[12..16],
            &digits[16..20],
            &digits[20..],
        ]
        .join("-")
    })
}

/// Returns the bytes of memory.
pub(crate) fn memory() -> Option<u64> {
    // SAFETY: Every combination of bits is a valid number.
    unsafe { kernel_value(c"hw.memsize") }
}

/// Returns the bytes in the swap files.
pub(crate) fn swap_used() -> Option<u64> {
    // SAFETY: The structure contains only numbers.
    let usage: xsw_usage = unsafe { kernel_value(c"vm.swapusage") }?;
    Some(usage.xsu_used)
}

/// Returns the number that the kernel uses for the memory pressure.
pub(crate) fn memory_pressure() -> Option<c_int> {
    // SAFETY: Every combination of bits is a valid number.
    unsafe { kernel_value(c"kern.memorystatus_vm_pressure_level") }
}

/// Returns the time of the last start.
pub(crate) fn started_at() -> Option<SystemTime> {
    // SAFETY: The structure contains only numbers.
    let time: libc::timeval = unsafe { kernel_value(c"kern.boottime") }?;
    Some(UNIX_EPOCH + Duration::from_secs(u64::try_from(time.tv_sec).ok()?))
}

/// Returns a value of the kernel, or `None` for a value with another size.
///
/// # Safety
///
/// Every combination of bits must be a valid `T`.
unsafe fn kernel_value<T: Copy>(name: &CStr) -> Option<T> {
    let mut value = MaybeUninit::<T>::uninit();
    let mut size = size_of::<T>();
    // SAFETY: The size is the size of the value, and the kernel writes at most
    // this number of bytes.
    let result = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            value.as_mut_ptr().cast::<c_void>(),
            &raw mut size,
            ptr::null_mut(),
            0,
        )
    };
    // SAFETY: The kernel wrote all bytes, and the caller guarantees the type.
    (result == 0 && size == size_of::<T>()).then(|| unsafe { value.assume_init() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kernel_value_needs_the_right_size() {
        assert!(memory().unwrap() >= 4 << 30);
        // SAFETY: Every combination of bits is a valid number.
        let wrong = unsafe { kernel_value::<[u64; 2]>(c"hw.memsize") };
        assert_eq!(wrong, None);
    }

    #[test]
    fn the_kernel_reports_its_state() {
        assert!(started_at().unwrap() < SystemTime::now());
        assert!(matches!(memory_pressure(), Some(1 | 2 | 4)));
        assert!(swap_used().is_some());
    }

    #[test]
    fn the_uuid_is_the_one_of_the_directory() {
        let output = std::process::Command::new("/usr/bin/dsmemberutil")
            .args(["getuuid", "-u", &user_id().to_string()])
            .output()
            .unwrap();
        let expected = String::from_utf8(output.stdout).unwrap();
        assert_eq!(user_uuid().unwrap(), expected.trim());
    }
}
