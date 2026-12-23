//! Units and currencies, and reading what is asked in words: `20 dolar kaç tl`, `5 mil km`, `100 f c`.

use crate::calc::{self, Marks};
use crate::i18n;
use crate::rates::{LIRA, Rates};
use crate::search::fold;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Money,
    Length,
    Weight,
    Temperature,
    Area,
    Volume,
    Speed,
    /// Counted by 1024, like Windows does.
    Data,
}

pub const KINDS: [Kind; 8] = [Kind::Money, Kind::Length, Kind::Weight, Kind::Temperature, Kind::Area, Kind::Volume, Kind::Speed, Kind::Data];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Money => i18n::t("units.kind.money"),
            Kind::Length => i18n::t("units.kind.length"),
            Kind::Weight => i18n::t("units.kind.weight"),
            Kind::Temperature => i18n::t("units.kind.temperature"),
            Kind::Area => i18n::t("units.kind.area"),
            Kind::Volume => i18n::t("units.kind.volume"),
            Kind::Speed => i18n::t("units.kind.speed"),
            Kind::Data => i18n::t("units.kind.data"),
        }
    }

    pub fn units(self) -> impl Iterator<Item = &'static Unit> {
        UNITS.iter().filter(move |u| u.kind == self)
    }

    /// The two shown first.
    pub fn usual(self) -> [&'static Unit; 2] {
        let [a, b] = match self {
            Kind::Money => ["USD", LIRA],
            Kind::Length => ["mi", "km"],
            Kind::Weight => ["lb", "kg"],
            Kind::Temperature => ["°F", "°C"],
            Kind::Area => ["da", "m²"],
            Kind::Volume => ["gal", "L"],
            Kind::Speed => ["mph", "km/h"],
            Kind::Data => ["GB", "MB"],
        };
        [a, b].map(|sign| self.units().find(|u| u.sign == sign).unwrap_or(&UNITS[0]))
    }
}

#[derive(Debug)]
pub struct Unit {
    pub kind: Kind,
    key: &'static str,
    /// As written after a number; for a currency its code.
    pub sign: &'static str,
    /// What it is called, `fold`ed.
    words: &'static [&'static str],
    /// How much of the base of its kind one is. That of a currency comes from the rates.
    factor: f64,
    /// Added before that: temperatures do not begin at the same point.
    zero: f64,
}

impl PartialEq for Unit {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Unit {
    pub fn name(&self) -> &'static str {
        i18n::t(self.key)
    }

    fn factor(&self, rates: Option<&Rates>) -> Option<f64> {
        if self.kind == Kind::Money { rates?.of(self.sign) } else { Some(self.factor) }
    }
}

