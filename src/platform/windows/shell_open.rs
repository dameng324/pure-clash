//! Windows Shell 打开目录与默认编辑器辅助模块。
//!
//! 使用 Unicode 版 `ShellExecuteW`，避免 `cmd /C start` 带来的控制台闪烁以及
//! 路径包含空格、引号或非 ASCII 字符时的转义风险。

use std::{os::windows::ffi::OsStrExt, path::Path, ptr};

use anyhow::{Context, Result, anyhow, bail};
use windows_sys::Win32::Foundation::{S_FALSE, S_OK};
use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// `ShellExecuteW` 返回 `SE_ERR_NOASSOC`（31）表示该扩展名尚未关联默认打开程序。
const SE_ERR_NOASSOC: isize = 31;

/// 通过 Windows Shell 打开指定目录或文件。
///
/// 若 `fallback_notepad` 为真且文件缺少默认关联程序（如未注册 `.yaml` 编辑器），
/// 自动回退为 `notepad.exe` 打开，确保用户可以直接编辑配置。
pub(crate) fn open_path_in_shell(path: &Path, fallback_notepad: bool) -> Result<()> {
    let _com = ComApartment::initialize_sta()?;
    let file_wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let dir_wide: Option<Vec<u16>> = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| parent.as_os_str().encode_wide().chain(Some(0)).collect());
    let dir_ptr = dir_wide.as_ref().map_or(ptr::null(), |buf| buf.as_ptr());

    // ShellExecuteW 返回值 > 32 表示调用成功；<= 32 为 Shell 错误码。
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            ptr::null(),
            file_wide.as_ptr(),
            ptr::null(),
            dir_ptr,
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code > 32 {
        return Ok(());
    }
    if fallback_notepad && code == SE_ERR_NOASSOC {
        std::process::Command::new("notepad.exe")
            .arg(path)
            .spawn()
            .with_context(|| format!("无法通过记事本打开文件：{}", path.display()))?;
        return Ok(());
    }
    bail!("无法打开路径（ShellExecuteW 返回 {code}）")
}

/// 当前线程的 COM STA 生命周期；仅在本次成功初始化时配对调用 `CoUninitialize`。
struct ComApartment {
    initialized: bool,
}

impl ComApartment {
    fn initialize_sta() -> Result<Self> {
        // RPC_E_CHANGED_MODE（0x80010106）：线程已初始化为不同并发模型时无需重复反初始化。
        const RPC_E_CHANGED_MODE: i32 = 0x80010106u32 as i32;
        let result = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        if result == S_OK || result == S_FALSE {
            return Ok(Self { initialized: true });
        }
        if result == RPC_E_CHANGED_MODE {
            return Ok(Self { initialized: false });
        }
        Err(anyhow!(
            "无法初始化 Windows Shell STA（HRESULT 0x{result:08X}）"
        ))
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}
