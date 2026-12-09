//! High-level client mirroring the MetaTrader5 Python API.
//!
//! Request encoding uses the internal `codec::Writer`; responses are decoded in
//! the internal `decode` module. Command ids follow go-mt5 `internal/protocol/commands.go`.

use crate::codec::Writer;
use crate::decode;
use crate::enums::{CopyTicksFlag, OrderType, Timeframe, TradeAction};
use crate::error::{Mt5Error, Result};
use crate::protocol::NamedPipeClient;
use crate::types::*;

mod cmd {
    pub const INITIALIZE: u32 = 4;
    pub const LOGIN: u32 = 100;
    pub const COPY_TICKS_FROM: u32 = 104;
    pub const COPY_TICKS_RANGE: u32 = 105;
    pub const COPY_RATES_FROM: u32 = 106;
    pub const COPY_RATES_RANGE: u32 = 107;
    pub const COPY_RATES_FROM_POS: u32 = 108;
    pub const POSITIONS_TOTAL: u32 = 120;
    pub const POSITIONS_GET: u32 = 121;
    pub const POSITIONS_GET_BY_SYMBOL: u32 = 122;
    pub const POSITIONS_GET_BY_TICKET: u32 = 123;
    pub const ORDERS_TOTAL: u32 = 130;
    pub const ORDERS_GET: u32 = 131;
    pub const ORDERS_GET_BY_SYMBOL: u32 = 132;
    pub const ORDERS_GET_BY_TICKET: u32 = 133;
    pub const HISTORY_ORDERS_TOTAL: u32 = 140;
    pub const HISTORY_ORDERS_GET: u32 = 141;
    pub const HISTORY_ORDERS_GET_BY_SYMBOL: u32 = 142;
    pub const HISTORY_ORDERS_GET_BY_TICKET: u32 = 143;
    pub const HISTORY_DEALS_TOTAL: u32 = 150;
    pub const HISTORY_DEALS_GET: u32 = 151;
    pub const HISTORY_DEALS_GET_BY_SYMBOL: u32 = 152;
    pub const HISTORY_DEALS_GET_BY_TICKET: u32 = 153;
    pub const ORDER_CHECK: u32 = 160;
    pub const ORDER_SEND: u32 = 161;
    pub const SYMBOL_INFO: u32 = 170;
    pub const SYMBOL_SELECT: u32 = 171;
    pub const SYMBOL_INFO_TICK: u32 = 172;
    pub const SYMBOLS_TOTAL: u32 = 173;
    pub const SYMBOLS_GET: u32 = 174;
    pub const SYMBOLS_GET_BY_GROUP: u32 = 175;
    pub const TERMINAL_INFO: u32 = 180;
    pub const ACCOUNT_INFO: u32 = 190;
    pub const MARKET_BOOK_ADD: u32 = 191;
    pub const MARKET_BOOK_RELEASE: u32 = 192;
    pub const MARKET_BOOK_GET: u32 = 193;
}

const TRADE_REQUEST_SLOT_BYTES: usize = 64;

/// Filter for `positions_get` / `orders_get` (ticket wins over symbol).
#[derive(Debug, Clone, Copy, Default)]
pub enum Filter<'a> {
    #[default]
    All,
    Symbol(&'a str),
    Ticket(i64),
}

pub struct Mt5Client {
    pipe: Option<NamedPipeClient>,
    build: i32,
    last_error: std::cell::RefCell<Option<(i32, String)>>,
}

impl Default for Mt5Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Mt5Client {
    #[must_use]
    pub fn new() -> Self {
        Self {
            pipe: None,
            build: 0,
            last_error: std::cell::RefCell::new(None),
        }
    }

    /// Terminal build reported by `initialize` (0 before connecting).
    #[must_use]
    pub fn build(&self) -> i32 {
        self.build
    }

    pub fn initialize(&mut self, pipe_name: Option<&str>) -> Result<()> {
        self.pipe = Some(NamedPipeClient::new(pipe_name)?);
        let mut w = Writer::new();
        w.u32(3).string("Go");
        let resp = self.call(cmd::INITIALIZE, w)?;
        if let Ok(build) = decode::total(&resp, "initialize") {
            self.build = build as i32;
        }
        Ok(())
    }

    pub fn shutdown(&mut self) {
        self.pipe = None;
    }

