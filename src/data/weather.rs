use crate::config::GeoResult;
use serde::Deserialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct WeatherData {
    pub temp_str: String,
    pub wmo_code: i32,
    pub is_day: i32,
    pub location: String,
    pub fetched_at: Instant,
}

#[derive(Default)]
pub struct WeatherCache {
    entries: HashMap<String, WeatherData>,
}

impl WeatherCache {
    pub fn cache_key(lat: &str, lon: &str, unit_idx: usize) -> String {
        let u = if unit_idx == 0 { "fahrenheit" } else { "celsius" };
        format!("{lat}_{lon}_{u}")
    }

    pub fn get(&self, lat: &str, lon: &str, unit_idx: usize) -> Option<&WeatherData> {
        self.entries.get(&Self::cache_key(lat, lon, unit_idx))
    }

    pub fn needs_refresh(&self, lat: &str, lon: &str, unit_idx: usize, interval_sec: u64) -> bool {
        match self.get(lat, lon, unit_idx) {
            Some(d) => d.fetched_at.elapsed() >= Duration::from_secs(interval_sec),
            None => true,
        }
    }

    pub fn insert(&mut self, lat: &str, lon: &str, unit_idx: usize, data: WeatherData) {
        self.entries
            .insert(Self::cache_key(lat, lon, unit_idx), data);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn signature(&self) -> String {
        let mut keys: Vec<&String> = self.entries.keys().collect();
        keys.sort();
        let mut out = String::new();
        for k in keys {
            if let Some(v) = self.entries.get(k) {
                out.push_str(k);
                out.push(':');
                out.push_str(&v.temp_str);
                out.push(':');
                out.push_str(&v.wmo_code.to_string());
                out.push('|');
            }
        }
        out
    }
}

pub fn weather_icon_filename(wmo_code: i32, is_day: i32) -> &'static str {
    match wmo_code {
        0 | 1 => {
            if is_day == 1 {
                "sunny.png"
            } else {
                "clear_night.png"
            }
        }
        2 => {
            if is_day == 1 {
                "partly_cloudy.png"
            } else {
                "cloudy_night.png"
            }
        }
        3 => "cloud.png",
        45 | 48 => "foggy.png",
        51 | 53 | 55 | 56 | 57 | 61 => "rainy_light.png",
        63 | 80 | 81 => "rainy.png",
        65 | 66 | 67 | 82 => "rainy_heavy.png",
        71 | 73 | 77 => "snowy.png",
        75 | 85 | 86 => "cloudy-snowing.png",
        95 | 96 | 99 => "thunderstorm.png",
        _ => {
            if is_day == 1 {
                "sunny.png"
            } else {
                "clear_night.png"
            }
        }
    }
}

pub fn weather_condition_text(wmo_code: i32) -> &'static str {
    match wmo_code {
        0 => "Clear Sky",
        1 => "Mainly Clear",
        2 => "Partly Cloudy",
        3 => "Overcast",
        45 | 48 => "Foggy",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing Drizzle",
        61 | 63 => "Rain",
        65 => "Heavy Rain",
        66 | 67 => "Freezing Rain",
        71 | 73 | 75 => "Snow",
        77 => "Snow Grains",
        80 | 81 | 82 => "Rain Showers",
        85 | 86 => "Snow Showers",
        95 | 96 | 99 => "Thunderstorm",
        _ => "Clear",
    }
}

#[derive(Deserialize)]
struct ForecastResponse {
    current: Option<ForecastCurrent>,
}

#[derive(Deserialize)]
struct ForecastCurrent {
    temperature_2m: Option<f64>,
    weather_code: Option<i32>,
    is_day: Option<i32>,
}

pub async fn fetch_forecast(
    client: &reqwest::Client,
    lat: &str,
    lon: &str,
    unit_idx: usize,
    location_name: &str,
) -> Result<WeatherData, String> {
    let unit = if unit_idx == 0 {
        "fahrenheit"
    } else {
        "celsius"
    };
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,weather_code,is_day&temperature_unit={unit}"
    );
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("weather request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("weather HTTP {}", resp.status()));
    }
    let parsed: ForecastResponse = resp
        .json()
        .await
        .map_err(|e| format!("weather JSON parse failed: {e}"))?;
    let cur = parsed.current.ok_or_else(|| "missing current weather".to_string())?;
    let temp_str = cur
        .temperature_2m
        .map(|t| format!("{}°", t.round() as i32))
        .unwrap_or_else(|| "--°".to_string());
    Ok(WeatherData {
        temp_str,
        wmo_code: cur.weather_code.unwrap_or(0),
        is_day: cur.is_day.unwrap_or(1),
        location: location_name.to_string(),
        fetched_at: Instant::now(),
    })
}

#[derive(Deserialize)]
struct GeoResponse {
    results: Option<Vec<GeoItem>>,
}

#[derive(Deserialize)]
struct GeoItem {
    name: Option<String>,
    admin1: Option<String>,
    country: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

pub async fn search_locations(
    client: &reqwest::Client,
    query: &str,
) -> Result<Vec<GeoResult>, String> {
    let resp = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[
            ("name", query),
            ("count", "10"),
            ("language", "en"),
            ("format", "json"),
        ])
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .map_err(|e| format!("geocoding request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("geocoding HTTP {}", resp.status()));
    }
    let parsed: GeoResponse = resp
        .json()
        .await
        .map_err(|e| format!("geocoding JSON parse failed: {e}"))?;
    let mut out = Vec::new();
    for item in parsed.results.unwrap_or_default() {
        let name = item.name.unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let mut parts = vec![name.clone()];
        if let Some(a) = item.admin1.filter(|s| !s.is_empty()) {
            parts.push(a);
        }
        if let Some(c) = item.country.filter(|s| !s.is_empty()) {
            parts.push(c);
        }
        let lat = item.latitude.map(|v| format!("{v:.5}")).unwrap_or_default();
        let lon = item.longitude.map(|v| format!("{v:.5}")).unwrap_or_default();
        out.push(GeoResult {
            name,
            display_label: parts.join(", "),
            lat,
            lon,
        });
    }
    Ok(out)
}
