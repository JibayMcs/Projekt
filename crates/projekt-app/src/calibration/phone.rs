//! The phone side of the assistant: the page that receives the video, the address to show, and
//! the temporary Wi-Fi of the computer, which is never created without a click.

use std::net::Ipv4Addr;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use projekt_i18n::t;

use super::Job;
use crate::phone_link::addresses::{self, Address};
use crate::phone_link::hotspot::{self, Availability, Hotspot, Manager, Offer, UserConsent};
use crate::phone_link::qr::{QrCode, wifi_text};
use crate::phone_link::server::{PhoneServer, Settings, Status};
use crate::phone_link::storage::ReceivedVideo;
use crate::{phone_link, theme};

/// The addresses are read again this often: a phone may be plugged in at any time.
const REFRESH: Duration = Duration::from_secs(2);

enum Wifi {
    Off,
    Checking(Job<Availability>),
    /// Told to the user, who decides.
    Known(Availability),
    Starting(Job<Result<Hotspot, String>>),
    On(Hotspot),
}

pub struct Phone {
    server: Result<PhoneServer, String>,
    addresses: Vec<Address>,
    read: Instant,
    /// Address chosen by the user. `None`: the recommended one.
    chosen: Option<Ipv4Addr>,
    /// Texts of the QR codes and their images.
    codes: Vec<(String, egui::TextureHandle)>,
    wifi: Wifi,
    wifi_error: Option<String>,
    closing: Option<Job<Option<String>>>,
}

impl Phone {
    pub fn start(ctx: &egui::Context) -> Self {
        let repaint = ctx.clone();
        let server = PhoneServer::start(Settings::default(), move || repaint.request_repaint());
        Self {
            server,
            addresses: addresses::list(),
            read: Instant::now(),
            chosen: None,
            codes: Vec::new(),
            wifi: Wifi::Off,
            wifi_error: None,
            closing: None,
        }
    }

    /// Closes the page, and gives the threads that remove the temporary network: it takes a few
    /// seconds, never on the thread of the interface.
    pub fn leave(mut self) -> Vec<JoinHandle<()>> {
        let network = match &mut self.wifi {
            // The network is removed as soon as it is created: nobody waits for it any more.
            Wifi::Starting(job) => job.thread.take(),
            _ => None,
        };
        let removal = match std::mem::replace(&mut self.wifi, Wifi::Off) {
            Wifi::On(hotspot) => std::thread::Builder::new().name("projekt-hotspot-close".into()).spawn(move || drop(hotspot)).ok(),
            _ => None,
        };
        let closing = self.closing.as_mut().and_then(|job| job.thread.take());
        [network, removal, closing].into_iter().flatten().collect()
    }

    /// News of the threads. Gives the video once it is complete.
    pub fn poll(&mut self, ctx: &egui::Context, notices: &mut Vec<String>) -> Option<ReceivedVideo> {
        if self.read.elapsed() >= REFRESH {
            (self.addresses, self.read) = (addresses::list(), Instant::now());
        }
        ctx.request_repaint_after(REFRESH);
        match &self.wifi {
            Wifi::Checking(job) => {
                if let Some(answer) = job.poll() {
                    self.wifi = answer.map_or(Wifi::Off, Wifi::Known);
                }
            }
            Wifi::Starting(job) => {
                if let Some(answer) = job.poll() {
                    self.wifi = match answer {
                        Some(Ok(hotspot)) => {
                            (self.addresses, self.chosen) = (addresses::list(), hotspot.address());
                            Wifi::On(hotspot)
                        }
                        Some(Err(e)) => {
                            self.wifi_error = Some(e);
                            Wifi::Off
                        }
                        None => Wifi::Off,
                    };
                }
            }
            _ => {}
        }
        if let Some(answer) = self.closing.as_ref().and_then(Job::poll) {
            self.closing = None;
            notices.extend(answer.flatten());
        }
        self.server.as_ref().ok()?.take_video()
    }

    pub fn status(&self) -> Result<Status, &str> {
        self.server.as_ref().map(PhoneServer::status).map_err(String::as_str)
    }

    /// Whether the address may still receive a video.
    pub fn usable(&self) -> bool {
        self.status().is_ok_and(|s| !matches!(s, Status::Expired | Status::Received { .. }))
    }

    /// New address, on the same network.
    pub fn renew(&mut self, ctx: &egui::Context) {
        let repaint = ctx.clone();
        // The previous one first: it frees the usual port.
        self.server = Err(String::new());
        self.server = PhoneServer::start(Settings::default(), move || repaint.request_repaint());
    }

    fn address(&self) -> Option<&Address> {
        let chosen = self.chosen.and_then(|ip| self.addresses.iter().find(|a| a.ip == ip));
        chosen.or_else(|| addresses::recommended(&self.addresses)).or(self.addresses.first())
    }

    fn code(&mut self, ctx: &egui::Context, text: &str) -> Result<egui::TextureHandle, String> {
        if let Some((_, texture)) = self.codes.iter().find(|(t, _)| t == text) {
            return Ok(texture.clone());
        }
        let image = QrCode::new(text)?.image(8);
        let texture = ctx.load_texture("calibration-qr", image, egui::TextureOptions::NEAREST);
        // The page and the Wi-Fi: older codes are of no use.
        if self.codes.len() >= 2 {
            drop(self.codes.remove(0));
        }
        self.codes.push((text.to_string(), texture.clone()));
        Ok(texture)
    }

