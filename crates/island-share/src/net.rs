//! Alamat laptop di jaringan lokal, izin Windows Firewall, dan angka acak.

use std::net::Ipv4Addr;

use anyhow::{Result, bail};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH,
    IP_ADAPTER_UNICAST_ADDRESS_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NET_FW_ACTION_ALLOW, NET_FW_PROFILE_TYPE2, NET_FW_RULE_DIR_IN, NetFwPolicy2,
};
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Ole::IEnumVARIANT;
use windows::Win32::System::Variant::{VARIANT, VT_DISPATCH, VariantClear};
use windows::core::Interface;

/// Nomor protokol di aturan firewall.
const TCP: i32 = 6;
const ANY_PROTOCOL: i32 = 256;

/// Lewat apa HP mencapai laptop ini.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    Wifi,
    /// Laptop memakai kabel; HP lewat Wi-Fi router yang sama.
    Ethernet,
    /// HP tersambung ke hotspot seluler yang dipancarkan laptop.
    Hotspot,
    /// Hanya PC ini sendiri (mode pengembangan).
    Loopback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub ip: Ipv4Addr,
    pub network: Network,
    gateway: bool,
    /// Kartu jaringan buatan VPN / mesin virtual.
    synthetic: bool,
    metric: u32,
}

impl Adapter {
    /// Makin kecil makin mungkin HP berada di jaringan yang sama.
    fn rank(&self, hotspot_first: bool) -> Option<(u8, u32)> {
        let rank = match (self.network, self.gateway, self.synthetic) {
            (Network::Hotspot, ..) if hotspot_first => 0,
            (Network::Wifi, true, false) => 1,
            (Network::Ethernet, true, false) => 2,
            (Network::Wifi | Network::Ethernet, true, true) => 3,
            (Network::Hotspot, ..) => 4,
            (Network::Wifi, false, false) => 5,
            // Kabel tanpa gateway: kartu mesin virtual atau kabel ke perangkat lain.
            _ => return None,
        };
        Some((rank, self.metric))
    }
}

/// Alamat yang dipakai di QR. `hotspot_first`: ada perangkat di hotspot laptop ini.
pub fn choose(list: &[Adapter], hotspot_first: bool) -> Option<Adapter> {
    list.iter()
        .filter_map(|a| Some((a.rank(hotspot_first)?, a)))
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, a)| *a)
}

unsafe fn ipv4(address: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    unsafe {
        let raw = address.lpSockaddr;
        if raw.is_null() || (*raw).sa_family != AF_INET {
            return None;
        }
        let v4 = raw as *const SOCKADDR_IN;
        // Urutan byte jaringan sudah sama dengan urutan oktet.
        Some(Ipv4Addr::from((*v4).sin_addr.S_un.S_addr.to_ne_bytes()))
    }
}

/// Kartu Wi-Fi dan kabel yang tersambung beserta alamat IPv4-nya.
pub fn adapters() -> Result<Vec<Adapter>> {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024u32;
    let mut buffer: Vec<u64>;
    let mut tries = 0;
    loop {
        buffer = vec![0; size.div_ceil(8) as usize];
        let code = unsafe {
            GetAdaptersAddresses(
                AF_INET.0 as u32,
                flags,
                None,
                Some(buffer.as_mut_ptr().cast()),
                &mut size,
            )
        };
        const ERROR_BUFFER_OVERFLOW: u32 = 111;
        const ERROR_NO_DATA: u32 = 232;
        tries += 1;
        match code {
            0 => break,
            ERROR_NO_DATA => return Ok(Vec::new()),
            ERROR_BUFFER_OVERFLOW if tries < 4 => {}
            _ => bail!("GetAdaptersAddresses: kode {code}"),
        }
    }
    let mut list = Vec::new();
    let mut next = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    unsafe {
        while let Some(a) = next.as_ref() {
            next = a.Next;
            if a.OperStatus != IfOperStatusUp {
                continue;
            }
            let description = a.Description.to_string().unwrap_or_default().to_lowercase();
            let network = match a.IfType {
                IF_TYPE_IEEE80211 if description.contains("wi-fi direct") => Network::Hotspot,
                IF_TYPE_IEEE80211 => Network::Wifi,
                IF_TYPE_ETHERNET_CSMACD => Network::Ethernet,
                _ => continue, // loopback, VPN, terowongan
            };
            let gateway = a
                .FirstGatewayAddress
                .as_ref()
                .is_some_and(|g| ipv4(&g.Address).is_some());
            let synthetic = ["virtual", "vpn", "tap-", "wintun", "vmware"]
                .iter()
                .any(|w| description.contains(w))
                && network != Network::Hotspot;
            let mut unicast = a.FirstUnicastAddress as *const IP_ADAPTER_UNICAST_ADDRESS_LH;
            while let Some(u) = unicast.as_ref() {
                unicast = u.Next;
                if let Some(ip) = ipv4(&u.Address)
                    && !ip.is_link_local()
                    && !ip.is_loopback()
                    && !ip.is_unspecified()
                {
                    list.push(Adapter {
                        ip,
                        network,
                        gateway,
                        synthetic,
                        metric: a.Ipv4Metric,
                    });
                }
            }
        }
    }
    Ok(list)
}

/// Aturan masuk untuk program ini di Windows Firewall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rules {
    allow: bool,
    block: bool,
}

impl Rules {
    /// Aturan blokir selalu menang; tanpa aturan sama sekali berlaku sikap bawaan firewall.
    fn verdict(self, allowed_by_default: bool) -> bool {
        !self.block && (self.allow || allowed_by_default)
    }
}

