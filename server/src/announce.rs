//! Tells the network at home that Alcova is here and on which port, so an app can list it and nobody types an address. The same way
//! printers and speakers are found: DNS-SD over multicast DNS. A container only gets it out with the network of its host.
use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
use std::net::SocketAddr;

pub const KIND: &str = "_alcova._tcp.local.";

/// It goes on until this is dropped or stopped.
pub struct Announced(ServiceDaemon);
impl Announced {
    /// Says goodbye, so lists don't keep showing it.
    pub fn stop(self) { if let Ok(done) = self.0.shutdown() { let _ = done.recv_timeout(std::time::Duration::from_millis(500)); } }
}

/// None if only this computer can reach it anyway. `behind` is the port of something in front of it that others do reach.
pub fn start(at: SocketAddr, behind: Option<u16>) -> mdns_sd::Result<Option<Announced>> {
    let at = match behind { Some(port) => ([0, 0, 0, 0], port).into(), None if at.ip().is_loopback() => return Ok(None), None => at };
    let computer = sysinfo::System::host_name().unwrap_or_default();
    let daemon = ServiceDaemon::new()?;
    // The app connects by the older kind of address.
    daemon.disable_interface(IfKind::IPv6)?;
    let info = about(&computer, at)?;
    daemon.register(info)?;
    Ok(Some(Announced(daemon)))
}

/// Only the computer's name, the port and the version. Who uses it and what is in it is nobody's business.
fn about(computer: &str, at: SocketAddr) -> mdns_sd::Result<ServiceInfo> {
    let name = computer.split('.').next().filter(|n| !n.is_empty()).unwrap_or("Alcova");
    let host: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let ip = if at.ip().is_unspecified() { String::new() } else { at.ip().to_string() };
    let all = ip.is_empty();
    // Its own host name, as the system may already answer for the computer's.
    let info = ServiceInfo::new(KIND, name, &format!("alcova-{host}.local."), ip.as_str(), at.port(), &[("version", env!("CARGO_PKG_VERSION"))][..])?;
    Ok(if all { info.enable_addr_auto() } else { info })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_says_where_it_is_and_nothing_else() {
        let i = about("Living room.example", "0.0.0.0:8123".parse().unwrap()).unwrap();
        assert_eq!((i.get_port(), i.get_hostname(), i.is_addr_auto()), (8123, "alcova-Living-room.local.", true));
        assert!(i.get_fullname().starts_with("Living room."));
        assert_eq!(i.get_properties().len(), 1);
        let one = about("", "192.0.2.5:80".parse().unwrap()).unwrap();
        assert!(one.get_fullname().starts_with("Alcova.") && !one.is_addr_auto() && one.get_addresses().iter().any(|a| a.to_string().starts_with("192.0.2.5")));
        assert!(start("127.0.0.1:8600".parse().unwrap(), None).unwrap().is_none());
    }
}
