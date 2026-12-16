//! Follow only the selected port from the boot ROM to its temporary USB network.
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
#[cfg(any(target_os = "linux", test))]
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;
use atlas_first_flash::{FAMILY_FACT, Reach, SERIAL_FACT, Scheme, is_flasher_of};
use atlas_flash_flow::{Loaded, Loader, Say, StepError, Target};
use atlas_session::{Handle, Presence, RealPause, Sessions};

use super::{lock, serial_matches_target, target_serial};

#[cfg(any(target_os = "linux", test))]
fn belongs_to(device: &Path, port: &str) -> bool {
    device
        .ancestors()
        .any(|p| p.file_name().is_some_and(|n| n == port))
}

fn matches_link(
    scheme: Scheme,
    peer: Ipv4Addr,
    source: IpAddr,
    ip: Ipv4Addr,
    mask: Ipv4Addr,
) -> bool {
    source == IpAddr::V4(ip) && scheme.board_ip_for_host_ip(ip, mask) == Some(peer)
}

#[cfg(any(not(target_os = "linux"), test))]
fn find_matching_link(
    scheme: Scheme,
    peer: Ipv4Addr,
    source: Option<IpAddr>,
    v4_addrs: &[(Ipv4Addr, Ipv4Addr)],
) -> bool {
    let Some(source) = source else {
        return false;
    };
    v4_addrs
        .iter()
        .any(|&(ip, mask)| matches_link(scheme, peer, source, ip, mask))
}

/// Query local routing without sending a datagram. A default LAN route to the
/// computed address, or a lease on another camera, is not a USB handoff.
pub(super) fn check_link(scheme: Scheme, target: &Target) -> Result<(), String> {
    let (peer, _) = scheme.address(target_serial(target))?;
    if peer.is_loopback() {
        // The local simulator has no USB interface.
        return Ok(());
    }
    let port = &target.port;
    let route = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|socket| {
        socket.connect((peer, scheme.peer_port))?;
        socket.local_addr()
    });
    let interfaces =
        if_addrs::get_if_addrs().map_err(|e| format!("Checking USB networking: {e}"))?;
    #[cfg(target_os = "linux")]
    {
        let mut on_port = false;
        for iface in interfaces {
            let Ok(device) = Path::new("/sys/class/net")
                .join(&iface.name)
                .join("device")
                .canonicalize()
            else {
                continue;
            };
            if !belongs_to(&device, port) {
                continue;
            }
            on_port = true;
            if let if_addrs::IfAddr::V4(ip) = iface.addr
                && let Ok(source) = route
                && matches_link(scheme, peer, source.ip(), ip.ip, ip.netmask)
            {
                return Ok(());
            }
        }
        if on_port {
            Err(format!(
                "Waiting for a USB network address on {port} that reaches {peer}."
            ))
        } else {
            Err(format!("USB {port} has no network interface yet."))
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let v4_addrs: Vec<(Ipv4Addr, Ipv4Addr)> = interfaces
            .into_iter()
            .filter_map(|iface| match iface.addr {
                if_addrs::IfAddr::V4(ip) => Some((ip.ip, ip.netmask)),
                if_addrs::IfAddr::V6(_) => None,
            })
            .collect();
        let source = route.ok().map(|addr| addr.ip());
        if find_matching_link(scheme, peer, source, &v4_addrs) {
            Ok(())
        } else {
            Err(format!(
                "Waiting for a USB network address on {port} that reaches {peer}."
            ))
        }
    }
}

/// A late USB network can appear after the loader lost its last reply.
/// Only advance to the signed greeting. The route alone never authorizes a write.
pub(crate) struct UsbLoader {
    rom: atlas_rpi::RpiLoader,
    scheme: Scheme,
}

impl UsbLoader {
    pub(crate) fn new(driver: Arc<atlas_rpi::RpiDriver>, scheme: Scheme) -> Self {
        Self {
            rom: atlas_rpi::RpiLoader::new(driver),
            scheme,
        }
    }
}

#[async_trait]
impl Loader for UsbLoader {
    fn family(&self) -> &str {
        self.rom.family()
    }

    fn label(&self) -> &str {
        self.rom.label()
    }

    async fn returned(&self, target: &Target) -> bool {
        self.rom.returned(target).await
    }

    async fn load(&self, target: &Target, say: &Say<'_>) -> Result<Loaded, StepError> {
        if check_link(self.scheme, target).is_err() {
            let result = self.rom.load(target, say).await;
            // The network gadget may have replaced the ROM while the boot
            // protocol was waiting for its second USB enumeration.
            if result.is_ok()
                || matches!(result, Err(StepError::Cancelled))
                || check_link(self.scheme, target).is_err()
            {
                return result;
            }
        }
        Ok(Loaded {
            words: format!(
                "USB {} is online. Checking board identity before transfer.",
                target.port
            ),
            facts: Vec::new(),
        })
    }
}

/// One flash owns its temporary monitor. A new attempt reads a fresh signed
/// greeting, keeping the key of the identified flasher for the rest of the run.
pub(crate) struct UsbReach {
    scheme: Scheme,
    session: Mutex<Option<Sessions>>,
    key: OnceLock<[u8; 32]>,
}

impl UsbReach {
    pub(crate) fn new(scheme: Scheme) -> Self {
        Self {
            scheme,
            session: Mutex::default(),
            key: OnceLock::new(),
        }
    }
}