    fn pipe(&self) -> Result<&NamedPipeClient> {
        self.pipe.as_ref().ok_or(Mt5Error::NotInitialized)
    }

    fn call(&self, cmd: u32, w: Writer) -> Result<Vec<u8>> {
        self.record(self.pipe()?.send(cmd, &w.into_bytes()))
    }

    fn call_empty(&self, cmd: u32) -> Result<Vec<u8>> {
        self.record(self.pipe()?.send(cmd, &[]))
    }

    fn record<T>(&self, res: Result<T>) -> Result<T> {
        if let Err(e) = &res {
            *self.last_error.borrow_mut() = Some((-1, e.to_string()));
        }
        res
    }

    fn symbol_writer(symbol: &str) -> Writer {
        let mut w = Writer::new();
        w.string(symbol);
        w
    }

    /// Raw escape hatch: send any command id with pre-encoded parameters.
    pub fn send_raw_command(&self, cmd: u32, data: &[u8]) -> Result<Vec<u8>> {
        self.pipe()?.send(cmd, data)
    }

    // ---- account / terminal ------------------------------------------------

    pub fn login(&self, login: i64, password: &str, server: &str) -> Result<()> {
        let mut w = Writer::new();
        w.i64(login).string(password).string(server);
        self.call(cmd::LOGIN, w).map(drop)
    }

    pub fn account_info(&self) -> Result<AccountInfo> {
        decode::account_info(&self.call_empty(cmd::ACCOUNT_INFO)?)
    }

    pub fn terminal_info(&self) -> Result<TerminalInfo> {
        decode::terminal_info(&self.call_empty(cmd::TERMINAL_INFO)?)
    }

    pub fn version(&self) -> Result<VersionInfo> {
        let info = self.terminal_info()?;
        Ok(VersionInfo {
            version: info.build as i32,
            build: info.build as i32,
            build_date: format!("{} ({})", info.company, info.name),
        })
    }

    /// Last error recorded by this client (Python `mt5.last_error`).
    ///
    /// Tracked client-side like the Python DLL and go-mt5: sending command 3
    /// makes build 6380 close the pipe. `(1, "Success")` when nothing failed.
    pub fn last_error(&self) -> Result<(i32, String)> {
        Ok(self
            .last_error
            .borrow()
            .clone()
            .unwrap_or_else(|| (1, "Success".into())))
    }

    // ---- symbols -----------------------------------------------------------

    pub fn symbols_total(&self) -> Result<i64> {
        decode::total(&self.call_empty(cmd::SYMBOLS_TOTAL)?, "symbols total")
    }

    /// All symbols, or those matching a group mask such as `"*USD*"`.
    pub fn symbols_get(&self, group: Option<&str>) -> Result<Vec<SymbolInfo>> {
        let resp = match group {
            Some(g) if !g.is_empty() => {
                self.call(cmd::SYMBOLS_GET_BY_GROUP, Self::symbol_writer(g))?
            }
            _ => self.call_empty(cmd::SYMBOLS_GET)?,
        };
        decode::symbols(&resp)
    }

    pub fn symbol_info(&self, symbol: &str) -> Result<Option<SymbolInfo>> {
        let resp = self.call(cmd::SYMBOL_INFO, Self::symbol_writer(symbol))?;
        if resp.is_empty() {
            return Ok(None);
        }
        decode::symbol_info(&resp).map(Some)
    }

    pub fn symbol_info_tick(&self, symbol: &str) -> Result<Option<Tick>> {
        let resp = self.call(cmd::SYMBOL_INFO_TICK, Self::symbol_writer(symbol))?;
        if resp.is_empty() {
            return Ok(None);
        }
        decode::single_tick(&resp).map(Some)
    }

    pub fn symbol_select(&self, symbol: &str, enable: bool) -> Result<bool> {
        let mut w = Self::symbol_writer(symbol);
        w.bool1(enable);
        let resp = self.call(cmd::SYMBOL_SELECT, w)?;
        // Empty body (header only) means success.
        if resp.is_empty() {
            return Ok(true);
        }
        decode::total(&resp, "symbol select").map(|s| s != 0)
    }

    // ---- positions / orders ------------------------------------------------

    pub fn positions_total(&self) -> Result<i64> {
        decode::total(&self.call_empty(cmd::POSITIONS_TOTAL)?, "positions total")
    }

