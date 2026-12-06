//! Reddart Live Collaboration Panel — CRDTs, Serverless WebRTC Signaling, & P2P Sync.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rd_collab::{CollabSession, PeerTransport, SessionState, TcpP2pTransport};
use rd_core::{ClipId, CrdtDeltaLog, PeerId, Project, TimestampUs};

/// Persistent UI and networking state for real-time collaborative editing.
pub struct CollabStudioState {
    pub session: Option<CollabSession>,
    pub display_name: String,
    pub host_bind_addr: String,
    pub remote_addr_input: String,
    pub offer_code_output: String,
    pub remote_offer_input: String,
    pub answer_code_output: String,
    pub remote_answer_input: String,
    pub auto_sync: bool,
    pub status_note: String,
    pub last_presence_sent: Instant,
    pub last_wal_path: Option<PathBuf>,
}

impl Default for CollabStudioState {
    fn default() -> Self {
        let user_label = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_else(|_| "Editor".into());
        Self {
            session: None,
            display_name: user_label,
            host_bind_addr: "127.0.0.1:0".into(),
            remote_addr_input: "127.0.0.1:17940".into(),
            offer_code_output: String::new(),
            remote_offer_input: String::new(),
            answer_code_output: String::new(),
            remote_answer_input: String::new(),
            auto_sync: true,
            status_note: "Offline solo mode. Host or join a P2P room for live CRDT sync.".into(),
            last_presence_sent: Instant::now(),
            last_wal_path: None,
        }
    }
}

impl CollabStudioState {
    fn default_wal_path(project: &Project) -> PathBuf {
        let base = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join(".reddart")
            .join("collab")
            .join(format!("{}.reddart-crdt", project.id))
    }

    /// Start hosting a P2P room (binds TCP DataChannel socket + creates serverless WebRTC Offer URI).
    pub fn start_host_session(&mut self, project: &Project) {
        let peer_id = PeerId::new();
        match TcpP2pTransport::bind_host(peer_id, &self.host_bind_addr) {
            Ok(tcp) => {
                let bound = tcp
                    .local_addr()
                    .map(|a| a.to_string())
                    .unwrap_or_else(|| self.host_bind_addr.clone());
                let wal_path = Self::default_wal_path(project);
                match CollabSession::new(
                    &self.display_name,
                    [59, 130, 246],
                    project,
                    Box::new(tcp),
                    Some(&wal_path),
                ) {
                    Ok(mut sess) => {
                        match sess.create_serverless_offer() {
                            Ok(code) => self.offer_code_output = code,
                            Err(e) => self.offer_code_output = format!("Offer error: {}", e),
                        }
                        self.last_wal_path = Some(wal_path);
                        self.status_note = format!("Hosting P2P room on {}", bound);
                        self.session = Some(sess);
                    }
                    Err(e) => {
                        self.status_note = format!("Failed to initialize .reddart-crdt WAL: {}", e);
                    }
                }
            }
            Err(e) => {
                self.status_note = format!("Failed to bind P2P host socket: {}", e);
            }
        }
    }

    /// Join an existing host via direct LAN/localhost TCP endpoint (`ip:port`).
    pub fn connect_direct(&mut self, project: &Project, target: &str) {
        let peer_id = PeerId::new();
        match TcpP2pTransport::connect(peer_id, target.trim()) {
            Ok(tcp) => {
                let wal_path = Self::default_wal_path(project);
                match CollabSession::new(
                    &self.display_name,
                    [16, 185, 129],
                    project,
                    Box::new(tcp),
                    Some(&wal_path),
                ) {
                    Ok(mut sess) => {
                        let _ = sess.send_hello();
                        let _ = sess.request_anti_entropy_sync();
                        self.last_wal_path = Some(wal_path);
                        self.status_note = format!("Connected to peer {}", target.trim());
                        self.session = Some(sess);
                    }
                    Err(e) => {
                        self.status_note = format!("Collab WAL init failed: {}", e);
                    }
                }
            }
            Err(e) => {
                self.status_note = format!("Connection to {} failed: {}", target.trim(), e);
            }
        }
    }

    /// Accept a peer's `reddart-p2p://offer/...` invite URI, produce an Answer URI, and connect if endpoint present.
    pub fn accept_offer(&mut self, project: &Project) {
        let offer_str = self.remote_offer_input.trim().to_string();
        if offer_str.is_empty() {
            self.status_note = "Paste a reddart-p2p://offer/... code first.".into();
            return;
        }
        let peer_id = PeerId::new();
        let wal_path = Self::default_wal_path(project);
        let Ok(placeholder_ep) = TcpP2pTransport::bind_host(peer_id, "127.0.0.1:0") else {
            self.status_note = "Failed to initialize local P2P socket.".into();
            return;
        };
        let mut sess = match CollabSession::new(
            &self.display_name,
            [16, 185, 129],
            project,
            Box::new(placeholder_ep),
            Some(&wal_path),
        ) {
            Ok(s) => s,
            Err(e) => {
                self.status_note = format!("Collab session init error: {}", e);
                return;
            }
        };

        match sess.accept_offer_and_create_answer(&offer_str) {
            Ok((offer, answer_code)) => {
                self.answer_code_output = answer_code;
                if let Some(ref ep) = offer.direct_endpoint
                    && let Ok(tcp) = TcpP2pTransport::connect(sess.local_peer_id(), ep)
                {
                    sess.set_transport(Box::new(tcp));
                    let _ = sess.send_hello();
                    let _ = sess.request_anti_entropy_sync();
                    self.status_note = format!("Joined room & connected directly to {}", ep);
                } else {
                    self.status_note = "Generated Answer code. Send Answer back to Host.".into();
                }
                self.last_wal_path = Some(wal_path);
                self.session = Some(sess);
            }
            Err(e) => {
                self.status_note = format!("Invalid Offer invite code: {}", e);
            }
        }
    }

