//! In-world MOD X Auto Up SM & Vàng Pro HUD overlay painter, EcoRender visual sync, and popup helpers.

use std::cell::RefCell;

use cs_rt::{CsArr, CsObj, CsRef, CsStr, FromCsObj};
use nro_game::gen::{
    mResources, Char, ChatPopup, GameCanvas, GameScr, LoginScr, Menu, Mob, MsgDlg, Panel,
    ServerListScreen, Skill,
};
use nro_game::platform::{
    mFont, mGraphics, set_eco_mode, set_grid_map, set_mask_credentials, GameConfig, GameViewport,
    SettingsStore,
};
use nro_swarm::bot::fsm::BotFsm;
use nro_swarm::bot::profile::TrainProfile;
use nro_swarm::proto::codec::Reader;
use nro_swarm::relay::RelaySyncFrame;
use nro_swarm::state::SessionState;

#[derive(Default, Clone, Copy)]
pub struct RelayHudMetrics {
    pub power_per_hour: i64,
    pub gold_per_hour: i64,
    pub mobs_per_min: f64,
    pub effective_cd_ms: i64,
    pub tdlt_active: bool,
    pub hp_potion: i32,
}

#[derive(Default, Clone)]
pub struct HudOverlayState {
    pub show: bool,
    pub line1: String,
    pub line2: String,
    pub line3: String,
    pub line4: String,
}

thread_local! {
    static HUD_OVERLAY: RefCell<HudOverlayState> = const { RefCell::new(HudOverlayState {
        show: true,
        line1: String::new(),
        line2: String::new(),
        line3: String::new(),
        line4: String::new(),
    }) };
}

pub fn reset_hud_overlay() {
    HUD_OVERLAY.with(|h| {
        let mut b = h.borrow_mut();
        b.show = true;
        b.line1.clear();
        b.line2.clear();
        b.line3.clear();
        b.line4.clear();
    });
}

pub fn set_hud_overlay(show: bool, line1: String, line2: String, line3: String, line4: String) {
    HUD_OVERLAY.with(|h| {
        let mut b = h.borrow_mut();
        b.show = show;
        if show {
            b.line1 = line1;
            b.line2 = line2;
            b.line3 = line3;
            b.line4 = line4;
        }
    });
}

pub fn format_short(n: i64) -> String {
    let abs = n.abs() as f64;
    let sign = if n < 0 { "-" } else { "" };
    if abs >= 1_000_000_000.0 {
        format!("{}{:.2}B", sign, abs / 1_000_000_000.0)
    } else if abs >= 1_000_000.0 {
        format!("{}{:.2}M", sign, abs / 1_000_000.0)
    } else if abs >= 1_000.0 {
        format!("{}{:.1}K", sign, abs / 1_000.0)
    } else {
        n.to_string()
    }
}

pub fn paint_upsm_hud_overlay(g: CsRef<mGraphics>) {
    let p = GameCanvas::get_panel();
    if !p.is_null() && p.r().isShow.get() {
        return;
    }
    let p2 = GameCanvas::get_panel2();
    if !p2.is_null() && p2.r().isShow.get() {
        return;
    }
    HUD_OVERLAY.with(|h| {
        let b = h.borrow();
        if !b.show || b.line1.is_empty() {
            return;
        }
        if GameCanvas::get_open3Hour() {
            GameCanvas::set_open3Hour(false);
        }
        let lw = GameViewport::get_LogicalWidth();
        let right_margin = if lw >= 360 { 40i32 } else { 6i32 };
        let left_margin = if lw >= 420 { 164i32 } else if lw >= 360 { 154i32 } else { 4i32 };
        let avail_w = (lw - left_margin - right_margin).max(130);
        let box_w = avail_w.min(256);
        let box_x = (lw - right_margin - box_w).max(left_margin);
        let box_y = 2i32;
        let box_h = if b.line4.is_empty() { 38i32 } else { 49i32 };

        mGraphics::reset(&g);
        mGraphics::fillRect_color(&g, box_x, box_y, box_w, box_h, 0x0B1120, 238);
        mGraphics::setColor(&g, 0x38BDF8);
        mGraphics::drawRect(&g, box_x, box_y, box_w, box_h);

        mGraphics::setClip(&g, box_x + 3, box_y + 1, box_w - 6, box_h - 2);
        let f_yel = mFont::get_tahoma_7b_yellowSmall();
        let f_cyn = mFont::get_tahoma_7_blue1Small();
        let f_wht = mFont::get_tahoma_7_whiteSmall();
        let f_sub = mFont::get_tahoma_7_yellow();
        if !f_yel.is_null() {
            mFont::drawString(&f_yel, g.clone(), CsStr::from(b.line1.as_str()), box_x + 4, box_y + 3, 0);
        }
        if !f_cyn.is_null() && !b.line2.is_empty() {
            mFont::drawString(&f_cyn, g.clone(), CsStr::from(b.line2.as_str()), box_x + 4, box_y + 14, 0);
        }
        if !f_wht.is_null() && !b.line3.is_empty() {
            mFont::drawString(&f_wht, g.clone(), CsStr::from(b.line3.as_str()), box_x + 4, box_y + 25, 0);
        }
        if !f_sub.is_null() && !b.line4.is_empty() {
            mFont::drawString(&f_sub, g.clone(), CsStr::from(b.line4.as_str()), box_x + 4, box_y + 36, 0);
        }
        mGraphics::reset(&g);
    });
}

