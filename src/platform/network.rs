//! 本机活跃网卡 IPv4 地址枚举，供局域网模式下选择终端代理命令使用的 IP。

use std::collections::HashSet;
use std::net::Ipv4Addr;

/// 活跃非回环网卡上的单个 IPv4 地址条目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NetworkInterfaceIp {
    /// 系统提供的网卡友好名称（Windows `FriendlyName` / Unix `ifa_name`）。
    pub(crate) name: String,
    /// 点分十进制 IPv4 地址。
    pub(crate) ip: String,
}

/// 枚举当前可用的非回环 IPv4 网卡地址（私网地址优先，按名称与地址稳定排序并按 IP 去重）。
pub(crate) fn list_lan_ipv4_interfaces() -> Vec<NetworkInterfaceIp> {
    normalize_lan_interfaces(collect_raw_ipv4_interfaces())
}

/// 过滤无效或不可用于局域网访问的地址，并按私网 > CGNAT > 其他地址分级排序、按 IP 去重。
fn normalize_lan_interfaces(raw: Vec<(String, Ipv4Addr)>) -> Vec<NetworkInterfaceIp> {
    let mut candidates: Vec<(u8, String, String, Ipv4Addr)> = raw
        .into_iter()
        .filter(|(_, ip)| {
            !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_multicast())
        })
        .map(|(name, ip)| {
            let trimmed = name.trim();
            let display_name = if trimmed.is_empty() {
                ip.to_string()
            } else {
                trimmed.to_owned()
            };
            let tier = address_priority_tier(ip);
            (tier, display_name.to_lowercase(), display_name, ip)
        })
        .collect();

    candidates.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.octets().cmp(&b.3.octets()))
    });

    let mut seen_ips = HashSet::new();
    candidates
        .into_iter()
        .filter_map(|(_, _, name, ip)| {
            if seen_ips.insert(ip) {
                Some(NetworkInterfaceIp {
                    name,
                    ip: ip.to_string(),
                })
            } else {
                None
            }
        })
        .collect()
}

/// 地址展示优先级：RFC 1918 局域网私网最前，其次 CGNAT（100.64.0.0/10，常见于虚拟网卡/VPN），其余在后。
fn address_priority_tier(ip: Ipv4Addr) -> u8 {
    if ip.is_private() {
        0
    } else {
        let octets = ip.octets();
        if octets[0] == 100 && (octets[1] & 0b1100_0000) == 64 {
            1
        } else {
            2
        }
    }
}

#[cfg(target_os = "windows")]
fn collect_raw_ipv4_interfaces() -> Vec<(String, Ipv4Addr)> {
    use std::ffi::CStr;
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IF_TYPE_SOFTWARE_LOOPBACK, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    // 使用 Vec<u64> 保证 8 字节对齐，满足 IP_ADAPTER_ADDRESSES_LH 结构体对齐要求。
    let mut buf: Vec<u64> = vec![0; 2048];
    let mut buf_len = (buf.len() * size_of::<u64>()) as u32;
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;

    let mut status = unsafe {
        GetAdaptersAddresses(
            AF_INET as u32,
            flags,
            std::ptr::null(),
            buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
            &mut buf_len,
        )
    };

    for _ in 0..3 {
        if status != ERROR_BUFFER_OVERFLOW {
            break;
        }
        let words = (buf_len as usize).div_ceil(size_of::<u64>()).max(1);
        buf.resize(words, 0);
        buf_len = (buf.len() * size_of::<u64>()) as u32;
        status = unsafe {
            GetAdaptersAddresses(
                AF_INET as u32,
                flags,
                std::ptr::null(),
                buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                &mut buf_len,
            )
        };
    }

    if status != NO_ERROR || buf_len == 0 {
        return Vec::new();
    }

    let mut result = Vec::new();
    let mut adapter = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !adapter.is_null() {
        let current = unsafe { &*adapter };
        if current.OperStatus == IfOperStatusUp && current.IfType != IF_TYPE_SOFTWARE_LOOPBACK {
            let friendly = read_pwstr_lossy(current.FriendlyName);
            let adapter_name = if friendly.is_empty() && !current.AdapterName.is_null() {
                unsafe { CStr::from_ptr(current.AdapterName.cast()) }
                    .to_string_lossy()
                    .into_owned()
            } else {
                friendly
            };

            let mut unicast = current.FirstUnicastAddress;
            while !unicast.is_null() {
                let addr_entry = unsafe { &*unicast };
                let sa = addr_entry.Address.lpSockaddr;
                if !sa.is_null()
                    && (addr_entry.Address.iSockaddrLength as usize) >= size_of::<SOCKADDR_IN>()
                    && unsafe { (*sa).sa_family } == AF_INET
                {
                    let sin = unsafe { &*(sa.cast::<SOCKADDR_IN>()) };
                    let b = unsafe { sin.sin_addr.S_un.S_un_b };
                    result.push((
                        adapter_name.clone(),
                        Ipv4Addr::new(b.s_b1, b.s_b2, b.s_b3, b.s_b4),
                    ));
                }
                unicast = addr_entry.Next;
            }
        }
        adapter = current.Next;
    }

    result
}

