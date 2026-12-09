//! Probe which history filter commands the terminal accepts (fresh pipe per call).
use mt5_rs::{discover_mt5_pipe, Filter, Mt5Client};

fn client() -> Mt5Client {
    let mut c = Mt5Client::new();
    c.initialize(Some(&discover_mt5_pipe())).expect("init");
    c
}

fn main() {
    let c = client();
    let now = c.symbol_info_tick("XAUUSDm").unwrap().unwrap().time;
    let from = now - 3600;
    let to = now + 3600;
    let all = c.history_deals_get(from, to, Filter::All).unwrap();
    let d = all.last().cloned();
    let o = client()
        .history_orders_get(from, to, Filter::All)
        .unwrap()
        .last()
        .cloned();
    println!(
        "all: deals={} last_deal={:?} last_order={:?}",
        all.len(),
        d.as_ref().map(|d| d.ticket),
        o.as_ref().map(|o| o.ticket)
    );
    let dt = d.map(|d| d.ticket).unwrap_or(0);
    let ot = o.map(|o| o.ticket).unwrap_or(0);
    println!(
        "152 deals by symbol: {:?}",
        client()
            .history_deals_get(from, to, Filter::Symbol("XAUUSDm"))
            .map(|v| v.len())
    );
    println!(
        "153 deals by ticket: {:?}",
        client()
            .history_deals_get(0, 0, Filter::Ticket(dt))
            .map(|v| v.len())
    );
    println!(
        "142 orders by symbol: {:?}",
        client()
            .history_orders_get(from, to, Filter::Symbol("XAUUSDm"))
            .map(|v| v.len())
    );
    println!(
        "143 orders by ticket: {:?}",
        client()
            .history_orders_get(0, 0, Filter::Ticket(ot))
            .map(|v| v.len())
    );
}
