// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Text pricing summary in USD per million tokens. Cache write pricing is the
/// lowest published lifetime when a provider charges different cache TTLs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cost {
    pub input: Option<f64>,
    pub output: Option<f64>,
    pub cache_read: Option<f64>,
    pub cache_write: Option<f64>,
}

pub(crate) fn deserialize_cost<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Cost, D::Error> {
    let value = Value::deserialize(deserializer)?;
    parse_cost(&value).map_err(serde::de::Error::custom)
}

fn parse_cost(value: &Value) -> Result<Cost, String> {
    let cost = value.as_object().ok_or("cost must be an object")?;
    let mut parsed = Cost::default();
    let Some(text) = cost.get("text") else {
        return Ok(parsed);
    };
    let text = text.as_object().ok_or("cost.text must be an object")?;
    if let Some(input) = text.get("input") {
        parse_input(input, &mut parsed)?;
    }
    if let Some(output) = text.get("output") {
        let output = output
            .as_object()
            .ok_or("cost.text.output must be an object")?;
        if let Some(price) = output.get("price") {
            parsed.output = Some(parse_price(price, "cost.text.output.price")?);
        }
    }
    Ok(parsed)
}

fn parse_input(value: &Value, cost: &mut Cost) -> Result<(), String> {
    let input = value
        .as_object()
        .ok_or("cost.text.input must be an object")?;
    if let Some(price) = input.get("price") {
        cost.input = Some(parse_price(price, "cost.text.input.price")?);
    }
    let Some(cache) = input.get("cache") else {
        return Ok(());
    };
    let cache = cache
        .as_object()
        .ok_or("cost.text.input.cache must be an object")?;
    if let Some(read) = cache.get("read") {
        cost.cache_read = Some(parse_price(read, "cost.text.input.cache.read")?);
    }
    if let Some(write) = cache.get("write") {
        cost.cache_write = Some(parse_cache_write(write)?);
    }
    Ok(())
}

fn parse_cache_write(value: &Value) -> Result<f64, String> {
    if let Some(price) = value.as_f64() {
        return parse_price_value(price, "cost.text.input.cache.write");
    }
    let entries = value
        .as_object()
        .ok_or("cost.text.input.cache.write must be a number or object")?;
    let mut lowest: Option<f64> = None;
    for (lifetime, price) in entries {
        let field = format!("cost.text.input.cache.write.{lifetime}");
        let price = parse_price(price, &field)?;
        lowest = Some(lowest.map_or(price, |current| current.min(price)));
    }
    lowest.ok_or_else(|| "cost.text.input.cache.write must not be empty".into())
}

fn parse_price(value: &Value, field: &str) -> Result<f64, String> {
    let price = value
        .as_f64()
        .ok_or_else(|| format!("{field} must be a number"))?;
    parse_price_value(price, field)
}

fn parse_price_value(price: f64, field: &str) -> Result<f64, String> {
    if !price.is_finite() || price < 0.0 {
        return Err(format!("{field} must be a non-negative finite number"));
    }
    Ok(price)
}
