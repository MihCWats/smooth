//! The VPN connections that are set up in Windows: which there are, and connecting them. And whether an app has one of its own.
use crate::util::text;
use windows::core::{Interface, Result};
use windows::Networking::Vpn::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, AF_UNSPEC};

pub const PAGE: &str = "ms-settings:network-vpn";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vpn {
    pub name: String,
    pub connected: bool,
    /// An app has made it, such as Tailscale, and only that app can end it.
    pub app: bool,
}

fn profiles() -> Result<(VpnManagementAgent, Vec<IVpnProfile>)> {
    let a = VpnManagementAgent::new()?;
    let all = a.GetProfilesAsync()?.join()?.into_iter().collect();
    Ok((a, all))
}
pub fn list() -> Vec<Vpn> {
    let one = |p: &IVpnProfile| {
        // Those of apps from the Store have a type of their own.
        let state = p.cast::<VpnNativeProfile>().and_then(|p| p.ConnectionStatus()).or_else(|_| p.cast::<VpnPlugInProfile>()?.ConnectionStatus());
        Some(Vpn { name: p.ProfileName().ok()?.to_string(), connected: state == Ok(VpnManagementConnectionStatus::Connected), app: false })
    };
    let mut all: Vec<Vpn> = profiles().map_or(vec![], |(_, all)| all.iter().filter_map(one).collect());
    for v in apps() {
        if !all.iter().any(|a| a.name == v.name) {
            all.push(v);
        }
    }
    all
}
/// Those of apps, while they are connected. Each of these has its own way to be switched, but they all bring an adapter that is
/// neither a network card nor a virtual switch (`IF_TYPE_PROP_VIRTUAL`): the drivers of WireGuard and OpenVPN say so, and most apps
/// use one of them.
fn apps() -> Vec<Vpn> {
    let mut out = vec![];
    let with_address = addressed();
    let mut table = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut table).is_err() || table.is_null() {
            return out;
        }
        for row in std::slice::from_raw_parts((&raw const (*table).Table).cast::<MIB_IF_ROW2>(), (*table).NumEntries as usize) {
            // Filters repeat the adapter below them.
            let filter = row.InterfaceAndOperStatusFlags._bitfield & 2 != 0;
            // One that waits for its app has no address of its own.
            if row.Type == IF_TYPE_PROP_VIRTUAL && !filter && row.OperStatus == IfOperStatusUp && with_address.contains(&row.InterfaceIndex) {
                out.push(Vpn { name: text(&row.Alias), connected: true, app: true });
            }
        }
        FreeMibTable(table.cast());
    }
    out.retain(|v| !v.name.is_empty());
    out.sort_by_key(|v| v.name.to_lowercase());
    out
}
/// The adapters with an address that somebody gave them. Those that Windows makes up for itself do not count.
fn addressed() -> Vec<u32> {
    let mut table = std::ptr::null_mut();
    unsafe {
        if GetUnicastIpAddressTable(AF_UNSPEC, &mut table).is_err() || table.is_null() {
            return vec![];
        }
        let rows = std::slice::from_raw_parts((&raw const (*table).Table).cast::<MIB_UNICASTIPADDRESS_ROW>(), (*table).NumEntries as usize);
        let given = |r: &&MIB_UNICASTIPADDRESS_ROW| match r.Address.si_family {
            AF_INET => !matches!(r.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes(), [169, 254, ..]),
            _ => !matches!(r.Address.Ipv6.sin6_addr.u.Byte, [0xfe, 0x80..=0xbf, ..]),
        };
        let all = rows.iter().filter(given).map(|r| r.InterfaceIndex).collect();
        FreeMibTable(table.cast());
        all
    }
}
/// Whether that worked. It can take long, and somebody may have to approve it on a phone.
pub fn switch(name: &str, on: bool) -> bool {
    let done = || {
        let (a, all) = profiles().ok()?;
        let p = all.into_iter().find(|p| p.ProfileName().is_ok_and(|n| n == name))?;
        let a = if on { a.ConnectProfileAsync(&p) } else { a.DisconnectProfileAsync(&p) };
        a.ok()?.join().ok()
    };
    done() == Some(VpnManagementErrorStatus::Ok)
}

#[cfg(test)]
mod tests {
    /// Prints what is there.
    #[test]
    #[ignore]
    fn probe() {
        println!("list {:?}", super::list());
    }
}