pub fn hide_zone_panel_now() {
    let p = GameCanvas::get_panel();
    if !p.is_null() && p.r().isShow.get() && p.r().r#type.get() == 3 {
        p.r().timeShow.set(0);
        Panel::hideNow(&p);
    }
}

pub fn dismiss_obstructing_popups(
    in_shop_task: bool,
    fsm_state: &str,
    silent_zone_scan: bool,
    keep_zone_panel: bool,
) {
    let cur = GameCanvas::get_currentScreen();
    if cur.is_null() || !GameScr::is_instance(&cur) {
        return;
    }
    let srv_pop = ChatPopup::get_serverChatPopUp();
    if !srv_pop.is_null() {
        ChatPopup::perform(&srv_pop, 1001, CsObj::Null);
    }
    let ch_pop = Char::get_chatPopup();
    if !ch_pop.is_null() {
        ChatPopup::perform(&ch_pop, 1001, CsObj::Null);
    }
    let curr_pop = ChatPopup::get_currChatPopup();
    if !curr_pop.is_null() {
        ChatPopup::set_performDelay(0);
        ChatPopup::perform(&curr_pop, 8000, CsObj::Null);
    }
    let dlg = GameCanvas::get_currentDialog();
    if !dlg.is_null() && MsgDlg::is_instance(&dlg) && !MsgDlg::f(&dlg).isWait.get() {
        GameCanvas::endDlg();
    }
    if silent_zone_scan && !keep_zone_panel {
        hide_zone_panel_now();
    }
    // Đóng panel do bot mở (shop=1, khu=3, GD=13, capsule=14) khi quay về farm/di chuyển
    // Cấm đụng hành trang (0) / rương (2) do người chơi mở tay!
    if !in_shop_task
        && matches!(
            fsm_state,
            "TrainCombat" | "MoveMob" | "WaitMob" | "Cooldown" | "NavigateFarm" | "GobackCoord" | "GobackHome"
        )
    {
        let p = GameCanvas::get_panel();
        if !p.is_null() && p.r().isShow.get() {
            let ptype = p.r().r#type.get();
            if (ptype == 3 && !keep_zone_panel) || matches!(ptype, 1 | 13 | 14) {
                if ptype == 13 {
                    p.r().isAccept.set(true);
                }
                p.r().timeShow.set(0);
                Panel::hideNow(&p);
            }
        }
    }
}

fn focus_mob_by_id(me: &CsRef<Char>, mob_id: i32, face_mob: bool) {
    let vm = GameScr::get_vMob();
    if vm.is_null() {
        return;
    }
    let n = vm.r().size();
    for i in 0..n {
        let m = <CsRef<Mob> as FromCsObj>::from_obj(&vm.r().element_at(i));
        if !m.is_null() && m.r().mobId.get() == mob_id {
            if face_mob {
                me.r().cdir.set(if m.r().x.get() >= me.r().cx.get() { 1 } else { -1 });
            }
            me.r().mobFocus.set(m);
            break;
        }
    }
}

