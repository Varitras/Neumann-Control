//! The path table: which SSC paths exist, on which models, how they are shown, polled and
//! written. The paths are data in `paths.toml`, which this module loads and applies; the six EQ
//! leaves with their limits and filter types, and the group titles, are defined here.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use crate::settings::Language;
use crate::ssc::wire::SscPath;

const EMBEDDED_CATALOG: &str = include_str!("paths.toml");
const PRINTABLE_ASCII: std::ops::RangeInclusive<char> = ' '..='~';
/// Relative to the step size; absorbs binary rounding of decimal steps.
const STEP_TOLERANCE: f64 = 1e-9;
const KELVIN_OFFSET: f64 = 273.15;
/// The speakers count delay in samples at 48 kHz.
const SAMPLES_PER_MILLISECOND: f64 = 48.0;
/// Speed of sound in air at 20 °C.
const SPEED_OF_SOUND_METERS_PER_SECOND: f64 = 343.0;
const MILLISECONDS_PER_SECOND: f64 = 1000.0;
const SAMPLES_PER_METER: f64 =
    SAMPLES_PER_MILLISECOND * MILLISECONDS_PER_SECOND / SPEED_OF_SOUND_METERS_PER_SECOND;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Output,
    Output1,
    Output2,
    Input,
    Standby,
    Device,
    RearPanel,
    Metering,
    Eq,
}

impl Group {
    pub fn title(&self, language: Language) -> &'static str {
        let (german, english) = match self {
            Group::Output => ("Ausgang", "Output"),
            Group::Output1 => ("Ausgang A", "Output A"),
            Group::Output2 => ("Ausgang B", "Output B"),
            Group::Input => ("Eingang", "Input"),
            Group::Standby => ("Standby", "Standby"),
            Group::Device => ("Gerät", "Device"),
            Group::RearPanel => ("Rückseite", "Rear panel"),
            Group::Metering => ("Messung", "Metering"),
            Group::Eq => ("EQ", "EQ"),
        };
        match language {
            Language::German => german,
            Language::English => english,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Number,
    Switch,
    Select,
    Text,
    Display,
    Meter,
    Clip,
}

impl Kind {
    fn can_be_written(&self) -> bool {
        matches!(
            self,
            Kind::Number | Kind::Switch | Kind::Select | Kind::Text
        )
    }
}

/// `Once` marks identity values that are read when connecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Poll {
    Fast,
    Slow,
    Meter,
    Once,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelClass {
    All,
    Monitor,
    Subwoofer,
    Logo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conversion {
    KelvinToCelsius,
    SamplesToMilliseconds,
    /// The distance sound travels in the delay; chosen in the settings instead of milliseconds.
    SamplesToMeters,
}

impl Conversion {
    /// From the device's unit to the one shown.
    pub fn apply(&self, value: f64) -> f64 {
        match self {
            Conversion::KelvinToCelsius => value - KELVIN_OFFSET,
            Conversion::SamplesToMilliseconds => value / SAMPLES_PER_MILLISECOND,
            Conversion::SamplesToMeters => value / SAMPLES_PER_METER,
        }
    }

    /// From the unit shown back to the device's, for values the user types.
    pub fn invert(&self, value: f64) -> f64 {
        match self {
            Conversion::KelvinToCelsius => value + KELVIN_OFFSET,
            Conversion::SamplesToMilliseconds => value * SAMPLES_PER_MILLISECOND,
            Conversion::SamplesToMeters => value * SAMPLES_PER_METER,
        }
    }
}

/// Product lists behind the model classes; a monitor is any product that is not a subwoofer.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModelClasses {
    pub subwoofer: Vec<String>,
    pub logo: Vec<String>,
}

impl ModelClasses {
    pub fn is_subwoofer(&self, product: &str) -> bool {
        self.subwoofer.iter().any(|known| known == product)
    }