    pub fn positions_get(&self, filter: Filter<'_>) -> Result<Vec<TradePosition>> {
        let resp = match filter {
            Filter::All => self.call_empty(cmd::POSITIONS_GET)?,
            Filter::Symbol(s) => self.call(cmd::POSITIONS_GET_BY_SYMBOL, Self::symbol_writer(s))?,
            Filter::Ticket(t) => {
                let mut w = Writer::new();
                w.i64(t);
                self.call(cmd::POSITIONS_GET_BY_TICKET, w)?
            }
        };
        if matches!(filter, Filter::Ticket(_)) {
            return decode::position_by_ticket(&resp);
        }
        decode::positions(&resp)
    }

    pub fn orders_total(&self) -> Result<i64> {
        decode::total(&self.call_empty(cmd::ORDERS_TOTAL)?, "orders total")
    }

    pub fn orders_get(&self, filter: Filter<'_>) -> Result<Vec<TradeOrder>> {
        let resp = match filter {
            Filter::All => self.call_empty(cmd::ORDERS_GET)?,
            Filter::Symbol(s) => self.call(cmd::ORDERS_GET_BY_SYMBOL, Self::symbol_writer(s))?,
            Filter::Ticket(t) => {
                let mut w = Writer::new();
                w.i64(t);
                self.call(cmd::ORDERS_GET_BY_TICKET, w)?
            }
        };
        if matches!(filter, Filter::Ticket(_)) {
            return decode::order_by_ticket(&resp);
        }
        decode::orders(&resp)
    }

    // ---- market data -------------------------------------------------------

    fn rates_writer(symbol: &str, timeframe: Timeframe) -> Writer {
        let mut w = Self::symbol_writer(symbol);
        w.u32(timeframe.raw());
        w
    }

    pub fn copy_rates_from_pos(
        &self,
        symbol: &str,
        timeframe: Timeframe,
        start_pos: u32,
        count: u32,
    ) -> Result<Vec<Rate>> {
        let mut w = Self::rates_writer(symbol, timeframe);
        w.u32(start_pos).u32(count);
        decode::rates(&self.call(cmd::COPY_RATES_FROM_POS, w)?)
    }

    /// `date_from` in Unix seconds.
    pub fn copy_rates_from(
        &self,
        symbol: &str,
        timeframe: Timeframe,
        date_from: i64,
        count: u32,
    ) -> Result<Vec<Rate>> {
        let mut w = Self::rates_writer(symbol, timeframe);
        w.i64(date_from).u32(count);
        decode::rates(&self.call(cmd::COPY_RATES_FROM, w)?)
    }

    /// Dates in Unix seconds.
    pub fn copy_rates_range(
        &self,
        symbol: &str,
        timeframe: Timeframe,
        date_from: i64,
        date_to: i64,
    ) -> Result<Vec<Rate>> {
        let mut w = Self::rates_writer(symbol, timeframe);
        w.i64(date_from).i64(date_to);
        decode::rates(&self.call(cmd::COPY_RATES_RANGE, w)?)
    }

    /// `date_from` in Unix seconds; sent as milliseconds (MT5 tick dates are ms).
    pub fn copy_ticks_from(
        &self,
        symbol: &str,
        date_from: i64,
        count: u32,
        flags: CopyTicksFlag,
    ) -> Result<Vec<Tick>> {
        let mut w = Self::symbol_writer(symbol);
        w.i64(date_from.saturating_mul(1000))
            .u32(count)
            .u32(flags.raw() as u32);
        decode::ticks(&self.call(cmd::COPY_TICKS_FROM, w)?)
    }

    /// Dates in Unix seconds; sent as milliseconds.
    pub fn copy_ticks_range(
        &self,
        symbol: &str,
        date_from: i64,
        date_to: i64,
        flags: CopyTicksFlag,
    ) -> Result<Vec<Tick>> {
        let mut w = Self::symbol_writer(symbol);
        w.i64(date_from.saturating_mul(1000))
            .i64(date_to.saturating_mul(1000))
            .u32(flags.raw() as u32);
        decode::ticks(&self.call(cmd::COPY_TICKS_RANGE, w)?)
    }

    // ---- history -----------------------------------------------------------

    fn range_writer(from: i64, to: i64) -> Writer {
        let mut w = Writer::new();
        w.i64(from).i64(to);
        w
    }

