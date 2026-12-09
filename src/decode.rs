//! Response decoders. Field order follows the MT5 wire layout documented by
//! go-mt5 (MIT); every decoder fails with [`Mt5Error::Decode`] on a short
//! payload instead of returning partial data.

use crate::codec::Reader;
use crate::error::{Mt5Error, Result};
use crate::types::*;

const ACCOUNT_STRINGS_BYTES: usize = 256 + 128 + 64 + 256;
const ACCOUNT_MIDDLE_BYTES: usize = 139;
const TRADE_RESULT_BYTES: usize = 260;
const CHECK_RESULT_BYTES: usize = 252;
const RESULT_COMMENT_BYTES: usize = 200;

fn short(what: &str, len: usize, want: usize) -> Mt5Error {
    Mt5Error::InvalidResponse(format!(
        "{what}: response too short ({len} bytes, want {want})"
    ))
}

/// Leading `u32` count/status.
pub(crate) fn total(data: &[u8], what: &str) -> Result<i64> {
    let mut r = Reader::new(data);
    let v = r.u32();
    r.finish(i64::from(v), what)
}

fn records<T>(
    data: &[u8],
    what: &str,
    mut item: impl FnMut(&mut Reader<'_>) -> T,
) -> Result<Vec<T>> {
    if data.len() < 4 {
        return Err(short(what, data.len(), 4));
    }
    let mut r = Reader::new(data);
    let count = r.u32() as usize;
    let mut out = Vec::with_capacity(count.min(r.remaining()));
    for i in 0..count {
        let v = item(&mut r);
        if r.failed() {
            return Err(Mt5Error::Decode(format!(
                "{what} {i} of {count}: unexpected end of payload"
            )));
        }
        out.push(v);
    }
    Ok(out)
}

pub(crate) fn positions(data: &[u8]) -> Result<Vec<TradePosition>> {
    records(data, "position", |r| TradePosition {
        ticket: r.i64(),
        time: r.i64(),
        time_msc: r.i64(),
        time_update: r.i64(),
        time_update_msc: r.i64(),
        r#type: r.u32() as i32,
        magic: r.i64(),
        identifier: r.i64(),
        reason: r.u32() as i32,
        volume: r.f64(),
        price_open: r.f64(),
        price_sl: r.f64(),
        price_tp: r.f64(),
        price_current: r.f64(),
        commission: r.f64(),
        swap: r.f64(),
        profit: r.f64(),
        symbol: r.fixed_string(64),
        comment: r.fixed_string(64),
        external_id: r.fixed_string(64),
    })
}

pub(crate) fn orders(data: &[u8]) -> Result<Vec<TradeOrder>> {
    records(data, "order", |r| TradeOrder {
        ticket: r.i64(),
        time_setup: r.i64(),
        time_setup_msc: r.i64(),
        time_done: r.i64(),
        time_done_msc: r.i64(),
        time_expiration: r.i64(),
        r#type: r.u32() as i32,
        type_time: r.u32() as i32,
        type_filling: r.u32() as i32,
        state: r.u32() as i32,
        magic: r.i64(),
        position_id: r.i64(),
        position_by_id: r.i64(),
        reason: r.u32() as i32,
        volume_initial: r.f64(),
        volume_current: r.f64(),
        price_open: r.f64(),
        price_sl: r.f64(),
        price_tp: r.f64(),
        price_current: r.f64(),
        price_stoplimit: r.f64(),
        symbol: r.fixed_string(64),
        comment: r.fixed_string(64),
        external_id: r.fixed_string(64),
    })
}

pub(crate) fn deals(data: &[u8]) -> Result<Vec<TradeDeal>> {
    records(data, "deal", |r| TradeDeal {
        ticket: r.i64(),
        order: r.i64(),
        time: r.i64(),
        time_msc: r.i64(),
        r#type: r.u32() as i32,
        entry: r.u32() as i32,
        magic: r.i64(),
        position_id: r.i64(),
        reason: r.u32() as i32,
        volume: r.f64(),
        price: r.f64(),
        commission: r.f64(),
        swap: r.f64(),
        profit: r.f64(),
        fee: r.f64(),
        symbol: r.fixed_string(64),
        comment: r.fixed_string(64),
        external_id: r.fixed_string(64),
    })
}

pub(crate) fn rates(data: &[u8]) -> Result<Vec<Rate>> {
    records(data, "rate", |r| Rate {
        time: r.i64(),
        open: r.f64(),
        high: r.f64(),
        low: r.f64(),
        close: r.f64(),
        tick_volume: r.u64(),
        spread: r.i32(),
        real_volume: r.u64(),
    })
}

fn tick(r: &mut Reader<'_>) -> Tick {
    Tick {
        time: r.i64(),
        bid: r.f64(),
        ask: r.f64(),
        last: r.f64(),
        volume: r.u64(),
        time_msc: r.i64(),
        flags: r.u32(),
        volume_real: r.f64(),
    }
}

pub(crate) fn ticks(data: &[u8]) -> Result<Vec<Tick>> {
    records(data, "tick", tick)
}

pub(crate) fn single_tick(data: &[u8]) -> Result<Tick> {
    let mut r = Reader::new(data);
    let t = tick(&mut r);
    r.finish(t, "tick")
}

pub(crate) fn book(data: &[u8]) -> Result<Vec<BookInfo>> {
    records(data, "book entry", |r| BookInfo {
        r#type: r.i64(),
        price: r.f64(),
        volume: r.i64(),
        volume_real: r.f64(),
    })
}

fn f64_at(b: &[u8], off: usize) -> f64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[off..off + 8]);
    f64::from_le_bytes(a)
}