    pub fn contains(&self, class: ModelClass, product: &str) -> bool {
        match class {
            ModelClass::All => true,
            ModelClass::Monitor => !self.is_subwoofer(product),
            ModelClass::Subwoofer => self.is_subwoofer(product),
            ModelClass::Logo => self.logo.iter().any(|known| known == product),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ValueError {
    OutOfRange { min: f64, max: f64 },
    NotAnOption,
    NotAStep,
    TooLong(usize),
    NotPrintableAscii,
    WrongType,
}

impl fmt::Display for ValueError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValueError::OutOfRange { min, max } => write!(formatter, "value outside {min}..{max}"),
            ValueError::NotAnOption => formatter.write_str("value is not one of the options"),
            ValueError::NotAStep => formatter.write_str("value is not a whole number of steps"),
            ValueError::TooLong(limit) => write!(formatter, "text longer than {limit} characters"),
            ValueError::NotPrintableAscii => formatter.write_str("text is not printable ASCII"),
            ValueError::WrongType => formatter.write_str("value has the wrong type"),
        }
    }
}

impl std::error::Error for ValueError {}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: SscPath,
    label: String,
    label_en: String,
    pub group: Group,
    pub kind: Kind,
    pub poll: Poll,
    pub class: ModelClass,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    /// Upper bound on subwoofer models, where it differs from `max`.
    #[serde(default)]
    pub max_subwoofer: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub max_length: Option<usize>,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub writable_on: Vec<String>,
    #[serde(default)]
    pub conversion: Option<Conversion>,
    /// An EQ leaf: an array with one entry per band, written one band at a time (`null`
    /// elsewhere). Filled in from the `[[eq]]` table, never written in `[[entry]]`.
    #[serde(default)]
    pub bands: bool,
    /// A list value with one entry per name (`audio/out/mixer/levels`: input A, input B). It is
    /// written whole: whether `null` leaves an entry as it is was not measured for these paths.
    #[serde(default)]
    elements: Vec<String>,
    #[serde(default)]
    elements_en: Vec<String>,
    /// German and English names for the speaker's own words (`ANALOG ONLY`): the speakers
    /// answer in capitals. A word of such an entry without a name shows in normal writing.
    #[serde(default)]
    value_names: BTreeMap<String, [String; 2]>,
}

impl Entry {
    /// How the speaker's word `value` reads in `language`; none for an entry whose words show
    /// as they come (names, labels the user gave).
    pub fn value_name(&self, value: &str, language: Language) -> Option<String> {
        if self.value_names.is_empty() {
            return None;
        }
        let Some([german, english]) = self.value_names.get(value) else {
            return Some(normal_writing(value));
        };
        Some(match language {
            Language::German => german.clone(),
            Language::English => english.clone(),
        })
    }

    pub fn label(&self, language: Language) -> &str {
        match language {
            Language::German => &self.label,
            Language::English => &self.label_en,
        }
    }

    /// The names of a list value's entries; empty for a single value.
    pub fn element_labels(&self, language: Language) -> &[String] {
        match language {
            Language::German => &self.elements,
            Language::English => &self.elements_en,
        }
    }

    pub fn is_writable(&self, product: &str) -> bool {
        self.writable_on.iter().any(|known| known == product)
    }

    pub fn max_for(&self, product: &str, classes: &ModelClasses) -> Option<f64> {
        if classes.is_subwoofer(product) && self.max_subwoofer.is_some() {
            return self.max_subwoofer;
        }
        self.max
    }

    pub fn validate(
        &self,
        value: &Value,
        product: &str,
        classes: &ModelClasses,
    ) -> Result<(), ValueError> {
        if self.bands {
            return self.validate_bands(value, product, classes);
        }
        if !self.elements.is_empty() {
            return self.validate_elements(value, product, classes);
        }
        self.validate_one(value, product, classes)
    }

    /// Every entry given and valid, in a list of the catalog's length.
    fn validate_elements(
        &self,
        value: &Value,
        product: &str,
        classes: &ModelClasses,
    ) -> Result<(), ValueError> {
        let entries = value.as_array().ok_or(ValueError::WrongType)?;
        if entries.len() != self.elements.len() {
            return Err(ValueError::WrongType);
        }
        entries
            .iter()
            .try_for_each(|entry| self.validate_one(entry, product, classes))
    }