    fn history_call(
        &self,
        base: [u32; 3],
        from: i64,
        to: i64,
        filter: Filter<'_>,
    ) -> Result<Vec<u8>> {
        match filter {
            Filter::All => self.call(base[0], Self::range_writer(from, to)),
            // 142/152 close the pipe on build 6380: fetch the range, filter locally.
            Filter::Symbol(_) => self.call(base[0], Self::range_writer(from, to)),
            Filter::Ticket(t) => {
                let mut w = Writer::new();
                w.i64(t);
                self.call(base[2], w)
            }
        }
    }

    pub fn history_deals_total(&self, from: i64, to: i64) -> Result<i64> {
        decode::total(
            &self.call(cmd::HISTORY_DEALS_TOTAL, Self::range_writer(from, to))?,
            "history deals total",
        )
    }

    pub fn history_deals_get(
        &self,
        from: i64,
        to: i64,
        filter: Filter<'_>,
    ) -> Result<Vec<TradeDeal>> {
        let base = [
            cmd::HISTORY_DEALS_GET,
            cmd::HISTORY_DEALS_GET_BY_SYMBOL,
            cmd::HISTORY_DEALS_GET_BY_TICKET,
        ];
        let resp = self.history_call(base, from, to, filter)?;
        match filter {
            Filter::Ticket(_) => decode::deal_by_ticket(&resp),
            Filter::Symbol(s) => Ok(decode::deals(&resp)?
                .into_iter()
                .filter(|d| d.symbol == s)
                .collect()),
            Filter::All => decode::deals(&resp),
        }
    }

    pub fn history_orders_total(&self, from: i64, to: i64) -> Result<i64> {
        decode::total(
            &self.call(cmd::HISTORY_ORDERS_TOTAL, Self::range_writer(from, to))?,
            "history orders total",
        )
    }

    pub fn history_orders_get(
        &self,
        from: i64,
        to: i64,
        filter: Filter<'_>,
    ) -> Result<Vec<TradeOrder>> {
        let base = [
            cmd::HISTORY_ORDERS_GET,
            cmd::HISTORY_ORDERS_GET_BY_SYMBOL,
            cmd::HISTORY_ORDERS_GET_BY_TICKET,
        ];
        let resp = self.history_call(base, from, to, filter)?;
        match filter {
            Filter::Ticket(_) => decode::order_by_ticket(&resp),
            Filter::Symbol(s) => Ok(decode::orders(&resp)?
                .into_iter()
                .filter(|o| o.symbol == s)
                .collect()),
            Filter::All => decode::orders(&resp),
        }
    }

    // ---- market book -------------------------------------------------------

    fn status_call(&self, cmd: u32, symbol: &str) -> Result<bool> {
        let resp = self.call(cmd, Self::symbol_writer(symbol))?;
        if resp.is_empty() {
            return Ok(true);
        }
        decode::total(&resp, "status").map(|s| s == 0)
    }

    pub fn market_book_add(&self, symbol: &str) -> Result<bool> {
        self.status_call(cmd::MARKET_BOOK_ADD, symbol)
    }

    pub fn market_book_get(&self, symbol: &str) -> Result<Vec<BookInfo>> {
        decode::book(&self.call(cmd::MARKET_BOOK_GET, Self::symbol_writer(symbol))?)
    }

    pub fn market_book_release(&self, symbol: &str) -> Result<bool> {
        self.status_call(cmd::MARKET_BOOK_RELEASE, symbol)
    }

    // ---- trading -----------------------------------------------------------

    fn require_symbol(&self, symbol: &str) -> Result<SymbolInfo> {
        self.symbol_info(symbol)?
            .ok_or_else(|| Mt5Error::InvalidRequest(format!("unknown symbol: {symbol}")))
    }

    /// Required margin, computed locally: `volume 脳 price 脳 margin_initial / 4`.
    ///
    /// Commands 202/203 close the pipe on MT5 build 5836+, so this keeps the
    /// local formula from earlier mt5-rs releases.
    pub fn order_calc_margin(
        &self,
        _order_type: OrderType,
        symbol: &str,
        volume: f64,
        price: f64,
    ) -> Result<f64> {
        let info = self.require_symbol(symbol)?;
        if info.margin_initial > 0.0 {
            return Ok(volume * price * info.margin_initial / 4.0);
        }
        // Many brokers (e.g. Exness) leave margin_initial at 0: fall back to
        // the forex/CFD formula `volume 脳 contract 脳 price / leverage`.
        let leverage = self.account_info()?.leverage.max(1) as f64;
        Ok(volume * info.trade_contract_size * price / leverage)
    }