fn i32_at(b: &[u8], off: usize) -> i64 {
    let mut a = [0u8; 4];
    a.copy_from_slice(&b[off..off + 4]);
    i64::from(i32::from_le_bytes(a))
}

/// AccountInfo: `i64 login | 139-byte middle | 704 bytes of string slots`
/// (strings anchored to the end, as in go-mt5 account.go).
pub(crate) fn account_info(data: &[u8]) -> Result<AccountInfo> {
    let want = 8 + ACCOUNT_MIDDLE_BYTES + ACCOUNT_STRINGS_BYTES;
    if data.len() < want {
        return Err(short("account info", data.len(), want));
    }
    let strings_offset = data.len() - ACCOUNT_STRINGS_BYTES;
    let m = &data[8..strings_offset];
    let mut login = [0u8; 8];
    login.copy_from_slice(&data[0..8]);
    let mut sr = Reader::new(&data[strings_offset..]);
    let info = AccountInfo {
        login: i64::from_le_bytes(login),
        trade_mode: i32_at(m, 0),
        leverage: i32_at(m, 4),
        limit_orders: i32_at(m, 8),
        margin_so_mode: i32_at(m, 12),
        trade_allowed: m[16] != 0,
        trade_expert: m[17] != 0,
        margin_mode: i32_at(m, 18),
        currency_digits: i32_at(m, 22),
        fifo_close: m[26] != 0,
        balance: f64_at(m, 27),
        credit: f64_at(m, 35),
        profit: f64_at(m, 43),
        equity: f64_at(m, 51),
        margin: f64_at(m, 59),
        free_margin: f64_at(m, 67),
        margin_level: f64_at(m, 75),
        margin_so_call: f64_at(m, 83),
        margin_so_so: f64_at(m, 91),
        margin_initial: f64_at(m, 99),
        margin_maintenance: f64_at(m, 107),
        assets: f64_at(m, 115),
        liabilities: f64_at(m, 123),
        commission_blocked: f64_at(m, 131),
        name: sr.fixed_string(256),
        server: sr.fixed_string(128),
        currency: sr.fixed_string(64),
        company: sr.fixed_string(256),
    };
    sr.finish(info, "account info strings")
}

