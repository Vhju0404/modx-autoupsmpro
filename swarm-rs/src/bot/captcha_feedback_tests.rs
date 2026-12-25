use std::sync::Arc;

use super::fsm::{BotFsm, OutboundEvent};
use super::profile::TrainProfile;
use crate::proto::codec::Packet;
use crate::state::{CaptchaState, ScreenPhase, SessionState};
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;

fn ready_state() -> SessionState {
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "tester".into();
    st.hp = 1000;
    st.hp_max = 1000;
    st.map_id = 1;
    st
}

#[test]
fn captcha_explode_emits_ok_only_when_answer_submitted() {
    let world = SharedWorld::empty();
    let graph = Arc::new(MapGraph::nro_default());
    let mut fsm = BotFsm::new(TrainProfile::default());
    let mut st = ready_state();
    let mut pkts: Vec<Packet> = Vec::new();

    // New captcha arrives -> FSM requests solve from Hub
    st.captcha = Some(CaptchaState { png_bytes: vec![1, 2, 3, 4], challenge: "13579".into() });
    st.captcha_seq = 1;
    fsm.tick(&mut st, &world, &graph, 1000, &mut pkts);
    assert!(fsm.outbound.iter().any(|e| matches!(e, OutboundEvent::Captcha { .. })));
    fsm.outbound.clear();

    // Hub delivers answer -> FSM drains all 5 chars
    fsm.submit_captcha_answer("13579".into());
    for i in 0..5 {
        fsm.tick(&mut st, &world, &graph, 1100 + i * 200, &mut pkts);
    }
    assert_eq!(pkts.len(), 5);

    // Server sends -85 sub=2 (explode)
    st.captcha_exploded_event = true;
    st.captcha = None;
    fsm.tick(&mut st, &world, &graph, 2300, &mut pkts);
    assert!(
        fsm.outbound.iter().any(|e| matches!(
            e,
            OutboundEvent::Event { kind, message } if kind == "captcha_result" && message == "ok"
        )),
        "expected captcha_result=ok on explode after submitting answer"
    );
}

#[test]
fn captcha_attack_emits_wrong_only_after_all_chars_sent() {
    let world = SharedWorld::empty();
    let graph = Arc::new(MapGraph::nro_default());
    let mut fsm = BotFsm::new(TrainProfile::default());
    let mut st = ready_state();
    let mut pkts: Vec<Packet> = Vec::new();

    st.captcha = Some(CaptchaState { png_bytes: vec![1, 2, 3], challenge: "13579".into() });
    st.captcha_seq = 1;
    fsm.submit_captcha_answer("13579".into());

    // Only 1 char sent so far -> server attack MUST NOT blame AI
    fsm.tick(&mut st, &world, &graph, 1000, &mut pkts);
    st.captcha_attack_event = true;
    fsm.tick(&mut st, &world, &graph, 1050, &mut pkts);
    assert!(
        !fsm.outbound.iter().any(|e| matches!(e, OutboundEvent::Event { kind, .. } if kind == "captcha_result")),
        "mid-submit attack must not emit false wrong feedback"
    );

    // Finish draining remaining 4 chars -> then server attack MUST emit wrong
    for i in 1..5 {
        fsm.tick(&mut st, &world, &graph, 1000 + i * 200, &mut pkts);
    }
    st.captcha_attack_event = true;
    fsm.tick(&mut st, &world, &graph, 2100, &mut pkts);
    assert!(
        fsm.outbound.iter().any(|e| matches!(
            e,
            OutboundEvent::Event { kind, message } if kind == "captcha_result" && message == "wrong"
        )),
        "expected captcha_result=wrong when attacked after full answer drain"
    );
}

#[test]
fn new_captcha_seq_immediately_dispatches_new_image() {
    let world = SharedWorld::empty();
    let graph = Arc::new(MapGraph::nro_default());
    let mut fsm = BotFsm::new(TrainProfile::default());
    let mut st = ready_state();
    let mut pkts: Vec<Packet> = Vec::new();

    st.captcha = Some(CaptchaState { png_bytes: vec![1, 2, 3], challenge: "13579".into() });
    st.captcha_seq = 1;
    fsm.tick(&mut st, &world, &graph, 1000, &mut pkts);
    fsm.outbound.clear();

    // Server replaces image 1.5s later (well under 8s retry cooldown) -> MUST dispatch immediately!
    st.captcha = Some(CaptchaState { png_bytes: vec![9, 8, 7], challenge: "97531".into() });
    st.captcha_seq = 2;
    fsm.tick(&mut st, &world, &graph, 2500, &mut pkts);
    assert!(
        fsm.outbound.iter().any(|e| matches!(e, OutboundEvent::Captcha { png_bytes, .. } if png_bytes == &vec![9, 8, 7])),
        "new captcha image must bypass 8s same-image retry cooldown"
    );
}
