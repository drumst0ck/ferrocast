//! Curated offline catalogs and search helpers for the Markets widget configuration screen.
//!
//! The catalogs are static, ASCII-only and ordered popular-first so the UI can show a useful list
//! before the user types anything. Search helpers are pure, case-insensitive and never touch the
//! network. [`search_stocks`] and [`search_crypto`] trim the query and:
//!
//! - return the full catalog in curated order for an empty or whitespace-only query;
//! - rank an exact symbol (or CoinGecko id for crypto) match first, then a symbol/id prefix, then a
//!   name prefix, then any substring match on symbol/id/name;
//! - preserve curated order among entries with the same rank.
//!
//! [`stock_entry`] and [`crypto_entry`] resolve a single catalog entry for UI labels; crypto lookup
//! accepts a CoinGecko id, a ticker symbol or one of the aliases supported by
//! [`crate::markets::canonical_crypto_id`].

/// One curated stock or ETF entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockEntry {
    /// Normalized uppercase Yahoo Finance ticker symbol (validated by
    /// [`crate::markets::validate_stock_symbol`]).
    pub symbol: &'static str,
    /// Human-readable company or fund name.
    pub name: &'static str,
}

/// One curated crypto asset entry using a CoinGecko asset id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CryptoEntry {
    /// Canonical CoinGecko asset id used by the existing quotes endpoint.
    pub id: &'static str,
    /// Ticker symbol (for example `BTC`).
    pub symbol: &'static str,
    /// Human-readable asset name.
    pub name: &'static str,
}