fn nul_string_at(data: &[u8], offset: usize) -> String {
    if offset >= data.len() {
        return String::new();
    }
    let mut r = Reader::new(&data[offset..]);
    let len = r.remaining() - r.remaining() % 2;
    r.fixed_string(len)
}

/// TerminalInfo (cmd 180). Byte offsets kept from the live-verified mt5-rs
/// layout (commit e1d816b).
pub(crate) fn terminal_info(d: &[u8]) -> Result<TerminalInfo> {
    if d.len() < 40 {
        return Err(short("terminal info", d.len(), 40));
    }
    let u16_at = |o: usize| i64::from(u16::from_le_bytes([d[o], d[o + 1]]));
    Ok(TerminalInfo {
        community_account: d[2] != 0,
        community_connection: d[3] != 0,
        connected: d[6] != 0,
        dlls_allowed: d[7] != 0,
        trade_allowed: d[8] != 0,
        trade_api_disabled: d[9] != 0,
        email_enabled: d[10] != 0,
        ftp_enabled: d[11] != 0,
        notifications_enabled: d[4] != 0,
        mqid: d[5] != 0,
        build: u16_at(0),
        max_bars: i64::from(u32::from_le_bytes([d[12], d[13], d[14], d[15]])),
        code_page: u16_at(17),
        ping_last: u16_at(21),
        community_balance: f64_at(d, 24),
        retransmission: f64_at(d, 32),
        company: nul_string_at(d, 41),
        name: nul_string_at(d, 561),
        language: nul_string_at(d, 1081),
        path: nul_string_at(d, 1601),
        data_path: nul_string_at(d, 2121),
        common_data_path: nul_string_at(d, 2641),
    })
}

/// SymbolInfo record (cmd 170 single, cmd 174/175 array entries), 2993 bytes.
fn symbol_record(r: &mut Reader<'_>) -> SymbolInfo {
    SymbolInfo {
        custom: r.bool1(),
        chart_mode: i64::from(r.u32()),
        select: r.bool1(),
        visible: r.bool1(),
        session_deals: r.i64(),
        session_buy_orders: r.i64(),
        session_sell_orders: r.i64(),
        volume: r.i64(),
        volume_high: r.i64(),
        volume_low: r.i64(),
        time: r.i64(),
        digits: i64::from(r.u32()),
        spread: i64::from(r.u32()),
        spread_float: r.bool1(),
        ticks_book_depth: i64::from(r.u32()),
        trade_calc_mode: i64::from(r.u32()),
        trade_mode: i64::from(r.u32()),
        start_time: r.i64(),
        expiration_time: r.i64(),
        trade_stops_level: i64::from(r.u32()),
        trade_freeze_level: i64::from(r.u32()),
        trade_exe_mode: i64::from(r.u32()),
        swap_mode: i64::from(r.u32()),
        swap_rollover3days: i64::from(r.u32()),
        margin_hedged_use_leg: r.bool1(),
        expiration_mode: i64::from(r.u32()),
        filling_mode: i64::from(r.u32()),
        order_mode: i64::from(r.u32()),
        order_gtc_mode: i64::from(r.u32()),
        option_mode: i64::from(r.u32()),
        option_right: i64::from(r.u32()),
        bid: r.f64(),
        bidhigh: r.f64(),
        bidlow: r.f64(),
        ask: r.f64(),
        askhigh: r.f64(),
        asklow: r.f64(),
        last: r.f64(),
        lasthigh: r.f64(),
        lastlow: r.f64(),
        volume_real: r.f64(),
        volumehigh_real: r.f64(),
        volumelow_real: r.f64(),
        option_strike: r.f64(),
        point: r.f64(),
        trade_tick_value: r.f64(),
        trade_tick_value_profit: r.f64(),
        trade_tick_value_loss: r.f64(),
        trade_tick_size: r.f64(),
        trade_contract_size: r.f64(),
        trade_accrued_interest: r.f64(),
        trade_face_value: r.f64(),
        trade_liquidity_rate: r.f64(),
        volume_min: r.f64(),
        volume_max: r.f64(),
        volume_step: r.f64(),
        volume_limit: r.f64(),
        swap_long: r.f64(),
        swap_short: r.f64(),
        margin_initial: r.f64(),
        margin_maintenance: r.f64(),
        session_volume: r.f64(),
        session_turnover: r.f64(),
        session_interest: r.f64(),
        session_buy_orders_volume: r.f64(),
        session_sell_orders_volume: r.f64(),
        session_open: r.f64(),
        session_close: r.f64(),
        session_aw: r.f64(),
        session_price_settlement: r.f64(),
        session_price_limit_min: r.f64(),
        session_price_limit_max: r.f64(),
        margin_hedged: r.f64(),
        price_change: r.f64(),
        price_volatility: r.f64(),
        price_theoretical: r.f64(),
        price_greeks_delta: r.f64(),
        price_greeks_theta: r.f64(),
        price_greeks_gamma: r.f64(),
        price_greeks_vega: r.f64(),
        price_greeks_rho: r.f64(),
        price_greeks_omega: r.f64(),
        price_sensitivity: r.f64(),
        // Wire order: name is the LAST slot (go-mt5 symbols.go).
        basis: r.fixed_string(64),
        category: r.fixed_string(128),
        currency_base: r.fixed_string(32),
        currency_profit: r.fixed_string(32),
        currency_margin: r.fixed_string(32),
        bank: r.fixed_string(512),
        description: r.fixed_string(64),
        exchange: r.fixed_string(64),
        formula: r.fixed_string(1024),
        isin: r.fixed_string(32),
        page: r.fixed_string(128),
        path: r.fixed_string(256),
        name: r.fixed_string(64),
    }
}

