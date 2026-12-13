//! Finds an interface's index and IPv6 link-local address.

use std::net::Ipv6Addr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub index: u32,
    pub addr: Ipv6Addr,
}

/// Parses `/proc/net/if_inet6`: address, index, prefix, scope, flags, name.
fn parse(table: &str, name: &str) -> Option<Link> {
    table.lines().find_map(|line| {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() != 6 || f[5] != name {
            return None;
        }
        let addr = Ipv6Addr::from(u128::from_str_radix(f[0], 16).ok()?);
        let index = u32::from_str_radix(f[1], 16).ok()?;
        ((addr.segments()[0] & 0xffc0) == 0xfe80).then_some(Link { index, addr })
    })
}

pub fn lookup(name: &str) -> Result<Link, String> {
    let table = std::fs::read_to_string("/proc/net/if_inet6")
        .map_err(|e| format!("cannot read IPv6 addresses: {e}"))?;
    parse(&table, name).ok_or_else(|| format!("{name} has no IPv6 link-local address"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_link_local_address_of_the_named_interface() {
        let t = "20010db8000000000000000000000001 03 40 00 80 wlan0\n\
                 fe80000000000000021122fffe334455 0a 40 20 80 wlan0\n\
                 00000000000000000000000000000001 01 80 10 80       lo\n";
        let l = parse(t, "wlan0").unwrap();
        assert_eq!(l.index, 10);
        assert_eq!(
            l.addr,
            "fe80::211:22ff:fe33:4455".parse::<Ipv6Addr>().unwrap()
        );
        assert_eq!(parse(t, "lo"), None);
        assert_eq!(parse(t, "eth9"), None);
    }
}