/// Curated popular-first stock and ETF catalog: mega caps, technology, finance, healthcare,
/// energy, consumer, industrials and widely held ETFs.
pub static STOCK_CATALOG: &[StockEntry] = &[
    StockEntry { symbol: "AAPL", name: "Apple Inc." },
    StockEntry { symbol: "MSFT", name: "Microsoft Corporation" },
    StockEntry { symbol: "NVDA", name: "NVIDIA Corporation" },
    StockEntry { symbol: "AMZN", name: "Amazon.com, Inc." },
    StockEntry { symbol: "GOOGL", name: "Alphabet Inc. (Class A)" },
    StockEntry { symbol: "META", name: "Meta Platforms, Inc." },
    StockEntry { symbol: "TSLA", name: "Tesla, Inc." },
    StockEntry { symbol: "BRK-B", name: "Berkshire Hathaway Inc. (Class B)" },
    StockEntry { symbol: "AVGO", name: "Broadcom Inc." },
    StockEntry { symbol: "JPM", name: "JPMorgan Chase & Co." },
    StockEntry { symbol: "V", name: "Visa Inc." },
    StockEntry { symbol: "MA", name: "Mastercard Incorporated" },
    StockEntry { symbol: "JNJ", name: "Johnson & Johnson" },
    StockEntry { symbol: "WMT", name: "Walmart Inc." },
    StockEntry { symbol: "XOM", name: "Exxon Mobil Corporation" },
    StockEntry { symbol: "UNH", name: "UnitedHealth Group Incorporated" },
    StockEntry { symbol: "PG", name: "The Procter & Gamble Company" },
    StockEntry { symbol: "HD", name: "The Home Depot, Inc." },
    StockEntry { symbol: "DIS", name: "The Walt Disney Company" },
    StockEntry { symbol: "BAC", name: "Bank of America Corporation" },
    StockEntry { symbol: "ADBE", name: "Adobe Inc." },
    StockEntry { symbol: "NFLX", name: "Netflix, Inc." },
    StockEntry { symbol: "CRM", name: "Salesforce, Inc." },
    StockEntry { symbol: "AMD", name: "Advanced Micro Devices, Inc." },
    StockEntry { symbol: "KO", name: "The Coca-Cola Company" },
    StockEntry { symbol: "PEP", name: "PepsiCo, Inc." },
    StockEntry { symbol: "CSCO", name: "Cisco Systems, Inc." },
    StockEntry { symbol: "INTC", name: "Intel Corporation" },
    StockEntry { symbol: "ORCL", name: "Oracle Corporation" },
    StockEntry { symbol: "ABT", name: "Abbott Laboratories" },
    StockEntry { symbol: "TMO", name: "Thermo Fisher Scientific Inc." },
    StockEntry { symbol: "COST", name: "Costco Wholesale Corporation" },
    StockEntry { symbol: "CVX", name: "Chevron Corporation" },
    StockEntry { symbol: "NKE", name: "NIKE, Inc." },
    StockEntry { symbol: "MRK", name: "Merck & Co., Inc." },
    StockEntry { symbol: "ABBV", name: "AbbVie Inc." },
    StockEntry { symbol: "ACN", name: "Accenture plc" },
    StockEntry { symbol: "PFE", name: "Pfizer Inc." },
    StockEntry { symbol: "LLY", name: "Eli Lilly and Company" },
    StockEntry { symbol: "T", name: "AT&T Inc." },
    StockEntry { symbol: "VZ", name: "Verizon Communications Inc." },
    StockEntry { symbol: "CMCSA", name: "Comcast Corporation" },
    StockEntry { symbol: "WFC", name: "Wells Fargo & Company" },
    StockEntry { symbol: "MS", name: "Morgan Stanley" },
    StockEntry { symbol: "GS", name: "The Goldman Sachs Group, Inc." },
    StockEntry { symbol: "C", name: "Citigroup Inc." },
    StockEntry { symbol: "BLK", name: "BlackRock, Inc." },
    StockEntry { symbol: "AXP", name: "American Express Company" },
    StockEntry { symbol: "SCHW", name: "The Charles Schwab Corporation" },
    StockEntry { symbol: "BA", name: "The Boeing Company" },
    StockEntry { symbol: "CAT", name: "Caterpillar Inc." },
    StockEntry { symbol: "GE", name: "General Electric Company" },
    StockEntry { symbol: "RTX", name: "RTX Corporation" },
    StockEntry { symbol: "UPS", name: "United Parcel Service, Inc." },
    StockEntry { symbol: "IBM", name: "International Business Machines Corporation" },
    StockEntry { symbol: "TXN", name: "Texas Instruments Incorporated" },
    StockEntry { symbol: "QCOM", name: "QUALCOMM Incorporated" },
    StockEntry { symbol: "MU", name: "Micron Technology, Inc." },
    StockEntry { symbol: "ASML", name: "ASML Holding N.V." },
    StockEntry { symbol: "TSM", name: "Taiwan Semiconductor Manufacturing Company Limited" },
    StockEntry { symbol: "SONY", name: "Sony Group Corporation" },
    StockEntry { symbol: "NVO", name: "Novo Nordisk A/S" },
    StockEntry { symbol: "PLTR", name: "Palantir Technologies Inc." },
    StockEntry { symbol: "UBER", name: "Uber Technologies, Inc." },
    StockEntry { symbol: "PYPL", name: "PayPal Holdings, Inc." },
    StockEntry { symbol: "COIN", name: "Coinbase Global, Inc." },
    StockEntry { symbol: "PANW", name: "Palo Alto Networks, Inc." },
    StockEntry { symbol: "CRWD", name: "CrowdStrike Holdings, Inc." },
    StockEntry { symbol: "NOW", name: "ServiceNow, Inc." },
    StockEntry { symbol: "MDT", name: "Medtronic plc" },
    StockEntry { symbol: "GILD", name: "Gilead Sciences, Inc." },
    StockEntry { symbol: "AMGN", name: "Amgen Inc." },
    StockEntry { symbol: "LIN", name: "Linde plc" },
    StockEntry { symbol: "NEE", name: "NextEra Energy, Inc." },
    StockEntry { symbol: "DUK", name: "Duke Energy Corporation" },
    StockEntry { symbol: "SO", name: "The Southern Company" },
    StockEntry { symbol: "COP", name: "ConocoPhillips" },
    StockEntry { symbol: "SLB", name: "Schlumberger Limited" },
    StockEntry { symbol: "O", name: "Realty Income Corporation" },
    StockEntry { symbol: "MCD", name: "McDonald's Corporation" },
    StockEntry { symbol: "SBUX", name: "Starbucks Corporation" },
    StockEntry { symbol: "TGT", name: "Target Corporation" },
    StockEntry { symbol: "LOW", name: "Lowe's Companies, Inc." },
    StockEntry { symbol: "BKNG", name: "Booking Holdings Inc." },
    StockEntry { symbol: "MAR", name: "Marriott International, Inc." },
    StockEntry { symbol: "F", name: "Ford Motor Company" },
    StockEntry { symbol: "GM", name: "General Motors Company" },
    StockEntry { symbol: "DAL", name: "Delta Air Lines, Inc." },
    StockEntry { symbol: "UNP", name: "Union Pacific Corporation" },
    StockEntry { symbol: "FDX", name: "FedEx Corporation" },
    StockEntry { symbol: "SPY", name: "SPDR S&P 500 ETF Trust" },
    StockEntry { symbol: "QQQ", name: "Invesco QQQ Trust" },
    StockEntry { symbol: "VOO", name: "Vanguard S&P 500 ETF" },
    StockEntry { symbol: "VTI", name: "Vanguard Total Stock Market ETF" },
    StockEntry { symbol: "IWM", name: "iShares Russell 2000 ETF" },
    StockEntry { symbol: "GLD", name: "SPDR Gold Shares" },
    StockEntry { symbol: "SLV", name: "iShares Silver Trust" },
    StockEntry { symbol: "TLT", name: "iShares 20+ Year Treasury Bond ETF" },
    StockEntry { symbol: "AGG", name: "iShares Core U.S. Aggregate Bond ETF" },
    StockEntry { symbol: "EEM", name: "iShares MSCI Emerging Markets ETF" },
    StockEntry { symbol: "EFA", name: "iShares MSCI EAFE ETF" },
    StockEntry { symbol: "VEA", name: "Vanguard FTSE Developed Markets ETF" },
    StockEntry { symbol: "VWO", name: "Vanguard FTSE Emerging Markets ETF" },
    StockEntry { symbol: "VUG", name: "Vanguard Growth ETF" },
    StockEntry { symbol: "VTV", name: "Vanguard Value ETF" },
    StockEntry { symbol: "VIG", name: "Vanguard Dividend Appreciation ETF" },
    StockEntry { symbol: "SCHD", name: "Schwab U.S. Dividend Equity ETF" },
    StockEntry { symbol: "DIA", name: "SPDR Dow Jones Industrial Average ETF Trust" },
    StockEntry { symbol: "XLK", name: "Technology Select Sector SPDR Fund" },
    StockEntry { symbol: "XLF", name: "Financial Select Sector SPDR Fund" },
    StockEntry { symbol: "XLV", name: "Health Care Select Sector SPDR Fund" },
    StockEntry { symbol: "XLE", name: "Energy Select Sector SPDR Fund" },
    StockEntry { symbol: "XLY", name: "Consumer Discretionary Select Sector SPDR Fund" },
    StockEntry { symbol: "XLP", name: "Consumer Staples Select Sector SPDR Fund" },
    StockEntry { symbol: "ARKK", name: "ARK Innovation ETF" },
    StockEntry { symbol: "IBIT", name: "iShares Bitcoin Trust" },
];

