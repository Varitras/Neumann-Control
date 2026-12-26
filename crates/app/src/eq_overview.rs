//! The speaker's EQ as one small curve, for the plain design's EQ button: the sum of the first
//! output's EQs, without the KH 750's crossovers, which differ per input. Worked out anew only when
//! a band changes: every strip asks for it in every frame.

use std::sync::Arc;

use neumann_control_core::catalog::{
    Catalog, EqContainer, EQ_FREQUENCY_MAX_HZ, EQ_FREQUENCY_MIN_HZ,
};
use neumann_control_core::ssc::wire::SscPath;
use serde_json::Value;

use crate::eq::{bands_of, output_key, Leaf};
use crate::eq_response::curve_db;
use crate::state::SpeakerState;

/// Enough for a curve about a hundred points wide.
const POINTS: usize = 64;

#[derive(Debug)]
pub struct EqOverview {
    /// What the curve was worked out from.
    leaves: Vec<(SscPath, Value)>,
    /// In dB, from the lowest to the highest EQ frequency in even steps of the ear's scale.
    pub curve: Vec<f64>,
}

/// The overview for what `speaker` holds now: `kept` itself while no band changed. None before the
/// speaker reported its bands, and for a model without EQ.
pub fn overview(
    kept: Option<Arc<EqOverview>>,
    speaker: &SpeakerState,
    catalog: &Catalog,
) -> Option<Arc<EqOverview>> {
    let paths = leaf_paths(speaker, catalog);
    let unchanged = |kept: &Arc<EqOverview>| {
        let before = kept.leaves.iter().map(|(path, value)| (path, value));
        held(&paths, speaker).eq(before)
    };
    if let Some(kept) = kept.filter(unchanged) {
        return Some(kept);
    }
    let leaves: Vec<(SscPath, Value)> = held(&paths, speaker)
        .map(|(path, value)| (path.clone(), value.clone()))
        .collect();
    let values = leaves.iter().cloned().collect();
    let frequencies = frequencies();
    let curves: Vec<Vec<f64>> = containers(speaker, catalog)
        .into_iter()
        .filter_map(|container| bands_of(&values, &container.path))
        .map(|bands| curve_db(&bands, &frequencies))
        .collect();
    if curves.is_empty() {
        return None;
    }
    let curve = (0..POINTS)
        .map(|point| curves.iter().map(|curve| curve[point]).sum())
        .collect();
    Some(Arc::new(EqOverview { leaves, curve }))
}

/// Those of `paths` the speaker has a value for, a write on its way counting.
fn held<'a>(
    paths: &'a [SscPath],
    speaker: &'a SpeakerState,
) -> impl Iterator<Item = (&'a SscPath, &'a Value)> {
    paths
        .iter()
        .filter_map(|path| Some((path, speaker.latest(path)?)))
}

/// The first output's EQs that every input passes.
fn containers<'a>(speaker: &SpeakerState, catalog: &'a Catalog) -> Vec<&'a EqContainer> {
    let all = catalog.eq_containers(speaker.product());
    let Some(first) = all.first().map(|container| output_key(container)) else {
        return Vec::new();
    };
    all.into_iter()
        .filter(|container| container.input.is_none() && output_key(container) == first)
        .collect()
}

fn leaf_paths(speaker: &SpeakerState, catalog: &Catalog) -> Vec<SscPath> {
    containers(speaker, catalog)
        .into_iter()
        .flat_map(|container| Leaf::ALL.map(|leaf| leaf.path(&container.path)))
        .collect()
}

