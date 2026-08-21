use std::net::{Ipv4Addr, Ipv6Addr};
use std::ptr;

/// First IPv4 address of `ifname` via getifaddrs(3); the detail
/// panel shows "N/A" when absent.
pub fn ipv4_address(ifname: &str) -> Option<String> {
    let mut interfaces: *mut libc::ifaddrs = ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut interfaces) } != 0 {
        return None;
    }
    let mut result = None;
    let mut cursor = interfaces;
    while !cursor.is_null() {
        let ifa = unsafe { &*cursor };
        cursor = ifa.ifa_next;
        if ifa.ifa_addr.is_null() {
            continue;
        }
        let family = unsafe { (*ifa.ifa_addr).sa_family as i32 };
        if family != libc::AF_INET {
            continue;
        }
        let cname = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) };
        if cname.to_bytes() != ifname.as_bytes() {
            continue;
        }
        if let Some(text) = addr_to_string(ifa.ifa_addr, family) {
            result = Some(text);
            break;
        }
    }
    unsafe { libc::freeifaddrs(interfaces) };
    result
}

/// First global-scope IPv6 address of `ifname`, falling back to
/// link-local (fe80::/10) if that is all there is.
pub fn ipv6_address(ifname: &str) -> Option<String> {
    let mut interfaces: *mut libc::ifaddrs = ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut interfaces) } != 0 {
        return None;
    }
    let mut global = None;
    let mut link_local = None;
    let mut cursor = interfaces;
    while !cursor.is_null() {
        let ifa = unsafe { &*cursor };
        cursor = ifa.ifa_next;
        if ifa.ifa_addr.is_null() {
            continue;
        }
        let family = unsafe { (*ifa.ifa_addr).sa_family as i32 };
        if family != libc::AF_INET6 {
            continue;
        }
        let cname = unsafe { std::ffi::CStr::from_ptr(ifa.ifa_name) };
        if cname.to_bytes() != ifname.as_bytes() {
            continue;
        }
        let addr = unsafe { &*(ifa.ifa_addr as *const libc::sockaddr_in6) };
        let text = addr_to_string(ifa.ifa_addr, family);
        let is_link_local =
            addr.sin6_addr.s6_addr[0] == 0xfe && (addr.sin6_addr.s6_addr[1] & 0xc0) == 0x80;
        match (text, is_link_local) {
            (Some(t), false) if global.is_none() => global = Some(t),
            (Some(t), true) if link_local.is_none() => link_local = Some(t),
            _ => {}
        }
    }
    unsafe { libc::freeifaddrs(interfaces) };
    global.or(link_local)
}

/// Convert sockaddr to IP address string using Rust's std::net
fn addr_to_string(sa: *const libc::sockaddr, family: i32) -> Option<String> {
    if family == libc::AF_INET {
        let a = unsafe { &*(sa as *const libc::sockaddr_in) };
        let bytes = u32::from_be(a.sin_addr.s_addr);
        Some(Ipv4Addr::from(bytes).to_string())
    } else {
        let a = unsafe { &*(sa as *const libc::sockaddr_in6) };
        let addr = Ipv6Addr::from(a.sin6_addr.s6_addr);
        Some(addr.to_string())
    }
}