    /// Poll inbound deltas once per studio frame and emit periodic presence updates.
    pub fn poll_frame(
        &mut self,
        project: &mut Project,
        selected_clip: Option<ClipId>,
        trigger_update: &mut bool,
    ) {
        let Some(ref mut sess) = self.session else {
            return;
        };
        let applied = sess.poll_and_apply(Some(project));
        if applied > 0 {
            *trigger_update = true;
            self.status_note = format!(
                "Synced {} remote op(s) ({} total remote).",
                applied, sess.metrics.remote_ops_applied
            );
        }
        if self.last_presence_sent.elapsed() >= Duration::from_millis(180) {
            let _ = sess.publish_presence(project.timeline.playhead_us, selected_clip);
            self.last_presence_sent = Instant::now();
        }
    }

    /// Broadcast local project mutations after an `execute_command`, `undo`, or `redo`.
    pub fn on_local_project_changed(&mut self, project: &Project) {
        if !self.auto_sync {
            return;
        }
        if let Some(ref mut sess) = self.session
            && let Err(e) = sess.publish_project_changes(project)
        {
            self.status_note = format!("Delta broadcast warning: {}", e);
        }
    }

    /// Collect remote peer playhead positions for timeline canvas rendering.
    pub fn remote_cursors(&self) -> Vec<(String, TimestampUs, [u8; 3])> {
        let Some(ref sess) = self.session else {
            return Vec::new();
        };
        sess.remote_presences
            .values()
            .map(|p| (p.display_name.clone(), p.playhead_us, p.color_rgb))
            .collect()
    }
}