pub fn sync_game_visual_for_tx(cmd: i8, payload: &[u8], hide_attack_anim: bool) {
    if cmd == -7 {
        let mut rd = Reader::new(payload);
        if rd.read_u8().is_ok() {
            if let Ok(x) = rd.read_i16() {
                let me = Char::myCharz();
                if !me.is_null() {
                    let prev_x = me.r().cx.get();
                    let prev_y = me.r().cy.get();
                    let nx = x as i32;
                    let ny = rd.read_i16().map(|v| v as i32).unwrap_or(prev_y);
                    let dx = (nx - prev_x).abs();
                    let dy = (ny - prev_y).abs();
                    if nx != prev_x {
                        me.r().cdir.set(if nx > prev_x { 1 } else { -1 });
                    }
                    me.r().cx.set(nx);
                    me.r().cxSend.set(nx);
                    me.r().cy.set(ny);
                    me.r().cySend.set(ny);
                    me.r().cvx.set(0);
                    me.r().cvy.set(0);
                    me.r().currentMovePoint.set(CsRef::null());
                    if dy > 6 {
                        me.r().statusMe.set(3);
                    } else if dx > 4 {
                        me.r().statusMe.set(2);
                    } else {
                        me.r().statusMe.set(1);
                    }
                }
            }
        }
    } else if cmd == 34 && payload.len() >= 2 {
        let tpl_id = i16::from_be_bytes([payload[0], payload[1]]) as i32;
        let me = Char::myCharz();
        if !me.is_null() {
            let vs = me.r().vSkill.get();
            if !vs.is_null() {
                let n = vs.r().size();
                for i in 0..n {
                    let sk = <CsRef<Skill> as FromCsObj>::from_obj(&vs.r().element_at(i));
                    if !sk.is_null() {
                        let tpl = sk.r().template.get();
                        if !tpl.is_null() && (tpl.r().id.get() as i32) == tpl_id {
                            me.r().myskill.set(sk);
                            break;
                        }
                    }
                }
            }
        }
    } else if cmd == 54 {
        let me = Char::myCharz();
        if !me.is_null() {
            if let Some(&first_mob) = payload.first() {
                focus_mob_by_id(&me, first_mob as i32, true);
            }
            if payload.len() >= 2 {
                let cdir = payload[payload.len() - 1] as i8;
                if cdir == -1 || cdir == 1 {
                    me.r().cdir.set(cdir as i32);
                }
            }
            me.r().currentMovePoint.set(CsRef::null());
            if hide_attack_anim {
                me.r().skillPaint.set(CsRef::null());
                me.r().skillPaintRandomPaint.set(CsRef::null());
                me.r().statusMe.set(1);
            } else if me.r().statusMe.get() == 2 {
                me.r().statusMe.set(1);
            }
        }
    } else if matches!(cmd, -45 | -60) {
        let me = Char::myCharz();
        if !me.is_null() {
            me.r().currentMovePoint.set(CsRef::null());
            if hide_attack_anim {
                me.r().skillPaint.set(CsRef::null());
                me.r().skillPaintRandomPaint.set(CsRef::null());
                me.r().statusMe.set(1);
            } else if me.r().statusMe.get() == 2 {
                me.r().statusMe.set(1);
            }
        }
    } else if cmd == 32 || cmd == 38 || cmd == 22 {
        let menu = GameCanvas::get_menu();
        if !menu.is_null() && menu.r().showMenu.get() {
            Menu::doCloseMenu(&menu);
        }
    } else if cmd == -91 || cmd == 21 {
        let p = GameCanvas::get_panel();
        if !p.is_null() && p.r().isShow.get() && p.r().r#type.get() != 13 {
            p.r().timeShow.set(0);
            Panel::hideNow(&p);
        }
    }
}

pub fn apply_upsm_visuals(
    prof: &TrainProfile,
    blackout: bool,
    grid_override: Option<bool>,
    no_attack_anim: bool,
) {
    let eco = prof.eco_mode.trim().to_ascii_lowercase();
    let is_black = blackout;
    let grid = grid_override.unwrap_or(eco == "maponly" || eco == "grid" || eco.is_empty());
    let low = grid || is_black || eco == "lite";
    let show_fx = eco == "full" && !grid && !is_black && !no_attack_anim;
    set_grid_map(grid && !is_black);
    Char::set_isPaintAura(!grid && !is_black);
    Char::set_isPaintAura2(!grid && !is_black);
    GameCanvas::set_lowGraphic(low);
    GameCanvas::set_open3Hour(false);
    set_eco_mode(is_black, !is_black, !is_black, !is_black, show_fx);
}

