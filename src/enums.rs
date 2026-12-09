//! MT5 enumerations, values aligned with go-mt5 `enums.go` (MIT).
//!
//! Every enum keeps unknown wire values through `from_raw` returning
//! `None`; decoded structs store the raw integer alongside the typed accessor
//! where the terminal may add values in future builds.

macro_rules! wire_enum {
    ($(#[$meta:meta])* $name:ident : $repr:ty { $($variant:ident = $value:expr => $label:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr($repr)]
        pub enum $name {
            $($variant = $value),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            #[must_use]
            pub const fn raw(self) -> $repr {
                self as $repr
            }

            #[must_use]
            pub fn from_raw(value: $repr) -> Option<Self> {
                match value {
                    $($value => Some(Self::$variant),)+
                    _ => None,
                }
            }

            #[must_use]
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label),+
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.label())
            }
        }
    };
}

wire_enum! {
    /// Chart period (`ENUM_TIMEFRAMES`).
    Timeframe: u32 {
        M1 = 1 => "M1", M2 = 2 => "M2", M3 = 3 => "M3", M4 = 4 => "M4",
        M5 = 5 => "M5", M6 = 6 => "M6", M10 = 10 => "M10", M12 = 12 => "M12",
        M15 = 15 => "M15", M20 = 20 => "M20", M30 = 30 => "M30",
        H1 = 16385 => "H1", H2 = 16386 => "H2", H3 = 16387 => "H3", H4 = 16388 => "H4",
        H6 = 16390 => "H6", H8 = 16392 => "H8", H12 = 16396 => "H12",
        D1 = 16408 => "D1", W1 = 32769 => "W1", MN1 = 49153 => "MN1",
    }
}

impl Timeframe {
    /// Nominal length in seconds; `None` for MN1 (calendar month).
    #[must_use]
    pub const fn seconds(self) -> Option<i64> {
        let raw = self as u32;
        if raw < 16384 {
            Some(raw as i64 * 60)
        } else if raw < 32768 {
            Some((raw - 16384) as i64 * 3600)
        } else if matches!(self, Self::W1) {
            Some(7 * 86_400)
        } else {
            None
        }
    }
}

wire_enum! {
    OrderType: u32 {
        Buy = 0 => "Buy", Sell = 1 => "Sell", BuyLimit = 2 => "BuyLimit",
        SellLimit = 3 => "SellLimit", BuyStop = 4 => "BuyStop", SellStop = 5 => "SellStop",
        BuyStopLimit = 6 => "BuyStopLimit", SellStopLimit = 7 => "SellStopLimit",
        CloseBy = 8 => "CloseBy",
    }
}

wire_enum! {
    TradeAction: u32 {
        Deal = 1 => "Deal", Pending = 5 => "Pending", Sltp = 6 => "SLTP",
        Modify = 7 => "Modify", Remove = 8 => "Remove", CloseBy = 10 => "CloseBy",
    }
}

wire_enum! {
    OrderFilling: u32 { Fok = 0 => "FOK", Ioc = 1 => "IOC", Return = 2 => "Return", Boc = 3 => "BOC" }
}

wire_enum! {
    OrderTime: u32 { Gtc = 0 => "GTC", Day = 1 => "Day", Specified = 2 => "Specified", SpecifiedDay = 3 => "SpecDay" }
}

wire_enum! {
    CopyTicksFlag: i32 { All = -1 => "All", Info = 1 => "Info", Trade = 2 => "Trade" }
}

wire_enum! {
    BookType: i64 { Sell = 1 => "Sell", Buy = 2 => "Buy", SellMarket = 3 => "SellMarket", BuyMarket = 4 => "BuyMarket" }
}

wire_enum! {
    DealType: u32 {
        Buy = 0 => "Buy", Sell = 1 => "Sell", Balance = 2 => "Balance", Credit = 3 => "Credit",
        Charge = 4 => "Charge", Correction = 5 => "Correction", Bonus = 6 => "Bonus",
        Commission = 7 => "Commission", CommissionDaily = 8 => "CommissionDaily",
        CommissionMonthly = 9 => "CommissionMonthly", CommissionAgent = 10 => "CommissionAgent",
        Interest = 11 => "Interest", BuyCanceled = 12 => "BuyCanceled",
        SellCanceled = 13 => "SellCanceled", Dividend = 14 => "Dividend",
        DividendFranked = 15 => "DividendFranked", Tax = 16 => "Tax",
    }
}

wire_enum! {
    DealEntry: u32 { In = 0 => "In", Out = 1 => "Out", InOut = 2 => "InOut", State = 3 => "State" }
}

wire_enum! {
    PositionType: u32 { Buy = 0 => "Buy", Sell = 1 => "Sell" }
}

/// Trade server return codes (`MqlTradeResult.retcode`).
pub mod retcode {
    pub const REQUOTE: u32 = 10004;
    pub const REJECT: u32 = 10006;
    pub const CANCEL: u32 = 10007;
    pub const PLACED: u32 = 10008;
    pub const DONE: u32 = 10009;
    pub const DONE_PARTIAL: u32 = 10010;
    pub const INVALID_VOLUME: u32 = 10014;
    pub const INVALID_PRICE: u32 = 10015;
    pub const INVALID_STOPS: u32 = 10016;
    pub const TRADE_DISABLED: u32 = 10017;
    pub const MARKET_CLOSED: u32 = 10018;
    pub const NO_MONEY: u32 = 10019;
    pub const PRICE_CHANGED: u32 = 10020;
    pub const NO_QUOTES: u32 = 10021;
    pub const TOO_MANY_REQUESTS: u32 = 10024;
    pub const NO_CHANGES: u32 = 10025;
    pub const INVALID_FILL: u32 = 10030;
    pub const CONNECTION: u32 = 10031;
    pub const LIMIT_ORDERS: u32 = 10033;
    /// `order_check` success is reported as 0.
    pub const CHECK_OK: u32 = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeframe_round_trip_and_seconds() {
        for tf in Timeframe::ALL {
            assert_eq!(Timeframe::from_raw(tf.raw()), Some(*tf));
        }
        assert_eq!(Timeframe::M5.seconds(), Some(300));
        assert_eq!(Timeframe::H4.seconds(), Some(14_400));
        assert_eq!(Timeframe::D1.seconds(), Some(86_400));
        assert_eq!(Timeframe::W1.seconds(), Some(604_800));
        assert_eq!(Timeframe::MN1.seconds(), None);
        assert_eq!(Timeframe::from_raw(7), None);
    }
}