fn frequencies() -> Vec<f64> {
    let span = (EQ_FREQUENCY_MAX_HZ / EQ_FREQUENCY_MIN_HZ).ln();
    (0..POINTS)
        .map(|point| {
            let share = point as f64 / (POINTS - 1) as f64;
            EQ_FREQUENCY_MIN_HZ * (share * span).exp()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::SpeakerKey;
    use neumann_control_core::address::{parse_address, SSC_PORT};
    use neumann_control_core::catalog::eq_type;
    use neumann_control_core::speaker::{Event, Identity};

    const BANDS: usize = 2;

    fn speaker(product: &str) -> SpeakerState {
        let address = parse_address("fe80::2a36:38ff:fe12:3456%7", SSC_PORT).unwrap();
        let mut speaker = SpeakerState::new(SpeakerKey::Address(address), address);
        let identity = Identity {
            product: product.to_owned(),
            version: "1_7_3".to_owned(),
            serial: "SIM0001234".to_owned(),
            name: "Front L".to_owned(),
        };
        speaker.apply(Event::Connected(identity), 0.0);
        speaker
    }

    fn report(speaker: &mut SpeakerState, container: &str, leaf: Leaf, value: Value) {
        let path = leaf.path(&SscPath::parse(container).unwrap());
        speaker.apply(Event::Value { path, value }, 0.0);
    }

    /// Every band on with `boost` dB around 1 kHz.
    fn report_bands(speaker: &mut SpeakerState, container: &str, boost: f64) {
        let leaves = [
            (Leaf::Enabled, Value::from([true; BANDS].to_vec())),
            (
                Leaf::Type,
                Value::from([eq_type::PARAMETRIC; BANDS].to_vec()),
            ),
            (Leaf::Frequency, Value::from([1000.0; BANDS].to_vec())),
            (Leaf::Q, Value::from([0.7; BANDS].to_vec())),
            (Leaf::Gain, Value::from([0.0; BANDS].to_vec())),
            (Leaf::Boost, Value::from([boost; BANDS].to_vec())),
        ];
        for (leaf, value) in leaves {
            report(speaker, container, leaf, value);
        }
    }

    fn highest(overview: &EqOverview) -> f64 {
        overview.curve.iter().copied().fold(f64::MIN, f64::max)
    }

    #[test]
    fn nothing_is_drawn_before_the_bands_are_known() {
        let catalog = Catalog::embedded();
        assert!(overview(None, &speaker("KH 120 II"), catalog).is_none());
    }

    /// Worked out in every frame for every strip, the curves would cost more than the meters.
    #[test]
    fn the_curve_is_worked_out_anew_only_when_a_band_changes() {
        let catalog = Catalog::embedded();
        let mut speaker = speaker("KH 120 II");
        report_bands(&mut speaker, "audio/out/eq2", 3.0);
        let first = overview(None, &speaker, catalog).unwrap();
        assert!((highest(&first) - 6.0).abs() < 0.1, "{}", highest(&first));
        let again = overview(Some(Arc::clone(&first)), &speaker, catalog).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        report_bands(&mut speaker, "audio/out/eq2", 1.0);
        let changed = overview(Some(first), &speaker, catalog).unwrap();
        assert!(
            (highest(&changed) - 2.0).abs() < 0.1,
            "{}",
            highest(&changed)
        );
    }

    /// The KH 750 has a crossover per input and EQs for its two sockets: neither is the
    /// subwoofer's own EQ, which the button opens.
    #[test]
    fn a_subwoofer_shows_its_own_eq_without_crossovers_and_sockets() {
        let catalog = Catalog::embedded();
        let mut speaker = speaker("KH 750");
        for container in catalog.eq_containers("KH 750") {
            let own = container.input.is_none()
                && !container.path.to_string().contains("out1")
                && !container.path.to_string().contains("out2");
            let boost = if own { 1.0 } else { 5.0 };
            report_bands(&mut speaker, &container.path.to_string(), boost);
        }
        let own = containers(&speaker, catalog).len();
        assert!(own > 0);
        let shown = overview(None, &speaker, catalog).unwrap();
        let expected = own as f64 * BANDS as f64;
        assert!(
            (highest(&shown) - expected).abs() < 0.1,
            "{}",
            highest(&shown)
        );
    }
}