#[allow(clippy::too_many_arguments)]
pub fn apply_relay_sync_to_bridge(
    frame: &RelaySyncFrame,
    st: &mut SessionState,
    fsm: &mut BotFsm,
    mask_credentials: &mut bool,
    black_screen: &mut bool,
    grid_override: Option<bool>,
    no_attack_anim: &mut bool,
    last_relay_hits: &mut u32,
    metrics: &mut Option<RelayHudMetrics>,
) {
    st.cx = frame.cx;
    st.cy = frame.cy;
    st.cdir = frame.cdir;
    st.hp_potion = frame.hp_potion;
    fsm.paused = frame.paused;
    if !frame.status.is_empty() {
        fsm.status_text = frame.status.clone();
    }
    fsm.profile.fps_limit = (frame.fps_limit as i32).clamp(8, 60);
    fsm.profile.game_speed = frame.game_speed();
    fsm.profile.char_speed = (frame.char_speed as i32).clamp(4, 15);
    fsm.profile.fast_attack_no_anim = frame.fast_attack_no_anim();
    *no_attack_anim = frame.fast_attack_no_anim() || frame.tdlt_active();
    *metrics = Some(RelayHudMetrics {
        power_per_hour: frame.power_per_hour,
        gold_per_hour: frame.gold_per_hour,
        mobs_per_min: (frame.mobs_per_min_x10 as f64) / 10.0,
        effective_cd_ms: frame.effective_cd_ms as i64,
        tdlt_active: frame.tdlt_active(),
        hp_potion: frame.hp_potion,
    });
    if *mask_credentials != frame.privacy {
        *mask_credentials = frame.privacy;
        set_mask_credentials(frame.privacy);
    }
    *black_screen = frame.blackout();
    let eff_grid = grid_override.or(Some(frame.grid_map()));
    apply_upsm_visuals(&fsm.profile, *black_screen, eff_grid, *no_attack_anim);

    let prev_hits = *last_relay_hits;
    *last_relay_hits = frame.total_hits;
    if !frame.paused {
        let me = Char::myCharz();
        if !me.is_null() {
            let mr = me.r();
            let nx = frame.cx as i32;
            let ny = frame.cy as i32;
            let dx = (nx - mr.cx.get()).abs();
            let dy = (ny - mr.cy.get()).abs();
            mr.cx.set(nx);
            mr.cy.set(ny);
            mr.cxSend.set(nx);
            mr.cySend.set(ny);
            mr.cvx.set(0);
            mr.cvy.set(0);
            mr.currentMovePoint.set(CsRef::null());
            if dy > 6 {
                mr.statusMe.set(3);
            } else if dx > 4 {
                mr.statusMe.set(2);
            } else {
                mr.statusMe.set(1);
            }
            mr.cdir.set(if frame.cdir < 0 { -1 } else { 1 });
            if frame.target_mob_id >= 0 {
                focus_mob_by_id(&me, frame.target_mob_id as i32, frame.total_hits > prev_hits);
            }
            if *no_attack_anim {
                mr.skillPaint.set(CsRef::null());
                mr.skillPaintRandomPaint.set(CsRef::null());
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_upsm_hud_snapshot(
    show_hud: bool,
    mask_credentials: bool,
    measured_fps: u32,
    is_relay: bool,
    paused: bool,
    fsm: &BotFsm,
    st: &SessionState,
    relay_metrics: Option<RelayHudMetrics>,
    now_ms: i64,
) {
    if !show_hud || !st.in_world() {
        set_hud_overlay(false, String::new(), String::new(), String::new(), String::new());
        return;
    }
    let name = if mask_credentials { "***".to_string() } else { st.char_name.clone() };
    let _ = is_relay;
    let mode_tag = if paused { " [TAY]" } else { "" };
    let l1 = format!("{} - M{} K{} - {}FPS{}", name, st.map_id, st.zone_id, measured_fps, mode_tag);

    let (pph, gph, mpm, cd_ms, tdlt_on, beans) = if let Some(rm) = relay_metrics {
        (rm.power_per_hour, rm.gold_per_hour, rm.mobs_per_min, rm.effective_cd_ms, rm.tdlt_active, rm.hp_potion)
    } else {
        let snap = fsm.stats.snapshot(now_ms, fsm.profile.target_power, fsm.profile.target_gold);
        (
            snap.power_per_hour as i64,
            snap.gold_per_hour as i64,
            snap.mobs_per_min,
            snap.effective_cd_ms,
            fsm.is_using_tdlt(st, now_ms),
            st.hp_potion,
        )
    };
    let l2 = format!(
        "SM {} ({}/h) - {:.0}q/p - {}ms",
        format_short(st.power),
        format_short(pph),
        mpm,
        cd_ms
    );
    let mode_lbl = if tdlt_on { "TDLT" } else { "CHAY" };
    let l3 = format!(
        "V {} ({}/h) - {} - Dau {}",
        format_short(st.xu),
        format_short(gph),
        mode_lbl,
        beans
    );
    let l4 = if paused {
        "Tam dung auto (bam F3 de chay lai)".to_string()
    } else {
        fsm.status_text.replace(['—', '·', '|', '→'], "-")
    };
    set_hud_overlay(true, l1, l2, l3, l4);
}

pub fn resolve_server_display_name(server_id: &str, explicit_name: &str, host: &str, port: u16) -> String {
    let trimmed = explicit_name.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    if let Some(entry) = nro_state::ServerList::find_by_id(server_id) {
        return entry.name.to_string();
    }
    if let Some(entry) = nro_state::SERVERS
        .iter()
        .find(|s| s.host.eq_ignore_ascii_case(host) && s.port == port)
    {
        return entry.name.to_string();
    }
    if !server_id.trim().is_empty() {
        server_id.trim().to_string()
    } else {
        format!("{}:{}", host, port)
    }
}

pub fn sync_server_list_selection(target_name: &str, target_host: &str, target_port: u16) {
    let host = target_host.trim();
    if host.is_empty() || target_port == 0 {
        return;
    }
    let port_i32 = target_port as i32;
    GameConfig::set_ServerIp(CsStr::from(host));
    GameConfig::set_ServerPort(port_i32);

    let find_match = || -> Option<(i32, String)> {
        let names = ServerListScreen::get_nameServer();
        let addrs = ServerListScreen::get_address();
        let ports = ServerListScreen::get_port();
        if names.is_null() || addrs.is_null() || ports.is_null() {
            return None;
        }
        let n = names.len().min(addrs.len()).min(ports.len());
        for i in 0..n {
            if addrs.get(i).as_str().eq_ignore_ascii_case(host) && (ports.get(i) as i32) == port_i32 {
                return Some((i, names.get(i).as_str().to_string()));
            }
        }
        None
    };

    let (idx, display_name) = match find_match() {
        Some(hit) => hit,
        None => {
            let safe_name = target_name.replace([':', ','], " ").trim().to_string();
            let label = if safe_name.is_empty() { host.to_string() } else { safe_name };
            ServerListScreen::set_nameServer(CsArr::from_vec(vec![CsStr::from(label.as_str())]));
            ServerListScreen::set_address(CsArr::from_vec(vec![CsStr::from(host)]));
            ServerListScreen::set_port(CsArr::from_vec(vec![target_port as i16]));
            ServerListScreen::set_language(CsArr::from_vec(vec![0i8]));
            ServerListScreen::set_typeSv(CsArr::from_vec(vec![0i8]));
            ServerListScreen::set_isNew(CsArr::from_vec(vec![0i8]));
            ServerListScreen::set_hasConnected(CsArr::from_vec(vec![false, false]));
            (0i32, label)
        }
    };

    if ServerListScreen::get_ipSelect() != idx {
        ServerListScreen::set_ipSelect(idx);
        SettingsStore::SaveServerIndex(idx);
    }
    LoginScr::set_serverName(CsStr::from(display_name.as_str()));

    let ss = GameCanvas::get_serverScreen();
    if !ss.is_null() {
        let cmds = ServerListScreen::f(&ss).cmd.get();
        let btn_idx = 2 + ServerListScreen::f(&ss).nCmdPlay.get();
        if !cmds.is_null() && btn_idx >= 0 && btn_idx < cmds.len() {
            let cmd = cmds.get(btn_idx);
            if !cmd.is_null() {
                let prefix = mResources::get_server();
                let prefix_str = if prefix.is_null() || prefix.as_str().is_empty() {
                    "Máy chủ"
                } else {
                    prefix.as_str()
                };
                let want = format!("{}: {}", prefix_str, display_name);
                if cmd.r().caption.get().as_str() != want {
                    cmd.r().caption.set(CsStr::from(want.as_str()));
                }
            }
        }
    }
}