pub(crate) fn symbol_info(data: &[u8]) -> Result<SymbolInfo> {
    let mut r = Reader::new(data);
    let s = symbol_record(&mut r);
    r.finish(s, "symbol info")
}

pub(crate) fn symbols(data: &[u8]) -> Result<Vec<SymbolInfo>> {
    records(data, "symbol", symbol_record)
}

pub(crate) fn trade_result(d: &[u8]) -> Result<TradeResult> {
    if d.len() < TRADE_RESULT_BYTES {
        return Err(short("trade result", d.len(), TRADE_RESULT_BYTES));
    }
    let mut r = Reader::new(d);
    let res = TradeResult {
        retcode: r.u32(),
        deal: r.i64(),
        order: r.i64(),
        volume: r.f64(),
        price: r.f64(),
        bid: r.f64(),
        ask: r.f64(),
        comment: r.fixed_string(RESULT_COMMENT_BYTES),
        request_id: r.u32(),
        retcode_external: r.i32(),
    };
    r.finish(res, "trade result")
}

pub(crate) fn check_result(d: &[u8]) -> Result<CheckResult> {
    if d.len() < CHECK_RESULT_BYTES {
        return Err(short("check result", d.len(), CHECK_RESULT_BYTES));
    }
    let mut r = Reader::new(d);
    let res = CheckResult {
        retcode: r.u32(),
        balance: r.f64(),
        equity: r.f64(),
        profit: r.f64(),
        margin: r.f64(),
        margin_free: r.f64(),
        margin_level: r.f64(),
        comment: r.fixed_string(RESULT_COMMENT_BYTES),
    };
    r.finish(res, "check result")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::Writer;

    fn position_bytes(truncate: usize) -> Vec<u8> {
        let mut w = Writer::new();
        w.u32(1);
        w.i64(11).i64(1).i64(1000).i64(2).i64(2000);
        w.u32(1).i64(7).i64(11).u32(3);
        w.f64(0.1)
            .f64(2000.0)
            .f64(1990.0)
            .f64(2020.0)
            .f64(2005.0)
            .f64(-0.7)
            .f64(-1.5)
            .f64(50.0);
        w.fixed_string("XAUUSD", 64)
            .fixed_string("c", 64)
            .fixed_string("", 64);
        let mut b = w.into_bytes();
        b.truncate(b.len() - truncate);
        b
    }

    #[test]
    fn positions_follow_wire_order() {
        let p = &positions(&position_bytes(0)).unwrap()[0];
        assert_eq!(p.ticket, 11);
        assert_eq!(p.price_sl, 1990.0);
        assert_eq!(p.price_tp, 2020.0);
        assert_eq!(p.price_current, 2005.0);
        assert_eq!(p.commission, -0.7);
        assert_eq!(p.swap, -1.5);
        assert_eq!(p.profit, 50.0);
        assert_eq!(p.symbol, "XAUUSD");
    }

    #[test]
    fn truncated_records_are_errors() {
        assert!(positions(&position_bytes(10)).is_err());
    }

    #[test]
    fn trade_result_layout() {
        let mut w = Writer::new();
        w.u32(10009)
            .i64(5)
            .i64(6)
            .f64(0.1)
            .f64(2000.0)
            .f64(1999.9)
            .f64(2000.1);
        w.fixed_string("done", 200).u32(42).u32(0);
        let b = w.into_bytes();
        assert_eq!(b.len(), 260);
        let r = trade_result(&b).unwrap();
        assert!(r.is_ok());
        assert_eq!((r.deal, r.order, r.request_id), (5, 6, 42));
        assert_eq!(r.comment, "done");
        assert!(trade_result(&b[..200]).is_err());
    }

    #[test]
    fn symbol_record_size_is_2993() {
        let b = vec![0u8; 2993];
        assert!(symbol_info(&b).is_ok());
        assert!(symbol_info(&b[..2992]).is_err());
    }
}