#[async_trait]
impl Reach for UsbReach {
    async fn reach(&self, target: &Target, say: &Say<'_>) -> Result<Handle, StepError> {
        // Dropping a monitor joins its thread. Keep that work off the UI executor.
        let old = lock(&self.session).take();
        if let Some(old) = old {
            let _ = tokio::task::spawn_blocking(move || drop(old)).await;
        }
        let peer = self
            .scheme
            .peer(target_serial(target))
            .map_err(StepError::Refused)?;
        check_link(self.scheme, target).map_err(StepError::Again)?;
        say(format!(
            "Checking the flasher on USB {} at {peer}",
            target.port
        ));
        let sessions = Sessions::new(Arc::new(RealPause));
        let handle = match self.key.get() {
            Some(key) => sessions.handle_pinned(&peer, *key),
            None => sessions.handle(&peer),
        }
        .ok_or_else(|| StepError::Refused(format!("The flasher at {peer} is turned off")))?;
        *lock(&self.session) = Some(sessions);
        let mut changes = handle.watch();
        let reply = tokio::time::timeout(
            atlas_session::LEMNOS_CALL_DEADLINE,
            changes.wait_for(|p| !matches!(p, Presence::Searching)),
        )
        .await;
        let Ok(Ok(reply)) = reply else {
            return Err(StepError::Again(format!(
                "Waiting for the flasher at {peer} to identify itself."
            )));
        };
        let node = match &*reply {
            Presence::Found(node) => node,
            Presence::Replaced { .. } => {
                return Err(StepError::Refused(
                    "The flasher's device key changed. Check the selected board before continuing."
                        .into(),
                ));
            }
            Presence::Lost(reason) => {
                return Err(StepError::Again(format!(
                    "Waiting for the flasher at {peer}: {reason}"
                )));
            }
            Presence::Searching => return Err(StepError::Again(format!("Connecting to {peer}"))),
        };
        if node.state() == Some("running")
            && node
                .fact(SERIAL_FACT)
                .is_some_and(|serial| serial_matches_target(serial, target_serial(target)))
        {
            return Err(StepError::Refused(format!(
                "{} is already running its installed system. Put it back in USB boot mode on {} and retry. No image was sent.",
                target.key, target.port
            )));
        }
        is_flasher_of(
            node.state(),
            node.fact(SERIAL_FACT),
            node.fact(FAMILY_FACT),
            target,
        )?;
        self.key.get_or_init(|| node.public_key);
        Ok(handle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sibling_ports_and_a_default_lan_route_do_not_cross_match() {
        let scheme = Scheme::built_in().unwrap();
        let (one, _) = scheme.address("b00a37bc").unwrap();
        let (two, _) = scheme.address("e5226d57").unwrap();
        let lease = Ipv4Addr::new(172, 31, 12, 85);
        let mask = Ipv4Addr::new(255, 255, 255, 248);
        let device = Path::new("/sys/devices/usb1/1-4/1-4.1/1-4.1:1.1");
        assert!(belongs_to(device, "1-4.1"));
        assert!(!belongs_to(device, "1-4.2"));
        assert!(matches_link(scheme, one, lease.into(), lease, mask));
        assert!(!matches_link(scheme, two, lease.into(), lease, mask));
        assert!(!matches_link(
            scheme,
            one,
            Ipv4Addr::new(192, 168, 0, 73).into(),
            lease,
            mask
        ));
    }

    #[test]
    fn non_linux_link_matching_requires_routed_usb_subnet() {
        let scheme = Scheme::built_in().unwrap();
        let (one, _) = scheme.address("b00a37bc").unwrap();
        let (two, _) = scheme.address("e5226d57").unwrap();
        let lease = Ipv4Addr::new(172, 31, 12, 85);
        let mask = Ipv4Addr::new(255, 255, 255, 248);
        let lan = Ipv4Addr::new(192, 168, 0, 73);
        let lan_mask = Ipv4Addr::new(255, 255, 255, 0);
        let addrs = [(lan, lan_mask), (lease, mask)];

        assert!(find_matching_link(scheme, one, Some(lease.into()), &addrs));
        assert!(!find_matching_link(scheme, two, Some(lease.into()), &addrs));
        assert!(!find_matching_link(scheme, one, Some(lan.into()), &addrs));
        assert!(!find_matching_link(scheme, one, None, &addrs));
    }

    #[cfg(feature = "sim")]
    #[tokio::test]
    async fn flasher_retry_reads_fresh_facts_and_refuses_another_serial() {
        use atlas_sim_node::{Hello, Kind, SimNode};
        let dir = atlas_sim_node::socket::node_dir("app-late-flasher").unwrap();
        let node = SimNode::start_owned(dir, &Kind::WithLemnos(Hello::default()), None).unwrap();
        let scheme = Scheme::parse(&format!(
            "scheme=serial-hash-v1\nbase=127.0.0.0/30\nprefix=30\npeer_port={}",
            node.network().port()
        ))
        .unwrap();
        let target = Target {
            key: "rpi:89abcdef".into(),
            board: "simulated".into(),
            family: "rpi".into(),
            port: "1-4.1".into(),
        };
        let reach = UsbReach::new(scheme);
        assert!(matches!(
            reach.reach(&target, &|_| {}).await,
            Err(StepError::Refused(why)) if why.contains("already running")
        ));
        // The simulated comm core always reports Running. Change a signed fact it
        // does publish; the next greeting must reject this other serial.
        node.change_hello(|hello| hello.serial = "01234567b00a37bc".into());
        tokio::time::timeout(atlas_sim_node::DEADLINE, async {
            loop {
                match reach.reach(&target, &|_| {}).await {
                    Err(StepError::Refused(why)) if why.contains("already running") => {
                        tokio::task::yield_now().await
                    }
                    Err(StepError::Refused(why)) => {
                        assert!(why.contains("01234567b00a37bc"), "{why}");
                        break;
                    }
                    Err(StepError::Again(_)) => tokio::task::yield_now().await,
                    _ => panic!("a running node must not be used as a flasher"),
                }
            }
        })
        .await
        .expect("updated serial");
    }
}
