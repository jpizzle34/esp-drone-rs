//! WiFi SoftAP (`ESP-DRONE_<MAC>`) and UDP socket transport for CRTP.
//!
//! Matches C `wifi_esp32.c`:
//! - SSID: `ESP-DRONE_XXXXXXXXXXXX` (AP MAC uppercase hex)
//! - Password: `12345678` (WPA/WPA2-PSK)
//! - AP IP / gateway: `192.168.43.42/24` with DHCP server enabled
//! - UDP server bound to port `2390`; replies go to the peer's source address
//!   (port `2399` for the stock ESP-Drone app and `--link wifi` dashboard)

use std::io;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use esp_idf_hal::modem::Modem;
use esp_idf_svc::eventloop::{EspSubscription, EspSystemEventLoop, System};
use esp_idf_svc::ipv4;
use esp_idf_svc::netif::{EspNetif, NetifConfiguration, NetifStack};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, Configuration, EspWifi, WifiDeviceId, WifiDriver,
    WifiEvent,
};

use super::crtp::{CrtpPacket, UDP_MAX_PACKET_SIZE};

pub const WIFI_PASSWORD: &str = "12345678";
pub const WIFI_CHANNEL: u8 = 1;
pub const WIFI_MAX_CONNECTIONS: u16 = 3;
pub const AP_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 43, 42);
pub const UDP_LISTEN_PORT: u16 = 2390;

/// Tracks WiFi SoftAP station presence from `WifiEvent` callbacks.
#[derive(Clone)]
pub struct StationTracker {
    connected: Arc<AtomicUsize>,
    disconnect_seen: Arc<AtomicBool>,
}