    /// At least one band given and every given band valid; `null` leaves a band as it is.
    fn validate_bands(
        &self,
        value: &Value,
        product: &str,
        classes: &ModelClasses,
    ) -> Result<(), ValueError> {
        let bands = value.as_array().ok_or(ValueError::WrongType)?;
        let given: Vec<&Value> = bands.iter().filter(|band| !band.is_null()).collect();
        if given.is_empty() {
            return Err(ValueError::WrongType);
        }
        given
            .into_iter()
            .try_for_each(|band| self.validate_one(band, product, classes))
    }

    fn validate_one(
        &self,
        value: &Value,
        product: &str,
        classes: &ModelClasses,
    ) -> Result<(), ValueError> {
        match self.kind {
            Kind::Number => self.validate_number(value, self.max_for(product, classes)),
            Kind::Switch => value.as_bool().map(|_| ()).ok_or(ValueError::WrongType),
            Kind::Select => self.validate_option(value),
            Kind::Text => self.validate_text(value),
            Kind::Display | Kind::Meter | Kind::Clip => Err(ValueError::WrongType),
        }
    }

    fn validate_number(&self, value: &Value, max: Option<f64>) -> Result<(), ValueError> {
        let number = value
            .as_f64()
            .filter(|candidate| candidate.is_finite())
            .ok_or(ValueError::WrongType)?;
        let below = self.min.is_some_and(|min| number < min);
        let above = max.is_some_and(|max| number > max);
        if below || above {
            return Err(ValueError::OutOfRange {
                min: self.min.unwrap_or(f64::NEG_INFINITY),
                max: max.unwrap_or(f64::INFINITY),
            });
        }
        self.validate_step(number)
    }

    fn validate_step(&self, number: f64) -> Result<(), ValueError> {
        let Some(step) = self.step.filter(|step| *step > 0.0) else {
            return Ok(());
        };
        let steps = (number - self.min.unwrap_or(0.0)) / step;
        if (steps - steps.round()).abs() > STEP_TOLERANCE {
            return Err(ValueError::NotAStep);
        }
        Ok(())
    }

    fn validate_option(&self, value: &Value) -> Result<(), ValueError> {
        let text = value.as_str().ok_or(ValueError::WrongType)?;
        if self.options.iter().any(|option| option == text) {
            return Ok(());
        }
        Err(ValueError::NotAnOption)
    }