const UNITS: &[Unit] = &[
    Unit { kind: Kind::Length, key: "units.millimetre", sign: "mm", words: &["mm", "milimetre", "millimeter", "millimetre"], factor: 0.001, zero: 0.0 },
    Unit { kind: Kind::Length, key: "units.centimetre", sign: "cm", words: &["cm", "santim", "santimetre", "centimeter", "centimetre"], factor: 0.01, zero: 0.0 },
    Unit { kind: Kind::Length, key: "units.metre", sign: "m", words: &["m", "mt", "metre", "meter"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Length, key: "units.kilometre", sign: "km", words: &["km", "kilometre", "kilometer"], factor: 1000.0, zero: 0.0 },
    Unit { kind: Kind::Length, key: "units.nch", sign: "in", words: &["in", "inc", "inch", "\"", "inches"], factor: 0.0254, zero: 0.0 },
    Unit { kind: Kind::Length, key: "units.foot", sign: "ft", words: &["ft", "feet", "foot", "fit"], factor: 0.3048, zero: 0.0 },
    Unit { kind: Kind::Length, key: "units.yard", sign: "yd", words: &["yd", "yard", "yarda"], factor: 0.9144, zero: 0.0 },
    Unit { kind: Kind::Length, key: "units.mile", sign: "mi", words: &["mi", "mil", "mile"], factor: 1609.344, zero: 0.0 },
    Unit { kind: Kind::Length, key: "units.nautical_mile", sign: "nmi", words: &["nmi", "deniz mili", "nautical mile"], factor: 1852.0, zero: 0.0 },
    Unit { kind: Kind::Weight, key: "units.milligram", sign: "mg", words: &["mg", "miligram", "milligram"], factor: 0.000001, zero: 0.0 },
    Unit { kind: Kind::Weight, key: "units.gram", sign: "g", words: &["g", "gr", "gram"], factor: 0.001, zero: 0.0 },
    Unit { kind: Kind::Weight, key: "units.kilogram", sign: "kg", words: &["kg", "kilo", "kilogram"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Weight, key: "units.tonne", sign: "t", words: &["t", "ton", "tonne"], factor: 1000.0, zero: 0.0 },
    Unit { kind: Kind::Weight, key: "units.ounce", sign: "oz", words: &["oz", "ons", "ounce"], factor: 0.028349523125, zero: 0.0 },
    Unit { kind: Kind::Weight, key: "units.pound", sign: "lb", words: &["lb", "lbs", "libre", "pound", "paund"], factor: 0.45359237, zero: 0.0 },
    Unit { kind: Kind::Temperature, key: "units.celsius", sign: "°C", words: &["c", "°c", "derece", "santigrat", "celsius"], factor: 1.0, zero: 273.15 },
    Unit { kind: Kind::Temperature, key: "units.fahrenheit", sign: "°F", words: &["f", "°f", "fahrenhayt", "fahrenheit"], factor: 5.0 / 9.0, zero: 459.67 },
    Unit { kind: Kind::Temperature, key: "units.kelvin", sign: "K", words: &["k", "kelvin"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Area, key: "units.square_centimetre", sign: "cm²", words: &["cm2", "cm²", "santimetrekare", "santimetre kare", "square centimeter", "square centimetre"], factor: 0.0001, zero: 0.0 },
    Unit { kind: Kind::Area, key: "units.square_metre", sign: "m²", words: &["m2", "m²", "metrekare", "metre kare", "square meter", "square metre"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Area, key: "units.square_kilometre", sign: "km²", words: &["km2", "km²", "kilometrekare", "kilometre kare", "square kilometer", "square kilometre"], factor: 1000000.0, zero: 0.0 },
    Unit { kind: Kind::Area, key: "units.decare", sign: "da", words: &["da", "donum", "dekar", "decare"], factor: 1000.0, zero: 0.0 },
    Unit { kind: Kind::Area, key: "units.hectare", sign: "ha", words: &["ha", "hektar", "hectare"], factor: 10000.0, zero: 0.0 },
    Unit { kind: Kind::Area, key: "units.square_foot", sign: "ft²", words: &["ft2", "ft²", "fitkare", "fit kare", "square foot", "square feet"], factor: 0.09290304, zero: 0.0 },
    Unit { kind: Kind::Area, key: "units.acre", sign: "ac", words: &["ac", "acre", "akr"], factor: 4046.8564224, zero: 0.0 },
    Unit { kind: Kind::Volume, key: "units.millilitre", sign: "mL", words: &["ml", "cc", "cm3", "cm³", "mililitre", "milliliter", "millilitre"], factor: 0.001, zero: 0.0 },
    Unit { kind: Kind::Volume, key: "units.litre", sign: "L", words: &["l", "lt", "litre", "liter"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Volume, key: "units.cubic_metre", sign: "m³", words: &["m3", "m³", "metrekup", "metre kup", "cubic meter", "cubic metre"], factor: 1000.0, zero: 0.0 },
    Unit { kind: Kind::Volume, key: "units.fluid_ounce_us", sign: "fl oz", words: &["fl oz", "floz", "ons", "oz", "ounce", "sivi ons", "fluid ounce"], factor: 0.0295735295625, zero: 0.0 },
    Unit { kind: Kind::Volume, key: "units.cup_us", sign: "cup", words: &["cup"], factor: 0.2365882365, zero: 0.0 },
    Unit { kind: Kind::Volume, key: "units.pint_us", sign: "pt", words: &["pt", "pint"], factor: 0.473176473, zero: 0.0 },
    Unit { kind: Kind::Volume, key: "units.gallon_us", sign: "gal", words: &["gal", "galon", "gallon"], factor: 3.785411784, zero: 0.0 },
    Unit { kind: Kind::Speed, key: "units.kilometre_per_hour", sign: "km/h", words: &["km/h", "kmh", "kph", "km/sa", "km/saat"], factor: 1.0 / 3.6, zero: 0.0 },
    Unit { kind: Kind::Speed, key: "units.metre_per_second", sign: "m/s", words: &["m/s", "m/sn", "metre/saniye"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Speed, key: "units.mile_per_hour", sign: "mph", words: &["mph", "mil/sa", "mil/saat"], factor: 0.44704, zero: 0.0 },
    Unit { kind: Kind::Speed, key: "units.knot", sign: "kn", words: &["kn", "knot", "kts"], factor: 1852.0 / 3600.0, zero: 0.0 },
    Unit { kind: Kind::Data, key: "units.byte", sign: "B", words: &["b", "byte", "bayt"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Data, key: "units.kilobyte", sign: "KB", words: &["kb", "kilobayt", "kilobyte"], factor: 1024.0, zero: 0.0 },
    Unit { kind: Kind::Data, key: "units.megabyte", sign: "MB", words: &["mb", "megabayt", "megabyte"], factor: 1048576.0, zero: 0.0 },
    Unit { kind: Kind::Data, key: "units.gigabyte", sign: "GB", words: &["gb", "gigabayt", "gigabyte"], factor: 1073741824.0, zero: 0.0 },
    Unit { kind: Kind::Data, key: "units.terabyte", sign: "TB", words: &["tb", "terabayt", "terabyte"], factor: 1099511627776.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.turkish_lira", sign: "TL", words: &["tl", "try", "lira", "₺", "turk lirasi", "turkish lira"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.us_dollar", sign: "USD", words: &["usd", "dolar", "dollar", "$", "abd dolari", "us dollar"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.euro", sign: "EUR", words: &["eur", "euro", "avro", "€"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.british_pound", sign: "GBP", words: &["gbp", "sterlin", "sterling", "pound", "paund", "£", "ingiliz sterlini"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.swiss_franc", sign: "CHF", words: &["chf", "frank", "franc", "isvicre frangi", "swiss franc"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.japanese_yen", sign: "JPY", words: &["jpy", "yen", "¥", "japon yeni"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.canadian_dollar", sign: "CAD", words: &["cad", "kanada dolari", "canadian dollar"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.australian_dollar", sign: "AUD", words: &["aud", "avustralya dolari", "australian dollar"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.swedish_krona", sign: "SEK", words: &["sek", "isvec kronu", "swedish krona"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.norwegian_krone", sign: "NOK", words: &["nok", "norvec kronu", "norwegian krone"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.danish_krone", sign: "DKK", words: &["dkk", "danimarka kronu", "danish krone"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.russian_ruble", sign: "RUB", words: &["rub", "ruble", "₽"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.chinese_yuan", sign: "CNY", words: &["cny", "yuan", "rmb"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.south_korean_won", sign: "KRW", words: &["krw", "won", "₩"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.saudi_riyal", sign: "SAR", words: &["sar", "riyal", "suudi riyali", "saudi riyal"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.uae_dirham", sign: "AED", words: &["aed", "dirhem", "dirham"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.qatari_riyal", sign: "QAR", words: &["qar", "katar riyali", "qatari riyal"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.kuwaiti_dinar", sign: "KWD", words: &["kwd", "kuveyt dinari", "kuwaiti dinar"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.azerbaijani_manat", sign: "AZN", words: &["azn", "manat"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.kazakhstani_tenge", sign: "KZT", words: &["kzt", "tenge"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.romanian_leu", sign: "RON", words: &["ron", "ley", "leu"], factor: 1.0, zero: 0.0 },
    Unit { kind: Kind::Money, key: "units.pakistani_rupee", sign: "PKR", words: &["pkr", "pakistan rupisi", "pakistani rupee"], factor: 1.0, zero: 0.0 },
];

/// None without a rate for a currency.
pub fn convert(v: f64, from: &Unit, to: &Unit, rates: Option<&Rates>) -> Option<f64> {
    if from.kind != to.kind {
        return None;
    }
    let base = (v + from.zero) * from.factor(rates)?;
    Some(base / to.factor(rates)? - to.zero).filter(|v| v.is_finite())
}

/// A number as it is shown, and as it goes to the clipboard. Rounded to what makes sense for the unit.
pub fn written(v: f64, unit: &Unit, marks: Marks) -> (String, String) {
    let digits = |n: usize| format!("{v:.n$e}").parse().unwrap_or(v);
    let plain = if unit.kind == Kind::Money && v.abs() >= 0.995 {
        format!("{v:.2}").replace('.', &marks.decimal.to_string())
    } else if unit.kind == Kind::Money {
        calc::write(digits(3), marks)
    } else if v.abs() < 1e15 && (v - v.round()).abs() <= v.abs() * 1e-12 {
        calc::write(v.round(), marks)
    } else {
        // Subtracting the starting points of temperatures leaves dust behind.
        calc::write(if unit.kind == Kind::Temperature { (v * 1e6).round() / 1e6 } else { digits(7) }, marks)
    };
    (calc::grouped(&plain, marks), plain)
}

/// What was asked for.
#[derive(PartialEq, Debug)]
pub struct Asked {
    pub amount: f64,
    pub from: &'static Unit,
    pub to: &'static Unit,
}

/// Longer texts are not questions of this kind.
const LONGEST: usize = 60;
/// Say nothing about the units.
const FILL: [&str; 24] = ["to", "in", "into", "as", "is", "are", "the", "of", "=", "-", "->", ">", "→", "eder", "yapar", "olur", "cevir", "convert", "ye", "ya", "how", "many", "much", "ne"];
/// Ask for the price of something even without an amount.
const ASK: [&str; 5] = ["kac", "kadar", "kur", "kuru", "rate"];
/// Endings a name can have.
const ENDS: [&str; 15] = ["leri", "lari", "ler", "lar", "yi", "ye", "ya", "yu", "si", "es", "s", "i", "e", "a", "u"];

/// None if the text does not ask for a conversion.
pub fn read(text: &str, marks: Marks) -> Option<Asked> {
    let text = text.trim();
    if text.chars().count() > LONGEST {
        return None;
    }
    let text = fold(text).replace('?', " ");
    // "tl'ye", "km’den"
    let text = text.split_whitespace().map(|w| w.split(['\'', '’']).next().unwrap_or(w)).collect::<Vec<_>>().join(" ");
    let digit = |c: char| c.is_ascii_digit();
    let Some(at) = text.find(digit).filter(|at| text[..*at].chars().next_back().is_none_or(|c| !c.is_alphabetic())) else {
        let words: Vec<&str> = text.split(' ').collect();
        let asks = words.iter().any(|w| ASK.contains(w));
        let (from, to) = pair(&words).or_else(|| lone(&words).filter(|_| asks))?;
        // Without an amount only a price makes sense.
        return (from.kind == Kind::Money && words.len() > 1).then_some(Asked { amount: 1.0, from, to });
    };
    let (before, rest) = text.split_at(at);
    let end = rest.find(|c: char| !digit(c) && c != '.' && c != ',').unwrap_or(rest.len());
    let (number, after) = rest.split_at(end);
    let (before, less) = before.trim_end().strip_suffix(['-', '\u{2212}']).map_or((before, false), |b| (b, true));
    let mut amount = calc::number(number, marks)? * if less { -1.0 } else { 1.0 };
    let mut after: Vec<&str> = after.split_whitespace().collect();
    let times = match after.first() {
        Some(&("bin" | "thousand")) => 1e3,
        Some(&("milyon" | "million")) => 1e6,
        Some(&("milyar" | "billion")) => 1e9,
        _ => 1.0,
    };
    if times > 1.0 {
        amount *= times;
        after.remove(0);
    }
    let before: Vec<&str> = before.split_whitespace().collect();
    // "kaç tl 20 dolar" asks first; in "$20 tl" the sign comes first.
    let asks = before.iter().any(|w| ASK.contains(w) || *w == "many" || *w == "much");
    let (from, to) = if before.is_empty() {
        pair(&after).or_else(|| lone(&after))?
    } else if after.is_empty() {
        lone(&before)?
    } else {
        let (a, b) = if asks { (&after, &before) } else { (&before, &after) };
        match (called(a), called(b)) {
            (from, to) if !from.is_empty() && !to.is_empty() => alike(&from, &to)?,
            // "convert 5 mi to km"
            _ if bare(&before).is_empty() => pair(&after).or_else(|| lone(&after))?,
            _ => return None,
        }
    };
    Some(Asked { amount, from, to })
}

fn bare<'a>(words: &[&'a str]) -> Vec<&'a str> {
    words.iter().filter(|w| !FILL.contains(w) && !ASK.contains(w)).copied().collect()
}

/// Two units one after the other.
fn pair(words: &[&str]) -> Option<(&'static Unit, &'static Unit)> {
    (1..words.len()).find_map(|i| alike(&called(&words[..i]), &called(&words[i..])))
}

/// One currency: its price in liras, that of the lira in dollars.
fn lone(words: &[&str]) -> Option<(&'static Unit, &'static Unit)> {
    let from = called(words).into_iter().find(|u| u.kind == Kind::Money)?;
    let [dollar, lira] = Kind::Money.usual();
    Some((from, if from == lira { dollar } else { lira }))
}

/// The first two that can be converted: a pound is a weight or a currency.
fn alike(a: &[&'static Unit], b: &[&'static Unit]) -> Option<(&'static Unit, &'static Unit)> {
    a.iter().find_map(|a| b.iter().find(|b| a.kind == b.kind && a != *b).map(|b| (*a, *b)))
}

/// Units of this name.
fn called(words: &[&str]) -> Vec<&'static Unit> {
    // First as it is: "in" is an inch too.
    let found = named(&words.join(" "));
    if found.is_empty() { named(&bare(words).join(" ")) } else { found }
}

fn named(name: &str) -> Vec<&'static Unit> {
    let of = |name: &str| UNITS.iter().filter(|u| u.words.contains(&name)).collect::<Vec<_>>();
    let found = of(name);
    if !found.is_empty() {
        return found;
    }
    ENDS.iter().filter_map(|e| name.strip_suffix(e)).filter(|n| n.chars().count() >= 3).map(of).find(|f| !f.is_empty()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::COMMA;

    fn asked(text: &str) -> Option<(f64, &'static str, &'static str)> {
        read(text, COMMA).map(|a| (a.amount, a.from.sign, a.to.sign))
    }

    #[test]
    fn questions_are_understood_in_both_languages() {
        for (text, amount, from, to) in [
            ("20 dolar kaç tl", 20.0, "USD", "TL"), ("5 mil km", 5.0, "mi", "km"), ("100 f c", 100.0, "°F", "°C"), ("20 USD to EUR", 20.0, "USD", "EUR"),
            ("20$", 20.0, "USD", "TL"), ("$20 tl", 20.0, "USD", "TL"), ("1.250,5 euro kaç dolar eder?", 1250.5, "EUR", "USD"), ("100 TL", 100.0, "TL", "USD"),
            ("20 doları TL'ye çevir", 20.0, "USD", "TL"), ("kaç tl 20 euro", 20.0, "EUR", "TL"), ("dolar kaç tl", 1.0, "USD", "TL"), ("euro kuru", 1.0, "EUR", "TL"),
            ("5km mi", 5.0, "km", "mi"), ("5 cm in", 5.0, "cm", "in"), ("5 in in cm", 5.0, "in", "cm"), ("5 cm in m", 5.0, "cm", "m"), ("-5 c f", -5.0, "°C", "°F"),
            ("10 pound kg", 10.0, "lb", "kg"), ("10 pound tl", 10.0, "GBP", "TL"), ("10 pounds", 10.0, "GBP", "TL"), ("2 bin dolar tl", 2000.0, "USD", "TL"), ("1,5 milyon tl dolar", 1.5e6, "TL", "USD"),
            ("3 dönüm m2", 3.0, "da", "m²"), ("120 metre kare fit kare", 120.0, "m²", "ft²"), ("10 deniz mili km", 10.0, "nmi", "km"), ("8 ons ml", 8.0, "fl oz", "mL"), ("8 ons gram", 8.0, "oz", "g"),
            ("90 km/sa mph", 90.0, "km/h", "mph"), ("2 TB GB", 2.0, "TB", "GB"), ("30 derece f", 30.0, "°C", "°F"), ("convert 5 miles to km", 5.0, "mi", "km"), ("5 İnç kaç santim", 5.0, "in", "cm"),
            ("how many tl is 20 dollars", 20.0, "USD", "TL"), ("50 kanada doları tl", 50.0, "CAD", "TL"),
        ] {
            assert_eq!(asked(text), Some((amount, from, to)), "{text}");
        }
    }

    #[test]
    fn other_searches_are_left_alone() {
        for text in ["", "euro", "dolar", "5", "5 km", "5 km kg", "20 mb", "c f", "m g", "euro truck simulator 2", "not 5 km mi listesi", "office 2024", "rapor 3 m", "7-zip", "mp3 cm", "5 km km", "gta 5 tl", "1.2.3 km m", "kaç", "20 kaç tl eder dolar euro"] {
            assert_eq!(asked(text), None, "{text}");
        }
    }

    #[test]
    fn values_are_right_and_come_back() {
        let to = |text: &str| {
            let a = read(text, COMMA).unwrap();
            written(convert(a.amount, a.from, a.to, Some(&Rates::sample())).unwrap(), a.to, COMMA).0
        };
        for (text, value) in [
            ("5 mil km", "8,04672"), ("100 f c", "37,777778"), ("-40 c f", "-40"), ("0 k c", "-273,15"), ("20 c f", "68"), ("1 tb kb", "1.073.741.824"), ("1 lb g", "453,59237"),
            ("20 dolar tl", "1.000,00"), ("55 dolar euro", "50,00"), ("1 tl dolar", "0,02"), ("100 jpy tl", "32,00"), ("100 tl jpy", "312,50"), ("1 ha dönüm", "10"), ("36 km/h m/s", "10"), ("1 galon litre", "3,7854118"), ("0 dolar tl", "0"),
        ] {
            assert_eq!(to(text), value, "{text}");
        }
        for kind in KINDS {
            assert!(kind.usual()[0] != kind.usual()[1] && kind.usual().iter().all(|u| u.kind == kind));
            for a in kind.units() {
                for b in kind.units() {
                    if let Some(v) = convert(12.5, a, b, Some(&Rates::sample())) {
                        assert!((convert(v, b, a, Some(&Rates::sample())).unwrap() - 12.5).abs() < 1e-9, "{} {}", a.sign, b.sign);
                    }
                }
            }
        }
        // Without rates there is no answer rather than a wrong one.
        let [dollar, lira] = Kind::Money.usual();
        assert_eq!((convert(1.0, dollar, lira, None), written(1.0, dollar, COMMA).1), (None, "1,00".into()));
    }

    #[test]
    fn names_exist_and_mean_one_unit_of_a_kind() {
        for (i, u) in UNITS.iter().enumerate() {
            assert!(u.name() != u.key && !u.words.is_empty(), "{}", u.key);
            for w in u.words {
                assert_eq!(fold(w), *w);
                assert!(UNITS[i + 1..].iter().all(|o| o.kind != u.kind || !o.words.contains(w)), "{w}");
            }
        }
    }
}
