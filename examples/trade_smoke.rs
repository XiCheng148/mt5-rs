//! Trading smoke test. DEMO ACCOUNTS ONLY (aborts unless trade_mode == 0).
//!
//! ```powershell
//! cargo run --example trade_smoke -- XAUUSD
//! ```
//! Opens 0.01 lot, modifies SL/TP, places + removes a pending order, closes.

use mt5_rs::enums::{OrderFilling, OrderType, TradeAction};
use mt5_rs::{discover_mt5_pipe, Filter, Mt5Client, TradeRequest, TradeResult};

type R<T> = Result<T, Box<dyn std::error::Error>>;

fn check(step: &str, r: &TradeResult) -> R<()> {
    println!(
        "[{step}] retcode={} deal={} order={} vol={} price={} comment={:?}",
        r.retcode, r.deal, r.order, r.volume, r.price, r.comment
    );
    if r.is_ok() {
        Ok(())
    } else {
        Err(format!("{step} failed: retcode {}", r.retcode).into())
    }
}

fn main() -> R<()> {
    let wanted = std::env::args().nth(1).unwrap_or_else(|| "XAUUSD".into());
    let mut c = Mt5Client::new();
    c.initialize(Some(&discover_mt5_pipe()))?;

    let a = c.account_info()?;
    println!(
        "account {} {:?} trade_mode={}",
        a.login, a.server, a.trade_mode
    );
    if a.trade_mode != 0 {
        return Err("not a demo account, aborting".into());
    }

    let symbol = match c.symbol_info(&wanted)? {
        Some(s) => s.name,
        None => c
            .symbols_get(Some(&format!("*{wanted}*")))?
            .first()
            .map(|s| s.name.clone())
            .ok_or("symbol not found")?,
    };
    c.symbol_select(&symbol, true)?;
    let s = c.symbol_info(&symbol)?.ok_or("no symbol info")?;
    // SYMBOL_FILLING_MODE bitmask: 1 = FOK, 2 = IOC.
    let filling = if s.filling_mode & 1 != 0 {
        OrderFilling::Fok
    } else if s.filling_mode & 2 != 0 {
        OrderFilling::Ioc
    } else {
        OrderFilling::Return
    };
    println!(
        "symbol {symbol} digits={} point={} stops_level={} filling_mode={} -> {filling}",
        s.digits, s.point, s.trade_stops_level, s.filling_mode
    );
    let magic = 20261209;
    // Cleanup: close positions left by an earlier failed run.
    for p in c
        .positions_get(Filter::Symbol(&symbol))?
        .into_iter()
        .filter(|p| p.magic == magic)
    {
        let t = c.symbol_info_tick(&symbol)?.ok_or("no tick")?;
        let mut cl = TradeRequest::new(TradeAction::Deal, symbol.as_str());
        cl.volume = p.volume;
        cl.r#type = if p.r#type == 0 {
            OrderType::Sell
        } else {
            OrderType::Buy
        };
        cl.price = if p.r#type == 0 { t.bid } else { t.ask };
        cl.position = p.ticket;
        cl.deviation = 50;
        cl.type_filling = filling;
        cl.magic = magic;
        check("cleanup close", &c.order_send(&cl)?)?;
    }
    let gap = (s.trade_stops_level as f64 + 2000.0) * s.point; // ~2 USD on gold
    let round = |p: f64| (p / s.point).round() * s.point;

    // 1. market buy
    let tick = c.symbol_info_tick(&symbol)?.ok_or("no tick")?;
    let mut req = TradeRequest::new(TradeAction::Deal, symbol.as_str());
    req.volume = s.volume_min;
    req.r#type = OrderType::Buy;
    req.price = tick.ask;
    req.deviation = 50;
    req.type_filling = filling;
    req.magic = magic;
    req.comment = "mt5-rs smoke".into();
    let chk = c.order_check(&req)?;
    println!(
        "[check] retcode={} margin={} free={} comment={:?}",
        chk.retcode, chk.margin, chk.margin_free, chk.comment
    );
    let open = c.order_send(&req)?;
    check("open buy", &open)?;
    std::thread::sleep(std::time::Duration::from_millis(500));

    // 2. positions decode
    let pos = c.positions_get(Filter::Symbol(&symbol))?;
    let p = pos
        .iter()
        .find(|p| p.magic == magic)
        .ok_or("opened position not found")?;
    println!(
        "[position] ticket={} type={} vol={} open={} sl={} tp={} cur={} comm={} swap={} profit={} comment={:?}",
        p.ticket, p.r#type, p.volume, p.price_open, p.price_sl, p.price_tp,
        p.price_current, p.commission, p.swap, p.profit, p.comment
    );
    let ticket = p.ticket;
    let by_ticket = c.positions_get(Filter::Ticket(ticket))?;
    println!("[position by ticket] found={}", by_ticket.len());

    // 3. modify SL/TP
    let mut m = TradeRequest::new(TradeAction::Sltp, symbol.as_str());
    m.position = ticket;
    m.sl = round(p.price_open - gap);
    m.tp = round(p.price_open + gap);
    check("sltp", &c.order_send(&m)?)?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    let p2 = c.positions_get(Filter::Ticket(ticket))?;
    let p2 = p2.first().ok_or("position vanished")?;
    println!(
        "[position after sltp] sl={} (want {}) tp={} (want {})",
        p2.price_sl, m.sl, p2.price_tp, m.tp
    );

    // 4. pending buy limit far below
    let tick = c.symbol_info_tick(&symbol)?.ok_or("no tick")?;
    let mut pend = TradeRequest::new(TradeAction::Pending, symbol.as_str());
    pend.volume = s.volume_min;
    pend.r#type = OrderType::BuyLimit;
    pend.price = round(tick.ask - 5.0 * gap);
    pend.sl = round(pend.price - gap);
    pend.tp = round(pend.price + gap);
    pend.type_filling = OrderFilling::Return;
    pend.magic = magic;
    let placed = c.order_send(&pend)?;
    check("pending", &placed)?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    let orders = c.orders_get(Filter::Ticket(placed.order))?;
    let o = orders.first().ok_or("pending order not found")?;
    println!(
        "[order] ticket={} type={} vol={} open={} (want {}) sl={} tp={} cur={}",
        o.ticket,
        o.r#type,
        o.volume_initial,
        o.price_open,
        pend.price,
        o.price_sl,
        o.price_tp,
        o.price_current
    );
    println!(
        "[orders by symbol] {}",
        c.orders_get(Filter::Symbol(&symbol))?.len()
    );

    // 5. remove pending
    let mut rm = TradeRequest::new(TradeAction::Remove, symbol.as_str());
    rm.order = placed.order;
    check("remove", &c.order_send(&rm)?)?;

    // 6. close position
    let tick = c.symbol_info_tick(&symbol)?.ok_or("no tick")?;
    let mut close = TradeRequest::new(TradeAction::Deal, symbol.as_str());
    close.volume = p.volume;
    close.r#type = OrderType::Sell;
    close.price = tick.bid;
    close.position = ticket;
    close.deviation = 50;
    close.type_filling = filling;
    close.magic = magic;
    check("close", &c.order_send(&close)?)?;
    std::thread::sleep(std::time::Duration::from_millis(500));
    println!(
        "[positions left with magic] {}",
        c.positions_get(Filter::All)?
            .iter()
            .filter(|p| p.magic == magic)
            .count()
    );

    // 7. history by ticket/symbol
    let now = tick.time;
    let deals = c.history_deals_get(now - 3600, now + 3600, Filter::Symbol(&symbol))?;
    for d in deals.iter().filter(|d| d.magic == magic).rev().take(4) {
        println!(
            "[deal] ticket={} order={} type={} entry={} pos={} vol={} price={} comm={} profit={}",
            d.ticket,
            d.order,
            d.r#type,
            d.entry,
            d.position_id,
            d.volume,
            d.price,
            d.commission,
            d.profit
        );
    }
    let hist = c.history_orders_get(0, 0, Filter::Ticket(placed.order))?;
    println!(
        "[history order by ticket] found={} state={:?}",
        hist.len(),
        hist.first().map(|o| o.state)
    );
    println!("last_error={:?}", c.last_error()?);
    println!("ALL TRADE STEPS OK");
    Ok(())
}