    fn validate_text(&self, value: &Value) -> Result<(), ValueError> {
        let text = value.as_str().ok_or(ValueError::WrongType)?;
        if !text
            .chars()
            .all(|character| PRINTABLE_ASCII.contains(&character))
        {
            return Err(ValueError::NotPrintableAscii);
        }
        match self.max_length {
            Some(limit) if text.len() > limit => Err(ValueError::TooLong(limit)),
            _ => Ok(()),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum CatalogError {
    Syntax(String),
    DuplicatePath(SscPath),
    Invalid { path: SscPath, reason: &'static str },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatalogError::Syntax(message) => write!(formatter, "catalog syntax: {message}"),
            CatalogError::DuplicatePath(path) => write!(formatter, "catalog lists {path} twice"),
            CatalogError::Invalid { path, reason } => write!(formatter, "catalog {path}: {reason}"),
        }
    }
}

impl std::error::Error for CatalogError {}

#[derive(Debug, Deserialize)]
struct CatalogFile {
    models: ModelClasses,
    entry: Vec<Entry>,
    #[serde(default)]
    eq: Vec<EqContainer>,
}

/// An EQ container (`audio/out/eq2`, the crossover `audio/out/eq1/in1`, ...). Its six leaves
/// become catalog entries; which models have it and may write it is data like any entry.
#[derive(Debug, Clone, Deserialize)]
pub struct EqContainer {
    #[serde(rename = "container")]
    pub path: SscPath,
    label: String,
    label_en: String,
    pub class: ModelClass,
    #[serde(default)]
    pub writable_on: Vec<String>,
    /// A crossover between the speaker's outputs: flattening it removes the split, so with
    /// **Protect crossovers** on it is not made flat or reset and takes no presets or import;
    /// without it these come with a warning.
    #[serde(default)]
    pub crossover: bool,
    /// The input whose signal alone passes this container (a crossover: "A" or "B"); `None`
    /// for a container every input passes.
    #[serde(default)]
    pub input: Option<String>,
}

impl EqContainer {
    pub fn label(&self, language: Language) -> &str {
        match language {
            Language::German => &self.label,
            Language::English => &self.label_en,
        }
    }

    fn leaves(&self) -> Vec<Entry> {
        EQ_LEAVES
            .iter()
            .map(|leaf| Entry {
                path: self.path.child(leaf.name),
                label: leaf.label.to_owned(),
                label_en: leaf.label_en.to_owned(),
                group: Group::Eq,
                kind: leaf.kind,
                poll: Poll::Slow,
                class: self.class,
                unit: leaf.unit.map(str::to_owned),
                min: leaf.min,
                max: leaf.max,
                max_subwoofer: None,
                step: None,
                max_length: None,
                options: leaf
                    .options
                    .iter()
                    .map(|option| (*option).to_owned())
                    .collect(),
                writable_on: self.writable_on.clone(),
                conversion: None,
                bands: true,
                elements: Vec::new(),
                elements_en: Vec::new(),
                value_names: BTreeMap::new(),
            })
            .collect()
    }
}

/// One of the six leaves every EQ container has. Measured on the KH 750: `gain` lifts every
/// frequency ("Pegel"), `boost` is the filter's height ("Anhebung").
struct EqLeaf {
    name: &'static str,
    label: &'static str,
    label_en: &'static str,
    kind: Kind,
    min: Option<f64>,
    max: Option<f64>,
    unit: Option<&'static str>,
    options: &'static [&'static str],
}

/// The names of the six leaves every EQ container has.
pub mod eq_leaf {
    pub const ENABLED: &str = "enabled";
    pub const GAIN: &str = "gain";
    pub const BOOST: &str = "boost";
    pub const FREQUENCY: &str = "frequency";
    pub const Q: &str = "q";
    pub const TYPE: &str = "type";
}

/// The range the devices accept for an EQ band's `frequency`.
pub const EQ_FREQUENCY_MIN_HZ: f64 = 10.0;
pub const EQ_FREQUENCY_MAX_HZ: f64 = 24000.0;
const EQ_GAIN_MIN_DB: f64 = -99.0;
const EQ_GAIN_MAX_DB: f64 = 24.0;
const EQ_Q_MIN: f64 = 0.1;
const EQ_Q_MAX: f64 = 16.0;

/// The leaves with their limits (osc/limits, the same on both models, 2026-10-19).
const EQ_LEAVES: [EqLeaf; 6] = [
    EqLeaf {
        name: eq_leaf::ENABLED,
        label: "Ein",
        label_en: "On",
        kind: Kind::Switch,
        min: None,
        max: None,
        unit: None,
        options: &[],
    },
    EqLeaf {
        name: eq_leaf::GAIN,
        label: "Pegel",
        label_en: "Level",
        kind: Kind::Number,
        min: Some(EQ_GAIN_MIN_DB),
        max: Some(EQ_GAIN_MAX_DB),
        unit: Some("dB"),
        options: &[],
    },
    EqLeaf {
        name: eq_leaf::BOOST,
        label: "Anhebung",
        label_en: "Boost",
        kind: Kind::Number,
        min: Some(EQ_GAIN_MIN_DB),
        max: Some(EQ_GAIN_MAX_DB),
        unit: Some("dB"),
        options: &[],
    },
    EqLeaf {
        name: eq_leaf::FREQUENCY,
        label: "Frequenz",
        label_en: "Frequency",
        kind: Kind::Number,
        min: Some(EQ_FREQUENCY_MIN_HZ),
        max: Some(EQ_FREQUENCY_MAX_HZ),
        unit: Some("Hz"),
        options: &[],
    },
    EqLeaf {
        name: eq_leaf::Q,
        label: "Güte (Q)",
        label_en: "Q",
        kind: Kind::Number,
        min: Some(EQ_Q_MIN),
        max: Some(EQ_Q_MAX),
        unit: None,
        options: &[],
    },
    EqLeaf {
        name: eq_leaf::TYPE,
        label: "Typ",
        label_en: "Type",
        kind: Kind::Select,
        min: None,
        max: None,
        unit: None,
        options: &EQ_TYPES,
    },
];

/// The filter types the devices list in osc/limits for `type`.
pub mod eq_type {
    pub const PARAMETRIC: &str = "PARAMETRIC";
    pub const LOSHELF: &str = "LOSHELF";
    pub const HISHELF: &str = "HISHELF";
    pub const LOWPASS: &str = "LOWPASS";
    pub const HIGHPASS: &str = "HIGHPASS";
    pub const BANDPASS: &str = "BANDPASS";
    pub const NOTCH: &str = "NOTCH";
    pub const ALLPASS: &str = "ALLPASS";
    pub const HI6DB: &str = "HI6DB";
    pub const LO6DB: &str = "LO6DB";
    pub const INVERSION: &str = "INVERSION";
}

pub const EQ_TYPES: [&str; 11] = [
    eq_type::PARAMETRIC,
    eq_type::LOSHELF,
    eq_type::HISHELF,
    eq_type::LOWPASS,
    eq_type::HIGHPASS,
    eq_type::BANDPASS,
    eq_type::NOTCH,
    eq_type::ALLPASS,
    eq_type::HI6DB,
    eq_type::LO6DB,
    eq_type::INVERSION,
];

#[derive(Debug)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub classes: ModelClasses,
    pub eq: Vec<EqContainer>,
}

