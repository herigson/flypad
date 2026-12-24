//! The controllers this project knows, one per line in [`MODELS`].
//!
//! A controller without a [`Card`] is only recognized: the app shows its name and battery and **saves
//! nothing**, because its profile format may be another one. A card is only added after testing on the
//! device (docs/15-adding-a-controller.md).

/// A model and its editions.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// Code of the model, used in the file names of Flydigi's app.
    pub code: &'static str,
    pub name: &'static str,
    /// The heartbeat's `DeviceType`s, one per edition.
    pub device_types: &'static [u8],
    /// `None` = never tested.
    pub card: Option<&'static Card>,
}

/// What is particular to a tested controller.
#[derive(Debug, PartialEq, Eq)]
pub struct Card {
    /// Buttons that can be remapped (`profile::keys`), in the order a summary shows them.
    pub keys: &'static [u8],
    /// Editions (`DeviceType`) with a window of letters that lights up on the left grip.
    pub lit_window: &'static [u8],
}

const APEX_5: Card = Card {
    // The ones the Apex 5 lets you remap.
    keys: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 18, 19, 20, 21, 22, 23, 24, 25],
    // The Super Saiyan one.
    lit_window: &[136],
};

const fn untested(code: &'static str, name: &'static str, device_types: &'static [u8]) -> Model {
    Model { code, name, device_types, card: None }
}

pub static MODELS: [Model; 9] = [
    Model { code: "k5", name: "Apex 5", device_types: &[128, 129, 133, 134, 135, 136], card: Some(&APEX_5) },
    untested("k1", "Apex 3", &[24, 26, 29]),
    untested("k2", "Apex 4", &[84, 86, 87, 92, 93, 102, 103, 104]),
    untested("k6", "Apex 6", &[149, 150, 152, 153, 154, 155, 156]),
    untested("f3", "Vader 3", &[28]),
    untested("f3p", "Vader 3 Pro", &[80, 81, 88]),
    untested("f4", "Vader 4", &[85, 91]),
    untested("f5", "Vader 5", &[130, 144, 145]),
    untested("fp4", "Direwolf 4", &[132, 146, 147, 148, 151]),
];

/// A Flydigi controller that isn't on the list.
static UNKNOWN: Model = untested("?", "Flydigi", &[]);

/// The model for the `DeviceType` the heartbeat gives.
pub fn identify(device_type: u8) -> &'static Model {
    MODELS.iter().find(|m| m.device_types.contains(&device_type)).unwrap_or(&UNKNOWN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_type_belongs_to_one_model() {
        for m in &MODELS {
            for &t in m.device_types {
                assert_eq!(identify(t).code, m.code, "DeviceType {t} em dois modelos");
            }
        }
        assert_eq!(identify(136).name, "Apex 5");
        assert_eq!(identify(0), &UNKNOWN);
    }

    /// A new card is a decision: only with the controller tested (docs/15-adding-a-controller.md).
    #[test]
    fn only_tested_controllers_have_a_card() {
        let tested: Vec<_> = MODELS.iter().filter(|m| m.card.is_some()).map(|m| m.code).collect();
        assert_eq!(tested, ["k5"]);
        assert!(UNKNOWN.card.is_none());
    }
}
