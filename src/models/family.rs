//! Trip families: high-speed, regional, night, bus.

use serde::Serialize;

/// Colour family of a trip, shared by the map and the stats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    HighSpeed,
    Regional,
    Night,
    Bus,
}

pub fn family(mode: &str, train_type: Option<&str>) -> Family {
    if mode == "bus" {
        return Family::Bus;
    }
    let normalized = train_type.unwrap_or("").trim().to_lowercase();
    match normalized.as_str() {
        "tgv inoui" | "tgv" | "ouigo" | "eurostar" | "lyria" | "ice" | "thalys"
        | "frecciarossa" | "ave" | "railjet" => Family::HighSpeed,
        "nuit" | "train de nuit" | "nightjet" | "intercités de nuit" => Family::Night,
        _ => Family::Regional,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_follow_the_train_type() {
        assert_eq!(family("train", Some("TGV INOUI")), Family::HighSpeed);
        assert_eq!(family("train", Some("ouigo")), Family::HighSpeed);
        assert_eq!(family("train", Some(" Eurostar ")), Family::HighSpeed);
        assert_eq!(family("train", Some("Nuit")), Family::Night);
        assert_eq!(family("train", Some("TER")), Family::Regional);
        assert_eq!(family("train", Some("Intercités")), Family::Regional);
        assert_eq!(family("train", Some("Étranger")), Family::Regional);
        assert_eq!(family("train", None), Family::Regional);
        assert_eq!(family("bus", Some("FlixBus")), Family::Bus);
        assert_eq!(family("bus", None), Family::Bus);
    }
}
