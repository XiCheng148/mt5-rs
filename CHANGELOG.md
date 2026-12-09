# Changelog

## 0.2.0

Breaking API changes; verified read-only against MT5 build 6380 (Exness demo) with `examples/smoke.rs`.

### Added
- `codec` (wire reader/writer), `decode` (all response decoders), `enums` (`Timeframe`, `OrderType`, `TradeAction`, `OrderFilling`, `OrderTime`, `CopyTicksFlag`, `DealType`, `DealEntry`, `PositionType`, `BookType`, `retcode`).
- `order_check` / `order_send` with `TradeRequest`, `TradeResult`, `CheckResult`; `validate_trade_request`.
- `Filter::{All, Symbol, Ticket}` for positions, orders and history queries.
- `symbols_get(group)` group-mask filtering (cmd 175).
- `TradePosition.commission`, `Mt5Client::build()`, `Default` for `Mt5Client`.
- `Mt5Error::Decode`, `Mt5Error::InvalidRequest`.
- `examples/smoke.rs` read-only smoke test.

### Changed
- Timeframe / tick flags are enums; counts and positions are `u32`.
- `order_calc_margin` / `order_calc_profit` take `OrderType`; profit is sign-flipped for sells; margin falls back to `volume × contract × price / leverage` when `margin_initial` is 0.
- `last_error` is tracked client-side (command 3 closes the pipe on build 6380).
- Truncated payloads return `Mt5Error::Decode` instead of partial results; responses over 64 MiB are rejected.

### Fixed
- Position and order price fields decoded in wire order (open, sl, tp, current…); position commission no longer shifts later fields.
- `copy_ticks_from` / `copy_ticks_range` send dates in milliseconds.
- Unknown symbol in calc functions returns an error instead of panicking.
- By-ticket queries (123/133/143/153) accept the bare single-record reply (no count prefix).
- History by symbol filters locally: commands 142/152 close the pipe on build 6380.

### Verified live (Exness demo, build 6380)
- `examples/trade_smoke.rs`: open 0.01 lot, positions by symbol/ticket, SL/TP modify, pending place/read/remove, close, history deals/orders by symbol and ticket.
- `examples/history_probe.rs`: history filter commands.