/// Render the Live Collaborative Editing sidebar panel inside the desktop Studio.
pub fn render_collab_panel(
    ui: &mut egui::Ui,
    collab: &mut CollabStudioState,
    project: &mut Project,
    trigger_update: &mut bool,
    status_message: &mut Option<(String, Instant)>,
) {
    ui.label(
        egui::RichText::new("LIVE CRDT COLLABORATION (P2P)")
            .strong()
            .size(11.5)
            .color(egui::Color32::from_rgb(0, 229, 255)),
    );
    ui.separator();

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.group(|ui| {
            ui.label(
                egui::RichText::new(&collab.status_note)
                    .size(10.5)
                    .color(egui::Color32::from_rgb(200, 210, 225)),
            );
            ui.horizontal(|ui| {
                ui.label("Editor Name:");
                ui.text_edit_singleline(&mut collab.display_name);
            });
            ui.checkbox(&mut collab.auto_sync, "Auto-sync local edits over P2P");
        });

        ui.add_space(6.0);
        if collab.session.is_none() {
            ui.group(|ui| {
                ui.label(egui::RichText::new("1. Host New Room").strong().size(11.0));
                ui.horizontal(|ui| {
                    ui.label("Bind:");
                    ui.text_edit_singleline(&mut collab.host_bind_addr);
                });
                if ui.button("Start Hosting + Create Invite Code").clicked() {
                    collab.start_host_session(project);
                    *status_message = Some((collab.status_note.clone(), Instant::now()));
                }
            });

            ui.add_space(6.0);
            ui.group(|ui| {
                ui.label(
                    egui::RichText::new("2. Join Direct LAN / Localhost")
                        .strong()
                        .size(11.0),
                );
                ui.horizontal(|ui| {
                    ui.label("Peer:");
                    ui.text_edit_singleline(&mut collab.remote_addr_input);
                });
                if ui.button("Connect to Peer Socket").clicked() {
                    let target = collab.remote_addr_input.clone();
                    collab.connect_direct(project, &target);
                    *status_message = Some((collab.status_note.clone(), Instant::now()));
                }
            });

            ui.add_space(6.0);
            ui.group(|ui| {
                ui.label(
                    egui::RichText::new("3. Join via Serverless Invite Code")
                        .strong()
                        .size(11.0),
                );
                ui.add(
                    egui::TextEdit::multiline(&mut collab.remote_offer_input)
                        .desired_rows(2)
                        .hint_text("Paste reddart-p2p://offer/..."),
                );
                if ui.button("Accept Offer & Generate Answer").clicked() {
                    collab.accept_offer(project);
                }
            });
        } else {
            let mut next_status: Option<String> = None;
            let mut disconnect = false;
            if let Some(ref mut sess) = collab.session {
                ui.group(|ui| {
                    let state_str = match &sess.state {
                        SessionState::Idle => "Idle".into(),
                        SessionState::OfferCreated { .. } => {
                            "Offer Ready (Waiting for Peer)".into()
                        }
                        SessionState::AnswerApplied { .. } => "Answer Generated".into(),
                        SessionState::Connected { peer_count } => {
                            format!("Connected ({} peer link(s))", peer_count)
                        }
                    };
                    ui.label(
                        egui::RichText::new(format!("State: {}", state_str))
                            .strong()
                            .color(egui::Color32::from_rgb(16, 185, 129)),
                    );
                    if let Some(ep) = sess.local_endpoint_addr() {
                        ui.label(
                            egui::RichText::new(format!("Local P2P Socket: {}", ep))
                                .monospace()
                                .size(10.5),
                        );
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "Ops Sent: {} | Remote Applied: {} | Anti-Entropy: {}",
                            sess.metrics.local_ops_emitted,
                            sess.metrics.remote_ops_applied,
                            sess.metrics.anti_entropy_syncs
                        ))
                        .size(10.5),
                    );

                    ui.horizontal(|ui| {
                        if ui.button("Sync Now").clicked() {
                            let _ = sess.publish_project_changes(project);
                            let _ = sess.request_anti_entropy_sync();
                        }
                        if ui.button("Replay WAL").clicked()
                            && let Some(ref p) = collab.last_wal_path
                            && let Ok(report) = CrdtDeltaLog::replay_and_repair(p)
                        {
                            for env in &report.envelopes {
                                sess.crdt.apply_envelope(env);
                            }
                            sess.crdt.apply_to_project(project);
                            *trigger_update = true;
                            next_status = Some(format!(
                                "Replayed {} op(s) from .reddart-crdt.",
                                report.valid_entries
                            ));
                        }
                    });
                });

                if !collab.offer_code_output.is_empty() {
                    ui.add_space(4.0);
                    ui.group(|ui| {
                        ui.label(
                            egui::RichText::new("Share Offer Invite Code:")
                                .strong()
                                .size(10.5),
                        );
                        ui.add(
                            egui::TextEdit::multiline(&mut collab.offer_code_output)
                                .desired_rows(2),
                        );
                        if ui.button("Copy Offer Code").clicked() {
                            ui.ctx().copy_text(collab.offer_code_output.clone());
                        }
                        ui.label("Paste Peer Answer Code:");
                        ui.add(
                            egui::TextEdit::multiline(&mut collab.remote_answer_input)
                                .desired_rows(2),
                        );
                        if ui.button("Apply Peer Answer").clicked() {
                            match sess.apply_remote_answer(&collab.remote_answer_input) {
                                Ok(_) => {
                                    next_status = Some("WebRTC Answer verified.".into());
                                }
                                Err(e) => {
                                    next_status = Some(format!("Invalid Answer: {}", e));
                                }
                            }
                        }
                    });
                }

                if !collab.answer_code_output.is_empty() {
                    ui.add_space(4.0);
                    ui.group(|ui| {
                        ui.label(
                            egui::RichText::new("Your Answer Code (Send to Host):")
                                .strong()
                                .size(10.5),
                        );
                        ui.add(
                            egui::TextEdit::multiline(&mut collab.answer_code_output)
                                .desired_rows(2),
                        );
                        if ui.button("Copy Answer Code").clicked() {
                            ui.ctx().copy_text(collab.answer_code_output.clone());
                        }
                    });
                }

                ui.add_space(4.0);
                ui.group(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Active Remote Editors ({})",
                            sess.remote_presences.len()
                        ))
                        .strong()
                        .size(10.5),
                    );
                    if sess.remote_presences.is_empty() {
                        ui.label(
                            egui::RichText::new("Waiting for remote peers...")
                                .size(10.5)
                                .color(egui::Color32::from_rgb(130, 140, 155)),
                        );
                    } else {
                        for p in sess.remote_presences.values() {
                            let c = egui::Color32::from_rgb(
                                p.color_rgb[0],
                                p.color_rgb[1],
                                p.color_rgb[2],
                            );
                            ui.horizontal(|ui| {
                                ui.colored_label(c, "●");
                                ui.label(format!(
                                    "{} @ {:.2}s",
                                    p.display_name,
                                    p.playhead_us as f64 / 1_000_000.0
                                ));
                            });
                        }
                    }
                });

                ui.add_space(4.0);
                if ui.button("Disconnect Room").clicked() {
                    sess.leave();
                    disconnect = true;
                }
            }
            if let Some(msg) = next_status {
                collab.status_note = msg;
            }
            if disconnect {
                collab.session = None;
                collab.offer_code_output.clear();
                collab.answer_code_output.clear();
                collab.status_note = "Disconnected from collaborative room.".into();
            }
        }
    });
}