/// Curated popular-first crypto catalog with CoinGecko ids, tickers and names.
pub static CRYPTO_CATALOG: &[CryptoEntry] = &[
    CryptoEntry { id: "bitcoin", symbol: "BTC", name: "Bitcoin" },
    CryptoEntry { id: "ethereum", symbol: "ETH", name: "Ethereum" },
    CryptoEntry { id: "solana", symbol: "SOL", name: "Solana" },
    CryptoEntry { id: "tether", symbol: "USDT", name: "Tether" },
    CryptoEntry { id: "ripple", symbol: "XRP", name: "XRP" },
    CryptoEntry { id: "binancecoin", symbol: "BNB", name: "BNB" },
    CryptoEntry { id: "usd-coin", symbol: "USDC", name: "USDC" },
    CryptoEntry { id: "cardano", symbol: "ADA", name: "Cardano" },
    CryptoEntry { id: "dogecoin", symbol: "DOGE", name: "Dogecoin" },
    CryptoEntry { id: "avalanche-2", symbol: "AVAX", name: "Avalanche" },
    CryptoEntry { id: "tron", symbol: "TRX", name: "TRON" },
    CryptoEntry { id: "polkadot", symbol: "DOT", name: "Polkadot" },
    CryptoEntry { id: "chainlink", symbol: "LINK", name: "Chainlink" },
    CryptoEntry { id: "the-open-network", symbol: "TON", name: "Toncoin" },
    CryptoEntry { id: "shiba-inu", symbol: "SHIB", name: "Shiba Inu" },
    CryptoEntry { id: "litecoin", symbol: "LTC", name: "Litecoin" },
    CryptoEntry { id: "bitcoin-cash", symbol: "BCH", name: "Bitcoin Cash" },
    CryptoEntry { id: "uniswap", symbol: "UNI", name: "Uniswap" },
    CryptoEntry { id: "stellar", symbol: "XLM", name: "Stellar" },
    CryptoEntry { id: "near", symbol: "NEAR", name: "NEAR Protocol" },
    CryptoEntry { id: "internet-computer", symbol: "ICP", name: "Internet Computer" },
    CryptoEntry { id: "aave", symbol: "AAVE", name: "Aave" },
    CryptoEntry { id: "ethereum-classic", symbol: "ETC", name: "Ethereum Classic" },
    CryptoEntry { id: "monero", symbol: "XMR", name: "Monero" },
    CryptoEntry { id: "cosmos", symbol: "ATOM", name: "Cosmos" },
    CryptoEntry { id: "filecoin", symbol: "FIL", name: "Filecoin" },
    CryptoEntry { id: "hedera-hashgraph", symbol: "HBAR", name: "Hedera" },
    CryptoEntry { id: "aptos", symbol: "APT", name: "Aptos" },
    CryptoEntry { id: "arbitrum", symbol: "ARB", name: "Arbitrum" },
    CryptoEntry { id: "optimism", symbol: "OP", name: "Optimism" },
    CryptoEntry { id: "sui", symbol: "SUI", name: "Sui" },
    CryptoEntry { id: "pepe", symbol: "PEPE", name: "Pepe" },
    CryptoEntry { id: "injective-protocol", symbol: "INJ", name: "Injective" },
    CryptoEntry { id: "kaspa", symbol: "KAS", name: "Kaspa" },
    CryptoEntry { id: "render-token", symbol: "RNDR", name: "Render" },
    CryptoEntry { id: "immutable-x", symbol: "IMX", name: "Immutable" },
    CryptoEntry { id: "maker", symbol: "MKR", name: "Maker" },
    CryptoEntry { id: "crypto-com-chain", symbol: "CRO", name: "Cronos" },
    CryptoEntry { id: "algorand", symbol: "ALGO", name: "Algorand" },
    CryptoEntry { id: "vechain", symbol: "VET", name: "VeChain" },
    CryptoEntry { id: "flow", symbol: "FLOW", name: "Flow" },
    CryptoEntry { id: "sandbox", symbol: "SAND", name: "The Sandbox" },
    CryptoEntry { id: "decentraland", symbol: "MANA", name: "Decentraland" },
    CryptoEntry { id: "axie-infinity", symbol: "AXS", name: "Axie Infinity" },
    CryptoEntry { id: "chiliz", symbol: "CHZ", name: "Chiliz" },
    CryptoEntry { id: "eos", symbol: "EOS", name: "EOS" },
    CryptoEntry { id: "tezos", symbol: "XTZ", name: "Tezos" },
    CryptoEntry { id: "theta-token", symbol: "THETA", name: "Theta Network" },
    CryptoEntry { id: "neo", symbol: "NEO", name: "NEO" },
    CryptoEntry { id: "iota", symbol: "IOTA", name: "IOTA" },
];