/// Apakah Windows Firewall mengizinkan koneksi masuk ke program ini? `None` = tidak diketahui.
/// COM harus sudah aktif di thread pemanggil. Hanya membaca, tidak pernah mengubah aturan.
pub fn inbound_allowed() -> Option<bool> {
    let exe = std::env::current_exe().ok()?;
    program_allowed(&exe.to_string_lossy()).ok()
}

fn program_allowed(exe: &str) -> windows::core::Result<bool> {
    unsafe {
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
        let current = policy.CurrentProfileTypes()?;
        let mut default_allow = true;
        for bit in [1, 2, 4].into_iter().filter(|b| current & b != 0) {
            let profile = NET_FW_PROFILE_TYPE2(bit);
            if !policy.get_FirewallEnabled(profile)?.as_bool() {
                continue;
            }
            if policy.get_BlockAllInboundTraffic(profile)?.as_bool() {
                return Ok(false);
            }
            default_allow &= policy.get_DefaultInboundAction(profile)? == NET_FW_ACTION_ALLOW;
        }
        if default_allow {
            return Ok(true);
        }
        let mut found = Rules::default();
        let list: IEnumVARIANT = policy.Rules()?._NewEnum()?.cast()?;
        loop {
            let mut item = [VARIANT::default()];
            let mut fetched = 0;
            if list.Next(&mut item, &mut fetched).is_err() || fetched == 0 {
                break;
            }
            let rule = {
                let v = &item[0].Anonymous.Anonymous;
                let object = if v.vt == VT_DISPATCH {
                    v.Anonymous.pdispVal.as_ref()
                } else {
                    None
                };
                object.and_then(|d| d.cast::<INetFwRule>().ok())
            };
            let _ = VariantClear(&mut item[0]);
            let Some(rule) = rule else { continue };
            let Ok(program) = rule.ApplicationName() else {
                continue;
            };
            if program.is_empty() || !String::from_utf16_lossy(&program).eq_ignore_ascii_case(exe) {
                continue;
            }
            let applies = rule.Enabled()?.as_bool()
                && rule.Direction()? == NET_FW_RULE_DIR_IN
                && rule.Profiles()? & current != 0
                && matches!(rule.Protocol()?, TCP | ANY_PROTOCOL);
            if applies {
                match rule.Action()? {
                    NET_FW_ACTION_ALLOW => found.allow = true,
                    _ => found.block = true,
                }
            }
        }
        Ok(found.verdict(default_allow))
    }
}

/// Teks acak yang aman di URL, 6 bit per huruf (generator kriptografis Windows).
pub fn random_text(letters: usize) -> Result<String> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut bytes = vec![0u8; letters];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok()? };
    Ok(bytes
        .iter()
        .map(|b| ALPHABET[(b & 63) as usize] as char)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(ip: [u8; 4], network: Network, gateway: bool, synthetic: bool) -> Adapter {
        Adapter {
            ip: ip.into(),
            network,
            gateway,
            synthetic,
            metric: 25,
        }
    }

    #[test]
    fn picks_the_network_the_phone_is_on() {
        let wifi = adapter([192, 168, 1, 7], Network::Wifi, true, false);
        let cable = adapter([192, 168, 1, 8], Network::Ethernet, true, false);
        let vpn = adapter([10, 8, 0, 2], Network::Ethernet, true, true);
        let vm = adapter([172, 20, 0, 1], Network::Ethernet, false, true);
        let hotspot = adapter([192, 168, 137, 1], Network::Hotspot, false, false);
        let all = [vm, vpn, hotspot, cable, wifi];
        assert_eq!(choose(&all, false), Some(wifi));
        assert_eq!(choose(&all, true), Some(hotspot), "HP ada di hotspot laptop");
        assert_eq!(choose(&[vm, vpn, cable], true), Some(cable));
        assert_eq!(choose(&[vm, hotspot], false), Some(hotspot));
        assert_eq!(
            choose(&[vm], false),
            None,
            "mesin virtual saja = tidak ada jaringan"
        );
        assert_eq!(choose(&[], false), None);
        let faster = Adapter { metric: 5, ..wifi };
        assert_eq!(choose(&[wifi, faster], false), Some(faster));
    }

    #[test]
    fn this_pc_can_be_queried() {
        // Isi tergantung mesinnya; yang diuji: panggilannya berhasil dan hasilnya masuk akal.
        for a in adapters().unwrap() {
            assert!(!a.ip.is_loopback() && !a.ip.is_link_local(), "{a:?}");
        }
    }

    #[test]
    fn firewall_rules() {
        let rules = |allow, block| Rules { allow, block };
        assert!(!rules(false, false).verdict(false), "belum pernah diizinkan");
        assert!(rules(true, false).verdict(false));
        assert!(!rules(true, true).verdict(false), "blokir menang");
        assert!(!rules(false, true).verdict(true));
        assert!(rules(false, false).verdict(true), "firewall mati atau longgar");
    }

    /// Bukan test tetap: mencetak jawaban untuk program di `ISLAND_FW` (dipisah `;`).
    #[test]
    #[ignore = "bergantung pada aturan di PC ini"]
    fn firewall_answer_for_a_program() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            );
        }
        for exe in std::env::var("ISLAND_FW").unwrap_or_default().split(';') {
            let start = std::time::Instant::now();
            println!("{exe}: {:?} ({:?})", program_allowed(exe), start.elapsed());
        }
    }

    #[test]
    fn random_text_is_url_safe_and_unique() {
        let (a, b) = (random_text(16).unwrap(), random_text(16).unwrap());
        assert_eq!(a.len(), 16);
        assert_ne!(a, b);
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
    }
}