impl StationTracker {
    fn new() -> Self {
        Self {
            connected: Arc::new(AtomicUsize::new(0)),
            disconnect_seen: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn connected_count(&self) -> usize {
        self.connected.load(Ordering::Acquire)
    }

    /// Returns true once after any `ApStaDisconnected` event.
    pub fn take_disconnect(&self) -> bool {
        self.disconnect_seen.swap(false, Ordering::AcqRel)
    }
}

/// Owns the running SoftAP, event subscription, and bound UDP socket.
pub struct WifiUdpLink {
    _wifi: EspWifi<'static>,
    _sub: EspSubscription<'static, System>,
    socket: UdpSocket,
    stations: StationTracker,
    peer: Option<SocketAddr>,
    ssid: String,
}

impl WifiUdpLink {
    pub fn start(
        modem: Modem<'static>,
        sysloop: EspSystemEventLoop,
        nvs: EspDefaultNvsPartition,
    ) -> anyhow::Result<Self> {
        let stations = StationTracker::new();
        let sub_stations = stations.clone();
        let sub = sysloop
            .subscribe::<WifiEvent, _>(move |event| match event {
                WifiEvent::ApStaConnected(sta) => {
                    let count = sub_stations.connected.fetch_add(1, Ordering::AcqRel) + 1;
                    let m = sta.mac();
                    log::info!(
                        "WiFi station {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} joined (AID={}, total={count})",
                        m[0], m[1], m[2], m[3], m[4], m[5], sta.aid()
                    );
                }
                WifiEvent::ApStaDisconnected(sta) => {
                    let prev = sub_stations
                        .connected
                        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |c| {
                            Some(c.saturating_sub(1))
                        })
                        .unwrap_or(0);
                    let remaining = prev.saturating_sub(1);
                    sub_stations.disconnect_seen.store(true, Ordering::Release);
                    let m = sta.mac();
                    log::warn!(
                        "WiFi station {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X} left (AID={}, remaining={remaining})",
                        m[0], m[1], m[2], m[3], m[4], m[5], sta.aid()
                    );
                }
                _ => {}
            })
            .context("subscribe WifiEvent")?;

        let mut ap_conf = NetifConfiguration::wifi_default_router();
        ap_conf.ip_configuration = Some(ipv4::Configuration::Router(ipv4::RouterConfiguration {
            subnet: ipv4::Subnet {
                gateway: AP_IP,
                mask: ipv4::Mask(24),
            },
            dhcp_enabled: true,
            dns: None,
            secondary_dns: None,
        }));

        let sta_netif = EspNetif::new(NetifStack::Sta).context("create STA netif")?;
        let ap_netif = EspNetif::new_with_conf(&ap_conf).context("create AP netif 192.168.43.42")?;
        let driver = WifiDriver::new(modem, sysloop, Some(nvs)).context("create WifiDriver")?;
        let mut wifi = EspWifi::wrap_all(driver, sta_netif, ap_netif).context("wrap EspWifi")?;

        let mac = wifi
            .get_mac(WifiDeviceId::Ap)
            .context("read WiFi AP MAC")?;
        let ssid = format!(
            "ESP-DRONE_{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
            mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]
        );

        let ap_cfg = AccessPointConfiguration {
            ssid: ssid
                .as_str()
                .try_into()
                .map_err(|_| anyhow::anyhow!("SSID too long"))?,
            password: WIFI_PASSWORD
                .try_into()
                .map_err(|_| anyhow::anyhow!("WiFi password too long"))?,
            channel: WIFI_CHANNEL,
            auth_method: AuthMethod::WPAWPA2Personal,
            max_connections: WIFI_MAX_CONNECTIONS,
            ..Default::default()
        };

        wifi.set_configuration(&Configuration::AccessPoint(ap_cfg))
            .context("set AP WiFi configuration")?;
        wifi.start().context("start WiFi SoftAP")?;

        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, UDP_LISTEN_PORT))
            .with_context(|| format!("bind UDP port {UDP_LISTEN_PORT}"))?;
        socket
            .set_read_timeout(Some(Duration::from_millis(10)))
            .context("set UDP read timeout")?;

        log::info!(
            "WiFi AP ready — SSID: {ssid}, pass: {WIFI_PASSWORD}, IP: {AP_IP}, UDP :{UDP_LISTEN_PORT}"
        );

        Ok(Self {
            _wifi: wifi,
            _sub: sub,
            socket,
            stations,
            peer: None,
            ssid,
        })
    }

    pub fn ssid(&self) -> &str {
        &self.ssid
    }

    pub fn stations(&self) -> &StationTracker {
        &self.stations
    }

    pub fn has_peer(&self) -> bool {
        self.peer.is_some()
    }

    pub fn clear_peer(&mut self) {
        self.peer = None;
    }

    /// Receive one checksum-validated CRTP packet (blocks up to the socket read timeout).
    pub fn recv_crtp(&mut self) -> Option<CrtpPacket> {
        let mut buf = [0u8; 64];
        match self.socket.recv_from(&mut buf) {
            Ok((len, src)) => {
                if let Some(pkt) = CrtpPacket::from_udp(&buf[..len]) {
                    self.peer = Some(src);
                    Some(pkt)
                } else {
                    log::debug!("dropped invalid CRTP UDP packet ({len} bytes from {src})");
                    None
                }
            }
            Err(err)
                if err.kind() == io::ErrorKind::WouldBlock
                    || err.kind() == io::ErrorKind::TimedOut =>
            {
                None
            }
            Err(err) => {
                log::warn!("UDP recv_from error: {err}");
                None
            }
        }
    }

    /// Send one CRTP packet with trailing additive checksum to the active UDP peer.
    pub fn send_crtp(&self, pkt: &CrtpPacket) {
        let Some(peer) = self.peer else {
            return;
        };
        let mut buf = [0u8; UDP_MAX_PACKET_SIZE];
        let n = pkt.to_udp(&mut buf);
        if let Err(err) = self.socket.send_to(&buf[..n], peer) {
            log::debug!("UDP send_to {peer} failed: {err}");
        }
    }
}
