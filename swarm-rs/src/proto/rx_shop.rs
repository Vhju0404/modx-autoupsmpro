use std::io;

use crate::proto::codec::Reader;
use crate::state::{ItemOption, SessionState, ShopItemEntry};

pub fn handle_shop_open(rd: &mut Reader<'_>, st: &mut SessionState) -> io::Result<()> {
    st.shop_open = true;
    st.menu = None;
    st.shop_items.clear();
    let shop_type = rd.read_i8()?;
    let n_tabs = rd.read_u8()? as usize;
    for tab in 0..n_tabs {
        let _tab_name = rd.read_utf()?;
        if shop_type == 2 {
            let _max_page = rd.read_u8()?;
        }
        let n_items = rd.read_u8()? as usize;
        for _ in 0..n_items {
            let tid = rd.read_i16()?;
            if tid == -1 {
                continue;
            }
            let mut entry = ShopItemEntry {
                tab: tab as u8,
                template_id: tid,
                buy_coin: 0,
                buy_gold: 0,
                is_buy_spec: false,
                icon_spec: 0,
                buy_spec: 0,
                options: Vec::new(),
            };
            match shop_type {
                8 => {
                    entry.buy_coin = rd.read_i32()?;
                    entry.buy_gold = rd.read_i32()?;
                    let _qty = rd.read_i32()?;
                }
                4 => {
                    let _reason = rd.read_utf()?;
                }
                0 => {
                    entry.buy_coin = rd.read_i32()?;
                    entry.buy_gold = rd.read_i32()?;
                }
                1 => {
                    let _pow = rd.read_i64()?;
                }
                2 => {
                    let _item_id = rd.read_i16()?;
                    entry.buy_coin = rd.read_i32()?;
                    entry.buy_gold = rd.read_i32()?;
                    let _buy_type = rd.read_i8()?;
                    let _qty = rd.read_i32()?;
                    let _is_me = rd.read_i8()?;
                }
                3 => {
                    entry.is_buy_spec = true;
                    entry.icon_spec = rd.read_i16()?;
                    entry.buy_spec = rd.read_i32()?;
                }
                _ => {}
            }
            let n_opt = rd.read_u8()? as usize;
            for _ in 0..n_opt {
                let oid = rd.read_i16()?;
                let param = rd.read_i32()?;
                if oid != -1 {
                    entry.options.push(ItemOption { id: oid, param });
                }
            }
            let _new_item = rd.read_i8()?;
            let has_part = rd.read_i8()?;
            if has_part == 1 {
                let _ = rd.read_i16()?;
                let _ = rd.read_i16()?;
                let _ = rd.read_i16()?;
                let _ = rd.read_i16()?;
            }
            if shop_type == 2 {
                let _ = rd.read_utf();
            }
            st.shop_items.push(entry);
        }
    }
    Ok(())
}

pub fn handle_trade_packet(rd: &mut Reader<'_>, st: &mut SessionState) -> io::Result<()> {
    let action = rd.read_i8()?;
    match action {
        0 => {
            let pid = rd.read_i32()?;
            st.trade.pending_invite = Some(pid);
        }
        1 => {
            let pid = rd.read_i32()?;
            st.trade.open = true;
            st.trade.partner_id = pid;
            st.trade.friend_locked = false;
            st.trade.friend_money = 0;
            st.trade.friend_items.clear();
            st.trade.closed_event = false;
        }
        2 => {
            let _idx = rd.read_i8()?;
        }
        5 => {}
        6 => {
            st.trade.friend_money = rd.read_i32()?;
            st.trade.friend_items.clear();
            let cnt = rd.read_i8()?.max(0) as usize;
            for _ in 0..cnt {
                let tid = rd.read_i16()?;
                let qty = rd.read_i32()?;
                let n_opt = rd.read_u8()? as usize;
                for _ in 0..n_opt {
                    let _oid = rd.read_i16()?;
                    let _param = rd.read_i32()?;
                }
                st.trade.friend_items.push((tid, qty));
            }
            st.trade.friend_locked = true;
        }
        7 => {
            st.trade.open = false;
            st.trade.closed_event = true;
        }
        _ => {}
    }
    Ok(())
}

pub fn handle_pet_info(rd: &mut Reader<'_>, st: &mut SessionState) -> io::Result<()> {
    let sub = rd.read_i8()?;
    if sub == 0 {
        st.pet.have_pet = false;
    } else if sub == 1 {
        st.pet.have_pet = true;
    } else if sub == 2 {
        st.pet.have_pet = true;
        st.pet.loaded = true;
        let _head = rd.read_i16()?;
        let n_body = rd.read_u8()? as usize;
        for _ in 0..n_body {
            let tid = rd.read_i16()?;
            if tid == -1 {
                continue;
            }
            let _qty = rd.read_i32()?;
            let _info = rd.read_utf()?;
            let _content = rd.read_utf()?;
            let n_opt = rd.read_u8()? as usize;
            for _ in 0..n_opt {
                let _oid = rd.read_u8()?;
                let _param = rd.read_i16()?;
            }
        }
        st.pet.hp = rd.read_i64()?;
        st.pet.hp_max = rd.read_i64()?;
        st.pet.mp = rd.read_i64()?;
        st.pet.mp_max = rd.read_i64()?;
        st.pet.dam = rd.read_i64()?;
        st.pet.name = rd.read_utf()?;
        let _str_lvl = rd.read_utf()?;
        st.pet.power = rd.read_i64()?;
        st.pet.tiem_nang = rd.read_i64()?;
        st.pet.status = rd.read_i8()?;
        st.pet.stamina = rd.read_i16()?;
        st.pet.max_stamina = rd.read_i16()?;
        st.pet.crit = rd.read_i8()? as i32;
        st.pet.def = rd.read_i64()? as i32;
    }
    Ok(())
}
