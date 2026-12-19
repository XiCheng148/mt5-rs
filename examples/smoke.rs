//! Read-only smoke test against a running MT5 terminal.
//!
//! ```powershell
//! cargo run --example smoke -- XAUUSD
//! ```
//! Never sends orders; `order_check` only validates a 0.01-lot buy.

use mt5_rs::enums::{CopyTicksFlag, OrderType, Timeframe, TradeAction};
use mt5_rs::{discover_mt5_pipe, Filter, Mt5Client, TradeRequest};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let wanted = std::env::args().nth(1).unwrap_or_else(|| "XAUUSD".into());
    let pipe = discover_mt5_pipe();
    let mut c = Mt5Client::new();
    c.initialize(Some(&pipe))?;
    println!("pipe={pipe} build={}", c.build());

    let t = c.terminal_info()?;
    println!(
        "terminal: build={} connected={} company={:?}",
        t.build, t.connected, t.company
    );
    let a = c.account_info()?;
    println!(
        "account: login={} server={:?} currency={} balance={} equity={} free={}",
        a.login, a.server, a.currency, a.balance, a.equity, a.free_margin
    );

    println!("symbols_total={}", c.symbols_total()?);
    // Brokers often suffix names (Exness: XAUUSDm); resolve via group mask.
    let symbol = if c.symbol_info(&wanted)?.is_some() {
        wanted.clone()
    } else {
        let found = c.symbols_get(Some(&format!("*{wanted}*")))?;
        println!(
            "'{wanted}' not found, group matches: {:?}",
            found.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()
        );
        found
            .first()
            .map(|s| s.name.clone())
            .ok_or("symbol not found")?
    };
    c.symbol_select(&symbol, true)?;
    let s = c.symbol_info(&symbol)?.ok_or("symbol not found")?;
    println!(
        "symbol: {} digits={} point={} contract={} vol_min={} desc={:?}",
        s.name, s.digits, s.point, s.trade_contract_size, s.volume_min, s.description
    );
    let tick = c.symbol_info_tick(&symbol)?.ok_or("no tick")?;
    println!("tick: time={} bid={} ask={}", tick.time, tick.bid, tick.ask);

    let bars = c.copy_rates_from_pos(&symbol, Timeframe::M5, 0, 5)?;
    println!("rates M5 x{}: last={:?}", bars.len(), bars.last());
    let now = tick.time;
    let ticks = c.copy_ticks_range(&symbol, now - 60, now + 1, CopyTicksFlag::All)?;
    println!(
        "ticks last 60s: {} (first time={:?})",
        ticks.len(),
        ticks.first().map(|t| t.time)
    );

    println!(
        "positions={} orders={}",
        c.positions_total()?,
        c.orders_total()?
    );
    for p in c.positions_get(Filter::All)? {
        println!(
            "  pos {} {} vol={} open={} sl={} tp={} cur={} comm={} swap={} profit={}",
            p.ticket,
            p.symbol,
            p.volume,
            p.price_open,
            p.price_sl,
            p.price_tp,
            p.price_current,
            p.commission,
            p.swap,
            p.profit
        );
    }
    for o in c.orders_get(Filter::All)? {
        println!(
            "  order {} {} open={} sl={} tp={}",
            o.ticket, o.symbol, o.price_open, o.price_sl, o.price_tp
        );
    }
    let day = 86_400;
    println!(
        "history 7d: deals={} orders={}",
        c.history_deals_get(now - 7 * day, now + day, Filter::All)?
            .len(),
        c.history_orders_get(now - 7 * day, now + day, Filter::All)?
            .len()
    );

    let mut req = TradeRequest::new(TradeAction::Deal, symbol.as_str());
    req.volume = s.volume_min;
    req.r#type = OrderType::Buy;
    req.price = tick.ask;
    match c.order_check(&req) {
        Ok(r) => println!(
            "order_check: retcode={} margin={} comment={:?}",
            r.retcode, r.margin, r.comment
        ),
        Err(e) => println!("order_check error: {e}"),
    }
    println!(
        "margin inputs: margin_initial={} margin_maintenance={} leverage={} calc_mode={}",
        s.margin_initial, s.margin_maintenance, a.leverage, s.trade_calc_mode
    );
    println!(
        "calc: margin={} profit(+1pt buy)={}",
        c.order_calc_margin(OrderType::Buy, &symbol, s.volume_min, tick.ask)?,
        c.order_calc_profit(
            OrderType::Buy,
            &symbol,
            s.volume_min,
            tick.ask,
            tick.ask + s.point
        )?
    );
    println!("last_error={:?}", c.last_error()?);
    Ok(())
}
