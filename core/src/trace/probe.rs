//! One echo request with a hop limit. On Windows this is the ICMP API that `tracert` uses: it
//! needs no administrator rights.

use super::Reply;
use std::net::IpAddr;
use std::time::Duration;

pub use imp::{Prober, supported};

#[cfg(windows)]
mod imp {
    use super::{Duration, IpAddr, Reply};
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::net::{Ipv4Addr, Ipv6Addr};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        ICMP_ECHO_REPLY, ICMPV6_ECHO_REPLY_LH, IP_OPTION_INFORMATION, IP_SUCCESS, Icmp6CreateFile,
        Icmp6SendEcho2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
    };
    use windows_sys::Win32::Networking::WinSock::SOCKADDR_IN6;

    const AF_INET6: u16 = 23;
    const PAYLOAD: [u8; 32] = *b"hopwho route trace probe........";
    /// Room for the reply header, the echoed payload and an ICMP error message.
    const REPLY_WORDS: usize = 32;

    pub fn supported(_target: IpAddr) -> Result<(), String> {
        Ok(())
    }

    pub struct Prober {
        handle: HANDLE,
        target: IpAddr,
    }

    // SAFETY: the handle is used by the one thread that owns the prober.
    unsafe impl Send for Prober {}

    impl Prober {
        pub fn new(target: IpAddr) -> Result<Self, String> {
            // SAFETY: both calls take no arguments and return a handle or the invalid value.
            let handle = unsafe {
                match target {
                    IpAddr::V4(_) => IcmpCreateFile(),
                    IpAddr::V6(_) => Icmp6CreateFile(),
                }
            };
            if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                return Err("Windows refused to open an ICMP handle".into());
            }
            Ok(Self { handle, target })
        }

        /// Sends one echo request that expires after `ttl` hops and waits for the answer.
        pub fn send(&mut self, ttl: u8, timeout: Duration) -> Reply {
            let options = IP_OPTION_INFORMATION {
                Ttl: ttl,
                Tos: 0,
                Flags: 0,
                OptionsSize: 0,
                OptionsData: null_mut(),
            };
            let timeout = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
            // u64 words keep the buffer aligned for the reply structures.
            let mut buffer = [0u64; REPLY_WORDS];
            let size = (REPLY_WORDS * size_of::<u64>()) as u32;
            match self.target {
                IpAddr::V4(target) => {
                    // SAFETY: the payload, the options and the buffer outlive the call, and
                    // the sizes passed are theirs.
                    let replies = unsafe {
                        IcmpSendEcho(
                            self.handle,
                            u32::from_ne_bytes(target.octets()),
                            PAYLOAD.as_ptr().cast::<c_void>(),
                            PAYLOAD.len() as u16,
                            &options,
                            buffer.as_mut_ptr().cast::<c_void>(),
                            size,
                            timeout,
                        )
                    };
                    if replies == 0 {
                        return Reply::Lost;
                    }
                    // SAFETY: at least one reply was written at the start of the buffer.
                    let reply = unsafe { &*buffer.as_ptr().cast::<ICMP_ECHO_REPLY>() };
                    let from = IpAddr::V4(Ipv4Addr::from(reply.Address.to_ne_bytes()));
                    answer(reply.Status, from)
                }
                IpAddr::V6(target) => {
                    // SAFETY: an all-zero socket address is valid: it means "any".
                    let source: SOCKADDR_IN6 = unsafe { zeroed() };
                    let mut destination: SOCKADDR_IN6 = unsafe { zeroed() };
                    destination.sin6_family = AF_INET6;
                    destination.sin6_addr.u.Byte = target.octets();
                    // SAFETY: as above; no event and no completion routine make the call
                    // synchronous.
                    let replies = unsafe {
                        Icmp6SendEcho2(
                            self.handle,
                            null_mut(),
                            None,
                            null(),
                            &source,
                            &destination,
                            PAYLOAD.as_ptr().cast::<c_void>(),
                            PAYLOAD.len() as u16,
                            &options,
                            buffer.as_mut_ptr().cast::<c_void>(),
                            size,
                            timeout,
                        )
                    };
                    if replies == 0 {
                        return Reply::Lost;
                    }
                    // SAFETY: at least one reply was written at the start of the buffer.
                    let reply = unsafe { &*buffer.as_ptr().cast::<ICMPV6_ECHO_REPLY_LH>() };
                    // The words are stored in network order, so their bytes are the address.
                    let words = reply.Address.sin6_addr;
                    let mut octets = [0u8; 16];
                    for (i, word) in words.iter().enumerate() {
                        octets[2 * i..2 * i + 2].copy_from_slice(&word.to_ne_bytes());
                    }
                    answer(reply.Status, IpAddr::V6(Ipv6Addr::from(octets)))
                }
            }
        }
    }

    /// Success is the target's echo; every other status with a sender is a router on the
    /// way that reported an error, which for a trace is the expired hop limit.
    fn answer(status: u32, from: IpAddr) -> Reply {
        if status == IP_SUCCESS {
            Reply::Target(from)
        } else if from.is_unspecified() {
            Reply::Lost
        } else {
            Reply::Hop(from)
        }
    }

    impl Drop for Prober {
        fn drop(&mut self) {
            // SAFETY: the handle came from IcmpCreateFile or Icmp6CreateFile and is not
            // used again.
            unsafe { IcmpCloseHandle(self.handle) };
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Duration, IpAddr, Reply};

    pub fn supported(_target: IpAddr) -> Result<(), String> {
        Err("The route trace works on Windows only so far.".into())
    }

    pub struct Prober;

    impl Prober {
        pub fn new(target: IpAddr) -> Result<Self, String> {
            supported(target).map(|()| Self)
        }

        pub fn send(&mut self, _ttl: u8, _timeout: Duration) -> Reply {
            Reply::Lost
        }
    }
}