    /// QR codes, address and advice.
    pub fn ui(&mut self, ui: &mut egui::Ui, hotspots: &Manager) {
        let (port, url) = match (&self.server, self.address()) {
            (Err(e), _) => {
                ui.add(egui::Label::new(egui::RichText::new(e).color(theme::ERROR_TEXT)).wrap());
                return;
            }
            (Ok(server), address) => (server.port(), address.map(|a| server.url(a.ip))),
        };
        let network = match &self.wifi {
            Wifi::On(hotspot) => Some((hotspot.ssid().to_string(), hotspot.password().to_string())),
            _ => None,
        };
        let side = theme::DIALOG_FIELD_WIDTH;
        ui.horizontal_top(|ui| {
            let mut codes = Vec::new();
            if let Some((ssid, password)) = &network {
                codes.push((t!("calibration.phone.qr_wifi"), wifi_text(ssid, password)));
            }
            if let Some(url) = &url {
                codes.push((t!("calibration.phone.qr_page"), url.clone()));
            }
            for (label, text) in codes {
                ui.allocate_ui_with_layout(egui::vec2(side, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(side);
                    ui.label(label);
                    match self.code(ui.ctx(), &text) {
                        Ok(texture) => {
                            ui.add(egui::Image::new((texture.id(), egui::Vec2::splat(side))));
                        }
                        Err(e) => theme::window_note(ui, &e),
                    }
                });
                ui.add_space(theme::SPACE_M);
            }
            ui.vertical(|ui| {
                let current = self.address().cloned();
                if let Some(current) = &current {
                    ui.label(t!("calibration.phone.network"));
                    let label = |a: &Address| format!("{} ({})", a.kind.label(), a.ip);
                    egui::ComboBox::from_id_salt("calibration-address").width(ui.available_width()).truncate().selected_text(label(current)).show_ui(ui, |ui| {
                        for a in &self.addresses {
                            if ui.selectable_label(a.ip == current.ip, label(a)).on_hover_text(&a.interface).clicked() {
                                self.chosen = Some(a.ip);
                            }
                        }
                    });
                }
                for line in phone_link::advice(current.map(|a| a.kind), port) {
                    theme::window_note(ui, &line);
                }
                if let Some((ssid, password)) = &network {
                    theme::window_note(ui, &t!("calibration.phone.wifi_name", ssid = ssid, password = password));
                }
                self.wifi_ui(ui, hotspots);
            });
        });
    }

    fn wifi_ui(&mut self, ui: &mut egui::Ui, hotspots: &Manager) {
        let ctx = ui.ctx().clone();
        if let Some(e) = &self.wifi_error {
            ui.add(egui::Label::new(egui::RichText::new(e).color(theme::ERROR_TEXT)).wrap());
        }
        if self.closing.is_some() {
            theme::window_note(ui, &t!("calibration.phone.wifi_closing"));
            return;
        }
        let mut asked: Option<Offer> = None;
        let mut close = false;
        match &self.wifi {
            Wifi::Off => {
                if ui.button(t!("calibration.phone.wifi_check")).on_hover_text(t!("calibration.phone.wifi_check_tooltip")).clicked() {
                    self.wifi_error = None;
                    let manager = hotspots.clone();
                    match Job::start(&ctx, move |_| manager.check()) {
                        Ok(job) => self.wifi = Wifi::Checking(job),
                        Err(e) => self.wifi_error = Some(e),
                    }
                }
            }
            Wifi::Checking(_) => theme::window_note(ui, &t!("calibration.phone.wifi_checking")),
            Wifi::Starting(_) => theme::window_note(ui, &t!("calibration.phone.wifi_starting")),
            Wifi::Known(availability) => {
                ui.add(egui::Label::new(egui::RichText::new(availability.message()).size(theme::TEXT_SMALL).color(theme::WARNING)).wrap());
                match availability {
                    // The network of the machine is never touched by the interface tests.
                    Availability::Ready(offer) => {
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!crate::gui_test::enabled(), egui::Button::new(t!("calibration.phone.wifi_create"))).clicked() {
                                asked = Some(offer.clone());
                            }
                            close = ui.button(t!("calibration.phone.wifi_cancel")).clicked();
                        });
                    }
                    Availability::SystemSettings => {
                        if ui.button(t!("calibration.phone.wifi_settings")).clicked()
                            && let Err(e) = hotspot::open_system_settings()
                        {
                            self.wifi_error = Some(e);
                        }
                    }
                    _ => {}
                }
            }
            Wifi::On(_) => close = ui.button(t!("calibration.phone.wifi_close")).clicked(),
        }
        if let Some(offer) = asked {
            let (manager, consent) = (hotspots.clone(), UserConsent::from_click());
            match Job::start(&ctx, move |_| manager.start(offer, consent)) {
                Ok(job) => self.wifi = Wifi::Starting(job),
                Err(e) => self.wifi_error = Some(e),
            }
        }
        if close && let Wifi::On(hotspot) = std::mem::replace(&mut self.wifi, Wifi::Off) {
            self.chosen = None;
            // Without a thread, the network is removed when it is dropped, a little later.
            self.closing = Job::start(&ctx, move |_| match hotspot.close() {
                Ok(restored) => restored.warning(),
                Err(e) => Some(e),
            })
            .ok();
        }
    }
}