fn starts_with_ci(haystack: &str, needle: &str) -> bool {
    !needle.is_empty() && haystack.len() >= needle.len() && haystack.as_bytes()[..needle.len()].eq_ignore_ascii_case(needle.as_bytes())
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if !needle.is_ascii() || !haystack.is_ascii() || haystack.len() < needle.len() {
        return haystack.to_lowercase().contains(&needle.to_lowercase());
    }
    haystack.as_bytes().windows(needle.len()).any(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

fn stock_rank(entry: &StockEntry, query: &str) -> Option<u8> {
    if entry.symbol.eq_ignore_ascii_case(query) {
        Some(0)
    } else if starts_with_ci(entry.symbol, query) {
        Some(1)
    } else if starts_with_ci(entry.name, query) {
        Some(2)
    } else if contains_ci(entry.symbol, query) || contains_ci(entry.name, query) {
        Some(3)
    } else {
        None
    }
}

fn crypto_rank(entry: &CryptoEntry, query: &str) -> Option<u8> {
    if entry.id.eq_ignore_ascii_case(query) || entry.symbol.eq_ignore_ascii_case(query) {
        Some(0)
    } else if starts_with_ci(entry.id, query) || starts_with_ci(entry.symbol, query) {
        Some(1)
    } else if starts_with_ci(entry.name, query) {
        Some(2)
    } else if contains_ci(entry.id, query) || contains_ci(entry.symbol, query) || contains_ci(entry.name, query) {
        Some(3)
    } else {
        None
    }
}

/// Search the curated stock/ETF catalog.
///
/// The query is trimmed and matched case-insensitively against symbols and names. An empty or
/// whitespace-only query returns the whole catalog in curated order. Results are ranked by exact
/// symbol match, symbol prefix, name prefix and substring, preserving curated order within ties.
pub fn search_stocks(query: &str) -> Vec<&'static StockEntry> {
    let query = query.trim();
    if query.is_empty() {
        return STOCK_CATALOG.iter().collect();
    }
    let mut ranked: Vec<(u8, &'static StockEntry)> =
        STOCK_CATALOG.iter().filter_map(|entry| stock_rank(entry, query).map(|rank| (rank, entry))).collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, entry)| entry).collect()
}

