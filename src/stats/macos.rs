use std::io;
use std::ptr;
use std::time::Duration;

use super::{Sample, Statistics};

/// Read per-interface statistics through the NET_RT_IFLIST2 sysctl
/// (one if_msghdr2 per interface). Kernel quirks for non-platform
/// binaries: byte counters advance in 1 KiB steps and wrap at 4 GiB;
/// Interface::update's reset handling copes with the wrap.
pub fn read_samples(timestamp: Duration) -> io::Result<Vec<Sample>> {
    let mib: [libc::c_int; 6] = [libc::CTL_NET, libc::PF_ROUTE, 0, 0, libc::NET_RT_IFLIST2, 0];

    let mut size: libc::size_t = 0;
    if unsafe {
        libc::sysctl(
            mib.as_ptr() as *mut libc::c_int,
            6,
            ptr::null_mut(),
            &mut size,
            ptr::null_mut(),
            0,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }

    let mut buffer = vec![0u8; size];
    let mut attempt = 0;
    loop {
        if buffer.is_empty()
            || unsafe {
                libc::sysctl(
                    mib.as_ptr() as *mut libc::c_int,
                    6,
                    buffer.as_mut_ptr() as *mut libc::c_void,
                    &mut size,
                    ptr::null_mut(),
                    0,
                )
            } == 0
        {
            break;
        }
        let err = io::Error::last_os_error();
        // The interface list can change between the two sysctl calls;
        // the kernel fails with ENOMEM and reports the larger size.
        if err.raw_os_error() != Some(libc::ENOMEM) || size <= buffer.len() || attempt >= 16 {
            return Err(err);
        }
        buffer.resize(size, 0);
        attempt += 1;
    }

    Ok(parse_iflist2(&buffer[..size], timestamp))
}

/// Walk an iflist2 buffer by ifm_msglen. RTM_IFINFO2 messages are
/// longer than sizeof(if_msghdr2) because the kernel appends
/// addresses, and other message types are shorter; stop on a
/// truncated tail rather than read past the buffer.
fn parse_iflist2(buffer: &[u8], timestamp: Duration) -> Vec<Sample> {
    let mut samples = Vec::new();
    let mut offset = 0usize;
    while offset + std::mem::size_of::<u16>() <= buffer.len() {
        let message_length = u16::from_ne_bytes([buffer[offset], buffer[offset + 1]]) as usize;
        if message_length < std::mem::size_of::<u16>() || offset + message_length > buffer.len() {
            break;
        }
        if message_length >= std::mem::size_of::<libc::if_msghdr2>() {
            let message: libc::if_msghdr2 =
                unsafe { ptr::read_unaligned(buffer.as_ptr().add(offset) as *const _) };
            if message.ifm_type == libc::RTM_IFINFO2 as u8 {
                if let Some(name) = index_to_name(message.ifm_index) {
                    let data = &message.ifm_data;
                    // fifo/frame/compressed have no BSD counterpart
                    // and stay zero.
                    samples.push(Sample {
                        name,
                        statistics: Statistics {
                            timestamp,
                            rx_bytes: data.ifi_ibytes,
                            rx_packets: data.ifi_ipackets,
                            rx_errs: data.ifi_ierrors,
                            rx_drop: data.ifi_iqdrops,
                            rx_multicast: data.ifi_imcasts,
                            tx_bytes: data.ifi_obytes,
                            tx_packets: data.ifi_opackets,
                            tx_errs: data.ifi_oerrors,
                            tx_drop: message.ifm_snd_drops as u64,
                            tx_multicast: data.ifi_omcasts,
                            ..Default::default()
                        },
                    });
                }
            }
        }
        offset += message_length;
    }
    samples
}

fn index_to_name(index: libc::c_ushort) -> Option<String> {
    let mut buf = [0 as libc::c_char; libc::IFNAMSIZ];
    if unsafe { libc::if_indextoname(index as u32, buf.as_mut_ptr()) }.is_null() {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let bytes: Vec<u8> = buf[..end].iter().map(|&c| c as u8).collect();
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn walk_synthetic_iflist2_buffer() {
        // One RTM_IFINFO2 message plus a truncated tail byte, which
        // the walk must ignore rather than read past.
        let mut msg: libc::if_msghdr2 = unsafe { std::mem::zeroed() };
        msg.ifm_type = libc::RTM_IFINFO2 as u8;
        msg.ifm_msglen = std::mem::size_of::<libc::if_msghdr2>() as u16;
        msg.ifm_index = 1;
        msg.ifm_snd_drops = 7;
        msg.ifm_data.ifi_ibytes = 500;
        msg.ifm_data.ifi_obytes = 900;
        msg.ifm_data.ifi_ipackets = 5;
        msg.ifm_data.ifi_opackets = 9;
        msg.ifm_data.ifi_ierrors = 1;
        msg.ifm_data.ifi_oerrors = 2;
        msg.ifm_data.ifi_iqdrops = 3;
        msg.ifm_data.ifi_imcasts = 4;
        msg.ifm_data.ifi_omcasts = 6;

        let mut buffer = Vec::new();
        buffer.extend_from_slice(unsafe {
            std::slice::from_raw_parts(&msg as *const _ as *const u8, msg.ifm_msglen as usize)
        });
        buffer.push(0);

        let samples = parse_iflist2(&buffer, Duration::from_secs(1));
        assert_eq!(samples.len(), 1);
        let s = &samples[0].statistics;
        assert_eq!(s.rx_bytes, 500);
        assert_eq!(s.tx_bytes, 900);
        assert_eq!(s.tx_drop, 7);
        assert_eq!(s.rx_drop, 3);
        assert_eq!(s.rx_packets, 5);
        assert_eq!(s.timestamp, Duration::from_secs(1));
    }
}