const POSITION_BYTES: usize = 320;
const ORDER_BYTES: usize = 340;

/// By-ticket commands (123/133/143) return one bare record without a count.
fn bare_or_records<T>(
    data: &[u8],
    size: usize,
    list: fn(&[u8]) -> Result<Vec<T>>,
) -> Result<Vec<T>> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    if data.len() == size {
        let mut framed = Vec::with_capacity(4 + size);
        framed.extend_from_slice(&1u32.to_le_bytes());
        framed.extend_from_slice(data);
        return list(&framed);
    }
    list(data)
}

pub(crate) fn position_by_ticket(data: &[u8]) -> Result<Vec<TradePosition>> {
    bare_or_records(data, POSITION_BYTES, positions)
}

pub(crate) fn order_by_ticket(data: &[u8]) -> Result<Vec<TradeOrder>> {
    bare_or_records(data, ORDER_BYTES, orders)
}

#[cfg(test)]
mod ticket_tests {
    use super::*;
    use crate::codec::Writer;

    #[test]
    fn bare_position_record() {
        let mut w = Writer::new();
        w.i64(3092312721)
            .i64(1)
            .i64(1)
            .i64(1)
            .i64(1)
            .u32(0)
            .i64(7)
            .i64(1)
            .u32(0);
        for _ in 0..8 {
            w.f64(1.0);
        }
        w.fixed_string("XAUUSDm", 64)
            .fixed_string("", 64)
            .fixed_string("", 64);
        let b = w.into_bytes();
        assert_eq!(b.len(), POSITION_BYTES);
        let p = position_by_ticket(&b).unwrap();
        assert_eq!(p[0].ticket, 3092312721);
        assert!(position_by_ticket(&[]).unwrap().is_empty());
    }
}

const DEAL_BYTES: usize = 300;

pub(crate) fn deal_by_ticket(data: &[u8]) -> Result<Vec<TradeDeal>> {
    bare_or_records(data, DEAL_BYTES, deals)
}