#[cfg(target_os = "windows")]
fn read_pwstr_lossy(ptr: windows_sys::core::PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 256 {
        let ch = unsafe { *ptr.add(len) };
        if ch == 0 {
            break;
        }
        len += 1;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    String::from_utf16_lossy(slice)
}

#[cfg(unix)]
fn collect_raw_ipv4_interfaces() -> Vec<(String, Ipv4Addr)> {
    use std::ffi::CStr;

    struct IfAddrsGuard(*mut libc::ifaddrs);
    impl Drop for IfAddrsGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { libc::freeifaddrs(self.0) };
            }
        }
    }

    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 || head.is_null() {
        return Vec::new();
    }
    let _guard = IfAddrsGuard(head);

    let mut result = Vec::new();
    let mut cursor = head;
    while !cursor.is_null() {
        let ifa = unsafe { &*cursor };
        let is_up = (ifa.ifa_flags & (libc::IFF_UP as u32)) != 0;
        let is_loopback = (ifa.ifa_flags & (libc::IFF_LOOPBACK as u32)) != 0;
        if is_up && !is_loopback && !ifa.ifa_addr.is_null() {
            let family = unsafe { (*ifa.ifa_addr).sa_family as i32 };
            if family == libc::AF_INET {
                let name = if ifa.ifa_name.is_null() {
                    String::new()
                } else {
                    unsafe { CStr::from_ptr(ifa.ifa_name) }
                        .to_string_lossy()
                        .into_owned()
                };
                let sin = unsafe { &*(ifa.ifa_addr.cast::<libc::sockaddr_in>()) };
                // sin_addr.s_addr 为网络字节序（大端），按内存字节解释与平台端序无关。
                let ip = Ipv4Addr::from(sin.sin_addr.s_addr.to_ne_bytes());
                result.push((name, ip));
            }
        }
        cursor = ifa.ifa_next;
    }

    result
}

#[cfg(not(any(target_os = "windows", unix)))]
fn collect_raw_ipv4_interfaces() -> Vec<(String, Ipv4Addr)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_lan_interfaces_filters_sorts_and_deduplicates() {
        let raw = vec![
            ("Loopback".to_owned(), Ipv4Addr::new(127, 0, 0, 1)),
            ("Unspecified".to_owned(), Ipv4Addr::new(0, 0, 0, 0)),
            ("APIPA".to_owned(), Ipv4Addr::new(169, 254, 12, 34)),
            ("Multicast".to_owned(), Ipv4Addr::new(224, 0, 0, 1)),
            ("Broadcast".to_owned(), Ipv4Addr::new(255, 255, 255, 255)),
            ("Tailscale".to_owned(), Ipv4Addr::new(100, 80, 1, 2)),
            ("Public".to_owned(), Ipv4Addr::new(8, 8, 8, 8)),
            ("Wi-Fi".to_owned(), Ipv4Addr::new(192, 168, 1, 20)),
            ("Ethernet".to_owned(), Ipv4Addr::new(10, 0, 0, 5)),
            // 同一 IP 重复出现时只保留排在前面的一条。
            ("Wi-Fi Duplicate".to_owned(), Ipv4Addr::new(192, 168, 1, 20)),
            ("  ".to_owned(), Ipv4Addr::new(172, 16, 0, 9)),
        ];

        let normalized = normalize_lan_interfaces(raw);
        let pairs: Vec<(&str, &str)> = normalized
            .iter()
            .map(|item| (item.name.as_str(), item.ip.as_str()))
            .collect();

        assert_eq!(
            pairs,
            vec![
                ("172.16.0.9", "172.16.0.9"),
                ("Ethernet", "10.0.0.5"),
                ("Wi-Fi", "192.168.1.20"),
                ("Tailscale", "100.80.1.2"),
                ("Public", "8.8.8.8"),
            ]
        );
    }

    #[test]
    fn list_lan_ipv4_interfaces_excludes_invalid_addresses() {
        for item in list_lan_ipv4_interfaces() {
            let ip: Ipv4Addr = item.ip.parse().expect("返回条目应为合法 IPv4");
            assert!(!ip.is_loopback());
            assert!(!ip.is_unspecified());
            assert!(!ip.is_link_local());
            assert!(!ip.is_multicast());
            assert!(!ip.is_broadcast());
            assert!(!item.name.trim().is_empty());
        }
    }
}