    /// Expected profit, computed locally:
    /// `volume 脳 (price_close 鈭?price_open) 脳 contract_size`, sign-flipped for sells.
    pub fn order_calc_profit(
        &self,
        order_type: OrderType,
        symbol: &str,
        volume: f64,
        price_open: f64,
        price_close: f64,
    ) -> Result<f64> {
        let info = self.require_symbol(symbol)?;
        let diff = price_close - price_open;
        let signed = match order_type {
            OrderType::Sell
            | OrderType::SellLimit
            | OrderType::SellStop
            | OrderType::SellStopLimit => -diff,
            _ => diff,
        };
        Ok(volume * signed * info.trade_contract_size)
    }

    pub fn order_check(&self, request: &TradeRequest) -> Result<CheckResult> {
        let w = encode_trade_request(request)?;
        decode::check_result(&self.call(cmd::ORDER_CHECK, w)?)
    }

    pub fn order_send(&self, request: &TradeRequest) -> Result<TradeResult> {
        let w = encode_trade_request(request)?;
        decode::trade_result(&self.call(cmd::ORDER_SEND, w)?)
    }
}

/// Client-side sanity checks, matching go-mt5 `TradeRequest.Validate`.
pub fn validate_trade_request(r: &TradeRequest) -> Result<()> {
    let bad = |m: &str| Err(Mt5Error::InvalidRequest(m.into()));
    match r.action {
        TradeAction::Deal | TradeAction::Pending => {
            if r.symbol.is_empty() {
                return bad("symbol required");
            }
            if r.volume.is_nan() || r.volume <= 0.0 {
                return bad("volume must be positive");
            }
            if r.action == TradeAction::Deal && r.price < 0.0 {
                return bad("price must be non-negative for deal");
            }
            if r.action == TradeAction::Pending && (r.price.is_nan() || r.price <= 0.0) {
                return bad("price must be positive for pending order");
            }
        }
        TradeAction::Sltp => {
            if r.position == 0 {
                return bad("position required for SLTP");
            }
            if r.sl == 0.0 && r.tp == 0.0 {
                return bad("SL or TP required for SLTP");
            }
        }
        TradeAction::Modify | TradeAction::Remove => {
            if r.order == 0 {
                return bad("order ticket required");
            }
        }
        TradeAction::CloseBy => {
            if r.position == 0 || r.position_by == 0 {
                return bad("position and position_by required for close-by");
            }
        }
    }
    Ok(())
}

fn encode_trade_request(r: &TradeRequest) -> Result<Writer> {
    validate_trade_request(r)?;
    let mut w = Writer::new();
    w.u32(r.action.raw())
        .i64(r.magic)
        .i64(r.order)
        .fixed_string(&r.symbol, TRADE_REQUEST_SLOT_BYTES)
        .f64(r.volume)
        .f64(r.price)
        .f64(r.stoplimit)
        .f64(r.sl)
        .f64(r.tp)
        .u64(r.deviation)
        .u32(r.r#type.raw())
        .u32(r.type_filling.raw())
        .u32(r.type_time.raw())
        .i64(r.expiration)
        .fixed_string(&r.comment, TRADE_REQUEST_SLOT_BYTES)
        .i64(r.position)
        .i64(r.position_by);
    Ok(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::OrderType;

    #[test]
    fn trade_request_is_232_bytes() {
        let mut req = TradeRequest::new(TradeAction::Deal, "XAUUSD");
        req.volume = 0.1;
        req.r#type = OrderType::Sell;
        let bytes = encode_trade_request(&req).unwrap().into_bytes();
        assert_eq!(bytes.len(), 232);
        assert_eq!(&bytes[0..4], &1u32.to_le_bytes());
    }

    #[test]
    fn invalid_requests_are_rejected() {
        let req = TradeRequest::new(TradeAction::Deal, "XAUUSD");
        assert!(encode_trade_request(&req).is_err());
        let req = TradeRequest::new(TradeAction::Sltp, "XAUUSD");
        assert!(validate_trade_request(&req).is_err());
    }
}