impl Catalog {
    /// Panics only when the embedded file is invalid; a test pins that it is not.
    pub fn embedded() -> &'static Catalog {
        static EMBEDDED: OnceLock<Catalog> = OnceLock::new();
        EMBEDDED.get_or_init(|| Catalog::parse(EMBEDDED_CATALOG).expect("embedded paths.toml"))
    }

    pub fn parse(text: &str) -> Result<Catalog, CatalogError> {
        let mut file: CatalogFile =
            toml::from_str(text).map_err(|error| CatalogError::Syntax(error.to_string()))?;
        let eq_leaves: Vec<Entry> = file.eq.iter().flat_map(EqContainer::leaves).collect();
        file.entry.extend(eq_leaves);
        let mut seen = HashSet::new();
        for entry in &file.entry {
            if !seen.insert(entry.path.clone()) {
                return Err(CatalogError::DuplicatePath(entry.path.clone()));
            }
            check_entry(entry, &file.models)?;
        }
        Ok(Catalog {
            entries: file.entry,
            classes: file.models,
            eq: file.eq,
        })
    }

    pub fn eq_containers(&self, product: &str) -> Vec<&EqContainer> {
        self.eq
            .iter()
            .filter(|container| self.classes.contains(container.class, product))
            .collect()
    }

    pub fn entries_for(&self, product: &str) -> Vec<&Entry> {
        self.entries
            .iter()
            .filter(|entry| self.classes.contains(entry.class, product))
            .collect()
    }
}

fn check_entry(entry: &Entry, classes: &ModelClasses) -> Result<(), CatalogError> {
    let invalid = |reason| CatalogError::Invalid {
        path: entry.path.clone(),
        reason,
    };
    if !entry.kind.can_be_written() && !entry.writable_on.is_empty() {
        return Err(invalid("read-only kind lists writable models"));
    }
    let writable_outside_class = entry
        .writable_on
        .iter()
        .any(|product| !classes.contains(entry.class, product));
    if writable_outside_class {
        return Err(invalid("writable on a model outside its class"));
    }
    if entry.kind == Kind::Select && entry.options.is_empty() {
        return Err(invalid("select without options"));
    }
    if entry.kind == Kind::Text && entry.max_length.is_none() {
        return Err(invalid("text without max_length"));
    }
    let unnamed_option = !entry.value_names.is_empty()
        && (entry.options.iter()).any(|option| !entry.value_names.contains_key(option));
    if unnamed_option {
        return Err(invalid("an option without a name"));
    }
    if entry.elements.len() != entry.elements_en.len() {
        return Err(invalid("element names differ between the languages"));
    }
    let empty_range =
        |max: Option<f64>| matches!((entry.min, max), (Some(min), Some(max)) if min >= max);
    if empty_range(entry.max) || empty_range(entry.max_subwoofer) {
        return Err(invalid("min not below max"));
    }
    Ok(())
}

/// "DIGITAL INPUT" as "Digital input": the first letter capital, the rest small.
fn normal_writing(word: &str) -> String {
    let lower = word.to_lowercase();
    let mut characters = lower.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => String::new(),
    }
}