/// Search the curated crypto catalog.
///
/// The query is trimmed and matched case-insensitively against CoinGecko ids, ticker symbols and
/// names. An empty or whitespace-only query returns the whole catalog in curated order. Results
/// are ranked by exact id/ticker match, id/ticker prefix, name prefix and substring, preserving
/// curated order within ties.
pub fn search_crypto(query: &str) -> Vec<&'static CryptoEntry> {
    let query = query.trim();
    if query.is_empty() {
        return CRYPTO_CATALOG.iter().collect();
    }
    let mut ranked: Vec<(u8, &'static CryptoEntry)> =
        CRYPTO_CATALOG.iter().filter_map(|entry| crypto_rank(entry, query).map(|rank| (rank, entry))).collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, entry)| entry).collect()
}

/// Look up a curated stock/ETF entry by symbol, case-insensitively.
pub fn stock_entry(symbol: &str) -> Option<&'static StockEntry> {
    let symbol = symbol.trim();
    if symbol.is_empty() {
        return None;
    }
    STOCK_CATALOG.iter().find(|entry| entry.symbol.eq_ignore_ascii_case(symbol))
}

/// Look up a curated crypto entry by CoinGecko id, ticker symbol or known ticker alias,
/// case-insensitively.
pub fn crypto_entry(id_or_symbol: &str) -> Option<&'static CryptoEntry> {
    let query = id_or_symbol.trim();
    if query.is_empty() {
        return None;
    }
    if let Some(entry) =
        CRYPTO_CATALOG.iter().find(|entry| entry.id.eq_ignore_ascii_case(query) || entry.symbol.eq_ignore_ascii_case(query))
    {
        return Some(entry);
    }
    let lower = query.to_ascii_lowercase();
    let canonical = crate::markets::canonical_crypto_id(&lower);
    CRYPTO_CATALOG.iter().find(|entry| entry.id == canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markets::{canonical_crypto_id, normalize_crypto_id, normalize_stock_symbol, validate_crypto_id, validate_stock_symbol};
    use crate::widgets::MarketsConfig;

    #[test]
    fn catalogs_are_broad_and_curated() {
        assert!((90..=120).contains(&STOCK_CATALOG.len()), "expected 90..=120 stocks/ETFs, got {}", STOCK_CATALOG.len());
        assert!((40..=60).contains(&CRYPTO_CATALOG.len()), "expected 40..=60 crypto assets, got {}", CRYPTO_CATALOG.len());
        for entry in STOCK_CATALOG {
            assert!(!entry.symbol.is_empty());
            assert!(!entry.name.is_empty());
            assert!(entry.symbol.is_ascii(), "stock symbol must be ASCII: {}", entry.symbol);
            assert!(entry.name.is_ascii(), "stock name must be ASCII: {}", entry.name);
        }
        for entry in CRYPTO_CATALOG {
            assert!(!entry.id.is_empty());
            assert!(!entry.symbol.is_empty());
            assert!(!entry.name.is_empty());
            assert!(entry.id.is_ascii(), "crypto id must be ASCII: {}", entry.id);
            assert!(entry.symbol.is_ascii(), "crypto symbol must be ASCII: {}", entry.symbol);
            assert!(entry.name.is_ascii(), "crypto name must be ASCII: {}", entry.name);
        }
    }

    #[test]
    fn defaults_are_present_in_catalog() {
        let config = MarketsConfig::default();
        for symbol in &config.stocks {
            assert!(stock_entry(symbol).is_some(), "missing default stock {symbol}");
        }
        for id in &config.crypto {
            assert_eq!(crypto_entry(id).map(|entry| entry.id), Some(id.as_str()), "missing default crypto {id}");
        }
        assert_eq!(stock_entry("aapl").map(|e| e.symbol), Some("AAPL"));
        assert_eq!(crypto_entry("btc").map(|e| e.id), Some("bitcoin"));
    }

    #[test]
    fn symbols_and_ids_are_unique_valid_and_normalization_compatible() {
        let mut symbols = std::collections::BTreeSet::new();
        for entry in STOCK_CATALOG {
            assert!(symbols.insert(entry.symbol), "duplicate stock symbol {}", entry.symbol);
            assert_eq!(normalize_stock_symbol(entry.symbol), Ok(entry.symbol.to_string()));
            assert_eq!(validate_stock_symbol(entry.symbol), Ok(entry.symbol));
        }
        let mut ids = std::collections::BTreeSet::new();
        let mut crypt_symbols = std::collections::BTreeSet::new();
        for entry in CRYPTO_CATALOG {
            assert!(ids.insert(entry.id), "duplicate crypto id {}", entry.id);
            assert!(crypt_symbols.insert(entry.symbol), "duplicate crypto symbol {}", entry.symbol);
            assert_eq!(normalize_crypto_id(entry.id), Ok(entry.id.to_string()));
            assert_eq!(validate_crypto_id(entry.id), Ok(entry.id));
        }
        for alias in ["btc", "eth", "sol", "bnb", "xrp", "ada", "doge", "dot", "avax", "link", "ltc", "usdt", "usdc"] {
            let id = canonical_crypto_id(alias);
            assert!(CRYPTO_CATALOG.iter().any(|entry| entry.id == id), "alias {alias} missing catalog id {id}");
        }
    }

    #[test]
    fn empty_query_returns_curated_order() {
        let stocks = search_stocks("   ");
        assert_eq!(stocks.len(), STOCK_CATALOG.len());
        assert!(stocks.iter().zip(STOCK_CATALOG).all(|(a, b)| std::ptr::eq(*a, b)));
        let crypto = search_crypto("");
        assert_eq!(crypto.len(), CRYPTO_CATALOG.len());
        assert!(crypto.iter().zip(CRYPTO_CATALOG).all(|(a, b)| std::ptr::eq(*a, b)));
        assert_eq!(stocks[0].symbol, "AAPL");
        assert_eq!(crypto[0].id, "bitcoin");
    }

    #[test]
    fn stock_search_matches_symbol_and_name_case_insensitively() {
        assert_eq!(search_stocks("  aapl ")[0].symbol, "AAPL");
        assert_eq!(search_stocks("apple")[0].symbol, "AAPL");
        assert!(search_stocks("microsoft").iter().any(|entry| entry.symbol == "MSFT"));
        assert!(search_stocks("nvidia").iter().any(|entry| entry.symbol == "NVDA"));
        assert!(search_stocks("spdr").iter().any(|entry| entry.symbol == "SPY"));
        assert!(search_stocks("does-not-exist").is_empty());
    }

    #[test]
    fn stock_search_ranks_exact_then_symbol_prefix_then_name_prefix_then_substring() {
        // MSFT is curated before SO, and its name "Microsoft Corporation" contains "so".
        let results = search_stocks("so");
        assert_eq!(results[0].symbol, "SO", "exact symbol match ranks first");
        let sony = results.iter().position(|entry| entry.symbol == "SONY").expect("SONY prefix match");
        let msft = results.iter().position(|entry| entry.symbol == "MSFT").expect("Microsoft substring match");
        assert!(sony < msft, "symbol prefix must rank before substring despite curated order");
        assert!(results.iter().all(|entry| entry.symbol == "SO"
            || entry.symbol.starts_with("SO")
            || entry.name.to_ascii_lowercase().contains("so")
            || entry.symbol.to_ascii_lowercase().contains("so")));

        let results = search_stocks("vis");
        assert_eq!(results[0].symbol, "V");
        assert_eq!(search_stocks("V"), search_stocks("v"));
    }

    #[test]
    fn crypto_search_matches_id_ticker_and_name_and_aliases() {
        assert_eq!(search_crypto("bitcoin")[0].id, "bitcoin");
        assert_eq!(search_crypto("  BTC ")[0].id, "bitcoin");
        assert_eq!(search_crypto("eth")[0].id, "ethereum");
        assert_eq!(search_crypto("xrp")[0].id, "ripple");
        assert_eq!(search_crypto("avax")[0].id, "avalanche-2");
        assert_eq!(search_crypto("ethereum")[0].id, "ethereum");
        assert!(search_crypto("solana").iter().any(|entry| entry.id == "solana"));
        assert!(search_crypto("coin").iter().any(|entry| entry.id == "bitcoin"));
        assert!(search_crypto("not-a-real-coin").is_empty());
    }

    #[test]
    fn lookup_helpers_are_case_insensitive() {
        assert_eq!(stock_entry("nvda").map(|entry| entry.name), Some("NVIDIA Corporation"));
        assert!(stock_entry("NOPE").is_none());
        assert_eq!(crypto_entry("Solana").map(|entry| entry.id), Some("solana"));
        assert_eq!(crypto_entry("ETH").map(|entry| entry.id), Some("ethereum"));
        assert!(crypto_entry("nope").is_none());
    }
}
